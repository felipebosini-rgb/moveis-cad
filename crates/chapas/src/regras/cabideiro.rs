//! Suporte do tubo do cabideiro: uma coluna de furos de face na lateral (ou divisória) que olha
//! para o vão. O tubo não fura nada (ver [`calcular`](crate::regras::calcular)).
//!
//! `posicao` é a coordenada Z do eixo do tubo; `afastamento` é a coordenada Y do centro dos
//! furos (meio da profundidade livre); `faixa` é o trecho de X do vão, que diz de que lado da
//! peça fica o vão (a peça está do lado esquerdo do vão: a face é a de +X; do direito: a de −X).

use modelo::{Medida, OrigemUsinagem, RegraSuporteCabideiro};

use crate::geometria::{ChapaNoEspaco, Direcao, Eixo};
use crate::medidas::metade;
use crate::regras::juncao::{furo, plano, ponto};
use crate::regras::{Calculo, ErroRegra};

/// `a` = lateral ou divisória em pé. Os furos ficam `distancia_entre_furos` um do outro,
/// centrados em `z_eixo`, todos no mesmo `y`. Se algum furo cair fora da peça (em Z ou em Y,
/// pela profundidade), nenhum sai: o erro é `ForaDaPeca`.
pub(crate) fn suporte(
    r: &RegraSuporteCabideiro,
    a: &ChapaNoEspaco,
    z_eixo: Medida,
    y: Medida,
    vao_x: (Medida, Medida),
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    if a.orientacao.z.eixo != Eixo::X {
        return Err(ErroRegra::GeometriaInvalida(
            "o suporte do cabideiro prende uma lateral ou divisória em pé",
        ));
    }
    let ca = a.caixa();
    let (f0, f1) = vao_x;
    // A peça do lado esquerdo do vão olha para +X; a do lado direito, para −X.
    let do_lado_esquerdo = ca.centro_duplo(Eixo::X) < i64::from(f0.um()) + i64::from(f1.um());
    let normal = Direcao::nova(Eixo::X, do_lado_esquerdo);
    let face = plano(a, normal);
    let n = i32::from(r.furos);
    let deslocamento = metade(r.distancia_entre_furos * (n - 1));
    let raio = metade(r.diametro_furo);
    if y - raio < ca.min_em(Eixo::Y) || y + raio > ca.max_em(Eixo::Y) {
        return Err(ErroRegra::ForaDaPeca);
    }
    let mut usinagens = Vec::new();
    for i in 0..n {
        let z = z_eixo - deslocamento + r.distancia_entre_furos * i;
        if z - raio < ca.min_em(Eixo::Z) || z + raio > ca.max_em(Eixo::Z) {
            return Err(ErroRegra::ForaDaPeca);
        }
        usinagens.push((
            0,
            furo(
                a,
                normal,
                ponto([(Eixo::X, face), (Eixo::Y, y), (Eixo::Z, z)]),
                r.diametro_furo,
                r.profundidade_furo,
                false,
                origem,
            ),
        ));
    }
    Ok(Calculo {
        usinagens,
        eixo: Eixo::Z,
    })
}
