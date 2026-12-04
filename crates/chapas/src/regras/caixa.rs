//! Junções da caixa: minifix, cavilha e parafuso de montagem (contato borda-face).

use modelo::{Medida, OrigemUsinagem, RegraCavilha, RegraMinifix, RegraParafusoMontagem};

use crate::geometria::ChapaNoEspaco;
use crate::medidas::meio;
use crate::regras::juncao::{com_escareado, face_para, furo, juncao_borda_face, plano, ponto};
use crate::regras::{Calculo, ErroRegra};

/// Ponto da junção na posição dada, no plano de contato e no eixo da chapa que chega: o meio
/// da **espessura dela** (não o meio da faixa em que ela encosta na outra). Assim a haste e a
/// guia de borda ficam centradas na chapa que chega mesmo quando ela passa da ponta da outra
/// (uma base deslocada para baixo por ajuste), e o pino na outra chapa acompanha.
fn ponto_na_juncao(
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
) -> Result<(crate::regras::JuncaoBordaFace, [Medida; 3]), ErroRegra> {
    let j = juncao_borda_face(a, b)?;
    let cb = b.caixa();
    let p = ponto([
        (j.normal.eixo, j.plano),
        (j.eixo_comprimento, j.inicio + posicao),
        (
            j.eixo_espessura,
            meio(cb.min_em(j.eixo_espessura), cb.max_em(j.eixo_espessura)),
        ),
    ]);
    Ok((j, p))
}

/// Minifix: pino na face de A (no eixo da espessura de B), haste pela borda de B e tambor na
/// face de B voltada para o centro de A, a `afastamento` (34) do plano de contato.
pub(crate) fn minifix(
    r: &RegraMinifix,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
    afastamento: Option<Medida>,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let espessura = b.dimensoes.espessura;
    let prof_tambor = r
        .profundidade_tambor_para(espessura)
        .ok_or(ErroRegra::EspessuraNaoServe { espessura })?;
    let (j, p) = ponto_na_juncao(a, b, posicao)?;
    let pino = furo(
        a,
        j.normal,
        p,
        r.diametro_pino,
        r.profundidade_pino,
        false,
        origem,
    );
    let haste = furo(
        b,
        j.normal.oposta(),
        p,
        r.diametro_haste,
        r.profundidade_haste,
        false,
        origem,
    );
    let face_tambor = face_para(b, j.eixo_espessura, &a.caixa())?;
    let dist = afastamento.unwrap_or(r.distancia_centro_borda);
    let q = ponto([
        (j.normal.eixo, j.plano + dist * j.normal.sinal()),
        (j.eixo_comprimento, j.inicio + posicao),
        (j.eixo_espessura, plano(b, face_tambor)),
    ]);
    let tambor = furo(
        b,
        face_tambor,
        q,
        r.diametro_tambor,
        prof_tambor,
        false,
        origem,
    );
    Ok(Calculo {
        usinagens: vec![(0, pino), (1, haste), (1, tambor)],
        eixo: j.eixo_comprimento,
    })
}

/// Cavilha: furo na face de A e na borda de B, no mesmo eixo.
pub(crate) fn cavilha(
    r: &RegraCavilha,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let (j, p) = ponto_na_juncao(a, b, posicao)?;
    Ok(Calculo {
        usinagens: vec![
            (
                0,
                furo(
                    a,
                    j.normal,
                    p,
                    r.diametro,
                    r.profundidade_face,
                    false,
                    origem,
                ),
            ),
            (
                1,
                furo(
                    b,
                    j.normal.oposta(),
                    p,
                    r.diametro,
                    r.profundidade_borda,
                    false,
                    origem,
                ),
            ),
        ],
        eixo: j.eixo_comprimento,
    })
}

/// Parafuso de montagem: passante na face de A, guia na borda de B. O escareado não vira
/// usinagem separada: vai marcado no furo passante (`escareado` da regra), para a máquina.
pub(crate) fn parafuso(
    r: &RegraParafusoMontagem,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let (j, p) = ponto_na_juncao(a, b, posicao)?;
    Ok(Calculo {
        usinagens: vec![
            (
                0,
                com_escareado(
                    furo(
                        a,
                        j.normal,
                        p,
                        r.diametro_passante,
                        a.dimensoes.espessura,
                        true,
                        origem,
                    ),
                    r.escareado,
                ),
            ),
            (
                1,
                furo(
                    b,
                    j.normal.oposta(),
                    p,
                    r.diametro_guia,
                    r.profundidade_guia,
                    false,
                    origem,
                ),
            ),
        ],
        eixo: j.eixo_comprimento,
    })
}
