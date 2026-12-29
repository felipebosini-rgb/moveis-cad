//! A **luz indireta progressiva** na vista Realista (B2).
//!
//! Com a opção ligada e a câmera parada, o ambiente da fase A (SH × `intensidade_ceu` e a cubemap
//! especular) dá lugar ao `ceu_visivel` e à `indireta` que o compute traça na GPU, acumulados
//! quadro a quadro até o teto de amostras. Em movimento a vista é a fase A de sempre.
//!
//! # O que acontece em cada quadro (câmera parada)
//!
//! 1. A **chave do quadro** (câmera, sol, céu, luzes, cena, tamanho, opções) mudou? Então o quadro
//!    reinicia: desenha a fase A duas vezes até antes do vidro (cache **A**, com o ambiente, e
//!    cache **B**, sem os dois termos de ambiente), grava o G-buffer (normal, rugosidade, albedo,
//!    metálico) e zera o acumulador. Senão, esses passos são pulados.
//! 2. Soma algumas amostras ao acumulador (as que cabem em ~30 ms, medidas na GPU, e no máximo o
//!    dobro das do quadro anterior).
//! 3. **Compõe** (`compor.wgsl`): `B + exposição × (ceu_visivel + indireta) × albedo`, misturado
//!    com A por `min(1, amostras / 8)` (sem salto de brilho quando a câmera para).
//! 4. Desenha o vidro por cima, a curva de tom e o passe final, como na fase A.
//!
//! Espelho planar e céu ficam com a fase A. O vidro é o da fase A (a luz indireta que passa por
//! ele fica para o B3).
//!
//! # Quando a luz indireta não vale
//!
//! [`decidir`] é uma função pura: placa sem compute, modo de compatibilidade, BVH que não coube na
//! placa (nem com níveis de detalhe) ou que não saiu, pipelines recusados pelo driver. Nesses casos
//! a vista continua como a fase A, e o motivo vai para [`EstadoDaIndireta::Indisponivel`] (e para
//! os avisos). O que depende **só do tamanho do quadro** (o acumulador ou os alvos não cabem) é
//! outra coisa: fica em `sem_espaco`, é recalculado a cada tamanho e solta os alvos; a vista menor
//! traz a luz indireta de volta sem refazer a BVH.
//!
//! # Ordem do quadro
//!
//! `planejar_indireta` primeiro **prepara** (BVH, pipelines, alvos e acumulador no tamanho do
//! quadro), depois calcula a chave e **reinicia** o que mudou (zera o acumulador) e só **então**
//! chama [`decidir`] com as amostras que o acumulador tem de verdade: decidir antes do reinício
//! olhava as amostras do acumulador velho e, depois de completar o teto, deixava a vista parada em
//! uma amostra para sempre.

use super::*;
use crate::realista::indireta::gpu::{
    AcumuladorGpu, BvhNaGpu, CaminhoGpu, ConfigGpu, ErroDeEnvio, FontesNaGpu, GBufferGpu,
    LeituraContadoresObjeto, LimitesDeEnvio, Primario,
};
use crate::realista::indireta::{
    FontesDeLuz, LARGURA_DO_CEU, OpcoesBvh, OpcoesCaminho, ReconstrutorDaBvh,
};
use crate::realista::opcoes::ResolucaoDaIndireta;
use crate::simplificacao::NiveisDaCena;
use std::collections::BTreeSet;

pub use crate::realista::indireta::orcamento::{
    AMOSTRAS_DA_MISTURA, DiagnosticoDaIndireta, ORCAMENTO_DA_PAREDE_MS, ORCAMENTO_MS,
    OrigemDaMedida, PASSADAS_MAXIMAS_POR_QUADRO, TEMPO_DA_MISTURA_MS, peso_da_mistura,
};
use crate::realista::indireta::orcamento::{
    EstadoDoLote, HistoricoDeLotes, MedidasDoQuadro, amostras_por_segundo_em_faixas,
    custo_fixo_do_quadro, escolher_lote, faixas_por_passada, faixas_restantes, linhas_do_quadro,
    mistura_terminou, montar_medidas, plano_de_faixas, suavizar,
};
use std::sync::mpsc;
use std::time::Instant;

/// Bytes do uniforme de `compor.wgsl` (`a`, `b`, `c` e a matriz `inv_vp`).
const TAMANHO_DO_UNIFORME_DA_COMPOSICAO: u64 = 112;
/// Quantos pixels do alvo a distância ao plano pode valer na reconstrução guiada da meia resolução
/// (o peso é **cheio** até a metade disso e **zera** na tolerância, ver `compor.wgsl`). A distância
/// é medida contra o PLANO do pixel, que é exata para superfície plana a qualquer inclinação; a
/// tolerância só serve a curvas, relevo e à precisão da profundidade. Com 3 (era 6, revisão do
/// PR 55), uma porta 18 mm à frente do corpo do armário, a 5 m em 1080p (4 pegadas), não passa luz.
pub(super) const TOLERANCIA_DO_PLANO_EM_PIXELS: f32 = 3.0;

/// O pipeline da composição para o teste sintético (a vista usa o mesmo, criado na thread).
#[cfg(feature = "exemplos")]
pub(super) fn pipeline_de_compor(
    device: &wgpu::Device,
    formato_hdr: wgpu::TextureFormat,
) -> PipelineCompor {
    RenderRealista::pipeline_de_compor(device, formato_hdr)
}

/// Escreve o uniforme da composição (o mesmo para a vista e para o teste sintético).
#[allow(clippy::too_many_arguments)]
pub(super) fn escrever_parametros_da_composicao(
    queue: &wgpu::Queue,
    uniformes: &wgpu::Buffer,
    alvo: (u32, u32),
    acumulador: (u32, u32),
    meia: bool,
    exposicao: f32,
    peso: f32,
    amostras: u32,
    tolerancia: f32,
    recorte_para_o_mundo: &crate::matematica::Mat4,
) {
    let mut params = [0f32; 28];
    params[..12].copy_from_slice(&[
        alvo.0 as f32,
        alvo.1 as f32,
        exposicao,
        peso,
        1.0 / amostras.max(1) as f32,
        1.0,
        0.0,
        0.0,
        f32::from(u8::from(meia)),
        acumulador.0 as f32,
        acumulador.1 as f32,
        tolerancia,
    ]);
    params[12..].copy_from_slice(&crate::matematica::para_f32(recorte_para_o_mundo));
    queue.write_buffer(uniformes, 0, bytemuck::cast_slice(&params));
}

/// Cria uma thread de fundo com o nome dado. No alvo wasm32 não há threads: não se exige `Send`
/// (a tarefa captura recursos do wgpu, que não são `Send` no backend WebGPU) e a criação devolve
/// erro, como o `spawn` da std faz em qualquer plataforma sem threads. Quem chama já trata o erro.
#[cfg(not(target_arch = "wasm32"))]
fn criar_thread_de_fundo<F>(nome: &str, tarefa: F) -> std::io::Result<()>
where
    F: FnOnce() + Send + 'static,
{
    std::thread::Builder::new()
        .name(nome.into())
        .spawn(tarefa)
        .map(|_| ())
}

#[cfg(target_arch = "wasm32")]
fn criar_thread_de_fundo<F>(_nome: &str, _tarefa: F) -> std::io::Result<()>
where
    F: FnOnce(),
{
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "threads de fundo não existem no alvo wasm32",
    ))
}

/// A inversa da `vp` da fase A, relativa à origem da vista (o que o G-buffer e a reconstrução
/// precisam para achar a posição de um pixel a partir da profundidade).
fn recorte_para_o_mundo(c: &ContextoRealista<'_>) -> crate::matematica::Mat4 {
    let vp = c.na_janela(
        &c.camera
            .matriz_visao_projecao_relativa(c.origem, c.aspecto()),
    );
    inversa(&vp).unwrap_or(crate::matematica::IDENTIDADE)
}

/// Formato do G-buffer.
// A tabela de luzes da GPU guarda tudo o que `preparar_com_limiar` deixa (o aviso de luzes cortadas
// é o da fase A, em `planejar_indireta`).
const _: () = assert!(
    crate::realista::indireta::gpu::LUZES_MAXIMAS_NA_GPU >= crate::realista::luzes::MAX_LUZES
);

const FORMATO_GBUFFER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// O terceiro alvo do G-buffer (B3b, M6): a normal geométrica em octaedro, 2 x 16F = 4 bytes.
const FORMATO_GBUFFER_GEOMETRICA: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
/// Bytes por pixel dos alvos da luz indireta: os dois caches (HDR) e os dois G-buffers (16F x 4),
/// mais a normal geométrica (16F x 2).
const BYTES_POR_PIXEL_DOS_ALVOS: u64 = 4 * 8 + 4;

/// O estado de uma acumulação em curso, a partir das amostras que o acumulador tem e de a mistura
/// com a fase A já ter terminado (função pura: o quadro a chama de novo depois de somar, para o
/// estado nunca ficar um quadro atrasado). No teto de amostras a acumulação só está `Completa`
/// quando a mistura também terminou (M2): numa placa rápida o teto chega antes dos 300 ms da
/// mistura, e a vista precisa de mais alguns quadros para acabar de trocar a imagem.
pub fn estado_da_acumulacao(
    amostras: u32,
    maximo: u32,
    mistura_completa: bool,
) -> EstadoDaIndireta {
    if amostras >= maximo && mistura_completa {
        EstadoDaIndireta::Completa { amostras }
    } else {
        EstadoDaIndireta::Acumulando { amostras, maximo }
    }
}

/// Em que pé está a BVH da cena na GPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FaseDaBvh {
    Ausente,
    Montando,
    Pronta,
    /// Não saiu ou não coube: o motivo, para o aviso.
    Indisponivel(String),
}

/// O que fazer quando a BVH da cena não cabe nos buffers da placa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeNaoCouber {
    /// Refaz com os níveis de detalhe das decorações pesadas (menos triângulos).
    RefazerComNiveis,
    Desistir,
}

/// A primeira tentativa usa a malha completa; se não coube e há níveis ainda não usados, tenta com
/// eles; senão desiste.
pub fn se_nao_couber(niveis_disponiveis: bool, ja_com_niveis: bool) -> SeNaoCouber {
    if niveis_disponiveis && !ja_com_niveis {
        SeNaoCouber::RefazerComNiveis
    } else {
        SeNaoCouber::Desistir
    }
}

/// O estado da luz indireta, para a interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EstadoDaIndireta {
    /// Opção desligada (ou fora da vista: imagem final e exportação).
    Desligada,
    /// A BVH ainda está sendo montada.
    MontandoBvh,
    /// A BVH está pronta e os pipelines (o compute, o G-buffer e a composição) ainda estão sendo
    /// compilados **numa thread à parte** (B3): a vista segue na fase A. No DX12 o FXC leva cerca de
    /// 8 s, e antes isso congelava a janela.
    CompilandoPipelines,
    /// Câmera em movimento: a fase A.
    EmMovimento,
    Acumulando {
        amostras: u32,
        maximo: u32,
    },
    Completa {
        amostras: u32,
    },
    /// Ligada, mas esta placa ou esta cena não a permite (o motivo, em português).
    Indisponivel(String),
}

impl EstadoDaIndireta {
    /// Vale a pena pedir outro quadro agora.
    pub fn pede_novo_quadro(&self) -> bool {
        matches!(
            self,
            EstadoDaIndireta::MontandoBvh
                | EstadoDaIndireta::CompilandoPipelines
                | EstadoDaIndireta::Acumulando { .. }
        )
    }
}

/// Entrada de [`decidir`].
#[derive(Clone, Debug)]
pub struct EntradaDaDecisao {
    pub luz_indireta: bool,
    /// A placa tem compute (e os limites que a luz indireta pede).
    pub compute: bool,
    pub compativel: bool,
    /// Vista de navegação: um quadro só (sem acúmulo subpixel), sem janela, não é imagem final e
    /// não faz parte de uma exportação.
    pub so_vista: bool,
    pub camera_parada: bool,
    pub bvh: FaseDaBvh,
    /// Os pipelines da luz indireta já foram compilados (e aceitos pela placa).
    pub pipelines_prontos: bool,
    pub amostras: u32,
    pub maximo: u32,
    /// A mistura com a fase A já terminou (ver [`mistura_terminou`]).
    pub mistura_completa: bool,
}

/// Decide o estado (função pura; os testes cobrem cada ramo).
pub fn decidir(e: &EntradaDaDecisao) -> EstadoDaIndireta {
    if !e.luz_indireta || !e.so_vista {
        return EstadoDaIndireta::Desligada;
    }
    if !e.compute {
        return EstadoDaIndireta::Indisponivel(
            "a placa não tem compute (ou os limites dela são pequenos demais)".into(),
        );
    }
    if e.compativel {
        return EstadoDaIndireta::Indisponivel("o modo de compatibilidade está ligado".into());
    }
    match &e.bvh {
        FaseDaBvh::Indisponivel(m) => return EstadoDaIndireta::Indisponivel(m.clone()),
        FaseDaBvh::Ausente | FaseDaBvh::Montando => return EstadoDaIndireta::MontandoBvh,
        FaseDaBvh::Pronta => {}
    }
    if !e.camera_parada {
        return EstadoDaIndireta::EmMovimento;
    }
    if !e.pipelines_prontos {
        return EstadoDaIndireta::CompilandoPipelines;
    }
    estado_da_acumulacao(e.amostras, e.maximo, e.mistura_completa)
}

/// Alvos de tela da luz indireta.
pub(in crate::realista) struct AlvosIndireta {
    pub largura: u32,
    pub altura: u32,
    pub cache_a: wgpu::Texture,
    pub cache_b: wgpu::Texture,
    /// (normal, rugosidade).
    pub gb_a: wgpu::Texture,
    /// (albedo, metálico).
    pub gb_b: wgpu::Texture,
    /// A normal geométrica (octaedro, `Rg16Float`; B3b, M6).
    pub gb_c: wgpu::Texture,
}

pub(super) struct PipelineCompor {
    pub(super) layout: wgpu::BindGroupLayout,
    pub(super) pipeline: wgpu::RenderPipeline,
    pub(super) uniformes: wgpu::Buffer,
}

/// O que a composição usou no último quadro.
#[derive(Clone, Copy, Debug)]
struct UltimaComposicao {
    amostras: u32,
    peso: f32,
    exposicao: f32,
    /// Milissegundos desde o reinício que valeram para o peso.
    ms_da_mistura: f64,
}

/// Convertida de `f16` (IEEE 754 meia precisão) para `f32`.
pub(super) fn meia_para_f32(bits: u16) -> f32 {
    let sinal = if bits & 0x8000 != 0 { -1.0f32 } else { 1.0 };
    let expoente = i32::from((bits >> 10) & 0x1f);
    let mantissa = f32::from(bits & 0x3ff);
    match expoente {
        0 => sinal * mantissa * 2f32.powi(-24),
        31 if mantissa == 0.0 => sinal * f32::INFINITY,
        31 => f32::NAN,
        e => sinal * (1.0 + mantissa / 1024.0) * 2f32.powi(e - 15),
    }
}

/// A composição lida da GPU (ver [`RenderRealista::ler_composicao_da_indireta`]): texturas
/// `Rgba16Float` convertidas para `f32`, um `[r, g, b, a]` por pixel, linha a linha.
#[derive(Clone, Debug)]
pub struct ComposicaoLida {
    pub largura: u32,
    pub altura: u32,
    /// Amostras do acumulador na composição.
    pub amostras: u32,
    /// O peso da mistura que a composição recebeu.
    pub peso: f32,
    /// Os milissegundos desde o reinício com que `peso` foi calculado
    /// (`peso_da_mistura(amostras, ms_da_mistura)`).
    pub ms_da_mistura: f64,
    /// O fator de exposição que a composição recebeu.
    pub exposicao: f32,
    /// A fase A completa, antes do vidro.
    pub cache_a: Vec<[f32; 4]>,
    /// A fase A sem os dois termos de ambiente.
    pub cache_b: Vec<[f32; 4]>,
    /// G-buffer: normal e rugosidade.
    pub normal_rugosidade: Vec<[f32; 4]>,
    /// G-buffer: albedo e metálico (-1 = espelho planar).
    pub base_metalico: Vec<[f32; 4]>,
    /// G-buffer: a normal geométrica (B3b, M6), já decodificada do octaedro (`w` = 0).
    pub normal_geometrica: Vec<[f32; 4]>,
    /// O HDR depois da composição e do vidro, antes da curva de tom.
    pub hdr: Vec<[f32; 4]>,
}

/// A composição que está nos alvos da vista (o HDR depois do vidro e a curva de tom): o que
/// valeu para ela. Um quadro com tudo igual (a mesma chave, as mesmas amostras completas, o mesmo
/// peso da mistura e a mesma exposição) dá a mesma imagem, e a vista a **reaproveita** em vez de
/// refazer a composição, o vidro e o tom (P3 do B3 desempenho 2).
#[derive(Clone, Copy, Debug, PartialEq)]
struct ComposicaoPronta {
    chave: u64,
    amostras: u32,
    peso: f32,
}

/// Tudo da luz indireta que o renderizador guarda entre quadros.
pub(in crate::realista) struct RecursosIndireta {
    /// Criado só quando a luz indireta é usada (o renderizador tira e devolve esta estrutura a
    /// cada quadro; sem a thread de montagem ela não aloca nada).
    reconstrutor: Option<ReconstrutorDaBvh>,
    caminho: Option<Result<CaminhoGpu, String>>,
    /// A cena da BVH. Guarda o `Arc` (e compara com [`Arc::ptr_eq`]), como o HDR da fase A: o
    /// endereço sozinho (`Arc::as_ptr`) é reaproveitado quando a cena velha é solta e a nova nasce
    /// no mesmo lugar (problema ABA), e a vista ficaria com a cena velha.
    cena_da_bvh: Option<Arc<CenaVista>>,
    /// Conta as cenas já vistas (entra na chave do quadro).
    versao_da_cena: u64,
    /// Objetos deixados de fora da BVH nesta sessão de render (fusível do render, Q7).
    objetos_excluidos: Arc<BTreeSet<u32>>,
    /// Versão do conjunto de objetos excluídos (força reconstrução da BVH quando muda).
    versao_excluidos: u64,
    /// Versão dos excluídos com que a BVH atual foi pedida.
    versao_excluidos_da_bvh: u64,
    /// Leituras assíncronas prontas dos contadores por objeto, aguardando coleta pelo editor/app.
    leituras_fusivel: Vec<LeituraContadoresObjeto>,
    com_niveis: bool,
    pub niveis: Option<Arc<NiveisDaCena>>,
    bvh: Option<BvhNaGpu>,
    /// Quantas etapas do reinício já foram feitas (0 = nenhuma; `EtapaDoReinicio::TODAS.len()` =
    /// o reinício acabou). Zerado quando a chave do quadro muda.
    etapas_feitas: usize,
    /// O primeiro quadro que soma amostras depois do reinício já passou? Ele paga o que só se paga
    /// uma vez (compilar o compute no driver, alocar o `parcial`): o intervalo até o quadro
    /// seguinte não diz o custo de uma passada, e a vista não o conta como medida de parede (antes
    /// do P7 esse era o próprio quadro do reinício, que também não contava).
    ja_somou_depois_do_reinicio: bool,
    /// O envio da BVH à placa, numa thread própria (B3 desempenho 2, P7): a BVH montada já chegou,
    /// mas subir centenas de MiB (`create_buffer` mapeado + cópia) não pode segurar o quadro. O
    /// quadro só pergunta se acabou. Largar o envio o cancela: a thread que ainda não começou a subir
    /// não sobe (e solta a BVH da CPU), e a que já subiu solta os buffers ao ver o canal fechado.
    envio_da_bvh: Option<EnvioDaBvh>,
    /// Quantos envios da BVH a thread chegou a fazer de fato (só os testes: o cancelado não conta).
    #[cfg(feature = "exemplos")]
    envios_da_bvh_feitos: Arc<std::sync::atomic::AtomicU32>,
    /// A BVH (e só ela): ausente, montando (inclui o envio), pronta ou indisponível para esta cena.
    pub fase: FaseDaBvh,
    /// Pipelines que o driver recusou no G-buffer ou na composição (vale para o dispositivo todo:
    /// só a opção desligada e ligada de novo, via [`liberar`](Self::liberar), tenta outra vez).
    /// O `CaminhoGpu` recusado (`caminho` com `Err`) **não** é refeito nunca: o dispositivo é o
    /// mesmo, e a recusa vale enquanto o renderizador viver.
    falha_permanente: Option<String>,
    /// O quadro deste tamanho não cabe (acumulador acima do binding, ou alvos recusados): o
    /// tamanho e o motivo. Recalculado quando o tamanho muda; não mexe na BVH.
    sem_espaco: Option<((u32, u32), String)>,
    fontes: Option<FontesNaGpu>,
    /// A placa não deu memória para a amostra em curso das faixas (M4 do PR 51): as passadas voltam
    /// a ser inteiras até o acumulador ser refeito (outro tamanho, ou a opção ligada de novo).
    sem_memoria_para_faixas: bool,
    pub acc: Option<AcumuladorGpu>,
    pub alvos: Option<AlvosIndireta>,
    pub pipeline_gbuffer: Option<wgpu::RenderPipeline>,
    pub pipeline_gbuffer_instanciado: Option<wgpu::RenderPipeline>,
    compor: Option<PipelineCompor>,
    chave: Option<u64>,
    /// Os lotes dos dois últimos quadros desenhados (a parede mostra o de dois quadros atrás).
    lotes_recentes: HistoricoDeLotes,
    /// A memória da política do lote (espera depois de mudar, teto da parede); volta ao inicial
    /// quando a acumulação reinicia.
    estado_do_lote: EstadoDoLote,
    /// O teto de amostras do último quadro planejado.
    maximo: u32,
    /// A resolução com que o acumulador atual foi criado (a composição precisa saber).
    resolucao: ResolucaoDaIndireta,
    /// Quando a acumulação atual recomeçou (o reinício mais recente): a mistura com a fase A (M2)
    /// conta o tempo daqui.
    inicio_da_acumulacao: Option<Instant>,
    /// O instante em que o quadro atual foi planejado: o plano, a soma, a composição e o estado do
    /// quadro usam todos este, e não cada um o seu relógio.
    instante_do_quadro: Option<Instant>,
    /// Começo do quadro anterior que acumulou (`None` no que reiniciou, que desenha a fase A três
    /// vezes e não vale como medida): o tempo de parede é a diferença para o deste quadro.
    inicio_do_quadro_anterior: Option<Instant>,
    /// Média móvel das amostras por segundo.
    taxa: Option<f64>,
    /// O que o app e a bancada mostram.
    diagnostico: DiagnosticoDaIndireta,
    /// Fixa os milissegundos desde o reinício (só os testes: o relógio de verdade depende da
    /// velocidade da máquina).
    #[cfg(feature = "exemplos")]
    ms_da_mistura_fixos: Option<f64>,
    /// Usa a consulta de tempo da GPU se o dispositivo a tem (desligada, a vista se comporta como
    /// numa placa sem `TIMESTAMP_QUERY`: a bancada compara as duas políticas).
    usar_timestamp: bool,
    /// Os parâmetros da última composição (para os testes).
    ultima_composicao: Option<UltimaComposicao>,
    /// A composição que os alvos guardam agora, se ainda vale (ver [`ComposicaoPronta`]). Qualquer
    /// quadro que não compõe (a câmera em movimento, a opção desligada) a invalida.
    composicao_pronta: Option<ComposicaoPronta>,
    /// Quantas vezes a composição foi refeita (compor, vidro e tom): para os testes e a bancada.
    composicoes: u64,
    pub camera_parada: bool,
    pub estado: EstadoDaIndireta,
    /// Aviso já dado (não repete a cada quadro).
    aviso_dado: Option<String>,
    /// Luzes cortadas (acima do que a GPU enxerga) já avisadas.
    aviso_de_luzes: Option<u32>,
    /// A compilação dos pipelines numa thread à parte, em curso (B3). Sobrevive a `liberar` e a
    /// `soltar_a_cena`: o pipeline não depende da cena, e perder 8 s de FXC por ligar e desligar a
    /// opção seria pior que deixá-la terminar.
    compilando: Option<Compilacao>,
    /// Quanto a thread levou para compilar os pipelines (ms), quando já terminou.
    tempo_da_compilacao_ms: Option<f64>,
    /// Faixas por passada da acumulação em curso (1 = passadas inteiras). Só muda no limite entre
    /// duas amostras.
    faixas: u32,
    /// O custo de uma passada **inteira** que a vista conhece (ms) e se ele é exato (timestamp).
    /// Sobrevive ao reinício: o quadro que reinicia não tem medida nova, mas sabe quanto custava.
    custo_conhecido: Option<(f64, bool)>,
    /// O custo fixo do quadro (ms): o que a parede tem além do compute (composição, vidro, tom,
    /// final), em média móvel. Só se conhece com timestamp (o compute exato) e com o quadro mais
    /// longo que a tela. Faz a faixa custar pelo menos o triplo dele (I5 do PR 51).
    custo_fixo_ms: Option<f64>,
    /// Atraso artificial da thread de compilação (ms), só nos testes: prova que o quadro não
    /// espera por ela.
    #[cfg(feature = "exemplos")]
    atraso_da_compilacao_ms: u64,
    /// Atraso artificial do envio da BVH (ms), só nos testes: prova que o quadro não espera por ele.
    #[cfg(feature = "exemplos")]
    atraso_do_envio_da_bvh_ms: u64,
    /// Força as faixas por passada (1 = passadas inteiras), só nos testes: compara o que as faixas
    /// somam com o que as passadas inteiras somam.
    #[cfg(feature = "exemplos")]
    faixas_forcadas: Option<u32>,
    /// Fixa o tempo de parede entre quadros e a duração do callback (ms), só nos testes: sem a
    /// consulta de tempo a política mede o custo pela parede, e a parede do lavapipe depende da
    /// velocidade e da carga da máquina (I3 da revisão do PR 55). Os quadros que não valem como
    /// medida (o primeiro, o que reiniciou) continuam sem parede.
    #[cfg(feature = "exemplos")]
    medidas_fixas_ms: Option<(f64, f64)>,
    /// A thread do envio da BVH dá pânico, só nos testes: a vista não pode ficar em "montando" para
    /// sempre (R10 da revisão do PR 55).
    #[cfg(feature = "exemplos")]
    panico_no_envio_da_bvh: bool,
}

/// O resultado da thread de compilação dos pipelines.
struct PipelinesProntos {
    caminho: Result<CaminhoGpu, String>,
    gbuffer: Result<wgpu::RenderPipeline, String>,
    gbuffer_instanciado: Result<wgpu::RenderPipeline, String>,
    compor: Result<PipelineCompor, String>,
    /// Quanto a thread levou (ms).
    ms: f64,
}

/// Uma compilação em curso.
struct Compilacao {
    receptor: mpsc::Receiver<PipelinesProntos>,
}

/// O envio da BVH em curso: o receptor do resultado e a marca de que ele ainda interessa. A thread
/// guarda só um `Weak` da marca: com o envio largado (troca de cena, luz desligada), ela vê que ninguém
/// mais espera e nem começa a subir.
struct EnvioDaBvh {
    receptor: mpsc::Receiver<Result<BvhNaGpu, ErroDeEnvio>>,
    _interessa: Arc<()>,
}

impl Default for RecursosIndireta {
    fn default() -> Self {
        RecursosIndireta {
            reconstrutor: None,
            caminho: None,
            cena_da_bvh: None,
            versao_da_cena: 0,
            objetos_excluidos: Arc::new(BTreeSet::new()),
            versao_excluidos: 0,
            versao_excluidos_da_bvh: 0,
            leituras_fusivel: Vec::new(),
            com_niveis: false,
            niveis: None,
            bvh: None,
            etapas_feitas: EtapaDoReinicio::TODAS.len(),
            ja_somou_depois_do_reinicio: true,
            envio_da_bvh: None,
            #[cfg(feature = "exemplos")]
            envios_da_bvh_feitos: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            fase: FaseDaBvh::Ausente,
            falha_permanente: None,
            sem_espaco: None,
            fontes: None,
            sem_memoria_para_faixas: false,
            acc: None,
            alvos: None,
            pipeline_gbuffer: None,
            pipeline_gbuffer_instanciado: None,
            compor: None,
            chave: None,
            lotes_recentes: HistoricoDeLotes::default(),
            estado_do_lote: EstadoDoLote::default(),
            maximo: 0,
            resolucao: ResolucaoDaIndireta::PADRAO,
            inicio_da_acumulacao: None,
            instante_do_quadro: None,
            inicio_do_quadro_anterior: None,
            taxa: None,
            diagnostico: DiagnosticoDaIndireta::default(),
            #[cfg(feature = "exemplos")]
            ms_da_mistura_fixos: None,
            usar_timestamp: true,
            ultima_composicao: None,
            composicao_pronta: None,
            composicoes: 0,
            camera_parada: false,
            estado: EstadoDaIndireta::Desligada,
            aviso_dado: None,
            aviso_de_luzes: None,
            compilando: None,
            tempo_da_compilacao_ms: None,
            faixas: 1,
            custo_conhecido: None,
            custo_fixo_ms: None,
            #[cfg(feature = "exemplos")]
            atraso_da_compilacao_ms: 0,
            #[cfg(feature = "exemplos")]
            atraso_do_envio_da_bvh_ms: 0,
            #[cfg(feature = "exemplos")]
            faixas_forcadas: None,
            #[cfg(feature = "exemplos")]
            medidas_fixas_ms: None,
            #[cfg(feature = "exemplos")]
            panico_no_envio_da_bvh: false,
        }
    }
}

impl RecursosIndireta {
    /// Solta o que ocupa GPU (a opção foi desligada, ou o renderizador liberou os alvos).
    pub fn liberar(&mut self) {
        if let Some(rc) = &self.reconstrutor {
            rc.cancelar();
        }
        self.cena_da_bvh = None;
        self.com_niveis = false;
        self.bvh = None;
        self.envio_da_bvh = None;
        self.fase = FaseDaBvh::Ausente;
        self.faixas = 1;
        self.falha_permanente = None;
        self.sem_espaco = None;
        self.fontes = None;
        self.sem_memoria_para_faixas = false;
        self.acc = None;
        self.alvos = None;
        self.chave = None;
        self.composicao_pronta = None;
        self.estado = EstadoDaIndireta::Desligada;
        self.aviso_dado = None;
        self.aviso_de_luzes = None;
        self.zerar_a_medida();
    }

    /// Esquece os relógios e a taxa da acumulação em curso (ela acabou ou vai recomeçar).
    fn zerar_a_medida(&mut self) {
        self.inicio_da_acumulacao = None;
        self.inicio_do_quadro_anterior = None;
        self.taxa = None;
        self.diagnostico = DiagnosticoDaIndireta::default();
    }

    /// Milissegundos desde que a acumulação recomeçou, no instante do quadro.
    fn ms_da_mistura(&self) -> f64 {
        #[cfg(feature = "exemplos")]
        if let Some(ms) = self.ms_da_mistura_fixos {
            return ms;
        }
        match (self.instante_do_quadro, self.inicio_da_acumulacao) {
            (Some(agora), Some(inicio)) => {
                agora.saturating_duration_since(inicio).as_secs_f64() * 1000.0
            }
            _ => 0.0,
        }
    }

    /// A mistura com a fase A já terminou com as amostras que há (ver [`mistura_terminou`]).
    fn mistura_completa(&self) -> bool {
        mistura_terminou(self.amostras(), self.maximo, self.ms_da_mistura())
    }

    /// A recusa do dispositivo que vale para o resto da vida do renderizador, se há uma: a dos
    /// pipelines (até o próximo [`liberar`](Self::liberar)) ou a do `CaminhoGpu`, que nunca é
    /// recriado. Com ela não se monta nem se envia BVH nenhuma.
    fn recusa_do_dispositivo(&self) -> Option<String> {
        match &self.caminho {
            Some(Err(m)) => Some(m.clone()),
            _ => self.falha_permanente.clone(),
        }
    }

    /// Solta tudo o que a luz indireta guarda da cena e do quadro (a cena da BVH, os níveis, a
    /// BVH, as fontes, os alvos e o acumulador), mas **mantém** o `caminho`, os pipelines e a
    /// `falha_permanente`. Para quando a luz indireta não pode rodar (modo de compatibilidade,
    /// sem compute, o driver recusou o compute): o `Arc` da cena velha não fica retido enquanto
    /// a pessoa edita. A BVH volta a ser pedida quando a opção voltar a valer.
    fn soltar_a_cena(&mut self) {
        if let Some(rc) = &self.reconstrutor {
            rc.cancelar();
        }
        self.cena_da_bvh = None;
        self.niveis = None;
        self.com_niveis = false;
        self.bvh = None;
        self.envio_da_bvh = None;
        self.fase = FaseDaBvh::Ausente;
        self.fontes = None;
        self.soltar_alvos();
    }

    /// Solta o que depende do tamanho do quadro (alvos, acumulador) e do que vai ser desenhado.
    fn soltar_alvos(&mut self) {
        self.alvos = None;
        self.acc = None;
        self.chave = None;
        self.composicao_pronta = None;
        self.zerar_a_medida();
    }

    /// Os três pipelines (o compute, o G-buffer e a composição) estão prontos e foram aceitos.
    fn pipelines_prontos(&self) -> bool {
        matches!(self.caminho, Some(Ok(_)))
            && self.pipeline_gbuffer.is_some()
            && self.pipeline_gbuffer_instanciado.is_some()
            && self.compor.is_some()
    }

    fn reconstrutor(&mut self) -> &ReconstrutorDaBvh {
        self.reconstrutor.get_or_insert_with(Default::default)
    }

    /// Bytes de GPU da luz indireta (BVH, fontes, acumulador, caches e G-buffer).
    pub fn bytes(&self) -> u64 {
        let alvos = self.alvos.as_ref().map_or(0, |a| {
            u64::from(a.largura) * u64::from(a.altura) * BYTES_POR_PIXEL_DOS_ALVOS
        });
        self.bvh.as_ref().map_or(0, |b| b.bytes)
            + self.fontes.as_ref().map_or(0, FontesNaGpu::bytes)
            + self.acc.as_ref().map_or(0, AcumuladorGpu::bytes)
            + alvos
    }

    /// Amostras já somadas.
    pub fn amostras(&self) -> u32 {
        self.acc.as_ref().map_or(0, |a| a.amostras)
    }

    /// A imagem composta que os alvos guardam serve a este quadro? Sim se nada que entra nela mudou
    /// desde a última composição: a mesma chave do quadro (câmera,
    /// luzes, cena, tamanho, opções, e nela a exposição), as mesmas amostras **completas** (uma faixa
    /// que não fecha amostra não muda a composição) e o mesmo peso da mistura com a fase A.
    pub(super) fn a_composicao_serve(&self) -> bool {
        let (Some(p), Some(chave)) = (self.composicao_pronta, self.chave) else {
            return false;
        };
        let amostras = self.amostras();
        let peso = peso_da_mistura(amostras, self.ms_da_mistura());
        p.chave == chave && p.amostras == amostras && p.peso.to_bits() == peso.to_bits()
    }

    /// O quadro não pôde seguir o reinício (a luz indireta não valeu neste quadro): o que as
    /// etapas feitas deixaram nos alvos (a profundidade, em especial) pode ter sido sobrescrito pela
    /// fase A. O próximo quadro recomeça do zero.
    pub(super) fn abandonar_o_reinicio_em_curso(&mut self) {
        if self.etapas_feitas < EtapaDoReinicio::TODAS.len() {
            self.chave = None;
        }
    }

    /// Esquece a composição guardada: o quadro não compôs (a câmera em movimento, a opção
    /// desligada...) e o HDR dos alvos já não é a imagem composta.
    pub(super) fn esquecer_a_composicao(&mut self) {
        self.composicao_pronta = None;
    }
}

/// As três redesenhos da cena que o reinício pede, na ordem em que acontecem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::realista) enum EtapaDoReinicio {
    /// A fase A com o ambiente, antes do vidro; refaz também as sombras e o GTAO.
    CacheA,
    /// A fase A sem os dois termos de ambiente.
    CacheB,
    /// Normal, rugosidade, albedo e metálico do que a fase A desenhou.
    GBuffer,
}

impl EtapaDoReinicio {
    /// As etapas do reinício, em ordem.
    pub(in crate::realista) const TODAS: [EtapaDoReinicio; 3] = [
        EtapaDoReinicio::CacheA,
        EtapaDoReinicio::CacheB,
        EtapaDoReinicio::GBuffer,
    ];
}

/// O que o desenho do quadro faz com a luz indireta.
pub(in crate::realista) struct PlanoIndireta {
    /// A etapa do reinício que este quadro faz (B3 desempenho 2, P7): o reinício redesenha a cena
    /// três vezes (cache A, cache B, G-buffer) e, num quadro só, a parede passava de 2 s em
    /// software; cada quadro faz uma etapa, e o quadro que a faz não soma amostras. `None` = quadro
    /// de acumulação comum.
    pub etapa: Option<EtapaDoReinicio>,
    /// O lote do quadro: passadas inteiras, ou **faixas** quando uma passada não cabe no orçamento
    /// (ver `faixas_por_passada`).
    pub passadas: u32,
    /// As linhas de amostra que o quadro soma (`passadas` × linhas de cada unidade, sem passar do
    /// que falta até o teto).
    pub linhas: u32,
}

/// A cena que vai para a BVH da luz indireta: a mesma superfície que o desenho monta. Com objeto a demolir (o
/// afastamento de 2 mm do desenho, BLOQ-1 da revisão do PR 3), é a cópia de `montagem::cena_do_desenho`; sem
/// afastamento, a própria cena. Assim a luz indireta não sombreia a face que o desenho pôs à frente.
fn cena_para_a_bvh(cena: &Arc<CenaVista>) -> Arc<CenaVista> {
    match crate::montagem::cena_do_desenho(cena) {
        Some(copia) => Arc::new(copia),
        None => Arc::clone(cena),
    }
}

/// Os rebatimentos do caminho de luz **na vista** (P2): `rebatimentos_da_previa` (hoje 3, igual à
/// referência), limitado de 1 a 8.
fn rebatimentos_da_vista(o: &OpcoesRealista) -> u32 {
    o.rebatimentos_da_previa.clamp(1, 8)
}

/// A chave do quadro: tudo o que, ao mudar, reinicia a acumulação.
fn chave_do_quadro(
    g0: &GlobaisRealista,
    c: &ContextoRealista<'_>,
    versao_da_cena: u64,
    maximo: u32,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytemuck::bytes_of(g0).hash(&mut h);
    versao_da_cena.hash(&mut h);
    (c.largura, c.altura, maximo).hash(&mut h);
    // As luzes não estão nos globais (vão por textura).
    format!("{:?}", c.opcoes.luzes).hash(&mut h);
    c.opcoes.luz_indireta.hash(&mut h);
    // O que muda o acumulado: a resolução e os rebatimentos (B3 desempenho 2).
    c.opcoes.resolucao_da_indireta.hash(&mut h);
    rebatimentos_da_vista(c.opcoes).hash(&mut h);
    h.finish()
}

impl RenderRealista {
    /// A câmera parou (`true`) ou está se movendo. A luz indireta só acumula parada.
    pub fn definir_camera_parada(&mut self, parada: bool) {
        self.indireta.camera_parada = parada;
    }

    /// Os níveis de detalhe que a BVH usa se a malha completa não couber na placa.
    pub fn definir_niveis_da_bvh(&mut self, niveis: Arc<NiveisDaCena>) {
        self.indireta.niveis = Some(niveis);
    }

    /// O estado da luz indireta no último quadro.
    pub fn estado_da_indireta(&self) -> &EstadoDaIndireta {
        &self.indireta.estado
    }

    /// A interface deve pedir outro quadro (a BVH está saindo ou a acumulação continua).
    pub fn pede_novo_quadro(&self) -> bool {
        self.indireta.estado.pede_novo_quadro()
    }

    /// Amostras por pixel acumuladas.
    pub fn amostras_indiretas(&self) -> u32 {
        self.indireta.amostras()
    }

    /// O custo de **uma** passada, em ms, que a vista tem em mãos: o da consulta de tempo da GPU
    /// quando o dispositivo a tem; senão a latência do callback (um limite superior). `None` sem
    /// medida.
    pub fn ultima_duracao_da_indireta_ms(&self) -> Option<f64> {
        match self.indireta.caminho.as_ref() {
            Some(Ok(c)) => c
                .ms_por_passada_da_gpu()
                .or_else(|| Some(c.ultima_duracao_ms())),
            _ => None,
        }
    }

    /// O que a acumulação mostra: de onde veio a medida (timestamp, parede ou callback), os ms por
    /// passada, as passadas do último quadro e as amostras por segundo.
    pub fn diagnostico_da_indireta(&self) -> DiagnosticoDaIndireta {
        self.indireta.diagnostico
    }

    /// O dispositivo foi aberto com a consulta de tempo da GPU e a vista a está usando.
    pub fn mede_a_indireta_por_timestamp(&self) -> bool {
        matches!(self.indireta.caminho.as_ref(), Some(Ok(c)) if c.mede_por_timestamp())
    }

    /// Só os testes: atraso artificial da thread de compilação dos pipelines.
    #[cfg(feature = "exemplos")]
    pub fn definir_atraso_da_compilacao_da_indireta(&mut self, ms: u64) {
        self.indireta.atraso_da_compilacao_ms = ms;
    }

    /// Só os testes: atraso artificial do envio da BVH à placa (thread própria).
    #[cfg(feature = "exemplos")]
    pub fn definir_atraso_do_envio_da_bvh_da_indireta(&mut self, ms: u64) {
        self.indireta.atraso_do_envio_da_bvh_ms = ms;
    }

    /// Só os testes: força as faixas por passada (`Some(1)` = passadas inteiras; `None` volta ao
    /// automático). Vale para a próxima amostra.
    #[cfg(feature = "exemplos")]
    pub fn forcar_as_faixas_da_indireta(&mut self, faixas: Option<u32>) {
        self.indireta.faixas_forcadas = faixas;
    }

    /// Só os testes: quantos envios da BVH a thread chegou a fazer (o cancelado a tempo não conta).
    #[cfg(feature = "exemplos")]
    pub fn envios_da_bvh_feitos_da_indireta(&self) -> u32 {
        self.indireta
            .envios_da_bvh_feitos
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Só os testes: a thread do envio da BVH à placa dá pânico (vale para o envio que ainda não
    /// começou).
    #[cfg(feature = "exemplos")]
    pub fn provocar_panico_no_envio_da_bvh_da_indireta(&mut self, provocar: bool) {
        self.indireta.panico_no_envio_da_bvh = provocar;
    }

    /// Só os testes: fixa o tempo de parede entre quadros e a duração do callback (ms) que a política
    /// do lote e das faixas lê (`None` volta ao relógio).
    #[cfg(feature = "exemplos")]
    pub fn fixar_as_medidas_de_parede_da_indireta(&mut self, medidas_ms: Option<(f64, f64)>) {
        self.indireta.medidas_fixas_ms = medidas_ms;
    }

    /// Quanto a thread dos pipelines levou (ms), quando já terminou.
    pub fn tempo_da_compilacao_da_indireta_ms(&self) -> Option<f64> {
        self.indireta.tempo_da_compilacao_ms
    }

    /// Os pipelines da luz indireta (compute, G-buffer e composição) estão prontos.
    pub fn pipelines_da_indireta_prontos(&self) -> bool {
        self.indireta.pipelines_prontos()
    }

    /// Só os testes: o custo fixo do quadro (ms) que a política de faixas aprendeu (parede menos o
    /// compute), se já aprendeu.
    #[cfg(feature = "exemplos")]
    pub fn custo_fixo_da_indireta_ms(&self) -> Option<f64> {
        self.indireta.custo_fixo_ms
    }

    /// Faixas por passada da acumulação (1 = passadas inteiras).
    pub fn faixas_da_indireta_por_passada(&self) -> u32 {
        self.indireta.faixas.max(1)
    }

    /// Fixa os milissegundos desde que a câmera parou que a mistura com a fase A usa (`None` volta
    /// ao relógio). Só para os testes: o tempo de verdade depende da velocidade da máquina.
    #[cfg(feature = "exemplos")]
    pub fn fixar_o_tempo_da_mistura_da_indireta(&mut self, ms: Option<f64>) {
        self.indireta.ms_da_mistura_fixos = ms;
    }

    /// Só para os testes: o próximo comando de passadas é recusado pela placa por causa da consulta
    /// de tempo (a vista tem de seguir sem ela, sem pânico).
    #[cfg(feature = "exemplos")]
    pub fn provocar_recusa_do_timestamp_da_indireta(&self) {
        if let Some(Ok(c)) = self.indireta.caminho.as_ref() {
            c.provocar_recusa_do_timestamp();
        }
    }

    /// Liga e desliga o uso da consulta de tempo (para a bancada comparar as duas políticas e para
    /// os testes: desligada, a vista se comporta como numa placa sem `TIMESTAMP_QUERY`). Atrás da
    /// feature `exemplos`.
    #[cfg(feature = "exemplos")]
    pub fn definir_timestamp_da_indireta(&mut self, usar: bool) {
        if self.indireta.usar_timestamp != usar {
            // O custo e o custo fixo aprendidos com a outra política não valem para esta.
            self.indireta.custo_conhecido = None;
            self.indireta.custo_fixo_ms = None;
        }
        self.indireta.usar_timestamp = usar;
        if let Some(Ok(c)) = self.indireta.caminho.as_ref() {
            c.definir_uso_do_timestamp(usar);
        }
    }

    /// O que a composição da luz indireta leu (os caches A e B, o G-buffer) e o que escreveu (o
    /// HDR antes da curva de tom), com os parâmetros que usou. Para os testes e a bancada:
    /// bloqueia até a GPU terminar. `None` sem composição no último quadro ou com o HDR em 8 bits.
    pub fn ler_composicao_da_indireta(&self) -> Option<ComposicaoLida> {
        if self.formato_hdr != FORMATO_HDR {
            return None;
        }
        let r = &self.indireta;
        let (alvos, a, ultima) = (
            r.alvos.as_ref()?,
            self.alvos.as_ref()?,
            r.ultima_composicao?,
        );
        if (alvos.largura, alvos.altura) != (a.largura, a.altura) {
            return None;
        }
        let ler = |t: &wgpu::Texture| -> Option<Vec<[f32; 4]>> {
            let bytes = crate::leitura::ler_regiao(
                &self.device,
                &self.queue,
                t,
                8,
                0,
                0,
                alvos.largura,
                alvos.altura,
            )
            .ok()?;
            Some(
                bytes
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|p| {
                        std::array::from_fn(|i| {
                            meia_para_f32(u16::from_le_bytes([p[2 * i], p[2 * i + 1]]))
                        })
                    })
                    .collect(),
            )
        };
        // A normal geométrica: `Rg16Float` em octaedro, 4 bytes por texel.
        let geometrica = {
            let bytes = crate::leitura::ler_regiao(
                &self.device,
                &self.queue,
                &alvos.gb_c,
                4,
                0,
                0,
                alvos.largura,
                alvos.altura,
            )
            .ok()?;
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    let x = meia_para_f32(u16::from_le_bytes([p[0], p[1]]));
                    let y = meia_para_f32(u16::from_le_bytes([p[2], p[3]]));
                    let mut v = [x, y, 1.0 - x.abs() - y.abs()];
                    if v[2] < 0.0 {
                        let (sx, sy) = (
                            if v[0] >= 0.0 { 1.0 } else { -1.0 },
                            if v[1] >= 0.0 { 1.0 } else { -1.0 },
                        );
                        v = [(1.0 - v[1].abs()) * sx, (1.0 - v[0].abs()) * sy, v[2]];
                    }
                    let c = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
                    [v[0] / c, v[1] / c, v[2] / c, 0.0]
                })
                .collect::<Vec<[f32; 4]>>()
        };
        Some(ComposicaoLida {
            largura: alvos.largura,
            altura: alvos.altura,
            amostras: ultima.amostras,
            peso: ultima.peso,
            ms_da_mistura: ultima.ms_da_mistura,
            exposicao: ultima.exposicao,
            cache_a: ler(&alvos.cache_a)?,
            cache_b: ler(&alvos.cache_b)?,
            normal_rugosidade: ler(&alvos.gb_a)?,
            base_metalico: ler(&alvos.gb_b)?,
            normal_geometrica: geometrica,
            hdr: ler(&a.hdr)?,
        })
    }

    /// A soma que o acumulador da luz indireta tem agora (bloqueia até a GPU terminar). Para os
    /// testes e a bancada.
    pub fn ler_acumulador_indireta(
        &self,
    ) -> Option<crate::realista::indireta::gpu::LeituraDoAcumulador> {
        self.indireta
            .acc
            .as_ref()?
            .ler(&self.device, &self.queue)
            .ok()
    }

    /// Define os `ObjetoVista::id` que devem ficar de fora da BVH nesta sessão de render
    /// (fusível do render, sem alterar o projeto). Se mudou, reconstrói a BVH e recomeça a acumulação.
    pub fn definir_objetos_excluidos_indireta(&mut self, excluidos: BTreeSet<u32>) {
        if *self.indireta.objetos_excluidos == excluidos {
            return;
        }
        self.indireta.objetos_excluidos = Arc::new(excluidos);
        self.indireta.versao_excluidos = self.indireta.versao_excluidos.wrapping_add(1);
        self.indireta.versao_da_cena = self.indireta.versao_da_cena.wrapping_add(1);
        self.indireta.chave = None;
        self.indireta.leituras_fusivel.clear();
    }

    /// Os `ObjetoVista::id` atualmente excluídos da BVH pelo fusível do render.
    pub fn objetos_excluidos_indireta(&self) -> &BTreeSet<u32> {
        &self.indireta.objetos_excluidos
    }

    /// Retira as leituras assíncronas dos contadores por objeto que já ficaram prontas.
    pub fn coletar_leituras_fusivel_indireta(&mut self) -> Vec<LeituraContadoresObjeto> {
        if let Some(acc) = self.indireta.acc.as_mut()
            && let Some(leitura) = acc.coletar_leitura_assincrona()
        {
            self.indireta.leituras_fusivel.push(leitura);
        }
        std::mem::take(&mut self.indireta.leituras_fusivel)
    }

    /// Total de amostras inválidas conhecido na última leitura assíncrona (soma do vetor por objeto).
    pub fn total_invalidas_indireta(&self) -> u32 {
        self.indireta
            .acc
            .as_ref()
            .map_or(0, AcumuladorGpu::total_invalidas)
    }

    /// Quantas vezes a vista refez a composição da luz indireta (compor, vidro e tom). Um quadro
    /// parado que não ganha amostra completa nova reaproveita a imagem e não conta (P3). Para os
    /// testes e a bancada.
    #[cfg(feature = "exemplos")]
    pub fn composicoes_da_indireta(&self) -> u64 {
        self.indireta.composicoes
    }

    pub(super) fn bytes_da_indireta(&self) -> u64 {
        self.indireta.bytes()
    }

    fn avisar_uma_vez(&mut self, r: &mut RecursosIndireta, motivo: &str) {
        if r.aviso_dado.as_deref() != Some(motivo) {
            r.aviso_dado = Some(motivo.to_string());
            self.avisos
                .push(format!("A luz indireta não está disponível: {motivo}."));
        }
    }

    /// Cuida da BVH da cena: pede, recebe, sobe para a GPU, refaz com níveis se não couber.
    fn tratar_bvh(&mut self, r: &mut RecursosIndireta) {
        let Some(cena) = self.cena_atual.clone() else {
            return;
        };
        // A identidade da cena é o `Arc`, não o endereço (ver `RecursosIndireta::cena_da_bvh`).
        let mesma_cena = r
            .cena_da_bvh
            .as_ref()
            .is_some_and(|guardada| Arc::ptr_eq(guardada, &cena))
            && r.versao_excluidos_da_bvh == r.versao_excluidos;
        if !mesma_cena {
            r.cena_da_bvh = Some(cena.clone());
            r.versao_excluidos_da_bvh = r.versao_excluidos;
            r.versao_da_cena += 1;
            r.com_niveis = false;
            r.bvh = None;
            // O envio da cena velha não vale mais (o receptor largado faz a thread soltar os buffers).
            r.envio_da_bvh = None;
            r.chave = None;
            r.fase = FaseDaBvh::Montando;
            let excluidos = Arc::clone(&r.objetos_excluidos);
            r.reconstrutor().pedir_com_excluidos(
                cena_para_a_bvh(&cena),
                None,
                OpcoesBvh::default(),
                excluidos,
            );
            return;
        }
        if r.fase != FaseDaBvh::Montando {
            return;
        }
        // Um envio em curso: só espia. O quadro não espera a placa receber a BVH.
        if let Some(envio) = r.envio_da_bvh.as_ref() {
            match envio.receptor.try_recv() {
                Ok(resultado) => {
                    r.envio_da_bvh = None;
                    self.receber_o_envio_da_bvh(r, cena, resultado);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    r.envio_da_bvh = None;
                    r.fase =
                        FaseDaBvh::Indisponivel("erro no envio da cena à placa de vídeo".into());
                }
            }
            return;
        }
        let ocupado = r.reconstrutor().ocupado();
        if let Some(bvh) = r.reconstrutor().receber() {
            let (envio, receptor) = mpsc::channel();
            let interessa = Arc::new(());
            let ainda_interessa = Arc::downgrade(&interessa);
            #[cfg(feature = "exemplos")]
            let feitos = Arc::clone(&r.envios_da_bvh_feitos);
            let device = self.device.clone();
            let limites = LimitesDeEnvio::do_dispositivo(&device);
            #[cfg(feature = "exemplos")]
            let atraso = r.atraso_do_envio_da_bvh_ms;
            #[cfg(feature = "exemplos")]
            let panico = r.panico_no_envio_da_bvh;
            let tarefa = move || {
                #[cfg(feature = "exemplos")]
                if atraso > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(atraso));
                }
                #[cfg(feature = "exemplos")]
                if panico {
                    panic!("pânico provocado no envio da BVH (só nos testes)");
                }
                // A cena trocou (ou a opção foi desligada) enquanto esta thread esperava: não sobe.
                if ainda_interessa.upgrade().is_none() {
                    return;
                }
                #[cfg(feature = "exemplos")]
                feitos.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                // Os escopos de erro do wgpu são por thread: `enviar` abre os seus aqui dentro.
                let _ = envio.send(BvhNaGpu::enviar(&device, &bvh, limites));
            };
            match criar_thread_de_fundo("envio-da-bvh-da-luz-indireta", tarefa) {
                Ok(()) => {
                    r.envio_da_bvh = Some(EnvioDaBvh {
                        receptor,
                        _interessa: interessa,
                    });
                }
                Err(e) => {
                    r.fase = FaseDaBvh::Indisponivel(format!(
                        "erro no envio da cena à placa de vídeo ({e})"
                    ));
                }
            }
        } else if let Some(falha) = r.reconstrutor().falha() {
            r.fase = FaseDaBvh::Indisponivel(falha.to_string());
        } else if !ocupado {
            r.fase = FaseDaBvh::Indisponivel("não foi possível preparar a cena".into());
        }
    }

    /// O envio da BVH terminou: pronta, ou (se não coube) refaz com os níveis, ou desiste.
    fn receber_o_envio_da_bvh(
        &mut self,
        r: &mut RecursosIndireta,
        cena: Arc<CenaVista>,
        resultado: Result<BvhNaGpu, ErroDeEnvio>,
    ) {
        match resultado {
            Ok(g) => {
                r.bvh = Some(g);
                r.fase = FaseDaBvh::Pronta;
                r.chave = None;
            }
            Err(e) if e.pede_uma_bvh_menor() => {
                match se_nao_couber(r.niveis.is_some(), r.com_niveis) {
                    SeNaoCouber::RefazerComNiveis => {
                        r.com_niveis = true;
                        let niveis = r.niveis.clone();
                        let excluidos = Arc::clone(&r.objetos_excluidos);
                        r.reconstrutor().pedir_com_excluidos(
                            cena_para_a_bvh(&cena),
                            niveis,
                            OpcoesBvh::default(),
                            excluidos,
                        );
                    }
                    SeNaoCouber::Desistir => {
                        r.fase = FaseDaBvh::Indisponivel(match e {
                            ErroDeEnvio::NaoCabe { .. } => {
                                format!("a cena não cabe na memória da placa ({e})")
                            }
                            // A falta de memória e a árvore funda demais já dizem o motivo inteiro.
                            _ => e.to_string(),
                        });
                    }
                }
            }
            Err(e) => r.fase = FaseDaBvh::Indisponivel(e.to_string()),
        }
    }

    /// Marca a falta de espaço **deste tamanho** de quadro (não da BVH): solta os alvos e o
    /// acumulador, que não servem, e guarda o motivo para o tamanho. Voltar a um tamanho que cabe
    /// (ou trocar de tamanho) tenta de novo.
    fn sem_espaco_neste_tamanho(
        &mut self,
        r: &mut RecursosIndireta,
        tamanho: (u32, u32),
        motivo: String,
    ) -> Option<PlanoIndireta> {
        r.soltar_alvos();
        r.estado = EstadoDaIndireta::Indisponivel(motivo.clone());
        self.avisar_uma_vez(r, &motivo);
        r.sem_espaco = Some((tamanho, motivo));
        None
    }

    /// Falha do dispositivo (o driver recusou um pipeline): vale para tudo, até a opção ser
    /// desligada e ligada. Solta o que já ocupava a placa.
    fn falha_do_dispositivo(
        &mut self,
        r: &mut RecursosIndireta,
        motivo: String,
    ) -> Option<PlanoIndireta> {
        r.soltar_a_cena();
        r.estado = EstadoDaIndireta::Indisponivel(motivo.clone());
        self.avisar_uma_vez(r, &motivo);
        r.falha_permanente = Some(motivo);
        None
    }

    /// Decide o que o quadro faz com a luz indireta e prepara os recursos (BVH, fontes, alvos,
    /// acumulador). `None` = quadro da fase A.
    ///
    /// A ordem importa (ver o [módulo](self)): prepara, calcula a chave, **reinicia**, e só então
    /// decide com as amostras do acumulador que vale para este quadro.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn planejar_indireta(
        &mut self,
        r: &mut RecursosIndireta,
        c: &ContextoRealista<'_>,
        q: &QualidadeRealista,
        compativel: bool,
        n_amostras: u32,
        g0: &GlobaisRealista,
    ) -> Option<PlanoIndireta> {
        let so_vista = n_amostras == 1 && c.janela.is_none() && !q.imagem_final && !c.exportando;
        if !c.opcoes.luz_indireta || !so_vista {
            if r.estado != EstadoDaIndireta::Desligada || r.bvh.is_some() {
                r.liberar();
            }
            return None;
        }
        let maximo = c
            .opcoes
            .amostras_indireta_maximas
            .clamp(1, super::super::opcoes::AMOSTRAS_INDIRETA_MAXIMAS);
        r.maximo = maximo;
        // Sem compute, no modo de compatibilidade ou com o dispositivo tendo recusado o compute: a
        // luz indireta não roda e nada da cena fica guardado (nem a BVH, nem o `Arc` da cena).
        let recusa = r.recusa_do_dispositivo();
        let nao_roda = !self.capacidades.compute || compativel || recusa.is_some();
        if !nao_roda {
            self.tratar_bvh(r);
            // Aquece os pipelines assim que a luz indireta vale, ainda com a câmera em movimento: a
            // compilação (thread à parte) acaba enquanto a pessoa olha a cena, não na primeira
            // parada. O quadro só olha, sem esperar.
            if let Some(m) = self.avancar_pipelines(r) {
                return self.falha_do_dispositivo(r, m);
            }
            if let Some(Err(m)) = &r.caminho {
                let m = m.clone();
                return self.falha_do_dispositivo(r, m);
            }
        }
        let mut entrada = EntradaDaDecisao {
            luz_indireta: true,
            compute: self.capacidades.compute,
            compativel,
            so_vista,
            camera_parada: r.camera_parada,
            bvh: match &recusa {
                Some(m) => FaseDaBvh::Indisponivel(m.clone()),
                None => r.fase.clone(),
            },
            pipelines_prontos: r.pipelines_prontos(),
            // Nada acumulado ainda: só interessa se a opção vale agora. As amostras de verdade
            // entram na segunda decisão, depois do reinício.
            amostras: 0,
            maximo,
            mistura_completa: false,
        };
        r.estado = decidir(&entrada);
        if let EstadoDaIndireta::Indisponivel(m) = &r.estado.clone() {
            if nao_roda {
                r.soltar_a_cena();
            }
            self.avisar_uma_vez(r, m);
            return None;
        }
        if !matches!(r.estado, EstadoDaIndireta::Acumulando { .. }) {
            return None;
        }

        // Alvos e acumulador no tamanho do quadro.
        let tamanho = (c.largura, c.altura);
        if let Some((t, m)) = &r.sem_espaco {
            if *t == tamanho {
                r.estado = EstadoDaIndireta::Indisponivel(m.clone());
                return None;
            }
            r.sem_espaco = None;
            r.aviso_dado = None;
        }
        if r.alvos
            .as_ref()
            .is_none_or(|a| (a.largura, a.altura) != tamanho)
        {
            r.soltar_alvos();
        }
        // O acumulador: um pixel por pixel do quadro (`Cheia`) ou por bloco 2 x 2 (`Meia`). Trocar a
        // resolução entre quadros o refaz (a chave também muda e zera a acumulação).
        let resolucao = c.opcoes.resolucao_da_indireta;
        let (aw, ah) = resolucao.tamanho_do_acumulador(c.largura, c.altura);
        if r.acc
            .as_ref()
            .is_some_and(|a| (a.largura, a.altura) != (aw, ah))
        {
            r.acc = None;
            r.chave = None;
        }
        r.resolucao = resolucao;
        if r.alvos.is_none() {
            let limites = LimitesDeEnvio::do_dispositivo(&self.device);
            if AcumuladorGpu::bytes_de(aw, ah) > limites.maximo_por_binding() {
                let e = ErroDeEnvio::NaoCabe {
                    necessario: AcumuladorGpu::bytes_de(aw, ah),
                    limite: limites.maximo_por_binding(),
                };
                return self.sem_espaco_neste_tamanho(
                    r,
                    tamanho,
                    format!("o acumulador não cabe na placa ({e})"),
                );
            }
            match self.criar_alvos_da_indireta(c.largura, c.altura) {
                Ok(a) => r.alvos = Some(a),
                Err(m) => {
                    return self.sem_espaco_neste_tamanho(
                        r,
                        tamanho,
                        format!("os alvos da luz indireta não couberam ({m})"),
                    );
                }
            }
        }
        if let Some(acc) = r.acc.as_mut()
            && let Some(leitura) = acc.coletar_leitura_assincrona()
        {
            r.leituras_fusivel.push(leitura);
        }
        if r.acc.is_none() {
            let limites = LimitesDeEnvio::do_dispositivo(&self.device);
            let maior_id = r.bvh.as_ref().map_or(0, |b| b.maior_id_objeto);
            match AcumuladorGpu::novo_com_objetos(&self.device, aw, ah, maior_id, limites) {
                Ok(a) => {
                    r.acc = Some(a);
                    r.sem_memoria_para_faixas = false;
                }
                Err(e) => {
                    return self.sem_espaco_neste_tamanho(
                        r,
                        tamanho,
                        format!("o acumulador não cabe na placa ({e})"),
                    );
                }
            }
            r.chave = None;
        }

        // A chave do quadro e o reinício, ANTES de decidir.
        let agora = Instant::now();
        r.instante_do_quadro = Some(agora);
        let chave = chave_do_quadro(g0, c, r.versao_da_cena, maximo);
        let reiniciar = r.chave != Some(chave);
        if reiniciar {
            r.etapas_feitas = 0;
            r.ja_somou_depois_do_reinicio = false;
            // Mais luzes válidas que a tabela da fase A (e a da GPU) guardam: só as mais intensas
            // contam, na fase A e na luz indireta. Conta as que entram na tabela (as inválidas
            // saem antes, em `preparar_com_limiar`). Avisa uma vez por quantidade.
            let n_luzes = c.opcoes.luzes.iter().filter(|l| l.e_valida()).count();
            if n_luzes > crate::realista::luzes::MAX_LUZES
                && r.aviso_de_luzes != Some(n_luzes as u32)
            {
                r.aviso_de_luzes = Some(n_luzes as u32);
                self.avisos.push(format!(
                    "A cena tem {n_luzes} luzes; só as {} mais intensas iluminam.",
                    crate::realista::luzes::MAX_LUZES
                ));
            }
            let origem = r.bvh.as_ref().map_or(c.origem, |b| b.origem);
            let fontes = FontesDeLuz::de_opcoes(c.opcoes, origem, LARGURA_DO_CEU);
            match FontesNaGpu::enviar(&self.device, &fontes) {
                Ok(f) => {
                    // `preparar_com_limiar` já corta em `MAX_LUZES`, que não passa do que a GPU
                    // guarda (ver a asserção no topo do módulo): nada é cortado aqui.
                    debug_assert_eq!(f.luzes_cortadas, 0);
                    r.fontes = Some(f);
                }
                Err(e) => {
                    let m = format!("as fontes de luz não couberam na placa ({e})");
                    r.estado = EstadoDaIndireta::Indisponivel(m.clone());
                    self.avisar_uma_vez(r, &m);
                    return None;
                }
            }
            if let Some(acc) = r.acc.as_mut() {
                acc.zerar(&self.device, &self.queue);
            }
            // R10: as leituras já prontas e ainda na fila são da conta de antes (outra cena ou outra
            // chave): não podem virar a base da janela do fusível.
            r.leituras_fusivel.clear();
            r.chave = Some(chave);
            r.lotes_recentes = HistoricoDeLotes::default();
            r.estado_do_lote = EstadoDoLote::default();
            // A mistura com a fase A (M2) conta o tempo daqui; o quadro que reinicia desenha a fase
            // A três vezes e o intervalo até o seguinte não diz nada do custo das passadas.
            r.inicio_da_acumulacao = Some(agora);
            r.inicio_do_quadro_anterior = None;
            r.taxa = None;
        }
        // Cada quadro do reinício faz uma etapa e não soma amostras (P7): ver `EtapaDoReinicio`.
        let etapa = EtapaDoReinicio::TODAS.get(r.etapas_feitas).copied();
        if etapa.is_some() {
            r.etapas_feitas += 1;
        }
        let em_reinicio = etapa.is_some();
        // O intervalo entre este quadro e o anterior que acumulou (com o lote anterior no meio).
        let ms_desde_o_anterior = r
            .inicio_do_quadro_anterior
            .map(|i| agora.saturating_duration_since(i).as_secs_f64() * 1000.0);
        r.inicio_do_quadro_anterior = (!em_reinicio).then_some(agora);
        #[cfg(feature = "exemplos")]
        let ms_desde_o_anterior = match (r.medidas_fixas_ms, ms_desde_o_anterior) {
            (Some((parede, _)), Some(_)) => Some(parede),
            _ => ms_desde_o_anterior,
        };
        // Só agora o acumulador tem as amostras que valem para este quadro.
        entrada.amostras = r.amostras();
        entrada.mistura_completa = r.mistura_completa();
        r.estado = decidir(&entrada);
        let amostras = r.amostras();
        let usar_timestamp = r.usar_timestamp;
        // As faixas e o orçamento contam em linhas e pixels do **acumulador** (os da meia, se for o caso).
        let altura = ah;
        let pixels = u64::from(aw) * u64::from(ah);
        let linhas_feitas = r.acc.as_ref().map_or(0, |a| a.linhas_feitas);
        // As medidas, em **passadas inteiras** (o custo de uma passada).
        let (medidas, gpu_exato) = match r.caminho.as_ref() {
            Some(Ok(cam)) => {
                cam.definir_uso_do_timestamp(usar_timestamp);
                let gpu = cam.ms_por_passada_da_gpu();
                let callback = cam.ultima_duracao_ms();
                #[cfg(feature = "exemplos")]
                let callback = r.medidas_fixas_ms.map_or(callback, |m| m.1);
                (
                    montar_medidas(em_reinicio, gpu, callback, ms_desde_o_anterior),
                    gpu,
                )
            }
            _ => (MedidasDoQuadro::default(), None),
        };
        let parede = medidas.parede_ms;

        // Em quantas faixas dividir a passada (B3). Só no limite entre duas amostras (com uma em
        // curso as linhas já feitas valem para as faixas de hoje). O custo vai sempre em **passada
        // inteira**, mesmo medido em faixas:
        // - com timestamp ele é exato (o medidor já normaliza pelas linhas) e decide sempre;
        // - sem ele, o limite superior da parede (`parede × faixas ÷ lote que a parede mostra`) e o do
        //   callback valem para ligar a divisão **e para desligá-la** quando provam que a passada
        //   cabe (I1 do PR 51: sem isto, a 1080p as faixas ligavam no primeiro quadro e nunca mais
        //   voltavam). A histerese (entra acima de 30 ms, volta abaixo de 24 ms) está em
        //   `faixas_por_passada`.
        let faixas_antes = r.faixas.max(1);
        let f_antes = f64::from(faixas_antes);
        let na_parede_antes = r.lotes_recentes.na_parede();
        if let Some(ms) = gpu_exato {
            r.custo_conhecido = Some((ms, true));
            // O custo fixo: a parede menos o compute do lote que ela mostra (`na_parede_antes`
            // faixas de `ms / faixas` cada).
            if let Some(w) = parede
                && let Some(fixo) =
                    custo_fixo_do_quadro(w, f64::from(na_parede_antes) * ms / f_antes)
            {
                r.custo_fixo_ms = Some(suavizar(r.custo_fixo_ms, fixo));
            }
        } else if reiniciar {
            // A medida sem timestamp é da cena de antes (outro ponto de vista pode custar muito
            // mais): esquece, e o primeiro quadro sai pelo tamanho (`faixas_sem_medida`).
            if matches!(r.custo_conhecido, Some((_, false))) {
                r.custo_conhecido = None;
            }
        } else {
            let por_faixa_antes = MedidasDoQuadro {
                gpu_ms_por_passada: None,
                callback_ms_por_passada: medidas.callback_ms_por_passada.map(|v| v / f_antes),
                parede_ms: medidas.parede_ms,
            };
            if let Some(ub) = DiagnosticoDaIndireta::custo_mostrado(
                &por_faixa_antes,
                OrigemDaMedida::Parede,
                na_parede_antes,
            ) {
                r.custo_conhecido = Some((ub * f_antes, false));
            }
        }
        let fixo = r.custo_fixo_ms.unwrap_or(0.0);
        let faixas_pedidas = if linhas_feitas > 0 {
            faixas_antes
        } else {
            match r.custo_conhecido {
                Some((ms, exato)) => {
                    faixas_por_passada(Some(ms), exato, altura, pixels, faixas_antes, fixo)
                }
                None if faixas_antes > 1 => faixas_antes,
                None => faixas_por_passada(None, false, altura, pixels, 1, 0.0),
            }
        };
        #[cfg(feature = "exemplos")]
        let faixas_pedidas = if linhas_feitas > 0 {
            faixas_pedidas
        } else {
            r.faixas_forcadas.unwrap_or(faixas_pedidas)
        };
        // Sem memória para a amostra em curso, nada de faixas (M4).
        let faixas_pedidas = if r.sem_memoria_para_faixas && linhas_feitas == 0 {
            1
        } else {
            faixas_pedidas
        };
        let plano_f = plano_de_faixas(altura, faixas_pedidas);
        // A unidade do lote mudou: os dois lotes e o teto da parede valem na unidade nova.
        if plano_f.faixas != faixas_antes && !em_reinicio {
            r.lotes_recentes.reescalar(faixas_antes, plano_f.faixas);
            r.estado_do_lote = r.estado_do_lote.reescalar(faixas_antes, plano_f.faixas);
        }
        r.faixas = plano_f.faixas;
        let f = f64::from(plano_f.faixas);
        // As medidas em faixas (uma passada = `faixas` faixas): a política roda igual, na unidade nova.
        let por_faixa = MedidasDoQuadro {
            gpu_ms_por_passada: medidas.gpu_ms_por_passada.map(|v| v / f),
            callback_ms_por_passada: medidas.callback_ms_por_passada.map(|v| v / f),
            parede_ms: medidas.parede_ms,
        };
        let restantes = faixas_restantes(amostras, maximo, linhas_feitas, altura, plano_f.linhas);
        let anterior = r.lotes_recentes.ultimo();
        // A parede de agora mostra o lote de dois quadros atrás (fila do Slint): é por ele que se
        // divide o diagnóstico (N6).
        let na_parede = r.lotes_recentes.na_parede();
        let (passadas, origem) = if restantes == 0 || em_reinicio {
            (0, r.diagnostico.origem)
        } else {
            let l = escolher_lote(&por_faixa, restantes, anterior, r.estado_do_lote);
            r.estado_do_lote = l.estado;
            (l.passadas, l.origem)
        };
        let linhas = linhas_do_quadro(
            passadas,
            plano_f.linhas,
            amostras,
            maximo,
            linhas_feitas,
            altura,
        );
        if linhas > 0 && !r.ja_somou_depois_do_reinicio {
            r.ja_somou_depois_do_reinicio = true;
            r.inicio_do_quadro_anterior = None;
        }
        // As amostras por segundo do lote anterior, no intervalo que ele ocupou.
        if let Some(taxa) =
            parede.and_then(|w| amostras_por_segundo_em_faixas(na_parede, plano_f.faixas, w))
        {
            r.taxa = Some(suavizar(r.taxa, taxa));
        }
        if restantes == 0 || em_reinicio {
            r.taxa = None;
        }
        r.diagnostico = DiagnosticoDaIndireta {
            origem,
            // O custo de uma passada **inteira** (o das faixas vezes quantas são).
            ms_por_passada: DiagnosticoDaIndireta::custo_mostrado(&por_faixa, origem, na_parede)
                .map(|ms| ms * f),
            passadas_no_quadro: passadas,
            amostras_por_segundo: r.taxa,
            parede_ms: parede,
            faixas_por_passada: plano_f.faixas,
        };
        Some(PlanoIndireta {
            etapa,
            passadas,
            linhas,
        })
    }

    fn criar_alvos_da_indireta(&self, largura: u32, altura: u32) -> Result<AlvosIndireta, String> {
        let criar = |nome: &str, formato, extra: wgpu::TextureUsages| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(nome),
                size: wgpu::Extent3d {
                    width: largura,
                    height: altura,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: formato,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | extra,
                view_formats: &[],
            })
        };
        // Até ~124 MiB a 1080p (e mais acima): sem memória, vira "indisponível", não pânico.
        crate::gpu::com_escopos_de_erro(&self.device, || AlvosIndireta {
            largura,
            altura,
            cache_a: criar(
                "indireta cache A",
                self.formato_hdr,
                wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            ),
            cache_b: criar(
                "indireta cache B",
                self.formato_hdr,
                wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            ),
            gb_a: criar(
                "indireta gbuffer a",
                FORMATO_GBUFFER,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            ),
            gb_b: criar(
                "indireta gbuffer b",
                FORMATO_GBUFFER,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            ),
            gb_c: criar(
                "indireta gbuffer c (normal geométrica)",
                FORMATO_GBUFFER_GEOMETRICA,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            ),
        })
    }

    /// Compila os pipelines da luz indireta (o compute, o G-buffer e a composição) **numa thread à
    /// parte** (B3). O FXC do DX12 leva cerca de 8 s e antes isso rodava dentro do quadro: a janela
    /// congelava (e o Windows a marcava "Não está respondendo" depois de 5 s) a cada execução. A
    /// thread só recebe cópias baratas do dispositivo, da fila, do módulo e do layout da fase A
    /// (objetos do wgpu são `Send + Sync`); cada pipeline vai dentro dos escopos de erro **da
    /// própria thread** (os escopos do wgpu são por thread). O quadro só olha o resultado
    /// ([`receber_pipelines`](Self::receber_pipelines)): sem bloquear.
    fn iniciar_compilacao(&self, r: &mut RecursosIndireta) {
        let (envio, receptor) = mpsc::channel();
        let device = self.device.clone();
        let queue = self.queue.clone();
        let shader = self.shader.clone();
        let layout = self.layout_pipeline_cena.clone();
        let formato_hdr = self.formato_hdr;
        #[cfg(feature = "exemplos")]
        let atraso = r.atraso_da_compilacao_ms;
        let tarefa = move || {
            let inicio = Instant::now();
            #[cfg(feature = "exemplos")]
            if atraso > 0 {
                std::thread::sleep(std::time::Duration::from_millis(atraso));
            }
            let caminho = CaminhoGpu::novo(&device, &queue).map_err(|e| e.to_string());
            let gbuffer = crate::gpu::com_escopos_de_erro(&device, || {
                Self::pipeline_do_gbuffer(&device, &shader, &layout)
            });
            let gbuffer_instanciado = crate::gpu::com_escopos_de_erro(&device, || {
                Self::pipeline_do_gbuffer_instanciado(&device, &shader, &layout)
            });
            let compor = crate::gpu::com_escopos_de_erro(&device, || {
                Self::pipeline_de_compor(&device, formato_hdr)
            });
            let _ = envio.send(PipelinesProntos {
                caminho,
                gbuffer,
                gbuffer_instanciado,
                compor,
                ms: inicio.elapsed().as_secs_f64() * 1000.0,
            });
        };
        match criar_thread_de_fundo("pipelines da luz indireta", tarefa) {
            Ok(()) => r.compilando = Some(Compilacao { receptor }),
            Err(e) => {
                r.caminho = Some(Err(format!(
                    "não foi possível criar a thread dos pipelines da luz indireta: {e}"
                )));
            }
        }
    }

    /// Olha, sem bloquear, se a thread dos pipelines terminou; se sim, guarda o que ela devolveu.
    /// Um pipeline do compute recusado vale para o renderizador todo (`caminho` com `Err`); o do
    /// G-buffer e o da composição recusados valem até a opção ser desligada e ligada.
    fn receber_pipelines(&mut self, r: &mut RecursosIndireta) -> Option<String> {
        let c = r.compilando.as_ref()?;
        let p = match c.receptor.try_recv() {
            Ok(p) => p,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                // A thread morreu sem responder (pânico no driver): conta como recusa.
                r.compilando = None;
                r.caminho = Some(Err(
                    "a thread dos pipelines da luz indireta terminou sem resposta".into(),
                ));
                return None;
            }
        };
        r.compilando = None;
        r.tempo_da_compilacao_ms = Some(p.ms);
        r.caminho = Some(p.caminho);
        let mut falha = None;
        match p.gbuffer {
            Ok(g) => r.pipeline_gbuffer = Some(g),
            Err(m) => falha = Some(m),
        }
        match p.gbuffer_instanciado {
            Ok(g) => r.pipeline_gbuffer_instanciado = Some(g),
            Err(m) => falha = falha.or(Some(m)),
        }
        match p.compor {
            Ok(c) => r.compor = Some(c),
            Err(m) => falha = falha.or(Some(m)),
        }
        falha
    }

    /// Cuida dos pipelines: começa a compilá-los (uma vez) e recebe o que a thread já fez. Devolve o
    /// motivo se a placa recusou o G-buffer ou a composição.
    fn avancar_pipelines(&mut self, r: &mut RecursosIndireta) -> Option<String> {
        if r.pipelines_prontos() || r.caminho.as_ref().is_some_and(Result::is_err) {
            return None;
        }
        if r.compilando.is_none() {
            self.iniciar_compilacao(r);
        }
        self.receber_pipelines(r)
    }

    /// O pipeline do G-buffer (sem escopos de erro: quem chama os põe).
    fn pipeline_do_gbuffer(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
    ) -> wgpu::RenderPipeline {
        let atributos_vertice =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32];
        let atributos_aparencia = wgpu::vertex_attr_array![4 => Uint32, 5 => Float32x2];
        let alvo = |formato| {
            Some(wgpu::ColorTargetState {
                format: formato,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("realista gbuffer"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_principal"),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<crate::montagem::Vertice>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &atributos_vertice,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<crate::realista::materiais::DadosVertice>(
                        ) as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &atributos_aparencia,
                    }),
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_gbuffer"),
                compilation_options: Default::default(),
                targets: &[
                    alvo(FORMATO_GBUFFER),
                    alvo(FORMATO_GBUFFER),
                    alvo(FORMATO_GBUFFER_GEOMETRICA),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: FORMATO_PROFUNDIDADE,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    /// O pipeline do G-buffer para decorações instanciadas.
    fn pipeline_do_gbuffer_instanciado(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
    ) -> wgpu::RenderPipeline {
        let atributos_vertice =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32];
        let atributos_aparencia = wgpu::vertex_attr_array![4 => Uint32, 5 => Float32x2];
        let atributos_instancia = crate::gpu::atributos_instancia_sem_id();
        let alvo = |formato| {
            Some(wgpu::ColorTargetState {
                format: formato,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("realista gbuffer instanciado"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_principal_instanciado"),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<crate::montagem::Vertice>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &atributos_vertice,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<crate::realista::materiais::DadosVertice>(
                        ) as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &atributos_aparencia,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<crate::montagem::DadosInstancia>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &atributos_instancia,
                    }),
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_gbuffer"),
                compilation_options: Default::default(),
                targets: &[
                    alvo(FORMATO_GBUFFER),
                    alvo(FORMATO_GBUFFER),
                    alvo(FORMATO_GBUFFER_GEOMETRICA),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: FORMATO_PROFUNDIDADE,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    /// O pipeline da composição (sem escopos de erro: quem chama os põe).
    fn pipeline_de_compor(
        device: &wgpu::Device,
        formato_hdr: wgpu::TextureFormat,
    ) -> PipelineCompor {
        let modulo = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("realista compor"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "../compor.wgsl"
            ))),
        });
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realista compor"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex(1),
                tex(2),
                tex(3),
                tex(4),
                tex(6),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("realista compor"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("realista compor"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &modulo,
                entry_point: Some("vs_tela"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &modulo,
                entry_point: Some("fs_compor"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: formato_hdr,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniformes = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("realista compor uniformes"),
            size: TAMANHO_DO_UNIFORME_DA_COMPOSICAO,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        PipelineCompor {
            layout,
            pipeline,
            uniformes,
        }
    }

    /// Soma as linhas de amostra do plano (passadas inteiras ou faixas) ao acumulador, com o
    /// G-buffer deste quadro.
    pub(super) fn somar_amostras_indiretas(
        &self,
        r: &mut RecursosIndireta,
        c: &ContextoRealista<'_>,
        g0: &GlobaisRealista,
        v_prof: &wgpu::TextureView,
        plano: &PlanoIndireta,
    ) {
        if plano.linhas == 0 {
            return;
        }
        let (Some(Ok(caminho)), Some(bvh), Some(fontes), Some(alvos)) = (
            r.caminho.as_ref(),
            r.bvh.as_ref(),
            r.fontes.as_ref(),
            r.alvos.as_ref(),
        ) else {
            return;
        };
        let Some(acc) = r.acc.as_mut() else {
            return;
        };
        let v_a = alvos
            .gb_a
            .create_view(&wgpu::TextureViewDescriptor::default());
        let v_b = alvos
            .gb_b
            .create_view(&wgpu::TextureViewDescriptor::default());
        let v_c = alvos
            .gb_c
            .create_view(&wgpu::TextureViewDescriptor::default());
        let g = GBufferGpu {
            profundidade: v_prof,
            normal_rugosidade: &v_a,
            base_metalico: &v_b,
            normal_geometrica: Some(&v_c),
            recorte_para_o_mundo: recorte_para_o_mundo(c),
            origem_da_vista: c.origem,
            olho: [
                f64::from(g0.olho[0]),
                f64::from(g0.olho[1]),
                f64::from(g0.olho[2]),
            ],
            perspectiva: g0.olho[3] > 0.5,
            para_o_olho: [
                f64::from(g0.para_olho[0]),
                f64::from(g0.para_olho[1]),
                f64::from(g0.para_olho[2]),
            ],
            largura: c.largura,
            altura: c.altura,
            fator: r.resolucao.fator(),
        };
        let cfg = ConfigGpu {
            largura: acc.largura,
            altura: acc.altura,
            opcoes: OpcoesCaminho {
                rebatimentos: rebatimentos_da_vista(c.opcoes),
                ..OpcoesCaminho::default()
            },
            demodular: true,
        };
        if let Err(e) =
            caminho.acumular_linhas(bvh, fontes, acc, &cfg, &Primario::GBuffer(&g), plano.linhas)
        {
            eprintln!("luz indireta: {e}");
            // M4: sem memória para a amostra em curso, o laço não pode repetir a alocação a cada
            // quadro, em silêncio: cai para passadas inteiras (`faixas = 1`) e segue.
            if r.faixas > 1 && r.acc.as_ref().is_some_and(|a| !a.tem_amostra_em_curso()) {
                r.sem_memoria_para_faixas = true;
                r.lotes_recentes.reescalar(r.faixas, 1);
                r.estado_do_lote = r.estado_do_lote.reescalar(r.faixas, 1);
                r.faixas = 1;
            }
            return;
        }
        if let Some(leitura) = acc.coletar_leitura_assincrona() {
            r.leituras_fusivel.push(leitura);
        }
        acc.disparar_leitura_assincrona_se_hora(&self.device, &self.queue);
        r.lotes_recentes.registrar(plano.passadas);
        // O estado vale para a imagem que acaba de sair (não um quadro atrasado).
        r.estado = estado_da_acumulacao(r.amostras(), r.maximo, r.mistura_completa());
    }

    /// Escreve os parâmetros da composição e a desenha em `destino` (o HDR).
    pub(super) fn compor_indireta(
        &self,
        r: &mut RecursosIndireta,
        c: &ContextoRealista<'_>,
        enc: &mut wgpu::CommandEncoder,
        destino: &wgpu::TextureView,
        v_prof: &wgpu::TextureView,
        exposicao: f32,
    ) {
        let Some(amostras) = r.acc.as_ref().map(|a| a.amostras) else {
            return;
        };
        let ms_da_mistura = r.ms_da_mistura();
        let peso = peso_da_mistura(amostras, ms_da_mistura);
        r.ultima_composicao = Some(UltimaComposicao {
            amostras,
            peso,
            exposicao,
            ms_da_mistura,
        });
        let (Some(pc), Some(alvos), Some(acc)) =
            (r.compor.as_ref(), r.alvos.as_ref(), r.acc.as_ref())
        else {
            return;
        };
        escrever_parametros_da_composicao(
            &self.queue,
            &pc.uniformes,
            (alvos.largura, alvos.altura),
            (acc.largura, acc.altura),
            r.resolucao == ResolucaoDaIndireta::Meia,
            exposicao,
            peso,
            amostras,
            TOLERANCIA_DO_PLANO_EM_PIXELS,
            &recorte_para_o_mundo(c),
        );
        let vista = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (va, vb, vgb, vga) = (
            vista(&alvos.cache_a),
            vista(&alvos.cache_b),
            vista(&alvos.gb_b),
            vista(&alvos.gb_a),
        );
        let grupo = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realista compor"),
            layout: &pc.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: pc.uniformes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&va),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&vb),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(v_prof),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&vgb),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: acc.acc.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&vga),
                },
            ],
        });
        let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("compor luz indireta"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: destino,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        p.set_pipeline(&pc.pipeline);
        p.set_bind_group(0, &grupo, &[]);
        p.draw(0..3, 0..1);
        drop(p);
        r.composicoes += 1;
        r.composicao_pronta = r.chave.map(|chave| ComposicaoPronta {
            chave,
            amostras,
            peso,
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn entrada() -> EntradaDaDecisao {
        EntradaDaDecisao {
            luz_indireta: true,
            compute: true,
            compativel: false,
            so_vista: true,
            camera_parada: true,
            bvh: FaseDaBvh::Pronta,
            pipelines_prontos: true,
            amostras: 0,
            maximo: 1024,
            mistura_completa: true,
        }
    }

    #[test]
    fn cada_ramo_da_decisao() {
        let e = entrada();
        assert_eq!(
            decidir(&e),
            EstadoDaIndireta::Acumulando {
                amostras: 0,
                maximo: 1024
            }
        );
        let desligada = |f: &dyn Fn(&mut EntradaDaDecisao)| {
            let mut x = e.clone();
            f(&mut x);
            decidir(&x)
        };
        assert_eq!(
            desligada(&|x| x.luz_indireta = false),
            EstadoDaIndireta::Desligada
        );
        // Imagem final, janela ou acúmulo subpixel: fora da vista, a opção não age.
        assert_eq!(
            desligada(&|x| x.so_vista = false),
            EstadoDaIndireta::Desligada
        );
        assert!(matches!(
            desligada(&|x| x.compute = false),
            EstadoDaIndireta::Indisponivel(_)
        ));
        assert!(matches!(
            desligada(&|x| x.compativel = true),
            EstadoDaIndireta::Indisponivel(_)
        ));
        assert_eq!(
            desligada(&|x| x.bvh = FaseDaBvh::Montando),
            EstadoDaIndireta::MontandoBvh
        );
        assert_eq!(
            desligada(&|x| x.bvh = FaseDaBvh::Ausente),
            EstadoDaIndireta::MontandoBvh
        );
        assert_eq!(
            desligada(&|x| x.bvh = FaseDaBvh::Indisponivel("x".into())),
            EstadoDaIndireta::Indisponivel("x".into())
        );
        assert_eq!(
            desligada(&|x| x.camera_parada = false),
            EstadoDaIndireta::EmMovimento
        );
        assert_eq!(
            desligada(&|x| x.amostras = 1024),
            EstadoDaIndireta::Completa { amostras: 1024 }
        );
    }

    #[test]
    fn so_acumulando_e_montando_pedem_quadro() {
        assert!(EstadoDaIndireta::MontandoBvh.pede_novo_quadro());
        assert!(
            EstadoDaIndireta::Acumulando {
                amostras: 1,
                maximo: 2
            }
            .pede_novo_quadro()
        );
        for e in [
            EstadoDaIndireta::Desligada,
            EstadoDaIndireta::EmMovimento,
            EstadoDaIndireta::Completa { amostras: 4 },
            EstadoDaIndireta::Indisponivel("x".into()),
        ] {
            assert!(!e.pede_novo_quadro(), "{e:?}");
        }
    }

    #[test]
    fn a_bvh_que_nao_cabe_tenta_os_niveis_uma_vez_e_depois_desiste() {
        assert_eq!(se_nao_couber(true, false), SeNaoCouber::RefazerComNiveis);
        assert_eq!(se_nao_couber(true, true), SeNaoCouber::Desistir);
        assert_eq!(se_nao_couber(false, false), SeNaoCouber::Desistir);
    }

    #[test]
    fn o_oom_conta_como_nao_cabe_e_a_recusa_do_caminho_vale_para_sempre() {
        // N5: a falta de memória (escopo `OutOfMemory`) tenta os níveis como o `NaoCabe`.
        let oom = ErroDeEnvio::Recusado(format!(
            "{}: sem espaço",
            crate::gpu::PREFIXO_FALTA_DE_MEMORIA
        ));
        assert!(oom.e_falta_de_memoria());
        assert!(!ErroDeEnvio::Recusado("a placa recusou: x".into()).e_falta_de_memoria());
        assert!(!ErroDeEnvio::SemCompute("x".into()).e_falta_de_memoria());
        // N3: o `CaminhoGpu` recusado não é refeito, mesmo depois do `liberar`.
        let mut r = RecursosIndireta::default();
        assert_eq!(r.recusa_do_dispositivo(), None);
        r.caminho = Some(Err("o compute foi recusado".into()));
        assert_eq!(
            r.recusa_do_dispositivo().as_deref(),
            Some("o compute foi recusado")
        );
        r.liberar();
        assert_eq!(
            r.recusa_do_dispositivo().as_deref(),
            Some("o compute foi recusado")
        );
        // Os pipelines recusados valem só até o `liberar`.
        let mut r = RecursosIndireta {
            falha_permanente: Some("x".into()),
            ..Default::default()
        };
        assert_eq!(r.recusa_do_dispositivo().as_deref(), Some("x"));
        r.soltar_a_cena();
        assert_eq!(r.recusa_do_dispositivo().as_deref(), Some("x"));
        r.liberar();
        assert_eq!(r.recusa_do_dispositivo(), None);
    }

    #[test]
    fn a_cadeia_medida_para_plano_nao_divide_o_custo_duas_vezes() {
        // A GPU mede o custo de UMA passada e o plano o usa como está. Com 10 ms por passada cabem
        // 3 em 30 ms, e o lote estabiliza em 3: dividir de novo pelo tamanho do lote anterior (o
        // defeito do B2) fazia o custo "cair" a cada quadro e o lote crescer até 64 passadas
        // (quadros de quase 1 s).
        let ms_por_passada = 10.0;
        let mut lote = 1;
        let mut lotes = Vec::new();
        for quadro in 0..20 {
            let medidas = MedidasDoQuadro {
                gpu_ms_por_passada: (quadro > 0).then_some(ms_por_passada),
                ..Default::default()
            };
            lote = escolher_lote(&medidas, 1024, lote, EstadoDoLote::default()).passadas;
            lotes.push(lote);
        }
        assert_eq!(&lotes[..4], &[1, 2, 3, 3]);
        assert!(lotes.iter().all(|&n| n <= 3), "{lotes:?}");
        // E o quadro nunca passa muito do orçamento.
        assert!(f64::from(*lotes.last().unwrap()) * ms_por_passada <= ORCAMENTO_MS);
    }

    #[test]
    fn o_estado_da_acumulacao_segue_as_amostras() {
        assert_eq!(
            estado_da_acumulacao(0, 8, true),
            EstadoDaIndireta::Acumulando {
                amostras: 0,
                maximo: 8
            }
        );
        assert_eq!(
            estado_da_acumulacao(7, 8, true),
            EstadoDaIndireta::Acumulando {
                amostras: 7,
                maximo: 8
            }
        );
        assert_eq!(
            estado_da_acumulacao(8, 8, true),
            EstadoDaIndireta::Completa { amostras: 8 }
        );
        assert_eq!(
            estado_da_acumulacao(9, 8, true),
            EstadoDaIndireta::Completa { amostras: 9 }
        );
    }

    #[test]
    fn no_teto_so_esta_completa_quando_a_mistura_terminou() {
        // M2: numa placa rápida o teto chega antes dos 300 ms da mistura; até lá a vista continua
        // pedindo quadros (senão a imagem ficaria parada em meia mistura).
        let meia = estado_da_acumulacao(8, 8, false);
        assert_eq!(
            meia,
            EstadoDaIndireta::Acumulando {
                amostras: 8,
                maximo: 8
            }
        );
        assert!(meia.pede_novo_quadro());
        assert_eq!(
            estado_da_acumulacao(8, 8, true),
            EstadoDaIndireta::Completa { amostras: 8 }
        );
        // Antes do teto, a mistura completa não basta.
        assert!(matches!(
            estado_da_acumulacao(7, 8, true),
            EstadoDaIndireta::Acumulando { .. }
        ));
        let mut e = entrada();
        e.amostras = 8;
        e.maximo = 8;
        e.mistura_completa = false;
        assert!(decidir(&e).pede_novo_quadro());
    }

    #[test]
    fn depois_de_completar_o_reinicio_volta_a_acumular() {
        // A decisão que o quadro toma é a das amostras DEPOIS do reinício (acumulador zerado):
        // `Completa` com o acumulador velho (o defeito do B2) travava a vista em 1 amostra.
        let mut e = entrada();
        e.amostras = 8;
        e.maximo = 8;
        assert_eq!(decidir(&e), EstadoDaIndireta::Completa { amostras: 8 });
        e.amostras = 0; // reiniciou: o acumulador foi zerado antes de decidir
        assert!(decidir(&e).pede_novo_quadro());
    }

    #[test]
    fn com_a_bvh_pronta_e_os_pipelines_compilando_o_estado_e_compilando_e_pede_quadros() {
        let mut e = entrada();
        e.pipelines_prontos = false;
        assert_eq!(decidir(&e), EstadoDaIndireta::CompilandoPipelines);
        assert!(decidir(&e).pede_novo_quadro());
        // Em movimento a vista é a fase A, e quem manda é o movimento.
        e.camera_parada = false;
        assert_eq!(decidir(&e), EstadoDaIndireta::EmMovimento);
        // A BVH montando vem antes (a ordem do que falta).
        e.camera_parada = true;
        e.bvh = FaseDaBvh::Montando;
        assert_eq!(decidir(&e), EstadoDaIndireta::MontandoBvh);
        // Com tudo pronto, acumula.
        let mut e = entrada();
        e.pipelines_prontos = true;
        assert!(matches!(
            decidir(&e),
            EstadoDaIndireta::Acumulando { .. } | EstadoDaIndireta::Completa { .. }
        ));
    }
}
