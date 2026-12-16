//! Pendência da B4 (Modo Arquitetura): a prancha que o caderno gerou e a pessoa editou é marcada
//! como editada **no mesmo passo** da edição, para a próxima geração não a substituir. Vale para
//! as operações de prancha e para o desenho feito direto na folha. Prancha manual não ganha a marca.

use cad2d::caderno::{CAMPO_ORIGEM_CADERNO, ETIQUETA_EDITADO, ETIQUETA_GERADO};
use cad2d::comandos::{Comando, MemoriaDosComandos};
use editor::planta::mundo::{DestinoDoLote, Mundo, executar_lote_em};
use editor::prancha::operacoes;
use modelo::{Desenho2D, FormatoDaPrancha, Historico, Id, Ponto2D, Prancha, Projeto};

/// Uma prancha (marcada como gerada ou não) e o desenho da folha dela.
struct Cenario {
    projeto: Projeto,
    historico: Historico,
    prancha: Id<Prancha>,
    desenho: Id<Desenho2D>,
}

fn cenario(gerada: bool) -> Cenario {
    let mut projeto = Projeto::novo("Pendência B4");
    let mut historico = Historico::default();
    let (prancha, desenho) = {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        let prancha =
            operacoes::criar_prancha(&mut m, "Caderno", FormatoDaPrancha::A3_PAISAGEM).unwrap();
        if gerada {
            m.transacao("marcar como gerada", |tx| {
                tx.alterar(prancha, |p: &mut Prancha| {
                    p.carimbo
                        .campos
                        .insert(CAMPO_ORIGEM_CADERNO.to_owned(), ETIQUETA_GERADO.to_owned());
                })
            })
            .unwrap();
        }
        // `criar_prancha` já cria o desenho da prancha (a folha).
        let desenho = m
            .projeto
            .vista()
            .desenho_da_prancha(prancha)
            .map(|(id, _)| id)
            .expect("a prancha tem o desenho da folha");
        (prancha, desenho)
    };
    Cenario {
        projeto,
        historico,
        prancha,
        desenho,
    }
}

fn origem(projeto: &Projeto, prancha: Id<Prancha>) -> Option<String> {
    projeto
        .obter(prancha)
        .and_then(|p| p.carimbo.campos.get(CAMPO_ORIGEM_CADERNO).cloned())
}

#[test]
fn renomear_a_prancha_gerada_marca_como_editada() {
    let mut c = cenario(true);
    {
        let mut m = Mundo::novo(&mut c.projeto, &mut c.historico);
        operacoes::renomear_prancha(&mut m, c.prancha, "Caderno ajustado").unwrap();
    }
    assert_eq!(
        origem(&c.projeto, c.prancha).as_deref(),
        Some(ETIQUETA_EDITADO)
    );
}

#[test]
fn renomear_a_prancha_manual_nao_ganha_a_marca() {
    let mut c = cenario(false);
    {
        let mut m = Mundo::novo(&mut c.projeto, &mut c.historico);
        operacoes::renomear_prancha(&mut m, c.prancha, "Manual ajustada").unwrap();
    }
    assert_eq!(origem(&c.projeto, c.prancha), None);
}

#[test]
fn desenhar_na_folha_da_prancha_gerada_marca_como_editada() {
    let mut c = cenario(true);
    {
        let mut m = Mundo::novo(&mut c.projeto, &mut c.historico);
        let mut memoria = MemoriaDosComandos::default();
        executar_lote_em(
            &mut m,
            DestinoDoLote::Papel {
                desenho: c.desenho,
                folha: 0,
            },
            "Linha na folha",
            &[Comando::Linha {
                a: Ponto2D { x: 0.0, y: 0.0 },
                b: Ponto2D { x: 100.0, y: 0.0 },
            }],
            &mut memoria,
        )
        .unwrap();
    }
    assert_eq!(
        origem(&c.projeto, c.prancha).as_deref(),
        Some(ETIQUETA_EDITADO)
    );
}

#[test]
fn desenhar_na_folha_da_prancha_manual_nao_ganha_a_marca() {
    let mut c = cenario(false);
    {
        let mut m = Mundo::novo(&mut c.projeto, &mut c.historico);
        let mut memoria = MemoriaDosComandos::default();
        executar_lote_em(
            &mut m,
            DestinoDoLote::Papel {
                desenho: c.desenho,
                folha: 0,
            },
            "Linha na folha",
            &[Comando::Linha {
                a: Ponto2D { x: 0.0, y: 0.0 },
                b: Ponto2D { x: 100.0, y: 0.0 },
            }],
            &mut memoria,
        )
        .unwrap();
    }
    assert_eq!(origem(&c.projeto, c.prancha), None);
}

/// S2 (2ª revisão): campo, revisão e data do carimbo não marcam a prancha gerada como editada. A P5 leva essas
/// edições à prancha nova na regeneração; marcar a prancha faria a regeneração preservá-la e criar outra ao lado.
#[test]
fn campo_revisao_e_data_do_carimbo_na_prancha_gerada_nao_marcam_como_editada() {
    let mut c = cenario(true);
    {
        let mut m = Mundo::novo(&mut c.projeto, &mut c.historico);
        operacoes::definir_campo_do_carimbo(&mut m, c.prancha, "DESENHISTA", "Ana").unwrap();
        operacoes::definir_revisao(&mut m, c.prancha, "R01").unwrap();
        operacoes::definir_data_do_carimbo(&mut m, c.prancha, Some("2026-12-01")).unwrap();
    }
    assert_eq!(
        origem(&c.projeto, c.prancha).as_deref(),
        Some(ETIQUETA_GERADO),
        "uma edição do carimbo marcou a prancha gerada como editada"
    );
}
