//! Ajuste manual sobre uma chapa ou ferragem gerada, reaplicado a cada recálculo.

use serde::{Deserialize, Serialize};

use crate::catalogo::{ItemFerragem, Material};
use crate::chapa::Veio;
use crate::chave::{Chave, ChaveFerragem};
use crate::id::Id;
use crate::medida::Medida;
use crate::usinagem::{Borda, Usinagem};

/// Um ajuste manual: a mudança e a chave do objeto gerado a que ela se aplica.
///
/// Quando a chave do alvo deixa de existir, o ajuste fica guardado (órfão), aparece nas
/// verificações e volta a valer se a peça reaparecer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ajuste {
    pub alvo: Alvo,
    pub mudanca: Mudanca,
}

/// O objeto gerado a que o ajuste se aplica, pela chave estável.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum Alvo {
    Chapa(Chave),
    Ferragem(ChaveFerragem),
}

impl From<Chave> for Alvo {
    fn from(c: Chave) -> Self {
        Alvo::Chapa(c)
    }
}

impl From<ChaveFerragem> for Alvo {
    fn from(c: ChaveFerragem) -> Self {
        Alvo::Ferragem(c)
    }
}

impl std::fmt::Display for Alvo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Alvo::Chapa(c) => write!(f, "chapa «{c}»"),
            Alvo::Ferragem(c) => write!(f, "ferragem «{c}»"),
        }
    }
}

/// A mudança feita à mão.
///
/// Combinações aceitas pela transação: `Material`, `Veio`, `Fita`, `Medida` e
/// `UsinagemExtra` só em chapa; `TrocarItem` e `Reposicionar` só em ferragem; `Deslocar`,
/// `Suprimir` e `Nota` nas duas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum Mudanca {
    /// Troca o material (do tipo chapa).
    Material(Id<Material>),
    Veio(Veio),
    /// Troca a fita de uma borda (material do tipo fita, ou sem fita).
    Fita {
        borda: Borda,
        fita: Option<Id<Material>>,
    },
    /// Muda uma medida guardando a intenção: somar continua valendo quando o móvel muda,
    /// fixar trava a medida.
    Medida {
        campo: Campo,
        valor: Valor,
    },
    /// Desloca o objeto no sistema do móvel.
    Deslocar {
        dx: Medida,
        dy: Medida,
        dz: Medida,
    },
    /// A chapa ou ferragem deixa de ser gerada.
    Suprimir,
    /// Usinagem manual acrescentada à chapa.
    UsinagemExtra(Usinagem),
    /// Só ferragem: troca o item do catálogo.
    TrocarItem(Id<ItemFerragem>),
    /// Só ferragem: posição ao longo da junção.
    Reposicionar(Medida),
    /// Anotação livre.
    Nota(String),
}

/// Medida da chapa que um ajuste muda.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Campo {
    Comprimento,
    Largura,
}

/// Como o ajuste muda a medida.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum Valor {
    /// Soma (ou subtrai, se negativo) à medida calculada.
    Somar(Medida),
    /// Trava a medida neste valor.
    Fixar(Medida),
}
