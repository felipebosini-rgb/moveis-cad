//! Etiquetas, cenas e desenhos 2D.

use serde::{Deserialize, Serialize};

use crate::ambiente::Ambiente;
use crate::desenho2d::Documento2D;
use crate::id::Id;
use crate::prancha::Prancha;
use crate::vista::DefinicaoDeVista;

/// Etiqueta (camada). Qualquer objeto que tem o campo `etiquetas` pode levar várias.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Etiqueta {
    pub nome: String,
    /// Cor RGB.
    pub cor: [u8; 3],
    pub visivel: bool,
}

/// Marca "A DEFINIR" da altura de parede ou de abertura que veio do padrão do escritório (o
/// perfil do reconhecimento) e ainda não foi confirmada pelo usuário.
pub const ETIQUETA_A_DEFINIR_ALTURA: &str = "A DEFINIR: altura";
/// Marca "A DEFINIR" do peitoril de abertura que veio do padrão do escritório.
pub const ETIQUETA_A_DEFINIR_PEITORIL: &str = "A DEFINIR: peitoril";
/// Marca "A DEFINIR" do pé-direito de nível que veio do padrão do escritório.
pub const ETIQUETA_A_DEFINIR_PE_DIREITO: &str = "A DEFINIR: pé-direito";
/// Marca "A DEFINIR" da cota do nível que veio do padrão do escritório (a cota 0 do COM-05).
pub const ETIQUETA_A_DEFINIR_COTA: &str = "A DEFINIR: cota";
/// Marca "A DEFINIR" do nível de saída ou de chegada de uma escada, quando a elevação de algum
/// dos dois níveis ainda não foi confirmada (veio do padrão do escritório).
pub const ETIQUETA_A_DEFINIR_NIVEL: &str = "A DEFINIR: nível";
/// Marca "A DEFINIR" do patamar de escada em L ou em U, que veio do padrão do escritório.
pub const ETIQUETA_A_DEFINIR_PATAMAR: &str = "A DEFINIR: patamar";
/// Marca de objeto criado pelo reconhecimento de um desenho DWG.
pub const ETIQUETA_RECONHECIDO_DO_DWG: &str = "Reconhecido do DWG";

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
    Ambiente {
        ambiente: Id<Ambiente>,
    },
    /// O desenho livre de uma vista nomeada (etapa 6A): só o que o usuário desenha por cima da
    /// vista gerada. No máximo um por vista.
    Vista {
        vista: Id<DefinicaoDeVista>,
    },
    /// O conteúdo do papel de uma prancha (etapa 6A): a folha com as janelas de vista, textos e
    /// linhas de papel. No máximo um por prancha.
    Prancha {
        prancha: Id<Prancha>,
    },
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
