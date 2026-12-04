//! Identificador fixo e tipado.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

/// Identificador fixo e tipado de um objeto do projeto: não deixa confundir chapa com parede.
///
/// Por dentro é um UUID. O parâmetro `T` só existe para o compilador: `Id<T>` é `Copy`,
/// comparável e ordenável qualquer que seja `T` (as implementações são manuais justamente para
/// não exigir nada de `T`). No JSON é gravado como o texto do UUID, sem invólucro.
pub struct Id<T> {
    uuid: Uuid,
    tipo: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// Novo identificador aleatório (UUID versão 4).
    pub fn novo() -> Self {
        Self::de_uuid(Uuid::new_v4())
    }

    /// Identificador a partir de um UUID conhecido (testes, geração determinística, leitura).
    pub const fn de_uuid(uuid: Uuid) -> Self {
        Self {
            uuid,
            tipo: PhantomData,
        }
    }

    /// O UUID por dentro do identificador.
    pub const fn uuid(self) -> Uuid {
        self.uuid
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, outro: &Self) -> bool {
        self.uuid == outro.uuid
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, outro: &Self) -> Option<Ordering> {
        Some(self.cmp(outro))
    }
}

impl<T> Ord for Id<T> {
    fn cmp(&self, outro: &Self) -> Ordering {
        self.uuid.cmp(&outro.uuid)
    }
}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, estado: &mut H) {
        self.uuid.hash(estado);
    }
}

impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.uuid)
    }
}

impl<T> fmt::Display for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.uuid, f)
    }
}

impl<T> Serialize for Id<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.uuid.serialize(s)
    }
}

impl<'de, T> Deserialize<'de> for Id<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Uuid::deserialize(d).map(Self::de_uuid)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    struct NaoClonavel;

    #[test]
    fn id_nao_exige_nada_do_tipo() {
        let a: Id<NaoClonavel> = Id::de_uuid(Uuid::from_u128(1));
        let b = a;
        assert_eq!(a, b);
        assert!(a < Id::de_uuid(Uuid::from_u128(2)));
    }

    #[test]
    fn id_grava_como_texto() {
        let id: Id<NaoClonavel> = Id::de_uuid(Uuid::from_u128(0xabc));
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, "\"00000000-0000-0000-0000-000000000abc\"");
        let lido: Id<NaoClonavel> = serde_json::from_str(&json).unwrap();
        assert_eq!(lido, id);
    }

    #[test]
    fn ids_novos_sao_diferentes() {
        assert_ne!(Id::<NaoClonavel>::novo(), Id::<NaoClonavel>::novo());
    }
}
