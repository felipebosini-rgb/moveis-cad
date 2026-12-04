//! Fonte de identificadores novos, injetada no motor para que a geração seja determinística
//! nos testes.

use uuid::Uuid;

/// De onde vêm os identificadores das chapas e ferragens que ainda não existiam no projeto.
///
/// O motor pede identificadores sempre na mesma ordem (chapas por chave, depois ferragens por
/// chave): a mesma entrada com a mesma fonte produz a mesma saída.
pub trait FonteIds {
    /// Um UUID novo.
    fn novo_uuid(&mut self) -> Uuid;
}

/// UUID versão 4 aleatório: o uso normal no programa.
#[derive(Clone, Copy, Debug, Default)]
pub struct IdsAleatorios;

impl FonteIds for IdsAleatorios {
    fn novo_uuid(&mut self) -> Uuid {
        Uuid::new_v4()
    }
}

/// UUIDs em sequência a partir de um número: para testes e resultados gravados.
#[derive(Clone, Copy, Debug)]
pub struct IdsSequenciais {
    proximo: u128,
}

impl IdsSequenciais {
    /// Começa em `inicio` (o primeiro UUID é `Uuid::from_u128(inicio)`).
    pub const fn novo(inicio: u128) -> Self {
        IdsSequenciais { proximo: inicio }
    }
}

impl FonteIds for IdsSequenciais {
    fn novo_uuid(&mut self) -> Uuid {
        let id = Uuid::from_u128(self.proximo);
        self.proximo = self.proximo.wrapping_add(1);
        id
    }
}

impl<F: FonteIds + ?Sized> FonteIds for &mut F {
    fn novo_uuid(&mut self) -> Uuid {
        (**self).novo_uuid()
    }
}
