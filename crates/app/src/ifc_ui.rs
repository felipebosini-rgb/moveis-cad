//! A importação de IFC e, com a chave `rvt`, de projeto do Revit, pela janela. O arquivo é lido fora da
//! thread da janela, que segue respondendo; a tela mostra o que entra e o que muda no projeto (comparação
//! por GlobalId), os avisos e os níveis a trazer; ao confirmar, a conversão entra no projeto numa transação
//! só (um desfazer).
//!
//! O `.rvt` passa por duas fases: o processo filho o lê e escreve um IFC (`leitura_rvt`), e uma thread
//! converte esse IFC. O `.ifc` só tem a segunda. A prévia de cada escolha de níveis também se calcula fora da
//! janela, porque copia o projeto inteiro.
//!
//! Pelo Abrir, o arquivo vai para um projeto novo. No IFC, ele já está aberto quando a leitura começa. No `.rvt`, que
//! pode ser recusado ou falhar depois de minutos, o projeto aberto só sai com a conversão pronta
//! ([`Passo::Trocar`]): até lá, recusa, falha e cancelamento o deixam como estava.
//!
//! [`EstadoIfc`] não fala com o Slint: as funções soltas, no fim, ligam ele à janela. Os textos que só o Revit
//! tem estão em `revit_ui`.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use editor::{AvisoIfc, Comparacao, Conversao, ErroImportar, Sessao, TipoObjeto};
use modelo::{Id, Nivel, Projeto};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::juntar_faixa;
#[cfg(feature = "rvt")]
use crate::leitura_rvt::{EmCurso, Evento};
#[cfg(feature = "rvt")]
use crate::revit_ui::{self, DadosDoRevit, TelaDeFalha};
use crate::{Estado, IfcUi, Janela, NivelIfcUi, redesenhar};

/// De quanto em quanto tempo a janela pergunta à thread de leitura (dez vezes por segundo).
pub const TIQUE: Duration = Duration::from_millis(100);

/// Do clique em Importar até aplicar: o tempo de a janela desenhar [`IMPORTANDO`].
const ANTES_DE_IMPORTAR: Duration = TIQUE;
/// O que a tela diz enquanto aplica. O tempo medido, do clique até a janela voltar, está em
/// `docs/leitor-rvt-processo.md`.
const IMPORTANDO: &str =
    "Importando… A janela pode ficar parada por até um minuto. Não feche o programa.";
/// O projeto mudou entre a prévia e o clique em Importar.
const PREVIA_REFEITA: &str = "O projeto mudou depois desta prévia, e nada foi importado. A prévia foi refeita: confira e clique em Importar de novo.";
const VEJA_O_MOTIVO: &str = "Não dá para importar assim: veja o motivo no começo desta tela.";
/// A faixa de quem abriu um projeto do Revit e cancelou na prévia.
const PROJETO_NOVO_VAZIO: &str = "Nada foi importado; o projeto novo está vazio.";

/// Quantos avisos a tela lista; o resto vira uma linha com a contagem.
const AVISOS_NA_TELA: usize = 6;

/// A importação em curso.
#[derive(Default)]
pub struct EstadoIfc {
    fase: Fase,
    /// Conversões canceladas que ainda não acabaram. A conversão tem uma vaga só: a próxima espera estas, em vez
    /// de falhar por ela estar ocupada.
    conversoes_soltas: Vec<JoinHandle<()>>,
    /// Leituras do Revit canceladas cuja thread ainda não matou o filho nem apagou a pasta.
    #[cfg(feature = "rvt")]
    leituras_soltas: Vec<EmCurso>,
}

#[derive(Default)]
enum Fase {
    #[default]
    Parada,
    /// O filho lê o `.rvt`. O texto é o do último tique.
    #[cfg(feature = "rvt")]
    LendoRevit(EmCurso, String, Option<ProjetoNovo>),
    Convertendo(Convertendo),
    /// A conversão pelo Abrir deu certo, e quem chamou está trocando o projeto: o próximo passo abre a tela.
    #[cfg(feature = "rvt")]
    Pronta(Convertendo, Box<Conversao>),
    Tela(Box<TelaIfc>),
    #[cfg(feature = "rvt")]
    Falhou(TelaDeFalha),
}

/// Uma conversão numa thread de trabalho.
struct Convertendo {
    nome: String,
    recebimento: Receiver<Result<Conversao, String>>,
    /// Ligada ao cancelar: a que ainda espera a vez nem começa.
    desistir: Arc<AtomicBool>,
    fio: JoinHandle<()>,
    #[cfg(feature = "rvt")]
    revit: Option<DadosDoRevit>,
    #[cfg(feature = "rvt")]
    novo: Option<ProjetoNovo>,
}

/// O projeto novo em que o Abrir põe o `.rvt`: toma o lugar do aberto quando a conversão dá certo.
#[cfg(feature = "rvt")]
#[derive(Debug, PartialEq, Eq)]
pub struct ProjetoNovo {
    pub nome: String,
    /// O que a pessoa respondeu ao "Salvar alterações?", antes da leitura.
    descartar: bool,
    /// De que sessão e versão do projeto aberto é a resposta.
    respondido_em: (u64, u64),
}

#[cfg(feature = "rvt")]
impl ProjetoNovo {
    pub fn novo(nome: String, descartar: bool, aberto: &Sessao) -> Self {
        Self {
            nome,
            descartar,
            respondido_em: chave(aberto),
        }
    }

    /// O projeto aberto mudou depois da resposta. A tela de leitura não deixa a pessoa editar; um trabalho de bloco que
    /// já estava em curso ainda pode entrar.
    pub fn mudou_depois(&self, aberto: &Sessao) -> bool {
        self.respondido_em != chave(aberto)
    }

    /// Se as alterações do projeto aberto são mesmo para descartar: a resposta não vale para o que veio depois dela.
    pub fn descartar(&self, aberto: &Sessao) -> bool {
        self.descartar && !self.mudou_depois(aberto)
    }
}

/// A tela aberta: a conversão inteira do arquivo e, por nível, se ele entra.
struct TelaIfc {
    nome: String,
    conversao: Arc<Conversao>,
    niveis: Vec<(Id<Nivel>, String, bool)>,
    #[cfg(feature = "rvt")]
    revit: Option<Arc<DadosDoRevit>>,
    /// O projeto foi criado pelo Abrir para este arquivo, e está vazio.
    #[cfg(feature = "rvt")]
    no_projeto_novo: bool,
    /// A cópia do projeto com que se compara, e de que sessão e versão ela é.
    projeto: ((u64, u64), Arc<Projeto>),
    /// A prévia que está sendo calculada.
    conta: Option<Receiver<Previa>>,
    /// Os níveis mudaram depois que a conta começou: ela não serve.
    refazer: bool,
    /// A última prévia pronta. `None` até a primeira.
    previa: Option<Previa>,
    /// Por que a prévia não saiu, ou por que a importação confirmada não entrou.
    mensagem: String,
    /// A pessoa clicou em Importar: a tela já diz isso, e o tique aplica depois de [`ANTES_DE_IMPORTAR`].
    importar: Option<Instant>,
}

/// A prévia de uma escolha de níveis.
struct Previa {
    textos: Textos,
    /// A conversão só com os níveis escolhidos: é ela que entra ao confirmar.
    filtrada: Arc<Conversao>,
    /// Quantos itens entram na lista "A conferir": a prévia e a faixa dizem este número.
    #[cfg(feature = "rvt")]
    a_conferir: usize,
}

/// Os textos da tela e se o botão Importar vale, calculados da conversão já filtrada pelos níveis. Texto vazio
/// não aparece.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Textos {
    pub titulo: String,
    /// O quanto confiar na leitura (só do Revit).
    pub confianca: String,
    /// A confiança é menor que a de sempre: o aviso sai com mais força.
    pub confianca_baixa: bool,
    /// Por que o projeto não aceita a importação.
    pub recusa: String,
    /// O que pode faltar no modelo (só do Revit).
    pub incompleto: String,
    /// Objetos que vieram de um IFC e seriam atualizados pelo Revit.
    pub vieram_de_ifc: String,
    pub resumo: String,
    /// Quantas paredes são editáveis, ficam em referência e estão a conferir (só do Revit).
    pub paredes: String,
    pub diferencas: String,
    pub avisos: String,
    pub pode_importar: bool,
    pub mensagem: String,
}

/// Os textos da tela para `conversao` (já filtrada pelos níveis escolhidos) e a comparação com o
/// `projeto`. `origem` é o que o título diz que o arquivo é. Com recusa do projeto ou sem nada a aplicar, o
/// botão Importar fica desligado e a tela diz por quê.
pub fn textos(
    origem: &str,
    nome: &str,
    conversao: &Conversao,
    comparacao: &Comparacao,
    projeto: &Projeto,
) -> Textos {
    let reimportacao = comparacao.mantidos > 0
        || comparacao.total_mudam() > 0
        || ja_tem_do_arquivo(projeto, conversao);
    let titulo = if reimportacao {
        format!("Reimportar {origem}: {nome}")
    } else {
        format!("Importar {origem}: {nome}")
    };
    let mut resumo = format!(
        "Níveis: {} · Ambientes: {} · Cômodos: {} · Paredes: {} · Portas, janelas e vãos: {} · \
         Pisos: {} · Forros: {} · Malhas de referência: {}",
        conversao.niveis.len(),
        conversao.ambientes.len(),
        conversao.comodos.len(),
        conversao.paredes.len(),
        conversao.aberturas.len(),
        conversao.pisos.len(),
        conversao.forros.len(),
        conversao.referencias.len(),
    );
    if !conversao.referencias.is_empty() {
        resumo.push_str(
            "\nMalha de referência é o objeto que entra só com a forma, sem medidas para editar.",
        );
    }
    let recusa = comparacao
        .recusa
        .as_deref()
        .map(|motivo| explicar_recusa(projeto, conversao, motivo))
        .unwrap_or_default();
    let diferencas = if !recusa.is_empty() {
        // A conta parou no objeto recusado: não vale.
        String::new()
    } else if reimportacao {
        let conflitos = if comparacao.total_conflitos() > 0 {
            format!(
                "\nConflitos (ficam como estão, a geometria do arquivo não é aplicada): {}",
                lista_por_tipo(&comparacao.conflitos),
            )
        } else {
            String::new()
        };
        format!(
            "Entram: {}\nMudam: {}\nIguais: {}{conflitos}\nO que está no projeto e não está no arquivo fica como está.",
            lista_por_tipo(&comparacao.entram),
            lista_por_tipo(&comparacao.mudam),
            comparacao.mantidos,
        )
    } else {
        format!("Entram: {}", lista_por_tipo(&comparacao.entram))
    };
    let vieram_de_ifc = match comparacao.vieram_de_ifc {
        0 => String::new(),
        1 => "Um objeto deste projeto veio de um IFC e vai ser atualizado pelo arquivo do Revit, que é menos confiável. Se você tem o IFC novo, prefira importar o IFC.".to_string(),
        n => format!("{n} objetos deste projeto vieram de um IFC e vão ser atualizados pelo arquivo do Revit, que é menos confiável. Se você tem o IFC novo, prefira importar o IFC."),
    };
    let mensagem = if conversao.niveis.is_empty() {
        "Escolha pelo menos um nível.".to_string()
    } else if !recusa.is_empty() {
        VEJA_O_MOTIVO.to_string()
    } else if comparacao.nada_a_aplicar() {
        "Nada a importar: o projeto já tem o que o arquivo traz.".to_string()
    } else {
        String::new()
    };
    Textos {
        titulo,
        recusa,
        vieram_de_ifc,
        resumo,
        diferencas,
        avisos: lista_de_avisos(conversao, comparacao),
        pode_importar: mensagem.is_empty(),
        mensagem,
        ..Textos::default()
    }
}

/// O projeto já tem algum objeto que o arquivo traz: é o arquivo de novo, e não a primeira vez.
fn ja_tem_do_arquivo(projeto: &Projeto, conversao: &Conversao) -> bool {
    conversao
        .niveis
        .iter()
        .any(|(id, _)| projeto.niveis().contem(*id))
        || conversao
            .paredes
            .iter()
            .any(|(id, _)| projeto.paredes().contem(*id))
        || conversao
            .referencias
            .iter()
            .any(|r| projeto.malhas().contem(r.id))
}

/// Por que o projeto recusou a importação, sem o nome do campo nem o id que a mensagem do `modelo` traz.
fn explicar_recusa(projeto: &Projeto, conversao: &Conversao, motivo: &str) -> String {
    let onde = match editor::objeto_citado(projeto, motivo) {
        Some(objeto) => format!("O problema está em: {objeto}."),
        None => "O programa não conseguiu identificar em qual objeto está o problema.".to_string(),
    };
    let causa = if ja_tem_do_arquivo(projeto, conversao) {
        "Costuma acontecer quando o arquivo novo encurta ou tira do lugar uma parede que tem algo preso nela, como uma tomada, uma porta ou um móvel, que ficaria para fora. Ajuste ou apague esse item no projeto e traga o arquivo de novo, ou desmarque o nível dele."
    } else {
        "Costuma ser um objeto do arquivo com medida ou posição que o programa não aceita. Desmarque o nível dele para trazer o resto, ou corrija o desenho no programa de origem e traga o arquivo de novo."
    };
    format!("O projeto não aceita esta importação, e nada foi mudado. {onde} {causa}")
}

/// "3 paredes, 1 cômodo" a partir da contagem por tipo; "nenhum" quando não há nada.
fn lista_por_tipo(contagem: &std::collections::BTreeMap<TipoObjeto, usize>) -> String {
    let partes: Vec<String> = contagem
        .iter()
        .filter(|(_, n)| **n > 0)
        .map(|(tipo, n)| {
            let nome = if *n == 1 {
                nome_singular(*tipo)
            } else {
                tipo.nome_plural()
            };
            format!("{n} {nome}")
        })
        .collect();
    if partes.is_empty() {
        "nenhum".to_string()
    } else {
        partes.join(", ")
    }
}

fn nome_singular(tipo: TipoObjeto) -> &'static str {
    match tipo {
        TipoObjeto::Nivel => "nível",
        TipoObjeto::Ambiente => "ambiente",
        TipoObjeto::Comodo => "cômodo",
        TipoObjeto::Parede => "parede",
        TipoObjeto::Abertura => "porta, janela ou vão",
        TipoObjeto::Piso => "piso",
        TipoObjeto::Forro => "forro",
        TipoObjeto::Pilar => "pilar",
        TipoObjeto::Viga => "viga",
        TipoObjeto::Laje => "laje",
        TipoObjeto::Ponto => "ponto de instalação",
        TipoObjeto::Referencia => "objeto de referência",
    }
}

/// Os avisos, um por linha: primeiro os da comparação, que são sobre o que já está no projeto, depois os da
/// conversão. Se não cabem em [`AVISOS_NA_TELA`] linhas, uma por código, com a contagem dos iguais; as linhas que
/// sobram vão, uma para cada código por vez, para os outros nomes dele.
fn lista_de_avisos(conversao: &Conversao, comparacao: &Comparacao) -> String {
    let avisos: Vec<&AvisoIfc> = comparacao.avisos.iter().chain(&conversao.avisos).collect();
    if avisos.is_empty() {
        return String::new();
    }
    let mut grupos: Vec<GrupoDeAvisos> = Vec::new();
    for aviso in &avisos {
        let do_codigo = (avisos.len() > AVISOS_NA_TELA)
            .then(|| {
                grupos
                    .iter_mut()
                    .find(|g| g.nomes[0].codigo == aviso.codigo)
            })
            .flatten();
        match do_codigo {
            Some(grupo) => {
                grupo.total += 1;
                if aviso.nome.is_some() && grupo.nomes.iter().all(|a| a.nome != aviso.nome) {
                    grupo.nomes.push(aviso);
                }
            }
            None => grupos.push(GrupoDeAvisos {
                nomes: vec![aviso],
                mostrar: 1,
                total: 1,
            }),
        }
    }
    let resto: usize = grupos.iter().skip(AVISOS_NA_TELA).map(|g| g.total).sum();
    grupos.truncate(AVISOS_NA_TELA);
    let mut sobram = AVISOS_NA_TELA - grupos.len();
    while sobram > 0 && grupos.iter().any(|g| g.mostrar < g.nomes.len()) {
        for grupo in grupos.iter_mut().filter(|g| g.mostrar < g.nomes.len()) {
            if sobram > 0 {
                grupo.mostrar += 1;
                sobram -= 1;
            }
        }
    }
    let mut texto = format!("Avisos ({}):", avisos.len());
    for grupo in &grupos {
        for aviso in &grupo.nomes[..grupo.mostrar] {
            let _ = write!(texto, "\n{}", aviso.codigo);
            if let Some(nome) = &aviso.nome {
                let _ = write!(texto, " {nome}");
            }
            let _ = write!(texto, ": {}", aviso.texto);
        }
        if grupo.total > grupo.mostrar {
            let _ = write!(texto, " (e mais {} como este)", grupo.total - grupo.mostrar);
        }
    }
    if resto > 0 {
        let tipos = if resto == 1 {
            "outro tipo"
        } else {
            "outros tipos"
        };
        let _ = write!(texto, "\n… e mais {resto} de {tipos}");
    }
    texto
}

/// Os avisos de um código.
struct GrupoDeAvisos<'a> {
    /// O primeiro, e um para cada outro nome.
    nomes: Vec<&'a AvisoIfc>,
    /// Quantos deles ganham linha.
    mostrar: usize,
    total: usize,
}

/// O que o tique faz com a tela.
#[derive(Debug, PartialEq, Eq)]
pub enum Passo {
    /// Nada mudou.
    Igual,
    /// A tela mudou.
    Mudou,
    /// A importação acabou sem tela: o texto vai para a faixa.
    Faixa(String),
    /// O arquivo do Abrir está lido e convertido: quem chamou troca o projeto aberto pelo novo e pede outro passo, que
    /// abre a tela.
    #[cfg(feature = "rvt")]
    Trocar(ProjetoNovo),
}

impl EstadoIfc {
    /// Há uma leitura ou uma tela aberta: outra importação (de IFC ou de modelo) espera.
    pub fn ocupado(&self) -> bool {
        !matches!(self.fase, Fase::Parada)
    }

    /// Lê um arquivo que, se der certo, troca o projeto aberto. Até lá ele não pode sair nem ser salvo em outro lugar.
    pub fn vai_trocar_o_projeto(&self) -> bool {
        match &self.fase {
            #[cfg(feature = "rvt")]
            Fase::LendoRevit(_, _, novo) => novo.is_some(),
            #[cfg(feature = "rvt")]
            Fase::Convertendo(convertendo) => convertendo.novo.is_some(),
            #[cfg(feature = "rvt")]
            Fase::Pronta(..) => true,
            _ => false,
        }
    }

    /// A tela aberta é a de um projeto que o Abrir criou para o arquivo.
    fn no_projeto_novo(&self) -> bool {
        match &self.fase {
            #[cfg(feature = "rvt")]
            Fase::Tela(tela) => tela.no_projeto_novo,
            _ => false,
        }
    }

    /// Começa a ler o IFC `caminho`.
    pub fn ler_ifc(&mut self, caminho: PathBuf) -> Result<(), String> {
        let nome = nome_do_arquivo(&caminho);
        let da_thread = nome.clone();
        let convertendo = self.converter(nome.clone(), move || {
            std::fs::read(&caminho)
                .map_err(|erro| format!("Não consegui ler {da_thread}: {erro}"))
                .and_then(|bytes| {
                    editor::ler_ifc(bytes).map_err(|erro| format!("{da_thread}: {erro}"))
                })
        });
        self.fase = Fase::Convertendo(
            convertendo.map_err(|erro| format!("Não foi possível ler {nome}: {erro}"))?,
        );
        Ok(())
    }

    /// Começa a ler um projeto do Revit: para o projeto aberto ou, pelo Abrir, para um projeto `novo`.
    #[cfg(feature = "rvt")]
    pub fn ler_revit(
        &mut self,
        leitura: io::Result<EmCurso>,
        nome: &str,
        novo: Option<ProjetoNovo>,
    ) -> Result<(), String> {
        let leitura = leitura.map_err(|erro| format!("Não foi possível ler {nome}: {erro}"))?;
        self.fase = Fase::LendoRevit(leitura, String::new(), novo);
        Ok(())
    }

    /// Põe `trabalho` numa thread, depois das conversões canceladas que ainda não acabaram.
    fn converter(
        &mut self,
        nome: String,
        trabalho: impl FnOnce() -> Result<Conversao, String> + Send + 'static,
    ) -> io::Result<Convertendo> {
        let anteriores = std::mem::take(&mut self.conversoes_soltas);
        let desistir = Arc::new(AtomicBool::new(false));
        let da_thread = Arc::clone(&desistir);
        let (envio, recebimento) = mpsc::channel();
        let fio = std::thread::Builder::new()
            .name("importacao-ifc".into())
            .spawn(move || {
                for fio in anteriores {
                    let _ = fio.join();
                }
                if !da_thread.load(Ordering::Relaxed) {
                    let _ = envio.send(trabalho());
                }
            })?;
        Ok(Convertendo {
            nome,
            recebimento,
            desistir,
            fio,
            #[cfg(feature = "rvt")]
            revit: None,
            #[cfg(feature = "rvt")]
            novo: None,
        })
    }

    /// O que aconteceu desde o último tique.
    pub fn passo(&mut self, sessao: &Sessao) -> Passo {
        self.conversoes_soltas.retain(|fio| !fio.is_finished());
        #[cfg(feature = "rvt")]
        self.leituras_soltas.retain(|leitura| !leitura.terminou());
        match std::mem::take(&mut self.fase) {
            Fase::Parada => Passo::Igual,
            #[cfg(feature = "rvt")]
            Fase::LendoRevit(leitura, texto, novo) => self.passo_da_leitura(leitura, texto, novo),
            Fase::Convertendo(convertendo) => self.passo_da_conversao(convertendo, sessao),
            #[cfg(feature = "rvt")]
            Fase::Pronta(convertendo, conversao) => {
                let mut tela = TelaIfc::nova(convertendo, *conversao, sessao);
                tela.no_projeto_novo = true;
                self.fase = Fase::Tela(Box::new(tela));
                Passo::Mudou
            }
            Fase::Tela(mut tela) => {
                let passo = tela.passo(sessao);
                self.fase = Fase::Tela(tela);
                passo
            }
            #[cfg(feature = "rvt")]
            Fase::Falhou(falha) => {
                self.fase = Fase::Falhou(falha);
                Passo::Igual
            }
        }
    }

    #[cfg(feature = "rvt")]
    fn passo_da_leitura(
        &mut self,
        leitura: EmCurso,
        texto: String,
        projeto_novo: Option<ProjetoNovo>,
    ) -> Passo {
        let nome = leitura.nome().to_owned();
        let resultado = match leitura.passo() {
            Evento::Progresso(novo) => {
                let passo = if novo == texto {
                    Passo::Igual
                } else {
                    Passo::Mudou
                };
                self.fase = Fase::LendoRevit(leitura, novo, projeto_novo);
                return passo;
            }
            Evento::Fim(resultado) => resultado,
        };
        // Passado o prazo, a thread pode ainda estar presa.
        self.leituras_soltas.push(leitura);
        let lido = match resultado {
            Ok(lido) => *lido,
            Err(falha) => {
                self.fase = Fase::Falhou(TelaDeFalha::da_leitura(&nome, &falha));
                return Passo::Mudou;
            }
        };
        let Some(dados) = DadosDoRevit::do_relatorio(&lido.relatorio) else {
            self.fase = Fase::Falhou(TelaDeFalha::da_versao(&nome, lido.relatorio.ano));
            return Passo::Mudou;
        };
        let suspeitas = revit_ui::suspeitas(&lido.relatorio);
        let convertendo = self.converter(nome.clone(), move || {
            editor::ler_ifc_do_revit(lido.ifc, suspeitas).map_err(|erro| erro.to_string())
        });
        self.fase = match convertendo {
            Ok(convertendo) => Fase::Convertendo(Convertendo {
                revit: Some(dados),
                novo: projeto_novo,
                ..convertendo
            }),
            Err(erro) => Fase::Falhou(TelaDeFalha::da_conversao(&nome, &erro.to_string())),
        };
        Passo::Mudou
    }

    fn passo_da_conversao(
        &mut self,
        #[cfg_attr(not(feature = "rvt"), expect(unused_mut))] mut convertendo: Convertendo,
        sessao: &Sessao,
    ) -> Passo {
        let resultado = match convertendo.recebimento.try_recv() {
            Ok(resultado) => resultado,
            Err(TryRecvError::Empty) => {
                self.fase = Fase::Convertendo(convertendo);
                return Passo::Igual;
            }
            Err(TryRecvError::Disconnected) => Err(format!(
                "A leitura de {} foi interrompida.",
                convertendo.nome
            )),
        };
        match resultado {
            Ok(conversao) => {
                #[cfg(feature = "rvt")]
                if let Some(novo) = convertendo.novo.take() {
                    self.fase = Fase::Pronta(convertendo, Box::new(conversao));
                    return Passo::Trocar(novo);
                }
                self.fase = Fase::Tela(Box::new(TelaIfc::nova(convertendo, conversao, sessao)));
                Passo::Mudou
            }
            #[cfg(feature = "rvt")]
            Err(mensagem) if convertendo.revit.is_some() => {
                self.fase = Fase::Falhou(TelaDeFalha::da_conversao(&convertendo.nome, &mensagem));
                Passo::Mudou
            }
            Err(mensagem) => Passo::Faixa(mensagem),
        }
    }

    /// Liga ou desliga um nível da tela (o índice é o da lista de níveis do arquivo).
    pub fn alternar_nivel(&mut self, sessao: &Sessao, indice: usize) {
        if let Fase::Tela(tela) = &mut self.fase
            && let Some(nivel) = tela.niveis.get_mut(indice)
        {
            nivel.2 = !nivel.2;
            tela.mensagem.clear();
            tela.importar = None;
            tela.pedir_previa(sessao);
        }
    }

    /// A pessoa clicou em Importar. Aplicar roda na thread da janela e, num projeto grande, a para por segundos:
    /// a tela precisa ser desenhada com o aviso antes. Quem aplica é o tique, com [`EstadoIfc::confirmar`].
    fn pedir_importacao(&mut self) {
        if let Fase::Tela(tela) = &mut self.fase
            && tela.pode_importar()
            && tela.importar.is_none()
        {
            tela.mensagem.clear();
            tela.importar = Some(Instant::now());
        }
    }

    /// O aviso do clique em Importar já teve tempo de aparecer.
    fn hora_de_importar(&self, agora: Instant) -> bool {
        matches!(&self.fase, Fase::Tela(tela)
            if tela.importar.is_some_and(|desde| agora.duration_since(desde) >= ANTES_DE_IMPORTAR))
    }

    /// Aplica ao projeto o que a prévia mostrou, numa transação, e devolve o texto da faixa. `None` se não
    /// entrou: a tela continua aberta, com o motivo se o projeto recusou.
    pub fn confirmar(&mut self, sessao: &mut Sessao) -> Option<String> {
        let Fase::Tela(tela) = &mut self.fase else {
            return None;
        };
        tela.importar = None;
        if !tela.pode_importar() {
            return None;
        }
        if tela.projeto.0 != chave(sessao) {
            // O projeto mudou por baixo da tela: o que a pessoa leu não vale mais.
            tela.mensagem = PREVIA_REFEITA.to_string();
            tela.pedir_previa(sessao);
            return None;
        }
        let previa = tela.previa.as_mut()?;
        match sessao.aplicar_ifc(&previa.filtrada, true, &tela.nome) {
            Ok(_) => {
                #[cfg(feature = "rvt")]
                let faixa = if tela.revit.is_some() {
                    revit_ui::faixa(&tela.nome, previa.a_conferir)
                } else {
                    format!("Importado: {}", tela.nome)
                };
                #[cfg(not(feature = "rvt"))]
                let faixa = format!("Importado: {}", tela.nome);
                self.fase = Fase::Parada;
                Some(faixa)
            }
            Err(ErroImportar::Projeto(erro)) => {
                previa.textos.recusa =
                    explicar_recusa(sessao.projeto(), &previa.filtrada, &erro.to_string());
                previa.textos.pode_importar = false;
                previa.textos.mensagem = VEJA_O_MOTIVO.to_string();
                None
            }
            Err(erro) => {
                tela.mensagem = format!("Não foi possível importar {}: {erro}", tela.nome);
                None
            }
        }
    }

    /// Para a leitura, a conversão ou a tela, sem pôr nada no projeto. Volta na hora: o que ainda roda fica
    /// guardado até acabar.
    pub fn cancelar(&mut self) {
        match std::mem::take(&mut self.fase) {
            Fase::Parada | Fase::Tela(_) => {}
            #[cfg(feature = "rvt")]
            Fase::LendoRevit(mut leitura, ..) => {
                leitura.cancelar();
                self.leituras_soltas.push(leitura);
            }
            Fase::Convertendo(convertendo) => {
                convertendo.desistir.store(true, Ordering::Relaxed);
                self.conversoes_soltas.push(convertendo.fio);
            }
            #[cfg(feature = "rvt")]
            Fase::Pronta(..) | Fase::Falhou(_) => {}
        }
    }

    /// Para tudo, na saída do programa. A leitura do Revit ganha um tempo curto para matar o filho e apagar a
    /// pasta temporária; a conversão não deixa nada para trás e morre com o programa.
    pub fn encerrar(&mut self) {
        self.cancelar();
        #[cfg(feature = "rvt")]
        {
            for leitura in &mut self.leituras_soltas {
                leitura.cancelar();
            }
            let inicio = Instant::now();
            for leitura in self.leituras_soltas.drain(..) {
                let resta = crate::leitura_rvt::ESPERA_AO_FECHAR.saturating_sub(inicio.elapsed());
                leitura.encerrar_em(resta);
            }
        }
    }
}

/// De que sessão e de que versão do projeto é uma cópia.
fn chave(sessao: &Sessao) -> (u64, u64) {
    (sessao.identidade(), sessao.versao_do_projeto())
}

fn nome_do_arquivo(caminho: &Path) -> String {
    caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl TelaIfc {
    fn nova(convertendo: Convertendo, conversao: Conversao, sessao: &Sessao) -> Self {
        let niveis = conversao
            .niveis
            .iter()
            .map(|(id, n)| (*id, n.nome.clone(), true))
            .collect();
        let mut tela = Self {
            nome: convertendo.nome,
            conversao: Arc::new(conversao),
            niveis,
            #[cfg(feature = "rvt")]
            revit: convertendo.revit.map(Arc::new),
            #[cfg(feature = "rvt")]
            no_projeto_novo: false,
            projeto: (chave(sessao), Arc::new(sessao.projeto().clone())),
            conta: None,
            refazer: false,
            previa: None,
            mensagem: String::new(),
            importar: None,
        };
        tela.pedir_previa(sessao);
        tela
    }

    /// O botão Importar vale: a prévia na tela é a dos níveis marcados, e o projeto a aceita.
    fn pode_importar(&self) -> bool {
        self.conta.is_none() && self.previa.as_ref().is_some_and(|p| p.textos.pode_importar)
    }

    /// Calcula a prévia dos níveis marcados numa thread. Uma conta por vez: a que está em curso acaba antes.
    fn pedir_previa(&mut self, sessao: &Sessao) {
        if self.conta.is_some() {
            self.refazer = true;
            return;
        }
        self.refazer = false;
        if self.projeto.0 != chave(sessao) {
            self.projeto = (chave(sessao), Arc::new(sessao.projeto().clone()));
        }
        let escolhidos: Vec<Id<Nivel>> = self
            .niveis
            .iter()
            .filter(|(_, _, marcado)| *marcado)
            .map(|(id, _, _)| *id)
            .collect();
        let (nome, conversao) = (self.nome.clone(), Arc::clone(&self.conversao));
        let projeto = Arc::clone(&self.projeto.1);
        #[cfg(feature = "rvt")]
        let revit = self.revit.clone();
        let calcular = move || {
            let filtrada = conversao.so_niveis(&escolhidos);
            let comparacao = filtrada.comparar(&projeto);
            #[cfg(feature = "rvt")]
            let (textos, a_conferir) = match &revit {
                Some(dados) => {
                    let base = textos(revit_ui::ORIGEM, &nome, &filtrada, &comparacao, &projeto);
                    let novos = if comparacao.recusa.is_none() {
                        editor::novos_a_conferir(&filtrada, &projeto)
                    } else {
                        Vec::new()
                    };
                    (dados.completar(base, &filtrada, &novos), novos.len())
                }
                None => (textos("IFC", &nome, &filtrada, &comparacao, &projeto), 0),
            };
            #[cfg(not(feature = "rvt"))]
            let textos = textos("IFC", &nome, &filtrada, &comparacao, &projeto);
            Previa {
                textos,
                filtrada: Arc::new(filtrada),
                #[cfg(feature = "rvt")]
                a_conferir,
            }
        };
        let (envio, recebimento) = mpsc::channel();
        let lancada = std::thread::Builder::new()
            .name("previa-ifc".into())
            .spawn(move || {
                let _ = envio.send(calcular());
            });
        match lancada {
            Ok(_) => self.conta = Some(recebimento),
            Err(erro) => self.sem_previa(&erro.to_string()),
        }
    }

    /// A conta não saiu: sem ela não se importa.
    fn sem_previa(&mut self, motivo: &str) {
        self.previa = None;
        self.mensagem = format!(
            "A comparação com o projeto não terminou ({motivo}), e sem ela não dá para importar. Marque ou desmarque um nível para tentar de novo, ou cancele."
        );
    }

    /// A primeira prévia ainda está na conta: a tela só tem o nome e o Cancelar.
    fn comparando(&self) -> bool {
        self.previa.is_none() && self.conta.is_some()
    }

    /// O que a tela mostra agora.
    fn na_tela(&self) -> Textos {
        let mut t = match &self.previa {
            Some(previa) => previa.textos.clone(),
            None if self.comparando() => Textos {
                titulo: format!("Comparando {} com o projeto…", self.nome),
                ..Textos::default()
            },
            None => Textos {
                titulo: format!("Não foi possível comparar {} com o projeto", self.nome),
                ..Textos::default()
            },
        };
        t.pode_importar = self.pode_importar() && self.importar.is_none();
        if self.importar.is_some() {
            t.mensagem = IMPORTANDO.to_string();
            return t;
        }
        if self.conta.is_some() && self.previa.is_some() {
            t.mensagem = "Atualizando a prévia…".to_string();
        }
        t.mensagem = juntar_faixa(&self.mensagem, &t.mensagem);
        t
    }

    fn passo(&mut self, sessao: &Sessao) -> Passo {
        let Some(conta) = &self.conta else {
            return Passo::Igual;
        };
        let previa = match conta.try_recv() {
            Err(TryRecvError::Empty) => return Passo::Igual,
            Ok(previa) => Some(previa),
            Err(TryRecvError::Disconnected) => None,
        };
        self.conta = None;
        if self.refazer {
            self.pedir_previa(sessao);
            return Passo::Igual;
        }
        match previa {
            Some(previa) => self.previa = Some(previa),
            None => self.sem_previa("a conta foi interrompida"),
        }
        Passo::Mudou
    }
}

/// Começa a ler o IFC `caminho` numa thread de trabalho. A tela aparece (com o nome) enquanto lê.
pub fn comecar(app: &Janela, e: &mut Estado, caminho: PathBuf) {
    let resultado = e.ifc.ler_ifc(caminho);
    mostrar_o_comeco(app, e, resultado);
}

/// Começa a ler o projeto do Revit `caminho` em outro processo. A tela é a do IFC. Pelo Abrir, `novo` é o projeto que
/// toma o lugar do aberto se a leitura der certo.
#[cfg(feature = "rvt")]
pub fn comecar_revit(app: &Janela, e: &mut Estado, caminho: PathBuf, novo: Option<ProjetoNovo>) {
    let nome = nome_do_arquivo(&caminho);
    let resultado = e.ifc.ler_revit(EmCurso::iniciar(caminho), &nome, novo);
    mostrar_o_comeco(app, e, resultado);
}

fn mostrar_o_comeco(app: &Janela, e: &mut Estado, resultado: Result<(), String>) {
    if let Err(faixa) = resultado {
        e.faixa = faixa;
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Recebe o que a leitura, a conversão e a prévia entregaram. Chamado pelo tique da janela.
pub fn tique(app: &Janela, e: &mut Estado) {
    if e.ifc.hora_de_importar(Instant::now()) {
        confirmar(app, e);
        return;
    }
    let passo = e.ifc.passo(&e.projeto.sessao);
    #[cfg(feature = "rvt")]
    let passo = match passo {
        Passo::Trocar(novo) => {
            crate::arquivo_ui::trocar_pelo_novo(app, e, novo);
            // A tela abre já com a comparação contra o projeto novo.
            e.ifc.passo(&e.projeto.sessao)
        }
        outro => outro,
    };
    match passo {
        Passo::Igual => return,
        Passo::Mudou => {}
        Passo::Faixa(texto) => e.faixa = texto,
        #[cfg(feature = "rvt")]
        Passo::Trocar(_) => unreachable!("a troca só se pede uma vez"),
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Liga ou desliga um nível da tela (o índice é o da lista de níveis do arquivo).
pub fn alternar_nivel(app: &Janela, e: &mut Estado, indice: usize) {
    e.ifc.alternar_nivel(&e.projeto.sessao, indice);
    espelhar(app, e);
}

/// O clique em Importar: mostra que começou. O tique aplica logo depois.
pub fn pedir_importacao(app: &Janela, e: &mut Estado) {
    e.ifc.pedir_importacao();
    espelhar(app, e);
}

/// Aplica a conversão, só com os níveis marcados, ao projeto (numa transação).
fn confirmar(app: &Janela, e: &mut Estado) {
    let no_projeto_novo = e.ifc.no_projeto_novo();
    if let Some(faixa) = e.ifc.confirmar(&mut e.projeto.sessao) {
        por_na_faixa(e, faixa, no_projeto_novo);
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Põe `texto` na faixa. No projeto que o Abrir acabou de criar, o que a troca deixou na faixa (o projeto anterior, o
/// salvamento automático) continua depois dele: a tela por cima não deixava ler.
fn por_na_faixa(e: &mut Estado, texto: String, no_projeto_novo: bool) {
    e.faixa = if no_projeto_novo {
        juntar_faixa(&texto, &e.faixa)
    } else {
        texto
    };
}

/// Fecha a tela (ou cancela a leitura) sem pôr nada no projeto.
pub fn cancelar(app: &Janela, e: &mut Estado) {
    if e.ifc.no_projeto_novo() {
        por_na_faixa(e, PROJETO_NOVO_VAZIO.to_string(), true);
    }
    e.ifc.cancelar();
    espelhar(app, e);
    redesenhar(app, e);
}

/// Se a tela é a de uma falha, e os textos que só ela tem: o passo a passo e o detalhe para o suporte. Só a
/// leitura do Revit falha com tela; a do IFC comum vai para a faixa.
fn textos_da_falha(fase: &Fase) -> (bool, String, String) {
    match fase {
        #[cfg(feature = "rvt")]
        Fase::Falhou(falha) => (true, falha.passos.clone(), falha.detalhe.clone()),
        _ => (false, String::new(), String::new()),
    }
}

fn textos_da_conversao(convertendo: &Convertendo) -> Textos {
    #[cfg(feature = "rvt")]
    if convertendo.revit.is_some() {
        return Textos {
            titulo: format!(
                "Montando as paredes e os ambientes de {}…",
                convertendo.nome
            ),
            resumo: revit_ui::ENQUANTO_LE.to_string(),
            ..Textos::default()
        };
    }
    Textos {
        titulo: format!("Lendo {}…", convertendo.nome),
        ..Textos::default()
    }
}

/// Manda o estado da importação para a tela.
fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<IfcUi>();
    let mut lendo = true;
    let mut niveis = Vec::new();
    let (falhou, passos, detalhe) = textos_da_falha(&e.ifc.fase);
    let t = match &e.ifc.fase {
        Fase::Parada => {
            ui.set_aberta(false);
            ui.set_lendo(false);
            return;
        }
        #[cfg(feature = "rvt")]
        Fase::LendoRevit(leitura, texto, _) => Textos {
            titulo: if texto.is_empty() {
                format!("Lendo {}…", leitura.nome())
            } else {
                texto.clone()
            },
            resumo: revit_ui::ENQUANTO_LE.to_string(),
            ..Textos::default()
        },
        Fase::Convertendo(convertendo) => textos_da_conversao(convertendo),
        #[cfg(feature = "rvt")]
        Fase::Pronta(convertendo, _) => textos_da_conversao(convertendo),
        Fase::Tela(tela) => {
            lendo = tela.comparando();
            if !lendo {
                niveis.extend(tela.niveis.iter().map(|(_, nome, marcado)| NivelIfcUi {
                    nome: SharedString::from(nome.as_str()),
                    marcado: *marcado,
                }));
            }
            tela.na_tela()
        }
        #[cfg(feature = "rvt")]
        Fase::Falhou(falha) => {
            lendo = false;
            Textos {
                titulo: falha.titulo.clone(),
                recusa: falha.texto.clone(),
                ..Textos::default()
            }
        }
    };
    let texto = SharedString::from;
    ui.set_aberta(true);
    ui.set_lendo(lendo);
    ui.set_falhou(falhou);
    ui.set_titulo(texto(t.titulo));
    ui.set_confianca(texto(t.confianca));
    ui.set_confianca_baixa(t.confianca_baixa);
    ui.set_recusa(texto(t.recusa));
    ui.set_incompleto(texto(t.incompleto));
    ui.set_vieram_de_ifc(texto(t.vieram_de_ifc));
    ui.set_resumo(texto(t.resumo));
    ui.set_paredes(texto(t.paredes));
    ui.set_diferencas(texto(t.diferencas));
    ui.set_avisos(texto(t.avisos));
    ui.set_passos(texto(passos));
    ui.set_detalhe(texto(detalhe));
    ui.set_niveis(ModelRc::new(VecModel::from(niveis)));
    ui.set_pode_importar(t.pode_importar);
    ui.set_mensagem(texto(t.mensagem));
}

#[cfg(test)]
pub mod testes;
