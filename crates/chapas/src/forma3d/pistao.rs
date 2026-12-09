//! Pistão a gás da frente basculante: um por lateral, preso por dois furos na lateral e dois na
//! frente.
//!
//! `pecas` = [lateral, frente]. Cada par de furos tem o centro no meio dos dois furos. Desenho:
//!
//! - duas **bases**, caixas de 30 × 14 × 6 mm centradas nos dois pares (a lateral e a frente), com
//!   o lado de 30 mm no eixo dos furos. São as peças pequenas: somem no detalhe simplificado;
//! - o **pistão**, entre os dois centros, cada ponta afastada 8 mm da face da sua peça (no sentido
//!   para dentro do vão): o **corpo** (raio = `forma.diametro` / 2, padrão 18 de diâmetro) ocupa
//!   60 % do comprimento, do lado da lateral, e a **haste** (raio 4) o resto.
//!
//! A porta fica fechada: o desenho não abre o pistão. A frente é a chapa que carrega o desenho.

use modelo::{FerragemAplicada, FormaFerragem, Id, RegraPistao};

use super::peca::{Furo, Peca};
use super::primitivas::{
    Triangulo, Vetor, caixa_orientada, cilindro, cruz, escala, norma, soma, subtrai, unitario,
};
use super::{Desenho, Detalhe, medida_util, ou_padrao};

/// Diâmetro padrão do corpo do pistão (mm); o raio é a metade.
const DIAMETRO_PADRAO_MM: f64 = 18.0;
/// Raio da haste (mm).
const RAIO_DA_HASTE_MM: f64 = 4.0;
/// Quanto as pontas do pistão ficam afastadas das faces das peças (mm).
const AFASTAMENTO_DAS_FACES_MM: f64 = 8.0;
/// Fração do comprimento que é o corpo; o resto é a haste.
const FRACAO_DO_CORPO: f64 = 0.6;
/// Base: 30 mm ao longo dos furos, 14 mm na face e 6 mm de espessura, centrada no furo.
const COMPRIMENTO_DA_BASE_MM: f64 = 30.0;
const LARGURA_DA_BASE_MM: f64 = 14.0;
const ESPESSURA_DA_BASE_MM: f64 = 6.0;

/// Desenha o pistão. `pecas` = [lateral, frente].
pub(crate) fn desenhar(
    _regra: &RegraPistao,
    forma: &FormaFerragem,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let (Some(lateral), Some(frente)) = (pecas.first(), pecas.get(1)) else {
        return Err("o pistão precisa da lateral e da frente".to_owned());
    };
    let furos_lateral = lateral.furos(id);
    let furos_frente = frente.furos(id);
    let ([lateral_1, lateral_2], [frente_1, frente_2]) =
        (furos_lateral.as_slice(), furos_frente.as_slice())
    else {
        return Err(format!(
            "o pistão precisa de dois furos na lateral e dois na frente (são {} e {})",
            furos_lateral.len(),
            furos_frente.len()
        ));
    };
    let raio_do_corpo = medida_util(
        "o diâmetro do pistão",
        ou_padrao(forma.diametro, DIAMETRO_PADRAO_MM),
    )? / 2.0;

    let par_lateral = par(lateral, lateral_1, lateral_2);
    let par_frente = par(frente, frente_1, frente_2);
    let ponta_lateral = soma(
        par_lateral.centro,
        escala(par_lateral.saida, AFASTAMENTO_DAS_FACES_MM),
    );
    let ponta_frente = soma(
        par_frente.centro,
        escala(par_frente.saida, AFASTAMENTO_DAS_FACES_MM),
    );
    let eixo = unitario(subtrai(ponta_frente, ponta_lateral))
        .ok_or_else(|| "as duas fixações do pistão estão no mesmo ponto".to_owned())?;
    let comprimento = norma(subtrai(ponta_frente, ponta_lateral));

    let mut triangulos: Vec<Triangulo> = Vec::new();
    if detalhe.mostra_pecas_pequenas() {
        triangulos.extend(base(&par_lateral)?);
        triangulos.extend(base(&par_frente)?);
    }
    let segmentos = detalhe.segmentos();
    let comprimento_do_corpo = comprimento * FRACAO_DO_CORPO;
    triangulos.extend(cilindro(
        ponta_lateral,
        eixo,
        raio_do_corpo,
        comprimento_do_corpo,
        segmentos,
    ));
    let inicio_da_haste = soma(ponta_lateral, escala(eixo, comprimento_do_corpo));
    triangulos.extend(cilindro(
        inicio_da_haste,
        eixo,
        RAIO_DA_HASTE_MM,
        comprimento - comprimento_do_corpo,
        segmentos,
    ));
    Ok(Desenho::de(triangulos))
}

/// Um par de furos de uma peça: o centro no meio, o sentido para fora da face, e a direção dos
/// dois furos.
struct Par {
    centro: Vetor,
    saida: Vetor,
    eixo_dos_furos: Option<Vetor>,
}

fn par(peca: &Peca, primeiro: &Furo, segundo: &Furo) -> Par {
    let a = peca.boca_movel(primeiro);
    let b = peca.boca_movel(segundo);
    Par {
        centro: escala(soma(a, b), 0.5),
        saida: peca.saida_movel(primeiro.face),
        eixo_dos_furos: unitario(subtrai(b, a)),
    }
}

/// A base de um par: a caixa de 30 × 14 × 6 mm, centrada no meio dos dois furos.
fn base(par: &Par) -> Result<Vec<Triangulo>, String> {
    let eixo_u = par
        .eixo_dos_furos
        .ok_or_else(|| "os dois furos da fixação do pistão estão no mesmo ponto".to_owned())?;
    let eixo_w = par.saida;
    let eixo_v = unitario(cruz(eixo_w, eixo_u))
        .ok_or_else(|| "a face da fixação do pistão não é plana".to_owned())?;
    let origem = subtrai(
        subtrai(
            subtrai(par.centro, escala(eixo_u, COMPRIMENTO_DA_BASE_MM / 2.0)),
            escala(eixo_v, LARGURA_DA_BASE_MM / 2.0),
        ),
        escala(eixo_w, ESPESSURA_DA_BASE_MM / 2.0),
    );
    Ok(caixa_orientada(
        origem,
        eixo_u,
        eixo_v,
        eixo_w,
        [
            COMPRIMENTO_DA_BASE_MM,
            LARGURA_DA_BASE_MM,
            ESPESSURA_DA_BASE_MM,
        ],
    ))
}
