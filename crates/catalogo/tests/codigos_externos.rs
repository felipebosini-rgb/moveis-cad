//! Os códigos de cada item em outros sistemas (a aba "Códigos em outros sistemas" da planilha): o
//! que entra, o que recusa, o que mantém quando a aba falta, e o que muda a revisão.

use catalogo::empresa::chave_do_sistema;
use catalogo::planilha::{ABA_CHAPAS, ABA_CODIGOS, ABA_FERRAGENS, ABA_FITAS};
use catalogo::xlsx::{AbaParaEscrever, Celula, escrever};
use catalogo::{
    CatalogoDaEmpresa, ErroDeLinha, ErroPlanilha, Previa, SISTEMA_MARCENARIA_APP, TipoDeItem,
    exportar, planilha,
};

type Linhas = Vec<Vec<Celula>>;

fn t(s: &str) -> Celula {
    Celula::texto(s)
}
fn n(s: &str) -> Celula {
    Celula::numero(s)
}
fn vazio() -> Celula {
    Celula::default()
}

fn cab_chapas() -> Vec<Celula> {
    [
        "código",
        "nome",
        "espessura (mm)",
        "comprimento (mm)",
        "largura (mm)",
        "tem veio (sim/não)",
        "refilo (mm)",
        "cor ou arquivo de textura",
        "código no Marcenaria App",
    ]
    .iter()
    .map(|s| t(s))
    .collect()
}

fn cab_fitas() -> Vec<Celula> {
    [
        "código",
        "nome",
        "largura (mm)",
        "espessura (mm)",
        "cor ou arquivo de textura",
        "código da chapa com que combina",
        "código no Marcenaria App",
    ]
    .iter()
    .map(|s| t(s))
    .collect()
}

fn cab_ferragens() -> Vec<Celula> {
    [
        "código",
        "nome",
        "tipo",
        "unidade",
        "modelo de regra",
        "medidas da regra",
        "peças por unidade",
        "código no Marcenaria App",
    ]
    .iter()
    .map(|s| t(s))
    .collect()
}

fn cab_codigos() -> Vec<Celula> {
    [
        "tipo (chapa, fita ou ferragem)",
        "código do item",
        "sistema",
        "código no sistema",
    ]
    .iter()
    .map(|s| t(s))
    .collect()
}

/// As três abas de uma planilha boa: uma chapa (MDF-B18, com o Marcenaria App MA-1), uma fita e
/// uma dobradiça (DOB-35).
fn abas_base() -> (Linhas, Linhas, Linhas) {
    let chapas = vec![
        cab_chapas(),
        vec![
            t("MDF-B18"),
            t("MDF Branco 18"),
            n("18"),
            n("2750"),
            n("1850"),
            t("não"),
            n("10"),
            vazio(),
            t("MA-1"),
        ],
    ];
    let fitas = vec![
        cab_fitas(),
        vec![
            t("FITA-B22"),
            t("Fita branca 22"),
            n("22"),
            n("0.45"),
            vazio(),
            t("MDF-B18"),
            vazio(),
        ],
    ];
    let ferragens = vec![
        cab_ferragens(),
        vec![
            t("DOB-35"),
            t("Dobradiça 35"),
            t("dobradiça"),
            t("un"),
            t("dobradica_caneco"),
            t("diametro_caneco=35"),
            vazio(),
            vazio(),
        ],
    ];
    (chapas, fitas, ferragens)
}

/// A planilha com a aba de códigos (`Some`) ou sem ela (`None`).
fn planilha_com(codigos: Option<Linhas>) -> Vec<u8> {
    let (chapas, fitas, ferragens) = abas_base();
    let mut abas = vec![
        AbaParaEscrever {
            nome: ABA_CHAPAS,
            linhas: &chapas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FITAS,
            linhas: &fitas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FERRAGENS,
            linhas: &ferragens,
            larguras: &[],
        },
    ];
    if let Some(codigos) = &codigos {
        abas.push(AbaParaEscrever {
            nome: ABA_CODIGOS,
            linhas: codigos,
            larguras: &[],
        });
    }
    escrever(&abas)
}

/// Uma linha da aba de códigos com as quatro colunas.
fn linha(tipo: &str, item: &str, sistema: &str, codigo: &str) -> Vec<Celula> {
    vec![t(tipo), t(item), t(sistema), t(codigo)]
}

/// A aba de códigos com o cabeçalho e as linhas dadas.
fn codigos(linhas: Vec<Vec<Celula>>) -> Linhas {
    let mut aba = vec![cab_codigos()];
    aba.extend(linhas);
    aba
}

fn ler(bytes: &[u8], atual: &CatalogoDaEmpresa) -> Result<planilha::PlanilhaLida, ErroPlanilha> {
    planilha::ler(bytes, atual, None)
}

fn lido(bytes: &[u8], atual: &CatalogoDaEmpresa) -> CatalogoDaEmpresa {
    ler(bytes, atual).expect("planilha boa").catalogo
}

fn erros_de(bytes: &[u8], atual: &CatalogoDaEmpresa) -> Vec<ErroDeLinha> {
    match ler(bytes, atual) {
        Err(ErroPlanilha::Linhas { erros, .. }) => erros,
        outro => panic!("esperava erros de linha, veio {outro:?}"),
    }
}

/// O primeiro erro da aba de códigos, com a coluna e o motivo para conferir.
fn erro_de_codigos(bytes: &[u8]) -> ErroDeLinha {
    let erros = erros_de(bytes, &CatalogoDaEmpresa::default());
    assert!(
        erros.iter().all(|e| e.aba == ABA_CODIGOS),
        "só erros da aba de códigos: {erros:?}"
    );
    erros.into_iter().next().expect("ao menos um erro")
}

fn avisos_de(bytes: &[u8], atual: &CatalogoDaEmpresa) -> Vec<String> {
    ler(bytes, atual).expect("planilha boa").avisos
}

#[test]
fn chave_do_sistema_junta_espacos_minusculas_e_sem_acento() {
    assert_eq!(chave_do_sistema("  Leo   (SP) "), "leo (sp)");
    assert_eq!(chave_do_sistema("Ação Móveis"), "acao moveis");
    // Parênteses e pontuação contam: são sistemas diferentes.
    assert_ne!(
        chave_do_sistema("Leo (SP)"),
        chave_do_sistema("Leo (Campinas)")
    );
    assert_ne!(chave_do_sistema("Leo SP"), chave_do_sistema("Leo (SP)"));
}

#[test]
fn codigos_de_sistemas_diferentes_entram_no_item() {
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "Leo (SP)", "L-1"),
        linha("chapa", "MDF-B18", "Leo (Campinas)", "C-9"),
        linha("ferragem", "DOB-35", "Leo (SP)", "D-7"),
    ])));
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    let mdf = c.material("MDF-B18").unwrap();
    assert_eq!(mdf.codigos_externos["Leo (SP)"], "L-1");
    assert_eq!(mdf.codigos_externos["Leo (Campinas)"], "C-9");
    assert_eq!(mdf.codigos_externos[SISTEMA_MARCENARIA_APP], "MA-1");
    assert_eq!(
        c.item("DOB-35").unwrap().codigos_externos["Leo (SP)"],
        "D-7"
    );
    assert!(c.material("FITA-B22").unwrap().codigos_externos.is_empty());
}

#[test]
fn item_que_nao_esta_na_planilha_e_erro() {
    let bytes = planilha_com(Some(codigos(vec![linha(
        "chapa",
        "NAO-EXISTE",
        "Leo",
        "X",
    )])));
    let e = erro_de_codigos(&bytes);
    assert_eq!(e.linha, 2);
    assert_eq!(e.coluna, "código do item");
    assert!(e.motivo.contains("não está nas abas"), "{}", e.motivo);
}

#[test]
fn tipo_que_nao_bate_com_o_item_e_erro() {
    let bytes = planilha_com(Some(codigos(vec![linha("fita", "MDF-B18", "Leo", "X")])));
    let e = erro_de_codigos(&bytes);
    assert!(
        e.motivo.contains("é chapa nesta planilha, não fita"),
        "{}",
        e.motivo
    );
}

#[test]
fn tipo_desconhecido_e_erro_na_coluna_tipo() {
    let bytes = planilha_com(Some(codigos(vec![linha("parede", "MDF-B18", "Leo", "X")])));
    let e = erro_de_codigos(&bytes);
    assert_eq!(e.coluna, "tipo (chapa, fita ou ferragem)");
    assert!(
        e.motivo.contains("não é chapa, fita nem ferragem"),
        "{}",
        e.motivo
    );
}

#[test]
fn codigo_em_material_e_ferragem_pede_o_tipo() {
    // O mesmo código existe como chapa e como ferragem: sem tipo, é erro; com o tipo, entra.
    let (chapas, fitas, mut ferragens) = abas_base();
    ferragens.push(vec![
        t("MDF-B18"),
        t("Dobradiça de teste"),
        t("dobradiça"),
        t("un"),
        t("dobradica_caneco"),
        vazio(),
        vazio(),
        vazio(),
    ]);
    let montar = |cod: Vec<Vec<Celula>>| {
        escrever(&[
            AbaParaEscrever {
                nome: ABA_CHAPAS,
                linhas: &chapas,
                larguras: &[],
            },
            AbaParaEscrever {
                nome: ABA_FITAS,
                linhas: &fitas,
                larguras: &[],
            },
            AbaParaEscrever {
                nome: ABA_FERRAGENS,
                linhas: &ferragens,
                larguras: &[],
            },
            AbaParaEscrever {
                nome: ABA_CODIGOS,
                linhas: &cod,
                larguras: &[],
            },
        ])
    };
    let sem_tipo = montar(codigos(vec![linha("", "MDF-B18", "Leo", "X")]));
    let e = erro_de_codigos(&sem_tipo);
    assert!(e.motivo.contains("mais de um tipo"), "{}", e.motivo);
    assert!(e.motivo.contains("coluna \"tipo\""), "{}", e.motivo);

    let com_tipo = montar(codigos(vec![
        linha("chapa", "MDF-B18", "Leo", "X1"),
        linha("ferragem", "MDF-B18", "Leo", "X2"),
    ]));
    let c = lido(&com_tipo, &CatalogoDaEmpresa::default());
    assert_eq!(c.material("MDF-B18").unwrap().codigos_externos["Leo"], "X1");
    assert_eq!(c.item("MDF-B18").unwrap().codigos_externos["Leo"], "X2");
}

#[test]
fn tipo_vazio_com_codigo_so_de_um_tipo_acha_o_item() {
    let bytes = planilha_com(Some(codigos(vec![linha("", "DOB-35", "Leo", "D-7")])));
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    assert_eq!(c.item("DOB-35").unwrap().codigos_externos["Leo"], "D-7");
}

#[test]
fn codigo_do_item_sistema_e_codigo_no_sistema_sao_aparados() {
    // O espaço nas pontas não se vê no Excel: some, como nas outras abas (não é recusado).
    let bytes = planilha_com(Some(codigos(vec![linha(
        " chapa ",
        " MDF-B18 ",
        " Leo ",
        " 00123 ",
    )])));
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    let mdf = c.material("MDF-B18").unwrap();
    assert_eq!(mdf.codigos_externos["Leo"], "00123");
    // Além do Leo, o código do Marcenaria App da própria planilha (MA-1).
    assert_eq!(mdf.codigos_externos.len(), 2);
}

#[test]
fn linhas_que_so_diferem_no_espaco_sao_repetidas() {
    // Sistema com espaço a mais é o mesmo sistema do item: a segunda linha repete a primeira.
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "Leo", "L-1"),
        linha("chapa", "MDF-B18", " Leo ", "L-2"),
    ])));
    let e = erro_de_codigos(&bytes);
    assert_eq!(e.linha, 3);
    assert_eq!(e.coluna, "sistema");
    assert!(e.motivo.contains("na linha 2"), "{}", e.motivo);

    // Item com espaço a mais também é o mesmo item.
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "Leo", "L-1"),
        linha("chapa", " MDF-B18", "Leo", "L-2"),
    ])));
    let e = erro_de_codigos(&bytes);
    assert_eq!(e.linha, 3);
    assert!(e.motivo.contains("na linha 2"), "{}", e.motivo);
}

#[test]
fn codigo_no_sistema_com_espaco_e_o_mesmo_codigo() {
    // " 00123 " e "00123" são o mesmo código: a planilha guarda "00123".
    let bytes = planilha_com(Some(codigos(vec![linha(
        "chapa", "MDF-B18", "Leo", "00123",
    )])));
    let sem = lido(&bytes, &CatalogoDaEmpresa::default());
    let bytes = planilha_com(Some(codigos(vec![linha(
        "chapa", "MDF-B18", "Leo", " 00123 ",
    )])));
    let com = lido(&bytes, &CatalogoDaEmpresa::default());
    assert_eq!(
        com.material("MDF-B18").unwrap().codigos_externos,
        sem.material("MDF-B18").unwrap().codigos_externos
    );
}

#[test]
fn sistema_com_mais_de_64_caracteres_e_erro() {
    let longo = "s".repeat(65);
    let bytes = planilha_com(Some(codigos(vec![linha("chapa", "MDF-B18", &longo, "X")])));
    let e = erro_de_codigos(&bytes);
    assert_eq!(e.coluna, "sistema");
    assert!(e.motivo.contains("64"), "{}", e.motivo);
}

#[test]
fn caractere_de_controle_e_erro() {
    // O escritor do xlsx tira os controles que o XML não aceita; a tabulação passa e é controle.
    let bytes = planilha_com(Some(codigos(vec![linha("chapa", "MDF-B18", "Le\tO", "X")])));
    let e = erro_de_codigos(&bytes);
    assert!(e.motivo.contains("controle"), "{}", e.motivo);
}

#[test]
fn erro_do_excel_nao_vira_codigo() {
    for ruim in ["#N/A", "#REF!", "#valor!", "#NÚM!"] {
        let bytes = planilha_com(Some(codigos(vec![linha("chapa", "MDF-B18", "Leo", ruim)])));
        let e = erro_de_codigos(&bytes);
        assert_eq!(e.coluna, "código no sistema", "{ruim}");
        assert!(e.motivo.contains("erro de fórmula"), "{ruim}: {}", e.motivo);
    }
}

#[test]
fn codigo_digitado_como_numero_entra_com_aviso_e_numero_com_ponto_e_erro() {
    let bytes = planilha_com(Some(codigos(vec![vec![
        t("chapa"),
        t("MDF-B18"),
        t("Leo"),
        n("1234"),
    ]])));
    let avisos = avisos_de(&bytes, &CatalogoDaEmpresa::default());
    assert!(
        avisos
            .iter()
            .any(|a| a.contains("código digitado como número na linha 2: confira")),
        "{avisos:?}"
    );
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    assert_eq!(
        c.material("MDF-B18").unwrap().codigos_externos["Leo"],
        "1234"
    );

    let com_ponto = planilha_com(Some(codigos(vec![vec![
        t("chapa"),
        t("MDF-B18"),
        t("Leo"),
        n("1.5"),
    ]])));
    let e = erro_de_codigos(&com_ponto);
    assert_eq!(e.coluna, "código no sistema");
    assert!(
        e.motivo.contains("formate a coluna como texto"),
        "{}",
        e.motivo
    );

    let longo = planilha_com(Some(codigos(vec![vec![
        t("chapa"),
        t("MDF-B18"),
        t("Leo"),
        n("1234567890123456"),
    ]])));
    let e = erro_de_codigos(&longo);
    assert!(
        e.motivo.contains("formate a coluna como texto"),
        "{}",
        e.motivo
    );
}

#[test]
fn mesmo_item_e_mesmo_sistema_duas_vezes_e_erro_com_a_linha_anterior() {
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "Leo (sp)", "L-1"),
        linha("chapa", "MDF-B18", "Leo  (SP)", "L-2"),
    ])));
    let e = erro_de_codigos(&bytes);
    assert_eq!(e.linha, 3);
    assert!(e.motivo.contains("na linha 2"), "{}", e.motivo);
}

#[test]
fn marcenaria_app_na_aba_igual_a_coluna_e_tudo_bem_e_diferente_e_erro() {
    // A coluna do item diz MA-1; a aba diz o mesmo (com a grafia "marcenaria_app") e passa.
    let igual = planilha_com(Some(codigos(vec![linha(
        "chapa",
        "MDF-B18",
        "marcenaria_app",
        "MA-1",
    )])));
    let c = lido(&igual, &CatalogoDaEmpresa::default());
    assert_eq!(
        c.material("MDF-B18").unwrap().codigos_externos.len(),
        1,
        "uma entrada só"
    );

    let diferente = planilha_com(Some(codigos(vec![linha(
        "chapa",
        "MDF-B18",
        "Marcenaria App",
        "MA-2",
    )])));
    let e = erro_de_codigos(&diferente);
    assert_eq!(e.coluna, "sistema");
    assert!(e.motivo.contains("deixe um só"), "{}", e.motivo);
}

#[test]
fn exemplo_e_ignorado_com_aviso_pela_coluna_do_item() {
    let bytes = planilha_com(Some(codigos(vec![
        // A primeira coluna é o tipo: o EXEMPLO tem de ser procurado no código do item.
        linha("chapa", "EXEMPLO-MDF", "Leo", "E-1"),
        linha("chapa", "MDF-B18", "Leo", "L-1"),
    ])));
    let r = ler(&bytes, &CatalogoDaEmpresa::default()).expect("o exemplo não é erro");
    assert!(
        r.avisos
            .iter()
            .any(|a| a.contains("linha 2") && a.contains("exemplo")),
        "{:?}",
        r.avisos
    );
    assert_eq!(
        r.catalogo.material("MDF-B18").unwrap().codigos_externos["Leo"],
        "L-1"
    );
}

#[test]
fn coluna_que_sobra_na_aba_de_codigos_avisa() {
    let mut cab = cab_codigos();
    cab.push(t("observação"));
    let mut aba = vec![cab];
    aba.push(vec![
        t("chapa"),
        t("MDF-B18"),
        t("Leo"),
        t("L-1"),
        t("ver com o Zé"),
    ]);
    let bytes = planilha_com(Some(aba));
    let avisos = avisos_de(&bytes, &CatalogoDaEmpresa::default());
    assert!(
        avisos
            .iter()
            .any(|a| a.contains(ABA_CODIGOS) && a.contains("observação")),
        "{avisos:?}"
    );
}

#[test]
fn item_com_erro_na_propria_aba_nao_gera_segundo_erro_de_nao_achou() {
    // A chapa MDF-B18 tem espessura inválida (erro na aba dela); o código dela na aba de códigos
    // não é "não achou": só o erro da chapa aparece.
    let (mut chapas, fitas, ferragens) = abas_base();
    chapas[1][2] = t("abc");
    let aba = codigos(vec![linha("chapa", "MDF-B18", "Leo", "L-1")]);
    let bytes = escrever(&[
        AbaParaEscrever {
            nome: ABA_CHAPAS,
            linhas: &chapas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FITAS,
            linhas: &fitas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FERRAGENS,
            linhas: &ferragens,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_CODIGOS,
            linhas: &aba,
            larguras: &[],
        },
    ]);
    let erros = erros_de(&bytes, &CatalogoDaEmpresa::default());
    assert!(
        erros
            .iter()
            .all(|e| !e.motivo.contains("não está nas abas")),
        "{erros:?}"
    );
    assert!(erros.iter().any(|e| e.aba == ABA_CHAPAS), "{erros:?}");
}

#[test]
fn grafia_do_catalogo_atual_e_mantida_com_aviso() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "chapa", "MDF-B18", "Leo (SP)", "L-1",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    let bytes = planilha_com(Some(codigos(vec![linha(
        "chapa", "MDF-B18", "leo (sp)", "L-2",
    )])));
    let c = lido(&bytes, &atual);
    let mdf = c.material("MDF-B18").unwrap();
    assert_eq!(mdf.codigos_externos["Leo (SP)"], "L-2");
    assert!(!mdf.codigos_externos.contains_key("leo (sp)"));
    let avisos = avisos_de(&bytes, &atual);
    assert!(
        avisos
            .iter()
            .any(|a| a.contains("foi lido como \"Leo (SP)\", o nome que o catálogo já usa")),
        "{avisos:?}"
    );
}

#[test]
fn grafia_trocada_avisa_uma_vez_com_as_linhas() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "chapa", "MDF-B18", "Leo (SP)", "L-1",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    // Três linhas com a mesma grafia trocada: um aviso só, com a contagem.
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "LEO (SP)", "L-2"),
        linha("fita", "FITA-B22", "LEO (SP)", "F-2"),
        linha("ferragem", "DOB-35", "LEO (SP)", "D-2"),
    ])));
    let avisos = avisos_de(&bytes, &atual);
    let trocas: Vec<&String> = avisos
        .iter()
        .filter(|a| a.contains("foi lido como"))
        .collect();
    assert_eq!(trocas.len(), 1, "{avisos:?}");
    assert_eq!(
        trocas[0],
        "o sistema \"LEO (SP)\" foi lido como \"Leo (SP)\", o nome que o catálogo já usa (3 linhas)"
    );
}

#[test]
fn duas_grafias_trocadas_avisam_duas_vezes_na_ordem_da_planilha() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "chapa", "MDF-B18", "Leo (SP)", "L-1",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "leo (sp)", "L-2"),
        linha("fita", "FITA-B22", "LEO (SP)", "F-2"),
        linha("ferragem", "DOB-35", "leo (sp)", "D-2"),
    ])));
    let avisos = avisos_de(&bytes, &atual);
    let trocas: Vec<&String> = avisos
        .iter()
        .filter(|a| a.contains("foi lido como"))
        .collect();
    assert_eq!(trocas.len(), 2, "{avisos:?}");
    assert!(
        trocas[0].starts_with("o sistema \"leo (sp)\"") && trocas[0].ends_with("(2 linhas)"),
        "{}",
        trocas[0]
    );
    assert!(
        trocas[1].starts_with("o sistema \"LEO (SP)\"") && trocas[1].ends_with("(1 linha)"),
        "{}",
        trocas[1]
    );
}

#[test]
fn grafia_trocada_sem_catalogo_diz_que_e_a_da_planilha() {
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "LEO", "L-1"),
        linha("fita", "FITA-B22", "Leo", "F-1"),
    ])));
    let avisos = avisos_de(&bytes, &CatalogoDaEmpresa::default());
    assert!(
        avisos.iter().any(|a| a.contains(
            "o sistema \"Leo\" foi lido como \"LEO\", a primeira grafia dele nesta planilha (1 linha)"
        )),
        "{avisos:?}"
    );
}

/// Uma aba de códigos com `total` linhas de dados para o MDF-B18 (chapa), uma por sistema
/// (`S1`, `S2`...). As linhas em `numeros` (número da linha no Excel) trazem o código como número.
fn aba_com_numeros_nas_linhas(numeros: &[usize], total: usize) -> Vec<Vec<Celula>> {
    let mut aba = vec![cab_codigos()];
    for k in 1..=total {
        let numero = k + 1;
        let valor = if numeros.contains(&numero) {
            n(&format!("{k}00"))
        } else {
            t(&format!("L{k}"))
        };
        aba.push(vec![t("chapa"), t("MDF-B18"), t(&format!("S{k}")), valor]);
    }
    aba
}

#[test]
fn codigos_como_numero_citam_as_linhas_no_singular_e_no_plural() {
    // Uma linha: singular, com a linha citada.
    let um = planilha_com(Some(aba_com_numeros_nas_linhas(&[5], 6)));
    let avisos = avisos_de(&um, &CatalogoDaEmpresa::default());
    assert!(
        avisos.iter().any(|a| a.starts_with(
            "código digitado como número na linha 5: confira, porque o Excel tira os zeros à \
             esquerda e troca por número o que parece data (12/05) ou potência (1E5)"
        )),
        "{avisos:?}"
    );

    // Três linhas: plural, com as três citadas.
    let tres = planilha_com(Some(aba_com_numeros_nas_linhas(&[5, 9, 12], 12)));
    let avisos = avisos_de(&tres, &CatalogoDaEmpresa::default());
    assert!(
        avisos.iter().any(|a| a.starts_with(
            "códigos digitados como número nas linhas 5, 9 e 12: confira, porque o Excel tira os \
             zeros à esquerda"
        )),
        "{avisos:?}"
    );

    // Doze linhas: as dez primeiras e "e mais 2".
    let doze: Vec<usize> = (2..=13).collect();
    let muitas = planilha_com(Some(aba_com_numeros_nas_linhas(&doze, 12)));
    let avisos = avisos_de(&muitas, &CatalogoDaEmpresa::default());
    assert!(
        avisos.iter().any(|a| a.starts_with(
            "códigos digitados como número nas linhas 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 e mais 2: \
             confira"
        )),
        "{avisos:?}"
    );
}

#[test]
fn sem_grafia_no_catalogo_vale_a_da_primeira_linha() {
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "LEO", "L-1"),
        linha("fita", "FITA-B22", "Leo", "F-1"),
    ])));
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    assert_eq!(
        c.material("FITA-B22").unwrap().codigos_externos["LEO"],
        "F-1"
    );
    assert!(
        !c.material("FITA-B22")
            .unwrap()
            .codigos_externos
            .contains_key("Leo")
    );
}

#[test]
fn sistema_sem_aba_mantem_os_codigos_do_atual_com_aviso() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![
            linha("chapa", "MDF-B18", "Leo (SP)", "L-1"),
            linha("ferragem", "DOB-35", "Leo (SP)", "D-7"),
        ]))),
        &CatalogoDaEmpresa::default(),
    );
    // A planilha antiga, sem a aba: os códigos ficam para os itens que continuam.
    let antiga = planilha_com(None);
    let r = ler(&antiga, &atual).unwrap();
    assert_eq!(
        r.catalogo.material("MDF-B18").unwrap().codigos_externos["Leo (SP)"],
        "L-1"
    );
    assert_eq!(
        r.catalogo.item("DOB-35").unwrap().codigos_externos["Leo (SP)"],
        "D-7"
    );
    assert!(
        r.avisos.iter().any(|a| a.contains("não tem a aba")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn sem_aba_e_sem_codigos_no_atual_nao_ha_aviso() {
    let atual = lido(&planilha_com(None), &CatalogoDaEmpresa::default());
    let avisos = avisos_de(&planilha_com(None), &atual);
    assert!(
        avisos.iter().all(|a| !a.contains("não tem a aba")),
        "{avisos:?}"
    );
}

/// As três abas de [`abas_base`] (já alteradas pelo teste), sem a aba de códigos.
fn planilha_sem_aba_de_codigos(chapas: &Linhas, fitas: &Linhas, ferragens: &Linhas) -> Vec<u8> {
    escrever(&[
        AbaParaEscrever {
            nome: ABA_CHAPAS,
            linhas: chapas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FITAS,
            linhas: fitas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FERRAGENS,
            linhas: ferragens,
            larguras: &[],
        },
    ])
}

#[test]
fn aba_ausente_com_medida_mudada_avisa_o_codigo_que_ficou() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "chapa", "MDF-B18", "Leo (SP)", "L-1",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    // A planilha antiga, sem a aba, troca a MDF-B18 de 18 para 15 mm.
    let (mut chapas, fitas, ferragens) = abas_base();
    chapas[1][2] = n("15");
    let bytes = planilha_sem_aba_de_codigos(&chapas, &fitas, &ferragens);
    let r = ler(&bytes, &atual).expect("planilha boa");
    // Continua mantendo o código.
    assert_eq!(
        r.catalogo.material("MDF-B18").unwrap().codigos_externos["Leo (SP)"],
        "L-1"
    );
    assert!(
        r.avisos.iter().any(|a| a
            == "mudou de medida e manteve o código de outros sistemas: MDF-B18. Confira se o \
                código ainda serve"),
        "{:?}",
        r.avisos
    );
}

#[test]
fn aba_ausente_so_com_nome_mudado_nao_avisa_medida() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "chapa", "MDF-B18", "Leo (SP)", "L-1",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    let (mut chapas, fitas, ferragens) = abas_base();
    chapas[1][1] = t("MDF Branco 18 TX");
    let bytes = planilha_sem_aba_de_codigos(&chapas, &fitas, &ferragens);
    let r = ler(&bytes, &atual).expect("planilha boa");
    assert!(
        r.avisos.iter().all(|a| !a.contains("de medida")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn aba_ausente_com_largura_da_fita_mudada_avisa_o_codigo_que_ficou() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "fita", "FITA-B22", "Leo (SP)", "F-1",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    // A planilha antiga, sem a aba, troca a largura da FITA-B22 de 22 para 25 mm.
    let (chapas, mut fitas, ferragens) = abas_base();
    fitas[1][2] = n("25");
    let bytes = planilha_sem_aba_de_codigos(&chapas, &fitas, &ferragens);
    let r = ler(&bytes, &atual).expect("planilha boa");
    assert_eq!(
        r.catalogo.material("FITA-B22").unwrap().codigos_externos["Leo (SP)"],
        "F-1"
    );
    assert!(
        r.avisos.iter().any(|a| a
            == "mudou de medida e manteve o código de outros sistemas: FITA-B22. Confira se o \
                código ainda serve"),
        "{:?}",
        r.avisos
    );
}

#[test]
fn aba_ausente_com_pecas_por_unidade_da_ferragem_mudadas_avisa_o_codigo_que_ficou() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "ferragem", "DOB-35", "Leo (SP)", "D-7",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    // A planilha antiga, sem a aba, passa a pedir 2 peças por unidade na DOB-35 (eram 1).
    let (chapas, fitas, mut ferragens) = abas_base();
    ferragens[1][6] = n("2");
    let bytes = planilha_sem_aba_de_codigos(&chapas, &fitas, &ferragens);
    let r = ler(&bytes, &atual).expect("planilha boa");
    assert_eq!(
        r.catalogo.item("DOB-35").unwrap().codigos_externos["Leo (SP)"],
        "D-7"
    );
    assert!(
        r.avisos.iter().any(|a| a
            == "mudou de medida e manteve o código de outros sistemas: DOB-35. Confira se o \
                código ainda serve"),
        "{:?}",
        r.avisos
    );
}

#[test]
fn aba_ausente_com_a_tabela_editada_no_catalogo_nao_avisa_medida() {
    // A quantidade da dobradiça é editada no catálogo atual (como a tela faz). A planilha sem a
    // aba não traz tabela, então a tabela da planilha é a de fábrica: nada mudou de medida.
    let mut atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "ferragem", "DOB-35", "Leo (SP)", "D-7",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    let mut tabelas = catalogo::tabelas_da_regra(&atual.item("DOB-35").unwrap().regra);
    tabelas[0].linhas[0].valor = "3".into();
    assert_eq!(atual.editar_tabelas("DOB-35", &tabelas), Ok(true));
    let editada = catalogo::tabelas_da_regra(&atual.item("DOB-35").unwrap().regra);
    let revisao = atual.item("DOB-35").unwrap().revisao;

    let (chapas, fitas, ferragens) = abas_base();
    let bytes = planilha_sem_aba_de_codigos(&chapas, &fitas, &ferragens);
    let r = ler(&bytes, &atual).expect("planilha boa");
    assert!(
        !r.avisos.iter().any(|a| a.contains("de medida")),
        "{:?}",
        r.avisos
    );
    let dob = r.catalogo.item("DOB-35").unwrap();
    assert_eq!(dob.codigos_externos["Leo (SP)"], "D-7", "o código fica");
    assert_eq!(
        catalogo::tabelas_da_regra(&dob.regra),
        editada,
        "a tabela lida é a editada"
    );
    assert_eq!(dob.revisao, revisao, "a revisão é a do catálogo atual");
}

#[test]
fn aba_ausente_com_a_tabela_editada_e_outra_medida_mudada_avisa() {
    let mut atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "ferragem", "DOB-35", "Leo (SP)", "D-7",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    let mut tabelas = catalogo::tabelas_da_regra(&atual.item("DOB-35").unwrap().regra);
    tabelas[0].linhas[0].valor = "3".into();
    assert_eq!(atual.editar_tabelas("DOB-35", &tabelas), Ok(true));

    // Além da tabela editada, a planilha muda as peças por unidade (eram 1): essa é a mudança real.
    let (chapas, fitas, mut ferragens) = abas_base();
    ferragens[1][6] = n("2");
    let bytes = planilha_sem_aba_de_codigos(&chapas, &fitas, &ferragens);
    let r = ler(&bytes, &atual).expect("planilha boa");
    let de_medida: Vec<&str> = r
        .avisos
        .iter()
        .map(String::as_str)
        .filter(|a| a.contains("de medida"))
        .collect();
    assert_eq!(
        de_medida,
        [
            "mudou de medida e manteve o código de outros sistemas: DOB-35. Confira se o código ainda serve"
        ]
    );
}

/// A conferência de uma ferragem no catálogo, como a tela a grava.
fn marca(data: &str, por: &str) -> modelo::Conferencia {
    modelo::Conferencia {
        data: data.into(),
        por: por.into(),
    }
}

#[test]
fn aba_ausente_e_ferragem_marcada_no_catalogo_refaz_a_heranca_com_codigo_revisao_e_marca() {
    let mut atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "ferragem", "DOB-35", "Leo (SP)", "D-7",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    // A planilha antiga, sem a aba, lida contra o catálogo que tem o código da DOB-35.
    let (chapas, fitas, ferragens) = abas_base();
    let bytes = planilha_sem_aba_de_codigos(&chapas, &fitas, &ferragens);
    let mut lida = ler(&bytes, &atual).expect("planilha boa");
    let dob = lida.catalogo.item("DOB-35").unwrap();
    assert_eq!(dob.codigos_externos["Leo (SP)"], "D-7");
    assert_eq!(dob.revisao, 1);
    assert_eq!(dob.conferido_em, None);
    // A ferragem é marcada como conferida no catálogo (como a tela faz) e a herança é refeita.
    atual
        .definir_conferencia("DOB-35", Some(marca("2026-12-24", "Ana")))
        .unwrap();
    lida.refazer_heranca(&atual);
    let dob = lida.catalogo.item("DOB-35").unwrap();
    assert_eq!(dob.codigos_externos["Leo (SP)"], "D-7", "o código fica");
    assert_eq!(dob.revisao, 1, "marcar não sobe a revisão");
    assert_eq!(dob.conferido_em, Some(marca("2026-12-24", "Ana")));
    // E é o que ler de novo contra o catálogo marcado daria.
    let direto = ler(&bytes, &atual).expect("planilha boa");
    assert_eq!(lida.catalogo, direto.catalogo);
}

#[test]
fn aba_ausente_com_tabela_editada_depois_da_leitura_refaz_a_heranca_igual_a_ler_de_novo() {
    // A planilha sem a aba é lida primeiro, contra o catálogo que tem o código da DOB-35. Depois a
    // tabela da DOB-35 é editada no catálogo atual (como a tela faz) e a herança é refeita.
    let mut atual = lido(
        &planilha_com(Some(codigos(vec![linha(
            "ferragem", "DOB-35", "Leo (SP)", "D-7",
        )]))),
        &CatalogoDaEmpresa::default(),
    );
    let (chapas, fitas, ferragens) = abas_base();
    let bytes = planilha_sem_aba_de_codigos(&chapas, &fitas, &ferragens);
    let mut lida = ler(&bytes, &atual).expect("planilha boa");
    let mut tabelas = catalogo::tabelas_da_regra(&atual.item("DOB-35").unwrap().regra);
    tabelas[0].linhas[0].valor = "3".into();
    assert_eq!(atual.editar_tabelas("DOB-35", &tabelas), Ok(true));
    let editada = catalogo::tabelas_da_regra(&atual.item("DOB-35").unwrap().regra);
    let revisao = atual.item("DOB-35").unwrap().revisao;
    lida.refazer_heranca(&atual);

    // O resultado é o mesmo que ler a planilha de novo contra o catálogo atual.
    let direto = ler(&bytes, &atual).expect("planilha boa");
    assert_eq!(lida.catalogo, direto.catalogo);
    let dob = lida.catalogo.item("DOB-35").unwrap();
    assert_eq!(dob.codigos_externos["Leo (SP)"], "D-7", "o código fica");
    assert_eq!(
        catalogo::tabelas_da_regra(&dob.regra),
        editada,
        "a tabela é a editada"
    );
    assert_eq!(dob.revisao, revisao, "a revisão é a do catálogo atual");
}

#[test]
fn codigos_saem_na_ordem_dos_sistemas_pela_chave() {
    // "acme" vem antes de "Zeta" pela chave (pelos bytes, "Zeta" viria antes).
    let c = lido(
        &planilha_com(Some(codigos(vec![
            linha("chapa", "MDF-B18", "Zeta", "Z-1"),
            linha("chapa", "MDF-B18", "acme", "A-1"),
        ]))),
        &CatalogoDaEmpresa::default(),
    );
    let (exportada, _) = exportar(&c, None);
    let pasta = catalogo::xlsx::ler(&exportada, &Default::default()).unwrap();
    let aba = pasta.aba(ABA_CODIGOS).expect("a aba sai sempre");
    let sistemas: Vec<&str> = aba
        .linhas
        .iter()
        .skip(1)
        .filter(|l| l[1].valor == "MDF-B18")
        .map(|l| l[2].valor.as_str())
        .collect();
    assert_eq!(sistemas, vec!["acme", "Zeta"]);
}

#[test]
fn aba_so_com_cabecalho_apaga_os_codigos() {
    let atual = lido(
        &planilha_com(Some(codigos(vec![linha("chapa", "MDF-B18", "Leo", "L-1")]))),
        &CatalogoDaEmpresa::default(),
    );
    let vazia = planilha_com(Some(codigos(vec![])));
    let c = lido(&vazia, &atual);
    assert!(
        !c.material("MDF-B18")
            .unwrap()
            .codigos_externos
            .contains_key("Leo")
    );
    assert_eq!(
        c.material("MDF-B18").unwrap().codigos_externos[SISTEMA_MARCENARIA_APP],
        "MA-1",
        "o Marcenaria App segue na coluna dele"
    );
}

#[test]
fn aba_toda_em_branco_e_coluna_ausente() {
    let bytes = planilha_com(Some(vec![vec![], vec![]]));
    match ler(&bytes, &CatalogoDaEmpresa::default()) {
        Err(ErroPlanilha::ColunaAusente { aba, coluna }) => {
            assert_eq!(aba, ABA_CODIGOS);
            assert_eq!(coluna, "código do item");
        }
        outro => panic!("esperava coluna ausente, veio {outro:?}"),
    }
}

#[test]
fn falta_a_coluna_sistema_e_coluna_ausente() {
    let aba = vec![
        vec![t("tipo"), t("código do item"), t("código no sistema")],
        vec![t("chapa"), t("MDF-B18"), t("L-1")],
    ];
    let bytes = planilha_com(Some(aba));
    match ler(&bytes, &CatalogoDaEmpresa::default()) {
        Err(ErroPlanilha::ColunaAusente { aba, coluna }) => {
            assert_eq!(aba, ABA_CODIGOS);
            assert_eq!(coluna, "sistema");
        }
        outro => panic!("esperava coluna ausente, veio {outro:?}"),
    }
}

#[test]
fn exportar_e_reler_da_o_mesmo_catalogo_com_zero_a_esquerda() {
    let bytes = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "Leo (SP)", "0012"),
        linha("chapa", "MDF-B18", "Leo (Campinas)", "C-9"),
        linha("ferragem", "DOB-35", "Central Sul", "007"),
    ])));
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    let (exportada, _) = exportar(&c, None);
    // O zero à esquerda sai como texto na aba.
    let pasta = catalogo::xlsx::ler(&exportada, &Default::default()).unwrap();
    let aba = pasta.aba(ABA_CODIGOS).expect("a aba sai sempre");
    assert!(
        aba.linhas
            .iter()
            .any(|l| l.iter().any(|c| c.valor == "0012" && c.e_texto)),
        "zero à esquerda como texto"
    );
    let de_volta = lido(&exportada, &c);
    assert_eq!(de_volta, c);
}

#[test]
fn exportar_sem_codigos_escreve_a_aba_so_com_cabecalho() {
    let c = lido(&planilha_com(None), &CatalogoDaEmpresa::default());
    let (exportada, _) = exportar(&c, None);
    let pasta = catalogo::xlsx::ler(&exportada, &Default::default()).unwrap();
    let aba = pasta.aba(ABA_CODIGOS).expect("a aba sai sempre");
    assert_eq!(aba.linhas.len(), 1, "só o cabeçalho");
}

#[test]
fn codigo_novo_nao_sobe_a_revisao_mas_entra_na_previa_e_a_conferencia_fica() {
    let mut atual = lido(&planilha_com(None), &CatalogoDaEmpresa::default());
    for i in &mut atual.itens {
        i.conferido_em = Some(modelo::Conferencia {
            data: "2026-12-05".into(),
            por: "Felipe".into(),
        });
    }
    let novo = planilha_com(Some(codigos(vec![
        linha("chapa", "MDF-B18", "Leo (SP)", "L-1"),
        linha("ferragem", "DOB-35", "Leo (SP)", "D-7"),
    ])));
    let depois = lido(&novo, &atual);
    assert_eq!(depois.material("MDF-B18").unwrap().revisao, 1);
    let dob = depois.item("DOB-35").unwrap();
    assert_eq!(dob.revisao, 1, "código não sobe a revisão da ferragem");
    assert!(dob.conferido_em.is_some(), "a conferência fica");
    assert_eq!(
        dob.codigos_externos["Leo (SP)"], "D-7",
        "o catálogo leva o código novo"
    );

    let previa = Previa::entre(&atual, &depois);
    let mdf = previa
        .alterados
        .iter()
        .find(|l| l.codigo == "MDF-B18")
        .expect("a prévia mostra a mudança de código");
    assert_eq!(mdf.revisao, 1);
    assert!(
        mdf.mudancas
            .iter()
            .any(|m| m.starts_with("codigos_externos.Leo (SP): (vazio) → L-1")),
        "{:?}",
        mdf.mudancas
    );
    assert!(
        previa
            .alterados
            .iter()
            .any(|l| l.tipo == TipoDeItem::Ferragem)
    );
}

#[test]
fn codigo_e_outro_campo_sobem_a_revisao() {
    let atual = lido(&planilha_com(None), &CatalogoDaEmpresa::default());
    let (mut chapas, fitas, ferragens) = abas_base();
    chapas[1][1] = t("MDF Branco 18 TX");
    let aba = codigos(vec![linha("chapa", "MDF-B18", "Leo (SP)", "L-1")]);
    let bytes = escrever(&[
        AbaParaEscrever {
            nome: ABA_CHAPAS,
            linhas: &chapas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FITAS,
            linhas: &fitas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FERRAGENS,
            linhas: &ferragens,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_CODIGOS,
            linhas: &aba,
            larguras: &[],
        },
    ]);
    let depois = lido(&bytes, &atual);
    assert_eq!(depois.material("MDF-B18").unwrap().revisao, 2);
}

#[test]
fn sistemas_em_ordem_e_sem_repetir() {
    let c = lido(
        &planilha_com(Some(codigos(vec![
            linha("chapa", "MDF-B18", "Zeta", "Z-1"),
            linha("chapa", "MDF-B18", "Árvore", "A-2"),
            linha("ferragem", "DOB-35", "acme", "A-1"),
            linha("ferragem", "DOB-35", "Zeta", "Z-2"),
        ]))),
        &CatalogoDaEmpresa::default(),
    );
    // Pela chave (sem acento, minúscula): acme, arvore, marcenaria_app, zeta. Pelos bytes, Zeta
    // viria antes de acme e Árvore por último, então o teste separa as duas ordens.
    assert_eq!(
        c.sistemas(),
        vec![
            "acme".to_owned(),
            "Árvore".to_owned(),
            SISTEMA_MARCENARIA_APP.to_owned(),
            "Zeta".to_owned(),
        ]
    );
    assert!(CatalogoDaEmpresa::default().sistemas().is_empty());
}
