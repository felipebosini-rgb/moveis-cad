//! Gera 3DM sintético com o próprio writer do `cadmpeg-codec-rhino` (o crate tem escritor).
//! Usa o cubo de 10 mm de `cadmpeg_ir::examples::unit_cube` (medida conhecida por construção),
//! sem malha de render: é o caso "Salvar pequeno" do briefing.

use cadmpeg_codec_rhino::RhinoCodec;
use cadmpeg_ir::codec::write::{EncodeInput, Encoder};
use std::process::ExitCode;

pub fn cmd_gerar_3dm(args: &[String]) -> ExitCode {
    let Some(saida) = args.first() else {
        eprintln!("uso: gerar-3dm <saida.3dm>");
        return ExitCode::from(2);
    };
    let ir = match cadmpeg_ir::examples::unit_cube() {
        Ok(ir) => ir,
        Err(e) => {
            eprintln!("cubo de exemplo falhou: {e}");
            return ExitCode::FAILURE;
        }
    };
    let plano = match RhinoCodec.plan(EncodeInput::new(&ir, None)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("plano de escrita recusado: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut bytes: Vec<u8> = Vec::new();
    if let Err(e) = plano.write_to(&mut bytes) {
        eprintln!("escrita falhou: {e}");
        return ExitCode::FAILURE;
    }
    match std::fs::write(saida, &bytes) {
        Ok(()) => {
            println!("gravado: {saida} ({} bytes)", bytes.len());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("não consegui gravar: {e}");
            ExitCode::FAILURE
        }
    }
}
