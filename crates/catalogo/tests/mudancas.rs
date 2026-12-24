//! O que muda de um item de ferragem para outro (`mudancas_do_item`): os campos fora da regra e as
//! medidas da regra casadas pelo nome. Código, revisão e conferência não contam.

use catalogo::{
    MudancaDaFicha, RascunhoDeTabela, TipoDeTabela, mudancas_do_item, regra_com_tabelas,
};
use modelo::{Conferencia, FormaFerragem, ItemFerragem, Medida, RegraFuracao};

fn linha(limite: &str, valor: &str) -> catalogo::LinhaDeTabela {
    catalogo::LinhaDeTabela {
        limite: limite.into(),
        valor: valor.into(),
    }
}

fn tambor(linhas: &[(&str, &str)]) -> RascunhoDeTabela {
    RascunhoDeTabela {
        tipo: TipoDeTabela::ProfundidadeDoTambor,
        linhas: linhas.iter().map(|(l, v)| linha(l, v)).collect(),
    }
}

fn quantidade(linhas: &[(&str, &str)]) -> RascunhoDeTabela {
    RascunhoDeTabela {
        tipo: TipoDeTabela::Quantidade,
        linhas: linhas.iter().map(|(l, v)| linha(l, v)).collect(),
    }
}

fn item(regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        nome: "Minifix".into(),
        codigo: "MF-1".into(),
        revisao: 1,
        tipo: "junção".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
        forma: Default::default(),
    }
}

fn marca() -> Conferencia {
    Conferencia {
        data: "2026-12-05".into(),
        por: "Felipe".into(),
    }
}

/// O minifix com o tambor e a quantidade dados (em texto, como a tela).
fn minifix_com(tambor_linhas: &[(&str, &str)], quantidade_linhas: &[(&str, &str)]) -> RegraFuracao {
    regra_com_tabelas(
        &RegraFuracao::minifix(),
        &[tambor(tambor_linhas), quantidade(quantidade_linhas)],
    )
    .expect("tabelas válidas")
}

fn mudanca(nome: &str, antes: Option<&str>, depois: Option<&str>) -> MudancaDaFicha {
    MudancaDaFicha {
        nome: nome.into(),
        antes: antes.map(str::to_owned),
        depois: depois.map(str::to_owned),
    }
}

#[test]
fn tambor_que_muda_de_12_5_para_12_75_aparece_como_uma_linha() {
    let antes = item(minifix_com(&[("15", "12,5")], &[("400", "2"), ("", "3")]));
    let depois = item(minifix_com(&[("15", "12,75")], &[("400", "2"), ("", "3")]));
    assert_eq!(
        mudancas_do_item(&antes, &depois),
        vec![mudanca(
            "Profundidade do tambor, chapa a partir de 15 mm",
            Some("12,5 mm"),
            Some("12,75 mm"),
        )]
    );
}

#[test]
fn limite_de_quantidade_que_sobe_de_400_para_500_troca_as_faixas_inteiras() {
    let antes = item(minifix_com(&[("15", "12,5")], &[("400", "2"), ("", "3")]));
    let depois = item(minifix_com(&[("15", "12,5")], &[("500", "2"), ("", "3")]));
    assert_eq!(
        mudancas_do_item(&antes, &depois),
        vec![
            mudanca(
                "Quantidade, profundidade da junção até 500 mm",
                None,
                Some("2"),
            ),
            mudanca(
                "Quantidade, profundidade da junção acima de 500 mm",
                None,
                Some("3"),
            ),
            mudanca(
                "Quantidade, profundidade da junção até 400 mm",
                Some("2"),
                None,
            ),
            mudanca(
                "Quantidade, profundidade da junção acima de 400 mm",
                Some("3"),
                None,
            ),
        ]
    );
}

#[test]
fn cada_campo_fora_da_regra_aparece_com_o_seu_nome() {
    let antes = item(RegraFuracao::minifix());

    let mut nome = antes.clone();
    nome.nome = "Minifix novo".into();
    assert_eq!(
        mudancas_do_item(&antes, &nome),
        vec![mudanca("Nome", Some("Minifix"), Some("Minifix novo"))]
    );

    let mut tipo = antes.clone();
    tipo.tipo = "gaveta".into();
    assert_eq!(
        mudancas_do_item(&antes, &tipo),
        vec![mudanca("Tipo", Some("junção"), Some("gaveta"))]
    );

    let mut unidade = antes.clone();
    unidade.unidade = "par".into();
    assert_eq!(
        mudancas_do_item(&antes, &unidade),
        vec![mudanca("Unidade de compra", Some("un"), Some("par"))]
    );

    let mut pecas = antes.clone();
    pecas.pecas_por_unidade = 2;
    assert_eq!(
        mudancas_do_item(&antes, &pecas),
        vec![mudanca("Peças por unidade", Some("1"), Some("2"))]
    );

    let mut codigos = antes.clone();
    codigos
        .codigos_externos
        .insert("Leo (SP)".into(), "L-1".into());
    assert_eq!(
        mudancas_do_item(&antes, &codigos),
        vec![mudanca(
            "Códigos em outros sistemas",
            Some("nenhum"),
            Some("Leo (SP) L-1"),
        )]
    );

    let mut forma = antes.clone();
    forma.forma = FormaFerragem {
        comprimento: Some(Medida::de_mm(100.0).expect("medida válida")),
        ..Default::default()
    };
    assert_eq!(
        mudancas_do_item(&antes, &forma),
        vec![mudanca(
            "Forma no desenho 3D",
            Some("a do projeto"),
            Some("a do catálogo"),
        )]
    );
}

#[test]
fn campos_fora_da_regra_vem_antes_das_medidas() {
    let antes = item(minifix_com(&[("15", "12,5")], &[("", "2")]));
    let mut depois = item(minifix_com(&[("15", "12,75")], &[("", "2")]));
    depois.nome = "Minifix novo".into();
    let mudancas = mudancas_do_item(&antes, &depois);
    assert_eq!(mudancas.len(), 2);
    assert_eq!(mudancas[0].nome, "Nome");
    assert_eq!(
        mudancas[1].nome,
        "Profundidade do tambor, chapa a partir de 15 mm"
    );
}

#[test]
fn itens_iguais_nao_tem_mudanca() {
    let a = item(minifix_com(&[("15", "12,5")], &[("400", "2"), ("", "3")]));
    assert!(mudancas_do_item(&a, &a.clone()).is_empty());
}

#[test]
fn so_revisao_e_conferencia_diferentes_nao_tem_mudanca() {
    let antes = item(RegraFuracao::minifix());
    let mut depois = antes.clone();
    depois.revisao = 7;
    depois.codigo = "MF-OUTRO".into();
    depois.conferido_em = Some(marca());
    assert!(mudancas_do_item(&antes, &depois).is_empty());
}
