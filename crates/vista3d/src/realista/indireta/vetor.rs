//! Álgebra mínima de vetores `[f32; 3]` do caminho de luz (CPU). Funções pequenas e sem estado, na
//! mesma forma que o WGSL do B2 terá (`dot`, `cross`, `normalize`, ...), para a leitura lado a lado.

pub type V = [f32; 3];

#[inline(always)]
pub fn somar(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline(always)]
pub fn subtrair(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Produto componente a componente.
#[inline(always)]
pub fn multiplicar(a: V, b: V) -> V {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

#[inline(always)]
pub fn escalar(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// `a + b · k`.
#[inline(always)]
pub fn somar_escalado(a: V, b: V, k: f32) -> V {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

#[inline(always)]
pub fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline(always)]
pub fn cruz(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline(always)]
pub fn comprimento(a: V) -> f32 {
    dot(a, a).sqrt()
}

/// Vetor unitário (o vetor nulo volta como está: nunca produz NaN).
#[inline(always)]
pub fn normalizar(a: V) -> V {
    let c = comprimento(a);
    if c > 1e-30 { escalar(a, 1.0 / c) } else { a }
}

#[inline(always)]
pub fn negar(a: V) -> V {
    [-a[0], -a[1], -a[2]]
}

/// Maior componente.
#[inline(always)]
pub fn maximo(a: V) -> f32 {
    a[0].max(a[1]).max(a[2])
}

/// Luminância (primárias sRGB), a mesma de `ceu::luminancia`.
#[inline(always)]
pub fn luminancia(a: V) -> f32 {
    0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2]
}

/// `true` se os três componentes são finitos.
#[inline(always)]
pub fn finito(a: V) -> bool {
    a[0].is_finite() && a[1].is_finite() && a[2].is_finite()
}

/// Base ortonormal `(t, b)` de uma normal unitária `n` (Duff et al., 2017: sem ramos pesados nem
/// trigonometria; é a que o WGSL usará).
#[inline(always)]
pub fn base_ortonormal(n: V) -> (V, V) {
    // `-0.0` conta como positivo (o `select(-1, 1, n.z >= 0)` do WGSL; `copysign` o trataria como
    // negativo e espelharia a base, dando caminhos diferentes para a mesma normal).
    let sinal = if n[2] >= 0.0 { 1.0f32 } else { -1.0 };
    let a = -1.0 / (sinal + n[2]);
    let b = n[0] * n[1] * a;
    (
        [1.0 + sinal * n[0] * n[0] * a, sinal * b, -sinal * n[0]],
        [b, sinal + n[1] * n[1] * a, -n[1]],
    )
}

/// Leva um vetor do espaço tangente (`z` = normal) ao mundo.
#[inline(always)]
pub fn do_espaco_tangente(v: V, n: V) -> V {
    let (t, b) = base_ortonormal(n);
    [
        t[0] * v[0] + b[0] * v[1] + n[0] * v[2],
        t[1] * v[0] + b[1] * v[1] + n[1] * v[2],
        t[2] * v[0] + b[2] * v[1] + n[2] * v[2],
    ]
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_base_ortonormal_e_ortonormal_em_todas_as_direcoes() {
        for n in [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [1.0, -0.0, -0.0],
            [1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            normalizar([1.0, 2.0, 3.0]),
            normalizar([-0.3, 0.1, -0.9]),
        ] {
            let (t, b) = base_ortonormal(n);
            assert!((comprimento(t) - 1.0).abs() < 1e-5, "{n:?}");
            assert!((comprimento(b) - 1.0).abs() < 1e-5, "{n:?}");
            assert!(dot(t, b).abs() < 1e-5 && dot(t, n).abs() < 1e-5 && dot(b, n).abs() < 1e-5);
            // A mesma base para `-0.0` e `+0.0` (a normal de uma parede vertical tem os dois, conforme
            // o enrolamento do triângulo).
            let zero_negativo = [
                n[0],
                if n[1] == 0.0 { -0.0 } else { n[1] },
                if n[2] == 0.0 { -0.0 } else { n[2] },
            ];
            assert_eq!(base_ortonormal(zero_negativo), (t, b), "{n:?}");
            // Mão direita: t × b = n.
            let c = cruz(t, b);
            assert!(comprimento(subtrair(c, n)) < 1e-5, "{n:?}");
        }
    }
}
