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
            .any(|a| a.contains("perdem os zeros à esquerda")),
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
            .any(|a| a.contains("trocado por \"Leo (SP)\"")),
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
fn so_o_codigo_nao_sobe_a_revisao_nem_a_conferencia_fica() {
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
            linha("chapa", "MDF-B18", "Leo (SP)", "L-1"),
            linha("chapa", "MDF-B18", "Leo (Campinas)", "C-9"),
            linha("ferragem", "DOB-35", "Acme", "A-1"),
        ]))),
        &CatalogoDaEmpresa::default(),
    );
    assert_eq!(
        c.sistemas(),
        vec![
            "Acme".to_owned(),
            "Leo (Campinas)".to_owned(),
            "Leo (SP)".to_owned(),
            SISTEMA_MARCENARIA_APP.to_owned(),
        ]
    );
    assert!(CatalogoDaEmpresa::default().sistemas().is_empty());
}
