//! Avisos para o usuário: frases em português, com o que se repete agregado em contagem.

use std::collections::{BTreeMap, BTreeSet};

/// Coletor de avisos da leitura.
#[derive(Default)]
pub(super) struct Avisos {
    frases: Vec<String>,
    /// Geometrias ignoradas, por tipo (`convex_mesh`, `spline`, `brep`).
    geometrias_ignoradas: BTreeMap<String, usize>,
    /// Geometrias com mais de um `TEXCOORD` cuja textura não disse qual usar.
    uv_ambiguas: BTreeSet<String>,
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

    /// Registra uma geometria com vários `TEXCOORD` sem como saber qual a textura usa.
    pub(super) fn uv_ambigua(&mut self, geometria: &str) {
        self.uv_ambiguas.insert(geometria.to_string());
    }

    /// As frases, com as contagens agregadas ao final.
    pub(super) fn finalizar(self) -> Vec<String> {
        let mut frases = self.frases;
        if !self.uv_ambiguas.is_empty() {
            let sufixo = "tem mais de um conjunto de coordenadas de textura (TEXCOORD) e a \
                          textura não diz qual usar (falta bind_vertex_input); as coordenadas \
                          de textura foram ignoradas e o veio não foi deduzido.";
            frases.push(if self.uv_ambiguas.len() == 1 {
                let nome = self.uv_ambiguas.iter().next().cloned().unwrap_or_default();
                format!("A geometria \"{nome}\" {sufixo}")
            } else {
                format!(
                    "{} geometrias têm mais de um conjunto de coordenadas de textura \
                     (TEXCOORD) e a textura não diz qual usar (falta bind_vertex_input); as \
                     coordenadas de textura delas foram ignoradas e o veio não foi deduzido.",
                    self.uv_ambiguas.len()
                )
            });
        }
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
