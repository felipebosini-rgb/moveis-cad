//! Ambiente, parede e abertura. Medidas em milímetros decimais (`f64`).

use serde::{Deserialize, Serialize};

use crate::apresentacao::Etiqueta;
use crate::catalogo::Material;
use crate::construcao::{Fase, Nivel};
use crate::geometria::PontoPlanta;
use crate::id::Id;
use crate::movel::numero_zero;
use crate::receita::LadoPorta;

/// Ambiente da obra (cozinha, quarto...). O nome é também o rótulo que sistemas externos de
/// orçamento (por exemplo o Marcenaria App) usam para ratear o custo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ambiente {
    pub nome: String,
    /// Pé-direito em mm (não negativo).
    pub pe_direito: f64,
    /// Ordem de exibição.
    pub ordem: u32,
    /// Nível onde o ambiente está. `None`: o nível implícito de elevação zero.
    pub nivel: Option<Id<Nivel>>,
    pub etiquetas: Vec<Id<Etiqueta>>,
    /// Código fixo do ambiente (1 = A, 2 = B, ... 27 = AA), a letra da etiqueta das peças
    /// (`C-03-12`). Vem do contador
    /// [`Meta::proximo_codigo_ambiente`](crate::Meta::proximo_codigo_ambiente), que só cresce:
    /// o código **nunca é reaproveitado** e **não muda** quando a [`ordem`](Self::ordem) de
    /// exibição muda. A transação dá o código a todo ambiente novo. `0` = ainda sem código
    /// (arquivo antigo); [`Tx::numerar_pendentes`](crate::Tx::numerar_pendentes) dá o código.
    /// Ausente no JSON vale `0`, e `0` não é gravado.
    #[serde(default, skip_serializing_if = "numero_zero")]
    pub codigo: u32,
}

/// De que lado do eixo fica a espessura da parede, olhando do início para o fim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoReferencia {
    /// O eixo é a face esquerda; a parede cresce para a direita.
    Esquerdo,
    /// O eixo passa no meio da espessura.
    Centro,
    /// O eixo é a face direita; a parede cresce para a esquerda.
    Direito,
}

/// Qual das duas faces principais de uma [`Parede`], olhando do início para o fim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceParede {
    /// Face à esquerda do eixo (normal `+n` no sentido início → fim).
    Esquerda,
    /// Face à direita do eixo (normal `-n` no sentido início → fim).
    Direita,
}

impl FaceParede {
    /// Rótulo legível da face da parede.
    pub const fn nome(self) -> &'static str {
        match self {
            FaceParede::Esquerda => "face esquerda",
            FaceParede::Direita => "face direita",
        }
    }
}

/// Parede de um ambiente: eixo de dois pontos na planta. Espessura e altura não negativas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parede {
    pub ambiente: Id<Ambiente>,
    /// Nível onde a parede está. `None`: herda o nível do [`Ambiente`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nivel: Option<Id<Nivel>>,
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub espessura: f64,
    pub altura: f64,
    pub lado_referencia: LadoReferencia,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
    /// Material visual aplicado na face esquerda (olhando do início para o fim). Estritamente
    /// visual: não altera quantitativos nem fabricação. Ausente no JSON quando `None`, mantendo
    /// compatibilidade com arquivos antigos sem subir a versão do formato.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_face_esquerda: Option<Id<Material>>,
    /// Material visual aplicado na face direita (olhando do início para o fim). Estritamente
    /// visual: não altera quantitativos nem fabricação. Ausente no JSON quando `None`, mantendo
    /// compatibilidade com arquivos antigos sem subir a versão do formato.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_face_direita: Option<Id<Material>>,
}

impl Parede {
    /// Material visual aplicado na `face`, se houver.
    pub fn material_da_face(&self, face: FaceParede) -> Option<Id<Material>> {
        match face {
            FaceParede::Esquerda => self.material_face_esquerda,
            FaceParede::Direita => self.material_face_direita,
        }
    }

    /// Define ou limpa o material visual da `face`.
    pub fn definir_material_da_face(&mut self, face: FaceParede, material: Option<Id<Material>>) {
        match face {
            FaceParede::Esquerda => self.material_face_esquerda = material,
            FaceParede::Direita => self.material_face_direita = material,
        }
    }
}

/// Tipo de abertura.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoAbertura {
    Porta,
    Janela,
    Vao,
}

/// Sentido de abertura de uma porta ou janela.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SentidoAbertura {
    /// Lado das dobradiças, olhando do lado de referência da parede.
    pub dobradica: LadoPorta,
    /// Se abre para o lado de referência da parede.
    pub abre_para_referencia: bool,
}

/// Porta, janela ou vão numa parede. Posição e medidas não negativas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Abertura {
    pub parede: Id<Parede>,
    pub tipo: TipoAbertura,
    /// Distância, ao longo do eixo, do início da parede até o começo da abertura.
    pub posicao: f64,
    pub largura: f64,
    pub altura: f64,
    /// Altura do chão até a base da abertura (zero em porta).
    pub peitoril: f64,
    /// `None` em vão sem folha.
    pub sentido: Option<SentidoAbertura>,
    /// Detalhe opcional da esquadria (folha, quantidade de folhas, material, acabamento, código).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detalhe: Option<DetalheDaEsquadria>,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Tipo de folha / funcionamento de uma esquadria.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoDeFolha {
    Giro,
    Correr,
    MaximAr,
    Basculante,
    Pivotante,
    Fixa,
    Sanfonada,
}

impl TipoDeFolha {
    /// Nome legível em português para quadros e legendas.
    pub const fn nome(self) -> &'static str {
        match self {
            TipoDeFolha::Giro => "Giro",
            TipoDeFolha::Correr => "Correr",
            TipoDeFolha::MaximAr => "Maxim-ar",
            TipoDeFolha::Basculante => "Basculante",
            TipoDeFolha::Pivotante => "Pivotante",
            TipoDeFolha::Fixa => "Fixa",
            TipoDeFolha::Sanfonada => "Sanfonada",
        }
    }
}

/// Especificação detalhada opcional de uma esquadria (`Abertura::detalhe`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetalheDaEsquadria {
    pub folha: TipoDeFolha,
    /// Quantidade de folhas (1 a 8).
    pub folhas: u8,
    pub material: Option<Id<Material>>,
    #[serde(default)]
    pub acabamento: String,
    /// Código opcional escolhido pelo usuário (máximo 10 caracteres); substitui a numeração
    /// automática (`P1`, `J1`, `V1`) nos quadros quando preenchido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codigo: Option<String>,
}
