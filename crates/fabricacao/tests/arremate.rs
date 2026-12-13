//! Arremate contra parede e teto (motor 13) na fabricação: a peça da frente sai na lista de corte
//! com o material da frente e a observação da sobra; o retorno sai sem observação.
//!
//! Conta à mão (caso 1 do briefing: roupeiro 1000 × 2200 × 560, caixa e frente de 18 mm, arremate
//! esquerdo com folga 40): a frente tem 40 + 10 = 50 mm de largura (a sobra de fábrica é 10 mm) e
//! 2200 mm de altura, e o retorno, o padrão de 50 mm. Os dois têm 18 mm de espessura.

#![allow(dead_code)]

#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;

use chapas::catalogo::CatalogoMapa;
use chapas::pontos_de_partida::MateriaisPartida;
use fabricacao::{
    PecaFabricacao, escrever_lista, ferragens_do_projeto, pecas_do_projeto, perfis_de_fabrica,
};
use modelo::{Arremate, Base, Conferencia, ItemFerragem, LadoDoArremate, Papel, Projeto, Receita};

const DATA: &str = "2026-12-09";

/// Trecho final da observação, igual ao escrito em `lista.rs`.
const FRASE: &str = "a borda do lado da parede/teto vai sem fita";

/// O roupeiro do caso 1 (1000 × 2200 × 560, base no chão), com o arremate dado no lado esquerdo.
fn roupeiro(arremate: Option<Arremate>) -> Receita {
    let materiais = MateriaisPartida {
        caixa: cc::id(cc::MDF18),
        fundo: cc::id(cc::MDF6),
        frente: cc::id(cc::MDF18),
        fita_caixa: Some(cc::id(cc::FITA)),
        fita_frente: Some(cc::id(cc::FITA)),
    };
    let mut r = chapas::pontos_de_partida::balcao(&materiais, &cc::ferragens_partida());
    r.trechos[0].caixa.largura = cc::mm(1000.0);
    r.trechos[0].caixa.altura = cc::mm(2200.0);
    r.trechos[0].caixa.base = Base::Chao;
    if let Some(a) = arremate {
        r.trechos[0].acabamentos.arremate[LadoDoArremate::Esquerdo.indice()] = Some(a);
    }
    r
}

/// O projeto do roupeiro, com as ferragens conferidas e o móvel recalculado pelo motor.
fn projeto_do_roupeiro(arremate: Option<Arremate>) -> Projeto {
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
                nome: "Roupeiro".into(),
                posicao: modelo::Transformacao::identidade(),
                receita: Some(roupeiro(arremate)),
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

/// As peças de arremate do projeto (`Papel::Fechamento`), pelo perfil "Fornecedor padrão".
fn pecas_do_arremate(proj: &Projeto) -> Vec<PecaFabricacao> {
    let perfil = perfis_de_fabrica().remove(2);
    pecas_do_projeto(proj, &perfil)
        .into_iter()
        .filter(|p| {
            p.chave
                .as_ref()
                .is_some_and(|k| k.papel == Papel::Fechamento)
        })
        .collect()
}

/// A lista de corte do projeto inteiro, pelo mesmo perfil.
fn lista_do(proj: &Projeto) -> String {
    let perfil = perfis_de_fabrica().remove(2);
    let pecas = pecas_do_projeto(proj, &perfil);
    let ferragens = ferragens_do_projeto(proj, &perfil);
    String::from_utf8(escrever_lista(proj, &perfil, &pecas, &ferragens)).expect("utf-8")
}

/// A frente é a peça de índice 0 (o retorno, de índice 1, não leva observação).
fn frente(pecas: &[PecaFabricacao]) -> &PecaFabricacao {
    pecas
        .iter()
        .find(|p| p.chave.as_ref().is_some_and(|k| k.indice == 0))
        .expect("frente do arremate")
}

/// As medidas da peça em qualquer ordem (o veio decide qual é o comprimento).
fn tem_medidas(p: &PecaFabricacao, a: f64, b: f64) -> bool {
    (p.comprimento_final == cc::mm(a) && p.largura_final == cc::mm(b))
        || (p.comprimento_final == cc::mm(b) && p.largura_final == cc::mm(a))
}

#[test]
fn frente_do_arremate_sai_com_o_material_da_frente_e_a_sobra_na_observacao() {
    let arremate = Arremate {
        folga: cc::mm(40.0),
        sobra: None,
        retorno: None,
        material: None,
    };
    let proj = projeto_do_roupeiro(Some(arremate));
    let pecas = pecas_do_arremate(&proj);
    assert_eq!(pecas.len(), 2, "frente e retorno: {pecas:#?}");

    let f = frente(&pecas);
    assert_eq!(f.material, cc::id(cc::MDF18), "material da frente");
    assert_eq!(f.espessura, cc::mm(18.0));
    assert!(tem_medidas(f, 2200.0, 50.0), "frente 2200 × 50: {f:#?}");

    let lista = lista_do(&proj);
    let com_frase: Vec<&str> = lista.lines().filter(|l| l.contains(FRASE)).collect();
    assert_eq!(
        com_frase.len(),
        1,
        "só a frente leva a observação:\n{lista}"
    );
    assert!(
        com_frase[0].contains("inclui 10,0 mm de sobra para recorte em obra"),
        "{}",
        com_frase[0]
    );
}

#[test]
fn a_sobra_da_receita_vai_para_a_observacao_e_para_a_medida_da_frente() {
    let arremate = Arremate {
        folga: cc::mm(40.0),
        sobra: Some(cc::mm(25.0)),
        retorno: None,
        material: None,
    };
    let proj = projeto_do_roupeiro(Some(arremate));
    let pecas = pecas_do_arremate(&proj);
    let f = frente(&pecas);
    assert!(
        tem_medidas(f, 2200.0, 65.0),
        "frente 2200 × 65 (40 + 25): {f:#?}"
    );

    let lista = lista_do(&proj);
    assert!(
        lista.contains("inclui 25,0 mm de sobra para recorte em obra"),
        "{lista}"
    );
}

#[test]
fn sem_arremate_nenhuma_linha_da_lista_leva_a_observacao() {
    let proj = projeto_do_roupeiro(None);
    assert!(pecas_do_arremate(&proj).is_empty());
    let lista = lista_do(&proj);
    assert!(!lista.contains(FRASE), "{lista}");
}
