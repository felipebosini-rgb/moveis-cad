//! Grava DXF com cotas feitas pelo programa (cota nova, cota sem bloco `*D`, cota mudada, setas
//! do AutoCAD, texto movido, estilo vazio), com os ganchos das cotas, para a auditoria com o
//! ezdxf (`tests/auditar_ezdxf.py`).
//!
//! Uso: `cargo run -p cad2d --example gravar_cotas_do_programa -- <saida>`.

use std::path::PathBuf;
use std::process::ExitCode;

use cad2d::cotas::{gravar_dxf_com_cotas, nova_cota_alinhada, nova_cota_linear};
use cad2d::documento::{
    Cota, CotaExt, Documento2D, Entidade2D, EstiloCota, Forma2D, TipoCota, Vetor3D, cota_por_id_mut,
};
use cad2d::setas::NOMES_DE_SETA;
use cad2d::vistas::{ESTILO_DE_COTA_LIVRE, preparar_cota_livre};

fn v(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

/// Cotas novas lineares, girada e alinhada, com o estilo Standard do programa.
fn cotas_novas() -> Documento2D {
    let mut d = Documento2D::novo();
    let _ = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (1000.0, 200.0),
        (300.0, 500.0),
        0.0,
        "Standard",
    );
    let _ = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (0.0, 100.0),
        (-10.0, 50.0),
        90.0,
        "Standard",
    );
    let _ = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (1000.0, 600.0),
        (200.0, 700.0),
        30.0,
        "Standard",
    );
    let _ = nova_cota_alinhada(
        &mut d,
        (0.0, 0.0),
        (-300.0, 800.0),
        (-500.0, 300.0),
        "Standard",
    );
    d
}

/// Cotas à mão da planta (estilo `AX-COTA-LIVRE`, letra das automáticas): uma linear e uma alinhada.
fn cotas_livres() -> Documento2D {
    let mut d = Documento2D::novo();
    preparar_cota_livre(&mut d);
    let _ = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (4000.0, 0.0),
        (0.0, -600.0),
        0.0,
        ESTILO_DE_COTA_LIVRE,
    );
    let _ = nova_cota_alinhada(
        &mut d,
        (0.0, 0.0),
        (-300.0, 800.0),
        (-500.0, 300.0),
        ESTILO_DE_COTA_LIVRE,
    );
    d
}

/// Uma cota por tipo de seta do AutoCAD (as setas viram blocos no arquivo) e uma com setas
/// diferentes nas pontas.
fn cotas_com_setas() -> Documento2D {
    let mut d = Documento2D::novo();
    for (k, nome) in NOMES_DE_SETA.iter().enumerate() {
        let y = k as f64 * 100.0;
        if let Ok(n) = nova_cota_linear(
            &mut d,
            (0.0, y),
            (500.0, y),
            (250.0, y - 30.0),
            0.0,
            "Standard",
        ) && let Some(c) = cota_por_id_mut(&mut d, n.id)
        {
            c.mudar_ajuste(342, nome);
        }
    }
    let mut e = EstiloCota::novo("SETAS");
    e.definir(41, "40");
    e.definir(173, "1");
    e.definir(343, "_Dot");
    e.definir(344, "_ArchTick");
    d.estilos_cota.push(e);
    let _ = nova_cota_linear(
        &mut d,
        (0.0, -300.0),
        (1000.0, -300.0),
        (500.0, -400.0),
        0.0,
        "SETAS",
    );
    d
}

/// Cotas sem bloco `*D` (a alinhada e a linear ganham o bloco; o raio é descartado com aviso),
/// estilo que não existe e texto digitado.
fn cotas_sem_bloco() -> Documento2D {
    let mut d = Documento2D::novo();
    let mut a = Cota {
        tipo: TipoCota::Alinhada,
        estilo: "NAO-EXISTE".into(),
        ponto13: v(0.0, 0.0),
        ponto14: v(300.0, 400.0),
        ponto_definicao: v(-80.0, 60.0),
        ..Cota::default()
    };
    a.ajustar(271, "1");
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(a)));
    let l = Cota {
        tipo: TipoCota::Linear,
        texto: "L=<> mm".into(),
        ponto13: v(0.0, 100.0),
        ponto14: v(25.0, 100.0),
        ponto_definicao: v(12.0, 130.0),
        ..Cota::default()
    };
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(l)));
    let r = Cota {
        tipo: TipoCota::Raio,
        ..Cota::default()
    };
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(r)));
    d
}

/// Cota nova e depois mudada pela API (fica marcada e é redesenhada ao gravar), com texto
/// movido (DIMTMOVE 1) e DIMJUST 3.
fn cotas_mudadas() -> Documento2D {
    let mut d = Documento2D::novo();
    let mut ids = Vec::new();
    for (k, ajustes) in [vec![], vec![(279, "1")], vec![(280, "3")], vec![(77, "2")]]
        .iter()
        .enumerate()
    {
        let y = k as f64 * 40.0;
        if let Ok(n) = nova_cota_linear(
            &mut d,
            (0.0, y),
            (100.0, y),
            (50.0, y + 10.0),
            0.0,
            "Standard",
        ) {
            ids.push((n.id, ajustes.clone()));
        }
    }
    for (id, ajustes) in ids {
        if let Some(c) = cota_por_id_mut(&mut d, id) {
            for (cod, valor) in ajustes {
                c.mudar_ajuste(cod, valor);
            }
            c.mudar_ponto(14, v(120.0, c.ponto14.y));
            c.mudar_texto("<> TIP.");
        }
    }
    d
}

fn main() -> ExitCode {
    let Some(saida) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("uso: gravar_cotas_do_programa <saida>");
        return ExitCode::from(2);
    };
    if let Err(e) = std::fs::create_dir_all(&saida) {
        eprintln!("{}: {e}", saida.display());
        return ExitCode::FAILURE;
    }
    let casos: [(&str, Documento2D); 5] = [
        ("cotas-novas.dxf", cotas_novas()),
        ("cotas-com-setas.dxf", cotas_com_setas()),
        ("cotas-sem-bloco.dxf", cotas_sem_bloco()),
        ("cotas-mudadas.dxf", cotas_mudadas()),
        ("cotas-livres.dxf", cotas_livres()),
    ];
    let mut falhas = 0;
    for (nome, d) in &casos {
        match gravar_dxf_com_cotas(d) {
            Ok(g) => match std::fs::write(saida.join(nome), &g.bytes) {
                Ok(()) => println!("ok    {nome} ({} aviso(s))", g.avisos.len()),
                Err(e) => {
                    println!("ERRO  {nome}: {e}");
                    falhas += 1;
                }
            },
            Err(e) => {
                println!("ERRO  {nome}: {e}");
                falhas += 1;
            }
        }
    }
    if falhas > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
