//! O arquivo de ouro do DXF da prancha (etapa 6D): uma prancha A4 paisagem com **uma** parede
//! (uma só entidade na vista, para a ordem de geração não entrar no ouro), a janela de planta 1:50
//! e o carimbo padrão como bloco com atributos.
//!
//! O teste compara os bytes com `tests/ouro_dxf/prancha_ouro.dxf`. **Mudar o ouro precisa de
//! motivo**: ele existe para pegar mudança de bytes que ninguém pediu (ordem de grupos, formato de
//! número, handles). Quando a mudança for de propósito, regrave com
//!
//! `CAD2D_REGRAVAR_OURO=1 cargo test -p cad2d --test saida_dxf_ouro`
//!
//! e escreva o motivo na seção "Etapa 6D" do `docs/cad2d-rastreio.md`.

mod comum_dxf;
mod comum_prancha;
mod comum_vistas;

use std::path::PathBuf;

use cad2d::saida::dxf::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    EscopoDaVista, FormatoDaPrancha, LadoReferencia, Orientacao, Prancha, Projeto, SerieDePapel,
    TipoDaVista,
};

fn gerar() -> Vec<u8> {
    let mut p = Projeto::novo("Ouro");
    let amb = ambiente(&mut p, "Sala", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (3000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let (pr, d) = p
        .transacao("prancha", |tx| {
            let id = tx.criar_prancha(Prancha::nova(
                "Ouro",
                1,
                FormatoDaPrancha::Normalizado {
                    serie: SerieDePapel::A4,
                    orientacao: Orientacao::Paisagem,
                },
            ))?;
            let d = tx.garantir_desenho_da_prancha(id)?;
            Ok((id, d))
        })
        .expect("prancha")
        .0;
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            2,
            Some(planta),
            (100.0, 100.0),
            (120.0, 80.0),
            (1500.0, 0.0),
        ),
    );
    let opcoes = OpcoesDoDxf {
        hoje: "2026-12-07".into(),
        ..OpcoesDoDxf::default()
    };
    gerar_dxf_das_pranchas(&p, &[pr], &opcoes)
        .expect("gerar")
        .bytes
}

fn caminho_do_ouro(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("ouro_dxf")
        .join(nome)
}

#[test]
fn o_dxf_da_prancha_e_estavel_byte_a_byte() {
    let a = gerar();
    let b = gerar();
    assert_eq!(a, b, "duas gerações seguidas dão os mesmos bytes");
    let ouro = caminho_do_ouro("prancha_ouro.dxf");
    if std::env::var_os("CAD2D_REGRAVAR_OURO").is_some() {
        std::fs::write(&ouro, &a).unwrap();
        eprintln!("ouro regravado em {}", ouro.display());
        return;
    }
    let esperado = std::fs::read(&ouro).unwrap_or_else(|e| {
        panic!(
            "falta o ouro {}: {e}. Gere com CAD2D_REGRAVAR_OURO=1",
            ouro.display()
        )
    });
    if a != esperado {
        let x = String::from_utf8_lossy(&esperado);
        let y = String::from_utf8_lossy(&a);
        let primeira = x
            .lines()
            .zip(y.lines())
            .position(|(l, r)| l != r)
            .unwrap_or_else(|| x.lines().count().min(y.lines().count()));
        panic!(
            "o DXF mudou em relação ao ouro (primeira linha diferente: {}).\n  ouro: {:?}\n  novo: {:?}\n\
             Se a mudança é de propósito, regrave com CAD2D_REGRAVAR_OURO=1 e registre o motivo no rastreio.",
            primeira + 1,
            x.lines().nth(primeira),
            y.lines().nth(primeira)
        );
    }
}
