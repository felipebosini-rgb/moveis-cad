//! Planilha hostil: arquivo cortado, byte trocado e digitação errada nunca derrubam o programa
//! nem entram com medida trocada em silêncio.

use catalogo::planilha::{ABA_CHAPAS, ABA_FERRAGENS, ABA_FITAS};
use catalogo::xlsx::{AbaParaEscrever, Celula, escrever};
use catalogo::{CatalogoDaEmpresa, ErroPlanilha, planilha};
use modelo::{Medida, TipoMaterial};

fn t(s: &str) -> Celula {
    Celula::texto(s)
}
fn n(s: &str) -> Celula {
    Celula::numero(s)
}
fn vazio() -> Celula {
    Celula::default()
}

type Linhas = Vec<Vec<Celula>>;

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

fn planilha_de(chapas: Linhas, fitas: Linhas, ferragens: Linhas) -> Vec<u8> {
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
    ])
}

/// Uma planilha boa, com os três tipos.
fn boa() -> Vec<u8> {
    planilha_de(
        vec![
            cab_chapas(),
            vec![
                t("MDF-B18"),
                t("MDF Branco 18"),
                n("18"),
                n("2750"),
                n("1850"),
                t("não"),
                n("10"),
                t("#ECE8E0"),
                t("MA-1"),
            ],
            vec![
                t("MDF-M18"),
                t("MDF Madeirado 18"),
                n("18"),
                n("2750"),
                n("1850"),
                t("sim"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
        vec![
            cab_fitas(),
            vec![
                t("FITA-B22"),
                t("Fita branca 22"),
                n("22"),
                n("0.45"),
                t("#FFFFFF"),
                t("MDF-B18"),
                t("MA-2"),
            ],
        ],
        vec![
            cab_ferragens(),
            vec![
                t("DOB-35"),
                t("Dobradiça 35"),
                t("dobradiça"),
                t("un"),
                t("dobradica_caneco"),
                t("diametro_caneco=35; distancia_caneco_borda=22,5"),
                vazio(),
                t("MA-3"),
            ],
            vec![
                t("COR-45"),
                t("Corrediça 45 (par)"),
                t("corrediça"),
                t("par"),
                t("corredica_telescopica"),
                vazio(),
                n("2"),
                vazio(),
            ],
        ],
    )
}

/// Uma planilha com uma chapa só, na linha 2 da aba Chapas, com o `nome` e a `espessura` dados;
/// as demais colunas valem.
fn chapa_com(nome: Celula, espessura: Celula) -> Vec<u8> {
    planilha_de(
        vec![
            cab_chapas(),
            vec![
                t("MDF-B18"),
                nome,
                espessura,
                n("2750"),
                n("1850"),
                t("não"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
        vec![cab_fitas()],
        vec![cab_ferragens()],
    )
}

/// Todas as recusas da planilha lida, ou um `panic` se ela não foi recusada por linha.
fn erros_de(bytes: &[u8]) -> Vec<planilha::ErroDeLinha> {
    match planilha::ler(bytes, &CatalogoDaEmpresa::default(), None) {
        Err(ErroPlanilha::Linhas { erros, .. }) => erros,
        Ok(r) => panic!(
            "esperava recusa por linha, veio catálogo: {:?}",
            r.catalogo.material("MDF-B18")
        ),
        outro => panic!("esperava recusa por linha, veio {outro:?}"),
    }
}

#[test]
fn planilha_cortada_em_qualquer_ponto_da_erro_sem_panico() {
    let bytes = boa();
    let passo = (bytes.len() / 400).max(1);
    // Os cortes de passo em passo, mais o corte de 1 byte no fim (sem o último byte): o passo pode
    // pular esse ponto, e é o corte mais fácil de passar despercebido.
    let cortes = (0..bytes.len())
        .step_by(passo)
        .chain(std::iter::once(bytes.len() - 1));
    for tamanho in cortes {
        let r = planilha::ler(&bytes[..tamanho], &CatalogoDaEmpresa::default(), None);
        assert!(
            r.is_err(),
            "planilha cortada em {tamanho} de {} bytes foi aceita",
            bytes.len()
        );
    }
}

#[test]
fn byte_trocado_nao_derruba() {
    let bytes = boa();
    let bom = planilha::ler(&bytes, &CatalogoDaEmpresa::default(), None)
        .expect("a planilha boa entra")
        .catalogo
        .para_json();
    let passo = (bytes.len() / 600).max(1);
    let mut conferidos = 0;
    for posicao in (0..bytes.len()).step_by(passo) {
        let mut trocada = bytes.clone();
        trocada[posicao] ^= 0xFF;
        conferidos += 1;
        // Ok ou Err valem; pânico não. Um Ok tem de dar o mesmo catálogo da planilha boa.
        if let Ok(r) = planilha::ler(&trocada, &CatalogoDaEmpresa::default(), None) {
            assert_eq!(
                r.catalogo.para_json(),
                bom,
                "byte {posicao} trocado foi aceito com catálogo diferente da planilha boa"
            );
        }
    }
    assert!(conferidos >= 500, "poucos deslocamentos: {conferidos}");
}

#[test]
fn medida_impossivel_e_recusada() {
    let valores = [
        "0",
        "-18",
        "1e30",
        "NaN",
        "inf",
        "99999999999",
        "dezoito",
        "18 mm x",
        "😀",
        "",
    ];
    for valor in valores {
        for celula in [t(valor), n(valor)] {
            let erros = erros_de(&chapa_com(t("MDF Branco 18"), celula.clone()));
            assert!(
                erros
                    .iter()
                    .any(|e| e.aba == ABA_CHAPAS && e.linha == 2 && e.coluna.contains("espessura")),
                "espessura {valor:?} ({celula:?}) não deu erro na linha 2 da aba Chapas: {erros:#?}"
            );
        }
    }
}

#[test]
fn virgula_e_ponto_dao_a_mesma_medida() {
    for celula in [t("18,5"), n("18.5")] {
        let r = planilha::ler(
            &chapa_com(t("MDF Branco 18"), celula.clone()),
            &CatalogoDaEmpresa::default(),
            None,
        )
        .expect("18,5 e 18.5 entram");
        let material = r.catalogo.material("MDF-B18").expect("a chapa entra");
        match &material.tipo {
            TipoMaterial::Chapa { espessura, .. } => {
                assert_eq!(*espessura, Medida::de_um(18_500), "{celula:?}");
            }
            outro => panic!("{outro:?}"),
        }
    }
    // Texto "1.850" é ambíguo (1,85 ou 1850): recusa, não vira medida em silêncio.
    let erros = erros_de(&chapa_com(t("MDF Branco 18"), t("1.850")));
    assert!(
        erros.iter().any(|e| e.linha == 2
            && e.coluna.contains("espessura")
            && e.motivo.contains("ambíguo")),
        "{erros:#?}"
    );
}

#[test]
fn nome_com_acento_emoji_e_texto_longo() {
    let nome = "Freijó 😀 ção";
    let r = planilha::ler(
        &chapa_com(t(nome), n("18")),
        &CatalogoDaEmpresa::default(),
        None,
    )
    .expect("o nome com acento e emoji entra");
    assert_eq!(r.catalogo.material("MDF-B18").unwrap().nome, nome);

    // Nome de 100 mil letras: sem pânico. O que acontece fica registrado no relatório.
    let longo = "x".repeat(100_000);
    let r = planilha::ler(
        &chapa_com(t(&longo), n("18")),
        &CatalogoDaEmpresa::default(),
        None,
    );
    match r {
        Err(ErroPlanilha::Arquivo(_)) => {}
        Err(outro) => panic!("nome longo deu erro inesperado: {outro:?}"),
        Ok(r) => assert_eq!(r.catalogo.material("MDF-B18").unwrap().nome.len(), 100_000),
    }
}
