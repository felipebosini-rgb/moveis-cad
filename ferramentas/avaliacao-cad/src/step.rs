//! Leitor de STEP pelo `cadmpeg-codec-step` + `cadmpeg-tessellate` (codec principal, Apache-2.0).

use crate::analise::{Analise, Opcoes};
use cadmpeg_codec_step::StepCodec;

pub fn processar(bytes: &[u8], opcoes: &Opcoes) -> Result<Analise, String> {
    let (ir, perdas) = crate::cadmpeg::decodificar(&StepCodec::default(), bytes)?;
    Ok(crate::cadmpeg::analisar(&ir, perdas, opcoes))
}
