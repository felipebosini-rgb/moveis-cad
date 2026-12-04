//! Dobradiça de caneco: caneco na face interna da porta, calço em dois furos na lateral.
//!
//! A geometria serve às três sobreposições sem caso especial: a linha do calço fica a
//! `distancia_calco_borda` (37) da **face interna da porta**, medida para dentro da caixa.
//! Na porta sobreposta (total ou meia) a face interna coincide com a frente da lateral, e a
//! linha cai a 37 da borda da lateral; na porta embutida a linha recua a espessura da porta
//! (37 + espessura). Proposta do programador; a escolha do calço certo para cada
//! sobreposição é do cadastro da dobradiça (e a verificação acusa a troca errada).

use modelo::{Medida, OrigemUsinagem, RegraDobradicaCaneco};

use crate::geometria::{ChapaNoEspaco, Direcao, Eixo, sinal_centros};
use crate::medidas::metade;
use crate::regras::juncao::{face_para, furo, plano, ponto};
use crate::regras::{Calculo, ErroRegra};

/// `a` = lateral (ou divisória, tampo na basculante), `b` = porta. `posicao` = centro da
/// dobradiça ao longo da altura da porta, a partir da ponta de menor coordenada.
pub(crate) fn dobradica(
    r: &RegraDobradicaCaneco,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
    afastamento: Option<Medida>,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let (ca, cb) = (a.caixa(), b.caixa());
    let ka = a.orientacao.z.eixo;
    let nb = b.orientacao.z.eixo;
    let u = Eixo::terceiro(ka, nb).ok_or(ErroRegra::GeometriaInvalida(
        "a porta está paralela à lateral; a dobradiça une porta e lateral em ângulo",
    ))?;
    if ca.max_em(u).min(cb.max_em(u)) <= ca.min_em(u).max(cb.min_em(u)) {
        return Err(ErroRegra::SemContato);
    }
    // Borda da porta do lado da lateral, e o sentido para dentro da porta.
    let (borda, para_dentro) = if sinal_centros(&ca, &cb, ka) <= 0 {
        (cb.min_em(ka), 1)
    } else {
        (cb.max_em(ka), -1)
    };
    let s_n = sinal_centros(&ca, &cb, nb);
    if s_n == 0 {
        return Err(ErroRegra::GeometriaInvalida(
            "a lateral não fica atrás nem à frente da porta",
        ));
    }
    let face_porta = Direcao::nova(nb, s_n > 0);
    let plano_porta = plano(b, face_porta);
    let afast = afastamento.unwrap_or(r.distancia_caneco_borda);
    let zu = cb.min_em(u) + posicao;
    let caneco = furo(
        b,
        face_porta,
        ponto([
            (ka, borda + afast * para_dentro),
            (nb, plano_porta),
            (u, zu),
        ]),
        r.diametro_caneco,
        r.profundidade_caneco,
        false,
        origem,
    );
    let face_lateral = face_para(a, ka, &cb)?;
    let plano_lateral = plano(a, face_lateral);
    let linha = plano_porta + r.distancia_calco_borda * s_n;
    let meio = metade(r.distancia_entre_furos_calco);
    let calco = |dz: Medida| {
        furo(
            a,
            face_lateral,
            ponto([(ka, plano_lateral), (nb, linha), (u, zu + dz)]),
            r.diametro_furo_calco,
            r.profundidade_furo_calco,
            false,
            origem,
        )
    };
    Ok(Calculo {
        usinagens: vec![(1, caneco), (0, calco(-meio)), (0, calco(meio))],
        eixo: u,
    })
}
