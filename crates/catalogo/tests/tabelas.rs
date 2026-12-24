//! As tabelas da regra de furação no catálogo: a tela edita o texto, cada linha é conferida, a
//! edição sobe a revisão e apaga a conferência, e a planilha reimportada não apaga a edição.

use catalogo::planilha::{ABA_CHAPAS, ABA_FERRAGENS, ABA_FITAS};
use catalogo::xlsx::{AbaParaEscrever, Celula, escrever};
use catalogo::{
    CatalogoDaEmpresa, LinhaDeTabela, RascunhoDeTabela, TipoDeTabela, exportar, planilha,
    regra_com_tabelas, tabelas_da_regra,
};
use modelo::{
    Conferencia, FaixaQuantidade, ItemFerragem, Material, Medida, RegraFuracao, TabelaQuantidade,
    TipoMaterial,
};

fn linha(limite: &str, valor: &str) -> LinhaDeTabela {
    LinhaDeTabela {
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

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        nome: format!("Ferragem {codigo}"),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
        forma: Default::default(),
    }
}

fn catalogo_com(itens: Vec<ItemFerragem>) -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        itens,
        ..CatalogoDaEmpresa::default()
    }
}

fn marca() -> Conferencia {
    Conferencia {
        data: "2026-12-05".into(),
        por: "Felipe".into(),
    }
}

/// O minifix com as tabelas dadas (tambor e quantidade, em texto).
fn minifix_com(
    tambor_linhas: &[(&str, &str)],
    quantidade_linhas: &[(&str, &str)],
) -> Result<RegraFuracao, String> {
    regra_com_tabelas(
        &RegraFuracao::minifix(),
        &[tambor(tambor_linhas), quantidade(quantidade_linhas)],
    )
}

/// O minifix inicial, com a quantidade dada (o tambor fica no valor inicial).
fn minifix_com_quantidade(linhas: &[(&str, &str)]) -> Result<RegraFuracao, String> {
    minifix_com(&[("15", "12,5"), ("18", "13,5")], linhas)
}

fn minifix_da_regra(regra: &RegraFuracao) -> &modelo::RegraMinifix {
    match regra {
        RegraFuracao::Minifix(m) => m,
        outra => panic!("devia ser minifix, veio {outra:?}"),
    }
}

// ---- Os exemplos do contrato, com a frase exata

#[test]
fn minifix_inicial_tem_as_duas_tabelas_com_o_tambor_primeiro() {
    assert_eq!(
        tabelas_da_regra(&RegraFuracao::minifix()),
        vec![
            tambor(&[("15", "12,5"), ("18", "13,5")]),
            quantidade(&[("400", "2"), ("", "3")]),
        ]
    );
}

#[test]
fn dobradica_de_caneco_inicial_tem_a_tabela_de_quantidade() {
    assert_eq!(
        tabelas_da_regra(&RegraFuracao::dobradica_caneco()),
        vec![quantidade(&[
            ("900", "2"),
            ("1600", "3"),
            ("2000", "4"),
            ("", "5")
        ])]
    );
}

#[test]
fn dobradica_de_ligacao_inicial_tem_a_tabela_de_quantidade() {
    assert_eq!(
        tabelas_da_regra(&RegraFuracao::dobradica_de_ligacao()),
        vec![quantidade(&[
            ("900", "2"),
            ("1600", "3"),
            ("2000", "4"),
            ("", "5")
        ])]
    );
}

#[test]
fn regra_sem_tabela_nao_devolve_tabela_nenhuma() {
    assert!(tabelas_da_regra(&RegraFuracao::puxador()).is_empty());
    assert_eq!(
        regra_com_tabelas(&RegraFuracao::puxador(), &[]),
        Ok(RegraFuracao::puxador())
    );
}

#[test]
fn tambor_com_decimal_vai_e_volta_como_12_75() {
    let r = minifix_com(
        &[("15", "12,75"), ("18", "13,5")],
        &[("400", "2"), ("", "3")],
    )
    .unwrap();
    assert_eq!(
        minifix_da_regra(&r).profundidade_tambor[0]
            .profundidade
            .mm(),
        12.75
    );
    assert_eq!(tabelas_da_regra(&r)[0].linhas[0].valor, "12,75");
}

#[test]
fn tambor_com_profundidade_igual_a_espessura_e_recusado() {
    assert_eq!(
        minifix_com(&[("15", "15")], &[("400", "2"), ("", "3")]).unwrap_err(),
        "Profundidade do tambor, linha 1: a profundidade (15) tem de ser menor que a espessura (15), senão o furo vaza a chapa"
    );
}

#[test]
fn tambor_com_ponto_no_lugar_de_virgula_e_recusado_como_ambiguo() {
    assert_eq!(
        minifix_com(&[("15", "2.750")], &[("400", "2"), ("", "3")]).unwrap_err(),
        "Profundidade do tambor, linha 1: \"2.750\" é ambíguo (2750 ou 2,75?): escreva sem o ponto de milhar (2750) ou com vírgula decimal (2,75)"
    );
}

#[test]
fn tambor_com_mais_de_3_casas_decimais_e_recusado() {
    assert_eq!(
        minifix_com(&[("15", "12,3456")], &[("400", "2"), ("", "3")]).unwrap_err(),
        "Profundidade do tambor, linha 1: use no máximo 3 casas decimais"
    );
}

#[test]
fn quantidade_com_limite_que_nao_cresce_e_recusada() {
    assert_eq!(
        minifix_com_quantidade(&[("400", "2"), ("300", "3"), ("", "4")]).unwrap_err(),
        "Quantidade, linha 2: o limite tem de ser maior que o da linha anterior"
    );
}

#[test]
fn quantidade_com_ultima_linha_com_limite_e_recusada() {
    assert_eq!(
        minifix_com_quantidade(&[("400", "2"), ("900", "3")]).unwrap_err(),
        "Quantidade, linha 2: a última linha vale para tudo acima: deixe o limite vazio"
    );
}

#[test]
fn quantidade_sem_limite_fora_da_ultima_linha_e_recusada() {
    assert_eq!(
        minifix_com_quantidade(&[("", "2"), ("", "3")]).unwrap_err(),
        "Quantidade, linha 1: falta o limite (só a última linha fica sem ele)"
    );
}

#[test]
fn quantidade_zero_e_recusada() {
    assert_eq!(
        minifix_com_quantidade(&[("400", "0"), ("", "3")]).unwrap_err(),
        "Quantidade, linha 1: a quantidade tem de ser um número inteiro de 1 a 20"
    );
}

#[test]
fn quantidade_so_inteira_de_1_a_20() {
    for recusada in ["2,0", "", "0", "21", "-1", "2,5"] {
        assert_eq!(
            minifix_com_quantidade(&[("400", recusada), ("", "3")]).unwrap_err(),
            "Quantidade, linha 1: a quantidade tem de ser um número inteiro de 1 a 20",
            "a quantidade {recusada:?} devia ser recusada"
        );
    }
    assert!(minifix_com_quantidade(&[("400", "1"), ("", "20")]).is_ok());
}

#[test]
fn quantidade_com_mm_no_limite_vale() {
    let r = minifix_com_quantidade(&[("400 mm", "2"), ("", "3")]).unwrap();
    assert_eq!(tabelas_da_regra(&r)[1].linhas[0].limite, "400");
}

#[test]
fn quantidade_com_limite_zero_ou_que_nao_e_medida_e_recusada() {
    assert_eq!(
        minifix_com_quantidade(&[("0", "2"), ("", "3")]).unwrap_err(),
        "Quantidade, linha 1: o limite tem de ser maior que zero"
    );
    assert_eq!(
        minifix_com_quantidade(&[("3000000000", "2"), ("", "3")]).unwrap_err(),
        "Quantidade, linha 1: medida fora da faixa"
    );
}

#[test]
fn tambor_com_linha_sem_espessura_ou_sem_valor_e_recusado() {
    assert_eq!(
        minifix_com(&[("", "12,5")], &[("400", "2"), ("", "3")]).unwrap_err(),
        "Profundidade do tambor, linha 1: falta a espessura"
    );
    assert_eq!(
        minifix_com(&[("15", "")], &[("400", "2"), ("", "3")]).unwrap_err(),
        "Profundidade do tambor, linha 1: falta o valor"
    );
}

#[test]
fn tambor_com_espessura_que_nao_cresce_e_recusado() {
    assert_eq!(
        minifix_com(
            &[("18", "13,5"), ("15", "12,5")],
            &[("400", "2"), ("", "3")]
        )
        .unwrap_err(),
        "Profundidade do tambor, linha 2: a espessura tem de ser maior que a da linha anterior"
    );
}

#[test]
fn tabela_sem_linha_e_recusada() {
    assert_eq!(
        minifix_com(&[], &[("400", "2"), ("", "3")]).unwrap_err(),
        "Profundidade do tambor: a tabela precisa de pelo menos uma linha"
    );
    assert_eq!(
        minifix_com_quantidade(&[]).unwrap_err(),
        "Quantidade: a tabela precisa de pelo menos uma linha"
    );
}

#[test]
fn rascunho_de_outra_forma_nao_e_o_da_regra() {
    assert_eq!(
        regra_com_tabelas(
            &RegraFuracao::minifix(),
            &[quantidade(&[("400", "2"), ("", "3")])]
        )
        .unwrap_err(),
        "as tabelas não são as desta regra"
    );
    assert_eq!(
        regra_com_tabelas(
            &RegraFuracao::puxador(),
            &[quantidade(&[("400", "2"), ("", "3")])]
        )
        .unwrap_err(),
        "as tabelas não são as desta regra"
    );
}

// ---- 2. Ida e volta das três regras com valores que não são os iniciais

#[test]
fn ida_e_volta_das_tres_regras_com_valores_nao_padrao() {
    let minifix = minifix_com(
        &[("16", "11,25"), ("19", "14,5")],
        &[("350", "2"), ("1200", "4"), ("", "6")],
    )
    .unwrap();
    let caneco = regra_com_tabelas(
        &RegraFuracao::dobradica_caneco(),
        &[quantidade(&[("600", "2"), ("1500", "3"), ("", "5")])],
    )
    .unwrap();
    let ligacao = regra_com_tabelas(
        &RegraFuracao::dobradica_de_ligacao(),
        &[quantidade(&[("800", "2"), ("", "4")])],
    )
    .unwrap();

    assert_eq!(
        tabelas_da_regra(&minifix),
        vec![
            tambor(&[("16", "11,25"), ("19", "14,5")]),
            quantidade(&[("350", "2"), ("1200", "4"), ("", "6")]),
        ]
    );
    assert_eq!(
        tabelas_da_regra(&caneco),
        vec![quantidade(&[("600", "2"), ("1500", "3"), ("", "5")])]
    );
    assert_eq!(
        tabelas_da_regra(&ligacao),
        vec![quantidade(&[("800", "2"), ("", "4")])]
    );
    for r in [&minifix, &caneco, &ligacao] {
        let volta = regra_com_tabelas(r, &tabelas_da_regra(r)).unwrap();
        assert_eq!(&volta, r, "tabela de volta não é a mesma regra");
    }
}

// ---- 3. Edição: sobe a revisão e apaga a conferência; igual, "400,0" e erro não mudam nada

fn catalogo_conferido() -> CatalogoDaEmpresa {
    let mut c = catalogo_com(vec![item("MINIFIX", RegraFuracao::minifix())]);
    c.definir_conferencia("MINIFIX", Some(marca())).unwrap();
    c
}

#[test]
fn editar_sobe_a_revisao_e_apaga_a_conferencia() {
    let mut c = catalogo_conferido();
    let mut t = tabelas_da_regra(&c.item("MINIFIX").unwrap().regra);
    t[1].linhas[0].limite = "500".into();

    assert_eq!(c.editar_tabelas("MINIFIX", &t), Ok(true));

    let i = c.item("MINIFIX").unwrap();
    assert_eq!(i.revisao, 2);
    assert_eq!(i.conferido_em, None);
    assert_eq!(tabelas_da_regra(&i.regra)[1].linhas[0], linha("500", "2"));
    assert_eq!(
        tabelas_da_regra(&i.regra)[0],
        tambor(&[("15", "12,5"), ("18", "13,5")]),
        "o tambor não foi editado e fica igual"
    );
}

#[test]
fn editar_igual_400_0_e_erro_nao_mudam_nada() {
    let antes = catalogo_conferido();

    let igual = tabelas_da_regra(&antes.item("MINIFIX").unwrap().regra);
    let mut c = antes.clone();
    assert_eq!(c.editar_tabelas("MINIFIX", &igual), Ok(false));
    assert_eq!(c, antes, "igual: nada muda");

    let mut zero_a_mais = tabelas_da_regra(&antes.item("MINIFIX").unwrap().regra);
    zero_a_mais[1].linhas[0].limite = "400,0".into();
    let mut c = antes.clone();
    assert_eq!(c.editar_tabelas("MINIFIX", &zero_a_mais), Ok(false));
    assert_eq!(c, antes, "\"400,0\" é o mesmo 400: nada muda");

    let mut recusada = tabelas_da_regra(&antes.item("MINIFIX").unwrap().regra);
    recusada[1].linhas[0].valor = "0".into();
    let mut c = antes.clone();
    assert_eq!(
        c.editar_tabelas("MINIFIX", &recusada),
        Err("Quantidade, linha 1: a quantidade tem de ser um número inteiro de 1 a 20".to_owned())
    );
    assert_eq!(c, antes, "erro: nada muda, nem revisão nem conferência");
}

#[test]
fn editar_recusa_codigo_inexistente_e_ferragem_sem_tabela() {
    let antes = catalogo_com(vec![
        item("MINIFIX", RegraFuracao::minifix()),
        item("PUXADOR", RegraFuracao::puxador()),
    ]);
    let mut c = antes.clone();
    assert_eq!(
        c.editar_tabelas("NAO-EXISTE", &[]),
        Err("o código \"NAO-EXISTE\" não está no catálogo".to_owned())
    );
    assert_eq!(
        c.editar_tabelas("PUXADOR", &[]),
        Err("a ferragem \"Ferragem PUXADOR\" não tem tabela a editar".to_owned())
    );
    assert_eq!(c, antes);
}

// ---- 4. Regra com quantidade 0 no disco

#[test]
fn regra_com_quantidade_zero_no_disco_salva_sem_mudar() {
    let mut m = minifix_da_regra(&RegraFuracao::minifix()).clone();
    m.quantidade = TabelaQuantidade(vec![
        FaixaQuantidade {
            ate: Medida::de_mm(400.0),
            quantidade: 0,
        },
        FaixaQuantidade {
            ate: None,
            quantidade: 3,
        },
    ]);
    let antes = catalogo_com(vec![item("MINIFIX", RegraFuracao::Minifix(m))]);

    let mut c = antes.clone();
    let t = tabelas_da_regra(&c.item("MINIFIX").unwrap().regra);
    assert_eq!(c.editar_tabelas("MINIFIX", &t), Ok(false));
    assert_eq!(c, antes);

    // Mudar outra linha sem consertar o zero continua recusado.
    let mut outra = t.clone();
    outra[1].linhas[1].valor = "4".into();
    assert_eq!(
        c.editar_tabelas("MINIFIX", &outra),
        Err("Quantidade, linha 1: a quantidade tem de ser um número inteiro de 1 a 20".to_owned())
    );
    assert_eq!(c, antes);
}

// ---- 5 a 8: a planilha e a edição

const CABECALHO_CHAPAS: [&str; 9] = [
    "código",
    "nome",
    "espessura (mm)",
    "comprimento (mm)",
    "largura (mm)",
    "tem veio (sim/não)",
    "refilo (mm)",
    "cor ou arquivo de textura",
    "código no Marcenaria App",
];

const CABECALHO_FITAS: [&str; 7] = [
    "código",
    "nome",
    "largura (mm)",
    "espessura (mm)",
    "cor ou arquivo de textura",
    "código da chapa com que combina",
    "código no Marcenaria App",
];

const CABECALHO_FERRAGENS: [&str; 8] = [
    "código",
    "nome",
    "tipo",
    "unidade",
    "modelo de regra",
    "medidas da regra",
    "peças por unidade",
    "código no Marcenaria App",
];

fn t(s: &str) -> Celula {
    Celula::texto(s)
}

fn cabecalho(nomes: &[&str]) -> Vec<Celula> {
    nomes.iter().map(|s| t(s)).collect()
}

/// Uma planilha só com as ferragens dadas (chapas e fitas vazias).
fn planilha_de_ferragens(ferragens: Vec<Vec<Celula>>) -> Vec<u8> {
    let mut linhas = vec![cabecalho(&CABECALHO_FERRAGENS)];
    linhas.extend(ferragens);
    escrever(&[
        AbaParaEscrever {
            nome: ABA_CHAPAS,
            linhas: &[cabecalho(&CABECALHO_CHAPAS)],
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FITAS,
            linhas: &[cabecalho(&CABECALHO_FITAS)],
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FERRAGENS,
            linhas: &linhas,
            larguras: &[],
        },
    ])
}

/// A linha do minifix na planilha, com o modelo e as medidas dados.
fn linha_do_minifix(modelo: &str, medidas: &str) -> Vec<Celula> {
    vec![
        t("MINIFIX"),
        t("Ferragem MINIFIX"),
        t("ferragem"),
        t("un"),
        t(modelo),
        if medidas.is_empty() {
            Celula::default()
        } else {
            t(medidas)
        },
        Celula::default(),
        Celula::default(),
    ]
}

/// O catálogo com o minifix inicial, editado na quantidade (rev 2) e conferido.
fn catalogo_editado_e_conferido() -> CatalogoDaEmpresa {
    let mut c = catalogo_com(vec![item("MINIFIX", RegraFuracao::minifix())]);
    let mut t = tabelas_da_regra(&c.item("MINIFIX").unwrap().regra);
    t[1].linhas[1].valor = "4".into();
    assert_eq!(c.editar_tabelas("MINIFIX", &t), Ok(true));
    c.definir_conferencia("MINIFIX", Some(marca())).unwrap();
    c
}

#[test]
fn editar_conferir_exportar_e_reler_mantem_tabela_revisao_e_conferencia() {
    let c = catalogo_editado_e_conferido();
    assert_eq!(c.item("MINIFIX").unwrap().revisao, 2);

    let (bytes, avisos) = exportar(&c, None);
    assert!(
        avisos
            .iter()
            .any(|a| a.contains("MINIFIX") && a.contains("tabela")),
        "a exportação avisa que a planilha não leva a tabela: {avisos:?}"
    );

    let lido = planilha::ler(&bytes, &c, None)
        .expect("a planilha exportada lê de novo")
        .catalogo;
    assert_eq!(lido, c, "reler contra o mesmo catálogo não muda nada");
    assert_eq!(
        tabelas_da_regra(&lido.item("MINIFIX").unwrap().regra)[1].linhas[1].valor,
        "4"
    );
}

#[test]
fn planilha_que_muda_outra_medida_mantem_a_tabela_sobe_a_revisao_e_apaga_a_conferencia() {
    let atual = catalogo_editado_e_conferido();
    let bytes = planilha_de_ferragens(vec![linha_do_minifix("minifix", "diametro_tambor=16")]);

    let lido = planilha::ler(&bytes, &atual, None)
        .expect("planilha boa")
        .catalogo;

    let i = lido.item("MINIFIX").unwrap();
    assert_eq!(
        tabelas_da_regra(&i.regra),
        tabelas_da_regra(&atual.item("MINIFIX").unwrap().regra),
        "a tabela editada continua"
    );
    assert_eq!(minifix_da_regra(&i.regra).diametro_tambor.mm(), 16.0);
    assert_eq!(i.revisao, 3, "mudou uma medida: a revisão sobe");
    assert_eq!(i.conferido_em, None, "a conferência se apaga");
}

#[test]
fn planilha_que_troca_o_modelo_de_regra_usa_a_tabela_inicial() {
    let atual = catalogo_editado_e_conferido();
    let bytes = planilha_de_ferragens(vec![linha_do_minifix("dobradica_caneco", "")]);

    let lido = planilha::ler(&bytes, &atual, None)
        .expect("planilha boa")
        .catalogo;

    let i = lido.item("MINIFIX").unwrap();
    assert_eq!(
        tabelas_da_regra(&i.regra),
        vec![quantidade(&[
            ("900", "2"),
            ("1600", "3"),
            ("2000", "4"),
            ("", "5")
        ])],
        "outro modelo: vale a tabela inicial do modelo novo"
    );
    assert_eq!(i.conferido_em, None);
}

#[test]
fn refazer_heranca_depois_de_editar_e_reler_a_planilha_contra_o_catalogo_editado() {
    let antes_da_edicao = catalogo_com(vec![item("MINIFIX", RegraFuracao::minifix())]);
    let bytes = planilha_de_ferragens(vec![linha_do_minifix("minifix", "diametro_tambor=16")]);
    let mut previa = planilha::ler(&bytes, &antes_da_edicao, None).expect("planilha boa");

    let editado = catalogo_editado_e_conferido();
    previa.refazer_heranca(&editado);

    let relida = planilha::ler(&bytes, &editado, None)
        .expect("planilha boa")
        .catalogo;
    assert_eq!(previa.catalogo, relida);
    assert_eq!(
        tabelas_da_regra(&previa.catalogo.item("MINIFIX").unwrap().regra),
        tabelas_da_regra(&editado.item("MINIFIX").unwrap().regra),
        "a prévia refeita tem a tabela editada"
    );
}

#[test]
fn item_que_sai_e_volta_recomeca_com_a_tabela_inicial_e_sem_conferencia() {
    let atual = catalogo_editado_e_conferido();
    let sem_minifix = planilha_de_ferragens(vec![]);
    let saiu = planilha::ler(&sem_minifix, &atual, None)
        .expect("planilha sem o minifix")
        .catalogo;
    assert!(saiu.item("MINIFIX").is_none());

    let bytes = planilha_de_ferragens(vec![linha_do_minifix("minifix", "")]);
    let voltou = planilha::ler(&bytes, &saiu, None)
        .expect("planilha com o minifix de volta")
        .catalogo;
    let i = voltou.item("MINIFIX").unwrap();
    assert_eq!(
        tabelas_da_regra(&i.regra)[1].linhas[1].valor,
        "3",
        "volta com a tabela inicial"
    );
    assert_eq!(i.conferido_em, None, "volta sem conferência");
    assert_eq!(i.revisao, 3, "volta pela última revisão que teve, mais um");
}

#[test]
fn o_json_do_catalogo_guarda_a_tabela_editada() {
    let c = catalogo_editado_e_conferido();
    let json = c.para_json();
    let volta = CatalogoDaEmpresa::de_json(&json).expect("o JSON lê de volta");
    assert_eq!(volta, c);
    assert_eq!(
        tabelas_da_regra(&volta.item("MINIFIX").unwrap().regra)[1].linhas[1],
        linha("", "4")
    );
    assert!(json.contains("profundidade_tambor"), "{json}");
}

#[test]
fn medida_com_separadores_fora_do_lugar_ou_sinal_e_recusada_antes_da_leitura() {
    for texto in [
        "1.2,5", "90.0,5", "1e1", "-5", "+5", "1,2,3", "12,", ",5", "inf", "1 200",
    ] {
        assert_eq!(
            minifix_com_quantidade(&[(texto, "2"), ("", "3")]).unwrap_err(),
            format!("Quantidade, linha 1: {texto:?} não é um número"),
            "texto {texto:?}"
        );
    }
}

#[test]
fn medida_com_forma_valida_e_aceita_com_o_valor_certo() {
    for (texto, mm) in [
        ("12,75", 12.75),
        ("12.75", 12.75),
        ("1200", 1200.0),
        ("1.200,5", 1200.5),
        (" 400 mm ", 400.0),
    ] {
        let r = minifix_com_quantidade(&[(texto, "2"), ("", "3")])
            .unwrap_or_else(|e| panic!("{texto:?} devia valer: {e}"));
        assert_eq!(
            minifix_da_regra(&r).quantidade.0[0].ate.unwrap().mm(),
            mm,
            "texto {texto:?}"
        );
    }
}

// ---- Herança das três regras e edição por ferragem

const CANECO: &str = "CANECO";
const LIGACAO: &str = "LIGACAO";
const TRES: [&str; 3] = ["MINIFIX", CANECO, LIGACAO];

/// A linha de uma ferragem qualquer na planilha, com o modelo dado e sem medidas.
fn linha_da_ferragem(codigo: &str, modelo: &str) -> Vec<Celula> {
    vec![
        t(codigo),
        t(&format!("Ferragem {codigo}")),
        t("ferragem"),
        t("un"),
        t(modelo),
        Celula::default(),
        Celula::default(),
        Celula::default(),
    ]
}

/// As três regras com as tabelas iniciais, sem edição.
fn tres_regras_iniciais() -> CatalogoDaEmpresa {
    catalogo_com(vec![
        item("MINIFIX", RegraFuracao::minifix()),
        item(CANECO, RegraFuracao::dobradica_caneco()),
        item(LIGACAO, RegraFuracao::dobradica_de_ligacao()),
    ])
}

/// As três regras com todas as tabelas editadas (o tambor e a quantidade do minifix, a
/// quantidade das dobradiças) e conferidas.
fn tres_regras_editadas_e_conferidas() -> CatalogoDaEmpresa {
    let mut c = tres_regras_iniciais();
    let mut minifix = tabelas_da_regra(&c.item("MINIFIX").unwrap().regra);
    minifix[0].linhas[0].valor = "11,5".into();
    minifix[1].linhas[0].valor = "7".into();
    assert_eq!(c.editar_tabelas("MINIFIX", &minifix), Ok(true));
    let mut caneco = tabelas_da_regra(&c.item(CANECO).unwrap().regra);
    caneco[0].linhas[0].valor = "7".into();
    assert_eq!(c.editar_tabelas(CANECO, &caneco), Ok(true));
    let mut ligacao = tabelas_da_regra(&c.item(LIGACAO).unwrap().regra);
    ligacao[0].linhas[0].valor = "7".into();
    assert_eq!(c.editar_tabelas(LIGACAO, &ligacao), Ok(true));
    for codigo in TRES {
        c.definir_conferencia(codigo, Some(marca())).unwrap();
    }
    c
}

#[test]
fn as_tres_regras_editadas_voltam_iguais_depois_de_exportar_e_reler() {
    let c = tres_regras_editadas_e_conferidas();
    let (bytes, _) = exportar(&c, None);
    let lido = planilha::ler(&bytes, &c, None)
        .expect("a planilha exportada lê de novo")
        .catalogo;
    for codigo in TRES {
        assert_eq!(lido.item(codigo), c.item(codigo), "ferragem {codigo}");
    }
}

#[test]
fn refazer_heranca_com_as_tres_regras_editadas_deixa_as_tres_iguais_as_editadas() {
    let antes_da_edicao = tres_regras_iniciais();
    let bytes = planilha_de_ferragens(vec![
        linha_da_ferragem("MINIFIX", "minifix"),
        linha_da_ferragem(CANECO, "dobradica_caneco"),
        linha_da_ferragem(LIGACAO, "dobradica_de_ligacao"),
    ]);
    let mut previa = planilha::ler(&bytes, &antes_da_edicao, None).expect("planilha boa");

    let editado = tres_regras_editadas_e_conferidas();
    previa.refazer_heranca(&editado);
    for codigo in TRES {
        assert_eq!(
            previa.catalogo.item(codigo),
            editado.item(codigo),
            "ferragem {codigo}"
        );
    }
}

fn catalogo_com_chapa_e_dois_minifix() -> CatalogoDaEmpresa {
    let mut c = catalogo_com(vec![
        item("MINIFIX-A", RegraFuracao::minifix()),
        item("MINIFIX-B", RegraFuracao::minifix()),
    ]);
    c.materiais = vec![Material {
        nome: "Chapa CHAPA-1".into(),
        codigo: "CHAPA-1".into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(180),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }];
    c.definir_conferencia("MINIFIX-A", Some(marca())).unwrap();
    c.definir_conferencia("MINIFIX-B", Some(marca())).unwrap();
    c
}

#[test]
fn editar_uma_ferragem_nao_mexe_nas_outras() {
    let antes = catalogo_com_chapa_e_dois_minifix();
    let mut c = antes.clone();
    let mut tabelas = tabelas_da_regra(&c.item("MINIFIX-B").unwrap().regra);
    tabelas[1].linhas[0].valor = "5".into();
    assert_eq!(c.editar_tabelas("MINIFIX-B", &tabelas), Ok(true));

    // O esperado muda só a regra, a revisão e a conferência do segundo minifix.
    let mut esperado = antes.clone();
    let mut m = minifix_da_regra(&antes.item("MINIFIX-B").unwrap().regra).clone();
    m.quantidade.0[0].quantidade = 5;
    esperado.itens[1].regra = RegraFuracao::Minifix(m);
    esperado.itens[1].revisao = 2;
    esperado.itens[1].conferido_em = None;
    assert_eq!(c, esperado);
}
