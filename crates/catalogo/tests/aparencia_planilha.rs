//! A coluna opcional "Aparência" da planilha: o id de um item do acervo nas abas Chapas e Fitas. A
//! cópia leva a origem (id, revisão, licença), o tamanho e os valores do manifesto; as imagens só
//! entram no projeto ao copiar o material (no editor). Sem a coluna, a planilha lê como antes.

use acervo::Manifesto;
use catalogo::planilha::{ABA_CHAPAS, ABA_FERRAGENS, ABA_FITAS};
use catalogo::xlsx::{AbaParaEscrever, Celula, escrever};
use catalogo::{CatalogoDaEmpresa, exportar, planilha};
use modelo::{AparenciaMaterial, Material, OrigemAcervo, TipoMaterial};

fn t(s: &str) -> Celula {
    Celula::texto(s)
}
fn n(s: &str) -> Celula {
    Celula::numero(s)
}
fn vazio() -> Celula {
    Celula::default()
}

/// O manifesto de teste: uma madeira (revisão 2, com tamanho e valores) e um céu (não é material).
fn manifesto() -> Manifesto {
    let sha = "0".repeat(64);
    let json = format!(
        r#"{{
  "formato": 1,
  "versao": "acervo-v1",
  "itens": [
    {{
      "id": "ambientcg/Wood049", "revisao": 2, "nome": "Carvalho", "categoria": "madeira",
      "fonte": "ambientCG", "url": "https://ambientcg.com/view?id=Wood049", "autor": "ambientCG",
      "licenca": "CC0-1.0", "obtido_em": "2026-12-05",
      "arquivos": [{{"caminho": "materiais/Wood049_cor.png", "papel": "cor", "sha256": "{sha}", "bytes": 1}}],
      "tamanho_mm": [2750.0, 1850.0], "valores": {{"rugosidade": 0.4, "metal": 0.0}},
      "alterado": "sem alteração"
    }},
    {{
      "id": "polyhaven/quarry_01", "revisao": 1, "nome": "Pedreira", "categoria": "ceu",
      "fonte": "Poly Haven", "url": "https://polyhaven.com/a/quarry_01", "autor": "Poly Haven",
      "licenca": "CC0-1.0", "obtido_em": "2026-12-05",
      "arquivos": [{{"caminho": "ceus/quarry_01.hdr", "papel": "ceu", "sha256": "{sha}", "bytes": 1}}],
      "alterado": "sem alteração"
    }}
  ]
}}"#
    );
    acervo::ler_manifesto(json.as_bytes()).expect("o manifesto de teste é válido")
}

fn cab_chapas(com_aparencia: bool) -> Vec<Celula> {
    let mut v: Vec<Celula> = [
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
    .collect();
    if com_aparencia {
        v.push(t("Aparência"));
    }
    v
}

fn cab_fitas(com_aparencia: bool) -> Vec<Celula> {
    let mut v: Vec<Celula> = [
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
    .collect();
    if com_aparencia {
        v.push(t("Aparência"));
    }
    v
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

/// Planilha com as três abas (ferragens só com o cabeçalho).
fn planilha(chapas: Vec<Vec<Celula>>, fitas: Vec<Vec<Celula>>) -> Vec<u8> {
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
            linhas: &[cab_ferragens()],
            larguras: &[],
        },
    ])
}

/// Linha de chapa: código, nome, medidas e a aparência (ou célula vazia) na última coluna.
fn linha_chapa(codigo: &str, aparencia: Option<&str>) -> Vec<Celula> {
    vec![
        t(codigo),
        t("Carvalho de teste"),
        n("18"),
        n("2750"),
        n("1850"),
        t("sim"),
        vazio(),
        vazio(),
        vazio(),
        aparencia.map(t).unwrap_or_default(),
    ]
}

fn linha_fita(codigo: &str, combina: &str, aparencia: Option<&str>) -> Vec<Celula> {
    vec![
        t(codigo),
        t("Fita de teste"),
        n("22"),
        n("0.45"),
        vazio(),
        t(combina),
        vazio(),
        aparencia.map(t).unwrap_or_default(),
    ]
}

fn ler(bytes: &[u8], acervo: Option<&Manifesto>) -> Result<CatalogoDaEmpresa, String> {
    planilha::ler(bytes, &CatalogoDaEmpresa::default(), acervo)
        .map(|r| r.catalogo)
        .map_err(|e| e.to_string())
}

fn material<'a>(c: &'a CatalogoDaEmpresa, codigo: &str) -> &'a Material {
    c.material(codigo).expect("o material")
}

#[test]
fn coluna_com_codigos_validos_da_a_aparencia_certa() {
    let bytes = planilha(
        vec![
            cab_chapas(true),
            linha_chapa("CARV", Some("ambientcg/Wood049")),
        ],
        vec![cab_fitas(true), linha_fita("FITA-C", "CARV", None)],
    );
    let c = ler(&bytes, Some(&manifesto())).expect("planilha boa");
    let chapa = material(&c, "CARV");
    // A cópia leva a origem (id, revisão e licença do manifesto), tamanho e valores; a textura não.
    assert_eq!(
        chapa.aparencia,
        Some(AparenciaMaterial {
            acervo: Some(OrigemAcervo {
                id: "ambientcg/Wood049".into(),
                revisao: 2,
                licenca: "CC0-1.0".into(),
            }),
            tamanho_mm: Some([2750.0, 1850.0]),
            rugosidade: Some(0.4),
            metalico: Some(0.0),
            ..AparenciaMaterial::default()
        })
    );
    assert_eq!(chapa.textura, None);
    assert!(matches!(chapa.tipo, TipoMaterial::Chapa { .. }));
}

#[test]
fn fita_sem_aparencia_propria_herda_a_da_chapa_com_que_combina() {
    let bytes = planilha(
        vec![
            cab_chapas(true),
            linha_chapa("CARV", Some("ambientcg/Wood049")),
        ],
        vec![cab_fitas(true), linha_fita("FITA-C", "CARV", None)],
    );
    let c = ler(&bytes, Some(&manifesto())).unwrap();
    assert_eq!(
        material(&c, "FITA-C").aparencia,
        material(&c, "CARV").aparencia
    );
    assert!(material(&c, "FITA-C").aparencia.is_some());
}

#[test]
fn codigo_inexistente_em_uma_linha_recusa_a_planilha_inteira() {
    let bytes = planilha(
        vec![
            cab_chapas(true),
            linha_chapa("CARV", Some("ambientcg/Wood049")),
            linha_chapa("OUTRA", Some("ambientcg/NaoExiste")),
        ],
        vec![cab_fitas(true)],
    );
    let erro = ler(&bytes, Some(&manifesto())).unwrap_err();
    assert!(
        erro.contains("Aba Chapas, linha 3") || erro.contains("Chapas"),
        "{erro}"
    );
    assert!(erro.contains("não existe no acervo instalado"), "{erro}");
    assert!(erro.contains("ambientcg/NaoExiste"), "{erro}");
}

#[test]
fn coluna_preenchida_sem_acervo_instalado_recusa_a_planilha() {
    let bytes = planilha(
        vec![
            cab_chapas(true),
            linha_chapa("CARV", Some("ambientcg/Wood049")),
        ],
        vec![cab_fitas(true)],
    );
    let erro = ler(&bytes, None).unwrap_err();
    assert!(erro.contains("o acervo não está instalado"), "{erro}");
}

#[test]
fn aparencia_que_nao_e_de_material_e_recusada() {
    let bytes = planilha(
        vec![
            cab_chapas(true),
            linha_chapa("CARV", Some("polyhaven/quarry_01")),
        ],
        vec![cab_fitas(true)],
    );
    let erro = ler(&bytes, Some(&manifesto())).unwrap_err();
    assert!(erro.contains("não é de material"), "{erro}");
}

#[test]
fn exportar_e_reler_da_o_mesmo_catalogo() {
    let bytes = planilha(
        vec![
            cab_chapas(true),
            linha_chapa("CARV", Some("ambientcg/Wood049")),
        ],
        vec![cab_fitas(true), linha_fita("FITA-C", "CARV", None)],
    );
    let antes = ler(&bytes, Some(&manifesto())).unwrap();
    let (exportada, avisos) = exportar(&antes, None);
    // A origem no acervo não gera aviso de "aparência que a planilha não carrega".
    assert!(
        !avisos.iter().any(|a| a.contains("aparência do render")),
        "{avisos:?}"
    );
    let depois = ler(&exportada, Some(&manifesto())).unwrap();
    assert_eq!(depois, antes);
}

#[test]
fn planilha_sem_a_coluna_le_igual_com_ou_sem_acervo() {
    let bytes = planilha(
        vec![cab_chapas(false), linha_chapa_sem_coluna("CARV")],
        vec![cab_fitas(false), linha_fita_sem_coluna("FITA-C", "CARV")],
    );
    let sem_acervo = ler(&bytes, None).expect("planilha antiga lê sem acervo");
    let com_acervo = ler(&bytes, Some(&manifesto())).expect("e com acervo");
    assert_eq!(sem_acervo, com_acervo);
    assert_eq!(material(&sem_acervo, "CARV").aparencia, None);
    assert_eq!(material(&sem_acervo, "FITA-C").aparencia, None);
}

fn linha_chapa_sem_coluna(codigo: &str) -> Vec<Celula> {
    linha_chapa(codigo, None)[..9].to_vec()
}

fn linha_fita_sem_coluna(codigo: &str, combina: &str) -> Vec<Celula> {
    linha_fita(codigo, combina, None)[..7].to_vec()
}

/// Planilha antiga com texto livre na coluna "Aparência": a recusa diz o que a coluna é agora, e que
/// pode ser apagada ou renomeada.
#[test]
fn coluna_aparencia_com_texto_livre_diz_o_que_a_coluna_e_agora() {
    let bytes = planilha(
        vec![
            cab_chapas(true),
            linha_chapa("CARV", Some("Carvalho claro")),
        ],
        vec![cab_fitas(false), linha_fita_sem_coluna("FITA-C", "CARV")],
    );
    let erro = ler(&bytes, Some(&manifesto())).unwrap_err();
    assert!(
        erro.contains("agora recebe o código de um item do acervo"),
        "{erro}"
    );
    assert!(erro.contains("apague ou renomeie a coluna"), "{erro}");
    let sem_acervo = ler(&bytes, None).unwrap_err();
    assert!(
        sem_acervo.contains("apague ou renomeie a coluna"),
        "{sem_acervo}"
    );
}

/// Um material do acervo com tamanho ou valor ajustado (diferente do manifesto) avisa na exportação:
/// a planilha não leva o ajuste. Sem o ajuste, não avisa.
#[test]
fn exportar_avisa_ajuste_de_material_do_acervo_que_a_planilha_nao_leva() {
    let bytes = planilha(
        vec![
            cab_chapas(true),
            linha_chapa("CARV", Some("ambientcg/Wood049")),
        ],
        vec![cab_fitas(false), linha_fita_sem_coluna("FITA-C", "CARV")],
    );
    let mut ajustado = ler(&bytes, Some(&manifesto())).unwrap();
    ajustado
        .materiais
        .iter_mut()
        .find(|m| m.codigo == "CARV")
        .unwrap()
        .aparencia
        .as_mut()
        .unwrap()
        .rugosidade = Some(0.9);
    let (_, avisos) = exportar(&ajustado, Some(&manifesto()));
    assert!(
        avisos
            .iter()
            .any(|a| a.contains("\"CARV\"") && a.contains("diferentes dos do acervo")),
        "{avisos:?}"
    );
    let limpo = ler(&bytes, Some(&manifesto())).unwrap();
    let (_, avisos) = exportar(&limpo, Some(&manifesto()));
    assert!(
        !avisos
            .iter()
            .any(|a| a.contains("diferentes dos do acervo")),
        "{avisos:?}"
    );
}
