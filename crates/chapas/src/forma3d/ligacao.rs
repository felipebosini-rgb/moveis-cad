//! Dobradiça de ligação da porta de canto em L: o caneco na folha de S e o calço na folha de P, as
//! duas folhas em ângulo reto.
//!
//! `pecas` = [folha de P (os dois furos do calço), folha de S (o furo do caneco)], como na
//! regra. O caneco e o calço são os da dobradiça de caneco ([`super::dobradica`]). O braço liga a
//! boca do caneco ao meio do calço, sem a segunda barra ao longo da lateral.
//!
//! Desvio: o braço é um cilindro de 10 mm de diâmetro, e não a barra de 15 × 10 da dobradiça de
//! caneco. A barra passaria dos 5 mm de folga da caixa de tolerância na quina das duas folhas
//! (as folhas se encontram em ângulo reto, e a barra é larga de lado).
//!
//! Limitação M1 (revisão do PR 8, não corrigida aqui): o braço pode atravessar a madeira das folhas
//! em alguns ângulos, e o aro de 2 mm da frente fixa vizinha pode ficar dentro da folga. Corrigir
//! exige uma caixa de tolerância maior para esta ferragem, o que é uma decisão de produto e não
//! cabe nesta correção. Os testes de `tests/ferragens_3d_geometria.rs` não afirmam o M1.

use modelo::{FerragemAplicada, Id, RegraDobradicaDeLigacao};

use super::dobradica::{calco, caneco};
use super::peca::Peca;
use super::primitivas::{Triangulo, cilindro, norma, subtrai, unitario};
use super::{Desenho, Detalhe};

/// Raio do braço (mm): diâmetro de 10 mm.
const RAIO_DO_BRACO_MM: f64 = 5.0;

/// Desenha a dobradiça de ligação. `pecas` = [folha de P, folha de S].
pub(crate) fn desenhar(
    _regra: &RegraDobradicaDeLigacao,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let (Some(folha_p), Some(folha_s)) = (pecas.first(), pecas.get(1)) else {
        return Err("a dobradiça de ligação precisa das duas folhas".to_owned());
    };
    let furos_p = folha_p.furos(id);
    let furos_s = folha_s.furos(id);
    let (Some(calco_1), Some(calco_2)) = (furos_p.first(), furos_p.get(1)) else {
        return Err("a folha de P não tem os dois furos do calço".to_owned());
    };
    let Some(furo_caneco) = furos_s.first() else {
        return Err("a folha de S não tem o furo do caneco".to_owned());
    };
    let segmentos = detalhe.segmentos();
    let (triangulos_do_caneco, boca_caneco, _) = caneco(folha_s, furo_caneco, segmentos)?;
    let (triangulos_do_calco, meio, _) = calco(folha_p, calco_1, calco_2)?;

    let mut triangulos: Vec<Triangulo> = triangulos_do_caneco;
    if detalhe.mostra_pecas_pequenas() {
        triangulos.extend(triangulos_do_calco);
    }
    let eixo = unitario(subtrai(meio, boca_caneco))
        .ok_or_else(|| "o caneco está na linha do calço".to_owned())?;
    triangulos.extend(cilindro(
        boca_caneco,
        eixo,
        RAIO_DO_BRACO_MM,
        norma(subtrai(meio, boca_caneco)),
        segmentos,
    ));
    Ok(Desenho::de(triangulos))
}
