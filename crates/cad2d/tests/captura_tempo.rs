//! Tempo da captura de pontos com 100 mil entidades (etapa 5A). Os números reais, em release,
//! estão no rastreio ("Etapa 5A"). Rode à mão:
//! `cargo test -p cad2d --release --test captura_tempo -- --ignored --nocapture --test-threads=1`.
//!
//! O teste que roda no CI (`consulta_com_100_mil_entidades_nao_e_proporcional_ao_desenho`) só
//! confere que a consulta **não cresce com o tamanho do desenho**: 10 mil e 100 mil entidades
//! respondem em tempos da mesma ordem.

use std::time::Instant;

use cad2d::captura::{Consulta, FonteDeCaptura, TiposLigados};
use cad2d::documento::{
    Circulo, Documento2D, Entidade2D, Forma2D, Linha, Polilinha, Ponto2D, Vetor3D,
};
use cad2d::exibicao::{Exibicao, OpcoesExibicao};

fn pt(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

/// `n` entidades numa grade de 1000 colunas, passo 10: linha, círculo, polilinha de 4 vértices
/// (um com bojo), em rodízio.
fn desenho_misto(n: usize) -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo.reserve(n);
    for i in 0..n {
        let x = (i % 1000) as f64 * 10.0;
        let y = (i / 1000) as f64 * 10.0;
        let forma = match i % 3 {
            0 => Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(x, y, 0.0),
                fim: Vetor3D::novo(x + 5.0, y + 5.0, 0.0),
            }),
            1 => Forma2D::Circulo(Circulo {
                centro: Vetor3D::novo(x + 2.5, y + 2.5, 0.0),
                raio: 2.0,
            }),
            _ => {
                let mut p = Polilinha {
                    fechada: true,
                    ..Polilinha::default()
                };
                p.acrescentar(x, y, 0.0);
                p.acrescentar(x + 5.0, y, 0.3);
                p.acrescentar(x + 5.0, y + 5.0, 0.0);
                p.acrescentar(x, y + 5.0, 0.0);
                Forma2D::Polilinha(p)
            }
        };
        d.modelo.push(Entidade2D::nova(forma));
    }
    d
}

fn consultar_varias(f: &FonteDeCaptura, colunas: usize, linhas: usize, tipos: TiposLigados) -> f64 {
    let mut pior = 0.0_f64;
    let mut soma = 0.0;
    let mut n = 0;
    let mut achou = 0;
    for k in 0..1000 {
        let x = ((k * 37) % colunas) as f64 * 10.0 + 3.3;
        let y = ((k * 91) % linhas) as f64 * 10.0 + 4.1;
        let t = Instant::now();
        let r = f.capturar(&Consulta::nova(pt(x, y), 1.0).com_tipos(tipos));
        let dt = t.elapsed().as_secs_f64() * 1000.0;
        soma += dt;
        pior = pior.max(dt);
        n += 1;
        achou += usize::from(r.is_some());
    }
    println!(
        "  1000 consultas: média {:.4} ms, pior {:.4} ms ({achou} acharam algo)",
        soma / f64::from(n),
        pior
    );
    soma / f64::from(n)
}

#[test]
#[ignore = "medida de desempenho com 100 mil entidades: rode em release, à mão"]
fn medidas_com_100_mil_entidades() {
    for n in [10_000usize, 100_000, 300_000] {
        println!("=== {n} entidades (linha, círculo e polilinha com bojo, em rodízio) ===");
        let d = desenho_misto(n);
        let t = Instant::now();
        let f = FonteDeCaptura::do_modelo(&d);
        let montagem = t.elapsed().as_secs_f64() * 1000.0;
        println!(
            "  montar a fonte: {montagem:.1} ms; {} peças; {} nós; {:.1} MB de peças",
            f.quantidade_de_pecas(),
            f.quantidade_de_nos(),
            f.quantidade_de_pecas() as f64 * 72.0 / 1_048_576.0
        );
        let t = Instant::now();
        let e = Exibicao::montar(&d, &OpcoesExibicao::default());
        println!(
            "  (para comparar, montar a exibição: {:.1} ms, {} primitivas)",
            t.elapsed().as_secs_f64() * 1000.0,
            e.primitivas.len()
        );
        let linhas = n / 1000;
        println!(" tipos de fábrica:");
        consultar_varias(&f, 1000, linhas, TiposLigados::padrao());
        println!(" todos os 15 tipos (com ponto base):");
        let t = Instant::now();
        let mut soma = 0.0;
        let mut pior = 0.0_f64;
        for k in 0..1000 {
            let x = ((k * 37) % 1000) as f64 * 10.0 + 3.3;
            let y = ((k * 91) % linhas) as f64 * 10.0 + 4.1;
            let t1 = Instant::now();
            let _ = f.capturar(
                &Consulta::nova(pt(x, y), 1.0)
                    .com_tipos(TiposLigados::todos())
                    .com_ponto_base(pt(x - 40.0, y - 30.0)),
            );
            let dt = t1.elapsed().as_secs_f64() * 1000.0;
            soma += dt;
            pior = pior.max(dt);
        }
        println!(
            "  1000 consultas: média {:.4} ms, pior {pior:.4} ms (total {:.1} ms)",
            soma / 1000.0,
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    // O pior caso: 100 mil linhas todas no mesmo lugar, e o cursor em cima.
    println!("=== 100 mil linhas sobrepostas, cursor em cima ===");
    let mut d = Documento2D::novo();
    for _ in 0..100_000 {
        d.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(0.0, 0.0, 0.0),
            fim: Vetor3D::novo(100.0, 100.0, 0.0),
        })));
    }
    let f = FonteDeCaptura::do_modelo(&d);
    for (nome, tipos) in [
        ("fábrica", TiposLigados::padrao()),
        ("todos", TiposLigados::todos()),
    ] {
        let t = Instant::now();
        let r = f.capturar(&Consulta::nova(pt(1.0, 1.0), 1.0).com_tipos(tipos));
        println!(
            "  {nome}: {:.2} ms (achou: {:?})",
            t.elapsed().as_secs_f64() * 1000.0,
            r.map(|c| c.tipo)
        );
    }
}

/// A consulta custa o que há **perto do cursor**, não o tamanho do desenho: 10 mil e 100 mil
/// entidades (a mesma densidade) respondem em tempos da mesma ordem. Folga grande (opt-level 0).
#[test]
fn consulta_com_100_mil_entidades_nao_e_proporcional_ao_desenho() {
    let medir = |n: usize| {
        let d = desenho_misto(n);
        let f = FonteDeCaptura::do_modelo(&d);
        let t = Instant::now();
        let mut achou = 0;
        for k in 0..300 {
            let x = ((k * 37) % 1000) as f64 * 10.0 + 3.3;
            let y = ((k * 91) % (n / 1000)) as f64 * 10.0 + 4.1;
            achou += usize::from(f.capturar(&Consulta::nova(pt(x, y), 1.0)).is_some());
        }
        assert!(achou > 100, "{n}: só {achou} acharam algo");
        t.elapsed().as_secs_f64()
    };
    let pequeno = medir(10_000);
    let grande = medir(100_000);
    // 10x mais entidades, bem menos que 10x mais tempo (com folga para o ruído e o cache).
    assert!(
        grande < pequeno * 5.0 + 0.5,
        "10 mil: {pequeno:.3} s; 100 mil: {grande:.3} s"
    );
}
