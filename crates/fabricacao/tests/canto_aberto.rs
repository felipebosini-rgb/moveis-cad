//! Roupeiro em L com canto aberto (F2c-1, seções 3.4 e 7.11): a lista de corte e o DXF da
//! prateleira de canto. A receita é a do exemplo 3.4 da especificação (a mesma de
//! `crates/chapas/tests/canto_aberto.rs`), montada aqui e gerada na hora pelo motor de `chapas`,
//! como o `motor_dxf.rs` faz. Assim o teste não lê um projeto gravado que envelhece quando o
//! motor muda (F2c-1, revisão D10).

#![allow(dead_code)]

#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;
mod comum;

use std::collections::BTreeSet;

use chapas::pontos_de_partida::MateriaisPartida;
use fabricacao::{ErroExportacao, Exportacao, chave_do_aviso, exportar, perfis_de_fabrica};
use modelo::{
    Base, Canto, Conferencia, Conteudo, Item, ItemFerragem, Lado, Parte, Passa, Projeto, Receita,
    Sentido, Tamanho, Tampo, TipoDeCanto, Trecho, Vao,
};

const DATA: &str = "2026-12-08";

/// Balcão de fábrica com caixa e frente de 18 mm e fundo de 6 mm, como o do teste do motor.
fn molde() -> Receita {
    let materiais = MateriaisPartida {
        caixa: cc::id(cc::MDF18),
        fundo: cc::id(cc::MDF6),
        frente: cc::id(cc::MDF18),
        fita_caixa: Some(cc::id(cc::FITA)),
        fita_frente: Some(cc::id(cc::FITA)),
    };
    chapas::pontos_de_partida::balcao(&materiais, &cc::ferragens_partida())
}

fn trecho(largura: f64, altura: f64, profundidade: f64, raiz: Vao) -> Trecho {
    let mut t = molde().trechos.remove(0);
    t.caixa.largura = cc::mm(largura);
    t.caixa.altura = cc::mm(altura);
    t.caixa.profundidade = cc::mm(profundidade);
    t.caixa.base = Base::Chao;
    t.caixa.tampo = Tampo::Inteiro;
    t.interior = raiz;
    t.frentes = Vec::new();
    t
}

fn livre(no: u32, itens: Vec<Item>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Livre(itens),
    }
}

fn dividido(no: u32, partes: Vec<(Tamanho, Vao)>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes: partes
                .into_iter()
                .map(|(tamanho, vao)| Parte::nova(tamanho, vao))
                .collect(),
        },
    }
}

fn prateleiras(no: u32, quantidade: u8) -> Item {
    Item::PrateleirasRegulaveis {
        no,
        quantidade,
        recuo: cc::mm(20.0),
    }
}

/// O roupeiro em L do exemplo 3.4: A (o que passa) 1600 × 2200 × 600, com 600 livres na ponta de
/// canto e 4 prateleiras; B (o que para) 1000 × 2200 × 600, com 400 livres no vão do canto. Canto
/// aberto, virada à direita, A passa.
fn roupeiro_em_l_aberto() -> Receita {
    let a = trecho(
        1600.0,
        2200.0,
        600.0,
        dividido(
            10,
            vec![
                (Tamanho::Proporcao(1), livre(11, vec![])),
                (
                    Tamanho::Fixo(cc::mm(600.0)),
                    livre(12, vec![prateleiras(13, 4)]),
                ),
            ],
        ),
    );
    let b = trecho(
        1000.0,
        2200.0,
        600.0,
        dividido(
            20,
            vec![
                (Tamanho::Fixo(cc::mm(400.0)), livre(21, vec![])),
                (Tamanho::Proporcao(1), livre(22, vec![prateleiras(23, 4)])),
            ],
        ),
    );
    let mut r = molde();
    r.trechos = vec![a, b];
    r.cantos = vec![Canto {
        virada: Lado::Direita,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Aberto,
        regua: cc::mm(0.0),
    }];
    r.proximo_no = 1000;
    r
}

/// O projeto do roupeiro em L aberto, gerado pelo motor de `chapas` (com as ferragens conferidas,
/// como a exportação pede).
fn projeto_do_roupeiro() -> Projeto {
    let mut proj = cc::projeto_com(Some(roupeiro_em_l_aberto()));
    proj.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in cc::itens() {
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

/// A exportação do perfil "Fornecedor padrão" (lista e DXF). Sem erro nenhum; os avisos (a
/// furação de borda que a máquina do perfil não faz) são aceitos como a tela aceita.
fn exportacao(p: &Projeto) -> Exportacao {
    let perfil = perfis_de_fabrica().remove(2);
    match exportar(p, &perfil, DATA, &BTreeSet::new()) {
        Ok(e) => e,
        Err(ErroExportacao::Bloqueada {
            erros,
            avisos_pendentes,
        }) => {
            assert!(erros.is_empty(), "{erros:#?}");
            let aceitos = avisos_pendentes.iter().map(chave_do_aviso).collect();
            exportar(p, &perfil, DATA, &aceitos).expect("sai com os avisos aceitos")
        }
        Err(outro) => panic!("{outro}"),
    }
}

fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
}

#[test]
fn lista_do_roupeiro_em_l_tem_o_reforco_de_canto_b_e_a_prateleira_de_canto_com_a_caixa_dela() {
    let e = exportacao(&projeto_do_roupeiro());
    let lista = String::from_utf8(e.arquivos["lista.csv"].clone()).unwrap();
    let linhas: Vec<&str> = lista.lines().collect();
    // O reforço de canto de B (o que para): 2200 × 18 de espessura, com 100 mm de largura na
    // caixa. A lista dá 99 mm de corte: a fita da frente (1 mm) sai da largura, como na lateral
    // (599 de 600).
    let reforco: Vec<&&str> = linhas
        .iter()
        .filter(|l| l.contains(";Reforço de canto B;"))
        .collect();
    assert_eq!(reforco.len(), 1, "{linhas:#?}");
    assert!(
        reforco[0].contains(";1;2200,0;99,0;18,0;2200,0;99,0;"),
        "{}",
        reforco[0]
    );
    // A lateral da ponta de canto de B saiu da lista.
    assert!(
        !linhas.iter().any(|l| l.contains("Lateral esquerda B")),
        "{linhas:#?}"
    );
    // As 4 prateleiras de canto de A (o que passa): a caixa da peça no móvel é 598 × 992,8; o corte
    // sai 598 × 991,8, porque a fita da borda de 598 mm (y = 0) tira 1 mm (pendência D11, de fita).
    let prateleira: Vec<&&str> = linhas
        .iter()
        .filter(|l| l.contains(";Prateleira regulável A;4;598,0;991,8;18,0;598,0;991,8;"))
        .collect();
    assert_eq!(prateleira.len(), 1, "{linhas:#?}");
}

#[test]
fn dxf_das_prateleiras_de_canto_tem_o_contorno_e_os_dois_recortes() {
    let e = exportacao(&projeto_do_roupeiro());
    // As prateleiras com o contorno de 598 × 991,8 são as de canto de A: quatro peças, cada uma
    // com os dois recortes no sistema da peça de corte. Os recortes são x ∈ [0, 118] e
    // x ∈ [592,8, 598], e y ∈ [0, 436]: o projeto tem y ∈ [0, 437], e a usinagem perde 1 mm na
    // fita da borda y = 0 (C1), como o exportador faz em todas as usinagens (`peca.rs`).
    let mut de_canto = 0;
    for (nome, bytes) in &e.arquivos {
        if !nome.starts_with("dxf/") {
            continue;
        }
        let d = comum::leitor_dxf::ler(bytes);
        let (x0, y0, x1, y1) = d.caixa("CONTORNO");
        if !(perto((x1 - x0, y1 - y0), (598.0, 991.8))) {
            continue;
        }
        de_canto += 1;
        let recortes: Vec<Vec<(f64, f64)>> = d
            .da_camada("RECORTE")
            .iter()
            .map(|r| r.vertices.clone())
            .collect();
        assert_eq!(recortes.len(), 2, "{nome}: {recortes:?}");
        let esperados = [
            [(0.0, 0.0), (118.0, 0.0), (118.0, 436.0), (0.0, 436.0)],
            [(592.8, 0.0), (598.0, 0.0), (598.0, 436.0), (592.8, 436.0)],
        ];
        // Os quatro cantos de cada recorte, sem olhar a ordem em que o DXF os escreve.
        for (r, esperado) in recortes.iter().zip(esperados) {
            assert_eq!(r.len(), 4, "{nome}: {r:?}");
            for q in esperado {
                assert!(
                    r.iter().any(|p| perto(*p, q)),
                    "{nome}: {q:?} não está em {r:?}"
                );
            }
        }
    }
    assert_eq!(de_canto, 4, "as quatro prateleiras de canto de A");
}

#[test]
fn roupeiro_em_l_aberto_do_motor_sai_limpo_com_fresa_de_6_para_tudo() {
    // Canto aberto do motor com a fresa de 6 para tudo e as brocas usuais: sai sem defeito. Antes
    // o canto dava FB021 falso (R1), e o móvel não gerava trajetória.
    comum::simulador_de_revisao::exige_limpo_com_celula(
        "roupeiro em L aberto, fresa de 6 para tudo",
        &projeto_do_roupeiro(),
        &comum::perfil_usual_do_motor(),
        0.5,
    );
}
