//! Parafuso de montagem: a haste pelo furo passante da lateral até o fundo do furo guia da peça
//! que chega, e a cabeça (disco de raio 4 e altura 3) na boca do passante, do lado de fora da
//! lateral.
//!
//! `pecas` = [lateral (o furo passante, de face), peça que chega (o furo guia, de borda)]. O
//! passante atravessa a lateral (a profundidade dele é a espessura), então a boca de fora é o
//! fundo dele. A haste é o eixo comum dos dois furos, com o raio do furo guia.

use modelo::{FerragemAplicada, Id, RegraParafusoMontagem};

use super::juncao::furo_unico;
use super::peca::Peca;
use super::primitivas::{Triangulo, cilindro, escala, norma, subtrai, unitario};
use super::{Desenho, Detalhe, medida_util};

/// Raio e altura da cabeça do parafuso (mm).
const RAIO_DA_CABECA_MM: f64 = 4.0;
const ALTURA_DA_CABECA_MM: f64 = 3.0;

/// Desenha o parafuso de montagem. `pecas` = [lateral, peça que chega].
pub(crate) fn desenhar(
    regra: &RegraParafusoMontagem,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let (Some(lateral), Some(chega)) = (pecas.first(), pecas.get(1)) else {
        return Err("o parafuso precisa da lateral e da peça que chega".to_owned());
    };
    let furos_lateral = lateral.furos(id);
    let furos_chega = chega.furos(id);
    if furos_lateral.len() != 1 || furos_chega.len() != 1 {
        return Err(format!(
            "a furação não é a do parafuso (a lateral tem {} furo(s), a peça que chega {}; são 1 e 1)",
            furos_lateral.len(),
            furos_chega.len()
        ));
    }
    let passante = furo_unico(
        &furos_lateral,
        regra.diametro_passante.mm(),
        true,
        "passante",
    )?;
    let guia = furo_unico(&furos_chega, regra.diametro_guia.mm(), false, "guia")?;

    let raio_guia = medida_util("o diâmetro do furo guia", guia.diametro)? / 2.0;
    medida_util("a profundidade do furo guia", guia.profundidade)?;
    // A boca de fora da lateral é o fundo do passante (ele atravessa a espessura).
    let boca_de_fora = lateral.fundo_movel(&passante);
    let para_fora = escala(lateral.saida_movel(passante.face), -1.0);
    let fundo_do_guia = chega.fundo_movel(&guia);
    let eixo = unitario(subtrai(fundo_do_guia, boca_de_fora))
        .ok_or_else(|| "o passante e o guia do parafuso estão no mesmo ponto".to_owned())?;
    let comprimento_da_haste = norma(subtrai(fundo_do_guia, boca_de_fora));

    let segmentos = detalhe.segmentos();
    let mut triangulos: Vec<Triangulo> = cilindro(
        boca_de_fora,
        para_fora,
        RAIO_DA_CABECA_MM,
        ALTURA_DA_CABECA_MM,
        segmentos,
    );
    triangulos.extend(cilindro(
        boca_de_fora,
        eixo,
        raio_guia,
        comprimento_da_haste,
        segmentos,
    ));
    Ok(Desenho::de(triangulos))
}
