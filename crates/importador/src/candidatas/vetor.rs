//! Operações mínimas com vetores 3D, usadas pela medição.

use std::cmp::Ordering;

/// Vetor (ou ponto) 3D.
pub(super) type Vetor3 = [f64; 3];

/// Tolerância usada para decidir empates entre componentes ao canonizar e comparar
/// vetores unitários.
pub(super) const EPS_CANONICO: f64 = 1e-9;

pub(super) fn soma(a: Vetor3, b: Vetor3) -> Vetor3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(super) fn sub(a: Vetor3, b: Vetor3) -> Vetor3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn escala(a: Vetor3, k: f64) -> Vetor3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub(super) fn ponto(a: Vetor3, b: Vetor3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cruz(a: Vetor3, b: Vetor3) -> Vetor3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn norma(a: Vetor3) -> f64 {
    ponto(a, a).sqrt()
}

/// Normaliza o vetor; `None` se a norma for zero ou não finita.
pub(super) fn normalizar(a: Vetor3) -> Option<Vetor3> {
    let n = norma(a);
    if n.is_finite() && n > 0.0 {
        Some([a[0] / n, a[1] / n, a[2] / n])
    } else {
        None
    }
}

pub(super) fn finito(a: Vetor3) -> bool {
    a.iter().all(|x| x.is_finite())
}

/// Escolhe o sinal de um eixo (a direção vale a menos de sinal): a primeira
/// componente cujo módulo está (dentro de [`EPS_CANONICO`]) no máximo fica positiva.
/// Também troca `-0.0` por `0.0`, para a comparação ser estável.
pub(super) fn canonizar(a: Vetor3) -> Vetor3 {
    let maior = a.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    let indice = a
        .iter()
        .position(|x| x.abs() >= maior - EPS_CANONICO)
        .unwrap_or(0);
    let sinal = if a[indice] < 0.0 { -1.0 } else { 1.0 };
    [sinal * a[0] + 0.0, sinal * a[1] + 0.0, sinal * a[2] + 0.0]
}

/// Célula (inteira) de uma grade espacial de lado `lado`, para busca por vizinhança.
pub(super) fn celula(a: Vetor3, lado: f64) -> [i64; 3] {
    // `as` satura em vez de dar pânico, mesmo com valores enormes.
    [
        (a[0] / lado).floor() as i64,
        (a[1] / lado).floor() as i64,
        (a[2] / lado).floor() as i64,
    ]
}

/// Células que podem conter pontos a no máximo `margem` de `a`, numa grade de lado
/// `lado` (com `lado >= margem`): a célula de `a` e, em cada eixo, a vizinha do lado
/// em que `a` está a menos de `margem` da fronteira. Na prática 1 a 8 células, em vez
/// das 27 de uma busca cega.
pub(super) fn vizinhas_proximas(
    a: Vetor3,
    lado: f64,
    margem: f64,
) -> impl Iterator<Item = [i64; 3]> {
    let base = celula(a, lado);
    let relativa = margem / lado;
    // Por eixo: deslocamentos a testar (o primeiro é sempre 0) e quantos são.
    let por_eixo = a.map(|x| {
        let q = x / lado;
        let fracao = q - q.floor();
        let mut o = [0i64; 3];
        let mut n = 1;
        if fracao < relativa {
            o[n] = -1;
            n += 1;
        }
        if fracao > 1.0 - relativa {
            o[n] = 1;
            n += 1;
        }
        (o, n)
    });
    (0..por_eixo[0].1).flat_map(move |i| {
        (0..por_eixo[1].1).flat_map(move |j| {
            (0..por_eixo[2].1).map(move |k| {
                [
                    base[0].saturating_add(por_eixo[0].0[i]),
                    base[1].saturating_add(por_eixo[1].0[j]),
                    base[2].saturating_add(por_eixo[2].0[k]),
                ]
            })
        })
    })
}

pub(super) fn distancia2(a: Vetor3, b: Vetor3) -> f64 {
    let d = sub(a, b);
    ponto(d, d)
}

/// Comparação lexicográfica exata (ordem total), útil para ordenar direções.
pub(super) fn comparar_total(a: Vetor3, b: Vetor3) -> Ordering {
    a[0].total_cmp(&b[0])
        .then_with(|| a[1].total_cmp(&b[1]))
        .then_with(|| a[2].total_cmp(&b[2]))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn produto_vetorial_e_escalar() {
        assert_eq!(cruz([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(ponto([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]), 32.0);
        assert_eq!(soma([1.0, 2.0, 3.0], [1.0, 1.0, 1.0]), [2.0, 3.0, 4.0]);
        assert_eq!(sub([1.0, 2.0, 3.0], [1.0, 1.0, 1.0]), [0.0, 1.0, 2.0]);
        assert_eq!(escala([1.0, 2.0, 3.0], 2.0), [2.0, 4.0, 6.0]);
    }

    #[test]
    fn normalizar_recusa_zero_e_nao_finito() {
        assert_eq!(normalizar([0.0, 0.0, 0.0]), None);
        assert_eq!(normalizar([f64::NAN, 0.0, 1.0]), None);
        assert_eq!(normalizar([f64::INFINITY, 0.0, 1.0]), None);
        assert_eq!(normalizar([0.0, 3.0, 4.0]), Some([0.0, 0.6, 0.8]));
    }

    #[test]
    fn canonizar_deixa_maior_componente_positiva() {
        assert_eq!(canonizar([-1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
        assert_eq!(canonizar([0.2, -0.9, 0.1]), [-0.2, 0.9, -0.1]);
        assert_eq!(canonizar([0.0, 0.0, -1.0]), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn canonizar_empate_de_modulo_usa_primeira_componente() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let a = canonizar([-s, s, 0.0]);
        let b = canonizar([s, -s + 1e-12, 0.0]);
        assert_eq!(a, [s, -s, 0.0]);
        assert!((b[0] - s).abs() < 1e-9 && b[1] < 0.0);
    }

    #[test]
    fn canonizar_nao_deixa_zero_negativo() {
        let c = canonizar([-1.0, -0.0, 0.0]);
        assert!(c[1].is_sign_positive() && c[2].is_sign_positive());
    }

    #[test]
    fn celulas_proximas_cobrem_pontos_proximos() {
        let lado = 0.03;
        let a = [1.0, 2.0, 3.0];
        let b = [1.0 + 0.029, 2.0 - 0.029, 3.0 + 0.029];
        assert!(vizinhas_proximas(a, lado, 0.03).any(|c| c == celula(b, lado)));
        assert!(vizinhas_proximas(b, lado, 0.03).any(|c| c == celula(a, lado)));
        // Longe das fronteiras basta a própria célula.
        assert_eq!(
            vizinhas_proximas([0.015, 0.015, 0.015], lado, 0.004).count(),
            1
        );
        // Junto de uma fronteira em cada eixo: 2 x 2 x 2 células.
        assert_eq!(
            vizinhas_proximas([0.0301, 0.0299, 0.0301], lado, 0.004).count(),
            8
        );
        // Valores enormes não dão pânico.
        let _ = celula([1e300, -1e300, f64::MAX], 1e-6);
    }

    #[test]
    fn comparar_total_e_lexicografica() {
        assert_eq!(
            comparar_total([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            Ordering::Less
        );
        assert_eq!(
            comparar_total([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            Ordering::Equal
        );
    }
}
