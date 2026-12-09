//! Cavilha: um cilindro de diâmetro da regra, de `comprimento` da regra, ao longo do eixo do furo
//! da borda, com metade em cada peça.
//!
//! `pecas` = [lateral (a que recebe o furo de face), peça que chega (o furo de borda)]. O eixo é
//! o do furo da borda (perpendicular à junção); o centro do cilindro fica no plano de contato, o
//! meio da junção. Assim a cavilha atravessa a junção, com metade em cada peça.

use modelo::{FerragemAplicada, Id, RegraCavilha};

use super::juncao::furo_unico;
use super::peca::Peca;
use super::primitivas::{cilindro, escala, soma, subtrai, unitario};
use super::{Desenho, Detalhe, medida_util};

/// Desenha a cavilha. `pecas` = [lateral, peça que chega].
pub(crate) fn desenhar(
    regra: &RegraCavilha,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let (Some(a), Some(b)) = (pecas.first(), pecas.get(1)) else {
        return Err("a cavilha precisa das duas peças da junção".to_owned());
    };
    let furos_a = a.furos(id);
    let furos_b = b.furos(id);
    if furos_a.len() != 1 || furos_b.len() != 1 {
        return Err(format!(
            "a furação não é a da cavilha (a lateral tem {} furo(s), a outra peça {}; são 1 e 1)",
            furos_a.len(),
            furos_b.len()
        ));
    }
    let diametro = regra.diametro.mm();
    let furo_a = furo_unico(&furos_a, diametro, true, "lado da face")?;
    let furo_b = furo_unico(&furos_b, diametro, false, "lado da borda")?;

    let raio = medida_util("o diâmetro da cavilha", furo_b.diametro)? / 2.0;
    let comprimento = medida_util("o comprimento da cavilha", regra.comprimento.mm())?;
    // O eixo é o do furo da borda; o centro fica no meio das duas bocas, que são a mesma junção.
    let eixo = unitario(escala(b.saida_movel(furo_b.face), -1.0))
        .ok_or_else(|| "o furo da borda da cavilha não tem direção".to_owned())?;
    let meio = escala(soma(a.boca_movel(&furo_a), b.boca_movel(&furo_b)), 0.5);
    let inicio = subtrai(meio, escala(eixo, comprimento / 2.0));
    let segmentos = detalhe.segmentos();
    Ok(Desenho::de(cilindro(
        inicio,
        eixo,
        raio,
        comprimento,
        segmentos,
    )))
}
