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
//! 6. O IFC é escrito num buffer que recusa passar de [`Opcoes::ifc_maximo`] e para quando cancelado.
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
//! [`Relatorio::aproximados`]. O [`Relatorio::confianca`] é o que a própria `rvt` declara para a
//! versão do Revit, não uma medição deste leitor.

#![forbid(unsafe_code)]

#[cfg(panic = "abort")]
compile_error!(
    "leitor_rvt precisa de panic = \"unwind\": a proteção contra panic da leitura usa catch_unwind"
);

pub mod comparacao;
pub mod erro;
pub mod opcoes;
pub mod relatorio;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use rvt::control::{CancelToken, WalkerControl};
use rvt::ifc::entities::{IfcEntity, PropertySet, PropertyValue};
use rvt::ifc::step_writer::{StepOptions, element_global_ids, write_step_to};
use rvt::ifc::{
    ExportNote, ExportOptions, ExportRun, IfcModel, run_export_with_limits_and_control,
};
use rvt::reader::{OpenLimits, RevitFile};
use rvt::walker::WalkerLimits;

pub use erro::Erro;
pub use opcoes::Opcoes;
pub use relatorio::{Aproximado, Confianca, Relatorio};

/// Pilha da thread de leitura: a decodificação da `rvt` é recursiva em alguns pontos.
const PILHA_THREAD: usize = 64 * 1024 * 1024;

/// Assinatura de contêiner OLE/CFB, que todo arquivo do Revit tem no começo.
const ASSINATURA_OLE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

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
    // A thread fica solta de propósito (sem `join`): no tempo esgotado o chamador segue em frente;
    // a thread termina quando o cancelamento for visto (pode demorar: ver "Cancelamento").
    if let Err(e) = thread {
        return Err(Erro::danificado(format!(
            "não foi possível criar a thread de leitura: {e}"
        )));
    }

    match recebimento.recv_timeout(opcoes.tempo_maximo) {
        Ok(resultado) => resultado,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            cancelar.cancel();
            Err(Erro::TempoEsgotado {
                limite: opcoes.tempo_maximo,
            })
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(Erro::danificado(
            "a thread de leitura terminou sem devolver resultado",
        )),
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
    let run = run_export_with_limits_and_control(
        &mut arquivo,
        &ExportOptions::default(),
        WalkerLimits::default(),
        &controle,
    )
    .map_err(|e| traduzir_erro(&e, &opcoes))?;
    let tempo_converter = inicio_conversao.elapsed();

    // Uma parte que a `rvt` deixou de ler por limite: o modelo sairia pela metade. Recusa antes da
    // versão: com o fluxo de versão cortado, a versão some, e o motivo verdadeiro é o limite.
    if !run.unread.is_empty() {
        return Err(Erro::ConteudoGrande {
            limite: opcoes.conteudo_maximo_por_fluxo,
        });
    }
    let confianca = classificar_versao(run.diagnostics.input.revit_version)?;
    let ano = run.diagnostics.input.revit_version.unwrap_or_default();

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
    let tempo_escrever = inicio_escrita.elapsed();

    let mut relatorio = montar_relatorio(&run.model, ano, confianca);
    relatorio.avisos = avisos_da_exportacao(&run);
    relatorio.incompleto = sinais_de_incompleto(
        &relatorio.avisos,
        run.diagnostics.work_budget_stops(),
        &sinais_de_notas(&run),
    );
    relatorio.tempo_abrir = tempo_abrir;
    relatorio.tempo_converter = tempo_converter;
    relatorio.tempo_escrever = tempo_escrever;
    relatorio.tempo_total = inicio.elapsed();
    Ok(Leitura {
        ifc: escrita.bytes,
        relatorio,
    })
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

/// A origem da forma é aproximada quando a `rvt` desenhou uma caixa (reta ou girada) no lugar da
/// forma reconstruída.
fn aproximada(fonte: &str) -> bool {
    fonte.contains("bbox") || fonte.contains("turned_box")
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
        assert!(!aproximada("native_slab_shape_edit"));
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
}
