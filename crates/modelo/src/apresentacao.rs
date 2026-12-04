//! Etiquetas, cenas e desenhos 2D.

use serde::{Deserialize, Serialize};

use crate::ambiente::Ambiente;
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
/// O conteúdo será definido pela reescrita do CAD 2D. Até lá, `conteudo` é um campo
/// reservado: texto opaco que o modelo guarda e devolve sem interpretar (vazio por padrão).
/// Quando o CAD 2D definir a estrutura, o campo vira um tipo próprio e a versão do formato
/// sobe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Desenho2D {
    pub dono: DonoDesenho,
    pub nome: String,
    pub conteudo: String,
}
