//! Tempo da prancha A0 com a planta de 500 paredes e 5 000 móveis (meta da etapa 6): montagem
//! fria (gera a vista e monta) e com cache (a vista já gerada). Rode em release, com os números:
//!
//! `cargo test -p cad2d --release --test prancha_tempo -- --ignored --nocapture`

mod comum_prancha;
mod comum_vistas;

use std::time::Instant;

use cad2d::prancha::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    EscopoDaVista, FormatoDaPrancha, Id, Orientacao, Prancha, Projeto, SerieDePapel, TipoDaVista,
};

fn prancha_a0(
    salas: usize,
    moveis: usize,
    escala: u32,
) -> (Projeto, Id<Prancha>, Id<modelo::DefinicaoDeVista>) {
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
        .unwrap()
        .0;
    // O centro da planta: salas em grade de 25 x (salas/25) a cada 6 m.
    let colunas = salas.min(25) as f64;
    let linhas = salas.div_ceil(25) as f64;
    let centro = (colunas * 6000.0 / 2.0, linhas * 6000.0 / 2.0);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(2, Some(planta), (600.0, 420.0), (1150.0, 780.0), centro),
    );
    // A mesma vista num detalhe: gerada uma vez só.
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
    (p, pr, planta)
}

fn medir(
    salas: usize,
    moveis: usize,
    escala: u32,
) -> (std::time::Duration, std::time::Duration, usize) {
    let (p, pr, vista) = prancha_a0(salas, moveis, escala);
    // Só gerar a vista (sem montar as primitivas), para repartir o tempo da montagem fria.
    let tg = Instant::now();
    let gerada = gerar_vista(&p, vista, Default::default(), &Default::default());
    let t_gerar = tg.elapsed();
    drop(gerada);
    let mut cache = CacheDeVistas::novo();
    let opcoes = OpcoesDaPrancha::default();
    let t0 = Instant::now();
    let fria = montar_prancha(&p, pr, versao(1), &mut cache, &opcoes).unwrap();
    let t_fria = t0.elapsed();
    assert_eq!(
        (fria.vistas_geradas, fria.vistas_do_cache),
        (1, 0),
        "duas janelas, uma vista"
    );
    let t1 = Instant::now();
    let quente = montar_prancha(&p, pr, versao(1), &mut cache, &opcoes).unwrap();
    let t_cache = t1.elapsed();
    assert_eq!((quente.vistas_geradas, quente.vistas_do_cache), (0, 1));
    assert_eq!(
        quente.exibicao.primitivas, fria.exibicao.primitivas,
        "determinística"
    );
    let n = fria.exibicao.primitivas.len();
    eprintln!(
        "PRANCHA A0, {salas} salas ({} paredes) e {} móveis, 1:{escala}: fria {t_fria:?}, com cache {t_cache:?}, {n} primitivas, {} avisos; gerar e montar a vista sozinha {t_gerar:?}",
        salas * 4,
        salas * moveis,
        fria.avisos.len()
    );
    (t_fria, t_cache, n)
}

/// A versão pequena roda sempre (em debug também) e confere que o cache serve e que nada estoura.
#[test]
fn prancha_a0_pequena_fria_e_com_cache() {
    let (fria, cache, n) = medir(10, 8, 100);
    assert!(n > 100);
    assert!(fria.as_secs() < 60 && cache.as_secs() < 60);
}

/// A meta da etapa: 500 paredes e 5 000 móveis.
#[test]
#[ignore = "lento em debug; rode em release com --ignored --nocapture"]
fn prancha_a0_com_500_paredes_e_5000_moveis() {
    let (fria, cache, n) = medir(125, 40, 200);
    assert!(n > 10_000);
    // Tetos folgados só para pegar explosão de custo.
    assert!(
        fria.as_secs() < 120 && cache.as_secs() < 120,
        "{fria:?} {cache:?}"
    );
}
