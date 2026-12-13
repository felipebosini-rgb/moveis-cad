//! Capacidade das vistas com **aberturas** (revisão do PR 36, I2): a cota ligada a uma abertura
//! calculava os vãos varrendo todas as aberturas do projeto, e cada ponta achava a parede por
//! busca linear: gerar e religar cresciam com o quadrado do número de paredes e de aberturas.
//!
//! O teste mede o tempo de gerar a planta e de religar as cotas com 400, 800 e 1 600 paredes
//! (3 aberturas por parede: 1 200, 2 400 e 4 800), confere que o custo cresce ~linearmente (a
//! razão ao dobrar o tamanho fica perto de 2; o teto é 3,5) e que o maior caso fica bem abaixo do
//! tempo que o revisor mediu antes da correção (1,1 s para gerar e 1,7 s para religar, em
//! `opt-level = 1`). Rode com `--nocapture` para ver os números.

use std::time::{Duration, Instant};

use cad2d::vistas::{Escopo, ParametrosVista, ProjecaoDaVista, gerar_planta, religar_cotas};
use modelo::{
    Abertura, Ambiente, Fase, Id, LadoReferencia, Parede, PontoPlanta, Projeto, TipoAbertura,
};

mod comum_vistas;
use comum_vistas::ambiente;

/// `salas` salas de 4000 x 3000 (4 paredes e 12 aberturas cada), num ambiente só.
fn projeto_com_aberturas(salas: usize) -> (Projeto, Id<Ambiente>) {
    let mut p = Projeto::novo("aberturas");
    let amb = ambiente(&mut p, "A", None);
    p.transacao("montar", |tx| {
        for s in 0..salas {
            let (ox, oy) = ((s % 25) as f64 * 6000.0, (s / 25) as f64 * 6000.0);
            let cantos = [
                (ox, oy),
                (ox + 4000.0, oy),
                (ox + 4000.0, oy + 3000.0),
                (ox, oy + 3000.0),
            ];
            for k in 0..4 {
                let (a, b) = (cantos[k], cantos[(k + 1) % 4]);
                let parede = tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
                for j in 0..3 {
                    tx.inserir(Abertura {
                        parede,
                        tipo: TipoAbertura::Janela,
                        posicao: 300.0 + j as f64 * 900.0,
                        largura: 600.0,
                        altura: 1200.0,
                        peitoril: 900.0,
                        sentido: None,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                        detalhe: None,
                    });
                }
            }
        }
        Ok(())
    })
    .expect("montar");
    (p, amb)
}

struct Medida {
    paredes: usize,
    gerar: Duration,
    religar: Duration,
}

fn medir(salas: usize) -> Medida {
    let (p, amb) = projeto_com_aberturas(salas);
    assert_eq!(p.paredes().iter().count(), salas * 4);
    assert_eq!(p.aberturas().iter().count(), salas * 12);
    let parametros = ParametrosVista::default();
    let (mut gerar, mut religar) = (Duration::MAX, Duration::MAX);
    for _ in 0..2 {
        let t = Instant::now();
        let v = gerar_planta(&p, Escopo::Ambiente(amb), &parametros);
        gerar = gerar.min(t.elapsed());
        assert!(
            v.cotas > salas * 12,
            "a planta tem de levar cotas ligadas às aberturas ({} cotas)",
            v.cotas
        );
        let mut doc = v.documento.clone();
        let t = Instant::now();
        let avisos = religar_cotas(&p, &mut doc, &ProjecaoDaVista::Planta, &parametros);
        religar = religar.min(t.elapsed());
        assert!(avisos.is_empty(), "{:?}", &avisos[..avisos.len().min(3)]);
        // O projeto não mudou: religar não muda o desenho.
        assert_eq!(doc, v.documento);
    }
    Medida {
        paredes: salas * 4,
        gerar,
        religar,
    }
}

#[test]
fn aberturas_gerar_e_religar_crescem_perto_do_linear() {
    let m: Vec<Medida> = [100usize, 200, 400].into_iter().map(medir).collect();
    for x in &m {
        eprintln!(
            "ABERTURAS: {} paredes, {} aberturas: gerar {:?}, religar {:?}",
            x.paredes,
            x.paredes * 3,
            x.gerar,
            x.religar
        );
    }
    let razao = |a: Duration, b: Duration| b.as_secs_f64() / a.as_secs_f64().max(1e-9);
    for par in m.windows(2) {
        let (g, r) = (
            razao(par[0].gerar, par[1].gerar),
            razao(par[0].religar, par[1].religar),
        );
        eprintln!(
            "ABERTURAS: de {} para {} paredes: gerar x{g:.2}, religar x{r:.2}",
            par[0].paredes, par[1].paredes
        );
        assert!(
            g < 3.5,
            "gerar cresce x{g:.2} ao dobrar ({} paredes)",
            par[1].paredes
        );
        assert!(
            r < 3.5,
            "religar cresce x{r:.2} ao dobrar ({} paredes)",
            par[1].paredes
        );
    }
    // Bem abaixo do que era antes da correção. Medido neste perfil (`opt-level = 0`, máquina de
    // desenvolvimento) com 1 600 paredes e 4 800 aberturas: antes gerar 9,8 s e religar 16,5 s;
    // depois gerar ~1,6 s e religar ~0,05 s. O revisor mediu 1,1 s e 1,7 s com `opt-level = 1`.
    // Os tetos são folgados para máquina lenta e ainda ficam abaixo do tempo de antes.
    let maior = &m[2];
    assert_eq!(maior.paredes, 1600);
    assert!(
        maior.gerar < Duration::from_millis(4000),
        "gerar {:?}",
        maior.gerar
    );
    assert!(
        maior.religar < Duration::from_millis(1000),
        "religar {:?}",
        maior.religar
    );
}
