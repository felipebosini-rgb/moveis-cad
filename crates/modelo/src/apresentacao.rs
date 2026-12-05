//! Etiquetas, cenas e desenhos 2D.

use serde::{Deserialize, Serialize};

use crate::ambiente::Ambiente;
use crate::desenho2d::Documento2D;
use crate::id::Id;

/// Etiqueta (camada). Qualquer objeto que tem o campo `etiquetas` pode levar várias.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Etiqueta {
    pub nome: String,
    /// Cor RGB.
    pub cor: [u8; 3],
    pub visivel: bool,
}

/// Projeção da câmera.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Projecao {
    /// Campo de visão vertical em graus.
    Perspectiva { campo_de_visao: f64 },
    /// Altura da área visível em mm.
    Ortogonal { altura: f64 },
}

/// Câmera salva, em mm, com o eixo Z para cima.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub posicao: [f64; 3],
    pub alvo: [f64; 3],
    /// Direção "para cima" da imagem.
    pub cima: [f64; 3],
    pub projecao: Projecao,
}

/// Cena: câmera salva, ambiente e etiquetas visíveis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cena {
    pub nome: String,
    pub camera: Camera,
    /// `None` = projeto inteiro.
    pub ambiente: Option<Id<Ambiente>>,
    pub etiquetas_visiveis: Vec<Id<Etiqueta>>,
}

/// A quem pertence um desenho 2D.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum DonoDesenho {
    Projeto,
    Ambiente { ambiente: Id<Ambiente> },
}

/// Desenho 2D no estilo DXF (camadas, entidades, cotas, folhas).
///
/// O conteúdo é um [`Documento2D`]: tabelas, entidades do modelo, blocos e folhas do papel
/// (ver o módulo `desenho2d`). Nas versões 1 e 2 do formato este campo era `conteudo`, um
/// texto opaco reservado; a conversão para a versão 3 guarda esse texto em
/// [`Documento2D::legado_texto`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Desenho2D {
    pub dono: DonoDesenho,
    pub nome: String,
    pub documento: Documento2D,
}
