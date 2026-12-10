//! Preparação da malha: descarta degenerados, ordena de forma independente da ordem
//! de entrada, marca lascas e remove faces duplicadas.

use std::cmp::Ordering;

use super::grade::Grade;
use super::vetor::{
    Vetor3, canonizar, celula, comparar_total, cruz, distancia2, escala, finito, ponto, sub,
    vizinhas_proximas,
};
use super::{Tol, Triangulo, Util};

/// Dobro da área abaixo do qual o triângulo é degenerado (mm²).
const AREA2_MINIMA_ABS: f64 = 1e-9;
/// Razão entre o dobro da área e o quadrado da maior aresta abaixo da qual o
/// triângulo é degenerado (fino demais para ter normal confiável).
const AREA2_MINIMA_REL: f64 = 1e-9;
/// Menor lado de célula usado nas grades de vizinhança (mm).
const LADO_MINIMO_GRADE: f64 = 1e-6;
/// Lado da célula em múltiplos da tolerância: células maiores que a tolerância
/// deixam poucas vizinhas a consultar.
const CELULA_EM_TOLERANCIAS: f64 = 8.0;

/// Permutações dos três vértices, para comparar triângulos em qualquer ordem.
const PERMUTACOES: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

/// Lado das células das grades de vizinhança para a tolerância linear dada.
pub(super) fn lado_da_grade(tol: &Tol) -> f64 {
    (tol.linear * CELULA_EM_TOLERANCIAS).max(LADO_MINIMO_GRADE)
}

/// Valida as posições (`None` se alguma não for finita), descarta os triângulos de
/// área ~0, marca as lascas (menor altura < tolerância linear) e ordena por uma chave
/// total que não depende da ordem de entrada. As duplicatas saem depois, em
/// [`remover_duplicatas`], só se alguma direção passar na checagem barata.
pub(super) fn preparar<'a>(triangulos: &'a [Triangulo], tol: &Tol) -> Option<Vec<Util<'a>>> {
    if triangulos
        .iter()
        .any(|t| !t.posicoes.iter().all(|p| finito(*p)))
    {
        return None;
    }
    let mut uteis = Vec::with_capacity(triangulos.len());
    for tri in triangulos {
        let [p0, p1, p2] = tri.posicoes;
        let (e1, e2) = (sub(p1, p0), sub(p2, p0));
        let n = cruz(e1, e2);
        let dobro = ponto(n, n).sqrt();
        let maior2 = ponto(e1, e1)
            .max(ponto(e2, e2))
            .max(ponto(sub(p2, p1), sub(p2, p1)));
        if !dobro.is_finite() || !maior2.is_finite() {
            return None;
        }
        if dobro <= AREA2_MINIMA_ABS || dobro <= AREA2_MINIMA_REL * maior2 {
            continue;
        }
        let normal = escala(n, 1.0 / dobro);
        let mut chave = tri.posicoes;
        chave.sort_by(|a, b| comparar_total(*a, *b));
        uteis.push(Util {
            tri,
            normal,
            normal_canonica: canonizar(normal),
            area: dobro / 2.0,
            lasca: dobro / maior2.sqrt() < tol.linear,
            chave,
        });
    }
    uteis.sort_unstable_by(comparar_uteis);
    Some(uteis)
}

fn comparar_uvs(a: &Option<[[f64; 2]; 3]>, b: &Option<[[f64; 2]; 3]>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => x
            .iter()
            .flatten()
            .zip(y.iter().flatten())
            .map(|(p, q)| p.total_cmp(q))
            .find(|o| *o != Ordering::Equal)
            .unwrap_or(Ordering::Equal),
    }
}

/// Ordem total: área decrescente, normal canonizada, vértices ordenados, material e
/// UVs. Não depende da posição do triângulo na lista de entrada nem do sentido.
fn comparar_uteis(a: &Util<'_>, b: &Util<'_>) -> Ordering {
    b.area
        .total_cmp(&a.area)
        .then_with(|| comparar_total(a.normal_canonica, b.normal_canonica))
        .then_with(|| {
            a.chave
                .iter()
                .zip(&b.chave)
                .map(|(p, q)| comparar_total(*p, *q))
                .find(|o| *o != Ordering::Equal)
                .unwrap_or(Ordering::Equal)
        })
        .then_with(|| a.tri.material.cmp(&b.tri.material))
        .then_with(|| comparar_uvs(&a.tri.uvs, &b.tri.uvs))
        .then_with(|| a.tri.uv_para_veio.cmp(&b.tri.uv_para_veio))
}

fn centroide(u: &Util<'_>) -> Vetor3 {
    let [a, b, c] = u.tri.posicoes;
    [
        (a[0] + b[0] + c[0]) / 3.0,
        (a[1] + b[1] + c[1]) / 3.0,
        (a[2] + b[2] + c[2]) / 3.0,
    ]
}

/// Mesmos três vértices (em qualquer ordem), cada um a no máximo `limite` do outro.
fn mesmos_vertices(a: &Util<'_>, b: &Util<'_>, limite: f64) -> bool {
    let l2 = limite * limite;
    PERMUTACOES
        .iter()
        .any(|perm| (0..3).all(|i| distancia2(a.tri.posicoes[i], b.tri.posicoes[perm[i]]) <= l2))
}

/// Remove triângulos coincidentes (dupla face, faces repetidas), ficando com o
/// primeiro na ordem total. Sem isso as áreas das faces seriam somadas em dobro.
pub(super) fn remover_duplicatas<'a>(ordenados: Vec<Util<'a>>, tol: &Tol) -> Vec<Util<'a>> {
    let lado = lado_da_grade(tol);
    let mut grade = Grade::nova(ordenados.len());
    let mut mantidos: Vec<Util<'a>> = Vec::with_capacity(ordenados.len());
    for u in ordenados {
        let centro = centroide(&u);
        let base = celula(centro, lado);
        let duplicado = vizinhas_proximas(centro, lado, tol.linear).any(|c| {
            grade
                .valores(c)
                .any(|i| mesmos_vertices(&mantidos[i], &u, tol.linear))
        });
        if !duplicado {
            grade.inserir(base, mantidos.len());
            mantidos.push(u);
        }
    }
    mantidos
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::candidatas::Tolerancias;

    fn tol() -> Tol {
        Tol::nova(&Tolerancias::default()).expect("tolerâncias válidas")
    }

    fn tri(a: Vetor3, b: Vetor3, c: Vetor3) -> Triangulo {
        Triangulo {
            posicoes: [a, b, c],
            uvs: None,
            uv_para_veio: true,
            material: None,
        }
    }

    fn exemplo() -> Vec<Triangulo> {
        vec![
            tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]),
            tri([0.0, 0.0, 5.0], [20.0, 0.0, 5.0], [0.0, 20.0, 5.0]),
            tri([0.0, 0.0, 0.0], [0.0, 10.0, 0.0], [0.0, 0.0, 10.0]),
            tri([3.0, 0.0, 0.0], [3.0, 7.0, 0.0], [3.0, 0.0, 9.0]),
        ]
    }

    fn chaves(uteis: &[Util<'_>]) -> Vec<[Vetor3; 3]> {
        uteis.iter().map(|u| u.chave).collect()
    }

    #[test]
    fn ordem_nao_depende_da_entrada_nem_do_sentido() {
        let base = exemplo();
        let referencia = chaves(&preparar(&base, &tol()).expect("válida"));
        // Áreas decrescentes.
        let areas: Vec<f64> = preparar(&base, &tol())
            .expect("válida")
            .iter()
            .map(|u| u.area)
            .collect();
        assert!(areas.windows(2).all(|p| p[0] >= p[1]));

        let mut invertida = base.clone();
        invertida.reverse();
        assert_eq!(
            chaves(&preparar(&invertida, &tol()).expect("válida")),
            referencia
        );

        let espelhada: Vec<Triangulo> = base
            .iter()
            .map(|t| tri(t.posicoes[0], t.posicoes[2], t.posicoes[1]))
            .collect();
        assert_eq!(
            chaves(&preparar(&espelhada, &tol()).expect("válida")),
            referencia
        );
    }

    #[test]
    fn descarta_degenerados_e_recusa_nao_finitos() {
        let mut m = exemplo();
        m.push(tri([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [5.0, 5.0, 5.0]));
        assert_eq!(preparar(&m, &tol()).expect("válida").len(), 4);
        m.push(tri([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        assert!(preparar(&m, &tol()).is_none());
    }

    #[test]
    fn marca_lascas_pela_menor_altura() {
        let m = vec![
            tri([0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [50.0, 0.029, 0.0]),
            tri([0.0, 0.0, 1.0], [100.0, 0.0, 1.0], [50.0, 0.031, 1.0]),
        ];
        let uteis = preparar(&m, &tol()).expect("válida");
        assert_eq!(uteis.len(), 2);
        let lascas: Vec<bool> = uteis.iter().map(|u| u.lasca).collect();
        assert_eq!(lascas.iter().filter(|l| **l).count(), 1);
    }

    #[test]
    fn duplicatas_saem_em_qualquer_ordem_de_vertices() {
        let a = tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]);
        let girado = tri(a.posicoes[1], a.posicoes[2], a.posicoes[0]);
        let invertido = tri(a.posicoes[0], a.posicoes[2], a.posicoes[1]);
        let com_ruido = tri([0.01, 0.0, 0.0], [10.0, 0.01, 0.0], [0.0, 10.0, 0.01]);
        let longe = tri([0.0, 0.0, 0.5], [10.0, 0.0, 0.5], [0.0, 10.0, 0.5]);
        let m = vec![a, girado, invertido, com_ruido, longe];
        let uteis = preparar(&m, &tol()).expect("válida");
        assert_eq!(uteis.len(), 5);
        let sem = remover_duplicatas(uteis, &tol());
        // Sobram o triângulo original e o que está 0,5 mm acima.
        assert_eq!(sem.len(), 2);
    }

    #[test]
    fn duplicatas_com_deslocamento_maior_que_a_tolerancia_ficam() {
        let a = tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]);
        let b = tri([0.05, 0.0, 0.0], [10.05, 0.0, 0.0], [0.05, 10.0, 0.0]);
        let m = [a, b];
        let uteis = preparar(&m, &tol()).expect("válida");
        assert_eq!(remover_duplicatas(uteis, &tol()).len(), 2);
    }
}
