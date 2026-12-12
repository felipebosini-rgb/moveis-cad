//! Gabarito de laudo esperado (`<nome>.laudo.json`) e comparação agregada para Q0/medir.

use std::collections::BTreeMap;

use modelo::ParteDaMalha;
use serde::{Deserialize, Serialize};

use crate::{Codigo, Gravidade, Laudo};

/// Um item esperado no arquivo `<nome>.laudo.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemGabarito {
    pub codigo: Codigo,
    pub gravidade: Gravidade,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parte: Option<ParteDaMalha>,
    pub quantidade: u64,
}

/// Arquivo `<nome>.laudo.json` ao lado de cada bloco de teste.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GabaritoEsperado {
    pub achados: Vec<ItemGabarito>,
}

/// Contadores agregados por código (sem nenhum dado identificável de arquivo ou nó).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetricaCodigo {
    pub acertos: u64,
    pub faltas: u64,
    pub falsos_positivos: u64,
}

/// Compara um [`Laudo`] produzido com um [`GabaritoEsperado`] e acumula na tabela agregada por
/// [`Codigo`].
pub fn acumular_comparacao(
    esperado: &GabaritoEsperado,
    obtido: &Laudo,
    tabela: &mut BTreeMap<Codigo, MetricaCodigo>,
) {
    let mut exp_cods: BTreeMap<Codigo, u64> = BTreeMap::new();
    for item in &esperado.achados {
        *exp_cods.entry(item.codigo).or_insert(0) += 1;
    }
    let mut obt_cods: BTreeMap<Codigo, u64> = BTreeMap::new();
    for ach in &obtido.achados {
        *obt_cods.entry(ach.codigo).or_insert(0) += 1;
    }

    for &cod in &Codigo::TODOS {
        let e = exp_cods.get(&cod).copied().unwrap_or(0);
        let o = obt_cods.get(&cod).copied().unwrap_or(0);
        if e == 0 && o == 0 {
            continue;
        }
        let m = tabela.entry(cod).or_default();
        if e > 0 && o > 0 {
            m.acertos += 1;
        } else if e > 0 {
            m.faltas += 1;
        } else {
            m.falsos_positivos += 1;
        }
    }
}
