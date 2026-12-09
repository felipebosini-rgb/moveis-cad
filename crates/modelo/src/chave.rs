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
    /// Folha de uma porta de correr. Fica depois de `Fechamento` e antes de `Outro` para não
    /// mudar a ordem (`Ord`) das chaves que já existem.
    PortaCorrer,
    /// Régua de ajuste: a chapa vertical que ocupa a folga de um canto cego (F2b). Fica depois
    /// de `PortaCorrer` e antes de `Outro` para não mudar a ordem (`Ord`) das chaves existentes.
    Regua,
    /// Reforço de canto do trecho que para, no canto aberto (F2c): a peça que ocupa o lugar da
    /// lateral da ponta de canto. É peça da caixa, como uma lateral. Fica depois de `Regua` e
    /// antes de `Outro` para não mudar a ordem (`Ord`) das chaves existentes.
    ReforcoDeCanto,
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
            Papel::PortaCorrer => "Porta de correr",
            Papel::Regua => "Régua de ajuste",
            Papel::ReforcoDeCanto => "Reforço de canto",
            Papel::Outro(nome) => nome,
        }
    }
}

/// Chave estável de uma chapa ou ferragem gerada pela receita: o trecho, o nó, o papel e o
/// índice, por exemplo `nó 2 / prateleira regulável / 1` (trecho A) ou
/// `trecho B / nó 7 / lateral esquerda / 0`.
///
/// O número de nó nunca é reaproveitado dentro do móvel, então inserir uma divisão nova não
/// muda a chave das peças vizinhas. A ordem (`Ord`) é por trecho, depois nó, depois papel,
/// depois índice.
///
/// No JSON o trecho 0 (o "A") não aparece, então a chave do trecho A é igual à dos arquivos
/// anteriores aos trechos.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Chave {
    /// Posição do trecho na receita (0 = "A").
    #[serde(default, skip_serializing_if = "trecho_e_zero")]
    pub trecho: u8,
    pub no: u32,
    pub papel: Papel,
    pub indice: u16,
}

// O serde pede `&T`.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn trecho_e_zero(trecho: &u8) -> bool {
    *trecho == 0
}

impl Chave {
    /// Chave do trecho A.
    pub fn nova(no: u32, papel: Papel, indice: u16) -> Self {
        Chave::no_trecho(0, no, papel, indice)
    }

    /// Chave de uma peça do trecho de posição `trecho`.
    pub fn no_trecho(trecho: u8, no: u32, papel: Papel, indice: u16) -> Self {
        Chave {
            trecho,
            no,
            papel,
            indice,
        }
    }
}

impl std::fmt::Display for Chave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.trecho != 0 {
            write!(f, "trecho {} / ", crate::nome_do_trecho(self.trecho.into()))?;
        }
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
/// `"suporte"`, `"puxador"`, `"pistao"`, `"trilho"`, `"roldana"`, `"dobradica_de_ligacao"`,
/// `"ferragem_de_canto"`, `"tubo_cabideiro"`, `"suporte_cabideiro"`.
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
    /// Metade (a de cima ou a de baixo) do trilho da porta de correr.
    Trilho,
    /// Roldanas de uma folha da porta de correr.
    Roldana,
    /// Dobradiça de ligação entre as folhas da porta de canto em L.
    DobradicaDeLigacao,
    /// Ferragem de canto (carrossel, meia-lua ou canto mágico) no vão do canto.
    FerragemDeCanto,
    /// Tubo do cabideiro (no vão). Fim do enum: a ordem das outras variantes não muda.
    TuboCabideiro,
    /// Suporte do tubo do cabideiro (um por lateral do vão).
    SuporteCabideiro,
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
            TipoFerragem::Trilho => "trilho",
            TipoFerragem::Roldana => "roldana",
            TipoFerragem::DobradicaDeLigacao => "dobradica_de_ligacao",
            TipoFerragem::FerragemDeCanto => "ferragem_de_canto",
            TipoFerragem::TuboCabideiro => "tubo_cabideiro",
            TipoFerragem::SuporteCabideiro => "suporte_cabideiro",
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
            TipoFerragem::Trilho => "trilho de correr",
            TipoFerragem::Roldana => "roldanas",
            TipoFerragem::DobradicaDeLigacao => "dobradiça de ligação",
            TipoFerragem::FerragemDeCanto => "ferragem de canto",
            TipoFerragem::TuboCabideiro => "tubo de cabideiro",
            TipoFerragem::SuporteCabideiro => "suporte de cabideiro",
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
