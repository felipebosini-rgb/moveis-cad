//! A ordem da lista é estável: a mesma entrada dá a mesma saída, com os móveis embaralhados dentro
//! do item (menos o primeiro, que dá os eixos). Também a impressão em hexadecimal e o desempenho.
//! Dados inventados.

mod comum;

use std::time::{Duration, Instant};

use comum::{Mundo, Peca, bloco_em_x, caixa, pose};
use modelo::{
    AlvoDaJustificativa, Eixo, Id, Movel, Papel, Remessa, TipoDeDiferenca, Transformacao,
};

const COTA: f64 = 2800.0;

/// Quatro móveis com vãos entre eles e um bloco cobrindo tudo: dá medida, vãos e a sua ordem.
fn cenario_com_quatro_moveis() -> (Mundo, modelo::Id<modelo::ItemDaPonte>, Vec<Id<Movel>>) {
    let mut m = Mundo::novo(COTA);
    let faixas = [
        (0.0, 900.0),
        (960.0, 1860.0),
        (1920.0, 2820.0),
        (2880.0, 3780.0),
    ];
    let moveis: Vec<Id<Movel>> = faixas
        .iter()
        .enumerate()
        .map(|(i, (x0, x1))| {
            m.movel(
                &format!("M{i}"),
                pose(0.0, *x0, 0.0),
                &caixa(x1 - x0, 1000.0, 700.0),
            )
        })
        .collect();
    let r = m.remessa(
        &[bloco_em_x(0.0, 3780.0, COTA, COTA + 700.0)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    let item = m.item(&[(r, 0)], &moveis);
    (m, item, moveis)
}

/// Gerador congruencial simples: a semente fixa faz a sequência ser sempre a mesma.
fn proximo(semente: &mut u64) -> u64 {
    *semente = semente
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *semente >> 33
}

/// Embaralha tudo menos o primeiro (Fisher-Yates com a semente dada).
fn embaralhar_depois_do_primeiro(moveis: &[Id<Movel>], semente: &mut u64) -> Vec<Id<Movel>> {
    let mut saida = moveis.to_vec();
    let n = saida.len();
    for i in (2..n).rev() {
        let j = 1 + (proximo(semente) as usize) % i;
        saida.swap(i, j);
    }
    saida
}

#[test]
fn cem_embaralhamentos_dao_a_mesma_lista() {
    let (mut m, item, moveis) = cenario_com_quatro_moveis();
    let referencia = m.conferir(1.0).unwrap();
    assert!(
        !referencia.diferencas.is_empty(),
        "o cenário precisa ter diferenças"
    );
    let mut semente = 20261231u64;
    for _ in 0..100 {
        let ordem = embaralhar_depois_do_primeiro(&moveis, &mut semente);
        m.trocar_moveis(item, ordem);
        let agora = m.conferir(1.0).unwrap();
        assert_eq!(agora.diferencas, referencia.diferencas);
        assert_eq!(agora.avisos, referencia.avisos);
    }
}

#[test]
fn impressao_e_hexadecimal_minusculo_de_64_caracteres() {
    let (m, _, _) = cenario_com_quatro_moveis();
    let c = m.conferir(1.0).unwrap();
    for d in &c.diferencas {
        assert_eq!(d.impressao.len(), 64);
        assert!(
            d.impressao
                .chars()
                .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
        );
    }
}

#[test]
fn tolerancia_fora_da_faixa_nao_conta_a_conferencia() {
    let (m, _, _) = cenario_com_quatro_moveis();
    assert!(m.conferir(1000.001).is_err());
    assert!(m.conferir(-1.0).is_err());
}

/// Um projeto de `itens` itens, cada um com `blocos_por_item` blocos e um móvel de 900 por 1000.
fn projeto_grande(itens: usize, blocos_por_item: usize) -> Mundo {
    let mut m = Mundo::novo(COTA);
    let remessas_necessarias = (itens * blocos_por_item).div_ceil(1000).max(1);
    let mut remessas = Vec::new();
    for k in 0..remessas_necessarias {
        let mut blocos = Vec::new();
        for b in 0..1000usize {
            let i = k * 1000 + b;
            if i >= itens * blocos_por_item {
                break;
            }
            let (item, pos) = (i / blocos_por_item, i % blocos_por_item);
            let x0 = pos as f64 * 100.0;
            let y0 = item as f64 * 2000.0;
            blocos.push([x0, x0 + 90.0, y0, y0 + 1000.0, COTA, COTA + 700.0]);
        }
        remessas.push(m.remessa(&blocos, Some(Transformacao::identidade()), true, None));
    }
    for item in 0..itens {
        let movel = m.movel(
            &format!("M{item}"),
            pose(0.0, 0.0, item as f64 * 2000.0),
            &caixa(900.0, 1000.0, 700.0),
        );
        let refs: Vec<(modelo::Id<modelo::Remessa>, u32)> = (0..blocos_por_item)
            .map(|pos| {
                let i = item * blocos_por_item + pos;
                (remessas[i / 1000], (i % 1000) as u32)
            })
            .collect();
        m.item(&refs, &[movel]);
    }
    m
}

#[test]
fn projeto_pequeno_confere_em_pouco_tempo() {
    let m = projeto_grande(30, 10);
    let inicio = Instant::now();
    let c = m.conferir(1.0).unwrap();
    assert!(!c.diferencas.is_empty());
    assert!(inicio.elapsed() < Duration::from_secs(5));
}

/// Um móvel de 25 chapas, todas na caixa de 900 por 1000 por 700 (mm).
fn movel_de_25_chapas() -> Vec<Peca> {
    (0..25)
        .map(|_| Peca {
            papel: Papel::Tampo,
            posicao: Transformacao::identidade(),
            comp: 900.0,
            larg: 1000.0,
            esp: 700.0,
        })
        .collect()
}

/// A rodada diária: 100 itens, cada um com 3 móveis de 25 chapas e 30 blocos (3000 blocos no
/// total), e 1000 justificativas espalhadas pelos itens, com impressões que não casam com nada.
fn projeto_da_rodada_diaria() -> Mundo {
    let mut m = Mundo::novo(COTA);
    let blocos: Vec<[f64; 6]> = (0..3000usize)
        .map(|i| {
            let (item, pos) = (i / 30, i % 30);
            let x0 = pos as f64 * 100.0;
            let y0 = item as f64 * 2000.0;
            [x0, x0 + 90.0, y0, y0 + 1000.0, COTA, COTA + 700.0]
        })
        .collect();
    let remessas: Vec<modelo::Id<Remessa>> = blocos
        .chunks(1000)
        .map(|parte| m.remessa(parte, Some(Transformacao::identidade()), true, None))
        .collect();
    let mut itens = Vec::new();
    for item in 0..100usize {
        let moveis: Vec<Id<Movel>> = (0..3usize)
            .map(|k| {
                m.movel(
                    &format!("M{item}-{k}"),
                    pose(0.0, k as f64 * 900.0, item as f64 * 2000.0),
                    &movel_de_25_chapas(),
                )
            })
            .collect();
        let refs: Vec<(modelo::Id<Remessa>, u32)> = (0..30usize)
            .map(|pos| {
                let i = item * 30 + pos;
                (remessas[i / 1000], (i % 1000) as u32)
            })
            .collect();
        itens.push(m.item(&refs, &moveis));
    }
    let tipos = [
        TipoDeDiferenca::FaltaFazer,
        TipoDeDiferenca::VaoNoConjunto,
        TipoDeDiferenca::Medida { eixo: Eixo::X },
        TipoDeDiferenca::Medida { eixo: Eixo::Y },
        TipoDeDiferenca::Medida { eixo: Eixo::Z },
        TipoDeDiferenca::Posicao { eixo: Eixo::X },
        TipoDeDiferenca::Posicao { eixo: Eixo::Y },
        TipoDeDiferenca::Posicao { eixo: Eixo::Z },
    ];
    for j in 0..1000usize {
        m.justificar(
            AlvoDaJustificativa::Item {
                item: itens[j % 100],
            },
            tipos[j % tipos.len()],
            &format!("antiga-{j}"),
            "2026-12-01",
        );
    }
    m
}

#[cfg_attr(
    debug_assertions,
    ignore = "rodada diária: 300 móveis de 25 chapas, 3000 blocos e 1000 justificativas em menos de 200 ms, só em release"
)]
#[test]
fn projeto_de_300_moveis_e_3000_blocos_em_menos_de_200_ms() {
    let m = projeto_da_rodada_diaria();
    let inicio = Instant::now();
    let c = m.conferir(1.0).unwrap();
    let tempo = inicio.elapsed();
    assert!(!c.diferencas.is_empty());
    assert!(tempo < Duration::from_millis(200), "levou {tempo:?}");
}
