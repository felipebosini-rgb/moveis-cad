//! O arquivo de cena (JSON) que o motor de render externo lê, e a conversão de espaço.
//!
//! Tudo no arquivo está no espaço do `.glb`: metros, Y para cima ([`para_gltf`]). O motor
//! converte para o espaço dele por conta própria.

use serde::{Deserialize, Serialize};
use vista3d::V3;

/// Versão do formato do arquivo de cena. Sobe quando um campo muda de sentido ou some.
/// 2: o .glb pode ter UV e texturas (arquivos PNG ao lado).
/// 3: o sol vem em lux, o céu é uma cor em nits ou um `.hdr` ao lado, e a exposição é EV100 absoluto.
pub const VERSAO_DA_CENA: u32 = 3;

/// Converte um ponto da cena do programa (mm, Z para cima) para o espaço glTF (m, Y para cima).
pub fn para_gltf(p: V3) -> [f32; 3] {
    [
        (p[0] / 1000.0) as f32,
        (p[2] / 1000.0) as f32,
        (-p[1] / 1000.0) as f32,
    ]
}

/// Converte uma direção (sem escala) para o espaço glTF.
pub fn para_gltf_direcao(d: V3) -> [f32; 3] {
    [d[0] as f32, d[2] as f32, -d[1] as f32]
}

/// Arquivo de cena do render.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CenaRender {
    /// Sempre [`VERSAO_DA_CENA`]; o motor recusa versão que não conhece.
    pub versao: u32,
    /// Caminho do `.glb`, relativo à pasta deste arquivo.
    pub modelo: String,
    pub saida: Saida,
    pub camera: Camera,
    pub sol: Sol,
    pub ceu: Ceu,
}

/// Tamanho da imagem e qualidade.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saida {
    pub largura: u32,
    pub altura: u32,
    /// Amostras por pixel.
    pub amostras: u32,
    /// Semente do sorteio: mesma cena e mesma semente dão a mesma imagem.
    pub semente: u32,
}

/// Câmera em perspectiva.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub olho: [f32; 3],
    pub alvo: [f32; 3],
    pub cima: [f32; 3],
    /// Campo de visão **vertical**, em graus.
    pub campo_de_visao_graus: f32,
    /// Exposição absoluta em EV100, de −10 a 25 (13 é interior claro). O adaptador multiplica
    /// todas as fontes por `1 / (1,2 · 2^EV)` antes do render.
    pub exposicao_ev: f32,
}

/// O sol como luz direcional.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sol {
    /// Vetor unitário **apontando para o sol** (de onde vem a luz).
    pub direcao: [f32; 3],
    /// Iluminância por canal, em lux, num plano perpendicular à direção (0 a 1e6 cada).
    pub lux: [f32; 3],
    /// Diâmetro angular do disco do sol, em graus (0,53 é o sol real; maior suaviza a sombra).
    pub tamanho_graus: f32,
}

/// O céu (luz de fundo), marcado pelo campo `tipo`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Ceu {
    /// Cor uniforme em cd/m² (nits), RGB linear.
    Cor { nits: [f32; 3] },
    /// Imagem equirretangular `.hdr` na mesma pasta do JSON, em cd/m² por pixel.
    Imagem { arquivo: String },
}

impl CenaRender {
    /// Serializa em JSON legível.
    pub fn para_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a cena sempre serializa")
    }
}
