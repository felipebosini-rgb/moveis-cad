//! O caminho de luz **na GPU** (B2): o compute em WGSL (`caminho.wgsl`) que repete o de
//! [`caminho`](super::caminho) sobre o layout plano da [`BvhPlana`], e o que o cerca (envio da BVH,
//! das fontes de luz, o acumulador e a execução das passadas).
//!
//! # Partes
//!
//! - [`planejar_bindings`] (função pura): a BVH cabe num binding de armazenamento? Se o buffer de
//!   triângulos passa do `max_storage_buffer_binding_size`, **divide em até 2 bindings** (o shader
//!   escolhe `índice < n_a ? a[i] : b[i - n_a]`); se nem assim cabe, o envio devolve
//!   [`ErroDeEnvio::NaoCabe`] (nunca erro de validação nem pânico) e quem chama cai para os níveis do
//!   PR 37 ou desliga a luz indireta com um aviso.
//! - [`BvhNaGpu`], [`FontesNaGpu`], [`AcumuladorGpu`]: os buffers.
//! - [`CaminhoGpu`]: os pipelines e [`acumular`](CaminhoGpu::acumular): `n` passadas de 1 amostra por
//!   pixel, num comando só.
//! - Entradas de teste (`executar_*`): o hash, a travessia, a base ortonormal e o céu, para os
//!   testes compararem com a CPU **bit a bit** (hash) ou por ulp (travessia).
//!
//! # Dois modos de ponto primário
//!
//! - [`Primario::Camera`]: o raio da câmera na BVH, **igual à CPU** (usado nos testes GPU × CPU e na
//!   bancada).
//! - [`Primario::GBuffer`]: o ponto vem do **G-buffer da fase A** (profundidade, normal, albedo com
//!   textura, rugosidade e metálico do que a fase A desenhou), para a silhueta bater com a da fase A
//!   (pendência 2 do B1). Com `demodular`, o resultado sai dividido pelo albedo do ponto e a
//!   composição o multiplica de volta.
//!
//! # Memória
//!
//! A pilha da travessia é só de `u32`, **na memória de grupo** (64 níveis por invocação, 16 KiB por
//! grupo de 64: B3; antes eram 96 entradas zeradas a cada travessia); o resto é o que a BVH ocupa
//! ([`BvhPlana::bytes`]) mais 24 bytes por pixel do acumulador (e outros 24 B por pixel só quando
//! uma passada é dividida em faixas: a amostra em curso, ver [`AcumuladorGpu`]).
//!
//! # Faixas (B3)
//!
//! [`CaminhoGpu::acumular_linhas`] soma uma quantidade de **linhas** de amostras, não de passadas
//! inteiras: quando uma passada custa mais que o orçamento do quadro a vista a divide em faixas e
//! faz só as que cabem. As linhas de uma amostra incompleta vão para um buffer à parte (`parcial`),
//! que só entra no acumulador (a "fusão") quando a última linha da amostra fica pronta: o
//! acumulador **só tem amostras completas**, a composição nunca mostra metade da imagem com uma
//! amostra a mais, e o resultado de cada `(pixel, amostra)` continua o mesmo.

use std::num::NonZeroU64;
use std::sync::atomic::AtomicU8;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bytemuck::{Pod, Zeroable, cast_slice};

use crate::camera::CameraVista;
use crate::matematica::{Mat4, V3, inversa, para_f32};

use super::ambiente::{FontesDeLuz, SolPlano};
use super::bvh::{BvhPlana, MaterialPlano, NoBvh, TrianguloBvh};
use super::caminho::{CANDIDATOS_DE_LUZ_MAXIMOS, OpcoesCaminho};
use super::medidor::MedidorDeGpu;

/// Quantas passadas cabem num comando (slots do uniforme de deslocamento dinâmico).
pub const PASSADAS_POR_COMANDO: u32 = 64;
/// Bytes entre dois slots do uniforme (múltiplo de qualquer `min_uniform_buffer_offset_alignment`).
const PASSO_DO_UNIFORME: u64 = 512;
/// Luzes artificiais que a GPU enxerga, no máximo (a tabela da fase A vai até 1024).
pub const LUZES_MAXIMAS_NA_GPU: usize = 1024;
/// Bytes por pixel do acumulador (`indireta` e `ceu_visivel`, 3 `f32` cada).
pub const BYTES_POR_PIXEL_DO_ACUMULADOR: u64 = 24;
/// Fração da distância ao olho somada ao viés do primeiro raio no modo do G-buffer (a posição vem
/// da profundidade de 32 bits com perspectiva: 1e-4 da distância dá ~1 mm a 10 m).
pub const VIES_RELATIVO_DO_GBUFFER: f32 = 1.0e-4;

/// O grupo de trabalho do compute (constantes de pipeline `LADO_X` e `LADO_Y`) quando nada manda
/// outra coisa: 8 x 8 = 64 invocações; com os 64 níveis da pilha são os 16 KiB de memória de grupo
/// que as APIs garantem. No lavapipe 8 x 8 e 8 x 4 não se distinguem (ver a especificação); numa
/// placa de verdade quem decide é a medida: `AXIORDOS_GRUPO_INDIRETA=8x4` (ou `4x8`) a pede.
pub const GRUPO_PADRAO: (u32, u32) = (8, 8);

/// A versão do shader do caminho de luz, para os relatórios da bancada dizerem de que shader vêm os
/// números (a GPU de verdade é quem decide se ele ficou mais rápido).
/// `B3` (2026-12-07): ponto único de travessia (uma chamada de `percorrer` em vez de quatro
/// inlinadas), escolha da luz uma vez por ponto (reservatório), pilha de 64 níveis em memória de
/// grupo sem zerar (`var<workgroup>`; as variantes `var<private>` e de 32 níveis, e o grupo 8 x 4,
/// saem por `AXIORDOS_PILHA_INDIRETA` e `AXIORDOS_GRUPO_INDIRETA`), entradas separadas da vista e da
/// câmera, `tri_em` sem desvio com a BVH num binding, passada em faixas e leitura única do nó ao
/// desempilhar.
/// `B3a` (antes): 4 cópias da travessia, pilha de 96 níveis zerada a cada travessia, duas passadas
/// de `peso_da_luz` por luz. O **any-hit** nas sombras e o **filho mais perto primeiro** já eram do
/// B3a: não são mudança do B3.
pub const VERSAO_DO_SHADER: &str = "B3 (travessia única, escolha da luz uma vez por ponto, pilha de 64 em memória de grupo sem zerar, entradas separadas da vista e da câmera, faixas, tocadas do fusível só no primeiro contato do caminho)";

/// Onde mora a pilha da travessia e quantos níveis ela tem (I4 da revisão do PR 51). A GPU de
/// verdade decide qual serve: a pilha em memória de grupo limita quantos grupos ficam residentes
/// (16 KiB por grupo de 64 invocações), e a privada vai para a memória de rascunho da invocação.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PilhaDaIndireta {
    /// `var<workgroup>`, 64 níveis, 16 KiB por grupo de 64 invocações: **o padrão**, o do B3.
    #[default]
    Grupo,
    /// `var<private>`, 64 níveis: zerada uma vez por invocação, não ocupa memória de grupo e não
    /// limita a ocupação (a pilha do B3a, mas sem zerar a cada travessia).
    Privada,
    /// `var<workgroup>`, 32 níveis (8 KiB por grupo de 64), com a BVH limitada a 32 níveis na
    /// montagem (`OpcoesBvh::profundidade_maxima`): o dobro de grupos residentes. As folhas do
    /// fundo ficam com mais triângulos.
    Grupo32,
}

impl PilhaDaIndireta {
    /// A variante pedida em texto (`grupo`, `privada` ou `grupo32`); qualquer outra coisa vale o
    /// padrão.
    pub fn do_texto(pedido: Option<&str>) -> Self {
        match pedido.map(|t| t.trim().to_lowercase()).as_deref() {
            Some("privada") => PilhaDaIndireta::Privada,
            Some("grupo32") => PilhaDaIndireta::Grupo32,
            _ => PilhaDaIndireta::Grupo,
        }
    }

    /// O nome que o relatório e `AXIORDOS_PILHA_INDIRETA` usam.
    pub fn nome(self) -> &'static str {
        match self {
            PilhaDaIndireta::Grupo => "grupo",
            PilhaDaIndireta::Privada => "privada",
            PilhaDaIndireta::Grupo32 => "grupo32",
        }
    }

    /// Níveis da pilha: a maior profundidade de BVH que a variante aceita.
    pub fn niveis(self) -> u32 {
        match self {
            PilhaDaIndireta::Grupo | PilhaDaIndireta::Privada => 64,
            PilhaDaIndireta::Grupo32 => 32,
        }
    }

    /// A pilha mora em `var<private>` (e a memória de grupo não é usada).
    pub fn e_privada(self) -> bool {
        self == PilhaDaIndireta::Privada
    }

    /// Bytes de memória de grupo por grupo de `invocacoes` invocações.
    pub fn memoria_de_grupo(self, invocacoes: u32) -> u32 {
        if self.e_privada() {
            0
        } else {
            self.niveis() * invocacoes * 4
        }
    }

    /// Profundidade a que a BVH da montagem é limitada com esta pilha (só a de 32 níveis limita:
    /// nas de 64, uma BVH mais funda é recusada no envio, como no B3).
    pub fn limite_da_bvh(self) -> Option<u32> {
        (self == PilhaDaIndireta::Grupo32).then_some(self.niveis())
    }
}

/// A variante do shader do caminho: o grupo de trabalho e a pilha. O padrão é a do B3 (8 x 8, pilha
/// de 64 níveis em memória de grupo); a bancada mede as outras (`AXIORDOS_GRUPO_INDIRETA`,
/// `AXIORDOS_PILHA_INDIRETA`, ou a rodada `--ab-pilha`). O app usa sempre a do ambiente (o padrão).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VarianteDoCaminho {
    pub grupo: (u32, u32),
    pub pilha: PilhaDaIndireta,
}

impl Default for VarianteDoCaminho {
    fn default() -> Self {
        VarianteDoCaminho {
            grupo: GRUPO_PADRAO,
            pilha: PilhaDaIndireta::default(),
        }
    }
}

/// A variante que a bancada força numa rodada A/B (vale para quem cria o caminho depois: a thread de
/// compilação da vista e a montagem da BVH leem [`VarianteDoCaminho::em_uso`]).
static VARIANTE_FORCADA: Mutex<Option<VarianteDoCaminho>> = Mutex::new(None);

impl VarianteDoCaminho {
    /// A do ambiente: `AXIORDOS_GRUPO_INDIRETA` e `AXIORDOS_PILHA_INDIRETA` (o padrão sem eles).
    pub fn do_ambiente() -> Self {
        VarianteDoCaminho {
            grupo: grupo_de_trabalho(std::env::var("AXIORDOS_GRUPO_INDIRETA").ok().as_deref()),
            pilha: PilhaDaIndireta::do_texto(
                std::env::var("AXIORDOS_PILHA_INDIRETA").ok().as_deref(),
            ),
        }
    }

    /// A que vale agora: a forçada por [`forcar`](Self::forcar), senão a do ambiente.
    pub fn em_uso() -> Self {
        let forcada = *VARIANTE_FORCADA.lock().unwrap_or_else(|e| e.into_inner());
        forcada.unwrap_or_else(Self::do_ambiente)
    }

    /// Força a variante (`None` volta ao ambiente). Só para a rodada A/B da bancada.
    pub fn forcar(variante: Option<Self>) {
        *VARIANTE_FORCADA.lock().unwrap_or_else(|e| e.into_inner()) = variante;
    }

    /// Uma linha para o relatório: o grupo, a pilha e a memória de grupo por grupo de trabalho.
    pub fn texto(&self) -> String {
        let invocacoes = self.grupo.0 * self.grupo.1;
        format!(
            "grupo de trabalho {}x{} | pilha `{}` de {} níveis ({} KiB de memória de grupo por grupo de {invocacoes} invocações)",
            self.grupo.0,
            self.grupo.1,
            self.pilha.nome(),
            self.pilha.niveis(),
            self.pilha.memoria_de_grupo(invocacoes) / 1024
        )
    }

    /// As constantes de pipeline que o WGSL espera (`LADO_X`, `LADO_Y`, `PILHA_NIVEIS`,
    /// `PILHA_PRIVADA`, `PILHA_GRUPO`).
    fn constantes(&self) -> [(&'static str, f64); 5] {
        let invocacoes = self.grupo.0 * self.grupo.1;
        let niveis = self.pilha.niveis();
        [
            ("LADO_X", f64::from(self.grupo.0)),
            ("LADO_Y", f64::from(self.grupo.1)),
            ("PILHA_NIVEIS", f64::from(niveis)),
            ("PILHA_PRIVADA", f64::from(u8::from(self.pilha.e_privada()))),
            // A memória de grupo da pilha: some (1 elemento) quando a pilha é privada.
            (
                "PILHA_GRUPO",
                f64::from(if self.pilha.e_privada() {
                    1
                } else {
                    niveis * invocacoes
                }),
            ),
        ]
    }
}

/// O grupo de trabalho que o pipeline do caminho usa nesta execução (o padrão, ou o de
/// `AXIORDOS_GRUPO_INDIRETA`).
pub fn grupo_de_trabalho_em_uso() -> String {
    let (x, y) = VarianteDoCaminho::em_uso().grupo;
    format!("{x}x{y}")
}

/// A pilha da travessia em uso (a padrão, a de `AXIORDOS_PILHA_INDIRETA` ou a forçada pela bancada).
pub fn pilha_em_uso() -> PilhaDaIndireta {
    VarianteDoCaminho::em_uso().pilha
}

/// A maior profundidade de BVH que a pilha em uso guarda ([`PilhaDaIndireta::niveis`]).
pub fn profundidade_maxima_na_gpu() -> u32 {
    pilha_em_uso().niveis()
}

/// O grupo de trabalho pedido por `AXIORDOS_GRUPO_INDIRETA` (`LxA`: 8x8, 8x4 ou 4x8); qualquer outra
/// coisa (ou nada) vale [`GRUPO_PADRAO`]. Só a bancada o usa: o dispositivo da vista abre com grupos
/// de no máximo 8 x 8, então nenhum desses passa do que ele aceita.
pub fn grupo_de_trabalho(pedido: Option<&str>) -> (u32, u32) {
    match pedido.map(str::trim) {
        Some("8x8") | None => (8, 8),
        Some("8x4") => (8, 4),
        Some("4x8") => (4, 8),
        Some(_) => GRUPO_PADRAO,
    }
}
/// A maior profundidade de BVH que a pilha **padrão** da GPU guarda (64 níveis; as variantes da
/// pilha têm a sua, [`profundidade_maxima_na_gpu`]). A BVH do
/// apartamento de 2,8 milhões de triângulos tem 46 níveis; mais que isto, o envio é recusado e a vista
/// tenta os níveis de detalhe ([`ErroDeEnvio::ProfundaDemais`]).
pub const PROFUNDIDADE_MAXIMA_NA_GPU: u32 = 64;
/// Invocações da fusão por grupo (`@workgroup_size(8, 8)` de `fundir`: o dispositivo da vista abre
/// com grupos de no máximo 8 x 8).
const INVOCACOES_DA_FUSAO: u32 = 64;
/// Grupos da fusão por linha de despacho.
const GRUPOS_DA_FUSAO_POR_LINHA: u32 = 256;
/// Operações (passadas, faixas e fusões) por comando. O uniforme tem 2 slots a mais: a fusão que
/// fecha uma amostra entra mesmo com o comando cheio, e uma faixa que fecha a amostra a traz junto.
const OPERACOES_POR_COMANDO: usize = PASSADAS_POR_COMANDO as usize;

/// As variantes compiladas sob demanda: `(entrada, dois bindings, pipeline ou recusa)`.
type OutrasVariantes = Vec<(&'static str, bool, Result<wgpu::ComputePipeline, String>)>;

const SHADER: &str = include_str!("caminho.wgsl");
/// O "nenhuma luz" da escolha de luz do WGSL (`SEM_ACERTO`).
const SEM_ESCOLHA: u32 = 0xffff_ffff;

// ---------------------------------------------------------------------------------------------
// O que cabe num binding
// ---------------------------------------------------------------------------------------------

/// Os limites de armazenamento do dispositivo que o envio respeita.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitesDeEnvio {
    /// `max_storage_buffer_binding_size`.
    pub binding: u64,
    /// `max_buffer_size`.
    pub buffer: u64,
}

impl LimitesDeEnvio {
    /// Os limites negociados do dispositivo.
    pub fn do_dispositivo(d: &wgpu::Device) -> Self {
        let l = d.limits();
        LimitesDeEnvio {
            binding: l.max_storage_buffer_binding_size,
            buffer: l.max_buffer_size,
        }
    }

    /// O maior buffer que um binding aceita.
    pub fn maximo_por_binding(&self) -> u64 {
        self.binding.min(self.buffer)
    }
}

/// Como os triângulos da BVH vão para os bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanoDeBindings {
    /// Um buffer só.
    Inteiro,
    /// Dois buffers: os primeiros `n_a` triângulos no primeiro, o resto no segundo.
    Dividido { n_a: u32 },
    /// Não cabe nem em dois: `necessario` bytes (o maior buffer pedido) contra o `limite` de um
    /// binding.
    NaoCabe { necessario: u64, limite: u64 },
}

/// Decide como a BVH (`n_triangulos`, `n_nos`) cabe nos bindings de `limites` (função pura).
pub fn planejar_bindings(
    n_triangulos: u64,
    n_nos: u64,
    limites: LimitesDeEnvio,
) -> PlanoDeBindings {
    let max = limites.maximo_por_binding();
    let bytes_nos = n_nos * size_of::<NoBvh>() as u64;
    if bytes_nos > max {
        return PlanoDeBindings::NaoCabe {
            necessario: bytes_nos,
            limite: max,
        };
    }
    let tri = size_of::<TrianguloBvh>() as u64;
    let bytes = n_triangulos * tri;
    if bytes <= max {
        return PlanoDeBindings::Inteiro;
    }
    let cabem = max / tri;
    if cabem > 0 && n_triangulos <= 2 * cabem && cabem <= u64::from(u32::MAX) {
        return PlanoDeBindings::Dividido { n_a: cabem as u32 };
    }
    PlanoDeBindings::NaoCabe {
        necessario: bytes,
        limite: max,
    }
}

/// Por que um envio não foi possível.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDeEnvio {
    /// A BVH (ou o acumulador) não cabe nos bindings do dispositivo.
    NaoCabe { necessario: u64, limite: u64 },
    /// O dispositivo não tem o que o compute pede.
    SemCompute(String),
    /// A placa recusou a criação (falta de memória, erro do compilador do backend, validação):
    /// o motivo, em português. Nunca pânico: o chamador trata como "indisponível".
    Recusado(String),
    /// A BVH tem mais níveis que a pilha da GPU guarda ([`PROFUNDIDADE_MAXIMA_NA_GPU`]): vale tentar
    /// os níveis de detalhe, que têm menos triângulos.
    ProfundaDemais { profundidade: u32, maximo: u32 },
}

impl std::fmt::Display for ErroDeEnvio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDeEnvio::NaoCabe { necessario, limite } => write!(
                f,
                "precisa de um buffer de armazenamento de {} MiB e a placa aceita {} MiB",
                necessario.div_ceil(1 << 20),
                limite >> 20
            ),
            ErroDeEnvio::SemCompute(m) | ErroDeEnvio::Recusado(m) => f.write_str(m),
            ErroDeEnvio::ProfundaDemais {
                profundidade,
                maximo,
            } => write!(
                f,
                "a BVH tem {profundidade} níveis e a pilha da placa guarda {maximo}"
            ),
        }
    }
}

impl ErroDeEnvio {
    /// A placa recusou por falta de memória (o escopo `OutOfMemory`): vale tentar de novo com
    /// menos (os níveis de detalhe), como no [`NaoCabe`](Self::NaoCabe).
    pub fn e_falta_de_memoria(&self) -> bool {
        matches!(self, ErroDeEnvio::Recusado(m) if m.starts_with(crate::gpu::PREFIXO_FALTA_DE_MEMORIA))
    }

    /// Vale tentar de novo com uma BVH menor (os níveis de detalhe): não coube, faltou memória ou a
    /// árvore é funda demais para a pilha.
    pub fn pede_uma_bvh_menor(&self) -> bool {
        matches!(
            self,
            ErroDeEnvio::NaoCabe { .. } | ErroDeEnvio::ProfundaDemais { .. }
        ) || self.e_falta_de_memoria()
    }
}

impl std::error::Error for ErroDeEnvio {}

// ---------------------------------------------------------------------------------------------
// Buffers
// ---------------------------------------------------------------------------------------------

fn buffer_com<T: Pod>(
    device: &wgpu::Device,
    nome: &str,
    dados: &[T],
    minimo: usize,
) -> Result<wgpu::Buffer, ErroDeEnvio> {
    let tamanho = (std::mem::size_of_val(dados)).max(minimo) as u64;
    let b = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(nome),
        size: tamanho,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: true,
    });
    {
        // Um buffer que a placa recusou (sem memória, grande demais) não mapeia: o erro de
        // verdade chega pelo escopo de erro de quem chama; aqui só não dá pânico.
        let mut m = b.slice(..).get_mapped_range_mut().map_err(|e| {
            ErroDeEnvio::Recusado(format!("o buffer \"{nome}\" não pôde ser criado: {e}"))
        })?;
        let bytes: &[u8] = cast_slice(dados);
        m.slice(..bytes.len()).copy_from_slice(bytes);
    }
    b.unmap();
    Ok(b)
}

/// Roda `f` com os escopos de erro do wgpu e junta o erro capturado com o `Result` de `f`.
fn protegido<T>(
    device: &wgpu::Device,
    f: impl FnOnce() -> Result<T, ErroDeEnvio>,
) -> Result<T, ErroDeEnvio> {
    match crate::gpu::com_escopos_de_erro(device, f) {
        Ok(r) => r,
        Err(m) => Err(ErroDeEnvio::Recusado(m)),
    }
}

/// A BVH na GPU: nós, triângulos (em 1 ou 2 bindings) e materiais.
pub struct BvhNaGpu {
    pub(crate) nos: wgpu::Buffer,
    pub(crate) tris_a: wgpu::Buffer,
    pub(crate) tris_b: wgpu::Buffer,
    pub(crate) materiais: wgpu::Buffer,
    pub n_nos: u32,
    pub n_triangulos: u32,
    /// Triângulos no primeiro binding (= `n_triangulos` quando não divide).
    pub n_a: u32,
    pub plano: PlanoDeBindings,
    /// A origem (mundo) a que a BVH é relativa.
    pub origem: V3,
    pub vies_mm: f32,
    /// Níveis da BVH (a pilha da travessia tem de ter pelo menos isto).
    pub profundidade: u32,
    /// Maior `TrianguloBvh::objeto` presente na BVH (0 se vazia).
    pub maior_id_objeto: u32,
    /// Bytes de GPU dos quatro buffers.
    pub bytes: u64,
}

impl BvhNaGpu {
    /// Sobe `bvh`. `Err(NaoCabe)` se nem dividida em dois bindings ela cabe em `limites`.
    pub fn enviar(
        device: &wgpu::Device,
        bvh: &BvhPlana,
        limites: LimitesDeEnvio,
    ) -> Result<Self, ErroDeEnvio> {
        let maximo = profundidade_maxima_na_gpu();
        if bvh.estatisticas.profundidade > maximo {
            return Err(ErroDeEnvio::ProfundaDemais {
                profundidade: bvh.estatisticas.profundidade,
                maximo,
            });
        }
        let plano = planejar_bindings(bvh.triangulos.len() as u64, bvh.nos.len() as u64, limites);
        let n_a = match plano {
            PlanoDeBindings::Inteiro => bvh.triangulos.len(),
            PlanoDeBindings::Dividido { n_a } => n_a as usize,
            PlanoDeBindings::NaoCabe { necessario, limite } => {
                return Err(ErroDeEnvio::NaoCabe { necessario, limite });
            }
        };
        let (a, b) = bvh.triangulos.split_at(n_a);
        // Buffers de até centenas de MiB: sem memória na placa, o erro volta como `Recusado`.
        let (nos, tris_a, tris_b, materiais) = protegido(device, || {
            Ok((
                buffer_com(device, "indireta nos", &bvh.nos, size_of::<NoBvh>())?,
                buffer_com(
                    device,
                    "indireta triangulos a",
                    a,
                    size_of::<TrianguloBvh>(),
                )?,
                buffer_com(
                    device,
                    "indireta triangulos b",
                    b,
                    size_of::<TrianguloBvh>(),
                )?,
                buffer_com(
                    device,
                    "indireta materiais",
                    &bvh.materiais,
                    size_of::<MaterialPlano>(),
                )?,
            ))
        })?;
        let bytes = nos.size() + tris_a.size() + tris_b.size() + materiais.size();
        Ok(BvhNaGpu {
            nos,
            tris_a,
            tris_b,
            materiais,
            n_nos: bvh.nos.len() as u32,
            n_triangulos: bvh.triangulos.len() as u32,
            n_a: n_a as u32,
            plano,
            origem: bvh.origem,
            vies_mm: bvh.vies_mm,
            profundidade: bvh.estatisticas.profundidade,
            maior_id_objeto: bvh.maior_id_objeto(),
            bytes,
        })
    }
}

/// O sol, a tabela do céu e as luzes artificiais na GPU.
pub struct FontesNaGpu {
    pub(crate) buffer: wgpu::Buffer,
    pub largura_do_ceu: u32,
    pub altura_do_ceu: u32,
    pub n_luzes: u32,
    /// Luzes que passaram de [`LUZES_MAXIMAS_NA_GPU`] e ficaram de fora (a CPU usa todas).
    pub luzes_cortadas: u32,
    pub sol: Option<SolPlano>,
    pub bytes: u64,
}

impl FontesNaGpu {
    /// Bytes de GPU.
    pub fn bytes(&self) -> u64 {
        self.buffer.size()
    }

    /// Sobe as fontes (as luzes além de [`LUZES_MAXIMAS_NA_GPU`] ficam de fora e entram em
    /// [`luzes_cortadas`](Self::luzes_cortadas), para quem chama avisar).
    pub fn enviar(device: &wgpu::Device, fontes: &FontesDeLuz) -> Result<Self, ErroDeEnvio> {
        let t = &fontes.ceu;
        let mut dados: Vec<[f32; 4]> = Vec::with_capacity(t.texels.len() + 4 * fontes.luzes.len());
        dados.extend(t.texels.iter().map(|c| [c[0], c[1], c[2], 0.0]));
        let n_luzes = fontes.luzes.len().min(LUZES_MAXIMAS_NA_GPU);
        for l in &fontes.luzes[..n_luzes] {
            dados.extend_from_slice(l);
        }
        let buffer = protegido(device, || buffer_com(device, "indireta fontes", &dados, 16))?;
        Ok(FontesNaGpu {
            bytes: buffer.size(),
            buffer,
            largura_do_ceu: t.largura as u32,
            altura_do_ceu: t.altura as u32,
            n_luzes: n_luzes as u32,
            luzes_cortadas: (fontes.luzes.len() - n_luzes) as u32,
            sol: fontes.sol,
        })
    }
}

/// O acumulador: a **soma** de `indireta` e `ceu_visivel` de cada pixel (3 `f32` cada), mais o
/// contador de amostras inválidas.
///
/// **Só amostras completas.** Uma passada dividida em faixas escreve a amostra em curso num buffer à
/// parte (`parcial`, criado quando a primeira faixa chega: 24 B por pixel) e só o soma ao acumulador
/// quando as linhas todas estão prontas. [`amostras`](Self::amostras) conta as amostras completas;
/// [`linhas_feitas`](Self::linhas_feitas), as linhas da amostra em curso (0 = nenhuma).
/// A cada quantas passadas completas a leitura assíncrona dos contadores do fusível é disparada.
pub const PASSADAS_ENTRE_LEITURAS_FUSIVEL: u32 = 16;

/// Quantos `u32` atômicos o buffer `invalidas_por_objeto` guarda por objeto:
/// `[0] = invalidas`, `[1] = brilho_anomalo`, `[2] = tocadas`.
pub const U32_POR_OBJETO_INVALIDAS: usize = 3;

/// Contadores acumulados na GPU para um objeto (posição 0 = sem objeto/primário).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContadoresObjetoGpu {
    /// Amostras que ficaram NaN/infinito após atingir este objeto.
    pub invalidas: u32,
    /// Ocorrências de brilho anômalo (> 10× o teto de brilho) cortadas num acerto deste objeto.
    pub brilho_anomalo: u32,
    /// Caminhos cujo primeiro contato foi este objeto (no máximo um por caminho; ver `caminho.wgsl`).
    pub tocadas: u32,
}

impl ContadoresObjetoGpu {
    /// Soma de ocorrências anômalas (amostras inválidas + brilho anômalo).
    pub fn anomalias(self) -> u32 {
        self.invalidas.saturating_add(self.brilho_anomalo)
    }
}

/// Resultado de uma leitura dos contadores por objeto da GPU.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeituraContadoresObjeto {
    /// Amostras completas no momento em que a cópia foi enfileirada.
    pub amostras: u32,
    /// Vetor indexado por `ObjetoVista::id` (posição 0 = sem objeto/primário).
    pub contadores: Vec<ContadoresObjetoGpu>,
    /// Soma de `invalidas` em todos os objetos (compatível com o medidor antigo).
    pub total_invalidas: u32,
}

fn decodificar_contadores_por_objeto(bytes: &[u8]) -> (Vec<ContadoresObjetoGpu>, u32) {
    let palavras: &[u32] = cast_slice(bytes);
    let slots = palavras.len() / U32_POR_OBJETO_INVALIDAS;
    let mut contadores = Vec::with_capacity(slots);
    let mut soma = 0u32;
    for i in 0..slots {
        let base = i * U32_POR_OBJETO_INVALIDAS;
        let c = ContadoresObjetoGpu {
            invalidas: palavras[base],
            brilho_anomalo: palavras[base + 1],
            tocadas: palavras[base + 2],
        };
        soma = soma.saturating_add(c.invalidas);
        contadores.push(c);
    }
    (contadores, soma)
}

const LEITURA_LIVRE: u8 = 0;
const LEITURA_PENDENTE: u8 = 1;
const LEITURA_PRONTA: u8 = 2;
const LEITURA_FALHA: u8 = 3;

/// Leitura assíncrona não-bloqueante do buffer `invalidas_por_objeto` (sem esperar a GPU).
struct LeitorContadoresGpu {
    staging: Option<wgpu::Buffer>,
    estado: Arc<AtomicU8>,
    epoca_atual: u64,
    epoca_em_voo: u64,
    amostras_em_voo: u32,
    ultimo_bloco_disparado: u32,
    ultima_leitura: Option<LeituraContadoresObjeto>,
}

impl Default for LeitorContadoresGpu {
    fn default() -> Self {
        LeitorContadoresGpu {
            staging: None,
            estado: Arc::new(AtomicU8::new(LEITURA_LIVRE)),
            epoca_atual: 0,
            epoca_em_voo: 0,
            amostras_em_voo: 0,
            ultimo_bloco_disparado: 0,
            ultima_leitura: None,
        }
    }
}

pub struct AcumuladorGpu {
    pub largura: u32,
    pub altura: u32,
    pub(crate) acc: wgpu::Buffer,
    /// Vetor de contadores por objeto (`capacidade_objetos × 3 × u32`). **Diagnóstico e fusível**:
    /// as faixas somam na hora; ao fim de cada amostra completa o valor é exato.
    pub(crate) invalidas: wgpu::Buffer,
    /// Quantos slots de objeto o buffer `invalidas` suporta (`maior_id_objeto + 1`, mínimo 1).
    pub(crate) capacidade_objetos: u32,
    /// A amostra em curso, linha a linha (só existe depois da primeira faixa).
    pub(crate) parcial: Option<wgpu::Buffer>,
    /// Amostras **completas** já somadas em cada pixel.
    pub amostras: u32,
    /// Linhas da amostra em curso que já foram feitas (em `parcial`); 0 = nenhuma.
    pub linhas_feitas: u32,
    /// Leitura assíncrona periódica dos contadores do fusível (a cada 16 passadas).
    leitor_contadores: LeitorContadoresGpu,
}

/// O que o acumulador tinha (a soma, não a média).
#[derive(Clone, Debug, PartialEq)]
pub struct LeituraDoAcumulador {
    pub largura: u32,
    pub altura: u32,
    pub amostras: u32,
    /// `indireta` somada, RGB por pixel.
    pub indireta: Vec<f32>,
    /// `ceu_visivel` somado, RGB por pixel.
    pub ceu_visivel: Vec<f32>,
    /// Total de amostras inválidas (soma do vetor por objeto).
    pub invalidas: u32,
    /// Contadores por objeto (posição `id` = `ObjetoVista::id`; posição 0 = sem objeto/primário).
    pub contadores_por_objeto: Vec<ContadoresObjetoGpu>,
}

impl LeituraDoAcumulador {
    /// A média por pixel (`soma / amostras`) de `indireta`, RGB.
    pub fn media_indireta(&self) -> Vec<f32> {
        let k = 1.0 / self.amostras.max(1) as f32;
        self.indireta.iter().map(|v| v * k).collect()
    }

    /// A média por pixel de `ceu_visivel`, RGB.
    pub fn media_ceu_visivel(&self) -> Vec<f32> {
        let k = 1.0 / self.amostras.max(1) as f32;
        self.ceu_visivel.iter().map(|v| v * k).collect()
    }

    /// Soma das amostras inválidas em todos os objetos (igual a `self.invalidas`).
    pub fn total_invalidas(&self) -> u32 {
        self.invalidas
    }
}

impl AcumuladorGpu {
    /// Bytes do acumulador de `largura x altura`.
    pub fn bytes_de(largura: u32, altura: u32) -> u64 {
        u64::from(largura) * u64::from(altura) * BYTES_POR_PIXEL_DO_ACUMULADOR
    }

    /// Bytes do buffer `invalidas_por_objeto` para `capacidade_objetos` slots.
    pub fn bytes_invalidas(capacidade_objetos: u32) -> u64 {
        u64::from(capacidade_objetos.max(1)) * (U32_POR_OBJETO_INVALIDAS as u64) * 4
    }

    /// Cria o acumulador zerado (1 slot de objeto inicial; cresce sob demanda para a BVH).
    pub fn novo(
        device: &wgpu::Device,
        largura: u32,
        altura: u32,
        limites: LimitesDeEnvio,
    ) -> Result<Self, ErroDeEnvio> {
        Self::novo_com_objetos(device, largura, altura, 0, limites)
    }

    /// Cria o acumulador zerado dimensionado para objetos com id até `maior_id_objeto`.
    pub fn novo_com_objetos(
        device: &wgpu::Device,
        largura: u32,
        altura: u32,
        maior_id_objeto: u32,
        limites: LimitesDeEnvio,
    ) -> Result<Self, ErroDeEnvio> {
        let (largura, altura) = (largura.max(1), altura.max(1));
        let bytes = Self::bytes_de(largura, altura);
        if bytes > limites.maximo_por_binding() {
            return Err(ErroDeEnvio::NaoCabe {
                necessario: bytes,
                limite: limites.maximo_por_binding(),
            });
        }
        let capacidade_objetos = maior_id_objeto.saturating_add(1).max(1);
        let bytes_inv = Self::bytes_invalidas(capacidade_objetos);
        let (acc, invalidas) = protegido(device, || {
            let criar = |nome: &str, tamanho: u64| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(nome),
                    size: tamanho,
                    usage: wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::COPY_DST
                        | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                })
            };
            Ok((
                criar("indireta acumulador", bytes),
                criar("indireta invalidas por objeto", bytes_inv),
            ))
        })?;
        Ok(AcumuladorGpu {
            largura,
            altura,
            acc,
            invalidas,
            capacidade_objetos,
            parcial: None,
            amostras: 0,
            linhas_feitas: 0,
            leitor_contadores: LeitorContadoresGpu::default(),
        })
    }

    /// Garante que o buffer `invalidas_por_objeto` tem slots suficientes para `maior_id_objeto`.
    pub fn garantir_objetos(
        &mut self,
        device: &wgpu::Device,
        maior_id_objeto: u32,
    ) -> Result<(), String> {
        let necessaria = maior_id_objeto.saturating_add(1).max(1);
        if necessaria <= self.capacidade_objetos {
            return Ok(());
        }
        let bytes_inv = Self::bytes_invalidas(necessaria);
        let novo = crate::gpu::com_escopos_de_erro(device, || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("indireta invalidas por objeto"),
                size: bytes_inv,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        })?;
        self.invalidas = novo;
        self.capacidade_objetos = necessaria;
        // Invalida leitura em curso e recria staging no tamanho novo na próxima leitura.
        self.leitor_contadores.epoca_atual = self.leitor_contadores.epoca_atual.wrapping_add(1);
        self.leitor_contadores.staging = None;
        self.leitor_contadores.estado = Arc::new(AtomicU8::new(LEITURA_LIVRE));
        Ok(())
    }

    /// Bytes de GPU (a soma, o vetor de contadores e, se já houve faixas, a amostra em curso).
    pub fn bytes(&self) -> u64 {
        self.acc.size() + self.invalidas.size() + self.parcial.as_ref().map_or(0, |p| p.size())
    }

    /// Se o buffer da amostra em curso (das faixas) já existe.
    pub fn tem_amostra_em_curso(&self) -> bool {
        self.parcial.is_some()
    }

    /// Total de amostras inválidas conhecido na última leitura assíncrona (soma do vetor).
    pub fn total_invalidas(&self) -> u32 {
        self.leitor_contadores
            .ultima_leitura
            .as_ref()
            .map_or(0, |l| l.total_invalidas)
    }

    /// Alias compatível com o nome usado no acumulador de CPU.
    pub fn amostras_invalidas(&self) -> u32 {
        self.total_invalidas()
    }

    /// Dispara uma leitura assíncrona (não-bloqueante) dos contadores por objeto a cada
    /// [`PASSADAS_ENTRE_LEITURAS_FUSIVEL`] passadas completas.
    pub fn disparar_leitura_assincrona_se_hora(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        let bloco = self.amostras / PASSADAS_ENTRE_LEITURAS_FUSIVEL;
        if bloco == 0 || bloco <= self.leitor_contadores.ultimo_bloco_disparado {
            return;
        }
        if self.leitor_contadores.estado.load(Ordering::Acquire) != LEITURA_LIVRE {
            return;
        }
        let tamanho = self.invalidas.size();
        if self
            .leitor_contadores
            .staging
            .as_ref()
            .is_none_or(|b| b.size() != tamanho)
        {
            let Ok(staging) = crate::gpu::com_escopos_de_erro(device, || {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("indireta invalidas leitura"),
                    size: tamanho,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            }) else {
                return;
            };
            self.leitor_contadores.staging = Some(staging);
        }
        let Some(staging) = self.leitor_contadores.staging.as_ref() else {
            return;
        };
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("indireta copiar contadores"),
        });
        enc.copy_buffer_to_buffer(&self.invalidas, 0, staging, 0, tamanho);
        queue.submit(Some(enc.finish()));
        self.leitor_contadores.ultimo_bloco_disparado = bloco;
        self.leitor_contadores.epoca_em_voo = self.leitor_contadores.epoca_atual;
        self.leitor_contadores.amostras_em_voo = self.amostras;
        self.leitor_contadores
            .estado
            .store(LEITURA_PENDENTE, Ordering::Release);
        let estado = Arc::clone(&self.leitor_contadores.estado);
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |res| {
                let prox = if res.is_ok() {
                    LEITURA_PRONTA
                } else {
                    LEITURA_FALHA
                };
                estado.store(prox, Ordering::Release);
            });
    }

    /// Coleta a leitura assíncrona se ela já terminou, sem bloquear o quadro.
    pub fn coletar_leitura_assincrona(&mut self) -> Option<LeituraContadoresObjeto> {
        let est = self.leitor_contadores.estado.load(Ordering::Acquire);
        if est == LEITURA_FALHA {
            self.leitor_contadores
                .estado
                .store(LEITURA_LIVRE, Ordering::Release);
            return None;
        }
        if est != LEITURA_PRONTA {
            return None;
        }
        let staging = self.leitor_contadores.staging.as_ref()?;
        let leitura = staging.slice(..).get_mapped_range().ok().map(|faixa| {
            let (contadores, total_invalidas) = decodificar_contadores_por_objeto(&faixa);
            LeituraContadoresObjeto {
                amostras: self.leitor_contadores.amostras_em_voo,
                contadores,
                total_invalidas,
            }
        });
        staging.unmap();
        self.leitor_contadores
            .estado
            .store(LEITURA_LIVRE, Ordering::Release);
        let leitura = leitura?;
        if self.leitor_contadores.epoca_em_voo != self.leitor_contadores.epoca_atual {
            return None;
        }
        self.leitor_contadores.ultima_leitura = Some(leitura.clone());
        Some(leitura)
    }

    /// Cria o buffer da amostra em curso, se ainda não existe (a primeira faixa o pede). Sem
    /// memória na placa, volta o motivo (nunca pânico).
    fn garantir_parcial(&mut self, device: &wgpu::Device) -> Result<(), String> {
        if self.parcial.is_some() {
            return Ok(());
        }
        let tamanho = self.acc.size();
        let buffer = crate::gpu::com_escopos_de_erro(device, || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("indireta amostra em curso"),
                size: tamanho,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        })?;
        self.parcial = Some(buffer);
        Ok(())
    }

    /// Zera a soma e o contador: o reinício da acumulação (a câmera, a cena, o sol... mudaram).
    pub fn zerar(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("indireta zerar"),
        });
        enc.clear_buffer(&self.acc, 0, None);
        enc.clear_buffer(&self.invalidas, 0, None);
        if let Some(p) = &self.parcial {
            enc.clear_buffer(p, 0, None);
        }
        queue.submit(Some(enc.finish()));
        self.amostras = 0;
        self.linhas_feitas = 0;
        self.leitor_contadores.epoca_atual = self.leitor_contadores.epoca_atual.wrapping_add(1);
        self.leitor_contadores.ultimo_bloco_disparado = 0;
        self.leitor_contadores.ultima_leitura = None;
    }

    /// Traz a soma para a CPU (bloqueia até a GPU terminar).
    pub fn ler(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<LeituraDoAcumulador, String> {
        let bytes = crate::leitura::ler_buffer(device, queue, &self.acc, self.acc.size())?;
        let todos: &[f32] = cast_slice(&bytes);
        let n = (self.largura * self.altura) as usize;
        let mut indireta = Vec::with_capacity(n * 3);
        let mut ceu_visivel = Vec::with_capacity(n * 3);
        for p in 0..n {
            indireta.extend_from_slice(&todos[p * 6..p * 6 + 3]);
            ceu_visivel.extend_from_slice(&todos[p * 6 + 3..p * 6 + 6]);
        }
        let inv =
            crate::leitura::ler_buffer(device, queue, &self.invalidas, self.invalidas.size())?;
        let (contadores_por_objeto, invalidas) = decodificar_contadores_por_objeto(&inv);
        Ok(LeituraDoAcumulador {
            largura: self.largura,
            altura: self.altura,
            amostras: self.amostras,
            indireta,
            ceu_visivel,
            invalidas,
            contadores_por_objeto,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Parâmetros
// ---------------------------------------------------------------------------------------------

/// O uniforme `Params` de `caminho.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ParamsGpu {
    inv_vp: [f32; 16],
    inv_vp_vista: [f32; 16],
    olho: [f32; 4],
    para_olho: [f32; 4],
    desloc: [f32; 4],
    sol_dir: [f32; 4],
    sol_lux: [f32; 4],
    dims: [u32; 4],
    cfg: [u32; 4],
    ceu: [u32; 4],
    limites: [f32; 4],
    /// Primeira linha, fim (exclusivo) e invocações por linha de grupos da fusão.
    faixa: [u32; 4],
    /// Largura e altura do G-buffer cheio e o lado do bloco de cada pixel do acumulador (1 ou 2).
    meia: [u32; 4],
}

const _: () = assert!(size_of::<ParamsGpu>() == 304);

/// O G-buffer da fase A que o compute lê (modo [`Primario::GBuffer`]).
pub struct GBufferGpu<'a> {
    /// `Depth32Float` (ligada como `texture_2d<f32>`).
    pub profundidade: &'a wgpu::TextureView,
    /// `Rgba16Float`: normal (virada para a câmera) e rugosidade.
    pub normal_rugosidade: &'a wgpu::TextureView,
    /// `Rgba16Float`: albedo (com textura) e metálico (-1 = espelho planar: não conta).
    pub base_metalico: &'a wgpu::TextureView,
    /// `Rg16Float`: a normal **geométrica** (a do triângulo, virada para a câmera) codificada em
    /// octaedro (B3b, M6): dá o lado e o viés da origem dos raios, enquanto `normal_rugosidade` (com
    /// o relevo) fica só para o sombreamento. `None` = o G-buffer não a tem (testes antigos): a
    /// normal de sombreamento faz as duas coisas, como antes do B3b.
    pub normal_geometrica: Option<&'a wgpu::TextureView>,
    /// Recorte -> mundo relativo à **origem da vista** (a inversa da `vp` da fase A).
    pub recorte_para_o_mundo: Mat4,
    /// A origem da vista (mundo, `f64`), a que a profundidade reconstruída é relativa.
    pub origem_da_vista: V3,
    /// Olho, relativo à origem da vista.
    pub olho: V3,
    /// Projeção em perspectiva (`false` = paralela).
    pub perspectiva: bool,
    /// Direção do ponto para o olho (projeção paralela).
    pub para_o_olho: V3,
    /// Tamanho do G-buffer (os pixels cheios).
    pub largura: u32,
    pub altura: u32,
    /// O lado do bloco de pixels cheios que cada pixel do acumulador traça: 1 = um caminho por
    /// pixel; 2 = **meia resolução** (o acumulador tem `⌈largura / 2⌉ × ⌈altura / 2⌉` pixels e cada
    /// um traça o ponto mais próximo da câmera do seu bloco 2 x 2; a composição reconstrói).
    pub fator: u32,
}

/// De onde vem o ponto visível de cada pixel.
pub enum Primario<'a> {
    /// O raio da câmera na BVH (como a CPU).
    Camera(&'a CameraVista),
    /// O G-buffer da fase A.
    GBuffer(&'a GBufferGpu<'a>),
}

/// O que as passadas fazem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConfigGpu {
    pub largura: u32,
    pub altura: u32,
    /// Rebatimentos, roleta, só difuso e teto de brilho: os mesmos da CPU.
    pub opcoes: OpcoesCaminho,
    /// Divide o resultado pelo albedo do ponto (só no modo do G-buffer).
    pub demodular: bool,
}

// ---------------------------------------------------------------------------------------------
// Os pipelines
// ---------------------------------------------------------------------------------------------

/// Cria o pipeline de uma entrada da passada (`caminho_gbuffer` ou `caminho_camera`) com as
/// constantes do pipeline: o grupo de trabalho (e `DOIS_BINDINGS`, que o shader não usa mais: ver `tri_em`).
///
/// `zero_initialize_workgroup_memory: false`: a pilha da travessia mora na memória de grupo e só é
/// lida depois de escrita (cada nível abaixo de `sp` foi empilhado antes), então zerá-la a cada grupo
/// seria trabalho inútil (WebGPU exige o zero; DX12 e Vulkan, com a opção, não o fazem).
fn criar_pipeline_da_passada(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    modulo: &wgpu::ShaderModule,
    entrada: &str,
    dois_bindings: bool,
    variante: VarianteDoCaminho,
) -> wgpu::ComputePipeline {
    let [x, y, niveis, privada, grupo] = variante.constantes();
    let constantes = [
        x,
        y,
        niveis,
        privada,
        grupo,
        ("DOIS_BINDINGS", f64::from(u8::from(dois_bindings))),
    ];
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entrada),
        layout: Some(layout),
        module: modulo,
        entry_point: Some(entrada),
        compilation_options: wgpu::PipelineCompilationOptions {
            constants: &constantes,
            zero_initialize_workgroup_memory: false,
        },
        cache: None,
    })
}

/// Os pipelines do caminho de luz de um dispositivo.
pub struct CaminhoGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    layout_do_pipeline: wgpu::PipelineLayout,
    /// O grupo de trabalho e a pilha dos pipelines da passada.
    variante: VarianteDoCaminho,
    /// A entrada da vista (`caminho_gbuffer`), com a BVH num binding só: a única que a compilação
    /// de produção cria (ver [`novo`](Self::novo)).
    pipeline: wgpu::ComputePipeline,
    /// A fusão da amostra em curso no acumulador (pequena: sempre criada).
    fusao: wgpu::ComputePipeline,
    layout_da_fusao: wgpu::BindGroupLayout,
    /// O módulo WGSL (as entradas de teste dele só viram pipeline sob demanda).
    modulo: wgpu::ShaderModule,
    /// As outras variantes da passada (a entrada do raio da câmera, a BVH em dois bindings),
    /// compiladas quando alguém as pede: `(entrada, dois bindings, pipeline ou o motivo da recusa)`.
    /// A recusa do driver também fica guardada (M3 do PR 51): sem isso a vista recompilaria, e o
    /// FXC do DX12 leva segundos, a cada quadro.
    outras_variantes: Mutex<OutrasVariantes>,
    pipelines_de_teste: Mutex<Vec<(&'static str, wgpu::ComputePipeline)>>,
    uniformes: wgpu::Buffer,
    /// Texturas de 1 x 1 para o modo da câmera (o layout pede as três).
    vazia_prof: wgpu::TextureView,
    vazia_cor: wgpu::TextureView,
    /// Latência, em nanossegundos **por passada**, da última leva (medida por
    /// `on_submitted_work_done`). **Não é o custo de GPU**: o callback só roda num `submit`
    /// depois de a GPU terminar, então a medida inclui a espera até o `submit` seguinte. Vale só
    /// como limite superior do custo (ver `orcamento`).
    ultima_duracao_ns: Arc<AtomicU64>,
    /// A consulta de tempo da GPU (`TIMESTAMP_QUERY`), se o dispositivo a tem.
    medidor: Option<MedidorDeGpu>,
    /// Liga e desliga o uso do `medidor` (a bancada compara as duas políticas; os testes simulam a
    /// placa sem a feature).
    usar_timestamp: AtomicBool,
    /// A placa recusou o `timestamp_writes` (validação ou erro interno do driver): o medidor não
    /// volta a ser usado, mesmo que alguém peça (a vista pede a cada quadro).
    timestamp_recusado: AtomicBool,
}

impl CaminhoGpu {
    /// Cria o pipeline do caminho de luz. `Err` se o dispositivo não tem compute ou se a placa
    /// recusa o WGSL (validação, erro **interno** do compilador do backend, que é o que o FXC/DXC
    /// ou o GLSL devolvem, ou falta de memória): nunca pânico, o chamador desliga a luz indireta.
    ///
    /// Só o pipeline de produção é criado aqui; os das entradas de teste (`executar_*`) são
    /// compilados sob demanda ([`pipeline_de_teste`](Self::pipeline_de_teste)).
    pub fn novo(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Self, ErroDeEnvio> {
        Self::novo_com(device, queue, VarianteDoCaminho::em_uso())
    }

    /// Como [`novo`](Self::novo), com a variante do shader (grupo de trabalho e pilha) dada.
    pub fn novo_com(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        variante: VarianteDoCaminho,
    ) -> Result<Self, ErroDeEnvio> {
        if !crate::realista::compat::limites_servem_a_indireta(&device.limits()) {
            return Err(ErroDeEnvio::SemCompute(
                "o dispositivo foi aberto sem compute nem armazenamento suficientes".into(),
            ));
        }
        protegido(device, || Ok(Self::criar(device, queue, variante))).map_err(|e| match e {
            ErroDeEnvio::Recusado(m) => {
                ErroDeEnvio::Recusado(format!("o compute da luz indireta foi recusado: {m}"))
            }
            outro => outro,
        })
    }

    fn criar(device: &wgpu::Device, queue: &wgpu::Queue, variante: VarianteDoCaminho) -> Self {
        let modulo = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("caminho de luz"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(SHADER)),
        });
        let armazenamento = |binding: u32, somente_leitura: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage {
                    read_only: somente_leitura,
                },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let textura = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("caminho de luz"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: NonZeroU64::new(size_of::<ParamsGpu>() as u64),
                    },
                    count: None,
                },
                armazenamento(1, true),
                armazenamento(2, true),
                armazenamento(3, true),
                armazenamento(4, true),
                armazenamento(5, true),
                armazenamento(6, false),
                armazenamento(7, false),
                textura(8),
                textura(9),
                textura(10),
                textura(15),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("caminho de luz"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline =
            criar_pipeline_da_passada(device, &pl, &modulo, "caminho_gbuffer", false, variante);
        let layout_da_fusao = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("caminho de luz fusao"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: NonZeroU64::new(size_of::<ParamsGpu>() as u64),
                    },
                    count: None,
                },
                armazenamento(6, false),
                armazenamento(14, false),
            ],
        });
        let pl_fusao = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("caminho de luz fusao"),
            bind_group_layouts: &[Some(&layout_da_fusao)],
            immediate_size: 0,
        });
        let fusao = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("fundir"),
            layout: Some(&pl_fusao),
            module: &modulo,
            entry_point: Some("fundir"),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniformes = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("indireta uniformes"),
            size: PASSO_DO_UNIFORME * (u64::from(PASSADAS_POR_COMANDO) + 2),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vazia = |formato| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("indireta vazia"),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: formato,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        CaminhoGpu {
            device: device.clone(),
            queue: queue.clone(),
            layout,
            layout_do_pipeline: pl,
            variante,
            pipeline,
            fusao,
            layout_da_fusao,
            modulo,
            outras_variantes: Mutex::new(Vec::new()),
            pipelines_de_teste: Mutex::new(Vec::new()),
            uniformes,
            vazia_prof: vazia(wgpu::TextureFormat::Depth32Float),
            vazia_cor: vazia(wgpu::TextureFormat::Rgba16Float),
            ultima_duracao_ns: Arc::new(AtomicU64::new(0)),
            medidor: MedidorDeGpu::novo(device, queue),
            usar_timestamp: AtomicBool::new(true),
            timestamp_recusado: AtomicBool::new(false),
        }
    }

    /// O pipeline de uma entrada de teste do WGSL (`hash_teste`, `raios_teste`, ...), compilado
    /// na primeira vez que se pede (fora do caminho de produção: custo e superfície de falha só
    /// existem nos testes e na bancada).
    fn pipeline_de_teste(&self, ponto: &'static str) -> Result<wgpu::ComputePipeline, String> {
        let mut guardados = self
            .pipelines_de_teste
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = guardados.iter().find(|(nome, _)| *nome == ponto) {
            return Ok(p.clone());
        }
        let p = crate::gpu::com_escopos_de_erro(&self.device, || {
            self.device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(ponto),
                    layout: None,
                    module: &self.modulo,
                    entry_point: Some(ponto),
                    // As mesmas constantes (grupo e pilha) e a mesma memória de grupo sem zerar do
                    // pipeline de produção: o teste da travessia exercita a variante em uso.
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &self.variante.constantes(),
                        zero_initialize_workgroup_memory: false,
                    },
                    cache: None,
                })
        })?;
        guardados.push((ponto, p.clone()));
        Ok(p)
    }

    /// Quantas variantes além da de produção (o raio da câmera, a BVH em dois bindings) já foram
    /// compiladas: a vista não usa nenhuma, então em produção é 0.
    pub fn variantes_extras_compiladas(&self) -> usize {
        self.outras_variantes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(_, _, p)| p.is_ok())
            .count()
    }

    /// Quantos pipelines de teste já foram compilados (produção: 0).
    pub fn pipelines_de_teste_compilados(&self) -> usize {
        self.pipelines_de_teste
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    /// A latência (ms) **por passada** da última leva, vista pelo callback `on_submitted_work_done`
    /// (0 antes da primeira). É um limite superior do custo, não o custo (ver o campo).
    pub fn ultima_duracao_ms(&self) -> f64 {
        self.ultima_duracao_ns.load(Ordering::Relaxed) as f64 / 1.0e6
    }

    /// O medidor, se existe, está ligado e a placa não o recusou.
    fn medidor_em_uso(&self) -> Option<&MedidorDeGpu> {
        self.medidor
            .as_ref()
            .filter(|_| self.usar_timestamp.load(Ordering::Relaxed))
            .filter(|_| !self.timestamp_recusado.load(Ordering::Relaxed))
    }

    /// O dispositivo tem consulta de tempo e ela está em uso.
    pub fn mede_por_timestamp(&self) -> bool {
        self.medidor_em_uso().is_some()
    }

    /// A placa recusou a consulta de tempo e ela saiu de uso para sempre.
    pub fn timestamp_foi_recusado(&self) -> bool {
        self.timestamp_recusado.load(Ordering::Relaxed)
    }

    /// Faz o próximo comando com medida escrever fora do `QuerySet`, o que a validação recusa. Só
    /// para os testes do caminho de recusa (a placa que não aceita o `timestamp_writes`).
    #[cfg(feature = "exemplos")]
    pub fn provocar_recusa_do_timestamp(&self) {
        if let Some(m) = &self.medidor {
            m.provocar_erro_no_proximo_comando();
        }
    }

    /// Como [`provocar_recusa_do_timestamp`](Self::provocar_recusa_do_timestamp), mas no `n`-ésimo
    /// comando daqui em diante (1 = o próximo): com `n = 2` o primeiro passa e o segundo é recusado.
    #[cfg(feature = "exemplos")]
    pub fn provocar_recusa_do_timestamp_no_comando(&self, n: u32) {
        if let Some(m) = &self.medidor {
            m.provocar_erro_no_comando(n);
        }
    }

    /// O dispositivo foi aberto com `TIMESTAMP_QUERY` (e o medidor saiu).
    pub fn tem_timestamp(&self) -> bool {
        self.medidor.is_some()
    }

    /// Liga ou desliga a consulta de tempo (desligada, o caminho se comporta como numa placa sem a
    /// feature). Serve à bancada, que compara as duas políticas, e aos testes.
    pub fn definir_uso_do_timestamp(&self, usar: bool) {
        self.usar_timestamp.store(usar, Ordering::Relaxed);
        if !usar && let Some(m) = &self.medidor {
            m.esquecer();
        }
    }

    /// O custo de **uma** passada na GPU (ms), pela consulta de tempo: a última medida que já
    /// pôde ser lida (não espera a GPU). `None` sem a feature, com ela desligada ou antes da
    /// primeira medida chegar.
    pub fn ms_por_passada_da_gpu(&self) -> Option<f64> {
        self.medidor_em_uso()?.ms_por_passada()
    }

    /// Medidas de timestamp válidas e descartadas até agora `(válidas, descartadas)`.
    pub fn contagens_do_timestamp(&self) -> (u64, u64) {
        self.medidor
            .as_ref()
            .map_or((0, 0), MedidorDeGpu::contagens)
    }

    fn parametros(
        &self,
        bvh: &BvhNaGpu,
        fontes: &FontesNaGpu,
        cfg: &ConfigGpu,
        primario: &Primario<'_>,
    ) -> ParamsGpu {
        let mut p = ParamsGpu::zeroed();
        let o = &cfg.opcoes;
        let mut flags = u32::from(o.so_difuso);
        p.desloc = [0.0, 0.0, 0.0, bvh.vies_mm];
        match primario {
            Primario::Camera(camera) => {
                let aspecto = f64::from(cfg.largura.max(1)) / f64::from(cfg.altura.max(1));
                if let Some(inv) =
                    inversa(&camera.matriz_visao_projecao_relativa(bvh.origem, aspecto))
                {
                    p.inv_vp = para_f32(&inv);
                }
                let olho = [
                    camera.olho[0] - bvh.origem[0],
                    camera.olho[1] - bvh.origem[1],
                    camera.olho[2] - bvh.origem[2],
                ];
                p.olho = [olho[0] as f32, olho[1] as f32, olho[2] as f32, 1.0];
            }
            Primario::GBuffer(g) => {
                flags |= 2;
                if cfg.demodular {
                    flags |= 4;
                }
                p.inv_vp_vista = para_f32(&g.recorte_para_o_mundo);
                let d = [
                    g.origem_da_vista[0] - bvh.origem[0],
                    g.origem_da_vista[1] - bvh.origem[1],
                    g.origem_da_vista[2] - bvh.origem[2],
                ];
                p.desloc = [d[0] as f32, d[1] as f32, d[2] as f32, bvh.vies_mm];
                p.olho = [
                    (g.olho[0] + d[0]) as f32,
                    (g.olho[1] + d[1]) as f32,
                    (g.olho[2] + d[2]) as f32,
                    f32::from(g.perspectiva),
                ];
                p.para_olho = [
                    g.para_o_olho[0] as f32,
                    g.para_o_olho[1] as f32,
                    g.para_o_olho[2] as f32,
                    0.0,
                ];
            }
        }
        if let Some(s) = &fontes.sol {
            p.sol_dir = [s.direcao[0], s.direcao[1], s.direcao[2], 1.0];
            p.sol_lux = [s.lux[0], s.lux[1], s.lux[2], s.cos_raio];
        }
        // Bit 8: o G-buffer tem a normal geométrica (M6).
        if matches!(primario, Primario::GBuffer(g) if g.normal_geometrica.is_some()) {
            flags |= 8;
        }
        p.dims = [cfg.largura, cfg.altura, 0, fontes.n_luzes];
        p.meia = match primario {
            Primario::GBuffer(g) => [g.largura, g.altura, g.fator.clamp(1, 2), 0],
            Primario::Camera(_) => [cfg.largura, cfg.altura, 1, 0],
        };
        p.cfg = [
            o.rebatimentos.clamp(1, 8),
            o.roleta_a_partir_de.max(1),
            flags,
            bvh.n_a,
        ];
        p.ceu = [
            fontes.largura_do_ceu,
            fontes.altura_do_ceu,
            fontes.largura_do_ceu * fontes.altura_do_ceu,
            bvh.n_nos,
        ];
        p.limites = [
            // Sem teto: `f32::MAX` (a luminância nunca passa, e o infinito não vai ao uniforme).
            o.teto_de_brilho.unwrap_or(f32::MAX).clamp(0.0, f32::MAX),
            VIES_RELATIVO_DO_GBUFFER,
            o.teto_a_partir_do_rebatimento.max(1) as f32,
            // Os candidatos da escolha da luz artificial (B3b).
            o.candidatos_de_luz.clamp(1, CANDIDATOS_DE_LUZ_MAXIMOS) as f32,
        ];
        p
    }

    /// A BVH cabe na pilha da variante em uso? (Uma pilha rasa estouraria sem erro e daria acertos
    /// errados: o envio já recusa a BVH funda demais para a variante do ambiente, e esta conferência
    /// vale para quem criou o caminho com outra variante.)
    fn confere_a_pilha(&self, bvh: &BvhNaGpu) -> Result<(), String> {
        let niveis = self.variante.pilha.niveis();
        if bvh.profundidade > niveis {
            return Err(format!(
                "a BVH tem {} níveis e a pilha `{}` da travessia guarda {niveis}: monte uma BVH menor",
                bvh.profundidade,
                self.variante.pilha.nome()
            ));
        }
        Ok(())
    }

    /// O pipeline do modo `primario` com a BVH `bvh`: o de produção (`caminho_gbuffer`, num binding
    /// só) já existe; as outras variantes (o raio da câmera, a BVH dividida) são compiladas na
    /// primeira vez que se pedem, **na thread de quem pede** (testes, bancada e o raro caso da BVH
    /// em dois bindings).
    fn pipeline_da_passada(
        &self,
        primario: &Primario<'_>,
        bvh: &BvhNaGpu,
    ) -> Result<wgpu::ComputePipeline, String> {
        let dividido = matches!(bvh.plano, PlanoDeBindings::Dividido { .. });
        let entrada = match primario {
            Primario::GBuffer(_) => "caminho_gbuffer",
            Primario::Camera(_) => "caminho_camera",
        };
        if entrada == "caminho_gbuffer" && !dividido {
            return Ok(self.pipeline.clone());
        }
        let mut guardados = self
            .outras_variantes
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, p)) = guardados
            .iter()
            .find(|(e, d, _)| *e == entrada && *d == dividido)
        {
            return p.clone();
        }
        let p = crate::gpu::com_escopos_de_erro(&self.device, || {
            criar_pipeline_da_passada(
                &self.device,
                &self.layout_do_pipeline,
                &self.modulo,
                entrada,
                dividido,
                self.variante,
            )
        });
        guardados.push((entrada, dividido, p.clone()));
        p
    }

    /// Soma `passadas` amostras (1 por pixel cada) ao acumulador. O resultado de cada pixel só
    /// depende de `(pixel, número da amostra)`: duas levas de 2 dão o mesmo que uma de 4.
    ///
    /// Com uma amostra **em curso** (faixas já feitas e ainda não fundidas), as `passadas × altura`
    /// linhas começam onde ela parou: ela se completa, vêm as seguintes e a última fica
    /// pela metade (M8 do PR 51). O `amostras()` sobe as mesmas `passadas`, e o que sobra é uma
    /// nova amostra em curso. Para amostras inteiras, chame sem faixa pendente (como os testes e a
    /// bancada) ou use [`acumular_linhas`](Self::acumular_linhas).
    pub fn acumular(
        &self,
        bvh: &BvhNaGpu,
        fontes: &FontesNaGpu,
        acc: &mut AcumuladorGpu,
        cfg: &ConfigGpu,
        primario: &Primario<'_>,
        passadas: u32,
    ) -> Result<(), String> {
        let linhas = passadas.saturating_mul(acc.altura.max(1));
        self.acumular_linhas(bvh, fontes, acc, cfg, primario, linhas)
    }

    /// Soma `linhas` linhas de amostras ao acumulador, a partir de onde a amostra em curso parou
    /// (B3). Uma amostra inteira são `acc.altura` linhas: com `linhas = n × altura` e nenhuma
    /// amostra em curso são `n` passadas inteiras, como em [`acumular`](Self::acumular). Com menos,
    /// a passada vira **faixas**: as linhas vão para a amostra em curso (`parcial`) e, quando a
    /// última linha da amostra fica pronta, a fusão a soma ao acumulador. Cada `(pixel, amostra)`
    /// dá o mesmo número que numa passada inteira, e [`AcumuladorGpu::amostras`] só conta amostras
    /// completas.
    ///
    /// Os comandos têm até [`OPERACOES_POR_COMANDO`] operações; o estado (`amostras`,
    /// `linhas_feitas`) só avança depois de cada comando passar pelos escopos de erro.
    pub fn acumular_linhas(
        &self,
        bvh: &BvhNaGpu,
        fontes: &FontesNaGpu,
        acc: &mut AcumuladorGpu,
        cfg: &ConfigGpu,
        primario: &Primario<'_>,
        linhas: u32,
    ) -> Result<(), String> {
        if (cfg.largura, cfg.altura) != (acc.largura, acc.altura) {
            return Err("o acumulador tem outro tamanho".into());
        }
        if let Primario::GBuffer(g) = primario {
            let f = g.fator.clamp(1, 2);
            if (g.largura.div_ceil(f), g.altura.div_ceil(f)) != (acc.largura, acc.altura) {
                return Err(
                    "o acumulador não tem o tamanho do G-buffer na resolução pedida".into(),
                );
            }
        }
        self.confere_a_pilha(bvh)?;
        acc.garantir_objetos(&self.device, bvh.maior_id_objeto)?;
        if linhas == 0 {
            return Ok(());
        }
        let altura = acc.altura.max(1);
        let pipeline = self.pipeline_da_passada(primario, bvh)?;
        let base = self.parametros(bvh, fontes, cfg, primario);
        let (prof, normal, cor, geometrica) = match primario {
            Primario::GBuffer(g) => (
                g.profundidade,
                g.normal_rugosidade,
                g.base_metalico,
                g.normal_geometrica.unwrap_or(&self.vazia_cor),
            ),
            Primario::Camera(_) => (
                &self.vazia_prof,
                &self.vazia_cor,
                &self.vazia_cor,
                &self.vazia_cor,
            ),
        };
        let uniforme = wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &self.uniformes,
            offset: 0,
            size: NonZeroU64::new(size_of::<ParamsGpu>() as u64),
        });
        let invalidas = acc.invalidas.clone();
        // O grupo de uma passada inteira escreve no acumulador; o das faixas, na amostra em curso.
        let grupo_de = |destino: &wgpu::Buffer| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("caminho de luz"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniforme.clone(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: bvh.nos.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: bvh.tris_a.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: bvh.tris_b.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: bvh.materiais.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: fontes.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: destino.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: invalidas.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: wgpu::BindingResource::TextureView(prof),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: wgpu::BindingResource::TextureView(normal),
                    },
                    wgpu::BindGroupEntry {
                        binding: 10,
                        resource: wgpu::BindingResource::TextureView(cor),
                    },
                    wgpu::BindGroupEntry {
                        binding: 15,
                        resource: wgpu::BindingResource::TextureView(geometrica),
                    },
                ],
            })
        };
        let buffer_do_acumulador = acc.acc.clone();
        // O bind group da passada inteira só nasce quando alguma passada inteira o pede (M9).
        let mut grupo_inteiro: Option<wgpu::BindGroup> = None;
        let mut grupo_das_faixas: Option<wgpu::BindGroup> = None;
        let mut grupo_da_fusao: Option<wgpu::BindGroup> = None;
        let (grupo_x, grupo_y) = self.variante.grupo;
        let gx = cfg.largura.div_ceil(grupo_x);
        let medidor = self.medidor_em_uso();

        let (mut amostra, mut feitas, mut restante) = (acc.amostras, acc.linhas_feitas, linhas);
        while restante > 0 {
            // As operações do próximo comando, simuladas sobre uma cópia do estado.
            let mut ops: Vec<Operacao> = Vec::new();
            let (mut a2, mut f2, mut r2, mut linhas_do_comando) = (amostra, feitas, restante, 0u32);
            while r2 > 0 && ops.len() < OPERACOES_POR_COMANDO {
                if f2 == 0 && r2 >= altura {
                    ops.push(Operacao::Passada { amostra: a2 });
                    a2 += 1;
                    r2 -= altura;
                    linhas_do_comando += altura;
                } else {
                    let n = r2.min(altura - f2);
                    ops.push(Operacao::Faixa {
                        amostra: a2,
                        y0: f2,
                        y1: f2 + n,
                    });
                    f2 += n;
                    r2 -= n;
                    linhas_do_comando += n;
                    if f2 == altura {
                        ops.push(Operacao::Fundir);
                        a2 += 1;
                        f2 = 0;
                    }
                }
            }
            if grupo_inteiro.is_none() && ops.iter().any(|o| matches!(o, Operacao::Passada { .. }))
            {
                grupo_inteiro = Some(grupo_de(&buffer_do_acumulador));
            }
            // A amostra em curso só existe (e só ocupa memória) quando há faixas.
            if ops
                .iter()
                .any(|o| matches!(o, Operacao::Faixa { .. } | Operacao::Fundir))
            {
                acc.garantir_parcial(&self.device)?;
                if grupo_das_faixas.is_none()
                    && let Some(parcial) = acc.parcial.as_ref()
                {
                    grupo_das_faixas = Some(grupo_de(parcial));
                    grupo_da_fusao =
                        Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("caminho de luz fusao"),
                            layout: &self.layout_da_fusao,
                            entries: &[
                                wgpu::BindGroupEntry {
                                    binding: 0,
                                    resource: uniforme.clone(),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 6,
                                    resource: buffer_do_acumulador.as_entire_binding(),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 14,
                                    resource: parcial.as_entire_binding(),
                                },
                            ],
                        }));
                }
            }
            let grupos_da_fusao = (acc.largura * acc.altura * 6)
                .div_ceil(INVOCACOES_DA_FUSAO)
                .max(1);
            let fusao_gx = grupos_da_fusao.min(GRUPOS_DA_FUSAO_POR_LINHA);
            let fusao_gy = grupos_da_fusao.div_ceil(GRUPOS_DA_FUSAO_POR_LINHA);

            let um_comando = || {
                for (i, op) in ops.iter().enumerate() {
                    let mut p = base;
                    match *op {
                        Operacao::Passada { amostra } => {
                            p.dims[2] = amostra;
                            p.faixa = [0, altura, 0, 0];
                        }
                        Operacao::Faixa { amostra, y0, y1 } => {
                            p.dims[2] = amostra;
                            p.faixa = [y0, y1, 0, 0];
                        }
                        Operacao::Fundir => {
                            p.faixa = [0, altura, fusao_gx, 0];
                        }
                    }
                    self.queue.write_buffer(
                        &self.uniformes,
                        i as u64 * PASSO_DO_UNIFORME,
                        bytemuck::bytes_of(&p),
                    );
                }
                // Um slot do medidor, se houver livre: o comando segue sem medida se não houver. A
                // medida é em passadas equivalentes (`linhas / altura`), não em operações.
                let reserva = medidor.and_then(|m| m.reservar_linhas(linhas_do_comando, altura));
                let mut enc = self
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("caminho de luz"),
                    });
                {
                    let mut c = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("caminho de luz"),
                        timestamp_writes: reserva.zip(medidor).map(|(r, m)| m.escritas(r)),
                    });
                    for (i, op) in ops.iter().enumerate() {
                        let desloc = (i as u64 * PASSO_DO_UNIFORME) as u32;
                        match op {
                            Operacao::Passada { .. } => {
                                if let Some(g) = grupo_inteiro.as_ref() {
                                    c.set_pipeline(&pipeline);
                                    c.set_bind_group(0, g, &[desloc]);
                                    c.dispatch_workgroups(gx, altura.div_ceil(grupo_y), 1);
                                }
                            }
                            Operacao::Faixa { y0, y1, .. } => {
                                if let Some(g) = grupo_das_faixas.as_ref() {
                                    c.set_pipeline(&pipeline);
                                    c.set_bind_group(0, g, &[desloc]);
                                    c.dispatch_workgroups(gx, (y1 - y0).div_ceil(grupo_y), 1);
                                }
                            }
                            Operacao::Fundir => {
                                if let Some(g) = grupo_da_fusao.as_ref() {
                                    c.set_pipeline(&self.fusao);
                                    c.set_bind_group(0, g, &[desloc]);
                                    c.dispatch_workgroups(fusao_gx, fusao_gy, 1);
                                }
                            }
                        }
                    }
                }
                if let Some((r, m)) = reserva.zip(medidor) {
                    m.resolver(&mut enc, r);
                }
                let inicio = Instant::now();
                self.queue.submit(Some(enc.finish()));
                if let Some((r, m)) = reserva.zip(medidor) {
                    m.pedir_leitura(r);
                }
                let medida = Arc::clone(&self.ultima_duracao_ns);
                // Passadas equivalentes do comando (uma faixa é uma fração de passada).
                let equivalentes = f64::from(linhas_do_comando) / f64::from(altura);
                self.queue.on_submitted_work_done(move || {
                    medida.store(
                        (inicio.elapsed().as_nanos() as f64 / equivalentes.max(1e-9)) as u64,
                        Ordering::Relaxed,
                    );
                });
            };
            match medidor {
                // Com a consulta de tempo cada comando vai dentro dos escopos de erro: se a placa
                // recusar o `timestamp_writes` (validação ou erro interno do driver), o medidor sai
                // de uso para sempre e a vista segue com a política sem timestamp, sem pânico. O
                // escopo é **por comando** (M2 do PR 45): as amostras dos comandos que já passaram
                // entram na conta, e as do comando recusado não.
                Some(m) => {
                    if let Err(e) = crate::gpu::com_escopos_de_erro(&self.device, um_comando) {
                        self.timestamp_recusado.store(true, Ordering::Relaxed);
                        m.esquecer();
                        return Err(format!(
                            "a consulta de tempo da GPU foi recusada e saiu de uso: {e}"
                        ));
                    }
                }
                None => um_comando(),
            }
            // Só depois de o comando passar: a amostra e as linhas feitas avançam.
            acc.amostras = a2;
            acc.linhas_feitas = f2;
            amostra = a2;
            feitas = f2;
            restante = r2;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------------------------
    // Entradas de teste
    // -----------------------------------------------------------------------------------------

    fn buffer_de_entrada<T: Pod>(&self, dados: &[T]) -> wgpu::Buffer {
        buffer_com(&self.device, "teste entrada", dados, 16).expect("buffer de teste")
    }

    fn buffer_de_saida(&self, bytes: u64) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("teste saida"),
            size: bytes.max(16),
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn rodar_de_teste(
        &self,
        pipeline: &wgpu::ComputePipeline,
        entradas: &[wgpu::BindGroupEntry<'_>],
        itens: u32,
        saida: &wgpu::Buffer,
    ) -> Result<Vec<u8>, String> {
        let grupo = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("teste"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: entradas,
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("teste"),
            });
        {
            let mut c = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("teste"),
                timestamp_writes: None,
            });
            c.set_pipeline(pipeline);
            c.set_bind_group(0, &grupo, &[]);
            c.dispatch_workgroups(itens.div_ceil(8), 1, 1);
        }
        self.queue.submit(Some(enc.finish()));
        crate::leitura::ler_buffer(&self.device, &self.queue, saida, saida.size())
    }

    /// O `pcg4d` e o número em `[0, 1)` de cada entrada, calculados na GPU. A saída de cada entrada
    /// é `(pcg4d, bits do f32 de aleatorio(x, y, z, w))`.
    pub fn executar_hash(&self, entradas: &[[u32; 4]]) -> Result<Vec<([u32; 4], u32)>, String> {
        let pipeline = self.pipeline_de_teste("hash_teste")?;
        let ent = self.buffer_de_entrada(entradas);
        let saida = self.buffer_de_saida(entradas.len() as u64 * 32);
        let bytes = self.rodar_de_teste(
            &pipeline,
            &[
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: saida.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: ent.as_entire_binding(),
                },
            ],
            entradas.len() as u32,
            &saida,
        )?;
        let v: &[u32] = cast_slice(&bytes);
        Ok((0..entradas.len())
            .map(|i| {
                (
                    [v[8 * i], v[8 * i + 1], v[8 * i + 2], v[8 * i + 3]],
                    v[8 * i + 4],
                )
            })
            .collect())
    }

    /// A travessia da BVH na GPU para cada raio `(origem, direção, t_max, qualquer)`. O vidro é um
    /// triângulo como outro qualquer (a geometria pura; o raio de sombra do caminho é
    /// [`executar_sombras`](Self::executar_sombras)).
    pub fn executar_raios(
        &self,
        bvh: &BvhNaGpu,
        raios: &[([f32; 3], [f32; 3], f32, bool)],
    ) -> Result<Vec<RespostaDeRaio>, String> {
        let modos: Vec<_> = raios
            .iter()
            .map(|(o, d, t, q)| (*o, *d, *t, if *q { 1.0 } else { 0.0 }))
            .collect();
        self.executar_raios_no_modo(bvh, &modos)
    }

    /// O raio de sombra do caminho de luz na GPU (B3b), para cada `(origem, direção, t_max)`: a
    /// transmissão acumulada das vidraças e o triângulo opaco que o parou (`None` se a luz passa).
    /// A conta é `BvhPlana::sombra` da CPU.
    #[allow(clippy::type_complexity)]
    pub fn executar_sombras(
        &self,
        bvh: &BvhNaGpu,
        raios: &[([f32; 3], [f32; 3], f32)],
    ) -> Result<Vec<([f32; 3], Option<u32>)>, String> {
        let modos: Vec<_> = raios.iter().map(|(o, d, t)| (*o, *d, *t, 2.0)).collect();
        Ok(self
            .executar_raios_no_modo(bvh, &modos)?
            .into_iter()
            .map(|r| ([r.t, r.u, r.v], r.triangulo))
            .collect())
    }

    /// `modo` (o `w` da direção): 0 = o mais perto, 1 = qualquer, 2 = sombra (o vidro multiplica; a
    /// resposta traz a transmissão em `t`, `u` e `v`).
    fn executar_raios_no_modo(
        &self,
        bvh: &BvhNaGpu,
        raios: &[([f32; 3], [f32; 3], f32, f32)],
    ) -> Result<Vec<RespostaDeRaio>, String> {
        self.confere_a_pilha(bvh)?;
        let mut dados: Vec<[f32; 4]> = Vec::with_capacity(raios.len() * 2);
        for (o, d, t, q) in raios {
            dados.push([o[0], o[1], o[2], *t]);
            dados.push([d[0], d[1], d[2], *q]);
        }
        let pipeline = self.pipeline_de_teste("raios_teste")?;
        let ent = self.buffer_de_entrada(&dados);
        let saida = self.buffer_de_saida(raios.len() as u64 * 16);
        let mut p = ParamsGpu::zeroed();
        p.cfg[3] = bvh.n_a;
        p.ceu[3] = bvh.n_nos;
        self.queue
            .write_buffer(&self.uniformes, 0, bytemuck::bytes_of(&p));
        let bytes = self.rodar_de_teste(
            &pipeline,
            &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniformes,
                        offset: 0,
                        size: NonZeroU64::new(size_of::<ParamsGpu>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: bvh.nos.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: bvh.tris_a.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: bvh.tris_b.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: bvh.materiais.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: saida.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: ent.as_entire_binding(),
                },
            ],
            raios.len() as u32,
            &saida,
        )?;
        let v: &[u32] = cast_slice(&bytes);
        Ok((0..raios.len())
            .map(|i| RespostaDeRaio {
                t: f32::from_bits(v[4 * i]),
                triangulo: (v[4 * i + 1] != u32::MAX).then_some(v[4 * i + 1]),
                u: f32::from_bits(v[4 * i + 2]),
                v: f32::from_bits(v[4 * i + 3]),
            })
            .collect())
    }

    /// A base ortonormal e as direções sorteadas para cada `(n, u1, u2, alfa)`:
    /// `(tangente, bitangente, cosseno, meio-vetor GGX)`.
    #[allow(clippy::type_complexity)]
    pub fn executar_amostragem(
        &self,
        entradas: &[([f32; 3], [f32; 3])],
    ) -> Result<Vec<[[f32; 3]; 4]>, String> {
        let mut dados: Vec<[f32; 4]> = Vec::with_capacity(entradas.len() * 2);
        for (n, q) in entradas {
            dados.push([n[0], n[1], n[2], 0.0]);
            dados.push([q[0], q[1], q[2], 0.0]);
        }
        let pipeline = self.pipeline_de_teste("amostragem_teste")?;
        let ent = self.buffer_de_entrada(&dados);
        let saida = self.buffer_de_saida(entradas.len() as u64 * 64);
        let bytes = self.rodar_de_teste(
            &pipeline,
            &[
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: saida.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: ent.as_entire_binding(),
                },
            ],
            entradas.len() as u32,
            &saida,
        )?;
        let v: &[f32] = cast_slice(&bytes);
        Ok((0..entradas.len())
            .map(|i| {
                let t = |k: usize| {
                    [
                        v[16 * i + 4 * k],
                        v[16 * i + 4 * k + 1],
                        v[16 * i + 4 * k + 2],
                    ]
                };
                [t(0), t(1), t(2), t(3)]
            })
            .collect())
    }

    /// A luz que a GPU escolhe por reservatório (ver `escolher_a_luz` no WGSL) para cada consulta
    /// `((pixel, amostra, rebatimento, candidato), ponto, normal)`: `(índice da luz, peso, soma dos
    /// pesos)`, ou `None` se nenhuma luz tem peso. Só para os testes: compara a **escolha** (um
    /// inteiro) com a de `caminho::escolher_luzes_do_ponto`, com as mesmas dimensões do sorteio.
    #[allow(clippy::type_complexity)]
    pub fn executar_escolhas_de_luz(
        &self,
        fontes: &FontesNaGpu,
        consultas: &[([u32; 4], [f32; 3], [f32; 3])],
    ) -> Result<Vec<Option<(u32, f32, f32)>>, String> {
        let inteiros: Vec<[u32; 4]> = consultas.iter().map(|(q, _, _)| *q).collect();
        let pontos: Vec<[f32; 4]> = consultas
            .iter()
            .flat_map(|(_, p, n)| [[p[0], p[1], p[2], 0.0], [n[0], n[1], n[2], 0.0]])
            .collect();
        let pipeline = self.pipeline_de_teste("escolha_de_luz_teste")?;
        let ent_u = self.buffer_de_entrada(&inteiros);
        let ent_f = self.buffer_de_entrada(&pontos);
        let saida = self.buffer_de_saida(consultas.len() as u64 * 16);
        let mut p = ParamsGpu::zeroed();
        p.dims[3] = fontes.n_luzes;
        p.ceu = [
            fontes.largura_do_ceu,
            fontes.altura_do_ceu,
            fontes.largura_do_ceu * fontes.altura_do_ceu,
            0,
        ];
        self.queue
            .write_buffer(&self.uniformes, 0, bytemuck::bytes_of(&p));
        let bytes = self.rodar_de_teste(
            &pipeline,
            &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniformes,
                        offset: 0,
                        size: NonZeroU64::new(size_of::<ParamsGpu>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: fontes.buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: saida.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: ent_u.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: ent_f.as_entire_binding(),
                },
            ],
            consultas.len() as u32,
            &saida,
        )?;
        let v: &[u32] = cast_slice(&bytes);
        Ok((0..consultas.len())
            .map(|i| {
                (v[4 * i] != SEM_ESCOLHA).then(|| {
                    (
                        v[4 * i],
                        f32::from_bits(v[4 * i + 1]),
                        f32::from_bits(v[4 * i + 2]),
                    )
                })
            })
            .collect())
    }

    /// A radiância do céu (tabela bilinear) em cada direção.
    pub fn executar_ceu(
        &self,
        fontes: &FontesNaGpu,
        direcoes: &[[f32; 3]],
    ) -> Result<Vec<[f32; 3]>, String> {
        let dados: Vec<[f32; 4]> = direcoes.iter().map(|d| [d[0], d[1], d[2], 0.0]).collect();
        let pipeline = self.pipeline_de_teste("ceu_teste")?;
        let ent = self.buffer_de_entrada(&dados);
        let saida = self.buffer_de_saida(direcoes.len() as u64 * 16);
        let mut p = ParamsGpu::zeroed();
        p.ceu = [
            fontes.largura_do_ceu,
            fontes.altura_do_ceu,
            fontes.largura_do_ceu * fontes.altura_do_ceu,
            0,
        ];
        self.queue
            .write_buffer(&self.uniformes, 0, bytemuck::bytes_of(&p));
        let bytes = self.rodar_de_teste(
            &pipeline,
            &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniformes,
                        offset: 0,
                        size: NonZeroU64::new(size_of::<ParamsGpu>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: fontes.buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: saida.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: ent.as_entire_binding(),
                },
            ],
            direcoes.len() as u32,
            &saida,
        )?;
        let v: &[f32] = cast_slice(&bytes);
        Ok((0..direcoes.len())
            .map(|i| [v[4 * i], v[4 * i + 1], v[4 * i + 2]])
            .collect())
    }
}

/// Uma operação de um comando de passadas (um slot do uniforme cada).
#[derive(Clone, Copy, Debug)]
enum Operacao {
    /// Uma passada inteira (todas as linhas) da amostra, direto no acumulador.
    Passada { amostra: u32 },
    /// As linhas `y0..y1` da amostra em curso, no buffer `parcial`.
    Faixa { amostra: u32, y0: u32, y1: u32 },
    /// Soma a amostra em curso (completa) ao acumulador e a zera.
    Fundir,
}

/// A resposta da travessia na GPU para um raio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RespostaDeRaio {
    pub t: f32,
    pub triangulo: Option<u32>,
    pub u: f32,
    pub v: f32,
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O shader `caminho.wgsl` lê e valida no naga (o mesmo validador que o wgpu usa), sem GPU.
    #[test]
    fn caminho_wgsl_valida_no_naga() {
        use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
        let modulo = wgpu::naga::front::wgsl::parse_str(SHADER).expect("o WGSL lê");
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&modulo)
            .expect("o naga valida o shader");
    }

    /// Lê o WGSL e confere a regra da contagem "tocadas" do fusível: um único `atomicAdd` por caminho,
    /// no primeiro contato (a flag `tocou`), e não mais o `primeiro_toque` que contava a cada objeto.
    #[test]
    fn caminho_wgsl_conta_tocadas_so_no_primeiro_contato() {
        assert!(
            !SHADER.contains("primeiro_toque"),
            "a contagem antiga saiu do shader"
        );
        assert!(SHADER.contains("if (obj_acerto > 0u && !tocou) {"));
        assert_eq!(SHADER.matches("slot_t * 3u + 2u").count(), 1);
    }

    /// O FXC do Windows (DX12) recusa o compute quando `escolher_a_luz` grava os candidatos com índice
    /// variável dentro do laço das luzes (X3511). O CI dos PRs só roda Linux, então esta leitura do
    /// WGSL segura a volta desse padrão; o número de candidatos é o mesmo da CPU (4 blocos fixos).
    #[test]
    fn caminho_wgsl_escolhe_a_luz_sem_indice_variavel() {
        for proibido in ["e.indices[c] =", "e.pesos[c] ="] {
            assert!(
                !SHADER.contains(proibido),
                "`{proibido}` volta a quebrar o FXC"
            );
        }
        for c in 0..super::super::caminho::CANDIDATOS_DE_LUZ_MAXIMOS {
            assert!(SHADER.contains(&format!("e.indices[{c}] = k;")));
            assert!(SHADER.contains(&format!("e.pesos[{c}] = pk;")));
        }
        assert!(SHADER.contains("const_assert CANDIDATOS_DE_LUZ_MAXIMOS == 4u;"));
    }

    /// O CI dos PRs só roda Linux: este teste segura a volta da constante `DOIS_BINDINGS` em
    /// `tri_em`, que no DX12 do Windows zera a imagem da BVH em dois bindings.
    #[test]
    fn caminho_wgsl_tri_em_sem_a_constante_de_pipeline() {
        let inicio = SHADER.find("fn tri_em(").expect("tri_em");
        let fim = inicio + SHADER[inicio..].find("\n}\n").expect("fim do tri_em");
        let corpo = &SHADER[inicio..fim];
        assert!(!corpo.contains("DOIS_BINDINGS"), "{corpo}");
        assert!(corpo.contains("if (i < P.cfg.w) {"), "{corpo}");
    }

    /// MODELO DE CPU (sem GPU): espelha a regra de "tocadas" de `caminho.wgsl`, que não roda aqui.
    /// Um caminho conta no máximo uma vez, no primeiro objeto que toca (id 0 = nenhum). Só o WGSL
    /// vale de fato; este modelo serve para documentar e conferir a regra escrita acima.
    fn tocadas_do_caminho_modelo_de_cpu(sequencia: &[u32]) -> u32 {
        u32::from(sequencia.iter().any(|&obj| obj > 0))
    }

    #[test]
    fn modelo_de_cpu_tocada_conta_so_o_primeiro_contato_do_caminho() {
        // Parede (1) e piso (2) rebatendo: o caminho conta uma vez, no primeiro contato.
        assert_eq!(tocadas_do_caminho_modelo_de_cpu(&[1, 2, 1, 2, 1, 2]), 1);
        assert_eq!(tocadas_do_caminho_modelo_de_cpu(&[1, 2, 3, 4, 5, 1]), 1);
        // Sem objeto antes do primeiro contato: o primeiro objeto tocado é o que conta.
        assert_eq!(tocadas_do_caminho_modelo_de_cpu(&[0, 0, 7]), 1);
        assert_eq!(tocadas_do_caminho_modelo_de_cpu(&[0, 0]), 0);
    }

    fn limites(binding: u64, buffer: u64) -> LimitesDeEnvio {
        LimitesDeEnvio { binding, buffer }
    }

    #[test]
    fn cabendo_num_binding_nao_divide() {
        // 1000 triângulos (48 kB) e 600 nós (19,2 kB) num binding de 1 MiB.
        assert_eq!(
            planejar_bindings(1000, 600, limites(1 << 20, 1 << 30)),
            PlanoDeBindings::Inteiro
        );
        // Exatamente no limite ainda cabe.
        assert_eq!(
            planejar_bindings(100, 10, limites(4800, 1 << 30)),
            PlanoDeBindings::Inteiro
        );
    }

    #[test]
    fn um_pouco_acima_do_binding_divide_em_dois() {
        // 4801 bytes de triângulos num binding de 4800: o primeiro leva 100, o segundo o resto.
        assert_eq!(
            planejar_bindings(101, 10, limites(4800, 1 << 30)),
            PlanoDeBindings::Dividido { n_a: 100 }
        );
        // No limite dos dois.
        assert_eq!(
            planejar_bindings(200, 10, limites(4800, 1 << 30)),
            PlanoDeBindings::Dividido { n_a: 100 }
        );
        // O buffer máximo também limita (binding grande, buffer pequeno).
        assert_eq!(
            planejar_bindings(150, 10, limites(1 << 30, 4800)),
            PlanoDeBindings::Dividido { n_a: 100 }
        );
    }

    #[test]
    fn as_variantes_da_pilha_dizem_niveis_memoria_de_grupo_e_limite_da_bvh() {
        assert_eq!(PilhaDaIndireta::do_texto(None), PilhaDaIndireta::Grupo);
        assert_eq!(
            PilhaDaIndireta::do_texto(Some(" Privada ")),
            PilhaDaIndireta::Privada
        );
        assert_eq!(
            PilhaDaIndireta::do_texto(Some("grupo32")),
            PilhaDaIndireta::Grupo32
        );
        assert_eq!(
            PilhaDaIndireta::do_texto(Some("lixo")),
            PilhaDaIndireta::Grupo
        );
        // O padrão é o do B3: 64 níveis em memória de grupo, 16 KiB por grupo de 64 invocações (o que a
        // abertura do dispositivo exige), sem limitar a BVH.
        let (g, p, g32) = (
            PilhaDaIndireta::Grupo,
            PilhaDaIndireta::Privada,
            PilhaDaIndireta::Grupo32,
        );
        assert_eq!((g.niveis(), p.niveis(), g32.niveis()), (64, 64, 32));
        assert_eq!(
            g.memoria_de_grupo(64),
            crate::abertura::MEMORIA_DE_GRUPO_NECESSARIA
        );
        assert_eq!(g.memoria_de_grupo(32), 8 << 10);
        assert_eq!(p.memoria_de_grupo(64), 0);
        assert_eq!(g32.memoria_de_grupo(64), 8 << 10);
        assert_eq!(
            (g.limite_da_bvh(), p.limite_da_bvh(), g32.limite_da_bvh()),
            (None, None, Some(32))
        );
        assert_eq!(PilhaDaIndireta::default(), g);
        assert_eq!(VarianteDoCaminho::default().grupo, GRUPO_PADRAO);
        assert_eq!(VarianteDoCaminho::default().pilha, g);
    }

    #[test]
    fn as_constantes_do_pipeline_dizem_o_grupo_e_onde_mora_a_pilha() {
        let c = |v: VarianteDoCaminho| v.constantes().to_vec();
        assert_eq!(
            c(VarianteDoCaminho::default()),
            vec![
                ("LADO_X", 8.0),
                ("LADO_Y", 8.0),
                ("PILHA_NIVEIS", 64.0),
                ("PILHA_PRIVADA", 0.0),
                ("PILHA_GRUPO", 4096.0)
            ]
        );
        let privada = VarianteDoCaminho {
            pilha: PilhaDaIndireta::Privada,
            ..VarianteDoCaminho::default()
        };
        // Privada: a memória de grupo some (1 elemento).
        assert_eq!(
            c(privada)[3..],
            [("PILHA_PRIVADA", 1.0), ("PILHA_GRUPO", 1.0)]
        );
        let curta = VarianteDoCaminho {
            grupo: (8, 4),
            pilha: PilhaDaIndireta::Grupo32,
        };
        assert_eq!(
            c(curta),
            vec![
                ("LADO_X", 8.0),
                ("LADO_Y", 4.0),
                ("PILHA_NIVEIS", 32.0),
                ("PILHA_PRIVADA", 0.0),
                ("PILHA_GRUPO", 1024.0)
            ]
        );
        let t = curta.texto();
        assert!(
            t.contains("8x4") && t.contains("grupo32") && t.contains("4 KiB"),
            "{t}"
        );
    }

    #[test]
    fn nem_dividido_cabendo_e_nao_cabe() {
        assert_eq!(
            planejar_bindings(201, 10, limites(4800, 1 << 30)),
            PlanoDeBindings::NaoCabe {
                necessario: 201 * 48,
                limite: 4800
            }
        );
        // Os nós sozinhos já passam do binding.
        assert_eq!(
            planejar_bindings(10, 1000, limites(4800, 1 << 30)),
            PlanoDeBindings::NaoCabe {
                necessario: 32_000,
                limite: 4800
            }
        );
        // Um binding menor que um triângulo não cabe nada.
        assert!(matches!(
            planejar_bindings(1, 0, limites(40, 1 << 30)),
            PlanoDeBindings::NaoCabe { .. }
        ));
    }

    #[test]
    fn o_apartamento_de_2_8_milhoes_divide_nos_128_mib_do_lavapipe_com_folga() {
        // 2.777.268 triângulos = 127,1 MiB: cabe nos 128 MiB, e 10 % a mais já divide.
        let l = limites(128 << 20, 2 << 30);
        assert_eq!(
            planejar_bindings(2_777_268, 1_819_933, l),
            PlanoDeBindings::Inteiro
        );
        assert!(matches!(
            planejar_bindings(3_100_000, 2_000_000, l),
            PlanoDeBindings::Dividido { .. }
        ));
    }

    #[test]
    fn o_grupo_de_trabalho_vem_da_variavel_so_se_for_um_dos_tres_formatos() {
        assert_eq!(grupo_de_trabalho(None), GRUPO_PADRAO);
        assert_eq!(grupo_de_trabalho(Some("8x8")), (8, 8));
        assert_eq!(grupo_de_trabalho(Some(" 8x4 ")), (8, 4));
        assert_eq!(grupo_de_trabalho(Some("4x8")), (4, 8));
        // O dispositivo abre com grupos de no máximo 8 x 8: o resto volta ao padrão.
        assert_eq!(grupo_de_trabalho(Some("16x8")), GRUPO_PADRAO);
        assert_eq!(grupo_de_trabalho(Some("lixo")), GRUPO_PADRAO);
    }

    #[test]
    fn a_versao_do_shader_e_o_grupo_em_uso_saem_nos_relatorios() {
        assert!(VERSAO_DO_SHADER.starts_with("B3"));
        assert!(VERSAO_DO_SHADER.contains("travessia única"));
        // Sem a variável o grupo é o padrão (o ambiente dos testes não a define).
        if std::env::var_os("AXIORDOS_GRUPO_INDIRETA").is_none() {
            assert_eq!(grupo_de_trabalho_em_uso(), "8x8");
        }
    }

    #[test]
    fn o_uniforme_tem_o_tamanho_do_wgsl() {
        assert_eq!(size_of::<ParamsGpu>(), 304);
    }
}
