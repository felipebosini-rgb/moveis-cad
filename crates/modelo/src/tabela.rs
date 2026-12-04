//! Tabela de objetos de um tipo, indexada pelo identificador.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::id::Id;

/// Mapa ordenado de objetos de um tipo pelo seu [`Id`].
///
/// A ordem é a do UUID, determinística: o mesmo projeto grava sempre o mesmo JSON. Por fora
/// a tabela é só leitura; ela muda apenas dentro de uma transação
/// ([`Projeto::transacao`](crate::Projeto::transacao)). No JSON é um objeto cujas chaves são
/// os UUIDs em texto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tabela<T> {
    itens: BTreeMap<Id<T>, T>,
}

impl<T> Default for Tabela<T> {
    fn default() -> Self {
        Tabela {
            itens: BTreeMap::new(),
        }
    }
}

impl<T> Tabela<T> {
    /// O objeto com este identificador, se existir.
    pub fn obter(&self, id: Id<T>) -> Option<&T> {
        self.itens.get(&id)
    }

    /// Se existe objeto com este identificador.
    pub fn contem(&self, id: Id<T>) -> bool {
        self.itens.contains_key(&id)
    }

    /// Quantidade de objetos.
    pub fn len(&self) -> usize {
        self.itens.len()
    }

    /// Se a tabela está vazia.
    pub fn is_empty(&self) -> bool {
        self.itens.is_empty()
    }

    /// Os objetos em ordem de identificador.
    pub fn iter(&self) -> impl Iterator<Item = (Id<T>, &T)> + '_ {
        self.itens.iter().map(|(id, valor)| (*id, valor))
    }

    /// Os identificadores em ordem.
    pub fn ids(&self) -> impl Iterator<Item = Id<T>> + '_ {
        self.itens.keys().copied()
    }

    pub(crate) fn obter_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        self.itens.get_mut(&id)
    }

    /// Põe `valor` em `id` (`Some`) ou tira (`None`).
    pub(crate) fn definir(&mut self, id: Id<T>, valor: Option<T>) {
        match valor {
            Some(v) => {
                self.itens.insert(id, v);
            }
            None => {
                self.itens.remove(&id);
            }
        }
    }
}
