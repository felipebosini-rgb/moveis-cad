//! Etapa 5C: tempo da planta com 100 mil entidades (montar as primitivas e um clique). O teste
//! pesado é `#[ignore]`; rode com
//! `cargo test -p editor --release --test planta_desempenho -- --ignored --nocapture`.

mod planta_comum;

use std::time::Instant;

use editor::mouse::Modificadores;
use modelo::{Desenho2D, Documento2D, DonoDesenho, Entidade2D, Forma2D, Linha, Vetor3D};
use planta_comum::*;

fn banca_com(n_colunas: usize, n_linhas: usize) -> Banca {
    let mut b = Banca::nova();
    let mut doc = Documento2D::novo();
    for j in 0..n_linhas {
        for i in 0..n_colunas {
            let (x, y) = (i as f64 * 20.0, j as f64 * 20.0);
            doc.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(x, y, 0.0),
                fim: Vetor3D::novo(x + 15.0, y + 5.0, 0.0),
            })));
        }
    }
    b.projeto
        .transacao("carga", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Carga".into(),
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    b
}

fn medir<R>(rotulo: &str, f: impl FnOnce() -> R) -> (R, f64) {
    let t = Instant::now();
    let r = f();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("{rotulo}: {ms:.1} ms");
    (r, ms)
}

#[test]
fn dez_mil_entidades_funcionam_em_debug() {
    let mut b = banca_com(100, 100);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    let q = b.com(|pl, m| pl.quadro(m));
    assert!(q.desenho.primitivas.len() >= 10_000);
    b.clicar(p(10.0, 2.5));
    assert_eq!(b.planta.selecao().quantidade(), 1);
}

#[test]
#[ignore = "pesado: rode em release com --ignored --nocapture"]
fn cem_mil_entidades_montagem_e_um_clique() {
    let mut b = banca_com(400, 250);
    assert_eq!(b.quantas(), 100_000);
    // 1. Montar as primitivas (a primeira vez: exibição + índice de captura + índice de entidades).
    let (q, montagem) = medir("montar o quadro (100 mil entidades)", || {
        b.com(|pl, m| pl.quadro(m))
    });
    println!("primitivas: {}", q.desenho.primitivas.len());
    // 2. O quadro seguinte reaproveita o cache.
    let (_, repetido) = medir("quadro seguinte (cache)", || b.com(|pl, m| pl.quadro(m)));
    b.com(|pl, m| pl.enquadrar_tudo(m));
    // 3. Mover o mouse (captura e destaque) e um clique de seleção.
    let px = b.planta.visao().para_tela(p(4000.0, 2500.0));
    let (_, mover) = medir("mover o mouse (captura + destaque)", || {
        b.com(|pl, m| pl.mover_mouse(m, px, Modificadores::NENHUM))
    });
    let (_, clique) = medir("um clique de seleção", || {
        b.com(|pl, m| {
            pl.botao_baixo(
                m,
                px,
                editor::planta::BotaoDoMouse::Esquerdo,
                Modificadores::NENHUM,
            );
            pl.botao_cima(
                m,
                px,
                editor::planta::BotaoDoMouse::Esquerdo,
                Modificadores::NENHUM,
            );
        })
    });
    // 4. Um comando completo sobre 100 mil entidades: uma linha (transação + refazer o cache).
    let (_, linha) = medir("L com dois pontos (transação, um passo)", || {
        b.digitar_tudo(&["L", "0,0", "50,50", ""]);
    });
    let (_, remontar) = medir("quadro depois da mudança (refaz o cache)", || {
        b.com(|pl, m| pl.quadro(m))
    });
    println!(
        "RESUMO montagem={montagem:.0} ms, cache={repetido:.2} ms, mover={mover:.1} ms, clique={clique:.1} ms, L={linha:.0} ms, remontar={remontar:.0} ms"
    );
    assert!(repetido < 5.0, "o quadro em cache precisa ser barato");
    assert_eq!(b.quantas(), 100_001);
}
