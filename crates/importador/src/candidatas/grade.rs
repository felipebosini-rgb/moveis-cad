//! Grade espacial simples (células inteiras) para buscas por vizinhança.
//!
//! Usa um hasher barato (multiplicativo) em vez do SipHash padrão: as chaves são
//! coordenadas de células geradas pelo próprio pacote, sem entrada hostil, e a
//! malha pode ter milhões de triângulos.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Hasher multiplicativo (estilo FxHash).
#[derive(Default)]
pub(super) struct HasherRapido(u64);

const SEMENTE: u64 = 0x517c_c1b7_2722_0a95;

impl Hasher for HasherRapido {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }

    fn write_u64(&mut self, valor: u64) {
        self.0 = (self.0.rotate_left(5) ^ valor).wrapping_mul(SEMENTE);
    }

    fn write_i64(&mut self, valor: i64) {
        self.write_u64(valor as u64);
    }

    fn write_usize(&mut self, valor: usize) {
        self.write_u64(valor as u64);
    }
}

const FIM: usize = usize::MAX;

/// Mapa de célula para lista de valores (`usize`), em listas encadeadas num único
/// vetor (sem uma alocação por célula).
pub(super) struct Grade {
    cabecas: HashMap<[i64; 3], usize, BuildHasherDefault<HasherRapido>>,
    /// `(valor, próximo)`; o próximo é o item inserido antes na mesma célula.
    itens: Vec<(usize, usize)>,
}

impl Grade {
    pub(super) fn nova(capacidade: usize) -> Self {
        Self {
            cabecas: HashMap::with_capacity_and_hasher(capacidade, BuildHasherDefault::default()),
            itens: Vec::with_capacity(capacidade),
        }
    }

    pub(super) fn inserir(&mut self, celula: [i64; 3], valor: usize) {
        let proximo = self.cabecas.get(&celula).copied().unwrap_or(FIM);
        self.cabecas.insert(celula, self.itens.len());
        self.itens.push((valor, proximo));
    }

    /// Valores da célula, do inserido por último para o primeiro.
    pub(super) fn valores(&self, celula: [i64; 3]) -> impl Iterator<Item = usize> + '_ {
        let mut atual = self.cabecas.get(&celula).copied().unwrap_or(FIM);
        std::iter::from_fn(move || {
            let (valor, proximo) = *self.itens.get(atual)?;
            atual = proximo;
            Some(valor)
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn insere_e_percorre_por_celula() {
        let mut g = Grade::nova(4);
        g.inserir([0, 0, 0], 10);
        g.inserir([1, 0, 0], 20);
        g.inserir([0, 0, 0], 30);
        assert_eq!(g.valores([0, 0, 0]).collect::<Vec<_>>(), vec![30, 10]);
        assert_eq!(g.valores([1, 0, 0]).collect::<Vec<_>>(), vec![20]);
        assert_eq!(g.valores([5, 5, 5]).count(), 0);
    }
}
