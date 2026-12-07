//! Pistão a gás (articulador) da frente basculante: dois furos de parafuso na face interna
//! da lateral e dois na face interna da frente, um pistão por lateral.
//!
//! As distâncias vêm da regra ([`RegraPistao`]) e são **proposta do programador, a conferir
//! com a ficha técnica do fabricante**. A fixação da lateral fica a `distancia_lateral_frente`
//! da face interna da frente, medida para dentro da caixa; a da frente fica a
//! `distancia_frente_borda` da borda da frente que está do lado dessa lateral. As duas ficam
//! alturas dadas pelas distâncias do topo da frente: a da frente a `distancia_topo_frente` da
//! borda de cima e a da lateral a `distancia_topo_lateral` (as duas medidas até a borda de
//! cima da frente, na vertical). Os dois furos de cada fixação ficam a `distancia_entre_furos`
//! um do outro, ao longo da altura da frente.
//!
//! O motor procura a posição (`posicao`) da fixação da frente, desviando das dobradiças e
//! dos furos de junção; a fixação da lateral a acompanha, mantendo a diferença entre as duas
//! distâncias do topo (com as duas iguais, ficam na mesma altura).

use modelo::{Medida, OrigemUsinagem, RegraPistao};

use crate::geometria::{ChapaNoEspaco, Direcao, Eixo, sinal_centros};
use crate::medidas::metade;
use crate::regras::juncao::{face_para, furo, plano, ponto};
use crate::regras::{Calculo, ErroRegra};

/// `a` = lateral, `b` = frente basculante. `posicao` = centro da fixação da frente ao longo da
/// altura da frente, a partir da ponta de menor coordenada.
pub(crate) fn pistao(
    r: &RegraPistao,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let (ca, cb) = (a.caixa(), b.caixa());
    let ka = a.orientacao.z.eixo;
    let nb = b.orientacao.z.eixo;
    let u = Eixo::terceiro(ka, nb).ok_or(ErroRegra::GeometriaInvalida(
        "a frente está paralela à lateral; o pistão une frente e lateral em ângulo",
    ))?;
    if ca.max_em(u).min(cb.max_em(u)) <= ca.min_em(u).max(cb.min_em(u)) {
        return Err(ErroRegra::SemContato);
    }
    // Borda da frente do lado da lateral, e o sentido para dentro da frente.
    let (borda, para_dentro) = if sinal_centros(&ca, &cb, ka) <= 0 {
        (cb.min_em(ka), 1)
    } else {
        (cb.max_em(ka), -1)
    };
    let s_n = sinal_centros(&ca, &cb, nb);
    if s_n == 0 {
        return Err(ErroRegra::GeometriaInvalida(
            "a lateral não fica atrás nem à frente da frente",
        ));
    }
    let face_frente = Direcao::nova(nb, s_n > 0);
    let plano_frente = plano(b, face_frente);
    let zu = cb.min_em(u) + posicao;
    // A fixação da lateral acompanha a da frente: mais perto do topo (distância menor) fica
    // mais alta.
    let zu_lateral = zu + (r.distancia_topo_frente - r.distancia_topo_lateral);
    let meio = metade(r.distancia_entre_furos);
    let na_frente = |dz: Medida| {
        furo(
            b,
            face_frente,
            ponto([
                (ka, borda + r.distancia_frente_borda * para_dentro),
                (nb, plano_frente),
                (u, zu + dz),
            ]),
            r.diametro_furo,
            r.profundidade_furo_frente,
            false,
            origem,
        )
    };
    let face_lateral = face_para(a, ka, &cb)?;
    let plano_lateral = plano(a, face_lateral);
    let linha = plano_frente + r.distancia_lateral_frente * s_n;
    let na_lateral = |dz: Medida| {
        furo(
            a,
            face_lateral,
            ponto([(ka, plano_lateral), (nb, linha), (u, zu_lateral + dz)]),
            r.diametro_furo,
            r.profundidade_furo_lateral,
            false,
            origem,
        )
    };
    Ok(Calculo {
        usinagens: vec![
            (0, na_lateral(-meio)),
            (0, na_lateral(meio)),
            (1, na_frente(-meio)),
            (1, na_frente(meio)),
        ],
        eixo: u,
    })
}
