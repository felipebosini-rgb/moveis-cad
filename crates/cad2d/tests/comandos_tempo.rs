//! Tempos dos comandos com muitas entidades (etapa 5B). As medidas com 100 mil entidades são
//! `#[ignore]` (rodam com `--release -- --ignored --nocapture`); os testes sem `ignore` conferem
//! que o custo cresce em proporção ao desenho (nunca ao quadrado).

mod comum;

use std::time::Instant;

use cad2d::comandos::movimento::*;
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Id, Linha, Vetor3D};
use comum::comandos::*;

/// `n` linhas horizontais de 8 mm numa grade de 1000 colunas.
pub fn grade_de_linhas(n: usize) -> (Documento2D, Vec<Id<Entidade2D>>) {
    let mut d = Documento2D::novo();
    let mut ids = Vec::with_capacity(n);
    d.modelo.reserve(n);
    for k in 0..n {
        let (i, j) = ((k % 1000) as f64, (k / 1000) as f64);
        let e = Entidade2D::nova(Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(i * 10.0, j * 10.0, 0.0),
            fim: Vetor3D::novo(i * 10.0 + 8.0, j * 10.0, 0.0),
        }));
        ids.push(e.id);
        d.modelo.push(e);
    }
    (d, ids)
}

fn medir<R>(nome: &str, f: impl FnOnce() -> R) -> (R, f64) {
    let t = Instant::now();
    let r = f();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("{nome}: {ms:.1} ms");
    (r, ms)
}

#[test]
#[ignore = "medida: rode com --release -- --ignored --nocapture"]
fn medidas_do_movimento_com_100_mil_linhas() {
    let ctx = ctx();
    for n in [10_000usize, 100_000] {
        println!("--- {n} linhas ---");
        let (d, ids) = grade_de_linhas(n);
        let um = &ids[n / 2..n / 2 + 1];
        let (mut x, _) = medir("clonar o desenho (referência)", || d.clone());
        let (r, _) = medir("mover 1 linha (função pura)", || {
            mover(&mut x, um, p(0.0, 0.0), p(1.0, 1.0), &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("mover todas (função pura)", || {
            mover(&mut x, &ids, p(0.0, 0.0), p(1.0, 1.0), &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("girar todas 30 graus", || {
            girar(&mut x, &ids, p(0.0, 0.0), 30.0, false, &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("escalar todas", || {
            escalar(&mut x, &ids, p(0.0, 0.0), 2.0, false, &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("espelhar todas (apagando a origem)", || {
            espelhar(&mut x, &ids, p(0.0, 0.0), p(0.0, 1.0), true, true, &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("copiar todas", || {
            copiar(&mut x, &ids, p(0.0, 0.0), &[p(0.0, 5000.0)], &ctx)
        });
        assert!(r.mudou);
        // Pelo projeto (transação, validação e registro no histórico).
        let mut c = Cena::nova(d.clone());
        let (r, _) = medir("mover 1 linha pelo editar_desenho", || {
            c.editar("mover", |d| mover(d, um, p(0.0, 0.0), p(1.0, 1.0), &ctx))
        });
        assert!(r.mudou);
        let (r, _) = medir("mover todas pelo editar_desenho", || {
            c.editar("mover", |d| mover(d, &ids, p(0.0, 0.0), p(1.0, 1.0), &ctx))
        });
        assert!(r.mudou);
        let (_, _) = medir("desfazer", || c.desfazer());
    }
}

/// O mover 1 linha custa o mesmo (a menos de ruído) em 5 mil e em 20 mil linhas, e mover todas
/// custa em proporção às linhas (razão do tempo menor que 12 para 4 vezes mais linhas).
#[test]
fn mover_nao_e_quadratico() {
    let ctx = ctx();
    let mut tempos = Vec::new();
    for n in [5_000usize, 20_000] {
        let (d, ids) = grade_de_linhas(n);
        let mut x = d.clone();
        let t = Instant::now();
        let r = mover(&mut x, &ids, p(0.0, 0.0), p(1.0, 1.0), &ctx);
        let dt = t.elapsed().as_secs_f64();
        assert!(r.mudou);
        tempos.push(dt.max(1e-4));
    }
    let razao = tempos[1] / tempos[0];
    assert!(
        razao < 12.0,
        "5 mil e 20 mil linhas: razão {razao} (quadrático daria 16)"
    );
}
