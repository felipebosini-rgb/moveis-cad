//! O arquivo de cena (JSON) que o motor de render externo lê, e a conversão de espaço.
//!
//! Tudo no arquivo está no espaço do `.glb`: metros, Y para cima ([`para_gltf`]). O motor
//! converte para o espaço dele por conta própria.

use serde::{Deserialize, Serialize};
use vista3d::V3;

/// Versão do formato do arquivo de cena. Sobe quando um campo muda de sentido ou some.
/// 2: o .glb pode ter UV e texturas (arquivos PNG ao lado).
/// 3: o sol vem em lux, o céu é uma cor em nits ou um `.hdr` ao lado, e a exposição é EV100 absoluto.
/// 4: a câmera diz a projeção (perspectiva ou equirretangular).
/// 5: o nó pode ter `extras.so_para_a_camera` (o teto da foto 360°, só para a câmera e o reflexo).
pub const VERSAO_DA_CENA: u32 = 5;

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
    /// Luzes artificiais, só as válidas (até 1024). Vazia quando não há nenhuma.
    pub luzes: Vec<LuzCena>,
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
    /// Limpa o ruído com o Open Image Denoise (CPU), com os passes de cor e de normal. Sem padrão:
    /// o motor recusa a cena que não diz (campo ausente é erro).
    pub limpar_ruido: bool,
}

/// Câmera, com a projeção que ela usa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub olho: [f32; 3],
    pub alvo: [f32; 3],
    pub cima: [f32; 3],
    pub projecao: ProjecaoDaCamera,
    /// Exposição absoluta em EV100, de −10 a 25 (13 é interior claro). O adaptador multiplica
    /// todas as fontes por `1 / (1,2 · 2^EV)` antes do render.
    pub exposicao_ev: f32,
}

/// A projeção da câmera, marcada pelo campo `tipo`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ProjecaoDaCamera {
    /// Campo de visão **vertical**, em graus.
    Perspectiva { campo_de_visao_graus: f32 },
    /// Foto 360° (2:1). O centro da imagem é a direção horizontal do olho ao alvo; o horizonte fica nivelado.
    Equirretangular,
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

/// Uma luz artificial, marcada pelo campo `tipo`. Espaço glTF (metros, Y para cima); a origem já
/// é a da cena. `cor` é o RGB linear de luminância 1 (a temperatura já virou cor).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum LuzCena {
    /// Ponto isotrópico; `lumens` é o fluxo total.
    Pontual {
        posicao: [f32; 3],
        lumens: f32,
        cor: [f32; 3],
    },
    /// Cone. `direcao` é unitária e aponta para onde a luz vai. `candelas` é a intensidade no
    /// eixo. A intensidade é 1 até `cos_interno` e 0 a partir de `cos_corte` (suavizada entre os dois).
    Spot {
        posicao: [f32; 3],
        direcao: [f32; 3],
        candelas: f32,
        cos_interno: f32,
        cos_corte: f32,
        cor: [f32; 3],
    },
    /// Fita de `inicio` a `fim`, que emite (Lambert) para `emissao`, unitária e perpendicular à
    /// fita. `lumens` é o fluxo total da fita.
    Fita {
        inicio: [f32; 3],
        fim: [f32; 3],
        emissao: [f32; 3],
        lumens: f32,
        cor: [f32; 3],
    },
}

impl CenaRender {
    /// Serializa em JSON legível.
    pub fn para_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a cena sempre serializa")
    }
}

#[cfg(test)]
mod testes {
    use super::Saida;

    #[test]
    fn limpar_ruido_vai_no_json_e_e_obrigatorio() {
        let saida = Saida {
            largura: 640,
            altura: 360,
            amostras: 64,
            semente: 1,
            limpar_ruido: true,
        };
        let texto = serde_json::to_string(&saida).expect("a saída sempre serializa");
        assert!(texto.contains("\"limpar_ruido\":true"), "{texto}");
        let ida_e_volta: Saida = serde_json::from_str(&texto).expect("lê o que gravou");
        assert_eq!(ida_e_volta, saida);
        let sem_o_campo = r#"{"largura":640,"altura":360,"amostras":64,"semente":1}"#;
        assert!(serde_json::from_str::<Saida>(sem_o_campo).is_err());
    }
}
