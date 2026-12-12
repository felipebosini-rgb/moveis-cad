//! Tamponamento por trecho (motor 11) na fabricação: as peças de tamponamento saem na lista de
//! corte com o material da frente e a medida de corte desconta a fita que a chapa tem nas bordas.
//!
//! Conta à mão (balcão de 800 × 720 × 560, caixa e frente de 18 mm, fita de 1,0 mm, desconto a
//! partir de 1,0 mm do padrão da empresa, sobra zero do perfil "Fornecedor padrão"): a lateral
//! tamponada tem 820 × 580 mm (comprimento em Z, largura em Y). A fita da frente é uma borda C
//! (ao longo do comprimento), então desconta da largura: 580 − 1 = 579. A fita de cima é uma
//! borda L (ao longo da largura), então desconta do comprimento: 820 − 1 = 819.

#![allow(dead_code)]

#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;

use chapas::catalogo::CatalogoMapa;
use chapas::pontos_de_partida::MateriaisPartida;
use fabricacao::{PecaFabricacao, pecas_do_projeto, perfis_de_fabrica};
use modelo::{
    Conferencia, ItemFerragem, LadoDoTamponamento, Papel, Projeto, Receita, Tamponamento,
};

const DATA: &str = "2026-12-09";

/// O balcão padrão com o tamponamento marcado nos lados dados (material e avanço de fábrica).
fn balcao_tamponado(lados: &[LadoDoTamponamento]) -> Receita {
    let materiais = MateriaisPartida {
        caixa: cc::id(cc::MDF18),
        fundo: cc::id(cc::MDF6),
        frente: cc::id(cc::MDF18),
        fita_caixa: Some(cc::id(cc::FITA)),
        fita_frente: Some(cc::id(cc::FITA)),
    };
    let mut r = chapas::pontos_de_partida::balcao(&materiais, &cc::ferragens_partida());
    for lado in lados {
        r.trechos[0].acabamentos.tamponamento[lado.indice()] = Some(Tamponamento {
            material: None,
            avanco_frontal: None,
        });
    }
    r
}

/// O projeto do balcão tamponado, com as ferragens conferidas e o móvel recalculado pelo motor.
fn projeto_do_balcao(lados: &[LadoDoTamponamento]) -> Projeto {
    let lista: Vec<_> = cc::itens();
    let cat = CatalogoMapa {
        materiais: cc::materiais().into_iter().collect(),
        itens: lista.clone().into_iter().collect(),
    };
    let mut proj = Projeto::novo("teste");
    proj.transacao("montar", |tx| {
        for (i, m) in cat.materiais.clone() {
            tx.inserir_com_id(i, m)?;
        }
        for (i, it) in lista.clone() {
            tx.inserir_com_id(i, it)?;
        }
        tx.inserir_com_id(
            cc::id(cc::AMBIENTE),
            modelo::Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            },
        )?;
        tx.inserir_com_id(
            cc::id(cc::MOVEL),
            modelo::Movel {
                proximo_numero_peca: 1,
                ambiente: cc::id(cc::AMBIENTE),
                nome: "Móvel".into(),
                posicao: modelo::Transformacao::identidade(),
                receita: Some(balcao_tamponado(lados)),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            },
        )?;
        Ok(())
    })
    .expect("montar projeto");
    proj.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in lista.clone() {
            tx.alterar(i, |it: &mut ItemFerragem| {
                it.conferido_em = Some(Conferencia {
                    data: DATA.into(),
                    por: "teste".into(),
                })
            })?;
        }
        Ok(())
    })
    .unwrap();
    let mut ids = chapas::IdsSequenciais::novo(cc::INICIO_IDS);
    let (resumo, _) =
        chapas::recalcular_movel(&mut proj, cc::id(cc::MOVEL), &mut ids).expect("recalcular");
    assert!(
        resumo.pendencias.is_empty(),
        "pendências do motor: {:?}",
        resumo.pendencias
    );
    proj
}

/// As peças de tamponamento do projeto, pelo perfil "Fornecedor padrão".
fn pecas_de_tamponamento(proj: &Projeto) -> Vec<PecaFabricacao> {
    let perfil = perfis_de_fabrica().remove(2);
    pecas_do_projeto(proj, &perfil)
        .into_iter()
        .filter(|p| {
            p.chave
                .as_ref()
                .is_some_and(|k| k.papel == Papel::Tamponamento)
        })
        .collect()
}

#[test]
fn tamponamentos_saem_na_lista_de_corte_com_o_material_da_frente() {
    let proj = projeto_do_balcao(&[LadoDoTamponamento::Esquerdo, LadoDoTamponamento::Direito]);
    let pecas = pecas_de_tamponamento(&proj);
    assert_eq!(pecas.len(), 2, "{pecas:#?}");
    for p in &pecas {
        assert_eq!(p.material, cc::id(cc::MDF18), "material da frente");
        assert_eq!(p.espessura, cc::mm(18.0));
        assert_eq!(p.comprimento_final, cc::mm(820.0));
        assert_eq!(p.largura_final, cc::mm(580.0));
    }
}

#[test]
fn medida_de_corte_desconta_a_fita_da_frente_e_do_topo() {
    let proj = projeto_do_balcao(&[LadoDoTamponamento::Esquerdo, LadoDoTamponamento::Direito]);
    let pecas = pecas_de_tamponamento(&proj);
    assert_eq!(pecas.len(), 2);
    for p in &pecas {
        // Fita de 1,0 mm na frente (C1) e no topo (L1 na esquerda, L2 na direita, espelhado), com
        // limite de 1,0 mm: as duas descontam.
        assert!(
            p.fitas.c1.is_some() && (p.fitas.l1.is_some() || p.fitas.l2.is_some()),
            "{:?}",
            p.fitas
        );
        assert_eq!(p.comprimento_corte, cc::mm(819.0), "820 − 1 do topo");
        assert_eq!(p.largura_corte, cc::mm(579.0), "580 − 1 da frente");
    }
}
