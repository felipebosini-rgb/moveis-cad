//! Eletroduto: a linha que liga dois pontos de instalação na planta, dizendo quem se liga a quem.
//!
//! Não tem relação com [`Ponto::cano`](crate::Ponto::cano), que é a tubulação de água e gás do
//! ponto de parede. O eletroduto só guarda as duas pontas, por onde ele corre e a curva; quem
//! desenha e sugere o caminho é outra etapa.

use serde::{Deserialize, Serialize};

use crate::construcao::Ponto;
use crate::id::Id;

/// Por onde o eletroduto corre. No JSON: `"teto"`, `"piso"` ou `"parede"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PercursoDoEletroduto {
    Teto,
    Piso,
    Parede,
}

/// Estado do eletroduto. No JSON: `"sugerido"`, `"manual"` ou `"recusado"`.
///
/// `Recusado` fica guardado e não é desenhado: a sugestão nunca mais propõe esse par de pontos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoDoEletroduto {
    Sugerido,
    Manual,
    Recusado,
}

/// Um eletroduto entre dois pontos de instalação.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eletroduto {
    /// Um dos dois pontos ligados.
    pub a: Id<Ponto>,
    /// O outro ponto ligado.
    pub b: Id<Ponto>,
    pub percurso: PercursoDoEletroduto,
    /// Quanto o meio da curva se afasta da reta que liga `a` a `b`, em mm, com sinal: positivo
    /// quando o meio fica à esquerda de quem vai de `a` para `b`. Zero é reta.
    pub flecha: f64,
    pub estado: EstadoDoEletroduto,
}
