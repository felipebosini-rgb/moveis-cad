//! Leitor de arquivos .skp somente leitura: abre o arquivo com a biblioteca OpenSKP, embrulhada com
//! limites, tempo máximo, cancelamento e proteção contra panic, e leva o modelo à
//! [`importador::Cena`] (etapa 1). `ler_como_cena` faz a conversão **direta** (ver o módulo
//! `conversao`): sem GLB, preserva nomes, etiquetas, atributos, ocultos e a separação de frente e
//! verso. `ler_como_cena_pelo_glb` é o caminho antigo, só para comparação e diagnóstico.
//!
//! Como a leitura é protegida:
//!
//! 1. O arquivo é lido **inteiro** para um `Vec<u8>`, depois de conferir que é um arquivo comum e o
//!    tamanho pelos metadados contra [`limite_do_arquivo`] (o de `tamanho_maximo_arquivo`, ou o menor
//!    com `tamanho_maximo_classico` quando o cabeçalho é de clássico). A leitura do disco acontece
//!    na thread de quem chamou e **não entra** no [`Opcoes::tempo_maximo`].
//! 2. O cabeçalho é conferido (`FF FE FF 0E`) antes de criar a thread. Num VFF (o ZIP dentro do
//!    arquivo), a soma dos tamanhos **declarados** das entradas é conferida contra
//!    [`Opcoes::bytes_descomprimidos_maximos`]: uma bomba de descompressão é recusada antes de a
//!    OpenSKP descomprimir qualquer coisa. O que não passa disso nem chega à thread.
//! 3. A OpenSKP roda numa thread própria (pilha de [`Opcoes::tamanho_pilha`]), dentro de
//!    `catch_unwind`. Um panic vira [`Erro::FalhaInterna`] com o texto do panic; o processo segue.
//!    Vale **só para panic**: falta de memória e estouro de pilha abortam o processo.
//! 4. Quem chamou espera em fatias de 25 ms. Passado [`Opcoes::tempo_maximo`], devolve
//!    [`Erro::TempoEsgotado`]; se [`Opcoes::cancelamento`] for ligado, devolve [`Erro::Cancelado`].
//!    Nos dois casos a thread recebe o sinal e para no próximo ponto de consulta (ver "Cancelamento").
//! 5. Quando a OpenSKP termina, confere os limites de saída (triângulos, instâncias, definições,
//!    texturas) e monta o [`Relatorio`]. Para `ler_como_cena`, a conversão direta e o importador
//!    rodam na mesma thread, com pontos de consulta de cancelamento antes e depois da conversão.
//!
//! # Cancelamento e pontos de consulta
//!
//! A OpenSKP não tem sinalizador de cancelamento. A thread confere o cancelamento em três lugares:
//!
//! - **No progresso da OpenSKP.** A OpenSKP relata progresso a cada 500 registros na varredura do
//!   VFF (`TlvWalk`), uma vez ao fim da leitura do formato clássico (`LegacyDefs`) e a cada 500
//!   instâncias na montagem da cena (`BuildScene`). O callback consulta o `AtomicBool` e, cancelado,
//!   **sai por `resume_unwind`** (não passa pelo panic hook, não imprime nada). A OpenSKP não usa
//!   `catch_unwind`, então o sinal chega até o `catch_unwind` deste pacote.
//! - **Na conversão direta.** A cada mil nós e malhas (`conversao`), e antes e depois da conversão.
//! - **Na montagem da cena do importador** (medição de chapas, `importador::montar_acompanhado`):
//!   antes de medir cada nó. Um modelo cancelado para em um nó de medição.
//! - **Entre as etapas**, antes de montar a cena do importador.
//!
//! Na leitura em peças, as varreduras que a OpenSKP faz dentro de cada peça também passam pelo
//! callback, como `BuildScene` com 0 de 1: o cancelamento é conferido ali. O limite de instâncias não
//! dispara com elas.
//!
//! **Limite:** entre dois pontos de consulta a thread não olha nada. Isso inclui a descompressão de
//! um bloco grande (a OpenSKP não relata progresso ali): nesse trecho, quem chamou larga a espera,
//! mas a thread só para no ponto seguinte. A vaga da leitura continua ocupada até lá (ver "Memória e
//! leituras soltas").
//!
//! # Limite de instâncias durante a montagem
//!
//! O mesmo callback de progresso confere [`Opcoes::instancias_maximas`] na montagem: ao passar do
//! limite, a thread sai com [`Erro::LimiteDuranteLeitura`] e não monta o resto. Sem isso, um
//! arquivo de poucos KB que a OpenSKP expande em milhões de instâncias ocuparia gigabytes antes de
//! a conferência final. A conferência final (exata) continua valendo depois da leitura.
//!
//! # Memória e leituras soltas
//!
//! Um contador global ([`leituras_em_andamento`]) limita quantas threads de leitura existem ao mesmo
//! tempo: com a conta cheia ([`Opcoes::leituras_simultaneas_maximas`], padrão 1), as leituras devolvem
//! [`Erro::Ocupado`]. A vaga é devolvida quando a thread termina, inclusive as que foram abandonadas.
//! Numa thread abandonada, os bytes do arquivo e o resultado são soltos **antes** da vaga, para que
//! uma leitura nova não comece enquanto a memória da anterior ainda está ocupada. Antes de a vaga ser
//! liberada, a memória livre que o alocador guardou também volta ao sistema.
//!
//! # Uma peça por vez
//!
//! Para arquivo de 32 MiB ou mais, a leitura faz duas passadas, uma peça (definição com geometria) por
//! vez: cada peça é aberta, convertida numa cena pequena, e só o resultado pequeno fica guardado. Assim
//! a geometria de todas as peças não fica na memória ao mesmo tempo, como fica na OpenSKP.
//! Essa leitura leva alguns segundos a mais que a de hoje. Uma reserva tardia soma os dois tempos dentro
//! do mesmo [`Opcoes::tempo_maximo`], porque a leitura em peças já gastou parte dele.
//!
//! Quando não há certeza de dar a mesma cena, a leitura cai na reserva: o arquivo é lido inteiro pela
//! OpenSKP, como antes. O motivo fica em [`Relatorio::leitura_inteira`] (`None` quer dizer que foi em
//! peças). Arquivo menor que 32 MiB segue sempre pela reserva. A lista de motivos está no módulo
//! `duas_passadas`.
//!
//! # Panic
//!
//! Nenhum panic hook é instalado ou trocado. Isto exige `panic = "unwind"` (o padrão do Cargo).
//! No alvo `wasm32-unknown-unknown` o Rust usa `panic = "abort"` e o `catch_unwind` não desfaz
//! isso no estável: lá a leitura não tem a proteção, e um panic derruba a página. O guarda de
//! compilação abaixo deixa o alvo wasm compilar; o programa de desktop segue exigindo `unwind`.

// A única exceção a `unsafe` é o módulo `memoria_livre` (a chamada que devolve a memória livre ao sistema).
#![deny(unsafe_code)]

#[cfg(all(panic = "abort", not(target_family = "wasm")))]
compile_error!(
    "leitor_skp precisa de panic = \"unwind\": a proteção contra panic da leitura usa catch_unwind"
);

pub mod erro;
pub mod opcoes;
pub mod relatorio;

mod conversao;
mod memoria_livre;

mod duas_passadas;

use std::io::{Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use importador::recursos::SemRecursos;
use importador::{Acompanhamento, ErroImportacao, Formato};
use openskp::instanced_glb::{InstancedGlbOptions, to_instanced_glb};
use openskp::internal::vff;
use openskp::observability::{
    LogFn, LogLevel, ParseOptions, ParseProgress, ParseStage, ProgressFn,
};
use openskp::{InstancedScene, SkpParseError};

pub use erro::{Erro, Grandeza};
pub use opcoes::Opcoes;
pub use relatorio::Relatorio;

use interno_para_testes::Etapa;

/// Um modelo lido da OpenSKP (com instâncias preservadas) e o relatório do que a leitura encontrou.
pub struct Leitura {
    /// A cena da OpenSKP: hierarquia com instâncias, definições de geometria, materiais e texturas.
    pub cena: InstancedScene,
    /// Contagens, avisos e tempos.
    pub relatorio: Relatorio,
}

// `Debug` à mão: a cena despeja milhares de linhas de vértices.
impl std::fmt::Debug for Leitura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Leitura")
            .field("cena", &"InstancedScene { .. }")
            .field("relatorio", &self.relatorio)
            .finish()
    }
}

/// Um modelo lido e a cena que o importador de modelos 3D montou a partir dele. A cena da OpenSKP não é
/// devolvida: a conversão a consome, e ela sai da memória antes de a cena do importador ficar pronta.
pub struct LeituraCena {
    /// Contagens, avisos e tempos da leitura (como [`Leitura::relatorio`]).
    pub relatorio: Relatorio,
    /// A cena do importador: nós, malhas, materiais e medições de chapa (`importador::Cena`).
    pub cena: importador::Cena,
}

// `Debug` à mão, pelo mesmo motivo de [`Leitura`].
impl std::fmt::Debug for LeituraCena {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LeituraCena")
            .field("relatorio", &self.relatorio)
            .field("cena", &"importador::Cena { .. }")
            .finish()
    }
}

/// Lê um arquivo .skp do disco (leitura protegida, ver a documentação do crate).
pub fn ler_arquivo(caminho: impl AsRef<Path>, opcoes: &Opcoes) -> Result<Leitura, Erro> {
    let (bytes, tempo_disco) = ler_do_disco(caminho.as_ref(), opcoes)?;
    let mut leitura = ler_com(
        Arc::from(bytes),
        opcoes,
        Modo::Leitura,
        Injecao::default(),
        &Acompanhamento::default(),
    )?
    .em_leitura();
    leitura.relatorio.tempo_disco = Some(tempo_disco);
    Ok(leitura)
}

/// Lê um .skp que já está na memória. Aceita `Vec<u8>` ou `&[u8]`, e os bytes são copiados
/// para um `Arc<[u8]>` (`Arc::from` aloca de novo, também com `Vec`). Para não copiar um
/// arquivo grande, use [`ler_como_cena_compartilhado`], que recebe o `Arc<[u8]>` pronto.
pub fn ler_bytes(bytes: impl Into<Vec<u8>>, opcoes: &Opcoes) -> Result<Leitura, Erro> {
    ler_com(
        Arc::from(bytes.into()),
        opcoes,
        Modo::Leitura,
        Injecao::default(),
        &Acompanhamento::default(),
    )
    .map(Saida::em_leitura)
}

/// Lê um .skp da memória e leva o modelo à [`importador::Cena`] pela conversão direta (sem GLB), com
/// os mesmos limites de [`ler_bytes`] e a conversão dentro da mesma thread.
pub fn ler_como_cena(bytes: impl Into<Vec<u8>>, opcoes: &Opcoes) -> Result<LeituraCena, Erro> {
    ler_com(
        Arc::from(bytes.into()),
        opcoes,
        Modo::Cena,
        Injecao::default(),
        &Acompanhamento::default(),
    )
    .map(Saida::em_cena)
}

/// Lê um .skp do disco e leva o modelo à [`importador::Cena`] pela conversão direta (ver
/// [`ler_como_cena`]).
pub fn ler_arquivo_como_cena(
    caminho: impl AsRef<Path>,
    opcoes: &Opcoes,
) -> Result<LeituraCena, Erro> {
    let (bytes, tempo_disco) = ler_do_disco(caminho.as_ref(), opcoes)?;
    let mut saida = ler_com(
        Arc::from(bytes),
        opcoes,
        Modo::Cena,
        Injecao::default(),
        &Acompanhamento::default(),
    )?;
    saida.relatorio.tempo_disco = Some(tempo_disco);
    Ok(Saida::em_cena(saida))
}

/// Caminho antigo da etapa 0: monta um GLB com texturas e o lê de volta pelo importador. Perde nomes,
/// etiquetas, atributos, ocultos e a separação de frente e verso (ver o módulo `conversao`). Só para
/// comparação e diagnóstico: o programa usa [`ler_como_cena`].
pub fn ler_como_cena_pelo_glb(
    bytes: impl Into<Vec<u8>>,
    opcoes: &Opcoes,
) -> Result<LeituraCena, Erro> {
    ler_com(
        Arc::from(bytes.into()),
        opcoes,
        Modo::CenaPeloGlb,
        Injecao::default(),
        &Acompanhamento::default(),
    )
    .map(Saida::em_cena)
}

/// Como [`ler_como_cena`], com cancelamento e progresso de `acomp` (ver [`Acompanhamento`]).
///
/// Cancelado com [`Acompanhamento::cancelar`], devolve [`Erro::Cancelado`]: a espera de quem chama vê o
/// sinal em até 25 ms, e a thread para no próximo ponto de consulta, que agora inclui o laço da montagem
/// (cada nó com malha). O progresso passa pelas etapas "Lendo o .skp", "Montando a cena" e "Analisando
/// peças" (esta última com a fração dos nós com malha já medidos).
pub fn ler_como_cena_acompanhado(
    bytes: impl Into<Vec<u8>>,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<LeituraCena, Erro> {
    ler_como_cena_compartilhado(Arc::from(bytes.into()), opcoes, acomp)
}

/// Como [`ler_como_cena_acompanhado`], mas compartilhando um buffer [`Arc<[u8]>`] sem copiar
/// os bytes do `.skp`.
pub fn ler_como_cena_compartilhado(
    bytes: Arc<[u8]>,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<LeituraCena, Erro> {
    ler_com(bytes, opcoes, Modo::Cena, Injecao::default(), acomp).map(Saida::em_cena)
}

/// Como [`ler_arquivo_como_cena`], com cancelamento e progresso de `acomp` (ver
/// [`ler_como_cena_acompanhado`]). O arquivo é lido na própria chamada, antes da thread de leitura, e o
/// cancelamento é conferido antes da leitura da OpenSKP.
pub fn ler_arquivo_como_cena_acompanhado(
    caminho: impl AsRef<Path>,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<LeituraCena, Erro> {
    acomp.etapa("Lendo o .skp", 0);
    if acomp.cancelado() {
        return Err(Erro::Cancelado);
    }
    let (bytes, tempo_disco) = ler_do_disco(caminho.as_ref(), opcoes)?;
    let mut saida = ler_com(
        Arc::from(bytes),
        opcoes,
        Modo::Cena,
        Injecao::default(),
        acomp,
    )?;
    saida.relatorio.tempo_disco = Some(tempo_disco);
    Ok(Saida::em_cena(saida))
}

/// Leituras da OpenSKP ativas agora no processo: as que o chamador ainda espera e as que ele
/// abandonou (tempo esgotado ou cancelamento), mas cuja thread ainda não terminou. Com a conta
/// cheia ([`Opcoes::leituras_simultaneas_maximas`]), novas leituras devolvem [`Erro::Ocupado`].
pub fn leituras_em_andamento() -> usize {
    LEITURAS_ATIVAS.load(Ordering::SeqCst)
}

/// Contador global (um por processo: a memória que as leituras soltas seguram também é do processo).
static LEITURAS_ATIVAS: AtomicUsize = AtomicUsize::new(0);

/// Marcador do cancelamento (carga do `resume_unwind`).
struct Cancelado;

/// Marcador da montagem que passou de `instancias_maximas` (carga do `resume_unwind`). Leva a
/// contagem mínima vista quando a montagem parou.
struct InstanciasDemais(u64);

/// Modo da leitura: só a OpenSKP, a OpenSKP mais a conversão direta para o importador, ou a OpenSKP
/// mais o GLB (caminho antigo, para comparação).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Modo {
    Leitura,
    Cena,
    CenaPeloGlb,
}

/// O que a leitura entrega. No modo `Leitura`, a cena da OpenSKP fica em `aberta`. Nos modos de cena ela
/// é consumida pela conversão (ou solta depois do GLB), então `aberta` fica vazia e `importada` leva a
/// cena do importador.
struct Saida {
    relatorio: Relatorio,
    aberta: Option<InstancedScene>,
    importada: Option<importador::Cena>,
}

impl Saida {
    fn em_leitura(self) -> Leitura {
        Leitura {
            cena: self
                .aberta
                .expect("o modo Leitura sempre guarda a cena da OpenSKP"),
            relatorio: self.relatorio,
        }
    }

    fn em_cena(self) -> LeituraCena {
        LeituraCena {
            relatorio: self.relatorio,
            cena: self
                .importada
                .expect("o modo Cena sempre monta a cena do importador"),
        }
    }
}

/// Uma vaga no contador. Vive dentro da thread de leitura e devolve a vaga no `Drop`, qualquer
/// que seja o jeito de a thread acabar (resultado, erro, panic, cancelamento).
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

/// Limite de tamanho, em bytes, para o arquivo cujo começo é `comeco`: o menor entre
/// `tamanho_maximo_classico` e `tamanho_maximo_arquivo` quando o cabeçalho é de clássico (até 2020),
/// senão `tamanho_maximo_arquivo`. O cabeçalho cabe nos primeiros 4096 bytes, então basta passar esse começo.
pub fn limite_do_arquivo(comeco: &[u8], opcoes: &Opcoes) -> u64 {
    if vff::is_legacy(comeco) {
        opcoes
            .tamanho_maximo_classico
            .min(opcoes.tamanho_maximo_arquivo)
    } else {
        opcoes.tamanho_maximo_arquivo
    }
}

/// Lê o arquivo do disco com as mesmas recusas do `leitor_dwg`: não é arquivo comum, está
/// ocupado, passa do limite de tamanho, ou muda durante a leitura. Devolve os bytes e o tempo do disco.
fn ler_do_disco(caminho: &Path, opcoes: &Opcoes) -> Result<(Vec<u8>, Duration), Erro> {
    let inicio = Instant::now();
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
    if tamanho > opcoes.tamanho_maximo_arquivo {
        return Err(Erro::ArquivoGrande {
            tamanho,
            limite: opcoes.tamanho_maximo_arquivo,
        });
    }
    // O cabeçalho diz se é clássico, e o clássico tem limite menor. Lê só o começo, confere o
    // tamanho antes de reservar o vetor e volta ao início do arquivo.
    let mut comeco = Vec::new();
    (&mut arquivo)
        .take(4096)
        .read_to_end(&mut comeco)
        .map_err(nao_abriu)?;
    let limite = limite_do_arquivo(&comeco, opcoes);
    if tamanho > limite {
        return Err(Erro::ArquivoGrande { tamanho, limite });
    }
    arquivo.seek(SeekFrom::Start(0)).map_err(nao_abriu)?;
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
    Ok((bytes, inicio.elapsed()))
}

/// Função que interpreta os bytes: a OpenSKP de verdade, ou um leitor injetado pelos testes.
/// Recebe as opções da OpenSKP (com o progresso que consulta o cancelamento) e a bandeira de cancelamento.
type Interpretar = Box<
    dyn FnOnce(&[u8], &ParseOptions, Arc<AtomicBool>) -> Result<InstancedScene, SkpParseError>
        + Send
        + 'static,
>;

/// Gancho chamado depois de cada etapa da conversão (só os testes o usam).
type Observador = Arc<dyn Fn(Etapa) + Send + Sync>;

/// Peças que só os testes injetam em [`ler_com`]: um leitor no lugar da OpenSKP e um observador
/// das etapas da conversão.
#[derive(Default)]
struct Injecao {
    leitor: Option<Interpretar>,
    depois_da_etapa: Option<Observador>,
}

/// Avisos da OpenSKP, compartilhados entre a thread e quem monta o relatório.
type AvisosCompartilhados = Arc<Mutex<relatorio::Avisos>>;

fn ler_com(
    bytes: Arc<[u8]>,
    opcoes: &Opcoes,
    modo: Modo,
    injecao: Injecao,
    acomp: &Acompanhamento,
) -> Result<Saida, Erro> {
    let limite = limite_do_arquivo(&bytes, opcoes);
    if bytes.len() as u64 > limite {
        return Err(Erro::ArquivoGrande {
            tamanho: bytes.len() as u64,
            limite,
        });
    }
    if !vff::valid_header(&bytes) {
        return Err(Erro::ArquivoInvalido {
            detalhe: "cabeçalho .skp ausente (arquivo vazio, lixo ou outro formato)".into(),
        });
    }
    // Bomba de descompressão: o VFF declara quanto cada entrada ocupa ao ser descomprimida. A
    // conferência é pelo declarado, antes de qualquer descompressão (ver `bytes_descomprimidos_declarados`).
    let limite_descomprimido = opcoes.bytes_descomprimidos_maximos;
    if let Some(declarado) = declarado_que_conta(&bytes)
        && declarado > limite_descomprimido
    {
        return Err(Erro::LimiteExcedido {
            grandeza: Grandeza::BytesDescomprimidos,
            quantidade: declarado,
            limite: limite_descomprimido,
        });
    }
    let (versao, classico) = descrever_versao(&bytes);
    let numero_versao = numero_da_versao(&bytes);
    let tamanho_arquivo = bytes.len() as u64;

    // Quem já desistiu nem começa: não se reserva vaga nem se cria thread.
    if acomp.cancelado() {
        return Err(Erro::Cancelado);
    }
    // A vaga é reservada aqui e entregue à thread, que a devolve ao terminar.
    let vaga = Vaga::reservar(opcoes.leituras_simultaneas_maximas)?;
    let cancelar = Arc::new(AtomicBool::new(false));
    // A thread confere um único sinal de cancelar: o que a espera liga com cancelamento de quem chama,
    // com o prazo e com `opcoes.cancelamento`. Assim a montagem (que confere `acomp`) também para.
    let acomp_thread = acomp.com_sinal(Arc::clone(&cancelar));
    let avisos: AvisosCompartilhados = Arc::new(Mutex::new(relatorio::Avisos::default()));
    let limites = LimitesSaida::de(opcoes);
    let (envio, recebimento) = mpsc::channel::<Result<Saida, Erro>>();

    let cancelar_da_thread = Arc::clone(&cancelar);
    let cancelar_no_fim = Arc::clone(&cancelar);
    let avisos_thread = Arc::clone(&avisos);
    let thread = std::thread::Builder::new()
        .name("leitor_skp".to_string())
        .stack_size(opcoes.tamanho_pilha)
        .spawn(move || {
            let vaga = vaga;
            let resultado = catch_unwind(AssertUnwindSafe(|| {
                trabalhar(
                    &bytes,
                    Contexto {
                        modo,
                        acomp: acomp_thread,
                        cancelar: cancelar_da_thread,
                        avisos: avisos_thread,
                        limites,
                        versao,
                        numero_versao,
                        classico,
                        tamanho_arquivo,
                        injecao,
                    },
                )
            }))
            .unwrap_or_else(|carga| {
                if carga.is::<Cancelado>() {
                    Err(Erro::Cancelado)
                } else if let Some(InstanciasDemais(minima)) = carga.downcast_ref() {
                    Err(Erro::LimiteDuranteLeitura {
                        grandeza: Grandeza::Instancias,
                        quantidade_minima: *minima,
                        limite: limites.instancias,
                    })
                } else {
                    Err(Erro::FalhaInterna {
                        detalhe: format!("panic na leitura: {}", texto_do_panic(carga.as_ref())),
                    })
                }
            });
            // Os bytes do arquivo (até 500 MB) saem antes da vaga: a vaga libera a próxima leitura,
            // e ela não pode começar enquanto esta ainda segura a memória.
            drop(bytes);
            // O resultado fica numa `Option`: sai (`take`) se a leitura foi abandonada, ou segue para a entrega.
            let mut resultado = Some(resultado);
            if cancelar_no_fim.load(Ordering::SeqCst) {
                // Abandonada: ninguém espera o resultado, então ele sai da memória antes da vaga.
                drop(resultado.take());
            }
            // Devolve ao sistema a memória que o alocador guardou (só economia; nunca falha). No Linux leva
            // cerca de 0,1 s, e a pessoa pode cancelar nesse meio tempo.
            memoria_livre::devolver(tamanho_arquivo);
            // Se o cancelamento chegou durante a devolução e o resultado ainda existe, ele sai agora, e a
            // devolução roda de novo, para a memória que ele segurava também voltar ao sistema.
            if resultado.is_some() && cancelar_no_fim.load(Ordering::SeqCst) {
                drop(resultado.take());
                memoria_livre::devolver(tamanho_arquivo);
            }
            // A vaga volta antes da entrega, para quem recebe e já lê de novo.
            drop(vaga);
            // Caminho feliz: se o chamador desistiu nesse instante, o resultado sai aqui, depois da vaga (raro).
            if let Some(resultado) = resultado {
                let _ = envio.send(resultado);
            }
        });
    let thread = match thread {
        Ok(thread) => thread,
        Err(e) => {
            return Err(Erro::FalhaInterna {
                detalhe: format!("não foi possível criar a thread de leitura: {e}"),
            });
        }
    };

    // Resultado na mão: a thread já está saindo, e o `join` espera só esse fim. Soltar a alça nessa hora
    // podia derrubar o processo no Linux: o `pthread_detach` da glibc lê a memória da thread depois de
    // marcá-la solta, e outra thread que termina junto pode já ter devolvido essa memória ao sistema.
    // No cancelamento e no tempo esgotado não há `join`: a alça é solta antes do sinal de cancelar, com
    // a thread ainda trabalhando (em geral), e o chamador segue em frente; a thread solta termina quando o
    // cancelamento for visto (pode demorar: ver "Cancelamento").

    // A espera é em fatias curtas: o cancelamento de quem chamou é visto em até 25 ms, e o prazo
    // do tempo máximo é conferido a cada fatia. `Duration::MAX` estoura o `Instant`: vira sem prazo.
    let prazo = Instant::now().checked_add(opcoes.tempo_maximo);
    loop {
        if acomp.cancelado()
            || opcoes
                .cancelamento
                .as_ref()
                .is_some_and(|c| c.load(Ordering::SeqCst))
        {
            drop(thread);
            cancelar.store(true, Ordering::SeqCst);
            return Err(Erro::Cancelado);
        }
        let agora = Instant::now();
        let fatia = match prazo {
            Some(prazo) => {
                if agora >= prazo {
                    drop(thread);
                    cancelar.store(true, Ordering::SeqCst);
                    return Err(Erro::TempoEsgotado {
                        limite: opcoes.tempo_maximo,
                    });
                }
                (prazo - agora).min(Duration::from_millis(25))
            }
            None => Duration::from_millis(25),
        };
        match recebimento.recv_timeout(fatia) {
            Ok(resultado) => {
                let _ = thread.join();
                return resultado;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = thread.join();
                return Err(Erro::FalhaInterna {
                    detalhe: "a thread de leitura terminou sem devolver resultado".into(),
                });
            }
        }
    }
}

/// Limites de saída, copiados das opções para a thread.
#[derive(Clone, Copy)]
struct LimitesSaida {
    triangulos: u64,
    instancias: u64,
    definicoes: u64,
    texturas: u64,
    bytes_texturas: u64,
}

impl LimitesSaida {
    fn de(opcoes: &Opcoes) -> Self {
        Self {
            triangulos: opcoes.triangulos_maximos,
            instancias: opcoes.instancias_maximas,
            definicoes: opcoes.definicoes_maximas,
            texturas: opcoes.texturas_maximas,
            bytes_texturas: opcoes.bytes_texturas_maximos,
        }
    }
}

/// O que a thread precisa além dos bytes.
struct Contexto {
    modo: Modo,
    /// O acompanhamento de quem chamou: a thread avança o progresso nele. O cancelamento que a
    /// montagem confere é o sinal interno (`com_sinal`), que liga com o cancelamento de quem chama,
    /// com o prazo e com `opcoes.cancelamento`.
    acomp: Acompanhamento,
    cancelar: Arc<AtomicBool>,
    avisos: AvisosCompartilhados,
    limites: LimitesSaida,
    versao: String,
    /// Só o número da versão (`21.0.1`), para o gerador da cena; `None` sem número no cabeçalho.
    numero_versao: Option<String>,
    classico: bool,
    tamanho_arquivo: u64,
    injecao: Injecao,
}

/// O trabalho da thread: interpreta, confere os limites e, nos modos de cena, leva ao importador.
fn trabalhar(bytes: &[u8], contexto: Contexto) -> Result<Saida, Erro> {
    let Contexto {
        modo,
        acomp,
        cancelar,
        avisos,
        limites,
        versao,
        numero_versao,
        classico,
        tamanho_arquivo,
        injecao,
    } = contexto;
    let Injecao {
        leitor,
        depois_da_etapa,
    } = injecao;

    let opcoes_skp = ParseOptions {
        progress: Some(progresso_que_vigia(
            Arc::clone(&cancelar),
            limites.instancias,
        )),
        log: Some(registro_de_avisos(Arc::clone(&avisos))),
        ..ParseOptions::default()
    };
    let inicio = Instant::now();
    acomp.etapa("Lendo o .skp", 0);
    let (cena, leitura_inteira) = match leitor {
        Some(interpretar) => {
            interpretar(bytes, &opcoes_skp, Arc::clone(&cancelar)).map(|cena| (cena, None))
        }
        None => duas_passadas::ler(bytes, &opcoes_skp),
    }
    .map_err(erro_da_openskp)?;
    let tempo_leitura = inicio.elapsed();

    let mut relatorio = Relatorio {
        tamanho_arquivo,
        versao,
        classico,
        tempo_leitura,
        leitura_inteira,
        ..Relatorio::default()
    };
    relatorio.contar(&cena);
    conferir_limites(&relatorio, limites)?;
    {
        let guardados = avisos.lock().unwrap_or_else(|p| p.into_inner());
        relatorio.avisos = guardados.guardados.clone();
        relatorio.avisos_omitidos = guardados.omitidos;
    }

    if modo == Modo::Leitura {
        return Ok(Saida {
            relatorio,
            aberta: Some(cena),
            importada: None,
        });
    }

    if modo == Modo::Cena {
        // Ponto de consulta antes da conversão: se a leitura já foi abandonada, ela nem começa.
        conferir_cancelamento(&cancelar)?;
        let inicio_conversao = Instant::now();
        acomp.etapa("Montando a cena", 0);
        let bruta = conversao::cena_bruta(cena, numero_versao.as_deref(), &cancelar)?;
        avisar(&depois_da_etapa, Etapa::Conversao);
        // A medição de chapas (a parte lenta) confere o cancelamento e avança o progresso a cada nó.
        conferir_cancelamento(&cancelar)?;
        let importada =
            importador::cena::montar_acompanhado(bruta, &importador::Opcoes::default(), &acomp)
                .map_err(conversao::erro_da_montagem)?;
        avisar(&depois_da_etapa, Etapa::Importador);
        relatorio.tempo_conversao = Some(inicio_conversao.elapsed());
        relatorio.contar_importador(&importada);
        return Ok(Saida {
            relatorio,
            aberta: None,
            importada: Some(importada),
        });
    }

    // Caminho pelo GLB (só `ler_como_cena_pelo_glb`). Ponto de consulta antes do GLB: se a leitura
    // já foi abandonada, a conversão nem começa.
    conferir_cancelamento(&cancelar)?;
    let inicio_conversao = Instant::now();
    let glb = to_instanced_glb(
        &cena,
        &InstancedGlbOptions {
            textures: true,
            log: None,
            image_codec: None,
        },
    )
    .map_err(|e| Erro::Conversao {
        detalhe: e.to_string(),
    })?;
    // O GLB já tem a geometria: a cena da OpenSKP sai da memória antes do importador.
    drop(cena);
    avisar(&depois_da_etapa, Etapa::Glb);
    // Ponto de consulta antes do importador (o trecho mais longo da conversão, sem consulta lá dentro).
    conferir_cancelamento(&cancelar)?;
    let importada = importador::ler_bytes_acompanhado(
        Formato::Glb,
        &glb,
        &SemRecursos,
        &importador::Opcoes::da_versao_limpa(),
        &acomp,
    )
    .map_err(|e| match e {
        ErroImportacao::Cancelado => Erro::Cancelado,
        outro => Erro::Importador(outro),
    })?;
    avisar(&depois_da_etapa, Etapa::Importador);
    relatorio.tempo_conversao = Some(inicio_conversao.elapsed());
    relatorio.contar_importador(&importada);
    Ok(Saida {
        relatorio,
        aberta: None,
        importada: Some(importada),
    })
}

/// Ponto de consulta: devolve [`Erro::Cancelado`] se quem chamou já desistiu.
fn conferir_cancelamento(cancelar: &AtomicBool) -> Result<(), Erro> {
    if cancelar.load(Ordering::SeqCst) {
        Err(Erro::Cancelado)
    } else {
        Ok(())
    }
}

/// Chama o observador de testes, se houver, depois de uma etapa da conversão.
fn avisar(depois_da_etapa: &Option<Observador>, etapa: Etapa) {
    if let Some(observador) = depois_da_etapa {
        observador(etapa);
    }
}

/// Confere os limites de saída, na ordem: definições, triângulos, instâncias, texturas, bytes.
fn conferir_limites(relatorio: &Relatorio, limites: LimitesSaida) -> Result<(), Erro> {
    let verificar = |grandeza: Grandeza, quantidade: u64, limite: u64| {
        if quantidade > limite {
            Err(Erro::LimiteExcedido {
                grandeza,
                quantidade,
                limite,
            })
        } else {
            Ok(())
        }
    };
    verificar(
        Grandeza::Definicoes,
        relatorio.definicoes as u64,
        limites.definicoes,
    )?;
    verificar(
        Grandeza::Triangulos,
        relatorio.triangulos,
        limites.triangulos,
    )?;
    verificar(
        Grandeza::Instancias,
        relatorio.instancias as u64,
        limites.instancias,
    )?;
    verificar(
        Grandeza::Texturas,
        relatorio.texturas as u64,
        limites.texturas,
    )?;
    verificar(
        Grandeza::BytesTextura,
        relatorio.bytes_texturas,
        limites.bytes_texturas,
    )
}

/// Quantas vezes a memória da leitura de um .skp passa do conteúdo, quando a leitura vai **em peças**
/// (arquivo de 32 MiB ou mais com ZIP). Medido em 26/12/2026 em três arquivos reais, o maior pico vivo
/// da importação completa foi de 2,4 a 3,4 vezes o declarado; 4 é o arredondamento para cima, com folga.
/// Um arquivo grande que cai na reserva (lido inteiro, até 4,7 vezes) pode passar desta estimativa,
/// porque só se sabe disso durante a leitura.
const FATOR_EM_PECAS: u64 = 4;

/// Quantas vezes a memória da leitura de um .skp passa do conteúdo, quando o arquivo é lido inteiro pela
/// OpenSKP (arquivo menor que 32 MiB, ou a reserva). Medido em 26/12/2026 em três arquivos reais, o pico
/// da leitura foi de 3,8 a 4,7 vezes o conteúdo descompactado; 5 é o arredondamento para cima. O fator dos
/// clássicos (sem ZIP) não foi medido.
const FATOR_LIDO_INTEIRO: u64 = 5;

/// Memória estimada, em bytes, para ler `bytes`: [`FATOR_EM_PECAS`] vezes o conteúdo quando a leitura vai em
/// peças, senão [`FATOR_LIDO_INTEIRO`] vezes o conteúdo. A leitura vai em peças quando há ZIP declarado e o
/// arquivo tem pelo menos `duas_passadas::MINIMO_EM_PECAS`. O conteúdo é o declarado no ZIP (ver
/// `bytes_descomprimidos_declarados`), ou o tamanho do próprio arquivo quando não há ZIP ou o arquivo é
/// clássico. Satura em `u64::MAX`. Não descomprime nada: só lê o diretório do ZIP.
///
/// Devolve `None` quando a leitura recusaria o arquivo antes de ler: tamanho acima de
/// `limite_do_arquivo(bytes, opcoes)` (o do formato do próprio arquivo), cabeçalho que não é de .skp, ou
/// declarado acima de `opcoes.bytes_descomprimidos_maximos`. Quem pergunta ao usuário não deve perguntar
/// por um arquivo que não será lido.
pub fn memoria_estimada(bytes: &[u8], opcoes: &Opcoes) -> Option<u64> {
    if bytes.len() as u64 > limite_do_arquivo(bytes, opcoes) {
        return None;
    }
    if !vff::valid_header(bytes) {
        return None;
    }
    let declarado = declarado_que_conta(bytes);
    if declarado.is_some_and(|d| d > opcoes.bytes_descomprimidos_maximos) {
        return None;
    }
    // `declarado_que_conta` é `None` no clássico, então ele cai no tamanho do arquivo, como pedido.
    let conteudo = declarado.unwrap_or(bytes.len() as u64);
    // Em peças só quando há ZIP declarado e o arquivo é grande o bastante para `ler` ir por esse caminho.
    let em_pecas = declarado.is_some() && bytes.len() as u64 >= duas_passadas::MINIMO_EM_PECAS;
    let fator = if em_pecas {
        FATOR_EM_PECAS
    } else {
        FATOR_LIDO_INTEIRO
    };
    Some(fator.saturating_mul(conteudo))
}

/// O declarado do ZIP que conta para `bytes_descomprimidos_maximos`: o de `bytes_descomprimidos_declarados`,
/// mas `None` no clássico, que não passa por essa conta. É a mesma regra para a recusa de `ler_com` e para
/// a estimativa de `memoria_estimada`, para as duas não divergirem.
fn declarado_que_conta(bytes: &[u8]) -> Option<u64> {
    if vff::is_legacy(bytes) {
        return None;
    }
    bytes_descomprimidos_declarados(bytes)
}

/// Soma dos tamanhos descomprimidos **declarados** no ZIP interno de um VFF, ou `None` quando não
/// há ZIP que a OpenSKP vá abrir (a OpenSKP recusa esses casos pelo próprio caminho).
///
/// A procura do ZIP é a mesma da OpenSKP (`PK\3\4` nos primeiros 4096 bytes). O declarado é só o
/// que o diretório central diz, mas basta: a OpenSKP limita a saída de cada entrada ao tamanho
/// declarado (`inflate_raw`) e recusa a extração se o tamanho não bater. Somar o que cada entrada
/// **pode** ocupar limita a memória da leitura inteira. A soma satura em `u64::MAX`.
fn bytes_descomprimidos_declarados(bytes: &[u8]) -> Option<u64> {
    let inicio = (0..bytes.len().saturating_sub(3).min(4096))
        .find(|&i| &bytes[i..i + 4] == b"PK\x03\x04")?;
    let zip = openskp::zip::ZipArchive::new(&bytes[inicio..]).ok()?;
    let total = (0..zip.len() as u32)
        .filter_map(|i| zip.stat(i).ok())
        .fold(0u64, |soma, entrada| {
            soma.saturating_add(entrada.uncomp_size)
        });
    Some(total)
}

/// Traduz o erro da OpenSKP. As recusas de tamanho e de estrutura (aninhamento, instâncias demais,
/// bloco ZIP que se expande de forma anormal) são [`Erro::EstruturaRecusada`]: o arquivo é válido,
/// só passa dos limites da biblioteca. Os demais são [`Erro::ArquivoInvalido`].
fn erro_da_openskp(erro: SkpParseError) -> Erro {
    // Textos fixos da OpenSKP (versão 1.8.0, ver `third_party/openskp/src/scene_build.rs` e
    // `internal/core.rs`). Uma troca de versão pede rever esta lista (há teste para cada caso).
    const RECUSAS_DE_ESTRUTURA: [&str; 3] = [
        "nesting depth exceeds",
        "instance count exceeds",
        "declares",
    ];
    let texto = erro.message();
    let detalhe = erro.to_string();
    if RECUSAS_DE_ESTRUTURA
        .iter()
        .any(|trecho| texto.contains(trecho))
    {
        Erro::EstruturaRecusada { detalhe }
    } else {
        Erro::ArquivoInvalido { detalhe }
    }
}

/// Só o número da versão do cabeçalho (`21.0.1`), ou `None` quando o cabeçalho não traz um.
/// O número da versão do cabeçalho (ex.: `21.0.1`), se é um texto curto de dígitos e pontos. O cabeçalho
/// é lido com dados ruins: o que não tem essa forma (ou passa de 64 caracteres) vira `None`.
fn numero_da_versao(bytes: &[u8]) -> Option<String> {
    versao_valida(&vff::extract_version(bytes))
}

/// `texto` sem as chaves, se tem só dígitos e pontos, é não vazio e tem até 64 caracteres.
fn versao_valida(texto: &str) -> Option<String> {
    let numero = texto.trim_matches(|c| c == '{' || c == '}');
    let valido = !numero.is_empty()
        && numero.len() <= 64
        && numero.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    valido.then(|| numero.to_string())
}

#[cfg(test)]
mod testes_memoria_estimada {
    use super::{Opcoes, memoria_estimada};

    /// Cabeçalho válido de um .skp (`FF FE FF 0E`), no começo de cada caso.
    const CABECALHO: [u8; 4] = [0xff, 0xfe, 0xff, 0x0e];

    /// Cabeçalho seguido do ZIP de duas entradas de 300 e 200 bytes descompactados: declarado 500.
    fn com_cabecalho_e_zip() -> Vec<u8> {
        let trecho_300 = [b'x'; 300];
        let trecho_200 = [b'y'; 200];
        let zip =
            openskp::zip::write_zip(&[("a.dat", &trecho_300[..]), ("b.dat", &trecho_200[..])]);
        let mut bytes = CABECALHO.to_vec();
        bytes.extend_from_slice(&zip);
        bytes
    }

    #[test]
    fn cabecalho_sem_zip_conta_o_tamanho_do_arquivo() {
        // Cabeçalho + zeros até 1000 bytes, sem ZIP: o conteúdo é o próprio arquivo. 1000 x 5 = 5000.
        let mut bytes = CABECALHO.to_vec();
        bytes.resize(1000, 0);
        assert_eq!(memoria_estimada(&bytes, &Opcoes::default()), Some(5000));
    }

    #[test]
    fn classico_com_zip_dentro_conta_o_tamanho_do_arquivo() {
        // Versão 20 no cabeçalho (UTF-16): é clássico, e o ZIP que ele traga dentro não conta.
        let mut bytes = CABECALHO.to_vec();
        bytes.extend_from_slice(&[0xff, 0xfe, 0xff, 0x08]);
        bytes.extend("{20.0.0}".encode_utf16().flat_map(u16::to_le_bytes));
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(&com_cabecalho_e_zip()[CABECALHO.len()..]);
        assert!(super::vff::is_legacy(&bytes));
        let opcoes = Opcoes {
            bytes_descomprimidos_maximos: 499,
            ..Opcoes::default()
        };
        assert_eq!(
            memoria_estimada(&bytes, &opcoes),
            Some(5 * bytes.len() as u64)
        );
    }

    #[test]
    fn vazio_nao_estima() {
        assert_eq!(memoria_estimada(&[], &Opcoes::default()), None);
    }

    #[test]
    fn sem_cabecalho_nao_estima() {
        assert_eq!(memoria_estimada(&[0u8; 1000], &Opcoes::default()), None);
    }

    #[test]
    fn zip_depois_do_cabecalho_conta_o_declarado_e_nao_o_tamanho_do_arquivo() {
        // Declarado 500 (300 + 200), x 5 = 2500.
        let bytes = com_cabecalho_e_zip();
        let estimada = memoria_estimada(&bytes, &Opcoes::default());
        assert_eq!(estimada, Some(2500));
        assert_ne!(
            estimada,
            Some(5 * bytes.len() as u64),
            "tem de ser o declarado, não o tamanho do arquivo"
        );
    }

    #[test]
    fn declarado_no_limite_passa() {
        let opcoes = Opcoes {
            bytes_descomprimidos_maximos: 500,
            ..Opcoes::default()
        };
        assert_eq!(
            memoria_estimada(&com_cabecalho_e_zip(), &opcoes),
            Some(2500)
        );
    }

    #[test]
    fn declarado_um_acima_do_limite_recusa() {
        let opcoes = Opcoes {
            bytes_descomprimidos_maximos: 499,
            ..Opcoes::default()
        };
        assert_eq!(memoria_estimada(&com_cabecalho_e_zip(), &opcoes), None);
    }

    #[test]
    fn tamanho_do_arquivo_no_limite_passa() {
        let bytes = com_cabecalho_e_zip();
        let opcoes = Opcoes {
            tamanho_maximo_arquivo: bytes.len() as u64,
            ..Opcoes::default()
        };
        assert_eq!(memoria_estimada(&bytes, &opcoes), Some(2500));
    }

    #[test]
    fn tamanho_do_arquivo_um_acima_do_limite_recusa() {
        let bytes = com_cabecalho_e_zip();
        let opcoes = Opcoes {
            tamanho_maximo_arquivo: bytes.len() as u64 - 1,
            ..Opcoes::default()
        };
        assert_eq!(memoria_estimada(&bytes, &opcoes), None);
    }

    /// Bytes pseudoaleatórios de semente fixa (xorshift64). O DEFLATE não encolhe esses bytes, então o
    /// arquivo continua com o tamanho que tem aqui, o que os zeros não deixariam.
    fn bytes_pseudoaleatorios(quantidade: usize) -> Vec<u8> {
        let mut estado: u64 = 0x9E37_79B9_7F4A_7C15;
        (0..quantidade)
            .map(|_| {
                estado ^= estado << 13;
                estado ^= estado >> 7;
                estado ^= estado << 17;
                (estado >> 32) as u8
            })
            .collect()
    }

    #[test]
    fn arquivo_de_32_mib_lido_em_pecas_conta_quatro_vezes_o_declarado() {
        // ZIP de três entradas: 300 + 200 + 32 MiB pseudoaleatórios. Declarado = a soma exata das entradas.
        let grande = bytes_pseudoaleatorios(32 * 1024 * 1024);
        let trecho_300 = [b'x'; 300];
        let trecho_200 = [b'y'; 200];
        let zip = openskp::zip::write_zip(&[
            ("a.dat", &trecho_300[..]),
            ("b.dat", &trecho_200[..]),
            ("c.dat", &grande[..]),
        ]);
        let mut bytes = CABECALHO.to_vec();
        bytes.extend_from_slice(&zip);
        assert!(
            bytes.len() as u64 >= 32 * 1024 * 1024,
            "o arquivo tem de ter 32 MiB ou mais para ir em peças: tem {} bytes",
            bytes.len()
        );
        let declarado = 300 + 200 + grande.len() as u64;
        assert_eq!(
            memoria_estimada(&bytes, &Opcoes::default()),
            Some(4 * declarado),
            "em peças, o fator é 4 (e não 5) vezes o declarado"
        );
    }
}

#[cfg(test)]
mod testes_versao {
    use super::versao_valida;

    #[test]
    fn so_aceita_numero_de_versao_curto() {
        assert_eq!(versao_valida("21.0.1").as_deref(), Some("21.0.1"));
        assert_eq!(versao_valida("{21.0.1}").as_deref(), Some("21.0.1"));
        assert_eq!(versao_valida("unknown"), None);
        assert_eq!(versao_valida(""), None);
        assert_eq!(versao_valida("21.0\u{7}\u{1b}[2J"), None, "controle e lixo");
        assert_eq!(versao_valida("21.0 beta"), None);
        assert_eq!(
            versao_valida(&"1.".repeat(33)),
            None,
            "passa de 64 caracteres"
        );
        assert!(
            versao_valida(&"1.".repeat(32)).is_some(),
            "64 caracteres cabem"
        );
    }
}

/// Descreve a versão do arquivo a partir do cabeçalho: `(texto, é clássico)`.
fn descrever_versao(bytes: &[u8]) -> (String, bool) {
    let classico = vff::is_legacy(bytes);
    // `extract_version` devolve o número entre chaves (`{17.0.1}`); no texto, vai sem elas.
    let numero = vff::extract_version(bytes);
    let numero = numero.trim_matches(|c| c == '{' || c == '}');
    if numero == "unknown" {
        // Sem número no cabeçalho, a OpenSKP trata o arquivo como VFF (não é clássico).
        return (
            "versão não informada no cabeçalho (tratado como VFF)".to_string(),
            classico,
        );
    }
    let nome = if classico {
        "clássico (até a versão 2020)"
    } else {
        "VFF (versão 2021 ou mais nova)"
    };
    (format!("{nome}, versão {numero}"), classico)
}

/// Callback de progresso da OpenSKP. Quando o chamador pediu o cancelamento, sai por `resume_unwind`
/// (não passa pelo panic hook e não imprime nada); o `catch_unwind` da thread transforma isso em
/// [`Erro::Cancelado`]. Na montagem da cena (`BuildScene`, em que `current` é o número de instâncias
/// já montadas), sai também ao passar de `instancias_maximas`, com [`Erro::LimiteDuranteLeitura`].
fn progresso_que_vigia(cancelar: Arc<AtomicBool>, instancias_maximas: u64) -> Arc<ProgressFn> {
    Arc::new(move |progresso: &ParseProgress| {
        if cancelar.load(Ordering::Relaxed) {
            resume_unwind(Box::new(Cancelado));
        }
        if progresso.stage == ParseStage::BuildScene && progresso.current > instancias_maximas {
            resume_unwind(Box::new(InstanciasDemais(progresso.current)));
        }
    })
}

/// Guarda os avisos da OpenSKP (só o nível de aviso: depuração e informação de rotina não entram
/// no relatório).
fn registro_de_avisos(avisos: AvisosCompartilhados) -> Arc<LogFn> {
    Arc::new(move |nivel: LogLevel, mensagem: &str| {
        if nivel == LogLevel::Warning {
            avisos
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .anotar(mensagem);
        }
    })
}

/// Texto de um panic capturado (`&str` ou `String`; qualquer outra carga vira texto fixo).
fn texto_do_panic(carga: &(dyn std::any::Any + Send)) -> String {
    carga
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| carga.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "panic sem texto".to_string())
}

/// Peças para os testes de `tests/` injetarem leitores que dão panic ou demoram, e ganchos nas
/// etapas da conversão. Não faz parte da API: pode mudar sem aviso.
#[doc(hidden)]
pub mod interno_para_testes {
    use super::*;

    /// Leitor injetado no lugar da OpenSKP.
    pub struct Leitor(Interpretar);

    /// Etapas da conversão para o importador, para os ganchos de teste.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Etapa {
        /// A conversão direta acabou: a `CenaBruta` está pronta, antes de `montar` (conversão direta).
        Conversao,
        /// O GLB acabou de ser montado (caminho pelo GLB).
        Glb,
        /// O importador acabou de ler a cena (`montar` no caminho direto; `ler_bytes` no caminho pelo GLB).
        Importador,
    }

    /// Ganchos de [`ler_como_cena_com_ganchos`] e [`ler_como_cena_pelo_glb_com_ganchos`].
    #[derive(Default)]
    pub struct Ganchos {
        /// Troca a OpenSKP por este leitor.
        pub leitor: Option<Leitor>,
        /// Chamado logo depois de cada etapa, **antes** da conferência de cancelamento seguinte.
        pub depois_da_etapa: Option<Arc<dyn Fn(Etapa) + Send + Sync>>,
    }

    /// Lê como [`ler_como_cena`] (conversão direta), com os ganchos de teste.
    pub fn ler_como_cena_com_ganchos(
        bytes: impl Into<Vec<u8>>,
        opcoes: &Opcoes,
        ganchos: Ganchos,
    ) -> Result<LeituraCena, Erro> {
        ler_com_ganchos(bytes, opcoes, Modo::Cena, ganchos)
    }

    /// Lê como [`ler_como_cena_pelo_glb`], com os ganchos de teste.
    pub fn ler_como_cena_pelo_glb_com_ganchos(
        bytes: impl Into<Vec<u8>>,
        opcoes: &Opcoes,
        ganchos: Ganchos,
    ) -> Result<LeituraCena, Erro> {
        ler_com_ganchos(bytes, opcoes, Modo::CenaPeloGlb, ganchos)
    }

    fn ler_com_ganchos(
        bytes: impl Into<Vec<u8>>,
        opcoes: &Opcoes,
        modo: Modo,
        ganchos: Ganchos,
    ) -> Result<LeituraCena, Erro> {
        let injecao = Injecao {
            leitor: ganchos.leitor.map(|l| l.0),
            depois_da_etapa: ganchos.depois_da_etapa,
        };
        ler_com(
            Arc::from(bytes.into()),
            opcoes,
            modo,
            injecao,
            &Acompanhamento::default(),
        )
        .map(Saida::em_cena)
    }

    /// Lê como [`ler_bytes`], mas com o leitor injetado no lugar da OpenSKP.
    pub fn ler_bytes_com_leitor(
        bytes: impl Into<Vec<u8>>,
        opcoes: &Opcoes,
        leitor: Leitor,
    ) -> Result<Leitura, Erro> {
        let injecao = Injecao {
            leitor: Some(leitor.0),
            depois_da_etapa: None,
        };
        ler_com(
            Arc::from(bytes.into()),
            opcoes,
            Modo::Leitura,
            injecao,
            &Acompanhamento::default(),
        )
        .map(Saida::em_leitura)
    }

    /// Marcos de dentro da OpenSKP, para medir a memória por etapa.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Marco {
        /// A varredura do arquivo (`TlvWalk`) acabou: o `model.dat` já foi percorrido.
        FimDaVarredura,
        /// A montagem da cena instanciada começou.
        InicioDaMontagem,
        /// A montagem da cena instanciada acabou.
        FimDaMontagem,
        /// A OpenSKP devolveu a cena; a geometria bruta já saiu da memória.
        Terminou,
    }

    /// Leitor do produto (`duas_passadas::ler`) que avisa `ao_marcar` em cada [`Marco`] e repassa o progresso e o registro.
    pub fn leitor_com_marcos(ao_marcar: Arc<dyn Fn(Marco) + Send + Sync>) -> Leitor {
        com_marcos(ao_marcar, |bytes, opcoes| {
            crate::duas_passadas::ler(bytes, opcoes).map(|(cena, _)| cena)
        })
    }

    /// O embrulho dos marcos, com o leitor que o chamador escolhe (a OpenSKP ou as duas passadas).
    fn com_marcos(
        ao_marcar: Arc<dyn Fn(Marco) + Send + Sync>,
        ler: fn(&[u8], &ParseOptions) -> Result<InstancedScene, SkpParseError>,
    ) -> Leitor {
        Leitor(Box::new(move |bytes, opcoes, _| {
            let progresso_original = opcoes.progress.clone();
            let registro_original = opcoes.log.clone();
            // O fim da varredura sai uma vez só: no progresso completo ou no começo da montagem, o que vier primeiro.
            let varredura_acabou = Arc::new(AtomicBool::new(false));
            let varredura_do_progresso = Arc::clone(&varredura_acabou);
            let varredura_do_registro = varredura_acabou;
            let marcar_progresso = Arc::clone(&ao_marcar);
            let marcar_registro = Arc::clone(&ao_marcar);
            let marcar_fim = ao_marcar;
            let medidas = ParseOptions {
                progress: Some(Arc::new(move |progresso: &ParseProgress| {
                    if progresso.stage == ParseStage::TlvWalk
                        && progresso.current == progresso.total
                        && !varredura_do_progresso.swap(true, Ordering::SeqCst)
                    {
                        marcar_progresso(Marco::FimDaVarredura);
                    }
                    if let Some(original) = &progresso_original {
                        original(progresso);
                    }
                })),
                log: Some(Arc::new(move |nivel: LogLevel, mensagem: &str| {
                    if mensagem.starts_with("Building instanced scene:") {
                        if !varredura_do_registro.swap(true, Ordering::SeqCst) {
                            marcar_registro(Marco::FimDaVarredura);
                        }
                        marcar_registro(Marco::InicioDaMontagem);
                    } else if mensagem.starts_with("Instanced scene build complete") {
                        marcar_registro(Marco::FimDaMontagem);
                    }
                    if let Some(original) = &registro_original {
                        original(nivel, mensagem);
                    }
                })),
                ..opcoes.clone()
            };
            let resultado = ler(bytes, &medidas);
            if resultado.is_ok() {
                marcar_fim(Marco::Terminou);
            }
            resultado
        }))
    }

    /// Lê direto pelas duas passadas, sem o importador, para comparar com a OpenSKP. O `Option` é o motivo da
    /// reserva: `None` quando as duas passadas deram a cena, `Some(motivo)` quando o arquivo foi lido pelo
    /// caminho de hoje.
    pub fn ler_em_duas_passadas(
        bytes: &[u8],
        opcoes: &ParseOptions,
    ) -> Result<(InstancedScene, Option<&'static str>), SkpParseError> {
        // Sem o limite de tamanho: os testes de igualdade pedem as peças também em arquivo pequeno.
        match crate::duas_passadas::ler_em_pecas(bytes, opcoes) {
            Ok(cena) => Ok((cena, None)),
            Err(crate::duas_passadas::Reserva(motivo)) => Ok((
                openskp::parser::build_instanced_scene(bytes, opcoes)?,
                Some(motivo),
            )),
        }
    }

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
                if respeita_cancelamento && cancelar.load(Ordering::Relaxed) {
                    terminou.store(true, Ordering::SeqCst);
                    return Err(SkpParseError::new("cancelado"));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            terminou.store(true, Ordering::SeqCst);
            Err(SkpParseError::new("leitor lento terminou"))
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
            Err(SkpParseError::new("leitor de saída lenta"))
        }))
    }

    /// Leitor que relata progresso de montagem (`BuildScene`, a cada 500 instâncias, como a OpenSKP
    /// real) `passos` vezes, com `pausa` entre um relato e outro. Não confere nada por conta própria:
    /// só o progresso pode interrompê-lo. Liga `terminou` quando a função sai, por qualquer caminho
    /// (inclusive o `resume_unwind` do progresso), pelo `Drop` de `AoSair`.
    pub fn leitor_que_relata(passos: u64, pausa: Duration, terminou: Arc<AtomicBool>) -> Leitor {
        Leitor(Box::new(move |_, opcoes, _| {
            let _ao_sair = AoSair(terminou);
            for passo in 1..=passos {
                if let Some(progresso) = &opcoes.progress {
                    progresso(&ParseProgress {
                        stage: ParseStage::BuildScene,
                        current: passo * 500,
                        total: passos * 500,
                    });
                }
                std::thread::sleep(pausa);
            }
            Err(SkpParseError::new("leitor que relata terminou"))
        }))
    }

    /// Leitor de verdade (a OpenSKP) que, depois de ler, liga o sinal de **quem chama** e espera
    /// `espera` antes de devolver. A espera dá tempo a quem chama de largar a leitura (até ~25 ms),
    /// como numa desistência real: a thread então encontra o cancelamento no ponto de consulta.
    pub fn leitor_real_que_cancela(sinal: Arc<AtomicBool>, espera: Duration) -> Leitor {
        Leitor(Box::new(move |bytes, opcoes, _| {
            let cena = openskp::parser::build_instanced_scene(bytes, opcoes);
            sinal.store(true, Ordering::SeqCst);
            std::thread::sleep(espera);
            cena
        }))
    }

    /// Liga a bandeira ao sair de escopo (também durante um panic).
    struct AoSair(Arc<AtomicBool>);

    impl Drop for AoSair {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
}
