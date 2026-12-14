//! Formato do gabarito (`<nome>.gabarito.json`) usado para medir precisão e revocação do
//! reconhecimento (etapa D0). Mesmo formato da [`Proposta`](crate::Proposta), sem `origem` nem
//! `certeza`.

use modelo::{PontoPlanta, SentidoAbertura, TipoAbertura, TipoDePonto};
use serde::{Deserialize, Serialize};

/// Parede esperada no gabarito (em milímetros).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParedeGabarito {
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub espessura: f64,
}

/// Abertura esperada no gabarito (em milímetros).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AberturaGabarito {
    /// Índice da parede em [`Gabarito::paredes`].
    pub parede: usize,
    pub tipo: TipoAbertura,
    /// Distância ao longo do eixo da parede, do início até o começo da abertura (mm).
    pub posicao: f64,
    pub largura: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentido: Option<SentidoAbertura>,
}

/// Cômodo esperado no gabarito.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComodoGabarito {
    pub nome: String,
    pub contorno: Vec<PontoPlanta>,
    pub area_m2: f64,
}

/// Escada esperada no gabarito (D6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EscadaGabarito {
    pub largura: f64,
    pub degraus: u32,
    #[serde(default)]
    pub com_patamar: bool,
    /// Começo do caminho da escada (mm). Sem ele, a escada casa só pelo número de degraus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ponto: Option<PontoPlanta>,
}

/// Ponto de instalação esperado no gabarito (D6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PontoGabarito {
    pub tipo: TipoDePonto,
    pub ponto: PontoPlanta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altura: Option<f64>,
}

/// Pavimento esperado no gabarito (D6). Com `paredes`, casa pelas paredes (M12); sem elas, casa
/// pelo nome e pela ordem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PavimentoGabarito {
    pub nome: String,
    pub ordem: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paredes: Vec<ParedeGabarito>,
}

/// Gabarito completo de um desenho de teste (sintético ou real).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Gabarito {
    #[serde(default)]
    pub paredes: Vec<ParedeGabarito>,
    #[serde(default)]
    pub aberturas: Vec<AberturaGabarito>,
    #[serde(default)]
    pub comodos: Vec<ComodoGabarito>,
    #[serde(default)]
    pub escadas: Vec<EscadaGabarito>,
    #[serde(default)]
    pub pontos: Vec<PontoGabarito>,
    #[serde(default)]
    pub pavimentos: Vec<PavimentoGabarito>,
    #[serde(default)]
    pub tem_terreno: bool,
}
