//! Chave estável das ferragens geradas.
//!
//! O modelo usa a mesma [`Chave`] (nó, papel, índice) para chapa e ferragem, e o [`Papel`]
//! só tem papéis de chapa. Decisão do programador, sem mudar o modelo: a ferragem gerada leva
//! `Papel::Outro` com um texto fixo que nomeia o tipo e a junção, e o nó da chapa que chega:
//!
//! - `nó` = nó da chave da chapa que chega (base, porta, prateleira, lateral da gaveta...);
//! - `papel` = `Outro("<tipo>:<papel da que chega>.<índice>><nó>.<papel da que recebe>.<índice>")`,
//!   por exemplo `minifix:base.0>0.lateral_esquerda.0`; o puxador não tem a segunda parte
//!   (`puxador:porta.1`);
//! - `índice` = ordem da ferragem na junção (0, 1, 2... desde o começo da junção); no
//!   suporte, 0 = coluna da frente e 1 = coluna do fundo.
//!
//! Como a chave da ferragem é feita das chaves das duas chapas, ela é tão estável quanto
//! elas: inserir uma divisão não muda as ferragens vizinhas, e se a chapa que recebe mudar
//! (por exemplo, uma divisão horizontal nova vira a base de uma divisória) a junção é outra e
//! os ajustes da antiga ficam órfãos.

use modelo::{Chave, Papel};

/// Tipo de ferragem que o motor gera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TipoFerragem {
    Minifix,
    Cavilha,
    Parafuso,
    Dobradica,
    Corredica,
    Suporte,
    Puxador,
}

impl TipoFerragem {
    pub const fn nome(self) -> &'static str {
        match self {
            TipoFerragem::Minifix => "minifix",
            TipoFerragem::Cavilha => "cavilha",
            TipoFerragem::Parafuso => "parafuso",
            TipoFerragem::Dobradica => "dobradica",
            TipoFerragem::Corredica => "corredica",
            TipoFerragem::Suporte => "suporte",
            TipoFerragem::Puxador => "puxador",
        }
    }
}

/// Nome do papel sem acento e sem espaço (o mesmo do JSON).
pub fn papel_curto(p: &Papel) -> &str {
    match p {
        Papel::LateralEsquerda => "lateral_esquerda",
        Papel::LateralDireita => "lateral_direita",
        Papel::Base => "base",
        Papel::Tampo => "tampo",
        Papel::TravessaFrontal => "travessa_frontal",
        Papel::TravessaTraseira => "travessa_traseira",
        Papel::Fundo => "fundo",
        Papel::Divisoria => "divisoria",
        Papel::PrateleiraFixa => "prateleira_fixa",
        Papel::PrateleiraRegulavel => "prateleira_regulavel",
        Papel::Porta => "porta",
        Papel::FrenteGaveta => "frente_gaveta",
        Papel::FrenteFixa => "frente_fixa",
        Papel::LateralGaveta => "lateral_gaveta",
        Papel::ContrafrenteGaveta => "contrafrente_gaveta",
        Papel::TraseiraGaveta => "traseira_gaveta",
        Papel::FundoGaveta => "fundo_gaveta",
        Papel::Rodape => "rodape",
        Papel::Tamponamento => "tamponamento",
        Papel::Fechamento => "fechamento",
        Papel::Outro(nome) => nome,
    }
}

/// Chave de uma ferragem gerada (ver o [módulo](self)).
pub fn chave_ferragem(
    tipo: TipoFerragem,
    chega: &Chave,
    recebe: Option<&Chave>,
    indice: u16,
) -> Chave {
    let mut texto = format!(
        "{}:{}.{}",
        tipo.nome(),
        papel_curto(&chega.papel),
        chega.indice
    );
    if let Some(r) = recebe {
        texto.push_str(&format!(">{}.{}.{}", r.no, papel_curto(&r.papel), r.indice));
    }
    Chave::nova(chega.no, Papel::Outro(texto), indice)
}

/// Índice `u16` a partir de uma contagem (satura).
pub(crate) fn indice(i: usize) -> u16 {
    u16::try_from(i).unwrap_or(u16::MAX)
}
