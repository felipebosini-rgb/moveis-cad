//! Suporte de prateleira: uma coluna de furos na lateral, 3 acima e 3 abaixo do furo da
//! prateleira (Sistema 32).

use modelo::{Medida, OrigemUsinagem, RegraSuportePrateleira};

use crate::geometria::{ChapaNoEspaco, Eixo};
use crate::medidas::metade;
use crate::regras::juncao::{face_para, furo, plano, ponto};
use crate::regras::{Calculo, ErroRegra, QUEDA_SUPORTE};

/// `a` = lateral (ou divisória), `b` = prateleira deitada. `posicao` = coluna ao longo da
/// profundidade, a partir da frente da lateral. O furo do pino fica [`QUEDA_SUPORTE`] abaixo
/// da face de baixo da prateleira; os outros a cada `passo`, `furos_acima` acima e
/// `furos_abaixo` abaixo dele, só os que cabem em `faixa` (altura do vão; `None` = lateral
/// inteira). Uma ferragem = uma coluna = um suporte físico.
pub(crate) fn suporte(
    r: &RegraSuportePrateleira,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
    faixa: Option<(Medida, Medida)>,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let k = a.orientacao.z.eixo;
    if b.orientacao.z.eixo != Eixo::Z || k == Eixo::Z {
        return Err(ErroRegra::GeometriaInvalida(
            "o suporte une uma lateral em pé e uma prateleira deitada",
        ));
    }
    let u = Eixo::terceiro(k, Eixo::Z).ok_or(ErroRegra::GeometriaInvalida(
        "eixos da lateral e da prateleira",
    ))?;
    let (ca, cb) = (a.caixa(), b.caixa());
    let face_a = face_para(a, k, &cb)?;
    let pa = plano(a, face_a);
    let coluna = ca.min_em(u) + posicao;
    let z_pino = cb.min_em(Eixo::Z) - QUEDA_SUPORTE;
    let (f0, f1) = faixa.unwrap_or_else(|| ca.faixa(Eixo::Z));
    let raio = metade(r.diametro);
    let cabe = |z: Medida| z - raio >= f0 && z + raio <= f1;
    if !cabe(z_pino) {
        return Err(ErroRegra::ForaDaPeca);
    }
    let abaixo = -i32::from(r.furos_abaixo);
    let acima = i32::from(r.furos_acima);
    let usinagens = (abaixo..=acima)
        .map(|j| z_pino + r.passo * j)
        .filter(|z| cabe(*z))
        .map(|z| {
            (
                0,
                furo(
                    a,
                    face_a,
                    ponto([(k, pa), (u, coluna), (Eixo::Z, z)]),
                    r.diametro,
                    r.profundidade,
                    false,
                    origem,
                ),
            )
        })
        .collect();
    Ok(Calculo { usinagens, eixo: u })
}
