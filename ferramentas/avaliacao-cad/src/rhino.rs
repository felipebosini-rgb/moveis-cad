//! Leitor de Rhino 3DM pelo `cadmpeg-codec-rhino` (codec principal, Apache-2.0).

use crate::analise::{Analise, Opcoes};
use cadmpeg_codec_rhino::RhinoCodec;

pub fn processar(bytes: &[u8], opcoes: &Opcoes) -> Result<Analise, String> {
    let (ir, perdas) = crate::cadmpeg::decodificar(&RhinoCodec, bytes)?;
    Ok(crate::cadmpeg::analisar(&ir, perdas, opcoes))
}
