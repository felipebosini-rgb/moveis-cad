//! Papel de uma chapa, chave estável e origem (gerada ou manual).

use serde::{Deserialize, Serialize};

/// Papel de uma chapa no móvel. Decide o comportamento padrão dela: quais bordas levam fita,
/// o sentido do veio, quais regras de furação se aplicam e o nome que sai na etiqueta e na
/// lista de corte.
///
/// No JSON: `{"tipo": "lateral_esquerda"}` ou `{"tipo": "outro", "valor": "nicho"}`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum Papel {
    LateralEsquerda,
    LateralDireita,
    Base,
    Tampo,
    TravessaFrontal,
    TravessaTraseira,
    Fundo,
    Divisoria,
    PrateleiraFixa,
    PrateleiraRegulavel,
    Porta,
    FrenteGaveta,
    FrenteFixa,
    LateralGaveta,
    ContrafrenteGaveta,
    TraseiraGaveta,
    FundoGaveta,
    Rodape,
    Tamponamento,
    Fechamento,
    /// Chapa manual com nome dado pelo usuário.
    Outro(String),
}

impl Papel {
    /// Nome em português para etiqueta e lista de corte.
    pub fn descricao(&self) -> &str {
        match self {
            Papel::LateralEsquerda => "Lateral esquerda",
            Papel::LateralDireita => "Lateral direita",
            Papel::Base => "Base",
            Papel::Tampo => "Tampo",
            Papel::TravessaFrontal => "Travessa frontal",
            Papel::TravessaTraseira => "Travessa traseira",
            Papel::Fundo => "Fundo",
            Papel::Divisoria => "Divisória",
            Papel::PrateleiraFixa => "Prateleira fixa",
            Papel::PrateleiraRegulavel => "Prateleira regulável",
            Papel::Porta => "Porta",
            Papel::FrenteGaveta => "Frente de gaveta",
            Papel::FrenteFixa => "Frente fixa",
            Papel::LateralGaveta => "Lateral de gaveta",
            Papel::ContrafrenteGaveta => "Contrafrente de gaveta",
            Papel::TraseiraGaveta => "Traseira de gaveta",
            Papel::FundoGaveta => "Fundo de gaveta",
            Papel::Rodape => "Rodapé",
            Papel::Tamponamento => "Tamponamento",
            Papel::Fechamento => "Fechamento",
            Papel::Outro(nome) => nome,
        }
    }
}

/// Chave estável de uma chapa ou ferragem gerada pela receita: o nó, o papel e o índice,
/// por exemplo `nó 2 / prateleira regulável / 1`.
///
/// O número de nó nunca é reaproveitado dentro do móvel, então inserir uma divisão nova não
/// muda a chave das peças vizinhas. A ordem (`Ord`) é por nó, depois papel, depois índice.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Chave {
    pub no: u32,
    pub papel: Papel,
    pub indice: u16,
}

impl Chave {
    pub fn nova(no: u32, papel: Papel, indice: u16) -> Self {
        Chave { no, papel, indice }
    }
}

impl std::fmt::Display for Chave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "nó {} / {} / {}",
            self.no,
            self.papel.descricao().to_lowercase(),
            self.indice
        )
    }
}

/// De onde veio uma chapa ou uma ferragem aplicada.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Origem {
    /// Gerada pela receita do móvel, com chave estável. Ao recalcular, o objeto com a mesma
    /// chave mantém o identificador, as etiquetas e os ajustes.
    Gerada { chave: Chave },
    /// Criada à mão pelo usuário; a receita não toca nela.
    Manual,
}

impl Origem {
    /// A chave, se o objeto foi gerado pela receita.
    pub fn chave(&self) -> Option<&Chave> {
        match self {
            Origem::Gerada { chave } => Some(chave),
            Origem::Manual => None,
        }
    }
}
