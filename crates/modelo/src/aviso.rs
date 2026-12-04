//! Avisos de verificação que o usuário marcou como "ciente".

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::chapa::Chapa;
use crate::id::Id;
use crate::movel::{FerragemAplicada, Movel};

/// Referência tipada a um objeto envolvido num achado de verificação.
///
/// No JSON: `{"tipo": "chapa", "valor": "<uuid>"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum RefObjeto {
    Chapa(Id<Chapa>),
    Ferragem(Id<FerragemAplicada>),
    Movel(Id<Movel>),
}

/// Aviso aceito: o usuário marcou "ciente" e o aviso não volta enquanto as peças envolvidas
/// não mudarem.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AvisoAceito {
    /// Código fixo do achado.
    pub codigo: String,
    /// Peças envolvidas.
    pub objetos: Vec<RefObjeto>,
    /// Impressão digital do conteúdo das peças envolvidas, calculada pelo pacote `chapas`.
    /// Se ela mudar, o aviso volta.
    ///
    /// No JSON é gravada como **texto** decimal (`"1234"`), porque o `Number` do JavaScript
    /// perde precisão acima de 2⁵³ e sistemas externos (o Marcenaria App, por exemplo) leem o
    /// arquivo em Node.
    #[serde(serialize_with = "u64_em_texto", deserialize_with = "u64_de_texto")]
    pub impressao: u64,
}

fn u64_em_texto<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(v)
}

fn u64_de_texto<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    let texto = String::deserialize(d)?;
    texto.parse().map_err(serde::de::Error::custom)
}
