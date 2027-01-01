//! O motor: instalar, atualizar, reparar e desinstalar, cada um como **transação**.
//!
//! Cada operação segue o mesmo caminho: plano (o que vai ser feito, sem tocar em nada) →
//! execução com diário (cada passo destrutivo é gravado antes de acontecer) → confirmação (o
//! registro de instalação é o último passo; daí em diante só se apagam as cópias de segurança)
//! ou volta (qualquer falha desfaz tudo, na ordem inversa, com o diário).
//!
//! Regra número 1: o motor só apaga ou troca arquivo que ele mesmo instalou (o que está no
//! `instalacao.json`). Arquivo desconhecido na pasta fica onde está, e uma pasta só sai com
//! `remove_dir` (que falha se ela não estiver vazia). Nunca há `remove_dir_all` aqui.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::diario::{
    self, Diario, PASTA_ANTERIOR, PASTA_NOVO, Passo, Trava, conferir_nao_e_projeto,
};
use crate::erro::{Codigo, Erro, Resultado};
use crate::instalacao::{ArquivoInstalado, AssociacaoInstalada, Instalacao};
use crate::local::{self, Ambiente, Escopo};
use sha2::{Digest, Sha256};

use crate::pacote::{
    self, COMPONENTE_ACERVO, COMPONENTE_CYCLES, COMPONENTE_EXTRA, COMPONENTE_OBJETOS,
    NOME_INSTALACAO, NOME_INSTALADOR, NOME_PROGRAMA, PREFIXO_RESERVADO, PRODUTO, Pacote,
    TAMANHO_BUFFER, caminho_no_disco, e_projeto, resumo_para_hex, sha256_de_arquivo,
};
use crate::registro_de_eventos::RegistroDeEventos;
use crate::sistema::{Atalho, PROGID, RegistroPrograma, Sistema};

/// Um andamento da operação: a etapa (texto para a tela) e a fração de 0 a 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Andamento {
    pub fracao: f32,
    pub etapa: &'static str,
}

/// Pontos de injeção de falha, só para os testes. `falhar_no_passo` faz o passo N falhar (depois
/// de gravado no diário); `morrer_no_passo` faz o processo "morrer" depois do passo N, sem desfazer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Injecao {
    pub falhar_no_passo: Option<usize>,
    pub morrer_no_passo: Option<usize>,
}

/// O que a operação precisa do ambiente: o sistema, as variáveis, o lugar do registro de eventos,
/// o cancelamento e o aviso de andamento.
pub struct Contexto<'a> {
    pub sistema: &'a dyn Sistema,
    pub ambiente: &'a Ambiente,
    pub pasta_de_log: &'a Path,
    pub cancelar: Option<&'a AtomicBool>,
    pub andamento: &'a mut dyn FnMut(Andamento),
    pub injecao: Injecao,
}

/// O resultado de uma operação que deu certo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relatorio {
    pub mensagem: String,
    pub pasta: PathBuf,
    pub versao: String,
    pub arquivos: usize,
    pub avisos: Vec<String>,
    pub registro_de_eventos: PathBuf,
}

/// O pedido de instalação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoInstalar {
    pub pasta: PathBuf,
    pub escopo: Escopo,
    /// Inclui todos os componentes opcionais (como `acervo` e `cycles`).
    pub todos_componentes: bool,
    /// Componentes opcionais específicos a instalar (ex.: `["acervo"]`).
    pub componentes_opcionais: Vec<String>,
    /// Cria o atalho na área de trabalho também.
    pub atalho_area: bool,
    /// Associa `.axarq` ao programa.
    pub associar: bool,
}

impl PedidoInstalar {
    /// `true` quando o componente opcional `id` faz parte deste pedido.
    pub fn inclui_componente(&self, id: &str) -> bool {
        self.todos_componentes || self.componentes_opcionais.iter().any(|c| c == id)
    }
}

/// O pedido de atualização (a pasta já tem uma instalação).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoAtualizar {
    pub pasta: PathBuf,
    pub todos_componentes: bool,
    /// Componentes opcionais a adicionar na atualização (ex.: `["acervo"]`).
    pub adicionar_componentes: Vec<String>,
    /// Componentes opcionais a omitir/remover na atualização (ex.: `["acervo"]`).
    pub remover_componentes: Vec<String>,
}

/// O pedido de reparo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoReparar {
    pub pasta: PathBuf,
}

/// O pedido de desinstalação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoDesinstalar {
    pub pasta: PathBuf,
    /// Apaga também a pasta de configuração do usuário (sem nunca apagar um `.axarq`).
    pub apagar_config: bool,
}

/// Um arquivo planejado: de onde vem o conteúdo e o que se espera dele.
struct Planejado {
    relativo: String,
    tamanho: u64,
    sha256: String,
    fonte: Fonte,
}

enum Fonte {
    /// Lido do pacote em partes (a extração confere tamanho e SHA-256).
    Pacote,
    /// Copiado de um arquivo no disco em partes (ex.: a cópia do próprio instalador).
    Arquivo(PathBuf),
}

struct Resumo {
    mensagem: String,
    versao: String,
    arquivos: usize,
}

/// O motor de uma operação: o diário em memória, a contagem de passos e os avisos.
struct Motor<'m, 'a> {
    ctx: &'m mut Contexto<'a>,
    pasta: PathBuf,
    diario: Diario,
    passos: usize,
    copias: usize,
    registro: RegistroDeEventos,
    avisos: Vec<String>,
    confirmada: bool,
}

impl<'m, 'a> Motor<'m, 'a> {
    fn etapa(&mut self, etapa: &'static str, fracao: f32) {
        self.registro.escrever(&format!("etapa: {etapa}"));
        (self.ctx.andamento)(Andamento { fracao, etapa });
    }

    fn verificar_cancelamento(&self) -> Resultado<()> {
        if let Some(c) = self.ctx.cancelar
            && c.load(Ordering::SeqCst)
        {
            return Err(Erro::new(
                Codigo::Cancelado,
                "Operação cancelada. Tudo o que foi feito foi desfeito.",
            ));
        }
        Ok(())
    }

    /// Grava os passos no diário (antes de acontecerem) e conta o passo.
    fn passo(&mut self, passos: Vec<Passo>) -> Resultado<()> {
        self.verificar_cancelamento()?;
        let anterior = self.diario.passos.len();
        self.diario.passos.extend(passos);
        if let Err(e) = diario::gravar(&self.diario) {
            self.diario.passos.truncate(anterior);
            return Err(e);
        }
        self.passos += 1;
        if self.ctx.injecao.falhar_no_passo == Some(self.passos) {
            return Err(Erro::new(
                Codigo::FalhaInjetada,
                format!("falha injetada no passo {}", self.passos),
            ));
        }
        Ok(())
    }

    /// Depois que o passo aconteceu: a morte simulada para aqui, sem desfazer nada.
    fn depois(&mut self) -> Resultado<()> {
        if self.ctx.injecao.morrer_no_passo == Some(self.passos) {
            return Err(Erro::new(
                Codigo::MorteSimulada,
                format!("morte simulada depois do passo {}", self.passos),
            ));
        }
        Ok(())
    }

    fn criar_pasta(&mut self, pasta: &Path) -> Resultado<()> {
        if pasta.starts_with(&self.pasta) {
            conferir_sem_links(&self.pasta, pasta)?;
        }
        if pasta.is_dir() {
            return Ok(());
        }
        if pasta.exists() {
            return Err(Erro::new(
                Codigo::Arquivo,
                "Há um arquivo onde a pasta precisa ser criada.",
            )
            .em(pasta));
        }
        let mut faltam = Vec::new();
        let mut atual = pasta.to_path_buf();
        while !atual.exists() {
            faltam.push(atual.clone());
            match atual.parent() {
                Some(p) => atual = p.to_path_buf(),
                None => break,
            }
        }
        faltam.reverse();
        let passos = faltam
            .iter()
            .map(|c| Passo::CriarPasta { caminho: c.clone() })
            .collect();
        self.passo(passos)?;
        for c in &faltam {
            if !c.exists() {
                fs::create_dir(c).map_err(|e| Erro::arquivo(c, &e))?;
            }
        }
        self.depois()
    }

    /// Cria um arquivo novo (nunca sobrescreve). Quem chama já confere que o caminho está livre.
    fn criar_arquivo(&mut self, caminho: &Path, bytes: &[u8]) -> Resultado<()> {
        conferir_sem_links(&self.pasta, caminho)?;
        conferir_nao_e_projeto(caminho)?;
        if let Some(pai) = caminho.parent() {
            self.criar_pasta(pai)?;
        }
        if caminho.exists() {
            return Err(Erro::new(
                Codigo::ArquivoDoUsuario,
                "Já existe um arquivo com este nome; não vou substituí-lo.",
            )
            .em(caminho));
        }
        self.passo(vec![Passo::Criar {
            caminho: caminho.to_path_buf(),
        }])?;
        let mut arquivo = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(caminho)
            .map_err(|e| Erro::arquivo(caminho, &e))?;
        arquivo
            .write_all(bytes)
            .map_err(|e| Erro::arquivo(caminho, &e))?;
        arquivo.sync_all().map_err(|e| Erro::arquivo(caminho, &e))?;
        drop(arquivo);
        self.depois()
    }

    /// Move um arquivo para um lugar livre (nunca sobrescreve).
    fn mover(&mut self, de: &Path, para: &Path) -> Resultado<()> {
        for caminho in [de, para] {
            conferir_sem_links(&self.pasta, caminho)?;
            conferir_nao_e_projeto(caminho)?;
        }
        if para.exists() {
            return Err(Erro::new(
                Codigo::ArquivoDoUsuario,
                "Já existe um arquivo no destino; não vou substituí-lo.",
            )
            .em(para));
        }
        if let Some(pai) = para.parent() {
            self.criar_pasta(pai)?;
        }
        self.passo(vec![Passo::Mover {
            de: de.to_path_buf(),
            para: para.to_path_buf(),
        }])?;
        fs::rename(de, para).map_err(|e| Erro::arquivo(de, &e))?;
        self.depois()
    }

    /// O próximo caminho de cópia de segurança, na pasta `.instalador-anterior`.
    fn proxima_copia(&mut self) -> PathBuf {
        self.copias += 1;
        self.pasta
            .join(PASTA_ANTERIOR)
            .join(format!("{:05}.bak", self.copias))
    }

    /// Tira o arquivo do lugar (vai para uma cópia de segurança), se ele existir.
    fn tirar_do_lugar(&mut self, destino: &Path) -> Resultado<()> {
        conferir_sem_links(&self.pasta, destino)?;
        conferir_nao_e_projeto(destino)?;
        if destino.exists() {
            let copia = self.proxima_copia();
            self.mover(destino, &copia)?;
        }
        Ok(())
    }

    /// Grava um arquivo que já existe, trocando-o de forma atômica (temporário e troca de nome).
    fn gravar_substituindo(&mut self, caminho: &Path, bytes: &[u8]) -> Resultado<()> {
        let nome = caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let temporario = caminho.with_file_name(format!("{nome}.tmp"));
        self.criar_arquivo(&temporario, bytes)?;
        self.tirar_do_lugar(caminho)?;
        self.mover(&temporario, caminho)
    }

    fn registro_gravar(&mut self, escopo: Escopo, valores: &RegistroPrograma) -> Resultado<()> {
        let s = self.ctx.sistema;
        let anterior = s
            .registro_ler(escopo)
            .map_err(|e| Erro::windows("Não consegui ler o registro do Windows.", &e))?;
        self.passo(vec![Passo::Registro { escopo, anterior }])?;
        s.registro_gravar(escopo, valores).map_err(|e| {
            Erro::windows("Não consegui gravar a entrada em Programas e Recursos.", &e)
        })?;
        self.depois()
    }

    fn registro_remover(&mut self, escopo: Escopo) -> Resultado<()> {
        let s = self.ctx.sistema;
        let anterior = s
            .registro_ler(escopo)
            .map_err(|e| Erro::windows("Não consegui ler o registro do Windows.", &e))?;
        let Some(anterior) = anterior else {
            return Ok(());
        };
        self.passo(vec![Passo::Registro {
            escopo,
            anterior: Some(anterior),
        }])?;
        s.registro_remover(escopo).map_err(|e| {
            Erro::windows("Não consegui apagar a entrada em Programas e Recursos.", &e)
        })?;
        self.depois()
    }

    /// Associa `.axarq` ao programa, guardando o estado completo (extensão e ProgID) antes de mexer.
    fn associacao_gravar(&mut self, escopo: Escopo, programa: &Path) -> Resultado<()> {
        let s = self.ctx.sistema;
        let anterior = s
            .associacao_estado(escopo)
            .map_err(|e| Erro::windows("Não consegui ler a associação de arquivos.", &e))?;
        self.passo(vec![Passo::Associacao { escopo, anterior }])?;
        s.associacao_gravar(escopo, programa)
            .map_err(|e| Erro::windows("Não consegui associar os arquivos .axarq.", &e))?;
        self.depois()
    }

    /// Desfaz a associação feita pela instalação (com o valor anterior guardado no registro). O
    /// estado completo de antes vai para o diário, para o desfazer voltar exatamente ao que era.
    fn associacao_restaurar(
        &mut self,
        escopo: Escopo,
        programa: &Path,
        anterior_da_instalacao: Option<&str>,
    ) -> Resultado<()> {
        let s = self.ctx.sistema;
        let atual = s
            .associacao_estado(escopo)
            .map_err(|e| Erro::windows("Não consegui ler a associação de arquivos.", &e))?;
        self.passo(vec![Passo::Associacao {
            escopo,
            anterior: atual,
        }])?;
        s.associacao_restaurar(escopo, programa, anterior_da_instalacao)
            .map_err(|e| Erro::windows("Não consegui desfazer a associação de arquivos.", &e))?;
        self.depois()
    }

    fn criar_atalho(&mut self, atalho: &Atalho) -> Resultado<()> {
        if atalho.caminho.exists() {
            return Err(Erro::new(
                Codigo::ArquivoDoUsuario,
                "Já existe um atalho com este nome; não vou substituí-lo.",
            )
            .em(&atalho.caminho));
        }
        if let Some(pai) = atalho.caminho.parent() {
            self.criar_pasta(pai)?;
        }
        self.passo(vec![Passo::Atalho {
            caminho: atalho.caminho.clone(),
        }])?;
        self.ctx
            .sistema
            .atalho_criar(atalho)
            .map_err(|e| Erro::windows("Não consegui criar o atalho.", &e).em(&atalho.caminho))?;
        self.depois()
    }

    /// Cria um arquivo novo gravando o conteúdo em partes (streaming) e sincronizando em disco.
    /// O passo `Passo::Criar` é registrado no diário antes de abrir o arquivo, então qualquer
    /// falha durante a gravação ou conferência de hash é desfeita sem deixar lixo no disco.
    fn criar_arquivo_em_partes(
        &mut self,
        caminho: &Path,
        gravar: impl FnOnce(&mut BufWriter<&mut File>) -> Resultado<()>,
    ) -> Resultado<()> {
        conferir_sem_links(&self.pasta, caminho)?;
        conferir_nao_e_projeto(caminho)?;
        if let Some(pai) = caminho.parent() {
            self.criar_pasta(pai)?;
        }
        if caminho.exists() {
            return Err(Erro::new(
                Codigo::ArquivoDoUsuario,
                "Já existe um arquivo com este nome; não vou substituí-lo.",
            )
            .em(caminho));
        }
        self.passo(vec![Passo::Criar {
            caminho: caminho.to_path_buf(),
        }])?;
        let mut arquivo = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(caminho)
            .map_err(|e| Erro::arquivo(caminho, &e))?;
        {
            let mut escritor = BufWriter::with_capacity(TAMANHO_BUFFER, &mut arquivo);
            gravar(&mut escritor)?;
            escritor.flush().map_err(|e| Erro::arquivo(caminho, &e))?;
        }
        arquivo.sync_all().map_err(|e| Erro::arquivo(caminho, &e))?;
        drop(arquivo);
        self.depois()
    }

    /// Extrai os arquivos do plano para a pasta de preparação em partes (streaming), conferindo
    /// tamanho e SHA-256 durante a cópia.
    fn extrair(&mut self, pacote: &mut Pacote, plano: &[Planejado]) -> Resultado<Vec<PathBuf>> {
        let novo = self.pasta.join(PASTA_NOVO);
        self.criar_pasta(&novo)?;
        let total = plano.len().max(1) as f32;
        let mut preparados = Vec::with_capacity(plano.len());
        for (i, p) in plano.iter().enumerate() {
            self.etapa("Copiando arquivos", 0.05 + 0.45 * (i as f32 / total));
            let preparado = novo.join(format!("{i:05}.bin"));
            match &p.fonte {
                Fonte::Pacote => {
                    let esperado = pacote.arquivo_do_manifesto(&p.relativo);
                    if !esperado.is_some_and(|a| a.tamanho == p.tamanho && a.sha256 == p.sha256) {
                        return Err(Erro::new(
                            Codigo::PacoteInvalido,
                            "O conteúdo de um arquivo não confere com o registro do pacote.",
                        )
                        .em(&p.relativo));
                    }
                    self.criar_arquivo_em_partes(&preparado, |escritor| {
                        pacote.extrair_para(&p.relativo, escritor)
                    })?;
                }
                Fonte::Arquivo(origem) => {
                    let origem = origem.clone();
                    let tamanho_esperado = p.tamanho;
                    let sha256_esperado = p.sha256.clone();
                    let relativo = p.relativo.clone();
                    self.criar_arquivo_em_partes(&preparado, |escritor| {
                        copiar_conferindo(
                            &origem,
                            escritor,
                            tamanho_esperado,
                            &sha256_esperado,
                            &relativo,
                        )
                    })?;
                }
            }
            preparados.push(preparado);
        }
        Ok(preparados)
    }

    /// Cria um atalho que ainda não existe e guarda o nome para o registro.
    fn atalho_se_livre(&mut self, caminho: PathBuf, alvo: &Path, pasta: &Path) -> Resultado<bool> {
        if caminho.exists() {
            self.avisos.push(format!(
                "Já existe um atalho em {}; deixei como está.",
                caminho.display()
            ));
            return Ok(false);
        }
        let atalho = Atalho {
            caminho,
            alvo: alvo.to_path_buf(),
            descricao: PRODUTO.to_string(),
            pasta_de_trabalho: pasta.to_path_buf(),
            icone: alvo.to_path_buf(),
        };
        self.criar_atalho(&atalho)?;
        Ok(true)
    }

    fn confirmar(&mut self) -> Resultado<()> {
        if self.diario.passos.is_empty() {
            self.confirmada = true;
            return Ok(());
        }
        self.diario.confirmada = true;
        if let Err(e) = diario::gravar(&self.diario) {
            self.diario.confirmada = false;
            return Err(e);
        }
        self.confirmada = true;
        limpar_copias(&self.pasta, &self.diario.passos, &mut self.avisos);
        Ok(())
    }

    /// Depois da confirmação: apaga o diário e tenta as pastas dadas (só as vazias).
    fn finalizar(&mut self, pastas: &[PathBuf]) {
        if let Err(e) = diario::encerrar(&self.pasta, pastas) {
            self.avisos
                .push(format!("Não consegui apagar o diário da operação: {e}"));
        }
    }

    fn desfazer(&mut self) -> Resultado<()> {
        let pastas = diario::desfazer(&self.diario, self.ctx.sistema)?;
        diario::encerrar(&self.pasta, &pastas)
    }
}

/// Se o componente é link simbólico ou junção (quem lê é `symlink_metadata`, então o link não é
/// seguido). No Windows, o std já reconhece como link os pontos de reparse de nome substituto. Os
/// outros pontos de reparse (OneDrive, desduplicação, backup) não são recusados.
pub(crate) fn e_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Confere, com `symlink_metadata`, a raiz da instalação e cada componente de `caminho` abaixo
/// dela. Recusa (sem tocar em nada) se algum for link ou ponto de reparse, para que nenhuma
/// operação apague, mova ou escreva fora da pasta por meio de um link. O que ainda não existe
/// não é problema.
pub(crate) fn conferir_sem_links(raiz: &Path, caminho: &Path) -> Resultado<()> {
    let Ok(relativo) = caminho.strip_prefix(raiz) else {
        return Err(Erro::new(
            Codigo::CaminhoNaoPermitido,
            "Caminho fora da pasta do programa.",
        )
        .em(caminho));
    };
    let mut atual = raiz.to_path_buf();
    verificar_componente(&atual)?;
    for parte in relativo.components() {
        atual.push(parte);
        verificar_componente(&atual)?;
    }
    Ok(())
}

fn verificar_componente(p: &Path) -> Resultado<()> {
    match fs::symlink_metadata(p) {
        Ok(meta) if e_link(&meta) => Err(Erro::new(
            Codigo::CaminhoNaoPermitido,
            "Há um link ou atalho de pasta dentro da pasta do programa. Não mexi nele.",
        )
        .em(p)),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Erro::arquivo(p, &e)),
    }
}

/// Apaga as cópias de segurança e a pasta de preparação, só o que o diário listou. Erros são só
/// avisos: depois da confirmação, a operação já deu certo.
fn limpar_copias(pasta: &Path, passos: &[Passo], avisos: &mut Vec<String>) {
    let anterior = pasta.join(PASTA_ANTERIOR);
    let novo = pasta.join(PASTA_NOVO);
    for passo in passos {
        let alvo = match passo {
            Passo::Mover { para, .. } if para.parent() == Some(anterior.as_path()) => para,
            Passo::Criar { caminho } if caminho.parent() == Some(novo.as_path()) => caminho,
            _ => continue,
        };
        if conferir_sem_links(pasta, alvo).is_err() {
            avisos.push(format!(
                "Não mexi na cópia {}: há um link no caminho.",
                alvo.display()
            ));
            continue;
        }
        if alvo.is_file()
            && let Err(e) = fs::remove_file(alvo)
        {
            avisos.push(format!(
                "Não consegui apagar a cópia {}: {e}",
                alvo.display()
            ));
        }
    }
    let _ = fs::remove_dir(&anterior);
    let _ = fs::remove_dir(&novo);
}

/// Recupera uma operação interrompida, se houver diário na pasta. Diário confirmado só termina a
/// limpeza; diário não confirmado é desfeito. Devolve `true` se havia o que recuperar.
///
/// A trava da pasta é tomada antes de ler o diário: uma operação viva na pasta faz a recuperação
/// recusar ("em andamento") sem tocar em nada. Uma trava órfã (de processo morto) não atrapalha.
///
/// O `ambiente` diz quais são os atalhos e pastas deste computador: o diário é conferido contra
/// eles antes de qualquer passo. Diário inválido é erro e nada é tocado.
pub fn recuperar_com(pasta: &Path, sistema: &dyn Sistema, ambiente: &Ambiente) -> Resultado<bool> {
    let pasta = absoluta(pasta)?;
    if !pasta.is_dir() {
        return Ok(false);
    }
    // Sem diário, a pasta não é tocada: nem a trava (B1). Um diário que surja entre esta olhada e
    // a trava continua protegido, porque é lido depois de tomá-la.
    if !diario::caminho_do_diario(&pasta).exists() {
        return Ok(false);
    }
    let trava = Trava::tomar(&pasta)?;
    let recuperou = recuperar_no(&pasta, sistema, ambiente)?;
    // Sem a trava, as pastas que a operação criou (vazias) podem sair, a própria pasta inclusive.
    drop(trava);
    match recuperou {
        None => Ok(false),
        Some(pastas) => {
            for p in &pastas {
                let _ = fs::remove_dir(p);
            }
            Ok(true)
        }
    }
}

/// Recupera com o sistema deste computador (o real no Windows, o em memória nos outros) e o
/// ambiente deste computador.
pub fn recuperar_se_preciso(pasta: &Path) -> Resultado<bool> {
    let sistema = crate::sistema::padrao();
    let ambiente = Ambiente::do_sistema();
    recuperar_com(pasta, sistema.as_ref(), &ambiente)
}

/// A recuperação de verdade, com a trava já tomada por quem chama. Devolve `None` se não há diário.
/// Se há, o diário sai e devolve as pastas que a operação criou, da mais funda para a mais rasa:
/// quem chama as tira depois de soltar a trava (só saem se estiverem vazias). A pasta é conferida
/// (sem link na raiz), e o diário é lido e conferido antes de qualquer passo.
fn recuperar_no(
    pasta: &Path,
    sistema: &dyn Sistema,
    ambiente: &Ambiente,
) -> Resultado<Option<Vec<PathBuf>>> {
    if !pasta.is_dir() {
        return Ok(None);
    }
    conferir_sem_links(pasta, pasta)?;
    let Some(diario) = diario::ler(pasta, ambiente)? else {
        // Sem diário: um temporário sobrado de uma queda de energia não vale nada e sai.
        diario::apagar_temporario(pasta)?;
        return Ok(None);
    };
    conferir_dono_do_diario(pasta, &diario)?;
    conferir_pasta_do_instalar(pasta, &diario)?;
    diario::apagar_temporario(pasta)?;
    if diario.confirmada {
        let mut avisos = Vec::new();
        limpar_copias(pasta, &diario.passos, &mut avisos);
        diario::apagar(pasta)?;
        Ok(Some(Vec::new()))
    } else {
        let pastas = diario::desfazer(&diario, sistema)?;
        diario::apagar(pasta)?;
        Ok(Some(pastas))
    }
}

/// Diário de instalar numa pasta sem registro (instalação que não chegou ao fim): a pasta só pode
/// ter o que o diário lista e os arquivos do próprio instalador (`.instalador*`). Qualquer outra
/// coisa é do usuário, e a recuperação recusa sem tocar em nada. Ver também `conferir_passo`.
fn conferir_pasta_do_instalar(pasta: &Path, diario: &Diario) -> Resultado<()> {
    if diario.operacao != "instalar" || pasta.join(NOME_INSTALACAO).is_file() {
        return Ok(());
    }
    let listados: Vec<&Path> = diario
        .passos
        .iter()
        .flat_map(|p| match p {
            Passo::CriarPasta { caminho } | Passo::Criar { caminho } => vec![caminho.as_path()],
            Passo::Mover { de, para } => vec![de.as_path(), para.as_path()],
            Passo::Atalho { .. } | Passo::Registro { .. } | Passo::Associacao { .. } => Vec::new(),
        })
        .collect();
    let entradas = fs::read_dir(pasta).map_err(|e| Erro::arquivo(pasta, &e))?;
    for entrada in entradas {
        let caminho = entrada.map_err(|e| Erro::arquivo(pasta, &e))?.path();
        let nome = caminho
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let do_instalador = nome.starts_with(PREFIXO_RESERVADO);
        let listado = listados.iter().any(|l| l.starts_with(&caminho));
        if !do_instalador && !listado {
            return Err(Erro::new(
                Codigo::Recuperacao,
                "A pasta tem arquivos que não são do programa, e o diário de uma instalação interrompida não os lista. Nada foi mexido.",
            )
            .em(pasta));
        }
    }
    Ok(())
}

/// Um diário só é desfeito numa pasta que tem o registro de instalação. Sem o registro, vale o
/// diário de instalar (instalação que não chegou ao fim), o de desinstalar (que já tirou o
/// registro), e o diário que mexe no próprio registro: na troca do registro (`gravar_substituindo`)
/// o antigo sai antes de o novo entrar, e uma queda nesse intervalo deixa a pasta sem registro.
/// Outro diário numa pasta sem registro é recusado: a pasta pode ser qualquer uma.
fn conferir_dono_do_diario(pasta: &Path, diario: &Diario) -> Resultado<()> {
    let registro = pasta.join(NOME_INSTALACAO);
    let tem_registro = registro.is_file();
    let operacao_sem_registro = matches!(diario.operacao.as_str(), "instalar" | "desinstalar");
    let troca_o_registro = diario
        .passos
        .iter()
        .any(|p| matches!(p, Passo::Mover { de, para } if *de == registro || *para == registro));
    if tem_registro || operacao_sem_registro || troca_o_registro {
        return Ok(());
    }
    Err(Erro::new(
        Codigo::Recuperacao,
        format!(
            "O diário é de uma operação ({}) numa pasta sem registro de instalação. Nada foi mexido.",
            diario.operacao
        ),
    )
    .em(pasta))
}

/// A forma absoluta da pasta, sem seguir links. É a que vai para o diário e para o registro, para
/// que uma recuperação feita de outro diretório ainda encontre tudo.
fn absoluta(pasta: &Path) -> Resultado<PathBuf> {
    std::path::absolute(pasta).map_err(|e| Erro::arquivo(pasta, &e))
}

/// Cria as pastas que faltam até `pasta` (só na instalação) e devolve as que criou, de fora para
/// dentro. Se uma falha no meio, as que já criou saem.
fn criar_faltantes(pasta: &Path) -> Resultado<Vec<PathBuf>> {
    let mut faltam = Vec::new();
    let mut atual = pasta.to_path_buf();
    while !atual.exists() {
        faltam.push(atual.clone());
        if !atual.pop() {
            break;
        }
    }
    let mut criadas = Vec::new();
    for c in faltam.iter().rev() {
        if let Err(e) = fs::create_dir(c) {
            limpar_criadas(&criadas);
            return Err(Erro::arquivo(c, &e));
        }
        criadas.push(c.clone());
    }
    Ok(criadas)
}

/// Tira as pastas criadas pela operação que ficaram vazias (de dentro para fora).
fn limpar_criadas(criadas: &[PathBuf]) {
    for c in criadas.iter().rev() {
        let _ = fs::remove_dir(c);
    }
}

/// Antes de qualquer passo: a pasta é conferida, a instalação cria o que falta, a trava é tomada
/// e só então se recupera um diário interrompido. Qualquer recusa acontece antes de mexer em
/// arquivo nenhum; a única coisa criada é a pasta da instalação, e ela sai se a recusa vier.
fn preparar_pasta(
    ctx: &Contexto,
    pasta: &Path,
    operacao: &str,
    registro: &mut RegistroDeEventos,
) -> Resultado<(Option<Trava>, Vec<PathBuf>)> {
    local::validar_pasta(pasta, ctx.ambiente)?;
    let criadas = if operacao == "instalar" {
        criar_faltantes(pasta)?
    } else {
        Vec::new()
    };
    match tomar_trava_e_recuperar(ctx, pasta, registro) {
        Ok(trava) => Ok((trava, criadas)),
        Err(e) => {
            limpar_criadas(&criadas);
            Err(e)
        }
    }
}

/// Toma a trava (se a pasta existe) e recupera um diário interrompido, na ordem.
fn tomar_trava_e_recuperar(
    ctx: &Contexto,
    pasta: &Path,
    registro: &mut RegistroDeEventos,
) -> Resultado<Option<Trava>> {
    if !pasta.is_dir() {
        return Ok(None);
    }
    let trava = Trava::tomar(pasta)?;
    match recuperar_no(pasta, ctx.sistema, ctx.ambiente) {
        Ok(recuperou) => {
            if let Some(pastas) = recuperou {
                // Com a trava na pasta, a própria pasta da instalação não sai: só as de dentro.
                for p in &pastas {
                    let _ = fs::remove_dir(p);
                }
                registro.escrever("diário de uma operação anterior tratado antes de começar");
            }
            Ok(Some(trava))
        }
        Err(e) => {
            registro.escrever(&format!("falha na recuperação: {}", e.detalhes()));
            Err(e)
        }
    }
}

fn sem_registro(pasta: &Path) -> Erro {
    Erro::new(
        Codigo::Registro,
        "Esta pasta não tem uma instalação do Axiordos Arq (falta o registro instalacao.json). Nada foi mexido.",
    )
    .em(pasta)
}

fn kb(total: u64) -> u32 {
    u32::try_from(total / 1024).unwrap_or(u32::MAX)
}

/// Na desinstalação, tira a pasta da marca (`...\Axiordos`) que fica de pé depois de sair a pasta do
/// programa (`pasta`, `...\Axiordos\Arq`). Normalmente foi a instalação que criou a marca; uma pasta
/// com esse nome que já existia também sai se ficar vazia (sem perda de dados). Só sai se o nome for
/// o da marca (sem diferenciar maiúsculas), não for link e estiver vazia (`remove_dir`). O erro é
/// ignorado: se ainda há coisa dentro, fica como está.
///
/// Se a marca virar link entre o `symlink_metadata` e o `remove_dir`, não tem problema: o
/// `remove_dir` não segue link. No máximo tira o próprio link (no Windows, a junção), nunca o alvo,
/// e pasta com conteúdo falha.
pub(crate) fn tirar_pasta_da_marca_se_vazia(pasta: &Path) {
    let Some(de_cima) = pasta.parent() else {
        return;
    };
    let nome = de_cima.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !nome.eq_ignore_ascii_case(local::PASTA_DA_MARCA) {
        return;
    }
    // Um link no lugar da marca não é seguido nem apagado.
    if let Ok(meta) = fs::symlink_metadata(de_cima)
        && e_link(&meta)
    {
        return;
    }
    let _ = fs::remove_dir(de_cima);
}

fn executar(
    ctx: &mut Contexto,
    pasta: &Path,
    operacao: &str,
    f: impl FnOnce(&mut Motor) -> Resultado<Resumo>,
) -> Resultado<Relatorio> {
    let mut registro = RegistroDeEventos::abrir(ctx.pasta_de_log, operacao);
    let caminho_do_registro = registro.caminho().to_path_buf();
    registro.escrever(&format!("início: {operacao} em {}", pasta.display()));
    registro.escrever(&format!("Windows: {}", ctx.sistema.versao_do_windows()));
    // A pasta é conferida e a trava tomada antes da recuperação (que confere o diário).
    let (trava, criadas) = match preparar_pasta(ctx, pasta, operacao, &mut registro) {
        Ok(preparado) => preparado,
        Err(e) => return Err(e.com_registro(caminho_do_registro)),
    };
    // As pastas que a preparação criou entram no diário como passos `CriarPasta`: se a operação
    // cair ou for desfeita, a recuperação e o desfazer as tiram (só se ficarem vazias).
    let mut diario = Diario::novo(operacao, pasta);
    diario.passos = criadas
        .iter()
        .map(|c| Passo::CriarPasta { caminho: c.clone() })
        .collect();
    let mut m = Motor {
        ctx,
        pasta: pasta.to_path_buf(),
        diario,
        passos: 0,
        copias: 0,
        registro,
        avisos: Vec::new(),
        confirmada: false,
    };
    let resultado = f(&mut m);
    let log = m.registro.caminho().to_path_buf();
    let avisos = std::mem::take(&mut m.avisos);
    let saida = match resultado {
        Ok(resumo) => {
            m.registro.escrever("concluído");
            Ok(Relatorio {
                mensagem: resumo.mensagem,
                pasta: pasta.to_path_buf(),
                versao: resumo.versao,
                arquivos: resumo.arquivos,
                avisos,
                registro_de_eventos: log,
            })
        }
        Err(e) => {
            m.registro
                .escrever(&format!("erro: {}", e.detalhes().replace('\n', " | ")));
            if e.codigo == Codigo::MorteSimulada || m.confirmada {
                Err(e.com_registro(log))
            } else {
                match m.desfazer() {
                    Ok(()) => {
                        m.registro.escrever("tudo desfeito");
                        Err(e.com_registro(log))
                    }
                    Err(e2) => {
                        m.registro.escrever(&format!(
                            "não consegui desfazer: {}",
                            e2.detalhes().replace('\n', " | ")
                        ));
                        Err(Erro {
                            codigo: Codigo::Recuperacao,
                            mensagem: "A operação falhou e não consegui desfazer tudo. Ao abrir o instalador de novo, ele tenta desfazer o resto.".into(),
                            caminho: Some(pasta.to_path_buf()),
                            do_sistema: Some(format!("{}; {}", e.detalhes().replace('\n', " | "), e2.detalhes().replace('\n', " | "))),
                            registro: Some(log),
                        })
                    }
                }
            }
        }
    };
    // A trava sai antes da limpeza da pasta (ela é o único arquivo que sobra na pasta). Em erro, as
    // pastas criadas já saíram pelo desfazer (ou ficaram no diário, para a recuperação). Na morte
    // simulada, o bloqueio sai e o arquivo fica, como numa morte de verdade.
    let morreu = matches!(&saida, Err(e) if e.codigo == Codigo::MorteSimulada);
    if let Some(t) = trava {
        if morreu {
            t.abandonar();
        } else {
            drop(t);
        }
    }
    match &saida {
        // Só sai se estiver vazia: a desinstalação já tirou o que era dela.
        Ok(_) => {
            let saiu = fs::remove_dir(pasta).is_ok();
            if saiu && operacao == "desinstalar" {
                tirar_pasta_da_marca_se_vazia(pasta);
            }
        }
        // O desfazer não consegue tirar as pastas enquanto a trava está lá; tiram-se agora.
        Err(_) => limpar_criadas(&criadas),
    }
    saida
}

/// Copia um arquivo do disco para `destino` em partes (buffer fixo), conferindo tamanho e SHA-256.
fn copiar_conferindo(
    origem: &Path,
    destino: &mut impl Write,
    tamanho_esperado: u64,
    sha256_esperado: &str,
    relativo: &str,
) -> Resultado<()> {
    let mut leitor = File::open(origem).map_err(|e| Erro::arquivo(origem, &e))?;
    let mut buffer = vec![0u8; TAMANHO_BUFFER];
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    loop {
        let lidos = leitor
            .read(&mut buffer)
            .map_err(|e| Erro::arquivo(origem, &e))?;
        if lidos == 0 {
            break;
        }
        total = total.saturating_add(lidos as u64);
        if total > tamanho_esperado {
            return Err(Erro::new(
                Codigo::PacoteInvalido,
                "O conteúdo de um arquivo não confere com o registro do pacote.",
            )
            .em(relativo));
        }
        hasher.update(&buffer[..lidos]);
        destino
            .write_all(&buffer[..lidos])
            .map_err(|e| Erro::arquivo(origem, &e))?;
    }
    if total != tamanho_esperado || resumo_para_hex(&hasher.finalize()) != sha256_esperado {
        return Err(Erro::new(
            Codigo::PacoteInvalido,
            "O conteúdo de um arquivo não confere com o registro do pacote.",
        )
        .em(relativo));
    }
    Ok(())
}

/// Os componentes escolhidos: o obrigatório, os opcionais (se `todos` ou listados em `extras`) e
/// os que já estavam instalados (na atualização), menos os explicitamente listados em `removidos`
/// (exceto o obrigatório), desde que a versão nova ainda os tenha.
fn componentes_escolhidos(
    pacote: &Pacote,
    todos: bool,
    extras: &[String],
    removidos: &[String],
    ja_instalados: &[String],
) -> Vec<String> {
    pacote
        .componentes()
        .iter()
        .filter(|c| {
            c.obrigatorio
                || (!removidos.contains(&c.id)
                    && (todos || extras.contains(&c.id) || ja_instalados.contains(&c.id)))
        })
        .map(|c| c.id.clone())
        .collect()
}

/// O componente de biblioteca a que um arquivo do registro pertence, pela pasta de cima (`acervo/`,
/// `acervo-objetos/`, `acervo-extra/`, `cycles/`). Só o programa não tem pasta própria e devolve `None`.
fn componente_do_arquivo(caminho: &str) -> Option<&'static str> {
    let (pasta, _) = caminho.split_once('/')?;
    [
        COMPONENTE_ACERVO,
        COMPONENTE_OBJETOS,
        COMPONENTE_EXTRA,
        COMPONENTE_CYCLES,
    ]
    .into_iter()
    .find(|id| *id == pasta)
}

/// O aviso da tela e do relatório para um componente que o pacote não traz e que fica instalado.
pub fn texto_de_componente_mantido(id: &str) -> &'static str {
    match id {
        COMPONENTE_OBJETOS => {
            "Este instalador não traz os objetos 3D; os que você já tem continuam."
        }
        COMPONENTE_EXTRA => {
            "Este instalador não traz os modelos extras; os que você já tem continuam."
        }
        COMPONENTE_CYCLES => {
            "Este instalador não traz o motor de render final; o que você já tem continua."
        }
        _ => "Este instalador não traz o acervo de materiais; o que você já tem continua.",
    }
}

/// Os componentes de biblioteca instalados que o pacote novo não traz. Eles ficam no disco e no
/// registro, com os arquivos que tinham; a desinstalação ainda os apaga. O que foi pedido para sair
/// (`--sem-extra` etc.) não entra aqui: sai como antes. O Cycles também fica guardado: os arquivos
/// dele estão na pasta `cycles/`.
fn componentes_mantidos(
    pacote: &Pacote,
    instalados: &[String],
    removidos: &[String],
) -> Vec<String> {
    instalados
        .iter()
        .filter(|id| {
            matches!(
                id.as_str(),
                COMPONENTE_ACERVO | COMPONENTE_OBJETOS | COMPONENTE_EXTRA | COMPONENTE_CYCLES
            ) && !pacote.componentes().iter().any(|c| c.id == **id)
                && !removidos.contains(id)
        })
        .cloned()
        .collect()
}

/// Os arquivos do registro que pertencem a um componente mantido (com o tamanho e o hash que tinham).
fn arquivos_mantidos(antigo: &Instalacao, mantidos: &[String]) -> Vec<ArquivoInstalado> {
    antigo
        .arquivos
        .iter()
        .filter(|a| {
            componente_do_arquivo(&a.caminho).is_some_and(|id| mantidos.iter().any(|m| m == id))
        })
        .cloned()
        .collect()
}

/// O plano de arquivos: os do pacote escolhidos e a cópia do instalador (`manutencao.exe`).
fn planejar(pacote: &Pacote, escolhidos: &[String], copia: &Path) -> Resultado<Vec<Planejado>> {
    let mut plano: Vec<Planejado> = pacote::arquivos_de(pacote.componentes(), escolhidos)
        .into_iter()
        .map(|a| Planejado {
            relativo: a.caminho,
            tamanho: a.tamanho,
            sha256: a.sha256,
            fonte: Fonte::Pacote,
        })
        .collect();
    let (tamanho, sha256) = sha256_de_arquivo(copia)?;
    if tamanho == 0 {
        return Err(Erro::new(Codigo::Arquivo, "A cópia do instalador está vazia.").em(copia));
    }
    plano.push(Planejado {
        relativo: NOME_INSTALADOR.to_string(),
        tamanho,
        sha256,
        fonte: Fonte::Arquivo(copia.to_path_buf()),
    });
    Ok(plano)
}

fn total_do_plano(plano: &[Planejado]) -> u64 {
    plano.iter().map(|p| p.tamanho).sum()
}

fn registro_de_arquivos(plano: &[Planejado]) -> Vec<ArquivoInstalado> {
    plano
        .iter()
        .map(|p| ArquivoInstalado {
            caminho: p.relativo.clone(),
            tamanho: p.tamanho,
            sha256: p.sha256.clone(),
        })
        .collect()
}

/// Confere que nenhum arquivo do plano cai em cima de algo que não é do programa.
fn conferir_conflitos(
    pasta: &Path,
    plano: &[Planejado],
    antigos: &HashSet<String>,
) -> Resultado<()> {
    for p in plano {
        let destino = caminho_no_disco(pasta, &p.relativo);
        conferir_sem_links(pasta, &destino)?;
        if destino.is_dir() {
            return Err(Erro::new(
                Codigo::ArquivoDoUsuario,
                "Há uma pasta onde o programa precisa colocar um arquivo. Mude de pasta ou mova a pasta.",
            )
            .em(&destino));
        }
        if destino.exists() && !antigos.contains(&p.relativo.to_lowercase()) {
            return Err(Erro::new(
                Codigo::ArquivoDoUsuario,
                "Já existe um arquivo seu no caminho do programa. Mude de pasta ou mova o arquivo.",
            )
            .em(&destino));
        }
    }
    Ok(())
}

fn primeiro_existente(pasta: &Path) -> PathBuf {
    let mut atual = pasta;
    while !atual.exists() {
        match atual.parent() {
            Some(p) => atual = p,
            None => break,
        }
    }
    atual.to_path_buf()
}

fn conferir_espaco(sistema: &dyn Sistema, pasta: &Path, total: u64) -> Resultado<()> {
    let base = primeiro_existente(pasta);
    let livre = sistema
        .espaco_livre(&base)
        .map_err(|e| Erro::windows("Não consegui ler o espaço livre do disco.", &e).em(&base))?;
    let preciso = local::espaco_necessario(total);
    if livre < preciso {
        return Err(Erro::new(
            Codigo::SemEspaco,
            format!(
                "Falta espaço no disco: são necessários {} MB livres e há {} MB.",
                preciso >> 20,
                livre >> 20
            ),
        )
        .em(pasta));
    }
    Ok(())
}

fn mesmo_caminho(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Recusa trocar um programa que está aberto. O próprio instalador (quando roda de dentro da
/// pasta) não conta.
fn conferir_em_uso(
    sistema: &dyn Sistema,
    pasta: &Path,
    copia: &Path,
    nomes: &[&str],
) -> Resultado<()> {
    for nome in nomes {
        let caminho = pasta.join(nome);
        if !caminho.is_file() {
            continue;
        }
        if *nome == NOME_INSTALADOR && mesmo_caminho(copia, &caminho) {
            continue;
        }
        let em_uso = sistema
            .programa_em_uso(&caminho)
            .map_err(|e| Erro::arquivo(&caminho, &e))?;
        if em_uso {
            return Err(Erro::new(
                Codigo::ProgramaEmUso,
                "Feche o Axiordos Arq e tente de novo.",
            )
            .em(&caminho));
        }
    }
    Ok(())
}

fn conferir_64_bits(sistema: &dyn Sistema) -> Resultado<()> {
    if sistema.windows_de_64_bits() {
        Ok(())
    } else {
        Err(Erro::new(
            Codigo::Versao,
            "Este programa precisa de um Windows de 64 bits.",
        ))
    }
}

/// Os atalhos que a instalação deve ter: o do Menu Iniciar e, se pedido, o da área de trabalho.
fn atalhos_do_escopo(escopo: Escopo, ambiente: &Ambiente, area: bool) -> Vec<PathBuf> {
    let atalhos = local::atalhos(escopo, ambiente);
    let mut lista: Vec<PathBuf> = atalhos.menu.into_iter().collect();
    if area {
        lista.extend(atalhos.area_de_trabalho);
    }
    lista
}

/// Confere os atalhos do registro lido: os que não são do programa saem da lista (nunca são
/// apagados), e o aviso vai para o relatório e para o registro de eventos.
fn conferir_atalhos_do_registro(m: &mut Motor, antigo: &mut Instalacao, ambiente: &Ambiente) {
    let mut avisos = Vec::new();
    antigo.conferir_atalhos(ambiente, &mut avisos);
    for aviso in avisos {
        m.registro.escrever(&aviso);
        m.avisos.push(aviso);
    }
}

/// Recusa instalar se a entrada do escopo em "Programas e Recursos" é de outra instalação que
/// ainda existe (a pasta dela tem `instalacao.json`). Entrada que aponta para uma pasta sem registro
/// é de uma instalação que já saiu, e pode ser trocada.
fn conferir_entrada_livre(sistema: &dyn Sistema, escopo: Escopo, pasta: &Path) -> Resultado<()> {
    let entrada = sistema
        .registro_ler(escopo)
        .map_err(|e| Erro::windows("Não consegui ler o registro do Windows.", &e))?;
    let Some(entrada) = entrada else {
        return Ok(());
    };
    if crate::sistema::mesmo_caminho(&entrada.pasta, &pasta.display().to_string()) {
        return Ok(());
    }
    let outra = PathBuf::from(&entrada.pasta);
    if matches!(Instalacao::ler(&outra), Ok(None)) {
        return Ok(());
    }
    Err(Erro::new(
        Codigo::Versao,
        format!(
            "Já há uma instalação do Axiordos Arq em {}. Use Atualizar ou Desinstalar nessa pasta.",
            outra.display()
        ),
    )
    .em(pasta))
}

/// Associa `.axarq` se a extensão estiver livre (ou já for nossa). Se for de outro programa, não
/// mexe e avisa.
fn associar_se_livre(
    m: &mut Motor,
    escopo: Escopo,
    programa: &Path,
) -> Resultado<Option<AssociacaoInstalada>> {
    let atual = m
        .ctx
        .sistema
        .associacao_ler(escopo)
        .map_err(|e| Erro::windows("Não consegui ler a associação de arquivos.", &e))?;
    match atual.as_deref() {
        None | Some(PROGID) => {
            let anterior = atual.filter(|v| v != PROGID);
            m.associacao_gravar(escopo, programa)?;
            Ok(Some(AssociacaoInstalada { anterior }))
        }
        Some(_) => {
            m.avisos.push(
                "A extensão .axarq já está associada a outro programa; não mudei a associação."
                    .to_string(),
            );
            Ok(None)
        }
    }
}

/// Instala o programa numa pasta vazia (ou que ainda não existe).
pub fn instalar(
    ctx: &mut Contexto,
    pedido: &PedidoInstalar,
    pacote: &mut Pacote,
    copia: &Path,
) -> Resultado<Relatorio> {
    let pasta = absoluta(&pedido.pasta)?;
    let ambiente = ctx.ambiente;
    // Antes de criar qualquer pasta: "Todos os usuários" só dentro de Arquivos de Programas.
    local::conferir_pasta_do_escopo(&pasta, pedido.escopo, ambiente)?;
    executar(ctx, &pasta, "instalar", |m| {
        m.etapa("Conferindo o computador", 0.0);
        let sistema = m.ctx.sistema;
        conferir_64_bits(sistema)?;
        conferir_sem_links(&pasta, &pasta)?;
        if Instalacao::ler(&pasta)?.is_some() {
            return Err(Erro::new(
                Codigo::Versao,
                "Esta pasta já tem uma instalação do Axiordos Arq. Use atualizar ou reparar.",
            )
            .em(&pasta));
        }
        conferir_entrada_livre(sistema, pedido.escopo, &pasta)?;
        // A trava do próprio instalador não conta como arquivo da pasta.
        if pasta.exists() && !diario::so_tem_a_trava(&pasta)? {
            return Err(Erro::new(
                Codigo::PastaOcupada,
                "Escolha uma pasta vazia: esta já tem arquivos.",
            )
            .em(&pasta));
        }
        let escolhidos = componentes_escolhidos(
            pacote,
            pedido.todos_componentes,
            &pedido.componentes_opcionais,
            &[],
            &[],
        );
        let plano = planejar(pacote, &escolhidos, copia)?;
        let total = total_do_plano(&plano);
        conferir_espaco(sistema, &pasta, total)?;
        conferir_conflitos(&pasta, &plano, &HashSet::new())?;
        let atalhos_pedidos = atalhos_do_escopo(pedido.escopo, ambiente, pedido.atalho_area);

        m.criar_pasta(&pasta)?;
        let preparados = m.extrair(pacote, &plano)?;
        m.etapa("Copiando arquivos", 0.5);
        for (p, preparado) in plano.iter().zip(&preparados) {
            let destino = caminho_no_disco(&pasta, &p.relativo);
            m.mover(preparado, &destino)?;
        }

        let versao = pacote.manifesto.versao.clone();
        m.etapa("Registrando no Windows", 0.7);
        let exe = pasta.join(NOME_PROGRAMA);
        m.registro_gravar(
            pedido.escopo,
            &RegistroPrograma::para(&pasta, &versao, kb(total)),
        )?;
        let associacao = if pedido.associar {
            associar_se_livre(m, pedido.escopo, &exe)?
        } else {
            None
        };

        m.etapa("Criando atalhos", 0.85);
        let mut atalhos = Vec::new();
        for caminho in atalhos_pedidos {
            if m.atalho_se_livre(caminho.clone(), &exe, &pasta)? {
                atalhos.push(caminho);
            }
        }

        let registro = Instalacao {
            formato: crate::instalacao::FORMATO_REGISTRO,
            produto: PRODUTO.to_string(),
            versao: versao.clone(),
            escopo: pedido.escopo,
            componentes: escolhidos,
            arquivos: registro_de_arquivos(&plano),
            atalhos,
            associacao,
        };
        m.etapa("Concluindo", 0.95);
        m.gravar_substituindo(&pasta.join(NOME_INSTALACAO), &registro.para_bytes())?;
        m.confirmar()?;
        m.finalizar(&[]);
        Ok(Resumo {
            mensagem: format!("{PRODUTO} {versao} instalado."),
            versao,
            arquivos: plano.len(),
        })
    })
}

/// Atualiza a instalação para o pacote dado, arquivo a arquivo. Só troca o que está no registro;
/// arquivo do usuário no caminho de um arquivo novo faz a atualização parar antes de começar.
pub fn atualizar(
    ctx: &mut Contexto,
    pedido: &PedidoAtualizar,
    pacote: &mut Pacote,
    copia: &Path,
) -> Resultado<Relatorio> {
    let pasta = absoluta(&pedido.pasta)?;
    let ambiente = ctx.ambiente;
    executar(ctx, &pasta, "atualizar", |m| {
        m.etapa("Conferindo o computador", 0.0);
        let sistema = m.ctx.sistema;
        conferir_64_bits(sistema)?;
        conferir_sem_links(&pasta, &pasta)?;
        let mut antigo = Instalacao::ler(&pasta)?.ok_or_else(|| sem_registro(&pasta))?;
        conferir_atalhos_do_registro(m, &mut antigo, ambiente);
        conferir_em_uso(sistema, &pasta, copia, &[NOME_PROGRAMA, NOME_INSTALADOR])?;
        let escolhidos = componentes_escolhidos(
            pacote,
            pedido.todos_componentes,
            &pedido.adicionar_componentes,
            &pedido.remover_componentes,
            &antigo.componentes,
        );
        let plano = planejar(pacote, &escolhidos, copia)?;
        let total = total_do_plano(&plano);
        let antigos: HashSet<String> = antigo
            .arquivos
            .iter()
            .map(|a| a.caminho.to_lowercase())
            .collect();
        conferir_conflitos(&pasta, &plano, &antigos)?;
        conferir_espaco(sistema, &pasta, total)?;
        let novos: HashSet<String> = plano.iter().map(|p| p.relativo.to_lowercase()).collect();
        // Componente instalado que este pacote não traz: fica no disco e no registro, e não sai.
        let mantidos =
            componentes_mantidos(pacote, &antigo.componentes, &pedido.remover_componentes);
        let guardados = arquivos_mantidos(&antigo, &mantidos);
        let total_guardados: u64 = guardados.iter().map(|a| a.tamanho).sum();
        let saem: Vec<ArquivoInstalado> = antigo
            .arquivos
            .iter()
            .filter(|a| !novos.contains(&a.caminho.to_lowercase()) && !guardados.contains(*a))
            .cloned()
            .collect();
        for id in &mantidos {
            m.avisos.push(texto_de_componente_mantido(id).to_string());
        }
        for a in &saem {
            conferir_sem_links(&pasta, &Instalacao::no_disco(&pasta, a))?;
        }

        m.etapa("Copiando arquivos", 0.05);
        let preparados = m.extrair(pacote, &plano)?;
        m.etapa("Trocando arquivos", 0.5);
        for (p, preparado) in plano.iter().zip(&preparados) {
            let destino = caminho_no_disco(&pasta, &p.relativo);
            m.tirar_do_lugar(&destino)?;
            m.mover(preparado, &destino)?;
        }
        for a in &saem {
            if e_projeto(&a.caminho) {
                m.avisos
                    .push(format!("Não mexi em {}: é um projeto seu.", a.caminho));
                continue;
            }
            let caminho = Instalacao::no_disco(&pasta, a);
            if caminho.is_file() {
                m.tirar_do_lugar(&caminho)?;
            }
        }

        let versao = pacote.manifesto.versao.clone();
        m.etapa("Registrando no Windows", 0.7);
        let exe = pasta.join(NOME_PROGRAMA);
        m.registro_gravar(
            antigo.escopo,
            &RegistroPrograma::para(&pasta, &versao, kb(total + total_guardados)),
        )?;
        if antigo.associacao.is_some() {
            let atual = m
                .ctx
                .sistema
                .associacao_ler(antigo.escopo)
                .map_err(|e| Erro::windows("Não consegui ler a associação de arquivos.", &e))?;
            if atual.is_none() || atual.as_deref() == Some(PROGID) {
                m.associacao_gravar(antigo.escopo, &exe)?;
            }
        }

        m.etapa("Criando atalhos", 0.85);
        let mut atalhos = Vec::new();
        // O da área de trabalho volta só se a instalação anterior já o tinha.
        let area = local::atalhos(antigo.escopo, ambiente).area_de_trabalho;
        let quer_area = area.as_ref().is_some_and(|a| antigo.atalhos.contains(a));
        for caminho in atalhos_do_escopo(antigo.escopo, ambiente, quer_area) {
            if caminho.exists() {
                if antigo.atalhos.contains(&caminho) {
                    atalhos.push(caminho);
                } else {
                    m.avisos.push(format!(
                        "Já existe um atalho em {}; deixei como está.",
                        caminho.display()
                    ));
                }
                continue;
            }
            if m.atalho_se_livre(caminho.clone(), &exe, &pasta)? {
                atalhos.push(caminho);
            }
        }

        let mut componentes_gravados = escolhidos;
        componentes_gravados.extend(mantidos.iter().cloned());
        let mut arquivos_gravados = registro_de_arquivos(&plano);
        arquivos_gravados.extend(guardados.iter().cloned());
        let registro = Instalacao {
            formato: crate::instalacao::FORMATO_REGISTRO,
            produto: PRODUTO.to_string(),
            versao: versao.clone(),
            escopo: antigo.escopo,
            componentes: componentes_gravados,
            arquivos: arquivos_gravados,
            atalhos,
            associacao: antigo.associacao.clone(),
        };
        m.etapa("Concluindo", 0.95);
        m.gravar_substituindo(&pasta.join(NOME_INSTALACAO), &registro.para_bytes())?;
        m.confirmar()?;
        let pastas = pastas_de(&pasta, &saem);
        m.finalizar(&pastas);
        Ok(Resumo {
            mensagem: format!("{PRODUTO} atualizado para a versão {versao}."),
            versao,
            arquivos: plano.len(),
        })
    })
}

/// As pastas que ficaram para trás quando arquivos saem, da mais funda para a mais rasa, e a
/// própria pasta de instalação por último (só sai se estiver vazia).
fn pastas_de(pasta: &Path, arquivos: &[ArquivoInstalado]) -> Vec<PathBuf> {
    let mut pastas: Vec<PathBuf> = Vec::new();
    for a in arquivos {
        let partes: Vec<&str> = a.caminho.split('/').collect();
        for i in (1..partes.len()).rev() {
            let dir = partes[..i]
                .iter()
                .fold(pasta.to_path_buf(), |acc, s| acc.join(s));
            if !pastas.contains(&dir) {
                pastas.push(dir);
            }
        }
    }
    pastas.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    pastas.push(pasta.to_path_buf());
    pastas
}

/// Confere cada arquivo do registro (tamanho e SHA-256) e repõe só o que falta ou mudou, com a
/// mesma cópia de segurança. Também repõe a entrada do registro do Windows e os atalhos, se
/// tiverem sumido.
pub fn reparar(
    ctx: &mut Contexto,
    pedido: &PedidoReparar,
    pacote: &mut Pacote,
    copia: &Path,
) -> Resultado<Relatorio> {
    let pasta = absoluta(&pedido.pasta)?;
    executar(ctx, &pasta, "reparar", |m| {
        m.etapa("Conferindo o computador", 0.0);
        let sistema = m.ctx.sistema;
        conferir_sem_links(&pasta, &pasta)?;
        let mut antigo = Instalacao::ler(&pasta)?.ok_or_else(|| sem_registro(&pasta))?;
        let ambiente = m.ctx.ambiente;
        conferir_atalhos_do_registro(m, &mut antigo, ambiente);
        if pacote.manifesto.versao != antigo.versao {
            return Err(Erro::new(
                Codigo::Versao,
                format!(
                    "O pacote é da versão {} e a instalação é da versão {}. Use atualizar.",
                    pacote.manifesto.versao, antigo.versao
                ),
            )
            .em(&pasta));
        }
        let (copia_tamanho, copia_sha256) = sha256_de_arquivo(copia)?;
        let mut conserto: Vec<Planejado> = Vec::new();
        // Arquivos de componente que este pacote não traz e que estão faltando ou mudados: ficam como estão.
        let mut deixados = 0usize;
        for a in &antigo.arquivos {
            let caminho = Instalacao::no_disco(&pasta, a);
            // Um projeto do usuário nunca é reposto nem tocado; um link no caminho recusa tudo.
            if e_projeto(&a.caminho) {
                continue;
            }
            conferir_sem_links(&pasta, &caminho)?;
            if caminho.is_dir() {
                return Err(Erro::new(
                    Codigo::ArquivoDoUsuario,
                    "Há uma pasta onde o programa tem um arquivo. Não mexi nela.",
                )
                .em(&caminho));
            }
            let integro = caminho.is_file()
                && sha256_de_arquivo(&caminho)
                    .map(|(tam, hash)| tam == a.tamanho && hash == a.sha256)
                    .unwrap_or(false);
            if integro {
                continue;
            }
            // Componente que este pacote não traz não tem de onde ser reposto: fica como está, com aviso.
            if pacote.arquivo_do_manifesto(&a.caminho).is_none()
                && componente_do_arquivo(&a.caminho)
                    .is_some_and(|id| !pacote.componentes().iter().any(|c| c.id == id))
            {
                m.avisos.push(format!(
                    "{} é de um componente que este instalador não traz; deixei como está.",
                    a.caminho
                ));
                deixados += 1;
                continue;
            }
            let fonte = if a.caminho == NOME_INSTALADOR {
                if copia_tamanho != a.tamanho || copia_sha256 != a.sha256 {
                    return Err(Erro::new(
                        Codigo::Versao,
                        "O conteúdo do pacote ou do instalador não é o da instalação. Use atualizar.",
                    )
                    .em(&a.caminho));
                }
                Fonte::Arquivo(copia.to_path_buf())
            } else {
                let do_pacote = pacote.arquivo_do_manifesto(&a.caminho).ok_or_else(|| {
                    Erro::new(
                        Codigo::PacoteInvalido,
                        format!("{} não está no manifesto", a.caminho),
                    )
                })?;
                if do_pacote.tamanho != a.tamanho || do_pacote.sha256 != a.sha256 {
                    return Err(Erro::new(
                        Codigo::Versao,
                        "O conteúdo do pacote ou do instalador não é o da instalação. Use atualizar.",
                    )
                    .em(&a.caminho));
                }
                Fonte::Pacote
            };
            conserto.push(Planejado {
                relativo: a.caminho.clone(),
                tamanho: a.tamanho,
                sha256: a.sha256.clone(),
                fonte,
            });
        }
        let esperado = RegistroPrograma::para(&pasta, &antigo.versao, antigo.tamanho_kb());
        let precisa_registro = sistema
            .registro_ler(antigo.escopo)
            .map_err(|e| Erro::windows("Não consegui ler o registro do Windows.", &e))?
            .as_ref()
            != Some(&esperado);
        let precisa_associacao = antigo.associacao.is_some()
            && sistema
                .associacao_ler(antigo.escopo)
                .map_err(|e| Erro::windows("Não consegui ler a associação de arquivos.", &e))?
                .is_none();
        let faltam_atalhos: Vec<PathBuf> = antigo
            .atalhos
            .iter()
            .filter(|a| !a.exists())
            .cloned()
            .collect();

        if conserto.is_empty()
            && !precisa_registro
            && !precisa_associacao
            && faltam_atalhos.is_empty()
        {
            m.confirmar()?;
            m.finalizar(&[]);
            let mensagem = if deixados == 0 {
                "Nada a reparar: os arquivos estão íntegros.".to_string()
            } else {
                format!(
                    "Nada a reparar: os arquivos que este instalador traz estão íntegros. Deixei como está {deixados} arquivo(s) de componente que ele não traz."
                )
            };
            return Ok(Resumo {
                mensagem,
                versao: antigo.versao.clone(),
                arquivos: 0,
            });
        }
        conferir_em_uso(
            sistema,
            &pasta,
            copia,
            &conserto
                .iter()
                .map(|p| p.relativo.as_str())
                .filter(|r| *r == NOME_PROGRAMA || *r == NOME_INSTALADOR)
                .collect::<Vec<_>>(),
        )?;
        let total = total_do_plano(&conserto);
        conferir_espaco(sistema, &pasta, total)?;

        m.criar_pasta(&pasta)?;
        let preparados = m.extrair(pacote, &conserto)?;
        m.etapa("Trocando arquivos", 0.5);
        for (p, preparado) in conserto.iter().zip(&preparados) {
            let destino = caminho_no_disco(&pasta, &p.relativo);
            m.tirar_do_lugar(&destino)?;
            m.mover(preparado, &destino)?;
        }
        m.etapa("Registrando no Windows", 0.75);
        if precisa_registro {
            m.registro_gravar(antigo.escopo, &esperado)?;
        }
        if precisa_associacao {
            m.associacao_gravar(antigo.escopo, &pasta.join(NOME_PROGRAMA))?;
        }
        m.etapa("Criando atalhos", 0.85);
        for caminho in &faltam_atalhos {
            m.atalho_se_livre(caminho.clone(), &pasta.join(NOME_PROGRAMA), &pasta)?;
        }
        m.confirmar()?;
        m.finalizar(&[]);
        let mut mensagem = format!("Reparado: {} arquivo(s) recuperado(s).", conserto.len());
        if deixados > 0 {
            mensagem.push_str(&format!(
                " Deixei como está {deixados} arquivo(s) de componente que este instalador não traz."
            ));
        }
        Ok(Resumo {
            mensagem,
            versao: antigo.versao.clone(),
            arquivos: conserto.len(),
        })
    })
}

/// Desinstala: remove só o que está no registro (nunca um `.axarq`), a entrada do Windows, a
/// associação e os atalhos. A pasta sai só se ficou vazia.
pub fn desinstalar(ctx: &mut Contexto, pedido: &PedidoDesinstalar) -> Resultado<Relatorio> {
    let pasta = absoluta(&pedido.pasta)?;
    let ambiente = ctx.ambiente;
    executar(ctx, &pasta, "desinstalar", |m| {
        m.etapa("Conferindo o computador", 0.0);
        let sistema = m.ctx.sistema;
        conferir_sem_links(&pasta, &pasta)?;
        let mut antigo = Instalacao::ler(&pasta)?.ok_or_else(|| sem_registro(&pasta))?;
        conferir_atalhos_do_registro(m, &mut antigo, ambiente);
        // O instalador que roda pode ser a própria cópia dentro da pasta: só o programa conta.
        conferir_em_uso(sistema, &pasta, Path::new(""), &[NOME_PROGRAMA])?;
        // Antes de mexer em qualquer coisa: um link no caminho de algum arquivo recusa tudo.
        for a in &antigo.arquivos {
            conferir_sem_links(&pasta, &Instalacao::no_disco(&pasta, a))?;
        }

        m.etapa("Removendo arquivos", 0.2);
        let mut removidos = Vec::new();
        for a in &antigo.arquivos {
            if e_projeto(&a.caminho) {
                m.avisos
                    .push(format!("Não mexi em {}: é um projeto seu.", a.caminho));
                continue;
            }
            let caminho = Instalacao::no_disco(&pasta, a);
            if !caminho.is_file() {
                continue;
            }
            m.tirar_do_lugar(&caminho)?;
            removidos.push(a.clone());
        }

        m.etapa("Registrando no Windows", 0.6);
        // A entrada e a associação só saem se apontam para esta pasta; se são de outra instalação,
        // ficam (e o aviso diz isso).
        let programa = pasta.join(NOME_PROGRAMA);
        let entrada_e_nossa = sistema
            .registro_e_nosso(antigo.escopo, &pasta)
            .map_err(|e| Erro::windows("Não consegui ler o registro do Windows.", &e))?;
        if entrada_e_nossa {
            m.registro_remover(antigo.escopo)?;
        } else if sistema
            .registro_ler(antigo.escopo)
            .map_err(|e| Erro::windows("Não consegui ler o registro do Windows.", &e))?
            .is_some()
        {
            m.avisos.push(
                "A entrada em Programas e Recursos é de outra instalação; deixei como está."
                    .to_string(),
            );
        }
        if let Some(assoc) = &antigo.associacao {
            let associacao_e_nossa = sistema
                .associacao_e_nossa(antigo.escopo, &programa)
                .map_err(|e| Erro::windows("Não consegui ler a associação de arquivos.", &e))?;
            if associacao_e_nossa {
                m.associacao_restaurar(antigo.escopo, &programa, assoc.anterior.as_deref())?;
            } else {
                m.avisos.push(
                    "A associação de .axarq aponta para outro programa; deixei como está."
                        .to_string(),
                );
            }
        }
        m.etapa("Concluindo", 0.8);
        m.tirar_do_lugar(&pasta.join(NOME_INSTALACAO))?;
        // Os atalhos saem depois do último passo e logo antes da confirmação. Uma queda antes da
        // confirmação desfaz os arquivos e o registro, e um reparo repõe os atalhos que faltarem;
        // depois da confirmação nenhum atalho fica órfão.
        m.etapa("Removendo atalhos", 0.78);
        for atalho in &antigo.atalhos {
            // `is_file` segue links: aqui só sai um arquivo comum, sem link.
            if fs::symlink_metadata(atalho).is_ok_and(|meta| meta.is_file() && !e_link(&meta)) {
                fs::remove_file(atalho).map_err(|e| Erro::arquivo(atalho, &e))?;
            }
        }
        m.confirmar()?;

        // Depois da confirmação não há mais volta: o que sobra é best-effort.
        m.etapa("Concluindo", 0.95);
        if pedido.apagar_config {
            limpar_configuracao(ambiente, &mut m.avisos);
        }
        let pastas = pastas_de(&pasta, &removidos);
        m.finalizar(&pastas);
        if pasta.exists() && !diario::so_tem_a_trava(&pasta)? {
            m.avisos.push(format!(
                "A pasta {} ficou com arquivos que não são do programa; mantive a pasta.",
                pasta.display()
            ));
        }
        Ok(Resumo {
            mensagem: format!(
                "{PRODUTO} desinstalado. {} arquivo(s) removido(s).",
                removidos.len()
            ),
            versao: antigo.versao.clone(),
            arquivos: removidos.len(),
        })
    })
}

/// Apaga a configuração do usuário, menos os `.axarq`, e as pastas que ficarem vazias.
fn limpar_configuracao(ambiente: &Ambiente, avisos: &mut Vec<String>) {
    let Some(pasta) = local::pasta_de_configuracao(ambiente) else {
        return;
    };
    if !pasta.is_dir() {
        return;
    }
    apagar_configuracao(&pasta, avisos);
    let _ = fs::remove_dir(&pasta);
}

fn apagar_configuracao(dir: &Path, avisos: &mut Vec<String>) {
    let Ok(entradas) = fs::read_dir(dir) else {
        avisos.push(format!("Não consegui ler a pasta {}", dir.display()));
        return;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        let Ok(meta) = fs::symlink_metadata(&caminho) else {
            continue;
        };
        if meta.is_dir() {
            apagar_configuracao(&caminho, avisos);
            let _ = fs::remove_dir(&caminho);
        } else if meta.is_file() {
            let projeto = caminho
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("axarq"));
            if !projeto && let Err(e) = fs::remove_file(&caminho) {
                avisos.push(format!("Não consegui apagar {}: {e}", caminho.display()));
            }
        }
    }
}
