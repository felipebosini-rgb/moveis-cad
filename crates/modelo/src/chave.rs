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

/// Tipo de uma ferragem gerada pelo motor de caixa.
///
/// No JSON: `"minifix"`, `"cavilha"`, `"parafuso"`, `"dobradica"`, `"corredica"`,
/// `"suporte"`, `"puxador"`, `"pistao"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoFerragem {
    Minifix,
    Cavilha,
    /// Parafuso de montagem.
    Parafuso,
    Dobradica,
    Corredica,
    /// Suporte de prateleira.
    Suporte,
    Puxador,
    /// Pistão a gás (articulador) da frente basculante.
    Pistao,
}

impl TipoFerragem {
    /// Nome sem acento, o mesmo do JSON.
    pub const fn nome(self) -> &'static str {
        match self {
            TipoFerragem::Minifix => "minifix",
            TipoFerragem::Cavilha => "cavilha",
            TipoFerragem::Parafuso => "parafuso",
            TipoFerragem::Dobradica => "dobradica",
            TipoFerragem::Corredica => "corredica",
            TipoFerragem::Suporte => "suporte",
            TipoFerragem::Puxador => "puxador",
            TipoFerragem::Pistao => "pistao",
        }
    }

    /// Nome em português para mensagens.
    pub const fn descricao(self) -> &'static str {
        match self {
            TipoFerragem::Minifix => "minifix",
            TipoFerragem::Cavilha => "cavilha",
            TipoFerragem::Parafuso => "parafuso de montagem",
            TipoFerragem::Dobradica => "dobradiça",
            TipoFerragem::Corredica => "corrediça",
            TipoFerragem::Suporte => "suporte de prateleira",
            TipoFerragem::Puxador => "puxador",
            TipoFerragem::Pistao => "pistão",
        }
    }
}

/// As chapas de uma ferragem gerada, pelas chaves, na mesma ordem de
/// [`FerragemAplicada::chapas`](crate::FerragemAplicada::chapas): numa junção a primeira é a
/// peça fixa que recebe o furo de face (a lateral) e a segunda a que chega a ela (base,
/// prateleira, porta, lateral da gaveta); o puxador só tem a primeira (a frente).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ChapasDaFerragem {
    pub primeira: Chave,
    pub segunda: Option<Chave>,
}

/// Chave estável de uma ferragem gerada pela receita: o tipo, as chaves das chapas que ela
/// une e o índice dela nessa junção (0, 1, 2... a partir do começo da junção; no suporte de
/// prateleira, 0 = coluna da frente e 1 = coluna do fundo).
///
/// Como é feita das chaves das chapas, é tão estável quanto elas: inserir uma divisão não
/// muda as ferragens vizinhas, e se a chapa que recebe mudar a junção é outra (os ajustes da
/// antiga ficam órfãos). A ordem (`Ord`) é por tipo, depois chapas, depois índice.
///
/// No JSON:
/// `{"tipo": "minifix", "chapas": {"primeira": {...}, "segunda": {...}}, "indice": 0}`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ChaveFerragem {
    pub tipo: TipoFerragem,
    pub chapas: ChapasDaFerragem,
    pub indice: u16,
}

impl ChaveFerragem {
    /// Ferragem que une duas chapas (`primeira` recebe, `segunda` chega).
    pub fn juncao(tipo: TipoFerragem, primeira: Chave, segunda: Chave, indice: u16) -> Self {
        ChaveFerragem {
            tipo,
            chapas: ChapasDaFerragem {
                primeira,
                segunda: Some(segunda),
            },
            indice,
        }
    }

    /// Ferragem de uma chapa só (o puxador).
    pub fn de_uma_chapa(tipo: TipoFerragem, chapa: Chave, indice: u16) -> Self {
        ChaveFerragem {
            tipo,
            chapas: ChapasDaFerragem {
                primeira: chapa,
                segunda: None,
            },
            indice,
        }
    }
}

impl std::fmt::Display for ChaveFerragem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} em {}",
            self.tipo.descricao(),
            self.indice,
            self.chapas.primeira
        )?;
        if let Some(s) = &self.chapas.segunda {
            write!(f, " e {s}")?;
        }
        Ok(())
    }
}

/// De onde veio uma chapa ou uma ferragem aplicada. `K` é o tipo da chave estável: [`Chave`]
/// na chapa, [`ChaveFerragem`] na ferragem.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Origem<K = Chave> {
    /// Gerada pela receita do móvel, com chave estável. Ao recalcular, o objeto com a mesma
    /// chave mantém o identificador, as etiquetas e os ajustes.
    Gerada { chave: K },
    /// Criada à mão pelo usuário; a receita não toca nela.
    Manual,
}

impl<K> Origem<K> {
    /// A chave, se o objeto foi gerado pela receita.
    pub fn chave(&self) -> Option<&K> {
        match self {
            Origem::Gerada { chave } => Some(chave),
            Origem::Manual => None,
        }
    }
}
