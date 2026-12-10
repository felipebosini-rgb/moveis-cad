//! Minifix: o tambor na peça que chega, a haste pela borda dela e o pino na lateral.
//!
//! `pecas` = [lateral, peça que chega], como em `regras::caixa::minifix`. A furação tem três
//! furos: o **pino** na face larga da lateral; o **tambor** na face larga da peça que chega; a
//! **haste** na borda da peça que chega. Cada um é identificado pelo diâmetro e pela face
//! (larga ou borda) com as medidas da regra: se não der para achar exatamente um de cada, a
//! ferragem vai para a reserva.
//!
//! Os três cilindros saem de cada furo, pela profundidade dele: o tambor e o pino ocupam o furo;
//! a haste vai da boca na borda até o fundo do furo, que é o centro do tambor.

use modelo::{Face, FerragemAplicada, Id, RegraMinifix};

use super::peca::{Furo, Peca};
use super::primitivas::{cilindro, escala};
use super::{Desenho, Detalhe, medida_util};

/// Tolerância (mm) para dizer que um diâmetro da furação é o da regra.
const TOLERANCIA_DO_DIAMETRO_MM: f64 = 0.01;

/// Se a face é larga (principal ou verso), e não uma borda.
pub(super) fn face_larga(face: Face) -> bool {
    matches!(face, Face::Principal | Face::Verso)
}

/// O único furo da lista com o diâmetro dado e da face pedida (larga, ou de borda). Erro se não
/// há exatamente um: a furação não é a da regra, e o desenho não sabe qual é qual.
pub(super) fn furo_unico(
    furos: &[Furo],
    diametro: f64,
    larga: bool,
    nome: &str,
) -> Result<Furo, String> {
    let achados: Vec<Furo> = furos
        .iter()
        .filter(|f| {
            (f.diametro - diametro).abs() < TOLERANCIA_DO_DIAMETRO_MM && face_larga(f.face) == larga
        })
        .copied()
        .collect();
    match achados.as_slice() {
        [um] => Ok(*um),
        _ => Err(format!(
            "não dá para achar o furo do {nome} (ø {diametro} mm, na {}): são {}",
            if larga { "face larga" } else { "borda" },
            achados.len()
        )),
    }
}

/// Desenha o minifix. `pecas` = [lateral, peça que chega].
pub(crate) fn desenhar(
    regra: &RegraMinifix,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let (Some(lateral), Some(chega)) = (pecas.first(), pecas.get(1)) else {
        return Err("o minifix precisa da lateral e da peça que chega".to_owned());
    };
    let furos_lateral = lateral.furos(id);
    let furos_chega = chega.furos(id);
    if furos_lateral.len() != 1 || furos_chega.len() != 2 {
        return Err(format!(
            "a furação não é a do minifix (a lateral tem {} furo(s), a peça que chega {}; \
             são 1 e 2)",
            furos_lateral.len(),
            furos_chega.len()
        ));
    }
    let pino = furo_unico(&furos_lateral, regra.diametro_pino.mm(), true, "pino")?;
    let tambor = furo_unico(&furos_chega, regra.diametro_tambor.mm(), true, "tambor")?;
    let haste = furo_unico(&furos_chega, regra.diametro_haste.mm(), false, "haste")?;

    let segmentos = detalhe.segmentos();
    let mut triangulos = Vec::new();
    // Tambor: o cilindro do furo, para dentro da peça que chega.
    let r_tambor = medida_util("o diâmetro do tambor", tambor.diametro)? / 2.0;
    let prof_tambor = medida_util("a profundidade do tambor", tambor.profundidade)?;
    let para_dentro_chega = escala(chega.saida_movel(tambor.face), -1.0);
    triangulos.extend(cilindro(
        chega.boca_movel(&tambor),
        para_dentro_chega,
        r_tambor,
        prof_tambor,
        segmentos,
    ));
    // Haste: do furo da borda (a boca na borda) até o fundo dele, que é o centro do tambor.
    let r_haste = medida_util("o diâmetro da haste", haste.diametro)? / 2.0;
    let prof_haste = medida_util("a profundidade da haste", haste.profundidade)?;
    let para_dentro_borda = escala(chega.saida_movel(haste.face), -1.0);
    triangulos.extend(cilindro(
        chega.boca_movel(&haste),
        para_dentro_borda,
        r_haste,
        prof_haste,
        segmentos,
    ));
    // Pino: o cilindro do furo da face da lateral.
    let r_pino = medida_util("o diâmetro do pino", pino.diametro)? / 2.0;
    let prof_pino = medida_util("a profundidade do pino", pino.profundidade)?;
    let para_dentro_lateral = escala(lateral.saida_movel(pino.face), -1.0);
    triangulos.extend(cilindro(
        lateral.boca_movel(&pino),
        para_dentro_lateral,
        r_pino,
        prof_pino,
        segmentos,
    ));
    Ok(Desenho::de(triangulos))
}
