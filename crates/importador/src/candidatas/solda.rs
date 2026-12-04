//! Solda de vértices: vértices a menos da tolerância linear são o mesmo vértice.

use std::cmp::Ordering;

use super::Tol;
use super::grade::Grade;
use super::preparo::lado_da_grade;
use super::vetor::{Vetor3, celula, comparar_total, distancia2, vizinhas_proximas};

/// União-busca sem recursão; a raiz é sempre o menor índice do conjunto.
pub(super) struct Uniao(Vec<usize>);

impl Uniao {
    pub(super) fn nova(n: usize) -> Self {
        Self((0..n).collect())
    }

    pub(super) fn achar(&mut self, mut x: usize) -> usize {
        let mut raiz = x;
        while self.0[raiz] != raiz {
            raiz = self.0[raiz];
        }
        while self.0[x] != raiz {
            let proximo = self.0[x];
            self.0[x] = raiz;
            x = proximo;
        }
        raiz
    }

    pub(super) fn unir(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.achar(a), self.achar(b));
        if ra != rb {
            self.0[ra.max(rb)] = ra.min(rb);
        }
    }
}

/// Solda os `cantos` a menos de `tol.linear` (fecho transitivo). Devolve o vértice
/// soldado de cada canto e, por vértice soldado, a posição representante: a menor na
/// ordem lexicográfica, que não depende da ordem da entrada.
pub(super) fn soldar(cantos: &[Vetor3], tol: &Tol) -> (Vec<usize>, Vec<Vetor3>) {
    let mut uniao = Uniao::nova(cantos.len());
    let lado = lado_da_grade(tol);
    let limite2 = tol.linear * tol.linear;
    let mut grade = Grade::nova(cantos.len());
    for (i, &p) in cantos.iter().enumerate() {
        let mut identico = false;
        'busca: for c in vizinhas_proximas(p, lado, tol.linear) {
            for j in grade.valores(c) {
                let d2 = distancia2(p, cantos[j]);
                if d2 <= limite2 {
                    uniao.unir(i, j);
                    if d2 == 0.0 {
                        // Cópia exata de um vértice já na grade: ele já cobre a
                        // vizinhança (ver `conexo`); não inserir evita custo quadrático.
                        identico = true;
                        break 'busca;
                    }
                }
            }
        }
        if !identico {
            grade.inserir(celula(p, lado), i);
        }
    }

    let mut id_da_raiz = vec![usize::MAX; cantos.len()];
    let mut representantes: Vec<Vetor3> = Vec::new();
    let mut ids = Vec::with_capacity(cantos.len());
    for (i, &p) in cantos.iter().enumerate() {
        let raiz = uniao.achar(i);
        if id_da_raiz[raiz] == usize::MAX {
            id_da_raiz[raiz] = representantes.len();
            representantes.push(p);
        }
        let id = id_da_raiz[raiz];
        if comparar_total(p, representantes[id]) == Ordering::Less {
            representantes[id] = p;
        }
        ids.push(id);
    }
    (ids, representantes)
}
