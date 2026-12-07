//! Correções da revisão do PR 6D (importar o carimbo por DXF): o teto de candidatos na ordem do
//! arquivo (M3) e o `$INSUNITS` escrito como real (O2). Cada teste falhava antes da correção.

use cad2d::prancha::{OpcoesDaImportacao, importar_carimbo_dxf};

fn par(c: i32, v: impl std::fmt::Display) -> String {
    format!("{c}\r\n{v}\r\n")
}

fn linha(x1: f64) -> String {
    [
        par(0, "LINE"),
        par(8, "0"),
        par(10, 0),
        par(20, 0),
        par(30, 0),
        par(11, x1),
        par(21, 0),
        par(31, 0),
    ]
    .concat()
}

fn attdef(etiqueta: &str, altura: f64) -> String {
    [
        par(0, "ATTDEF"),
        par(8, "0"),
        par(10, 1),
        par(20, 1),
        par(30, 0),
        par(40, altura),
        par(1, ""),
        par(3, etiqueta),
        par(2, etiqueta),
        par(70, 0),
    ]
    .concat()
}

fn insercao(bloco: &str, x: f64) -> String {
    [
        par(0, "INSERT"),
        par(8, "0"),
        par(2, bloco),
        par(10, x),
        par(20, 0),
        par(30, 0),
    ]
    .concat()
}

fn bloco(nome: &str, conteudo: &str) -> String {
    [
        par(0, "BLOCK"),
        par(8, "0"),
        par(2, nome),
        par(70, 0),
        par(10, 0),
        par(20, 0),
        par(30, 0),
        par(3, nome),
        conteudo.to_owned(),
        par(0, "ENDBLK"),
        par(8, "0"),
    ]
    .concat()
}

fn arquivo(unidade: &str, blocos: &str) -> String {
    [
        par(0, "SECTION"),
        par(2, "HEADER"),
        par(9, "$ACADVER"),
        par(1, "AC1015"),
        par(9, "$INSUNITS"),
        par(70, unidade),
        par(0, "ENDSEC"),
        par(0, "SECTION"),
        par(2, "BLOCKS"),
        blocos.to_owned(),
        par(0, "ENDSEC"),
        par(0, "SECTION"),
        par(2, "ENTITIES"),
        par(0, "ENDSEC"),
        par(0, "EOF"),
    ]
    .concat()
}

/// O carimbo insere 60 células, cada uma com um atributo, e está depois delas na tabela de blocos.
fn arquivo_com_muitas_celulas() -> String {
    let mut blocos = String::new();
    let mut conteudo = [linha(175.0), attdef("PROJETO", 4.0)].concat();
    for k in 0..60 {
        blocos += &bloco(
            &format!("CELULA{k:02}"),
            &[linha(10.0), attdef(&format!("C{k}"), 2.0)].concat(),
        );
        conteudo += &insercao(&format!("CELULA{k:02}"), f64::from(k) * 2.0);
    }
    blocos += &bloco("CARIMBO-GRANDE", &conteudo);
    arquivo("4", &blocos)
}

/// 60 blocos de anotação com um atributo (etiquetas de sala, de nível...) antes do carimbo, que
/// tem mais campos.
fn arquivo_com_muitas_etiquetas() -> String {
    let mut blocos = String::new();
    for k in 0..60 {
        blocos += &bloco(
            &format!("ETIQUETA{k:02}"),
            &[linha(10.0), attdef("SALA", 2.0)].concat(),
        );
    }
    let conteudo = [
        linha(175.0),
        attdef("PROJETO", 4.0),
        attdef("CLIENTE", 4.0),
        attdef("FOLHA", 4.0),
    ]
    .concat();
    blocos += &bloco("CARIMBO-DO-ESCRITORIO", &conteudo);
    arquivo("4", &blocos)
}

#[test]
fn o_carimbo_nao_some_atras_de_mais_de_50_celulas_que_ele_mesmo_usa() {
    let a = arquivo_com_muitas_celulas();
    let r = importar_carimbo_dxf(a.as_bytes(), &OpcoesDaImportacao::default()).expect("importar");
    assert_eq!(r.candidatos.len(), 50);
    assert_eq!(
        r.candidatos[0].nome, "CARIMBO-GRANDE",
        "o carimbo (que ninguém insere) vem antes das peças dele"
    );
    assert_eq!(r.candidatos[0].pacote.dependencias.len(), 60);
}

#[test]
fn o_carimbo_com_mais_campos_vem_antes_de_50_etiquetas_soltas() {
    let a = arquivo_com_muitas_etiquetas();
    let r = importar_carimbo_dxf(a.as_bytes(), &OpcoesDaImportacao::default()).expect("importar");
    assert_eq!(r.candidatos.len(), 50);
    assert_eq!(r.candidatos[0].nome, "CARIMBO-DO-ESCRITORIO");
    assert!(
        r.avisos.iter().any(|a| a.contains("só os 50")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn bloco_pedido_pelo_nome_entra_mesmo_depois_do_teto_de_candidatos() {
    // 60 blocos independentes com atributo; o pedido é o último da tabela.
    let mut blocos = String::new();
    for k in 0..60 {
        blocos += &bloco(
            &format!("ETIQUETA{k:02}"),
            &[linha(10.0), attdef("SALA", 2.0)].concat(),
        );
    }
    let a = arquivo("4", &blocos);
    let lista = importar_carimbo_dxf(a.as_bytes(), &OpcoesDaImportacao::default()).unwrap();
    assert!(!lista.candidatos.iter().any(|c| c.nome == "ETIQUETA59"));
    let o = OpcoesDaImportacao {
        so_o_bloco: Some("etiqueta59".into()),
        ..OpcoesDaImportacao::default()
    };
    let r = importar_carimbo_dxf(a.as_bytes(), &o).expect("importar pelo nome");
    assert_eq!(r.candidatos.len(), 1);
    assert_eq!(r.candidatos[0].nome, "ETIQUETA59");
}

#[test]
fn insunits_escrito_como_real_vale_a_unidade() {
    // 7 x 2 polegadas, `$INSUNITS` "1.0": o leitor aceita o inteiro escrito como real em qualquer
    // grupo, e o carimbo não pode sair 25,4 vezes menor.
    let blocos = bloco("CARIMBO", &[linha(7.0), attdef("PROJETO", 0.15)].concat());
    for escrita in ["1", "1.0", " 1.0 ", "1e0"] {
        let a = arquivo(escrita, &blocos);
        let r = importar_carimbo_dxf(a.as_bytes(), &OpcoesDaImportacao::default()).unwrap();
        let c = &r.candidatos[0];
        assert!(
            (c.largura_mm - 7.0 * 25.4).abs() < 1e-6,
            "$INSUNITS {escrita:?}: {} mm",
            c.largura_mm
        );
        assert!(
            !c.avisos.iter().any(|a| a.contains("não diz a unidade")),
            "{:?}",
            c.avisos
        );
    }
}
