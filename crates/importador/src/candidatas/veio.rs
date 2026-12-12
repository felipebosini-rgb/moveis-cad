//! Direção do veio a partir da coordenada de textura U.

use super::vetor::{Vetor3, canonizar, escala, normalizar, ponto, soma, sub};
use super::{OrigemVeio, Tol, Util, Veio};

/// Direção 3D em que U cresce com V constante, para um triângulo com UV.
/// `None` se o triângulo não tem UV, se UV é degenerado (determinante ~0) ou se o
/// vetor, projetado no plano da face, some.
fn direcao_u(u: &Util<'_>, normal_da_face: Vetor3) -> Option<Vetor3> {
    if !u.tri.uv_para_veio {
        return None;
    }
    let uvs = u.tri.uvs?;
    let [p0, p1, p2] = u.tri.posicoes;
    let e1 = sub(p1, p0);
    let e2 = sub(p2, p0);
    let (du1, dv1) = (uvs[1][0] - uvs[0][0], uvs[1][1] - uvs[0][1]);
    let (du2, dv2) = (uvs[2][0] - uvs[0][0], uvs[2][1] - uvs[0][1]);
    let det = du1 * dv2 - du2 * dv1;
    let referencia = (du1.abs() + dv1.abs() + du2.abs() + dv2.abs()).powi(2);
    if !det.is_finite() || !referencia.is_finite() || det.abs() <= 1e-9 * referencia {
        return None;
    }
    let t = escala(soma(escala(e1, dv2), escala(e2, -dv1)), 1.0 / det);
    let no_plano = sub(t, escala(normal_da_face, ponto(t, normal_da_face)));
    normalizar(no_plano).map(canonizar)
}

/// Estima o veio com os triângulos `faces` (já filtrados: faces externas com o
/// material dominante). O vetor T de cada triângulo é tratado como eixo. Se todos
/// os válidos concordam com o de maior área dentro de `veio_graus`, devolve a média
/// (ponderada pela área) projetada no plano da face; senão (ou sem UV), `None`.
pub(super) fn estimar(faces: &[&Util<'_>], normal_da_face: Vetor3, tol: &Tol) -> Option<Veio> {
    let validos: Vec<(Vetor3, f64)> = faces
        .iter()
        .filter_map(|u| direcao_u(u, normal_da_face).map(|t| (t, u.area)))
        .collect();
    let (referencia, _) = validos
        .iter()
        .copied()
        .reduce(|melhor, atual| if atual.1 > melhor.1 { atual } else { melhor })?;

    let mut acumulado = [0.0; 3];
    for &(t, area) in &validos {
        let c = ponto(t, referencia);
        // Folga de 1e-12 para o caso de tolerância zero.
        if c.abs() < tol.veio_cos - 1e-12 {
            return None;
        }
        let sinal = if c < 0.0 { -1.0 } else { 1.0 };
        acumulado = soma(acumulado, escala(t, sinal * area));
    }
    let no_plano = sub(
        acumulado,
        escala(normal_da_face, ponto(acumulado, normal_da_face)),
    );
    let direcao = canonizar(normalizar(no_plano)?);
    Some(Veio {
        direcao,
        origem: OrigemVeio::TexturaU,
    })
}
