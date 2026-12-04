//! Materiais e texturas do Collada.
//!
//! Cada primitiva de uma geometria traz um símbolo de material; quem liga o símbolo a
//! um material de verdade é a instância da geometria (`instance_geometry/bind_material`).
//! Por isso a mesma geometria instanciada com ligações diferentes vira malhas diferentes.

use crate::cena::{Material, Textura};
use std::collections::HashMap;

/// Os materiais e texturas criados até agora.
#[derive(Default)]
pub(super) struct Materiais {
    pub materiais: Vec<Material>,
    pub texturas: Vec<Textura>,
    por_simbolo: HashMap<String, usize>,
}

impl Materiais {
    /// Material só com o nome do símbolo (não há ligação para ele).
    pub(super) fn so_simbolo(&mut self, simbolo: &str) -> usize {
        if let Some(&i) = self.por_simbolo.get(simbolo) {
            return i;
        }
        self.materiais.push(Material {
            nome: Some(simbolo.to_string()),
            cor_base: [1.0, 1.0, 1.0, 1.0],
            textura_cor_base: None,
            extras: None,
        });
        let indice = self.materiais.len() - 1;
        self.por_simbolo.insert(simbolo.to_string(), indice);
        indice
    }

    /// O material tem textura de cor base cujas coordenadas servem para deduzir o veio.
    pub(super) fn usa_uv(&self, _material: usize) -> bool {
        false
    }
}
