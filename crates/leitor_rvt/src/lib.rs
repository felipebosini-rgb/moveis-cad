//! Leitor de Revit (.rvt) somente leitura: abre o projeto com a biblioteca `rvt`, embrulhada com
//! limites, tempo máximo e proteção contra panic, e entrega o projeto como IFC4 em memória (o
//! `leitor_ifc` lê o resultado).
//!
//! Como a leitura é protegida:
//!
//! 1. O arquivo é lido **inteiro** para um `Vec<u8>`, depois de conferir que é um arquivo comum
//!    (não pasta nem FIFO) e o tamanho pelos metadados contra [`Opcoes::tamanho_maximo_arquivo`].
//!    A leitura do disco acontece na thread de quem chamou e **não entra** no
//!    [`Opcoes::tempo_maximo`].
//! 2. Os primeiros bytes são conferidos aqui: assinatura de contêiner OLE (`D0 CF 11 E0 A1 B1 1A E1`).
//!    Arquivo sem a assinatura nem chega à `rvt`.
//! 3. A `rvt` roda numa thread própria (pilha de 64 MB), dentro de `catch_unwind`. Um panic vira
//!    [`Erro::Danificado`] com o texto técnico em [`Erro::detalhe_tecnico`]; o processo segue.
//! 4. Quem chamou espera com `recv_timeout`; passado [`Opcoes::tempo_maximo`], devolve
//!    [`Erro::TempoEsgotado`] e cancela a leitura (ver "Cancelamento").
//! 5. Depois de abrir, confere que é projeto do Revit ([`Erro::NaoERevit`]), o ano da versão
//!    ([`Erro::VersaoDesconhecida`], [`Erro::VersaoNaoLida`]) e se alguma parte ficou de fora por
//!    limite de tamanho ([`Erro::ConteudoGrande`]). As outras paradas que a biblioteca informa
//!    vão para [`Relatorio::incompleto`], em português; a leitura segue `Ok`.
//! 6. Nos anos em que a biblioteca lê a malha salva (2015 a 2027), uma segunda passada confere por ela
//!    as paredes calculadas e desenha as que ela contradiz na altura ou na espessura, ou desenha todas,
//!    conforme [`Opcoes::paredes`] (ver `malha_salva.rs`). Falha nela não perde o projeto, nem fluxo que
//!    passe do limite de tamanho só nela: o modelo fica como a exportação o deixou, com um aviso no
//!    relatório.
//! 7. O IFC é escrito num buffer que recusa passar de [`Opcoes::ifc_maximo`] e para quando cancelado.
//! 8. A altura de cada pavimento, que a biblioteca escreve só num atributo, vai para a posição dele, e sai
//!    da posição dos elementos: nada muda de lugar (ver `pavimentos.rs`). Vale o mesmo limite. IFC fora do
//!    que a biblioteca escreve não é mexido, com um aviso no relatório.
//!
//! # Cancelamento
//!
//! A `rvt` tem um [`CancelToken`], consultado a cada 1 MiB lido, a cada 256 candidatos, antes de
//! cada fluxo de partição e depois de cada laço. Não é consultado em todas as etapas: o
//! cancelamento é **cooperativo**. Depois de um [`Erro::TempoEsgotado`] a thread pode continuar viva
//! até o próximo ponto de consulta, sem prender o chamador, e conta em [`leituras_em_andamento`].
//!
//! # Memória e leituras soltas
//!
//! Como a thread solta pode segurar memória, um contador global ([`leituras_em_andamento`]) limita
//! quantas leituras existem ao mesmo tempo: com a conta cheia ([`Opcoes::leituras_simultaneas_maximas`],
//! padrão 1), `ler_bytes` e `ler_arquivo` devolvem [`Erro::Ocupado`].
//!
//! # O que é protegido e o que NÃO é
//!
//! - **Protegido:** panic dentro da `rvt`, inclusive o que sai da etapa de malhas (ela usa threads
//!   próprias e repassa o panic para a thread de leitura); arquivo que não é Revit; versão que a
//!   `rvt` não declara; fluxo grande demais ([`Opcoes::conteudo_maximo_por_fluxo`]); IFC grande demais
//!   ([`Opcoes::ifc_maximo`]); tempo máximo, com cancelamento cooperativo.
//! - **Informado, não protegido:** as paradas por orçamento de trabalho e por limite de varredura que
//!   a `rvt` informa, os gráficos salvos não lidos e os registros sem dono declarado ficam em
//!   [`Relatorio::incompleto`], em português. Parada que a `rvt` não informa (em thread auxiliar, ver
//!   `budget.rs` na biblioteca) não aparece em lugar nenhum.
//! - **NÃO protegido:** falta de memória e estouro de pilha **abortam o processo**; `catch_unwind`
//!   não os pega. A `rvt` não tem teto de memória total: o limite por fluxo vale para cada fluxo, não
//!   para a soma. O que limita o estrago é o [`Opcoes::tempo_maximo`] junto com o limite de leituras
//!   simultâneas.
//!
//! # Panic
//!
//! Nenhum panic hook é instalado ou trocado. Isto exige `panic = "unwind"` (o padrão do Cargo); com
//! `panic = "abort"` a crate não compila.
//!
//! # Sobre a saída
//!
//! O IFC é o que a `rvt` exporta: o que ela declara como aproximado vem listado em
//! [`Relatorio::aproximados`]. Este leitor muda duas coisas nele:
//!
//! - a altura dos pavimentos vai para a posição deles, em todos os modos;
//! - sai o corte (`IfcRelVoidsElement`) das paredes que vieram da malha, que já têm o furo; o vínculo fica
//!   em [`Relatorio::vinculos_de_vaos`]. [`Paredes::SoCalculada`] não tira corte nenhum, e a parede fica
//!   como a `rvt` a escreveu.
//!
//! O [`Relatorio::confianca`] é o que a própria `rvt` declara para a versão do Revit, não uma medição deste
//! leitor.

#![forbid(unsafe_code)]

#[cfg(panic = "abort")]
compile_error!(
    "leitor_rvt precisa de panic = \"unwind\": a proteção contra panic da leitura usa catch_unwind"
);

pub mod comparacao;
pub mod erro;
mod malha_salva;
pub mod mesmo_espaco;
pub mod opcoes;
mod pavimentos;
pub mod relatorio;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use rvt::control::{CancelToken, WalkerControl};
use rvt::ifc::entities::{IfcEntity, PropertySet, PropertyValue};
use rvt::ifc::saved_meshes::{
    RAILING_NO_BODY_SOURCE, SAVED_MESH_BODY_SOURCE, TOPOSOLID_NO_BODY_SOURCE,
    attach_scoped_with_control, default_scope,
};
use rvt::ifc::step_writer::{StepOptions, element_global_ids, write_step_to};
use rvt::ifc::{
    ExportNote, ExportOptions, ExportRun, IfcModel, run_export_with_limits_and_control,
};
use rvt::reader::{OpenLimits, RevitFile, UnreadKind, UnreadStream};
use rvt::walker::WalkerLimits;

use malha_salva::{Conferencia, Parada, Passada};

pub use erro::Erro;
pub use opcoes::{Opcoes, Paredes};
pub use relatorio::{
    Aproximado, Confianca, MotivoDeConferir, ParedeAConferir, Relatorio, VinculoDeVao,
};

/// Pilha da thread de leitura: a decodificação da `rvt` é recursiva em alguns pontos.
const PILHA_THREAD: usize = 64 * 1024 * 1024;

/// Assinatura de contêiner OLE/CFB, que todo arquivo do Revit tem no começo.
const ASSINATURA_OLE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// O `NOTICE` da biblioteca `rvt`, inteiro: a Apache-2.0 pede que ele acompanhe o programa que a leva.
pub const AVISO_DA_RVT: &str = include_str!("../licencas/NOTICE-rvt.txt");

/// Um projeto lido: o IFC4 em memória e o relatório do que a leitura encontrou.
pub struct Leitura {
    /// IFC4 em STEP, pronto para `leitor_ifc::ler_bytes`.
    pub ifc: Vec<u8>,
    /// Contagens, aproximados, avisos e tempos.
    pub relatorio: Relatorio,
}

// `Debug` à mão: o IFC tem vários megabytes e não serve no log.
impl std::fmt::Debug for Leitura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Leitura")
            .field("ifc", &format_args!("{} bytes", self.ifc.len()))
            .field("relatorio", &self.relatorio)
            .finish()
    }
}

/// Lê um arquivo .rvt do disco.
///
/// Recusa o que não é arquivo comum (pasta, FIFO...) antes de abrir, confere o tamanho pelos
/// metadados contra o limite, lê no máximo `limite + 1` bytes e exige que o que foi lido tenha o
/// tamanho dos metadados ([`Erro::ArquivoMudou`] se não tiver); depois segue como [`ler_bytes`].
/// A leitura do disco não entra no [`Opcoes::tempo_maximo`].
pub fn ler_arquivo(caminho: impl AsRef<Path>, opcoes: &Opcoes) -> Result<Leitura, Erro> {
    let caminho = caminho.as_ref();
    let nao_abriu = |e: std::io::Error| Erro::NaoAbriu { tipo: e.kind() };
    // Antes do `open`: abrir um FIFO bloquearia para sempre.
    if !std::fs::metadata(caminho).map_err(nao_abriu)?.is_file() {
        return Err(Erro::NaoEArquivo);
    }
    // Com a conta de leituras cheia não adianta gastar disco.
    if leituras_em_andamento() >= opcoes.leituras_simultaneas_maximas {
        return Err(Erro::Ocupado);
    }
    let mut arquivo = std::fs::File::open(caminho).map_err(nao_abriu)?;
    let metadados = arquivo.metadata().map_err(nao_abriu)?;
    if !metadados.is_file() {
        return Err(Erro::NaoEArquivo);
    }
    let tamanho = metadados.len();
    let limite = opcoes.tamanho_maximo_arquivo;
    if tamanho > limite {
        return Err(Erro::ArquivoGrande { tamanho, limite });
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(usize::try_from(tamanho).unwrap_or(usize::MAX))
        .map_err(|_| Erro::ArquivoGrande { tamanho, limite })?;
    // `take(limite + 1)`: protege a memória mesmo que o arquivo cresça depois dos metadados.
    (&mut arquivo)
        .take(limite.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(nao_abriu)?;
    let lidos = bytes.len() as u64;
    if lidos > limite {
        return Err(Erro::ArquivoGrande {
            tamanho: lidos,
            limite,
        });
    }
    if lidos != tamanho {
        return Err(Erro::ArquivoMudou);
    }
    ler_bytes(bytes, opcoes)
}

/// O ano da versão do Revit em que o projeto foi salvo, sem ler o resto dele. Serve para recusar logo a versão
/// que quem chama não aceita; a leitura completa só a informa no fim.
///
/// `None` se o ano não saiu, por qualquer motivo (não abriu, não é do Revit, passa do limite, está danificado):
/// quem diz o motivo é [`ler_arquivo`]. Lê o arquivo inteiro para a memória, na thread de quem chamou, e o solta.
pub fn ano_do_arquivo(caminho: impl AsRef<Path>, opcoes: &Opcoes) -> Option<u32> {
    let caminho = caminho.as_ref();
    // Antes do `open`: abrir um FIFO bloquearia para sempre.
    if !std::fs::metadata(caminho).ok()?.is_file() {
        return None;
    }
    let limites = OpenLimits {
        max_file_bytes: opcoes.tamanho_maximo_arquivo,
        max_stream_bytes: opcoes.conteudo_maximo_por_fluxo,
        ..OpenLimits::default()
    };
    catch_unwind(AssertUnwindSafe(|| {
        let mut arquivo = RevitFile::open_with_limits(caminho, limites).ok()?;
        Some(arquivo.basic_file_info().ok()?.version)
    }))
    .ok()
    .flatten()
}

/// Lê um projeto do Revit que já está na memória (aceita `Vec<u8>`, sem cópia, ou `&[u8]`).
pub fn ler_bytes(bytes: impl Into<Vec<u8>>, opcoes: &Opcoes) -> Result<Leitura, Erro> {
    ler_com(bytes.into(), opcoes, Box::new(leitor_rvt))
}

/// Leituras da `rvt` ativas agora no processo: as que o chamador ainda espera e as que ele
/// abandonou por [`Erro::TempoEsgotado`], mas cuja thread ainda não terminou. Quando chega a
/// [`Opcoes::leituras_simultaneas_maximas`], novas leituras devolvem [`Erro::Ocupado`].
pub fn leituras_em_andamento() -> usize {
    LEITURAS_ATIVAS.load(Ordering::SeqCst)
}

/// Contador global (um por processo: a memória que as leituras soltas seguram também é do processo).
static LEITURAS_ATIVAS: AtomicUsize = AtomicUsize::new(0);

/// Uma vaga no contador. Vive dentro da thread de leitura e devolve a vaga no `Drop`, qualquer
/// que seja o jeito de a thread acabar (resultado, erro, panic).
struct Vaga;

impl Vaga {
    /// Reserva uma vaga, ou `Err(Ocupado)` se já houver `maximo` leituras ativas.
    fn reservar(maximo: usize) -> Result<Self, Erro> {
        LEITURAS_ATIVAS
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |ativas| {
                (ativas < maximo).then_some(ativas + 1)
            })
            .map(|_| Self)
            .map_err(|_| Erro::Ocupado)
    }
}

impl Drop for Vaga {
    fn drop(&mut self) {
        LEITURAS_ATIVAS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// O que a thread devolve: o projeto pronto, ou o erro já traduzido.
type Resultado = Result<Leitura, Erro>;

/// Função que faz a leitura de verdade. Recebe os bytes, as opções e a bandeira de cancelamento;
/// existe como tipo para os testes injetarem um leitor que dá panic ou que demora.
type LeitorInterno = Box<dyn FnOnce(Vec<u8>, Opcoes, CancelToken) -> Resultado + Send + 'static>;

fn ler_com(bytes: Vec<u8>, opcoes: &Opcoes, leitor: LeitorInterno) -> Resultado {
    let tamanho = bytes.len() as u64;
    if tamanho > opcoes.tamanho_maximo_arquivo {
        return Err(Erro::ArquivoGrande {
            tamanho,
            limite: opcoes.tamanho_maximo_arquivo,
        });
    }
    conferir_assinatura(&bytes)?;

    // A vaga é reservada aqui e entregue à thread, que a devolve ao terminar (se a thread não
    // puder ser criada, a vaga some junto com a função e é devolvida também).
    let vaga = Vaga::reservar(opcoes.leituras_simultaneas_maximas)?;

    let cancelar = CancelToken::new();
    let cancelar_thread = cancelar.clone();
    let opcoes_thread = opcoes.clone();
    let (envio, recebimento) = mpsc::channel::<Resultado>();

    let thread = std::thread::Builder::new()
        .name("leitor_rvt".to_string())
        .stack_size(PILHA_THREAD)
        .spawn(move || {
            let resultado = catch_unwind(AssertUnwindSafe(|| {
                leitor(bytes, opcoes_thread, cancelar_thread)
            }))
            .unwrap_or_else(|carga| {
                Err(Erro::danificado(format!(
                    "panic na leitura: {}",
                    texto_do_panic(carga.as_ref())
                )))
            });
            // A vaga é devolvida ANTES de entregar o resultado: quem recebe o resultado e já lê de
            // novo não pode esbarrar na própria thread, que ainda estaria saindo.
            drop(vaga);
            // O chamador pode ter desistido (tempo esgotado): sem receptor, o resultado some.
            let _ = envio.send(resultado);
        });
    // Resultado na mão: a thread já está saindo, e o `join` espera só esse fim. Soltar a alça nessa hora
    // podia derrubar o processo no Linux: o `pthread_detach` da glibc lê a memória da thread depois de
    // marcá-la solta, e outra thread que termina junto pode já ter devolvido essa memória ao sistema.
    // No tempo esgotado não há `join`: a alça é solta antes do sinal de cancelar, com a thread ainda
    // trabalhando (em geral), e o chamador segue em frente; a thread solta termina quando o cancelamento for visto
    // (pode demorar: ver "Cancelamento").
    let thread = match thread {
        Ok(thread) => thread,
        Err(e) => {
            return Err(Erro::danificado(format!(
                "não foi possível criar a thread de leitura: {e}"
            )));
        }
    };

    match recebimento.recv_timeout(opcoes.tempo_maximo) {
        Ok(resultado) => {
            let _ = thread.join();
            resultado
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            drop(thread);
            cancelar.cancel();
            Err(Erro::TempoEsgotado {
                limite: opcoes.tempo_maximo,
            })
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = thread.join();
            Err(Erro::danificado(
                "a thread de leitura terminou sem devolver resultado",
            ))
        }
    }
}

/// Os primeiros bytes têm a assinatura do contêiner OLE. Sem ela (inclusive arquivo vazio), não é
/// projeto do Revit e nem chega à `rvt`.
fn conferir_assinatura(bytes: &[u8]) -> Result<(), Erro> {
    if bytes.len() < ASSINATURA_OLE.len() || bytes[..ASSINATURA_OLE.len()] != ASSINATURA_OLE {
        Err(Erro::NaoERevit)
    } else {
        Ok(())
    }
}

/// O leitor real: abre o projeto com a `rvt`, exporta o modelo e escreve o IFC. Roda dentro da
/// thread de leitura e dentro de `catch_unwind`.
fn leitor_rvt(bytes: Vec<u8>, opcoes: Opcoes, cancelar: CancelToken) -> Resultado {
    let inicio = Instant::now();
    let mut limites = OpenLimits {
        max_file_bytes: opcoes.tamanho_maximo_arquivo,
        max_stream_bytes: opcoes.conteudo_maximo_por_fluxo,
        ..OpenLimits::default()
    };
    limites.inflate_limits.max_output_bytes =
        usize::try_from(opcoes.conteudo_maximo_por_fluxo).unwrap_or(usize::MAX);

    let mut arquivo = RevitFile::open_bytes_with_limits(bytes, limites)
        .map_err(|e| traduzir_erro(&e, &opcoes))?;
    if !e_projeto_revit(&arquivo) {
        // OLE que não é projeto do Revit (um .doc, por exemplo).
        return Err(Erro::NaoERevit);
    }
    let tempo_abrir = inicio.elapsed();

    let controle = WalkerControl::new().with_cancel(cancelar.clone());
    let inicio_conversao = Instant::now();
    let mut run = run_export_with_limits_and_control(
        &mut arquivo,
        &ExportOptions::default(),
        WalkerLimits::default(),
        &controle,
    )
    .map_err(|e| traduzir_erro(&e, &opcoes))?;
    let tempo_converter = inicio_conversao.elapsed();

    // Uma parte que a `rvt` deixou de ler por limite: o modelo sairia pela metade. Recusa antes da
    // versão: com o fluxo de versão cortado, a versão some, e o motivo verdadeiro é o limite.
    // Já o fluxo que acaba antes do tamanho declarado não é culpa de limite nenhum: o arquivo está
    // cortado ou foi copiado pela metade.
    if let Some(cortado) = run.unread.iter().find(|u| u.kind == UnreadKind::CutShort) {
        return Err(Erro::danificado(cortado.to_string()));
    }
    if !run.unread.is_empty() {
        return Err(Erro::ConteudoGrande {
            limite: opcoes.conteudo_maximo_por_fluxo,
        });
    }
    let confianca = classificar_versao(run.diagnostics.input.revit_version)?;
    let ano = run.diagnostics.input.revit_version.unwrap_or_default();

    let inicio_malha = Instant::now();
    let malha = segunda_passada(&mut arquivo, &mut run.model, &opcoes, &controle, &cancelar)?;
    let tempo_malha = match malha {
        Malha::NaoRodou => Duration::ZERO,
        _ => inicio_malha.elapsed(),
    };

    let inicio_escrita = Instant::now();
    let mut escrita = Escrita {
        bytes: Vec::new(),
        limite: opcoes.ifc_maximo,
        cancelar: &cancelar,
        estourou: false,
        cancelada: false,
    };
    if write_step_to(&run.model, &StepOptions::default(), &mut escrita).is_err() {
        return Err(if escrita.estourou {
            Erro::ConteudoGrande {
                limite: opcoes.ifc_maximo,
            }
        } else if escrita.cancelada {
            Erro::TempoEsgotado {
                limite: opcoes.tempo_maximo,
            }
        } else {
            Erro::danificado("falha ao escrever o IFC")
        });
    }
    if cancelar.is_cancelled() {
        return Err(Erro::TempoEsgotado {
            limite: opcoes.tempo_maximo,
        });
    }
    let mut relatorio = montar_relatorio(&run.model, ano, confianca);
    anotar_paredes(&mut relatorio, &run.model, &malha);
    anotar_a_conferir(&mut relatorio, &run.model, &malha, opcoes.paredes);
    soltar_vaos_da_malha(&mut escrita.bytes, &run.model, &mut relatorio, &malha);
    let aviso_dos_pavimentos = levantar_pavimentos(&mut escrita.bytes, &opcoes, &cancelar)?;
    let tempo_escrever = inicio_escrita.elapsed();

    relatorio.avisos = avisos_da_exportacao(&run);
    relatorio
        .avisos
        .extend(aviso_de_sem_desenho(relatorio.sem_desenho_proprio));
    relatorio.avisos.extend(aviso_dos_pavimentos);
    relatorio.incompleto = sinais_de_incompleto(
        &relatorio.avisos,
        run.diagnostics.work_budget_stops(),
        &sinais_de_notas(&run),
    );
    relatorio
        .incompleto
        .extend(sinais_de_sem_forma(&relatorio.fontes));
    avisar_da_malha(
        &mut relatorio,
        &malha,
        opcoes.paredes,
        run.diagnostics.input.original_path.as_deref(),
    );
    relatorio.tempo_abrir = tempo_abrir;
    relatorio.tempo_converter = tempo_converter;
    relatorio.tempo_malha = tempo_malha;
    relatorio.tempo_escrever = tempo_escrever;
    relatorio.tempo_total = inicio.elapsed();
    Ok(Leitura {
        ifc: escrita.bytes,
        relatorio,
    })
}

/// O que aconteceu com a segunda passada (ver [`malha_salva`]).
enum Malha {
    /// Desligada nas opções, ou o ano do projeto não tem malha que a biblioteca leia.
    NaoRodou,
    /// Rodou até o fim e desenhou paredes ([`Paredes::PelaMalha`]).
    Aplicada(Passada),
    /// Rodou até o fim, comparou e desenhou só as contraditas ([`Paredes::CalculadaConferida`]).
    Conferida(Conferencia),
    /// Deu erro ou passou de um limite no meio, e o modelo ficou como a exportação o deixou. Texto
    /// técnico.
    Falhou(String),
}

impl Malha {
    /// As peças que a segunda passada converteu: nenhuma, se ela não rodou ou falhou.
    fn passada(&self) -> &Passada {
        static NENHUMA: Passada = Passada {
            convertidas: BTreeSet::new(),
            divergentes: BTreeSet::new(),
        };
        match self {
            Self::Aplicada(passada) => passada,
            Self::Conferida(conferencia) => &conferencia.trocadas,
            Self::NaoRodou | Self::Falhou(_) => &NENHUMA,
        }
    }
}

/// Lê a malha salva das paredes para conferir (e desenhar as contraditas) ou para desenhar todas,
/// conforme as opções, quando a biblioteca lê a malha do ano do projeto.
///
/// A passada relê o arquivo. Se um fluxo não for lido inteiro **só nela** (limite de tamanho ou fluxo
/// cortado), a malha pode ter saído pela metade, mas a exportação já leu tudo de que precisava: a
/// passada é descartada como falha e o projeto segue com o contorno calculado. A biblioteca guarda a
/// lista de fluxos não lidos desde a abertura, sem dizer em que etapa foi, então ela é comparada antes e
/// depois.
fn segunda_passada(
    arquivo: &mut RevitFile,
    modelo: &mut IfcModel,
    opcoes: &Opcoes,
    controle: &WalkerControl,
    cancelar: &CancelToken,
) -> Result<Malha, Erro> {
    if opcoes.paredes == Paredes::SoCalculada {
        return Ok(Malha::NaoRodou);
    }
    let Some(escopo) = default_scope(arquivo) else {
        return Ok(Malha::NaoRodou);
    };
    let nao_lidos_antes = arquivo.unread_streams().len();
    let ler_malha = |recorte: &mut IfcModel| {
        let lida = attach_scoped_with_control(arquivo, recorte, escopo, controle);
        if let Some(texto) = texto_dos_nao_lidos(&arquivo.unread_streams()[nao_lidos_antes..]) {
            return Err(texto);
        }
        lida.map(|_| ()).map_err(|e| format!("{e:#}"))
    };
    let resultado = if opcoes.paredes == Paredes::PelaMalha {
        malha_salva::aplicar(modelo, cancelar, ler_malha).map(Malha::Aplicada)
    } else {
        malha_salva::conferir(modelo, cancelar, ler_malha).map(Malha::Conferida)
    };
    match resultado {
        Ok(malha) => Ok(malha),
        Err(Parada::Falhou(texto)) => Ok(Malha::Falhou(texto)),
        Err(Parada::Cancelada) => Err(Erro::TempoEsgotado {
            limite: opcoes.tempo_maximo,
        }),
    }
}

/// Quantos fluxos a leitura da malha não leu inteiros, e por quê. `None` quando leu todos.
fn texto_dos_nao_lidos(nao_lidos: &[UnreadStream]) -> Option<String> {
    if nao_lidos.is_empty() {
        return None;
    }
    let motivos: BTreeSet<&str> = nao_lidos
        .iter()
        .map(|fluxo| match fluxo.kind {
            UnreadKind::StreamTooLarge
            | UnreadKind::MemberTooLarge
            | UnreadKind::InflatedTotalTooLarge => "limite de tamanho",
            UnreadKind::CutShort => "arquivo cortado ou copiado pela metade",
            outro => outro.as_str(),
        })
        .collect();
    let motivos = motivos.into_iter().collect::<Vec<_>>().join("; ");
    Some(format!(
        "{} fluxo(s) do arquivo não foram lidos inteiros na leitura da malha ({motivos})",
        nao_lidos.len()
    ))
}

/// Único ano em que as paredes foram comparadas com o IFC do próprio Revit.
const ANO_MEDIDO: u32 = 2024;

/// Avisos e sinal da segunda passada: a falha dela ou da medição de alguma parede, e o ano que ainda não
/// foi medido.
fn avisar_da_malha(
    relatorio: &mut Relatorio,
    malha: &Malha,
    paredes: Paredes,
    nome_salvo: Option<&str>,
) {
    let nao_medido = |o_que: &str, ano: u32| {
        format!(
            "{o_que}: não medido para o Revit {ano} (só o {ANO_MEDIDO} foi comparado com o IFC do Revit)."
        )
    };
    match malha {
        Malha::NaoRodou => {}
        Malha::Aplicada(_) => {
            if relatorio.ano != ANO_MEDIDO && !relatorio.paredes_da_malha.is_empty() {
                relatorio
                    .avisos
                    .push(nao_medido("Paredes pela malha salva", relatorio.ano));
            }
        }
        Malha::Conferida(conferencia) => {
            if let Some(texto) = conferencia.falhas.values().next() {
                let aviso = format!(
                    "{} parede(s) ficaram sem conferência: a comparação com a malha salva falhou no meio ({texto})",
                    conferencia.falhas.len()
                );
                relatorio.avisos.extend(trocar_nome(&[aviso], nome_salvo));
            }
            if !conferencia.sem_troca.is_empty() {
                relatorio.avisos.push(format!(
                    "{} parede(s) que o desenho salvo contradiz na altura ou na espessura ficaram com o contorno calculado: o desenho não pôde ser usado.",
                    conferencia.sem_troca.len()
                ));
            }
            if relatorio.ano != ANO_MEDIDO
                && !(relatorio.paredes_calculadas.is_empty()
                    && conferencia.trocadas.convertidas.is_empty())
            {
                relatorio.avisos.push(nao_medido(
                    "Paredes calculadas e a conferência delas pela malha salva",
                    relatorio.ano,
                ));
            }
        }
        Malha::Falhou(texto) => {
            let aviso = format!("A malha salva das paredes não foi usada: {texto}");
            relatorio.avisos.extend(trocar_nome(&[aviso], nome_salvo));
            // Na conferência nada falta no modelo: todas as paredes já estão em `paredes_a_conferir`.
            if paredes == Paredes::PelaMalha {
                relatorio.incompleto.push(
                    "A malha salva das paredes não pôde ser lida: elas ficaram como a exportação as deixou, em geral com o contorno calculado, que pode errar os cantos."
                        .to_string(),
                );
            }
        }
    }
}

/// Lista as paredes que a malha salva contradiz (inclusive as que por isso passaram a ser desenhadas por
/// ela), as que não têm malha para conferir e as que a exportação já desenhou pela malha. Só no modo que
/// confere; com a passada que falhou ou não rodou, toda calculada fica sem conferência.
fn anotar_a_conferir(
    relatorio: &mut Relatorio,
    modelo: &IfcModel,
    malha: &Malha,
    paredes: Paredes,
) {
    if paredes != Paredes::CalculadaConferida {
        return;
    }
    let vazia = Conferencia::default();
    let conferencia = match malha {
        Malha::Conferida(conferencia) => conferencia,
        _ => &vazia,
    };
    for (indice, global_id, da_malha) in paredes_com_forma(modelo) {
        let (motivo, diferenca_mm) = match conferencia.divergentes.get(&indice) {
            // Vem antes: a contradita que passou para a malha continua com o motivo e a diferença dela.
            Some(&(motivo, mm)) => (motivo, Some(mm)),
            _ if da_malha => (MotivoDeConferir::JaEmMalha, None),
            None if conferencia.conferidas.contains(&indice) => continue,
            None => (MotivoDeConferir::SemMalha, None),
        };
        relatorio.paredes_a_conferir.push(ParedeAConferir {
            global_id,
            motivo,
            diferenca_mm,
        });
    }
}

/// As paredes com forma do modelo: o índice, o GlobalId (vazio sem um) e se a forma é a malha salva.
fn paredes_com_forma(modelo: &IfcModel) -> impl Iterator<Item = (usize, String, bool)> + '_ {
    let mut global_ids = element_global_ids(modelo);
    modelo
        .entities
        .iter()
        .enumerate()
        .filter_map(move |(indice, entidade)| {
            let IfcEntity::BuildingElement {
                ifc_type,
                property_set,
                extrusion,
                solid_shape,
                representation_map_index,
                ..
            } = entidade
            else {
                return None;
            };
            let com_forma =
                extrusion.is_some() || solid_shape.is_some() || representation_map_index.is_some();
            (malha_salva::e_parede(ifc_type) && com_forma).then(|| {
                let global_id = global_ids.get_mut(indice).and_then(Option::take);
                let da_malha =
                    fonte_de_forma(property_set.as_ref()) == Some(SAVED_MESH_BODY_SOURCE);
                (indice, global_id.unwrap_or_default(), da_malha)
            })
        })
}

/// Separa as paredes com forma entre as da malha salva e as calculadas, e marca as divergentes.
fn anotar_paredes(relatorio: &mut Relatorio, modelo: &IfcModel, malha: &Malha) {
    let passada = malha.passada();
    for (indice, global_id, da_malha) in paredes_com_forma(modelo) {
        if !da_malha {
            relatorio.paredes_calculadas.push(global_id);
            continue;
        }
        let divergente = if passada.convertidas.contains(&indice) {
            passada.divergentes.contains(&indice)
        } else {
            malha_salva::malha_da_exportacao_diverge(&modelo.entities[indice])
        };
        if divergente {
            relatorio
                .paredes_com_malha_divergente
                .push(global_id.clone());
        }
        relatorio.paredes_da_malha.push(global_id);
    }
}

/// Tira do IFC o corte dos vãos de toda parede que veio da malha (da exportação ou da segunda
/// passada) e das outras peças convertidas, e põe os vínculos no relatório.
///
/// Vale também quando a passada só conferiu ou **falhou**: a exportação já pode ter posto parede em
/// malha, e essa malha já tem o furo. Só não mexe em nada quando a passada nem rodou (desligada, ou ano
/// sem malha).
fn soltar_vaos_da_malha(
    ifc: &mut Vec<u8>,
    modelo: &IfcModel,
    relatorio: &mut Relatorio,
    malha: &Malha,
) {
    if matches!(malha, Malha::NaoRodou) {
        return;
    }
    let global_ids = element_global_ids(modelo);
    let em_malha: HashSet<&str> = relatorio
        .paredes_da_malha
        .iter()
        .map(String::as_str)
        .chain(
            malha
                .passada()
                .convertidas
                .iter()
                .filter_map(|&indice| global_ids.get(indice)?.as_deref()),
        )
        .filter(|global_id| !global_id.is_empty())
        .collect();
    let vinculos = malha_salva::soltar_vaos(ifc, &em_malha);
    relatorio.vinculos_de_vaos = vinculos;
}

/// Leva a altura de cada pavimento para a posição dele (ver `pavimentos.rs`). Se o IFC não for como a `rvt`
/// costuma escrever, ele fica como estava, e sai o aviso.
fn levantar_pavimentos(
    ifc: &mut Vec<u8>,
    opcoes: &Opcoes,
    cancelar: &CancelToken,
) -> Result<Option<String>, Erro> {
    match pavimentos::levar_a_altura(ifc, opcoes.ifc_maximo, cancelar) {
        Ok(_) => Ok(None),
        Err(pavimentos::Parada::Inesperado(texto)) => Ok(Some(format!(
            "Os pavimentos ficaram na altura zero, e a altura deles só no atributo: {texto}. Os elementos estão no lugar certo."
        ))),
        Err(pavimentos::Parada::Estourou) => Err(Erro::ConteudoGrande {
            limite: opcoes.ifc_maximo,
        }),
        Err(pavimentos::Parada::Cancelada) => Err(Erro::TempoEsgotado {
            limite: opcoes.tempo_maximo,
        }),
    }
}

/// É projeto do Revit quando tem o fluxo `BasicFileInfo`. Não se usa `has_revit_signature` da `rvt`:
/// ela exige também o fluxo `PartAtom`, que os projetos reais da prova não têm, e recusava todos eles
/// como "não é um projeto do Revit".
fn e_projeto_revit(arquivo: &RevitFile) -> bool {
    arquivo
        .stream_names()
        .iter()
        .any(|nome| nome == rvt::streams::BASIC_FILE_INFO)
}

/// Confiança da versão, ou o erro de versão. Sem ano: desconhecida. Antes de 2008, ou com status
/// que a matriz da `rvt` não declara como `partial` ou `experimental`: não lida.
fn classificar_versao(ano: Option<u32>) -> Result<Confianca, Erro> {
    let ano = ano.ok_or(Erro::VersaoDesconhecida)?;
    if ano < 2008 {
        return Err(Erro::VersaoNaoLida { ano });
    }
    Confianca::da_matriz(&rvt::capability::release_support(ano).status)
        .ok_or(Erro::VersaoNaoLida { ano })
}

/// Traduz um erro da `rvt`. Nenhum texto dela vai para a mensagem ao usuário: o que não tem
/// tradução cai em [`Erro::Danificado`], com o texto só no detalhe técnico.
fn traduzir_erro(erro: &rvt::Error, opcoes: &Opcoes) -> Erro {
    match erro {
        rvt::Error::Io(e) => Erro::NaoAbriu { tipo: e.kind() },
        rvt::Error::NotACfbFile => Erro::NaoERevit,
        rvt::Error::TooLarge { size, limit, .. } => Erro::ArquivoGrande {
            tamanho: *size,
            limite: *limit,
        },
        rvt::Error::DecompressLimitExceeded(_) => Erro::ConteudoGrande {
            limite: opcoes.conteudo_maximo_por_fluxo,
        },
        // Só a nossa bandeira cancela a leitura, e ela só é ligada depois do tempo esgotado.
        rvt::Error::Cancelled => Erro::TempoEsgotado {
            limite: opcoes.tempo_maximo,
        },
        outro => Erro::danificado(outro.to_string()),
    }
}

/// Conta o modelo exportado e monta o relatório com as contagens e os aproximados. Avisos e
/// `incompleto` vêm de quem chama, e os tempos ficam zerados.
fn montar_relatorio(modelo: &IfcModel, ano: u32, confianca: Confianca) -> Relatorio {
    let global_ids = element_global_ids(modelo);
    let mut relatorio = Relatorio {
        ano,
        confianca,
        niveis: modelo.building_storeys.len(),
        ..Relatorio::default()
    };
    for (indice, entidade) in modelo.entities.iter().enumerate() {
        // Com `tag` é um elemento; sem ela, uma relação ou um conjunto que saiu junto com ele.
        if matches!(entidade, IfcEntity::LeftOut { tag: Some(_), .. }) {
            relatorio.sem_desenho_proprio += 1;
        }
        let IfcEntity::BuildingElement {
            ifc_type,
            property_set,
            extrusion,
            solid_shape,
            representation_map_index,
            ..
        } = entidade
        else {
            continue;
        };
        relatorio.elementos += 1;
        *relatorio
            .elementos_por_tipo
            .entry(ifc_type.clone())
            .or_default() += 1;
        if extrusion.is_some() || solid_shape.is_some() || representation_map_index.is_some() {
            relatorio.elementos_com_forma += 1;
        }
        if let Some(fonte) = fonte_de_forma(property_set.as_ref()) {
            *relatorio.fontes.entry(fonte.to_string()).or_default() += 1;
            if aproximada(fonte) {
                relatorio.aproximados.push(Aproximado {
                    global_id: global_ids
                        .get(indice)
                        .cloned()
                        .flatten()
                        .unwrap_or_default(),
                    tipo: ifc_type.clone(),
                    motivo: fonte.to_string(),
                });
            }
        }
    }
    relatorio
}

/// O valor da propriedade `BodySource` do conjunto do elemento, quando ele tem um texto.
fn fonte_de_forma(conjunto: Option<&PropertySet>) -> Option<&str> {
    conjunto?
        .properties
        .iter()
        .find(|propriedade| propriedade.name == "BodySource")
        .and_then(|propriedade| match &propriedade.value {
            PropertyValue::Text(texto) => Some(texto.as_str()),
            _ => None,
        })
}

/// A origem da forma é aproximada quando a `rvt` desenhou uma caixa (reta, girada ou inclinada) no
/// lugar da forma reconstruída.
///
/// As fontes da 0.31.0 com "box" no nome: `partition_element_record_bbox`,
/// `partition_family_instance_turned_box`, `partition_family_instance_oriented_box` (montante e painel de
/// parede cortina) e `partition_beam_box_along_axis` (viga maior que o eixo dela). O
/// `partition_element_record_bbox_thin_axis` não é uma delas: é um valor de `ThicknessSource`, a origem
/// da espessura da parede, e não chega aqui.
/// As `none_*_record_box_withheld` não são caixa: o elemento saiu **sem** forma (ver
/// [`sinais_de_sem_forma`]). A parede `partition_element_record_join_trimmed` parte da caixa do registro,
/// mas é cortada nos encontros e conta como calculada: a conferência pela malha é que a examina.
fn aproximada(fonte: &str) -> bool {
    ["bbox", "turned_box", "oriented_box", "beam_box"]
        .iter()
        .any(|caixa| fonte.contains(caixa))
}

/// Sinal, em português, dos elementos que a `rvt` deixou sem forma de propósito: sem a malha salva, só
/// restava a caixa do registro, que não se parece com a peça.
fn sinais_de_sem_forma(fontes: &BTreeMap<String, usize>) -> Vec<String> {
    [
        (RAILING_NO_BODY_SOURCE, "guarda-corpo(s)"),
        (TOPOSOLID_NO_BODY_SOURCE, "terreno(s)"),
    ]
    .into_iter()
    .filter_map(|(fonte, nome)| {
        let quantos = fontes.get(fonte)?;
        Some(format!(
            "{quantos} {nome} saíram sem forma: o desenho deles não pôde ser lido do arquivo."
        ))
    })
    .collect()
}

/// Aviso dos elementos que a `rvt` tirou por não terem desenho próprio. Não é sinal de incompleto:
/// segundo a biblioteca, o IFC do Revit também não os traz. Só os pares confirmaram isso.
fn aviso_de_sem_desenho(quantos: usize) -> Option<String> {
    (quantos > 0).then(|| {
        format!(
            "{quantos} elemento(s) ficaram fora do IFC por não terem desenho próprio: em geral são famílias feitas só de outras famílias, que saem cada uma por si. Confira se faltou alguma parede ou laje."
        )
    })
}

/// Avisos da biblioteca e da exportação, com o nome do arquivo salvo trocado por `(arquivo)`.
fn avisos_da_exportacao(run: &ExportRun) -> Vec<String> {
    let avisos: Vec<String> = run
        .diagnostics
        .warnings
        .iter()
        .cloned()
        .chain(run.notes.iter().map(|nota| nota.to_string()))
        .collect();
    trocar_nome(&avisos, run.diagnostics.input.original_path.as_deref())
}

/// Troca o nome do arquivo salvo, quando a `rvt` o informa num aviso, por `(arquivo)`. O aviso
/// continua existindo e dizendo o que aconteceu. Nome ausente ou vazio: nada muda.
fn trocar_nome(avisos: &[String], nome_salvo: Option<&str>) -> Vec<String> {
    match nome_salvo.filter(|nome| !nome.is_empty()) {
        Some(nome) => avisos
            .iter()
            .map(|aviso| aviso.replace(nome, "(arquivo)"))
            .collect(),
        None => avisos.to_vec(),
    }
}

/// O que as notas da exportação (`run.notes`) dizem de partes que faltam no IFC.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct SinaisDeNotas {
    /// A `rvt` anotou que os gráficos salvos do projeto não puderam ser lidos.
    malhas_puladas: bool,
    /// As escadas de vários pavimentos não puderam ser lidas: faltam as cópias dos andares de cima.
    escadas_puladas: bool,
    /// Trechos de escada de vários pavimentos que ficaram sem cópia.
    escadas_sem_copia: usize,
}

/// Lê as notas da exportação e diz quais delas indicam partes que faltam.
fn sinais_de_notas(run: &ExportRun) -> SinaisDeNotas {
    let mut sinais = SinaisDeNotas::default();
    for nota in &run.notes {
        match nota {
            ExportNote::SavedMeshesSkipped { .. } => sinais.malhas_puladas = true,
            ExportNote::MultistoryStairsSkipped { .. } => sinais.escadas_puladas = true,
            ExportNote::MultistoryStairs { left_out, .. } => {
                sinais.escadas_sem_copia += *left_out;
            }
            _ => {}
        }
    }
    sinais
}

/// Sinais, em português, de que o modelo pode estar incompleto. Vazio = nada indica falta.
///
/// `paradas` é o orçamento de trabalho que a `rvt` gastou. Os avisos "Work budget reached" já vêm
/// dele, então não são contados de novo a partir de `avisos`. `notas` vem de [`sinais_de_notas`].
fn sinais_de_incompleto(
    avisos: &[String],
    paradas: Option<&BTreeMap<String, usize>>,
    notas: &SinaisDeNotas,
) -> Vec<String> {
    let mut sinais = Vec::new();
    let vezes: usize = paradas.map_or(0, |p| p.values().sum());
    if vezes > 0 {
        sinais.push(format!(
            "A leitura parou {vezes} vez(es) no limite de trabalho: parte do que ela leria pode estar faltando no IFC."
        ));
    }
    let varreduras = avisos
        .iter()
        .filter(|aviso| aviso.starts_with("walker-max-"))
        .count();
    if varreduras > 0 {
        sinais.push(format!(
            "A varredura do arquivo atingiu {varreduras} limite(s) e pode ter deixado de fora parte do conteúdo."
        ));
    }
    if notas.malhas_puladas {
        sinais.push(
            "Os gráficos salvos do projeto não puderam ser lidos: as formas desses elementos podem estar faltando."
                .to_string(),
        );
    }
    if notas.escadas_puladas {
        sinais.push(
            "As escadas de vários pavimentos não puderam ser lidas: as cópias dos andares de cima estão faltando."
                .to_string(),
        );
    }
    if notas.escadas_sem_copia > 0 {
        sinais.push(format!(
            "{} trecho(s) de escada de vários pavimentos ficaram sem cópia.",
            notas.escadas_sem_copia
        ));
    }
    // Cada aviso dá no máximo um sinal: os da `rvt` que apontam o que falta, ou o de registro sem dono.
    for aviso in avisos {
        if let Some(sinal) = sinal_de_aviso_rvt(aviso) {
            sinais.push(sinal);
        } else if aviso.contains("likely incomplete") {
            sinais.push(match primeiro_numero(aviso) {
                Some(n) => format!(
                    "{n} registro(s) sem dono declarado: em geral são elementos apagados, mas podem ser peças que faltam."
                ),
                None => "Há registros sem dono declarado: em geral são elementos apagados, mas podem ser peças que faltam."
                    .to_string(),
            });
        }
    }
    sinais
}

/// Sinal, em português, de um aviso da `rvt` que aponta pavimento, registro ou fase que faltam.
/// `None` para os outros avisos.
fn sinal_de_aviso_rvt(aviso: &str) -> Option<String> {
    if aviso.contains("No Revit levels were recovered") {
        Some("Nenhum pavimento foi recuperado: os elementos saíram sem pavimento.".to_string())
    } else if aviso.contains("no element record is read") {
        Some(
            "A tabela de elementos do arquivo tem um formato que não é reconhecido: os registros de elementos não foram lidos."
                .to_string(),
        )
    } else if aviso.contains("have an entry block that does not read") {
        Some(match primeiro_numero(aviso) {
            Some(n) => format!("Na busca de áreas, {n} registro(s) não puderam ser interpretados: podem faltar áreas do projeto."),
            None => "Na busca de áreas, há registros que não puderam ser interpretados: podem faltar áreas do projeto.".to_string(),
        })
    } else if aviso.contains("phases could not be read") {
        Some(
            "As fases do projeto não puderam ser lidas: podem ter saído elementos que não existem na fase exportada."
                .to_string(),
        )
    } else {
        None
    }
}

/// O primeiro campo do aviso, se for um número (a `rvt` começa alguns avisos pela contagem).
fn primeiro_numero(aviso: &str) -> Option<usize> {
    aviso.split_whitespace().next().and_then(|p| p.parse().ok())
}

/// Destino do IFC: guarda os bytes até `limite` e recusa o que passar, ou o que for escrito depois
/// de cancelado.
struct Escrita<'a> {
    bytes: Vec<u8>,
    limite: u64,
    cancelar: &'a CancelToken,
    estourou: bool,
    cancelada: bool,
}

impl Write for Escrita<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.cancelar.is_cancelled() {
            self.cancelada = true;
            return Err(std::io::Error::other("leitura cancelada"));
        }
        if self.bytes.len() as u64 + buf.len() as u64 > self.limite {
            self.estourou = true;
            return Err(std::io::Error::other("IFC acima do limite"));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Texto de um panic capturado (`&str` ou `String`; qualquer outra carga vira texto fixo).
fn texto_do_panic(carga: &(dyn std::any::Any + Send)) -> String {
    carga
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| carga.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "panic sem texto".to_string())
}

/// Peças para os testes de `tests/` injetarem leitores que dão panic ou demoram, e para conferir a
/// versão sem um arquivo. Não faz parte da API: pode mudar sem aviso.
#[doc(hidden)]
pub mod interno_para_testes {
    use super::*;

    /// Lê como [`ler_bytes`], mas com um leitor injetado no lugar da `rvt`.
    pub fn ler_bytes_com_leitor(
        bytes: impl Into<Vec<u8>>,
        opcoes: &Opcoes,
        leitor: Leitor,
    ) -> Result<Leitura, Erro> {
        ler_com(bytes.into(), opcoes, leitor.0)
    }

    /// Leitor injetado.
    pub struct Leitor(LeitorInterno);

    /// Leitor que dá panic com este texto.
    pub fn leitor_com_panic(texto: &'static str) -> Leitor {
        Leitor(Box::new(move |_, _, _| panic!("{texto}")))
    }

    /// Leitor que dá panic com uma carga que não é texto.
    pub fn leitor_com_panic_sem_texto() -> Leitor {
        Leitor(Box::new(|_, _, _| std::panic::panic_any(42u8)))
    }

    /// Leitor lento: espera `duracao` em passos de 5 ms. Se `respeita_cancelamento`, sai assim que o
    /// chamador desiste. Ao terminar (de qualquer jeito) liga `terminou`.
    pub fn leitor_lento(
        duracao: Duration,
        respeita_cancelamento: bool,
        terminou: Arc<AtomicBool>,
    ) -> Leitor {
        Leitor(Box::new(move |_, _, cancelar| {
            let inicio = Instant::now();
            while inicio.elapsed() < duracao {
                if respeita_cancelamento && cancelar.is_cancelled() {
                    terminou.store(true, Ordering::SeqCst);
                    return Err(Erro::danificado("leitura cancelada"));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            terminou.store(true, Ordering::SeqCst);
            Err(Erro::danificado("leitor lento terminou"))
        }))
    }

    /// Leitor que dá erro na hora, mas cuja thread ainda leva `demora` para sair: um valor `thread_local`
    /// espera no `Drop` e só então liga `saiu`. Serve para provar que a leitura espera a thread acabar.
    pub fn leitor_de_saida_lenta(demora: Duration, saiu: Arc<AtomicBool>) -> Leitor {
        struct NaSaida(Duration, Arc<AtomicBool>);
        impl Drop for NaSaida {
            fn drop(&mut self) {
                std::thread::sleep(self.0);
                self.1.store(true, Ordering::SeqCst);
            }
        }
        thread_local! {
            static NA_SAIDA: std::cell::RefCell<Option<NaSaida>> = const { std::cell::RefCell::new(None) };
        }
        Leitor(Box::new(move |_, _, _| {
            NA_SAIDA.with(|v| *v.borrow_mut() = Some(NaSaida(demora, saiu)));
            Err(Erro::danificado("leitor de saída lenta"))
        }))
    }

    /// A mesma regra de versão que [`ler_arquivo`] aplica depois de abrir o projeto.
    pub fn classificar_versao(ano: Option<u32>) -> Result<Confianca, Erro> {
        super::classificar_versao(ano)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use rvt::ifc::entities::Property;

    #[test]
    fn assinatura_e_conferida_antes_da_biblioteca() {
        assert_eq!(conferir_assinatura(b""), Err(Erro::NaoERevit));
        assert_eq!(conferir_assinatura(b"D0CF11E0"), Err(Erro::NaoERevit));
        assert_eq!(conferir_assinatura(&ASSINATURA_OLE), Ok(()));
    }

    #[test]
    fn bbox_e_turned_box_sao_aproximadas() {
        assert!(aproximada("partition_element_record_bbox"));
        assert!(aproximada("partition_family_instance_turned_box"));
        assert!(aproximada("partition_family_instance_oriented_box"));
        assert!(aproximada("partition_beam_box_along_axis"));
        assert!(!aproximada("native_slab_shape_edit"));
        assert!(!aproximada("partition_element_record_join_trimmed"));
        // Valor de `ThicknessSource`, que nunca é a fonte da forma. Se um dia for, é caixa.
        assert!(aproximada("partition_element_record_bbox_thin_axis"));
        // Sem forma não é forma aproximada: vira sinal de incompleto.
        assert!(!aproximada(RAILING_NO_BODY_SOURCE));
        assert!(!aproximada(TOPOSOLID_NO_BODY_SOURCE));
    }

    #[test]
    fn quem_a_biblioteca_deixou_sem_forma_vira_sinal() {
        assert!(sinais_de_sem_forma(&BTreeMap::new()).is_empty());
        let fontes = BTreeMap::from([
            ("saved_graphics_mesh".to_string(), 7),
            (RAILING_NO_BODY_SOURCE.to_string(), 3),
            (TOPOSOLID_NO_BODY_SOURCE.to_string(), 1),
        ]);
        let sinais = sinais_de_sem_forma(&fontes);
        assert_eq!(sinais.len(), 2, "{sinais:?}");
        assert!(sinais[0].starts_with("3 guarda-corpo(s) saíram sem forma"));
        assert!(sinais[1].starts_with("1 terreno(s) saíram sem forma"));
    }

    #[test]
    fn le_o_bodysource_do_conjunto() {
        let conjunto = PropertySet {
            name: "Pset_RevitType_Wall".into(),
            properties: vec![Property {
                name: "BodySource".into(),
                value: PropertyValue::Text("partition_element_record_bbox".into()),
            }],
        };
        assert_eq!(
            fonte_de_forma(Some(&conjunto)),
            Some("partition_element_record_bbox")
        );
        assert_eq!(fonte_de_forma(None), None);
    }

    #[test]
    fn versao_sem_ano_antiga_ou_nao_declarada() {
        assert_eq!(classificar_versao(None), Err(Erro::VersaoDesconhecida));
        assert_eq!(
            classificar_versao(Some(2007)),
            Err(Erro::VersaoNaoLida { ano: 2007 })
        );
        assert_eq!(
            classificar_versao(Some(2030)),
            Err(Erro::VersaoNaoLida { ano: 2030 })
        );
        assert_eq!(classificar_versao(Some(2024)), Ok(Confianca::Parcial));
        assert_eq!(classificar_versao(Some(2019)), Ok(Confianca::Experimental));
    }

    #[test]
    fn nome_do_arquivo_vira_arquivo_nos_avisos() {
        let avisos = vec![
            "abrindo projeto.rvt falhou".to_string(),
            "sem nome nenhum".to_string(),
        ];
        assert_eq!(
            trocar_nome(&avisos, Some("projeto.rvt")),
            vec![
                "abrindo (arquivo) falhou".to_string(),
                "sem nome nenhum".to_string()
            ]
        );
        assert_eq!(trocar_nome(&avisos, None), avisos);
        assert_eq!(trocar_nome(&avisos, Some("")), avisos);
    }

    #[test]
    fn sem_sinal_nenhum_nao_marca_incompleto() {
        assert!(sinais_de_incompleto(&[], None, &SinaisDeNotas::default()).is_empty());
        let vazio = BTreeMap::new();
        assert!(sinais_de_incompleto(&[], Some(&vazio), &SinaisDeNotas::default()).is_empty());
        assert!(
            sinais_de_incompleto(
                &["aviso comum".to_string()],
                None,
                &SinaisDeNotas::default()
            )
            .is_empty()
        );
    }

    #[test]
    fn cada_sinal_vira_um_texto_em_portugues() {
        let avisos = vec![
            "walker-max-candidates: limite atingido".to_string(),
            "12 element record(s) in this file belong to ElementIds its element table does not declare, so they are not exported; the model is likely incomplete (RE-30).".to_string(),
            "Work budget reached: leitor stopped 2 time(s) at its work budget, missing from the export.".to_string(),
        ];
        let paradas = BTreeMap::from([("leitor".to_string(), 2usize)]);
        let notas = SinaisDeNotas {
            malhas_puladas: true,
            ..Default::default()
        };
        let sinais = sinais_de_incompleto(&avisos, Some(&paradas), &notas);
        assert_eq!(sinais.len(), 4, "{sinais:?}");
        assert!(sinais[0].contains("2 vez(es)"), "{sinais:?}");
        assert!(sinais[1].contains("atingiu 1 limite(s)"), "{sinais:?}");
        assert!(sinais[2].contains("gráficos salvos"), "{sinais:?}");
        assert!(
            sinais[3].starts_with("12 registro(s) sem dono declarado"),
            "{sinais:?}"
        );
        for sinal in &sinais {
            for termo_interno in ["walker", "rvt", "likely", "missing", "Work budget"] {
                assert!(!sinal.contains(termo_interno), "{sinal}");
            }
        }
        let sem_numero = sinais_de_incompleto(
            &["x likely incomplete".to_string()],
            None,
            &SinaisDeNotas::default(),
        );
        assert!(
            sem_numero[0].starts_with("Há registros sem dono declarado"),
            "{sem_numero:?}"
        );
    }

    #[test]
    fn sinais_novos_da_rvt_e_das_notas_viram_texto_em_portugues() {
        // Os avisos e as notas que a `rvt` manda (ver `sinal_de_aviso_rvt`), um por sinal.
        let avisos = vec![
            "No Revit levels were recovered: the IFC has no storey, and its elements are contained in the building (RE-124).".to_string(),
            "Global/ElemTable's records fit neither its 28- nor its 40-byte layout, so the declared ElementIds are not known and no element record is read (#421).".to_string(),
            "3 declared chain record(s), counted by ElementId, of this Revit 2024 or later file have an entry block that does not read in some partition (RE-333).".to_string(),
            "declared chain record(s) have an entry block that does not read in some partition.".to_string(),
            "The project's phases could not be read (erro); elements that do not exist in the export phase are written (#328, RE-184).".to_string(),
        ];
        let notas = SinaisDeNotas {
            escadas_puladas: true,
            escadas_sem_copia: 2,
            ..Default::default()
        };
        let sinais = sinais_de_incompleto(&avisos, None, &notas);
        assert_eq!(sinais.len(), 7, "{sinais:?}");
        assert_eq!(
            sinais[0],
            "As escadas de vários pavimentos não puderam ser lidas: as cópias dos andares de cima estão faltando."
        );
        assert_eq!(
            sinais[1],
            "2 trecho(s) de escada de vários pavimentos ficaram sem cópia."
        );
        assert_eq!(
            sinais[2],
            "Nenhum pavimento foi recuperado: os elementos saíram sem pavimento."
        );
        assert_eq!(
            sinais[3],
            "A tabela de elementos do arquivo tem um formato que não é reconhecido: os registros de elementos não foram lidos."
        );
        assert_eq!(
            sinais[4],
            "Na busca de áreas, 3 registro(s) não puderam ser interpretados: podem faltar áreas do projeto."
        );
        assert_eq!(
            sinais[5],
            "Na busca de áreas, há registros que não puderam ser interpretados: podem faltar áreas do projeto."
        );
        assert_eq!(
            sinais[6],
            "As fases do projeto não puderam ser lidas: podem ter saído elementos que não existem na fase exportada."
        );
        // O aviso de registro sem dono ("likely incomplete") não pode virar um segundo sinal
        // quando o mesmo aviso já virou sinal da `rvt`.
        let duplo = sinais_de_incompleto(
            &["2 declared chain record(s) have an entry block that does not read; likely incomplete".to_string()],
            None,
            &SinaisDeNotas::default(),
        );
        assert_eq!(duplo.len(), 1, "{duplo:?}");
        assert_eq!(
            duplo[0],
            "Na busca de áreas, 2 registro(s) não puderam ser interpretados: podem faltar áreas do projeto."
        );
        // Nenhum texto deixa termo em inglês nem o nome da biblioteca à mostra.
        for sinal in &sinais {
            for termo_ingles in [
                "rvt",
                "Revit",
                "record",
                "level",
                "phase",
                "entry",
                "stair",
                "elements",
                "missing",
                "likely",
                "could not",
                "does not",
                "walker",
                "Work budget",
            ] {
                assert!(!sinal.contains(termo_ingles), "{sinal}");
            }
        }
    }

    /// Elemento montado à mão, do jeito que a `rvt` o monta no export.
    fn elemento(tipo: &str, guid: &str, fonte: Option<&str>) -> IfcEntity {
        IfcEntity::BuildingElement {
            ifc_type: tipo.into(),
            name: format!("peca {guid}"),
            type_guid: Some(guid.into()),
            predefined_type: None,
            storey_index: None,
            material_index: None,
            property_set: fonte.map(|fonte| PropertySet {
                name: "Pset_RevitType_Wall".into(),
                properties: vec![Property {
                    name: "BodySource".into(),
                    value: PropertyValue::Text(fonte.into()),
                }],
            }),
            location_feet: None,
            rotation_radians: None,
            extrusion: None,
            host_element_index: None,
            material_layer_set_index: None,
            material_profile_set_index: None,
            solid_shape: None,
            representation_map_index: None,
        }
    }

    #[test]
    fn relatorio_conta_e_marca_aproximado_com_o_guid_do_ifc() {
        let modelo = IfcModel {
            entities: vec![
                elemento("IfcWall", "100", Some("partition_element_record_bbox")),
                elemento("IfcWall", "101", Some("saved_graphics_mesh")),
                elemento("IfcSlab", "102", None),
            ],
            ..Default::default()
        };
        let relatorio = montar_relatorio(&modelo, 2024, Confianca::Parcial);
        assert_eq!(relatorio.elementos, 3);
        assert_eq!(relatorio.elementos_com_forma, 0);
        assert_eq!(relatorio.elementos_por_tipo.get("IfcWall"), Some(&2));
        assert_eq!(relatorio.elementos_por_tipo.get("IfcSlab"), Some(&1));
        assert_eq!(
            relatorio.fontes.get("partition_element_record_bbox"),
            Some(&1)
        );
        assert_eq!(relatorio.fontes.get("saved_graphics_mesh"), Some(&1));
        assert_eq!(relatorio.fontes.len(), 2);
        assert_eq!(relatorio.aproximados.len(), 1);
        let aproximado = &relatorio.aproximados[0];
        assert_eq!(aproximado.tipo, "IfcWall");
        assert_eq!(aproximado.motivo, "partition_element_record_bbox");
        assert!(!aproximado.global_id.is_empty());

        // O GlobalId do aproximado tem que ser o que o IFC escrito do mesmo modelo traz.
        let mut ifc = Vec::new();
        write_step_to(&modelo, &StepOptions::default(), &mut ifc).expect("escrever o IFC");
        let ifc = String::from_utf8(ifc).expect("IFC em UTF-8");
        let linha = format!("IFCWALL('{}'", aproximado.global_id);
        assert!(
            ifc.lines().any(|l| l.contains(&linha)),
            "o GlobalId do aproximado não aparece no IFC escrito"
        );
    }

    #[test]
    fn elemento_sem_desenho_proprio_e_contado_e_vira_aviso() {
        let fora = |tag: Option<&str>| IfcEntity::LeftOut {
            tag: tag.map(Into::into),
            reference: None,
        };
        let modelo = IfcModel {
            entities: vec![
                elemento("IFCWALL", "100", None),
                fora(Some("101")),
                // O conjunto de propriedades da 101, que saiu junto: não é elemento.
                fora(None),
                fora(Some("102")),
            ],
            ..Default::default()
        };
        let relatorio = montar_relatorio(&modelo, 2024, Confianca::Parcial);
        assert_eq!(relatorio.elementos, 1);
        assert_eq!(relatorio.sem_desenho_proprio, 2);
        let aviso = aviso_de_sem_desenho(2).expect("há o que avisar");
        assert!(aviso.starts_with("2 elemento(s) ficaram fora do IFC"));
        assert_eq!(aviso_de_sem_desenho(0), None);
    }

    /// A amostra sintética de 2023, com o ano trocado no texto de versão (UTF-16, mesmo tamanho).
    fn bytes_do_ano(ano: &str) -> Vec<u8> {
        let utf16 =
            |texto: &str| -> Vec<u8> { texto.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let (de, para) = (utf16("2023"), utf16(ano));
        let mut bytes = include_bytes!("../tests/dados/structural-2023.rvt").to_vec();
        let mut trocas = 0;
        for i in 0..bytes.len() - de.len() {
            if bytes[i..].starts_with(&de) {
                bytes[i..i + de.len()].copy_from_slice(&para);
                trocas += 1;
            }
        }
        assert!(trocas > 0, "a amostra não traz o ano em UTF-16");
        bytes
    }

    fn amostra_do_ano(ano: &str) -> RevitFile {
        RevitFile::open_bytes_with_limits(bytes_do_ano(ano), OpenLimits::default())
            .expect("a amostra abre")
    }

    fn parede_calculada() -> IfcModel {
        let mut parede = elemento("IFCWALL", "100", Some("partition_wall_centreline"));
        if let IfcEntity::BuildingElement {
            location_feet,
            extrusion,
            ..
        } = &mut parede
        {
            *location_feet = Some([0.0; 3]);
            *extrusion = Some(rvt::ifc::entities::Extrusion::rectangle(10.0, 0.5, 10.0));
        }
        IfcModel {
            entities: vec![parede],
            ..Default::default()
        }
    }

    /// O nome da etapa da malha, para os testes compararem.
    fn etapa(malha: &Malha) -> &'static str {
        match malha {
            Malha::NaoRodou => "não rodou",
            Malha::Aplicada(_) => "aplicada",
            Malha::Conferida(_) => "conferida",
            Malha::Falhou(_) => "falhou",
        }
    }

    /// Os anos em que a `rvt` 0.31 lê a malha salva.
    const ANOS_COM_MALHA: [&str; 13] = [
        "2015", "2016", "2017", "2018", "2019", "2020", "2021", "2022", "2023", "2024", "2025",
        "2026", "2027",
    ];

    #[test]
    fn segunda_passada_so_roda_ligada_e_no_ano_com_malha() {
        let rodou = |ano: &str, paredes: Paredes, cancelada: bool| {
            let opcoes = Opcoes {
                paredes,
                ..Opcoes::default()
            };
            let cancelar = CancelToken::new();
            if cancelada {
                cancelar.cancel();
            }
            let controle = WalkerControl::new().with_cancel(cancelar.clone());
            let mut modelo = parede_calculada();
            let antes = format!("{modelo:?}");
            let resultado = segunda_passada(
                &mut amostra_do_ano(ano),
                &mut modelo,
                &opcoes,
                &controle,
                &cancelar,
            );
            // A amostra não tem gráficos salvos: a parede fica sempre como estava.
            assert_eq!(format!("{modelo:?}"), antes);
            resultado.map(|malha| etapa(&malha))
        };
        // "falhou" é a prova de que a biblioteca foi chamada: a amostra não tem os gráficos salvos que
        // ela procura. A passada que vai até o fim só é provada nos projetos reais.
        for ano in ANOS_COM_MALHA {
            for paredes in [Paredes::CalculadaConferida, Paredes::PelaMalha] {
                assert_eq!(rodou(ano, paredes, false), Ok("falhou"), "{ano}");
            }
            assert_eq!(
                rodou(ano, Paredes::SoCalculada, false),
                Ok("não rodou"),
                "{ano}"
            );
        }
        for paredes in [Paredes::CalculadaConferida, Paredes::PelaMalha] {
            for ano in ["2014", "2028"] {
                assert_eq!(rodou(ano, paredes, false), Ok("não rodou"), "{ano}");
            }
            assert_eq!(
                rodou("2023", paredes, true),
                Err(Erro::TempoEsgotado {
                    limite: opcoes::TEMPO_MAXIMO
                })
            );
        }
    }

    #[test]
    fn relatorio_separa_as_paredes_e_avisa_o_ano_nao_medido_e_a_falha() {
        let mut modelo = parede_calculada();
        modelo.entities.extend([
            elemento("IFCWALL", "101", Some("saved_graphics_mesh")),
            elemento("IFCSLAB", "102", None),
        ]);
        if let IfcEntity::BuildingElement { extrusion, .. } = &mut modelo.entities[1] {
            *extrusion = Some(rvt::ifc::entities::Extrusion::rectangle(1.0, 1.0, 1.0));
        }
        let ids: Vec<String> = element_global_ids(&modelo).into_iter().flatten().collect();
        let passada = Passada {
            convertidas: [1].into(),
            divergentes: [1].into(),
        };
        let relatar = |ano: u32, malha: &Malha| {
            let mut relatorio = montar_relatorio(&modelo, ano, Confianca::Parcial);
            anotar_paredes(&mut relatorio, &modelo, malha);
            anotar_a_conferir(&mut relatorio, &modelo, malha, Paredes::PelaMalha);
            avisar_da_malha(
                &mut relatorio,
                malha,
                Paredes::PelaMalha,
                Some("segredo.rvt"),
            );
            assert!(relatorio.paredes_a_conferir.is_empty(), "só no modo padrão");
            relatorio
        };
        let medido = relatar(2024, &Malha::Aplicada(passada.clone()));
        assert_eq!(medido.paredes_calculadas, ids[..1]);
        assert_eq!(medido.paredes_da_malha, ids[1..2]);
        assert_eq!(medido.paredes_com_malha_divergente, ids[1..2]);
        assert!(medido.avisos.is_empty() && medido.incompleto.is_empty());

        for ano in [2023, 2025, 2026, 2027] {
            let outro = relatar(ano, &Malha::Aplicada(passada.clone()));
            assert_eq!(outro.avisos.len(), 1);
            assert!(outro.avisos[0].contains("não medido"), "{:?}", outro.avisos);
            assert!(outro.avisos[0].contains(&ano.to_string()));
            assert!(outro.incompleto.is_empty());
        }

        let falhou = relatar(2024, &Malha::Falhou("erro em segredo.rvt".into()));
        assert_eq!(falhou.incompleto.len(), 1);
        assert!(!falhou.incompleto[0].contains("rvt"));
        assert_eq!(
            falhou.avisos,
            ["A malha salva das paredes não foi usada: erro em (arquivo)"]
        );
        assert!(relatar(2016, &Malha::NaoRodou).avisos.is_empty());
    }

    #[test]
    fn no_padrao_o_relatorio_lista_as_paredes_a_conferir_com_o_motivo() {
        assert_eq!(Opcoes::default().paredes, Paredes::CalculadaConferida);
        let parede = |tag: &str, fonte: &str| {
            let mut m = parede_calculada();
            let mut parede = m.entities.remove(0);
            if let IfcEntity::BuildingElement {
                type_guid,
                property_set: Some(conjunto),
                ..
            } = &mut parede
            {
                *type_guid = Some(tag.into());
                conjunto.properties[0].value = PropertyValue::Text(fonte.into());
            }
            parede
        };
        let calculada = "partition_wall_centreline";
        let modelo = IfcModel {
            entities: vec![
                parede("100", calculada),
                parede("101", calculada),
                parede("102", calculada),
                parede("103", calculada),
                parede("104", SAVED_MESH_BODY_SOURCE),
                elemento("IFCWALL", "105", None),
            ],
            ..Default::default()
        };
        let ids: Vec<String> = element_global_ids(&modelo).into_iter().flatten().collect();
        // 100 confere, 101 e 102 divergem, 103 não tem malha, 104 já é a malha, 105 não tem forma.
        let conferencia = Conferencia {
            conferidas: [0, 1, 2].into(),
            divergentes: [
                (1, (MotivoDeConferir::AlturaOuEspessura, 300)),
                (2, (MotivoDeConferir::Comprimento, 13)),
            ]
            .into(),
            ..Conferencia::default()
        };
        let relatar = |ano: u32, malha: &Malha, paredes: Paredes| {
            let mut relatorio = montar_relatorio(&modelo, ano, Confianca::Parcial);
            anotar_paredes(&mut relatorio, &modelo, malha);
            anotar_a_conferir(&mut relatorio, &modelo, malha, paredes);
            avisar_da_malha(&mut relatorio, malha, paredes, Some("segredo.rvt"));
            assert_eq!(relatorio.paredes_calculadas, ids[..4]);
            assert_eq!(relatorio.paredes_da_malha, ids[4..5]);
            relatorio
        };
        let a_conferir =
            |indice: usize, motivo: MotivoDeConferir, mm: Option<u32>| ParedeAConferir {
                global_id: ids[indice].clone(),
                motivo,
                diferenca_mm: mm,
            };
        let padrao = Paredes::CalculadaConferida;
        let conferida = Malha::Conferida(conferencia.clone());
        let medido = relatar(2024, &conferida, padrao);
        assert_eq!(
            medido.paredes_a_conferir,
            [
                a_conferir(1, MotivoDeConferir::AlturaOuEspessura, Some(300)),
                a_conferir(2, MotivoDeConferir::Comprimento, Some(13)),
                a_conferir(3, MotivoDeConferir::SemMalha, None),
                a_conferir(4, MotivoDeConferir::JaEmMalha, None),
            ]
        );
        assert!(medido.avisos.is_empty() && medido.incompleto.is_empty());

        // Panic ao medir a 103: ela fica sem conferência, com aviso e sem perder o resto.
        let com_panic = Malha::Conferida(Conferencia {
            falhas: [(3, "panic: em segredo.rvt".to_string())].into(),
            ..conferencia
        });
        let com_panic = relatar(2024, &com_panic, padrao);
        assert_eq!(com_panic.paredes_a_conferir, medido.paredes_a_conferir);
        assert_eq!(
            com_panic.avisos,
            [
                "1 parede(s) ficaram sem conferência: a comparação com a malha salva falhou no meio (panic: em (arquivo))"
            ]
        );
        assert!(com_panic.incompleto.is_empty());

        // Ano que não foi medido: a mesma lista, com aviso.
        let outro = relatar(2019, &conferida, padrao);
        assert_eq!(outro.paredes_a_conferir, medido.paredes_a_conferir);
        assert_eq!(outro.avisos.len(), 1);
        assert!(outro.avisos[0].contains("não medido para o Revit 2019"));

        // Sem conferência, nenhuma parede passa por conferida. A falha é aviso, não falta.
        let mut sem_malha: Vec<_> = (0..4)
            .map(|i| a_conferir(i, MotivoDeConferir::SemMalha, None))
            .collect();
        sem_malha.push(a_conferir(4, MotivoDeConferir::JaEmMalha, None));
        let falhou = relatar(2024, &Malha::Falhou("erro em segredo.rvt".into()), padrao);
        assert_eq!(falhou.paredes_a_conferir, sem_malha);
        assert_eq!(
            falhou.avisos,
            ["A malha salva das paredes não foi usada: erro em (arquivo)"]
        );
        assert!(falhou.incompleto.is_empty());
        let nao_rodou = relatar(2014, &Malha::NaoRodou, padrao);
        assert_eq!(nao_rodou.paredes_a_conferir, sem_malha);

        // Quem pediu só o cálculo não pediu conferência.
        let so_calculada = relatar(2024, &Malha::NaoRodou, Paredes::SoCalculada);
        assert!(so_calculada.paredes_a_conferir.is_empty());
    }

    /// A parede contradita passou para a malha: muda de lista, continua a conferir com o motivo dela, e o
    /// vão dela sai do IFC. A que não pôde passar fica com o cálculo, e o relatório avisa.
    #[test]
    fn no_padrao_a_parede_contradita_vem_da_malha_e_continua_a_conferir() {
        let mut modelo = parede_calculada();
        let mut outra = modelo.entities[0].clone();
        let mut porta = modelo.entities[0].clone();
        if let IfcEntity::BuildingElement {
            type_guid,
            property_set: Some(conjunto),
            ..
        } = &mut outra
        {
            *type_guid = Some("101".into());
            conjunto.properties[0].value = PropertyValue::Text(SAVED_MESH_BODY_SOURCE.into());
        }
        if let IfcEntity::BuildingElement {
            ifc_type,
            type_guid,
            host_element_index,
            ..
        } = &mut porta
        {
            *ifc_type = "IFCDOOR".into();
            *type_guid = Some("200".into());
            *host_element_index = Some(1);
        }
        modelo.entities.extend([outra, porta]);
        let ids: Vec<String> = element_global_ids(&modelo).into_iter().flatten().collect();
        let altura = |mm: u32| (MotivoDeConferir::AlturaOuEspessura, mm);
        let malha = Malha::Conferida(Conferencia {
            conferidas: [0, 1].into(),
            divergentes: [(0, altura(300)), (1, altura(8400))].into(),
            trocadas: Passada {
                convertidas: [1].into(),
                divergentes: [1].into(),
            },
            sem_troca: [0].into(),
            falhas: BTreeMap::new(),
        });
        let padrao = Paredes::CalculadaConferida;
        let mut ifc = Vec::new();
        write_step_to(&modelo, &StepOptions::default(), &mut ifc).expect("escrever o IFC");
        let mut relatorio = montar_relatorio(&modelo, 2024, Confianca::Parcial);
        anotar_paredes(&mut relatorio, &modelo, &malha);
        anotar_a_conferir(&mut relatorio, &modelo, &malha, padrao);
        soltar_vaos_da_malha(&mut ifc, &modelo, &mut relatorio, &malha);
        avisar_da_malha(&mut relatorio, &malha, padrao, None);

        assert_eq!(relatorio.paredes_calculadas, ids[..1]);
        assert_eq!(relatorio.paredes_da_malha, ids[1..2]);
        assert_eq!(relatorio.paredes_com_malha_divergente, ids[1..2]);
        let a_conferir = |indice: usize, mm: u32| ParedeAConferir {
            global_id: ids[indice].clone(),
            motivo: MotivoDeConferir::AlturaOuEspessura,
            diferenca_mm: Some(mm),
        };
        assert_eq!(
            relatorio.paredes_a_conferir,
            [a_conferir(0, 300), a_conferir(1, 8400)]
        );
        assert_eq!(relatorio.vinculos_de_vaos.len(), 1);
        assert_eq!(relatorio.vinculos_de_vaos[0].hospedeiro, ids[1]);
        assert_eq!(
            relatorio.vinculos_de_vaos[0].preenchimento.as_deref(),
            Some(ids[2].as_str())
        );
        assert!(!String::from_utf8_lossy(&ifc).contains("IFCRELVOIDSELEMENT("));
        assert_eq!(relatorio.avisos.len(), 1, "{:?}", relatorio.avisos);
        assert!(relatorio.avisos[0].starts_with("1 parede(s) que o desenho salvo contradiz"));
        assert!(relatorio.incompleto.is_empty());
    }

    /// O IFC que não dá para corrigir continua valendo, com aviso; limite e tempo são erro.
    #[test]
    fn pavimentos_sobem_no_ifc_ou_sai_o_aviso() {
        let modelo = IfcModel {
            building_storeys: vec![rvt::ifc::Storey {
                name: "Superior".into(),
                elevation_feet: 10.0,
            }],
            ..parede_calculada()
        };
        let mut ifc = Vec::new();
        write_step_to(&modelo, &StepOptions::default(), &mut ifc).expect("escrever o IFC");
        let levantar = |ifc: &[u8], limite: u64, cancelar: &CancelToken| {
            let opcoes = Opcoes {
                ifc_maximo: limite,
                ..Opcoes::default()
            };
            let mut ifc = ifc.to_vec();
            levantar_pavimentos(&mut ifc, &opcoes, cancelar).map(|aviso| (ifc, aviso))
        };
        let livre = CancelToken::new();
        let (corrigido, aviso) = levantar(&ifc, u64::MAX, &livre).expect("leva");
        assert_eq!(aviso, None);
        assert_eq!(
            String::from_utf8_lossy(&corrigido)
                .matches("IFCCARTESIANPOINT((0.,0.,3.048000))")
                .count(),
            1
        );
        let cabe = corrigido.len() as u64;
        assert_eq!(
            levantar(&ifc, cabe - 1, &livre),
            Err(Erro::ConteudoGrande { limite: cabe - 1 })
        );
        let estranho = String::from_utf8(ifc.clone())
            .expect("UTF-8")
            .replace(",3.048000)", ",$)");
        let (igual, aviso) = levantar(estranho.as_bytes(), u64::MAX, &livre).expect("segue");
        assert_eq!(igual, estranho.as_bytes());
        assert!(aviso.is_some_and(|a| a.starts_with("Os pavimentos ficaram na altura zero")));
        let cancelada = CancelToken::new();
        cancelada.cancel();
        assert_eq!(
            levantar(&ifc, u64::MAX, &cancelada),
            Err(Erro::TempoEsgotado {
                limite: opcoes::TEMPO_MAXIMO
            })
        );
    }

    /// A passada falhou, mas a exportação já tinha posto uma parede em malha: ela já tem o furo.
    #[test]
    fn falha_na_passada_solta_o_vao_de_quem_a_exportacao_ja_pos_em_malha() {
        let mut modelo = parede_calculada();
        let calculada = modelo.entities[0].clone();
        let mut da_exportacao = calculada.clone();
        let mut porta = calculada.clone();
        let mut outra_porta = calculada;
        for (peca, tipo, tag, fonte, hospedeiro) in [
            (
                &mut da_exportacao,
                "IFCWALL",
                "101",
                SAVED_MESH_BODY_SOURCE,
                None,
            ),
            (&mut porta, "IFCDOOR", "200", "saved_graphics_mesh", Some(0)),
            (
                &mut outra_porta,
                "IFCDOOR",
                "201",
                "saved_graphics_mesh",
                Some(1),
            ),
        ] {
            let IfcEntity::BuildingElement {
                ifc_type,
                type_guid,
                property_set: Some(conjunto),
                host_element_index,
                ..
            } = peca
            else {
                panic!("elemento");
            };
            *ifc_type = tipo.into();
            *type_guid = Some(tag.into());
            *host_element_index = hospedeiro;
            conjunto.properties[0].value = PropertyValue::Text(fonte.into());
        }
        modelo.entities.extend([da_exportacao, porta, outra_porta]);
        let ids: Vec<String> = element_global_ids(&modelo).into_iter().flatten().collect();

        let mut ifc = Vec::new();
        write_step_to(&modelo, &StepOptions::default(), &mut ifc).expect("escrever o IFC");
        let cortes = |ifc: &[u8]| {
            String::from_utf8_lossy(ifc)
                .matches("IFCRELVOIDSELEMENT(")
                .count()
        };
        assert_eq!(cortes(&ifc), 2);

        let soltar = |malha: &Malha| {
            let mut ifc = ifc.clone();
            let mut relatorio = montar_relatorio(&modelo, 2024, Confianca::Parcial);
            anotar_paredes(&mut relatorio, &modelo, malha);
            soltar_vaos_da_malha(&mut ifc, &modelo, &mut relatorio, malha);
            (cortes(&ifc), relatorio.vinculos_de_vaos)
        };
        let (sobraram, vinculos) = soltar(&Malha::Falhou("no meio".into()));
        assert_eq!(sobraram, 1, "a parede calculada continua com o corte");
        assert_eq!(vinculos.len(), 1);
        assert_eq!(vinculos[0].hospedeiro, ids[1]);
        assert_eq!(vinculos[0].preenchimento.as_deref(), Some(ids[3].as_str()));
        // Igual ao da passada que terminou sem dar malha a ninguém; desligada, nada é solto.
        assert_eq!(
            soltar(&Malha::Aplicada(Passada::default())),
            (sobraram, vinculos)
        );
        assert_eq!(
            soltar(&Malha::Conferida(Conferencia::default())),
            soltar(&Malha::Aplicada(Passada::default()))
        );
        assert_eq!(soltar(&Malha::NaoRodou), (2, Vec::new()));
    }

    /// A leitura inteira, da abertura ao relatório, em cada ano com malha e nos vizinhos.
    #[test]
    fn leitura_inteira_roda_a_passada_de_2015_a_2027() {
        let ler = |ano: &str, paredes: Paredes| {
            let opcoes = Opcoes {
                paredes,
                ..Opcoes::default()
            };
            leitor_rvt(bytes_do_ano(ano), opcoes, CancelToken::new())
                .unwrap_or_else(|e| panic!("{ano}: {e}"))
                .relatorio
        };
        for ano in ANOS_COM_MALHA {
            for paredes in [Paredes::CalculadaConferida, Paredes::PelaMalha] {
                let relatorio = ler(ano, paredes);
                assert_eq!(relatorio.ano.to_string(), ano);
                assert!(!relatorio.tempo_malha.is_zero(), "{ano}");
                assert!(
                    !relatorio
                        .incompleto
                        .iter()
                        .any(|s| s.contains("malha salva")),
                    "{ano}: {:?}",
                    relatorio.incompleto
                );
            }
            assert!(
                ler(ano, Paredes::SoCalculada).tempo_malha.is_zero(),
                "{ano}"
            );
        }
        assert!(ler("2014", Paredes::PelaMalha).tempo_malha.is_zero());
    }

    /// A amostra de 2024 com o fluxo de formatos trocado por 4096 bytes: passa de um limite que os
    /// outros fluxos respeitam.
    fn amostra_com_fluxo_grande() -> Vec<u8> {
        use rvt::writer::{StreamFraming, StreamPatch, write_with_patches};
        let origem =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados/architectural-2024.rvt");
        // Um arquivo por chamada: os testes rodam ao mesmo tempo.
        static CHAMADAS: AtomicUsize = AtomicUsize::new(0);
        let destino = std::env::temp_dir().join(format!(
            "leitor_rvt-fluxo-grande-{}-{}.rvt",
            std::process::id(),
            CHAMADAS.fetch_add(1, Ordering::SeqCst)
        ));
        let troca = StreamPatch {
            stream_name: rvt::streams::FORMATS_LATEST.into(),
            new_decompressed: vec![0x5A; 4096],
            framing: StreamFraming::Verbatim,
        };
        let escrita = write_with_patches(&origem, &destino, &[troca]);
        let bytes = std::fs::read(&destino);
        let _ = std::fs::remove_file(&destino);
        escrita.expect("a amostra trocada é escrita");
        bytes.expect("a amostra trocada é lida")
    }

    /// Arquivo copiado pela metade: o fluxo que falta não é culpa de limite nenhum.
    #[test]
    fn arquivo_cortado_e_danificado_e_nao_conteudo_grande() {
        let mut bytes = amostra_com_fluxo_grande();
        bytes.truncate(bytes.len() - 512);
        match leitor_rvt(bytes, Opcoes::default(), CancelToken::new()) {
            Err(Erro::Danificado { detalhe }) => {
                assert!(detalhe.contains("Formats/Latest"), "{detalhe}");
            }
            outro => panic!("{:?}", outro.map(|l| l.relatorio)),
        }
    }

    /// O fluxo acaba antes da hora e só a leitura da malha o pede: a passada falha dizendo que o arquivo
    /// está cortado, e não que passou de um limite.
    #[test]
    fn fluxo_cortado_so_na_passada_nao_e_limite_de_tamanho() {
        let mut bytes = amostra_com_fluxo_grande();
        bytes.truncate(bytes.len() - 512);
        for paredes in [Paredes::CalculadaConferida, Paredes::PelaMalha] {
            let mut arquivo =
                RevitFile::open_bytes_with_limits(bytes.clone(), OpenLimits::default())
                    .expect("a amostra abre");
            assert!(arquivo.unread_streams().is_empty());
            let mut modelo = parede_calculada();
            let antes = format!("{modelo:?}");
            let opcoes = Opcoes {
                paredes,
                ..Opcoes::default()
            };
            let malha = segunda_passada(
                &mut arquivo,
                &mut modelo,
                &opcoes,
                &WalkerControl::new(),
                &CancelToken::new(),
            )
            .expect("o corte na passada não perde o projeto");
            assert_eq!(format!("{modelo:?}"), antes);
            let Malha::Falhou(texto) = &malha else {
                panic!("era para falhar: {}", etapa(&malha));
            };
            assert!(texto.contains("arquivo cortado"), "{texto}");
            assert!(!texto.contains("limite de tamanho"), "{texto}");
        }
    }

    /// O limite é passado só na segunda passada: aqui a exportação não roda, então nada foi lido antes.
    #[test]
    fn fluxo_acima_do_limite_so_na_passada_volta_ao_calculado_com_sinal() {
        const LIMITE: u64 = 1024;
        let bytes = amostra_com_fluxo_grande();
        let limites = OpenLimits {
            max_stream_bytes: LIMITE,
            ..OpenLimits::default()
        };
        let pela_malha = Opcoes {
            paredes: Paredes::PelaMalha,
            ..Opcoes::default()
        };
        let mut arquivo =
            RevitFile::open_bytes_with_limits(bytes.clone(), limites).expect("a amostra abre");
        assert!(arquivo.unread_streams().is_empty());
        let mut modelo = parede_calculada();
        let antes = format!("{modelo:?}");
        let malha = segunda_passada(
            &mut arquivo,
            &mut modelo,
            &pela_malha,
            &WalkerControl::new(),
            &CancelToken::new(),
        )
        .expect("o limite na passada não perde o projeto");
        assert!(!arquivo.unread_streams().is_empty());
        assert_eq!(format!("{modelo:?}"), antes);
        let Malha::Falhou(texto) = &malha else {
            panic!("era para falhar: {}", etapa(&malha));
        };
        assert!(texto.contains("limite de tamanho"), "{texto}");

        let mut relatorio = montar_relatorio(&modelo, 2024, Confianca::Parcial);
        anotar_paredes(&mut relatorio, &modelo, &malha);
        avisar_da_malha(&mut relatorio, &malha, Paredes::PelaMalha, None);
        assert_eq!(relatorio.paredes_calculadas.len(), 1);
        assert!(relatorio.paredes_da_malha.is_empty());
        assert_eq!(relatorio.incompleto.len(), 1);
        assert!(relatorio.incompleto[0].contains("contorno calculado"));

        // No modo que só confere, o mesmo limite não tira nada do modelo: a parede fica sem conferência.
        let mut de_novo =
            RevitFile::open_bytes_with_limits(bytes.clone(), limites).expect("a amostra abre");
        let malha = segunda_passada(
            &mut de_novo,
            &mut modelo,
            &Opcoes::default(),
            &WalkerControl::new(),
            &CancelToken::new(),
        )
        .expect("o limite na passada não perde o projeto");
        assert_eq!(etapa(&malha), "falhou");
        assert_eq!(format!("{modelo:?}"), antes);
        let mut relatorio = montar_relatorio(&modelo, 2024, Confianca::Parcial);
        let padrao = Paredes::CalculadaConferida;
        anotar_a_conferir(&mut relatorio, &modelo, &malha, padrao);
        avisar_da_malha(&mut relatorio, &malha, padrao, None);
        assert_eq!(relatorio.paredes_a_conferir.len(), 1);
        assert_eq!(
            relatorio.paredes_a_conferir[0].motivo,
            MotivoDeConferir::SemMalha
        );
        assert!(relatorio.incompleto.is_empty());
        assert_eq!(relatorio.avisos.len(), 1);
        assert!(relatorio.avisos[0].contains("limite de tamanho"));

        // Fluxo que já não tinha sido lido antes da passada não é culpa dela.
        let de_novo = segunda_passada(
            &mut arquivo,
            &mut modelo,
            &pela_malha,
            &WalkerControl::new(),
            &CancelToken::new(),
        )
        .expect("não é tempo esgotado");
        if let Malha::Falhou(texto) = &de_novo {
            assert!(!texto.contains("limite de tamanho"), "{texto}");
        }

        // Na exportação o mesmo limite continua recusando o projeto.
        let opcoes = Opcoes {
            conteudo_maximo_por_fluxo: LIMITE,
            ..Opcoes::default()
        };
        assert_eq!(
            leitor_rvt(bytes, opcoes, CancelToken::new()).err(),
            Some(Erro::ConteudoGrande { limite: LIMITE })
        );
    }
}
