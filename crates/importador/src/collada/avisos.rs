//! Avisos para o usuário: frases em português, com o que se repete agregado em contagem.

use std::collections::BTreeMap;

/// Coletor de avisos da leitura.
#[derive(Default)]
pub(super) struct Avisos {
    frases: Vec<String>,
    /// Geometrias ignoradas, por tipo (`convex_mesh`, `spline`, `brep`).
    geometrias_ignoradas: BTreeMap<String, usize>,
}

impl Avisos {
    /// Registra uma frase.
    pub(super) fn adicionar(&mut self, frase: String) {
        self.frases.push(frase);
    }

    /// Registra uma geometria ignorada por ser de um tipo que não é lido.
    pub(super) fn geometria_ignorada(&mut self, tipo: &str) {
        *self
            .geometrias_ignoradas
            .entry(tipo.to_string())
            .or_insert(0) += 1;
    }

    /// As frases, com as contagens agregadas ao final.
    pub(super) fn finalizar(self) -> Vec<String> {
        let mut frases = self.frases;
        for (tipo, quantas) in self.geometrias_ignoradas {
            frases.push(format!(
                "{quantas} {} do tipo \"{tipo}\" {} ignorada{}: só malhas de triângulos \
                 (mesh) são lidas.",
                plural(quantas, "geometria", "geometrias"),
                plural(quantas, "foi", "foram"),
                if quantas == 1 { "" } else { "s" },
            ));
        }
        frases
    }
}

/// Escolhe a forma do singular ou do plural conforme `n`.
pub(super) fn plural<'a>(n: usize, singular: &'a str, plural: &'a str) -> &'a str {
    if n == 1 { singular } else { plural }
}
