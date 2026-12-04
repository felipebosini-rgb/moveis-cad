//! O documento aberto: caminho, trava, arquivo de recuperação e identificadores. É a API que
//! a interface usa para criar, abrir, salvar, salvar como, registrar transações, recuperar e
//! soltar a trava.
//!
//! O [`Projeto`] em si fica com quem chama (é ele que faz as transações e o desfazer): o
//! documento recebe o projeto para salvar e recebe cada [`Registro`] efetivamente aplicado
//! (transação, desfazer, refazer) em [`Documento::registrar`].

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use modelo::{Projeto, Recurso, Registro, Uuid};

use crate::ambiente::{Identidade, Relogio, RelogioSistema};
use crate::conteiner_zip::ConteinerZip;
use crate::data::DataHora;
use crate::disco;
use crate::erro::{Erro, ErroPacote, Operacao, PassoGravacao};
use crate::pacote::{Conteiner, Limites, Manifesto, NOME_FORMATO, Pacote, montar_entradas};
use crate::recuperacao::{
    self, Cabecalho, Diario, SituacaoRecuperacao, caminho_da_recuperacao,
    caminho_da_recuperacao_sem_arquivo, mover_de_lado,
};
use crate::recursos::{nome_do_recurso, recurso_de_bytes};
use crate::trava::{Aviso, Obtencao, Trava, TravaAlheia, caminho_da_trava, com_sufixo};

/// Extensão do arquivo de projeto, sem ponto. **Provisória**: a escolha final está com o
/// dono do produto; trocar aqui troca em todo lugar.
pub const EXTENSAO: &str = "axarq";

/// Configuração do pacote `arquivo`. Os testes trocam o relógio, a identidade e o
/// contêiner.
#[derive(Clone, Debug)]
pub struct Configuracao {
    /// O contêiner que junta as entradas num arquivo ([`ConteinerZip`] em [`padrao`](Self::padrao)).
    pub conteiner: Arc<dyn Conteiner>,
    /// Limites ao abrir.
    pub limites: Limites,
    pub relogio: Arc<dyn Relogio>,
    /// Quem abre (vai para a trava).
    pub identidade: Identidade,
    /// Versão do programa, gravada no manifesto.
    pub versao_programa: String,
    /// Pasta dos arquivos de recuperação; `None` = ao lado do projeto.
    pub pasta_recuperacao: Option<PathBuf>,
    /// Intervalo mínimo entre sincronizações do arquivo de recuperação (padrão 2 s).
    pub intervalo_sincronizacao: Duration,
    /// Sinal de vida mais velho que isto marca a trava como provavelmente abandonada
    /// (padrão 5 min).
    pub limite_abandono: Duration,
}

impl Default for Configuracao {
    fn default() -> Self {
        Self::padrao()
    }
}

impl Configuracao {
    /// A configuração do produto: contêiner [`ConteinerZip`], relógio e identidade do
    /// sistema. A interface usa esta; os testes usam [`nova`](Self::nova) com outro
    /// contêiner.
    pub fn padrao() -> Self {
        Self::nova(Arc::new(ConteinerZip))
    }

    /// Configuração padrão com o contêiner dado: relógio e identidade do sistema, versão do
    /// programa deste pacote, recuperação ao lado do projeto.
    pub fn nova(conteiner: Arc<dyn Conteiner>) -> Self {
        Configuracao {
            conteiner,
            limites: Limites::default(),
            relogio: Arc::new(RelogioSistema),
            identidade: Identidade::do_sistema(),
            versao_programa: env!("CARGO_PKG_VERSION").to_owned(),
            pasta_recuperacao: None,
            intervalo_sincronizacao: Duration::from_secs(2),
            limite_abandono: Duration::from_secs(5 * 60),
        }
    }

    fn agora(&self) -> DataHora {
        DataHora::de_system_time(self.relogio.agora())
    }
}

/// Projeto aberto com sucesso.
#[derive(Debug)]
pub struct Aberto {
    pub documento: Documento,
    /// O projeto como está gravado (a recuperação, se houver, ainda não foi aplicada).
    pub projeto: Projeto,
    pub recuperacao: SituacaoRecuperacao,
    pub avisos: Vec<Aviso>,
}

/// Resultado de abrir para edição.
#[derive(Debug)]
pub enum Abertura {
    Aberto(Box<Aberto>),
    /// Outra sessão está com o projeto. A interface oferece
    /// [`Documento::abrir_somente_leitura`] ou [`Documento::assumir_trava`].
    Travado(TravaAlheia),
}

/// Recuperação encontrada ao abrir, à espera de aplicar ou descartar.
#[derive(Debug)]
struct Pendente {
    registros: Vec<Registro>,
}

/// O documento aberto. Ver o módulo.
#[derive(Debug)]
pub struct Documento {
    cfg: Configuracao,
    /// Identificador desta sessão: o `id_sessao` da trava (novo a cada abertura).
    id_sessao: Uuid,
    caminho: Option<PathBuf>,
    somente_leitura: bool,
    trava: Option<Trava>,
    id_projeto: Uuid,
    criado_em: DataHora,
    /// A gravação de onde o projeto em memória partiu (`None` sem arquivo).
    id_gravacao: Option<Uuid>,
    miniatura: Option<Vec<u8>>,
    recursos: BTreeMap<String, Vec<u8>>,
    /// Projeto sem arquivo: pasta da recuperação e o projeto de partida.
    pasta_sem_arquivo: Option<PathBuf>,
    base_sem_arquivo: Option<Projeto>,
    diario: Option<Diario>,
    pendente: Option<Pendente>,
    /// Uma escrita na recuperação falhou: as alterações seguintes não estão protegidas.
    interrompido: bool,
    alterado: bool,
    #[cfg(test)]
    pub(crate) falhar_em: Option<PassoGravacao>,
}

impl Documento {
    fn vazio(cfg: Configuracao, id_projeto: Uuid, criado_em: DataHora) -> Self {
        Documento {
            cfg,
            id_sessao: Uuid::new_v4(),
            caminho: None,
            somente_leitura: false,
            trava: None,
            id_projeto,
            criado_em,
            id_gravacao: None,
            miniatura: None,
            recursos: BTreeMap::new(),
            pasta_sem_arquivo: None,
            base_sem_arquivo: None,
            diario: None,
            pendente: None,
            interrompido: false,
            alterado: false,
            #[cfg(test)]
            falhar_em: None,
        }
    }

    /// Documento de um projeto novo, ainda sem arquivo. A recuperação vai para
    /// `pasta_recuperacao/<id do projeto>.recuperacao` e já guarda `projeto` como ponto de
    /// partida (por isso é criada aqui).
    pub fn novo(
        projeto: &Projeto,
        cfg: Configuracao,
        pasta_recuperacao: &Path,
    ) -> Result<Documento, Erro> {
        let agora = cfg.agora();
        let mut doc = Documento::vazio(cfg, Uuid::new_v4(), agora);
        doc.pasta_sem_arquivo = Some(pasta_recuperacao.to_owned());
        doc.base_sem_arquivo = Some(projeto.clone());
        doc.iniciar_diario(&[])?;
        Ok(doc)
    }

    /// Abre para edição: obtém a trava, lê o arquivo e procura recuperação.
    pub fn abrir(caminho: &Path, cfg: Configuracao) -> Result<Abertura, Erro> {
        let obtencao = Trava::obter(
            &caminho_da_trava(caminho),
            Uuid::new_v4(),
            &cfg.identidade,
            &cfg.relogio,
            cfg.limite_abandono,
        )?;
        Self::depois_da_trava(caminho, cfg, obtencao)
    }

    fn depois_da_trava(
        caminho: &Path,
        cfg: Configuracao,
        obtencao: Obtencao,
    ) -> Result<Abertura, Erro> {
        match obtencao {
            Obtencao::Alheia(a) => Ok(Abertura::Travado(a)),
            Obtencao::Obtida(trava, avisos) => {
                let aberto = Self::abrir_com_trava(caminho, cfg, trava, avisos)?;
                Ok(Abertura::Aberto(Box::new(aberto)))
            }
        }
    }

    /// Assume a trava de outra sessão (pedido explícito do usuário) e abre para edição.
    /// Recusa com [`Erro::TravaMudou`] se a trava não for mais a que foi mostrada. Se outra
    /// sessão assumiu antes, devolve [`Abertura::Travado`] com os dados do vencedor. A sessão
    /// que perdeu a trava descobre ao renovar a trava ou ao tentar salvar.
    pub fn assumir_trava(
        caminho: &Path,
        mostrada: &TravaAlheia,
        cfg: Configuracao,
    ) -> Result<Abertura, Erro> {
        let obtencao = Trava::assumir(
            &caminho_da_trava(caminho),
            mostrada,
            Uuid::new_v4(),
            &cfg.identidade,
            &cfg.relogio,
            cfg.limite_abandono,
        )?;
        Self::depois_da_trava(caminho, cfg, obtencao)
    }

    /// Abre só para leitura: não cria trava, não lê nem grava recuperação, e recusa salvar
    /// no mesmo caminho ("salvar como" em outro caminho funciona e passa a editar lá).
    pub fn abrir_somente_leitura(caminho: &Path, cfg: Configuracao) -> Result<Aberto, Erro> {
        let pacote = ler_pacote(caminho, &cfg)?;
        let avisos = avisos_do_pacote(&pacote);
        let mut doc =
            Documento::vazio(cfg, pacote.manifesto.id_projeto, pacote.manifesto.criado_em);
        doc.caminho = Some(caminho.to_owned());
        doc.somente_leitura = true;
        doc.id_gravacao = Some(pacote.manifesto.id_gravacao);
        doc.miniatura = pacote.miniatura;
        doc.recursos = pacote.recursos;
        Ok(Aberto {
            documento: doc,
            projeto: pacote.projeto,
            recuperacao: SituacaoRecuperacao::Nenhuma,
            avisos,
        })
    }

    /// Abre a recuperação de um projeto que nunca foi gravado (achada com
    /// [`listar_recuperacoes_sem_arquivo`](crate::listar_recuperacoes_sem_arquivo)). O
    /// projeto devolvido é o de partida; a recuperação fica pendente.
    pub fn abrir_recuperacao_sem_arquivo(
        arquivo_recuperacao: &Path,
        cfg: Configuracao,
    ) -> Result<Aberto, Erro> {
        let invalida = |motivo: &str| Erro::RecuperacaoInvalida {
            caminho: arquivo_recuperacao.to_owned(),
            motivo: motivo.to_owned(),
        };
        let bytes = fs::read(arquivo_recuperacao)
            .map_err(|e| Erro::io(Operacao::Ler, arquivo_recuperacao, e))?;
        let lida = recuperacao::ler(&bytes);
        let cabecalho = lida
            .cabecalho
            .ok_or_else(|| invalida("cabeçalho ilegível"))?;
        let (None, Some(base)) = (cabecalho.id_gravacao, cabecalho.projeto_base) else {
            return Err(invalida("não é de projeto sem arquivo"));
        };
        let pasta = arquivo_recuperacao
            .parent()
            .ok_or_else(|| invalida("sem pasta"))?;
        if caminho_da_recuperacao_sem_arquivo(pasta, cabecalho.id_projeto) != arquivo_recuperacao {
            return Err(invalida("o nome não confere com o projeto"));
        }
        let mut doc = Documento::vazio(cfg, cabecalho.id_projeto, cabecalho.criado_em);
        doc.pasta_sem_arquivo = Some(pasta.to_owned());
        doc.base_sem_arquivo = Some(base.clone());
        let passos = lida.registros.len();
        doc.pendente = Some(Pendente {
            registros: lida.registros,
        });
        Ok(Aberto {
            documento: doc,
            projeto: base,
            recuperacao: SituacaoRecuperacao::Disponivel {
                passos,
                problema: lida.problema,
            },
            avisos: Vec::new(),
        })
    }

    fn abrir_com_trava(
        caminho: &Path,
        cfg: Configuracao,
        trava: Trava,
        avisos: Vec<Aviso>,
    ) -> Result<Aberto, Erro> {
        // Lido depois de travar: ninguém grava no meio. Se falhar, a trava é solta no `Drop`.
        let pacote = ler_pacote(caminho, &cfg)?;
        let mut avisos = avisos;
        avisos.extend(avisos_do_pacote(&pacote));
        let mut doc =
            Documento::vazio(cfg, pacote.manifesto.id_projeto, pacote.manifesto.criado_em);
        doc.caminho = Some(caminho.to_owned());
        doc.id_sessao = trava.dados().id_sessao;
        doc.trava = Some(trava);
        doc.id_gravacao = Some(pacote.manifesto.id_gravacao);
        doc.miniatura = pacote.miniatura;
        doc.recursos = pacote.recursos;
        let recuperacao = doc.examinar_recuperacao()?;
        Ok(Aberto {
            documento: doc,
            projeto: pacote.projeto,
            recuperacao,
            avisos,
        })
    }

    /// Procura o arquivo de recuperação do arquivo recém-aberto.
    fn examinar_recuperacao(&mut self) -> Result<SituacaoRecuperacao, Erro> {
        let Some(caminho) = self.caminho_recuperacao() else {
            return Ok(SituacaoRecuperacao::Nenhuma);
        };
        let bytes = match fs::read(&caminho) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(SituacaoRecuperacao::Nenhuma);
            }
            Err(e) => return Err(Erro::io(Operacao::Ler, &caminho, e)),
        };
        if bytes.is_empty() {
            remover(self.cfg.relogio.as_ref(), &caminho)?;
            return Ok(SituacaoRecuperacao::Nenhuma);
        }
        let lida = recuperacao::ler(&bytes);
        let confere = lida
            .cabecalho
            .as_ref()
            .is_some_and(|c| c.id_projeto == self.id_projeto && c.id_gravacao == self.id_gravacao);
        if !confere {
            let movido_para = mover_de_lado(
                self.cfg.relogio.as_ref(),
                &caminho,
                "antiga",
                self.cfg.agora(),
            )?;
            return Ok(SituacaoRecuperacao::DeOutraGravacao {
                id_projeto: lida.cabecalho.as_ref().map(|c| c.id_projeto),
                id_gravacao: lida.cabecalho.and_then(|c| c.id_gravacao),
                movido_para,
            });
        }
        let nada = lida.registros.is_empty()
            && matches!(
                lida.problema,
                None | Some(recuperacao::ProblemaRecuperacao::UltimaLinhaCortada)
            );
        if nada {
            remover(self.cfg.relogio.as_ref(), &caminho)?;
            return Ok(SituacaoRecuperacao::Nenhuma);
        }
        let passos = lida.registros.len();
        self.pendente = Some(Pendente {
            registros: lida.registros,
        });
        Ok(SituacaoRecuperacao::Disponivel {
            passos,
            problema: lida.problema,
        })
    }

    /// Caminho do arquivo de recuperação deste documento (`None` só para leitura).
    pub fn caminho_recuperacao(&self) -> Option<PathBuf> {
        if self.somente_leitura {
            return None;
        }
        match (&self.caminho, &self.pasta_sem_arquivo) {
            (Some(c), _) => Some(caminho_da_recuperacao(
                c,
                self.cfg.pasta_recuperacao.as_deref(),
            )),
            (None, Some(p)) => Some(caminho_da_recuperacao_sem_arquivo(p, self.id_projeto)),
            (None, None) => None,
        }
    }

    pub fn caminho(&self) -> Option<&Path> {
        self.caminho.as_deref()
    }
    pub fn somente_leitura(&self) -> bool {
        self.somente_leitura
    }
    pub fn id_projeto(&self) -> Uuid {
        self.id_projeto
    }
    /// A gravação de onde o projeto em memória partiu (`None` se nunca foi gravado).
    pub fn id_gravacao(&self) -> Option<Uuid> {
        self.id_gravacao
    }
    pub fn criado_em(&self) -> DataHora {
        self.criado_em
    }
    /// Se houve alteração desde a última gravação (ou abertura).
    pub fn alterado(&self) -> bool {
        self.alterado
    }
    /// Quantos passos de recuperação esperam aplicar ou descartar.
    pub fn recuperacao_pendente(&self) -> Option<usize> {
        self.pendente.as_ref().map(|p| p.registros.len())
    }
    /// Se o salvamento automático foi interrompido por erro (até a próxima gravação).
    pub fn recuperacao_interrompida(&self) -> bool {
        self.interrompido
    }
    /// Os dados da trava desta sessão (`None` só para leitura ou sem arquivo).
    pub fn trava(&self) -> Option<&crate::DadosTrava> {
        self.trava.as_ref().map(Trava::dados)
    }
    pub fn configuracao(&self) -> &Configuracao {
        &self.cfg
    }
    pub fn miniatura(&self) -> Option<&[u8]> {
        self.miniatura.as_deref()
    }
    /// Troca a miniatura (PNG) gravada na próxima gravação.
    pub fn definir_miniatura(&mut self, png: Option<Vec<u8>>) {
        self.miniatura = png;
    }
    /// Recursos em memória, pelo nome (`<hash>.<ext>`): os lidos do arquivo (com o hash
    /// conferido, só os que a tabela cita) e os adicionados nesta sessão. São gravados de
    /// volta na gravação, os que a tabela `recursos` do projeto cita.
    pub fn recursos(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.recursos
    }

    /// Adiciona um recurso novo (textura, malha) a partir do conteúdo: calcula o SHA-256 e
    /// devolve o [`Recurso`] pronto, que o chamador insere na tabela `recursos` por
    /// transação (e entrega o registro a [`registrar`](Self::registrar)). Só entra na
    /// gravação depois que uma linha da tabela o cita. O mesmo conteúdo duas vezes é um
    /// recurso só (use [`procurar_recurso`](crate::procurar_recurso) antes de inserir uma
    /// linha nova).
    ///
    /// Atenção: os bytes de um recurso adicionado ainda não gravado não vão para o arquivo
    /// de recuperação (só o registro da linha da tabela vai).
    pub fn adicionar_recurso(
        &mut self,
        bytes: Vec<u8>,
        extensao: &str,
        nome_original: &str,
    ) -> Result<Recurso, Erro> {
        let limite = self.cfg.limites.max_entrada;
        if bytes.len() as u64 > limite {
            return Err(ErroPacote::EntradaGrande {
                nome: nome_original.to_owned(),
                limite,
            }
            .into());
        }
        let recurso = recurso_de_bytes(&bytes, extensao, nome_original)?;
        self.recursos
            .entry(nome_do_recurso(&recurso))
            .or_insert(bytes);
        Ok(recurso)
    }

    /// Registra no arquivo de recuperação um registro **efetivamente aplicado** ao projeto
    /// (de uma transação, de um desfazer ou de um refazer), na ordem em que foram aplicados.
    /// Escreve na hora; sincroniza com o disco no máximo a cada intervalo configurado.
    ///
    /// Para desfazer e refazer, entregue o registro que [`modelo::Historico::desfazer`] e
    /// [`modelo::Historico::refazer`] devolvem (o efetivamente aplicado, não o passo
    /// guardado no histórico); para uma transação, o registro que `Projeto::transacao`
    /// devolve.
    ///
    /// Só leitura: só marca como alterado. Com recuperação pendente:
    /// [`Erro::RecuperacaoPendente`]. Se uma escrita falhar, as seguintes devolvem
    /// [`Erro::RecuperacaoInterrompida`] até a próxima gravação (o registro perdido
    /// quebraria a sequência).
    pub fn registrar(&mut self, registro: &Registro) -> Result<(), Erro> {
        if registro.e_vazio() {
            return Ok(());
        }
        self.alterado = true;
        if self.somente_leitura {
            return Ok(());
        }
        if self.pendente.is_some() {
            return Err(Erro::RecuperacaoPendente);
        }
        if self.interrompido {
            return Err(Erro::RecuperacaoInterrompida);
        }
        if self.diario.is_none()
            && let Err(e) = self.iniciar_diario(&[])
        {
            self.interrompido = true;
            return Err(e);
        }
        let Some(diario) = &mut self.diario else {
            return Ok(());
        };
        diario.registrar(registro).inspect_err(|_| {
            self.interrompido = true;
            self.diario = None;
        })
    }

    /// Sincroniza a recuperação com o disco se o intervalo venceu. O programa chama de
    /// tempos em tempos (por exemplo junto com [`renovar_trava`](Self::renovar_trava)), para
    /// a última alteração não ficar sem sincronizar.
    pub fn sincronizar_se_vencido(&mut self) -> Result<(), Erro> {
        match &mut self.diario {
            Some(d) => d.sincronizar_se_vencido(),
            None => Ok(()),
        }
    }

    /// Atualiza o sinal de vida da trava (o programa chama a cada minuto). Recusa com
    /// [`Erro::TravaPerdida`] se outra sessão assumiu.
    ///
    /// Trava perdida também para o salvamento automático desta sessão (o arquivo de
    /// recuperação ao lado do projeto passa a ser de quem assumiu): as alterações daqui em
    /// diante só ficam protegidas com "salvar como" em outro caminho.
    pub fn renovar_trava(&mut self) -> Result<(), Erro> {
        let resultado = match &mut self.trava {
            Some(t) => t.renovar(),
            None => Ok(()),
        };
        if let Err(Erro::TravaPerdida { .. }) = &resultado {
            self.perdeu_a_trava();
        }
        resultado
    }

    fn perdeu_a_trava(&mut self) {
        if let Some(t) = &mut self.trava {
            t.perdida();
        }
        self.diario = None;
        self.interrompido = true;
    }

    /// Aplica a recuperação pendente ao projeto, passo a passo, por
    /// [`Projeto::aplicar`] (com a validação normal). Se um passo não aplicar, para ali: os
    /// anteriores ficam aplicados e o erro diz qual passo falhou; o arquivo original fica
    /// guardado de lado (`.nao-aplicada-<data>`).
    ///
    /// O arquivo de recuperação é regravado com os passos aplicados, para continuar
    /// protegendo o que ainda não foi salvo. Em erro de disco, o projeto não muda e a
    /// recuperação continua pendente.
    pub fn aplicar_recuperacao(&mut self, projeto: &mut Projeto) -> Result<usize, Erro> {
        let pendente = self.pendente.take().ok_or(Erro::SemRecuperacao)?;
        let mut copia = projeto.clone();
        let mut aplicados = Vec::new();
        let mut falha = None;
        for (i, r) in pendente.registros.iter().enumerate() {
            match copia.aplicar(r) {
                Ok(feito) => aplicados.push(feito),
                Err(e) => {
                    falha = Some((i + 1, e));
                    break;
                }
            }
        }
        let arquivos = (|| {
            if falha.is_some()
                && let Some(c) = self.caminho_recuperacao()
                && c.exists()
            {
                mover_de_lado(
                    self.cfg.relogio.as_ref(),
                    &c,
                    "nao-aplicada",
                    self.cfg.agora(),
                )?;
            }
            self.iniciar_diario(&aplicados)
        })();
        if let Err(e) = arquivos {
            self.pendente = Some(pendente);
            return Err(e);
        }
        *projeto = copia;
        if !aplicados.is_empty() {
            self.alterado = true;
        }
        match falha {
            Some((passo, erro)) => Err(Erro::RegistroNaoAplicou {
                passo,
                aplicados: aplicados.len(),
                erro: Box::new(erro),
            }),
            None => Ok(aplicados.len()),
        }
    }

    /// Descarta a recuperação pendente: o arquivo é renomeado de lado
    /// (`.descartada-<data>`), nunca apagado.
    pub fn descartar_recuperacao(&mut self) -> Result<(), Erro> {
        let pendente = self.pendente.take().ok_or(Erro::SemRecuperacao)?;
        if let Some(c) = self.caminho_recuperacao()
            && c.exists()
            && let Err(e) = mover_de_lado(
                self.cfg.relogio.as_ref(),
                &c,
                "descartada",
                self.cfg.agora(),
            )
        {
            self.pendente = Some(pendente);
            return Err(e);
        }
        Ok(())
    }

    /// Grava no caminho atual. Ver [`salvar_como`](Self::salvar_como) para os passos.
    pub fn salvar(&mut self, projeto: &Projeto) -> Result<(), Erro> {
        if self.somente_leitura {
            return Err(Erro::SomenteLeitura);
        }
        let caminho = self.caminho.clone().ok_or(Erro::SemCaminho)?;
        if self.pendente.is_some() {
            return Err(Erro::RecuperacaoPendente);
        }
        let trava = self.trava.take();
        let resultado = match &trava {
            Some(t) => self.gravar(&caminho, projeto, t),
            None => Err(Erro::Gravacao {
                passo: PassoGravacao::ConferirTrava,
                causa: Box::new(Erro::TravaPerdida { dono: None }),
            }),
        };
        self.trava = trava;
        if let Err(Erro::Gravacao { causa, .. }) = &resultado
            && matches!(**causa, Erro::TravaPerdida { .. })
        {
            self.perdeu_a_trava();
        }
        resultado
    }

    /// Grava em outro caminho e passa a editar lá: cria a trava no destino, grava, e só
    /// então solta a trava antiga e apaga a recuperação antiga. Destino aberto por outra
    /// sessão: [`Erro::DestinoTravado`]. Mesmo caminho: é [`salvar`](Self::salvar) (e só
    /// leitura recusa).
    ///
    /// # Passos da gravação
    ///
    /// 1. Confere que a trava ainda é desta sessão.
    /// 2. Grava num temporário na mesma pasta e sincroniza com o disco.
    /// 3. Reabre o temporário e confere (entradas iguais, manifesto e projeto lidos iguais).
    /// 4. Copia o arquivo atual para `<arquivo>.bak`.
    /// 5. Troca o temporário pelo definitivo com `rename` (e sincroniza a pasta, no Unix).
    /// 6. Inicia o arquivo de recuperação novo.
    ///
    /// Falha em 1 a 5: o definitivo anterior fica intacto e o temporário é apagado. Falha em
    /// 6: o definitivo já é o novo ([`PassoGravacao::definitivo_ja_gravado`]) e as próximas
    /// alterações ficam sem salvamento automático até a próxima gravação.
    pub fn salvar_como(&mut self, destino: &Path, projeto: &Projeto) -> Result<Vec<Aviso>, Erro> {
        if self.pendente.is_some() {
            return Err(Erro::RecuperacaoPendente);
        }
        if let Some(atual) = &self.caminho
            && mesmo_arquivo(atual, destino)
        {
            return self.salvar(projeto).map(|()| Vec::new());
        }
        let (trava, avisos) = match Trava::obter(
            &caminho_da_trava(destino),
            self.id_sessao,
            &self.cfg.identidade,
            &self.cfg.relogio,
            self.cfg.limite_abandono,
        )? {
            Obtencao::Obtida(t, a) => (t, a),
            Obtencao::Alheia(a) => return Err(Erro::DestinoTravado(Box::new(a))),
        };
        let recuperacao_antiga = self.caminho_recuperacao();
        let resultado = self.gravar(destino, projeto, &trava);
        let gravou = match &resultado {
            Ok(()) => true,
            Err(e) => e
                .passo_gravacao()
                .is_some_and(PassoGravacao::definitivo_ja_gravado),
        };
        if !gravou {
            // A trava nova é solta no `Drop`; o documento continua como estava.
            return resultado.map(|()| Vec::new());
        }
        if let Some(antiga) = self.trava.replace(trava) {
            antiga.soltar();
        }
        if let Some(antiga) = recuperacao_antiga
            && Some(&antiga) != self.caminho_recuperacao().as_ref()
        {
            disco::remover_sem_erro(self.cfg.relogio.as_ref(), &antiga);
        }
        resultado.map(|()| avisos)
    }

    /// Os seis passos da gravação. Ver [`salvar_como`](Self::salvar_como).
    fn gravar(&mut self, destino: &Path, projeto: &Projeto, trava: &Trava) -> Result<(), Erro> {
        let falhou = |passo: PassoGravacao| {
            move |causa: Erro| Erro::Gravacao {
                passo,
                causa: Box::new(causa),
            }
        };

        // 1. A trava ainda é nossa.
        trava
            .conferir()
            .and_then(|()| self.injetar(PassoGravacao::ConferirTrava, destino))
            .map_err(falhou(PassoGravacao::ConferirTrava))?;

        let manifesto = Manifesto {
            formato: NOME_FORMATO.into(),
            versao_formato: modelo::VERSAO_FORMATO,
            versao_programa: self.cfg.versao_programa.clone(),
            criado_em: self.criado_em,
            gravado_em: self.cfg.agora(),
            id_projeto: self.id_projeto,
            id_gravacao: Uuid::new_v4(),
        };
        let pasta = destino.parent().unwrap_or(Path::new("."));
        let nome = destino.file_name().unwrap_or_default().to_string_lossy();
        let temporario = pasta.join(format!(".{nome}.{}.tmp", Uuid::new_v4().simple()));
        let limpar = |e: Erro| {
            disco::remover_sem_erro(self.cfg.relogio.as_ref(), &temporario);
            e
        };

        // 2. Temporário na mesma pasta, sincronizado.
        let entradas = montar_entradas(
            &manifesto,
            projeto,
            self.miniatura.as_deref(),
            &self.recursos,
        )
        .map_err(Erro::from)
        .and_then(|entradas| {
            self.escrever_temporario(&temporario, &entradas)?;
            self.injetar(PassoGravacao::GravarTemporario, &temporario)?;
            Ok(entradas)
        })
        .map_err(limpar)
        .map_err(falhou(PassoGravacao::GravarTemporario))?;

        // 3. Reabre e confere.
        self.conferir_temporario(&temporario, &entradas, &manifesto, projeto)
            .and_then(|()| self.injetar(PassoGravacao::ConferirTemporario, &temporario))
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::ConferirTemporario))?;

        // 4. Cópia de segurança do atual.
        copiar_bak(self.cfg.relogio.as_ref(), destino)
            .and_then(|()| self.injetar(PassoGravacao::CopiarBak, destino))
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::CopiarBak))?;

        // 5. Troca atômica. No Windows o `rename` da biblioteca padrão substitui o destino,
        // mas falha se outro programa estiver com o definitivo aberto sem compartilhar
        // exclusão (antivírus, indexador, cliente do OneDrive): nesse caso o definitivo
        // anterior continua intacto e o erro é deste passo.
        self.injetar(PassoGravacao::Trocar, destino)
            .and_then(|()| {
                disco::renomear(self.cfg.relogio.as_ref(), &temporario, destino)
                    .map_err(|e| Erro::io(Operacao::Renomear, &temporario, e))
            })
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::Trocar))?;
        disco::sincronizar_pasta(destino);

        // O definitivo é o novo (e, em "salvar como", o documento passa a editar lá).
        self.caminho = Some(destino.to_owned());
        self.somente_leitura = false;
        self.pasta_sem_arquivo = None;
        self.base_sem_arquivo = None;
        self.id_gravacao = Some(manifesto.id_gravacao);
        self.alterado = false;
        self.interrompido = false;
        self.diario = None;

        // 6. Recuperação nova, com o cabeçalho desta gravação.
        self.injetar(PassoGravacao::IniciarRecuperacao, destino)
            .and_then(|()| self.iniciar_diario(&[]))
            .inspect_err(|_| self.interrompido = true)
            .map_err(falhou(PassoGravacao::IniciarRecuperacao))
    }

    fn escrever_temporario(
        &self,
        temporario: &Path,
        entradas: &[crate::Entrada],
    ) -> Result<(), Erro> {
        let arquivo = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(temporario)
            .map_err(|e| Erro::io(Operacao::Criar, temporario, e))?;
        let mut escritor = BufWriter::new(arquivo);
        self.cfg
            .conteiner
            .escrever(entradas, &mut escritor)
            .and_then(|()| escritor.flush())
            .map_err(|e| Erro::io(Operacao::Gravar, temporario, e))?;
        let arquivo = escritor
            .into_inner()
            .map_err(|e| Erro::io(Operacao::Gravar, temporario, e.into_error()))?;
        arquivo
            .sync_all()
            .map_err(|e| Erro::io(Operacao::Sincronizar, temporario, e))
    }

    fn conferir_temporario(
        &self,
        temporario: &Path,
        entradas: &[crate::Entrada],
        manifesto: &Manifesto,
        projeto: &Projeto,
    ) -> Result<(), Erro> {
        let arquivo = File::open(temporario).map_err(|e| Erro::io(Operacao::Ler, temporario, e))?;
        let lidas = self
            .cfg
            .conteiner
            .ler(&mut BufReader::new(arquivo), &self.cfg.limites)?;
        if lidas != entradas {
            return Err(Erro::TemporarioDiferente);
        }
        let pacote = Pacote::de_entradas(lidas, &self.cfg.limites)?;
        if pacote.manifesto != *manifesto || pacote.projeto != *projeto {
            return Err(Erro::TemporarioDiferente);
        }
        Ok(())
    }

    /// (Re)cria o arquivo de recuperação com o cabeçalho da base atual e os passos dados.
    fn iniciar_diario(&mut self, passos: &[Registro]) -> Result<(), Erro> {
        self.diario = None;
        let Some(caminho) = self.caminho_recuperacao() else {
            return Ok(());
        };
        let cabecalho = Cabecalho::novo(
            self.id_projeto,
            self.id_gravacao,
            self.cfg.agora(),
            self.base_sem_arquivo.clone(),
        );
        let diario = Diario::criar(
            &caminho,
            &cabecalho,
            passos,
            Arc::clone(&self.cfg.relogio),
            self.cfg.intervalo_sincronizacao,
        )?;
        self.diario = Some(diario);
        Ok(())
    }

    /// Fecha o documento e solta a trava. A recuperação é apagada se não houver alteração
    /// sem gravar; havendo, fica (o trabalho continua protegido). Para fechar sem salvar de
    /// propósito, use [`fechar_descartando`](Self::fechar_descartando).
    pub fn fechar(mut self) -> Result<(), Erro> {
        let guardar = self.alterado || self.pendente.is_some();
        let resultado = match self.diario.take() {
            Some(mut d) => {
                let r = d.sincronizar();
                let caminho = d.caminho().to_owned();
                let vazio = d.passos() == 0;
                drop(d);
                if vazio && !guardar {
                    remover(self.cfg.relogio.as_ref(), &caminho).and(r)
                } else {
                    r
                }
            }
            None => Ok(()),
        };
        if let Some(t) = self.trava.take() {
            t.soltar();
        }
        resultado
    }

    /// Fecha sem salvar, por escolha do usuário: a recuperação é renomeada de lado
    /// (`.descartada-<data>`, nunca apagada) e a trava é solta.
    pub fn fechar_descartando(mut self) -> Result<(), Erro> {
        self.diario = None;
        let resultado = match self.caminho_recuperacao() {
            Some(c) if c.exists() => mover_de_lado(
                self.cfg.relogio.as_ref(),
                &c,
                "descartada",
                self.cfg.agora(),
            )
            .map(|_| ()),
            _ => Ok(()),
        };
        if let Some(t) = self.trava.take() {
            t.soltar();
        }
        resultado
    }

    /// Ponto de injeção de falha (só nos testes do pacote).
    #[cfg(test)]
    fn injetar(&self, passo: PassoGravacao, caminho: &Path) -> Result<(), Erro> {
        if self.falhar_em == Some(passo) {
            return Err(Erro::io(
                Operacao::Gravar,
                caminho,
                std::io::Error::other("falha injetada"),
            ));
        }
        Ok(())
    }

    #[cfg(not(test))]
    #[inline(always)]
    fn injetar(&self, _passo: PassoGravacao, _caminho: &Path) -> Result<(), Erro> {
        Ok(())
    }
}

/// Avisos de uma abertura que deu certo, vindos do conteúdo do pacote.
fn avisos_do_pacote(pacote: &Pacote) -> Vec<Aviso> {
    let nomes = pacote.recursos_ausentes();
    if nomes.is_empty() {
        Vec::new()
    } else {
        vec![Aviso::RecursosAusentes { nomes }]
    }
}

/// Lê e abre o pacote de um arquivo.
fn ler_pacote(caminho: &Path, cfg: &Configuracao) -> Result<Pacote, Erro> {
    let arquivo = File::open(caminho).map_err(|e| Erro::io(Operacao::Ler, caminho, e))?;
    let entradas = cfg
        .conteiner
        .ler(&mut BufReader::new(arquivo), &cfg.limites)?;
    Ok(Pacote::de_entradas(entradas, &cfg.limites)?)
}

/// Copia o definitivo atual (se existir) para `<arquivo>.bak`: para um temporário na mesma
/// pasta, sincronizado, e só então `rename` por cima do `.bak` (um disco cheio no meio da
/// cópia deixa o `.bak` anterior intacto, nunca um `.bak` parcial).
fn copiar_bak(relogio: &dyn Relogio, destino: &Path) -> Result<(), Erro> {
    if !destino.exists() {
        return Ok(());
    }
    let bak = com_sufixo(destino, ".bak");
    let temporario = com_sufixo(destino, &format!(".bak.{}.tmp", Uuid::new_v4().simple()));
    let copiar = || -> Result<(), Erro> {
        fs::copy(destino, &temporario).map_err(|e| Erro::io(Operacao::Copiar, &temporario, e))?;
        disco::sincronizar_arquivo(&temporario)
            .map_err(|e| Erro::io(Operacao::Sincronizar, &temporario, e))?;
        disco::renomear(relogio, &temporario, &bak)
            .map_err(|e| Erro::io(Operacao::Renomear, &temporario, e))
    };
    copiar().inspect_err(|_| disco::remover_sem_erro(relogio, &temporario))
}

fn remover(relogio: &dyn Relogio, caminho: &Path) -> Result<(), Erro> {
    disco::remover(relogio, caminho).map_err(|e| Erro::io(Operacao::Remover, caminho, e))
}

/// Se os dois caminhos são o mesmo arquivo (pela pasta canônica e pelo nome; o arquivo pode
/// ainda não existir). No Windows a comparação do nome ignora maiúsculas.
fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    let canonico = |p: &Path| {
        let pasta = p
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let pasta = fs::canonicalize(pasta).unwrap_or_else(|_| pasta.to_owned());
        let nome = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if cfg!(windows) {
            (pasta, nome.to_lowercase())
        } else {
            (pasta, nome)
        }
    };
    canonico(a) == canonico(b)
}

#[cfg(test)]
mod testes;
