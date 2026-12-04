//! Matrizes 4x4 em ordem coluna-maior (como no glTF): `m[coluna * 4 + linha]`.

/// Matriz identidade.
pub(crate) const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Produto `a · b` (aplica `b` primeiro, depois `a`).
pub(crate) fn multiplicar(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut c = [0.0; 16];
    for coluna in 0..4 {
        for linha in 0..4 {
            let mut soma = 0.0;
            for k in 0..4 {
                soma += a[k * 4 + linha] * b[coluna * 4 + k];
            }
            c[coluna * 4 + linha] = soma;
        }
    }
    c
}

/// Todos os elementos são finitos.
pub(crate) fn finita(m: &[f64; 16]) -> bool {
    m.iter().all(|v| v.is_finite())
}

/// Matriz `T · R · S` a partir de translação, rotação (quaternion x, y, z, w) e escala.
///
/// A rotação é normalizada. Devolve `None` se o quaternion é nulo ou não finito
/// (não existe rotação que ele represente).
pub(crate) fn de_trs(t: [f64; 3], r: [f64; 4], s: [f64; 3]) -> Option<[f64; 16]> {
    // Divide pelo maior módulo antes de somar os quadrados: evita estouro com
    // componentes muito grandes (ou perda de precisão com muito pequenas).
    let maior = r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if !(maior.is_finite() && maior > 0.0) {
        return None;
    }
    let [x, y, z, w] = r.map(|v| v / maior);
    let norma = (x * x + y * y + z * z + w * w).sqrt();
    let [x, y, z, w] = [x / norma, y / norma, z / norma, w / norma];

    let r00 = 1.0 - 2.0 * (y * y + z * z);
    let r01 = 2.0 * (x * y - z * w);
    let r02 = 2.0 * (x * z + y * w);
    let r10 = 2.0 * (x * y + z * w);
    let r11 = 1.0 - 2.0 * (x * x + z * z);
    let r12 = 2.0 * (y * z - x * w);
    let r20 = 2.0 * (x * z - y * w);
    let r21 = 2.0 * (y * z + x * w);
    let r22 = 1.0 - 2.0 * (x * x + y * y);

    Some([
        r00 * s[0],
        r10 * s[0],
        r20 * s[0],
        0.0,
        r01 * s[1],
        r11 * s[1],
        r21 * s[1],
        0.0,
        r02 * s[2],
        r12 * s[2],
        r22 * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ])
}
