//! Tempo do DXF da prancha A0 com a planta de 500 paredes e 5 000 móveis (meta da etapa 6). Rode
//! em release, com os números:
//!
//! `cargo test -p cad2d --release --test saida_dxf_tempo -- --ignored --nocapture`

mod comum_dxf;
mod comum_prancha;
mod comum_vistas;

use std::time::Instant;

use cad2d::dxf::ler_dxf;
use cad2d::saida::dxf::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{EscopoDaVista, FormatoDaPrancha, Orientacao, Prancha, SerieDePapel, TipoDaVista};

fn medir(salas: usize, moveis: usize, escala: u32) -> (std::time::Duration, usize, usize) {
    let (mut p, _) = projeto_grande(salas, moveis);
    let planta = vista_nova(
        &mut p,
        "Planta geral",
        escala,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let (pr, d) = p
        .transacao("prancha A0", |tx| {
            let id = tx.criar_prancha(Prancha::nova(
                "Planta geral",
                1,
                FormatoDaPrancha::Normalizado {
                    serie: SerieDePapel::A0,
                    orientacao: Orientacao::Paisagem,
                },
            ))?;
            let d = tx.garantir_desenho_da_prancha(id)?;
            Ok((id, d))
        })
        .expect("prancha")
        .0;
    let colunas = salas.min(25) as f64;
    let linhas = salas.div_ceil(25) as f64;
    let centro = (colunas * 6000.0 / 2.0, linhas * 6000.0 / 2.0);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(2, Some(planta), (600.0, 420.0), (1150.0, 780.0), centro),
    );
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            3,
            Some(planta),
            (200.0, 120.0),
            (300.0, 150.0),
            (3000.0, 1500.0),
        ),
    );
    let opcoes = OpcoesDoDxf {
        hoje: "2026-12-07".into(),
        ..OpcoesDoDxf::default()
    };
    let tm = Instant::now();
    let montado = montar_documento_das_pranchas(&p, &[pr], &opcoes).expect("montar");
    let t_montar = tm.elapsed();
    drop(montado);
    let t0 = Instant::now();
    let s = gerar_dxf_das_pranchas(&p, &[pr], &opcoes).expect("gerar");
    let t = t0.elapsed();
    if let Some(d) = std::env::var_os("CAD2D_SALVAR_DXF_TEMPO") {
        std::fs::write(d, &s.bytes).unwrap();
    }
    let tl = Instant::now();
    let lido = ler_dxf(&s.bytes).expect("ler de volta");
    let t_ler = tl.elapsed();
    eprintln!(
        "DXF DA PRANCHA A0, {salas} salas ({} paredes) e {} móveis, 1:{escala}: gerar {t:?} (montar o documento {t_montar:?}), {} KiB, {} entidades no modelo, ler de volta {t_ler:?}, {} avisos",
        salas * 4,
        salas * moveis,
        s.bytes.len() / 1024,
        lido.documento.modelo.len(),
        s.avisos.len()
    );
    (t, s.bytes.len(), lido.documento.modelo.len())
}

/// A versão pequena roda sempre (em debug também).
#[test]
fn dxf_a0_pequeno_gera_e_volta() {
    let (t, bytes, n) = medir(10, 8, 100);
    assert!(bytes > 10_000 && n > 50);
    assert!(t.as_secs() < 60);
}

/// A meta da etapa: 500 paredes e 5 000 móveis.
#[test]
#[ignore = "lento em debug; rode em release com --ignored --nocapture"]
fn dxf_a0_com_500_paredes_e_5000_moveis() {
    let (t, _, n) = medir(125, 40, 200);
    assert!(n > 5_000);
    assert!(t.as_secs() < 120, "{t:?}");
}
