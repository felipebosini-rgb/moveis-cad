//! Etiquetas em PDF: estrutura, conteúdo e travas. Ouro em `tests/dados/etiquetas.pdf`
//! (regravado junto com os outros por `REGRAVAR_OURO=1 cargo test -p fabricacao --test ouro`).

mod comum;

use std::collections::BTreeSet;

use comum::leitor_pdf::{Lido, ler};
use fabricacao::para_testes::{etiquetas_pdf, tentar_etiquetas_pdf};
use fabricacao::perfil::FormatoEtiqueta;
use fabricacao::{
    BordaInclinada, FitaDaBorda, FitasDaPeca, PecaFabricacao, Perfil, exportar, pecas_do_projeto,
    perfis_de_fabrica,
};
use modelo::{Face, Id, Material, Medida, OrigemUsinagem, Ponto2, Usinagem, Uuid, Veio};

const DATA: &str = "2026-12-04";

fn mm(v: f64) -> Medida {
    comum::mm(v)
}

fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

fn perfil() -> Perfil {
    perfis_de_fabrica().remove(0)
}

fn fita() -> Option<FitaDaBorda> {
    Some(FitaDaBorda {
        material: id::<Material>(9),
        espessura: mm(1.0),
        largura: mm(22.0),
        descontada: mm(1.0),
    })
}

fn furo(face: Face, x: f64, y: f64) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(x),
        y: mm(y),
        diametro: mm(8.0),
        profundidade: mm(12.0),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

fn peca(numero: &str, nome: &str) -> PecaFabricacao {
    PecaFabricacao {
        numero: numero.to_owned(),
        chapa: id(1),
        movel: id(2),
        ambiente: id(3),
        codigo_ambiente: 1,
        numero_movel: 1,
        numero_na_peca: 1,
        nome_ambiente: "Cozinha".into(),
        nome_movel: "Balcão".into(),
        nome: nome.into(),
        nome_do_usuario: false,
        chave: None,
        material: id(4),
        espessura: mm(18.0),
        comprimento_final: mm(764.0),
        largura_final: mm(562.0),
        comprimento_corte: mm(762.0),
        largura_corte: mm(560.0),
        fitas: FitasDaPeca::default(),
        bordas_inclinadas: vec![],
        so_tem_chanfro: true,
        veio: Veio::Indiferente,
        usinagens: vec![],
    }
}

fn gerar(perfil: &Perfil, pecas: &[PecaFabricacao], liberada: bool) -> Vec<u8> {
    etiquetas_pdf(
        perfil,
        "Casa Silva",
        pecas,
        &|_| "MDF 18 Branco".to_owned(),
        liberada,
    )
}

fn lido(bytes: &[u8]) -> Lido {
    ler(bytes)
}

fn contem(h: &[u8], agulha: &[u8]) -> bool {
    h.windows(agulha.len()).any(|w| w == agulha)
}

fn conta(h: &[u8], agulha: &[u8]) -> usize {
    h.windows(agulha.len()).filter(|w| *w == agulha).count()
}

fn tudo(l: &Lido) -> Vec<u8> {
    l.conteudos.concat()
}

fn varias(n: usize) -> Vec<PecaFabricacao> {
    (0..n)
        .map(|i| peca(&format!("A-01-{:02}", i + 1), "Base"))
        .collect()
}

#[test]
fn uma_etiqueta_por_peca_fisica_e_paginas_pelo_teto() {
    let p = perfil();
    assert_eq!(p.etiquetas.formato.por_pagina(), 24);
    for (n, paginas) in [(1, 1), (24, 1), (25, 2), (48, 2), (49, 3), (50, 3)] {
        let pdf = gerar(&p, &varias(n), false);
        let l = lido(&pdf);
        assert_eq!(l.paginas, paginas, "{n} etiquetas");
        assert_eq!(conta(&tudo(&l), b"Corte: "), n, "{n} etiquetas");
    }
    // Sem peça: uma página em branco (PDF sem página não abre em todo leitor).
    assert_eq!(lido(&gerar(&p, &[], false)).paginas, 1);
}

#[test]
fn grupo_de_duas_pecas_iguais_da_duas_etiquetas_cada_uma_com_seu_numero() {
    let a = peca("A-01-04", "Lateral");
    let b = peca("A-01-05", "Lateral");
    let l = lido(&gerar(&perfil(), &[a, b], false));
    let c = tudo(&l);
    assert_eq!(conta(&c, b"(Lateral) Tj"), 2);
    assert_eq!(conta(&c, b"(A-01-04) Tj"), 1);
    assert_eq!(conta(&c, b"(A-01-05) Tj"), 1);
}

#[test]
fn exportacao_do_exemplo_tem_uma_etiqueta_por_peca() {
    let e = comum::exemplo();
    let p = perfil();
    let n = pecas_do_projeto(&e.projeto, &p).len();
    let x = exportar(&e.projeto, &p, DATA, &BTreeSet::new()).expect("exportar");
    assert!(x.geradas.etiquetas && x.geradas.furacao_na_etiqueta);
    let l = lido(&x.arquivos["etiquetas.pdf"]);
    assert_eq!(l.paginas, n.div_ceil(24).max(1));
    assert_eq!(conta(&tudo(&l), b"Corte: "), n);
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("utf-8");
    assert!(
        resumo.contains(&format!("Etiquetas: {n} em 1 página(s)")),
        "{resumo}"
    );
    assert!(resumo.contains("etiquetas.pdf"), "{resumo}");
    assert!(!resumo.contains("sem furos"), "{resumo}");
    // Perfil sem etiquetas: nada de PDF.
    let mut sem = p.clone();
    sem.identificacao.saidas.etiquetas = false;
    let y = exportar(&e.projeto, &sem, DATA, &BTreeSet::new()).expect("exportar");
    assert!(!y.arquivos.contains_key("etiquetas.pdf") && !y.geradas.etiquetas);
}

#[test]
fn acentos_saem_em_winansi() {
    let mut p = peca("A-01-01", "Cômoda");
    p.nome_movel = "Ação à ç".into();
    let c = tudo(&lido(&gerar(&perfil(), &[p], false)));
    assert!(contem(&c, b"(C\xF4moda) Tj"));
    assert!(contem(&c, b"A\xE7\xE3o \xE0 \xE7"));
    assert!(!contem(&c, "ô".as_bytes()), "nada de UTF-8 cru");
}

#[test]
fn texto_longo_e_cortado_com_reticencias() {
    let p = peca("A-01-01", &"Prateleira muito comprida ".repeat(6));
    let c = tudo(&lido(&gerar(&perfil(), &[p], false)));
    assert!(contem(&c, b"\x85) Tj"), "reticências (0x85 no WinAnsi)");
}

#[test]
fn furos_so_com_a_furacao_liberada() {
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![
        furo(Face::Principal, 50.0, 50.0),
        furo(Face::Verso, 100.0, 100.0),
        furo(Face::C1, 200.0, 9.0),
    ];
    let com = tudo(&lido(&gerar(&perfil(), std::slice::from_ref(&p), true)));
    let sem = tudo(&lido(&gerar(&perfil(), std::slice::from_ref(&p), false)));
    // Cada círculo são 4 curvas de Bézier; o risco da borda é uma linha a mais.
    assert_eq!(conta(&com, b" c "), 8, "{}", String::from_utf8_lossy(&com));
    assert_eq!(conta(&sem, b" c "), 0);
    let aviso = b"fura\xE7\xE3o n\xE3o liberada";
    assert!(!contem(&com, aviso));
    assert!(contem(&sem, aviso));
    // Peça sem furo não leva o aviso.
    let sem_furo = tudo(&lido(&gerar(&perfil(), &[peca("A-01-02", "Base")], false)));
    assert!(!contem(&sem_furo, aviso));
}

#[test]
fn furos_podem_ser_desligados_no_perfil() {
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![furo(Face::Principal, 50.0, 50.0)];
    let mut perfil = perfil();
    perfil.etiquetas.campos.furos = false;
    let c = tudo(&lido(&gerar(&perfil, &[p], true)));
    assert_eq!(conta(&c, b" c "), 0);
    assert!(!contem(&c, b"liberada"));
}

#[test]
fn furacao_bloqueada_pela_trava_sai_sem_furos_e_com_aviso() {
    let mut e = comum::exemplo();
    // Mesma montagem do teste de FB009: Minifix sem conferência.
    let minifix = e
        .projeto
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.nome == "Minifix")
        .map(|(id, _)| id)
        .expect("item");
    let ferragem: Id<modelo::FerragemAplicada> = e
        .projeto
        .ferragens()
        .iter()
        .find(|(_, f)| f.item == minifix)
        .map(|(id, _)| id)
        .expect("ferragem");
    e.projeto
        .transacao("desconferir", |tx| {
            tx.alterar(minifix, |i: &mut modelo::ItemFerragem| {
                i.conferido_em = None
            })?;
            tx.alterar(id::<modelo::Chapa>(1), |c: &mut modelo::Chapa| {
                if let Usinagem::Furo { origem, .. } = &mut c.usinagens[0] {
                    *origem = OrigemUsinagem::Ferragem(ferragem);
                }
            })
        })
        .expect("transação");
    let p = perfil();
    let x = exportar(&e.projeto, &p, DATA, &BTreeSet::new()).expect("exportar");
    assert!(x.verificacoes.iter().any(|v| v.codigo == "FB009"));
    assert!(x.geradas.etiquetas && !x.geradas.furacao_na_etiqueta);
    let c = tudo(&lido(&x.arquivos["etiquetas.pdf"]));
    assert_eq!(conta(&c, b" c "), 0, "nenhum furo marcado");
    assert!(contem(&c, b"fura\xE7\xE3o n\xE3o liberada"));
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("utf-8");
    assert!(
        resumo.contains("- sem furos: furação não liberada"),
        "{resumo}"
    );
}

#[test]
fn croqui_com_fita_nas_bordas_certas_e_seta_do_veio() {
    let mut p = peca("A-01-01", "Base");
    p.fitas.c1 = fita();
    p.fitas.l2 = fita();
    p.veio = Veio::Comprimento;
    let c = String::from_utf8_lossy(&tudo(&lido(&gerar(&perfil(), &[p], false)))).into_owned();
    let grossas: Vec<&str> = c
        .split("2 w\n")
        .nth(1)
        .expect("traço grosso")
        .lines()
        .take_while(|l| !l.ends_with(" w"))
        .collect();
    assert_eq!(grossas.len(), 2, "{grossas:?}");
    // Veio: uma linha e duas pontas (triângulos cheios).
    assert_eq!(c.lines().filter(|l| l.ends_with(" l f")).count(), 2);
    let sem = String::from_utf8_lossy(&tudo(&lido(&gerar(
        &perfil(),
        &[peca("A-01-02", "Base")],
        false,
    ))))
    .into_owned();
    assert_eq!(sem.lines().filter(|l| l.ends_with(" l f")).count(), 0);
    assert!(
        sem.split("2 w\n")
            .nth(1)
            .expect("grosso")
            .starts_with("0.4 w")
    );
}

#[test]
fn codigo_de_barras_do_numero_tem_as_barras_do_code_128() {
    let c = String::from_utf8_lossy(&tudo(&lido(&gerar(
        &perfil(),
        &[peca("A-01-04", "Base")],
        false,
    ))))
    .into_owned();
    // Início B + 7 caracteres + verificador = 9 símbolos de 3 barras, mais a parada de 4.
    assert_eq!(c.lines().filter(|l| l.ends_with(" re f")).count(), 31);
    let mut sem = perfil();
    sem.etiquetas.campos.codigo_de_barras = false;
    let c = String::from_utf8_lossy(&tudo(&lido(&gerar(
        &sem,
        &[peca("A-01-04", "Base")],
        false,
    ))))
    .into_owned();
    assert_eq!(c.lines().filter(|l| l.ends_with(" re f")).count(), 0);
}

#[test]
fn rolo_tem_uma_pagina_por_etiqueta_do_tamanho_do_rolo() {
    let mut p = perfil();
    p.etiquetas.formato = FormatoEtiqueta::Rolo {
        largura: mm(100.0),
        altura: mm(50.0),
    };
    assert!(p.validar().is_empty(), "{:?}", p.validar());
    let pdf = gerar(&p, &varias(5), true);
    assert_eq!(lido(&pdf).paginas, 5);
    // 100 mm = 283,46 pt; 50 mm = 141,73 pt.
    assert_eq!(conta(&pdf, b"/MediaBox [0 0 283.46 141.73]"), 5);
}

#[test]
fn a4_tem_o_tamanho_da_folha() {
    let pdf = gerar(&perfil(), &varias(1), false);
    assert!(contem(&pdf, b"/MediaBox [0 0 595.28 841.89]"));
}

#[test]
fn mesmas_entradas_mesmos_bytes() {
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![furo(Face::Principal, 50.0, 50.0)];
    let a = gerar(&perfil(), std::slice::from_ref(&p), true);
    let b = gerar(&perfil(), std::slice::from_ref(&p), true);
    assert_eq!(a, b);
}

#[test]
fn perfil_antigo_sem_etiquetas_continua_valendo() {
    let p = perfil();
    let mut json: serde_json::Value = serde_json::to_value(&p).expect("json");
    json.as_object_mut().expect("objeto").remove("etiquetas");
    let lido: Perfil = serde_json::from_value(json).expect("ler");
    assert_eq!(lido, p, "o padrão é o A4 3x8");
    assert!(matches!(
        lido.etiquetas.formato,
        FormatoEtiqueta::A4 {
            linhas: 8,
            colunas: 3,
            ..
        }
    ));
}

#[test]
fn formato_invalido_e_recusado_pela_validacao() {
    let mut p = perfil();
    p.etiquetas.formato = FormatoEtiqueta::A4 {
        linhas: 0,
        colunas: 3,
        margem_horizontal: Medida::ZERO,
        margem_vertical: Medida::ZERO,
        espacamento_horizontal: Medida::ZERO,
        espacamento_vertical: Medida::ZERO,
    };
    assert!(
        p.validar()
            .iter()
            .any(|e| e.campo == "etiquetas.formato.linhas")
    );
    p.etiquetas.formato = FormatoEtiqueta::Rolo {
        largura: mm(10.0),
        altura: mm(10.0),
    };
    assert!(p.validar().iter().any(|e| e.campo == "etiquetas.formato"));
    assert!(exportar(&comum::exemplo().projeto, &p, DATA, &BTreeSet::new()).is_err());
}

// ---------------------------------------------------------------------------------------------
// Leitura do desenho: as coordenadas do PDF, conferidas contra o retângulo do croqui. Etiqueta em
// rolo: a página é a etiqueta (origem embaixo à esquerda, em pontos).
// ---------------------------------------------------------------------------------------------

const PT: f64 = 72.0 / 25.4;

/// Tabela oficial do Code 128 (ISO/IEC 15417), escrita à parte do código: larguras de
/// barra/espaço alternadas de cada valor 0..106 (o 106 é a parada, com 7 larguras).
const TABELA_CODE128: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

#[derive(Clone, Copy, Debug)]
struct Retangulo {
    x: f64,
    y: f64,
    largura: f64,
    altura: f64,
}

#[derive(Debug, Default)]
struct Desenho {
    /// Retângulos só de contorno (o croqui; a moldura fica desligada).
    contornos: Vec<Retangulo>,
    /// Retângulos cheios (as barras do código).
    barras: Vec<Retangulo>,
    /// Linhas `m l S`: (largura do traço, x1, y1, x2, y2).
    tracos: Vec<(f64, f64, f64, f64, f64)>,
    /// Círculos: (centro x, centro y, cheio).
    circulos: Vec<(f64, f64, bool)>,
    /// Pontas de seta (polígonos cheios).
    pontas: usize,
    /// Textos: (x, y, corpo, texto em WinAnsi lido como Latin-1).
    textos: Vec<(f64, f64, f64, String)>,
}

fn numeros(s: &str) -> Vec<f64> {
    s.split_whitespace()
        .filter_map(|t| t.parse::<f64>().ok())
        .collect()
}

fn desenho(bytes: &[u8], pagina: usize) -> Desenho {
    // Latin-1: o conteúdo guarda WinAnsi, que coincide com Latin-1 de 0xA0 a 0xFF.
    let conteudo: String = lido(bytes).conteudos[pagina]
        .iter()
        .map(|b| char::from(*b))
        .collect();
    let mut d = Desenho::default();
    let mut largura = 0.0;
    for linha in conteudo.lines() {
        if let Some(resto) = linha.strip_prefix("BT /") {
            let (cabeca, corpo) = resto.split_once(" (").expect("texto");
            let n = numeros(cabeca);
            let texto = corpo.strip_suffix(") Tj ET").expect("fim do texto");
            d.textos.push((n[1], n[2], n[0], texto.to_owned()));
        } else if let Some(v) = linha.strip_suffix(" w") {
            largura = v.parse().expect("largura do traço");
        } else if let Some(v) = linha.strip_suffix(" re f") {
            let n = numeros(v);
            d.barras.push(Retangulo {
                x: n[0],
                y: n[1],
                largura: n[2],
                altura: n[3],
            });
        } else if let Some(v) = linha.strip_suffix(" re S") {
            let n = numeros(v);
            d.contornos.push(Retangulo {
                x: n[0],
                y: n[1],
                largura: n[2],
                altura: n[3],
            });
        } else if let Some(v) = linha.strip_suffix(" l S") {
            let n = numeros(&v.replace(" m ", " "));
            d.tracos.push((largura, n[0], n[1], n[2], n[3]));
        } else if linha.ends_with(" l f") {
            d.pontas += 1;
        } else if linha.contains(" c ") {
            // m (cx + r, cy), 4 curvas; a segunda termina em (cx - r, cy).
            let n = numeros(&linha.replace(['m', 'c', 'S', 'f'], " "));
            d.circulos
                .push(((n[0] + n[12]) / 2.0, n[1], linha.ends_with('f')));
        }
    }
    d
}

impl Desenho {
    fn croqui(&self) -> Retangulo {
        assert_eq!(self.contornos.len(), 1, "{self:?}");
        self.contornos[0]
    }

    fn tem_texto(&self, texto: &str) -> bool {
        self.textos.iter().any(|t| t.3 == texto)
    }

    fn texto_que_comeca_com(&self, prefixo: &str) -> Option<&(f64, f64, f64, String)> {
        self.textos.iter().find(|t| t.3.starts_with(prefixo))
    }
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.03
}

fn rolo(largura: f64, altura: f64) -> Perfil {
    let mut p = perfil();
    p.etiquetas.formato = FormatoEtiqueta::Rolo {
        largura: mm(largura),
        altura: mm(altura),
    };
    assert!(p.validar().is_empty(), "{:?}", p.validar());
    p
}

/// Rolo grande, com folga para tudo: 100 x 60 mm.
fn rolo_grande() -> Perfil {
    rolo(100.0, 60.0)
}

/// Ponto da peça (mm de corte) no PDF, dado o retângulo do croqui e a peça.
fn no_pdf(r: &Retangulo, p: &PecaFabricacao, x: f64, y: f64) -> (f64, f64) {
    let escala = r.largura / p.comprimento_corte.mm();
    (r.x + x * escala, r.y + y * escala)
}

#[test]
fn croqui_c1_fica_embaixo_e_l1_a_esquerda() {
    let mut p = peca("A-01-01", "Base");
    p.fitas.c1 = fita();
    p.fitas.l1 = fita();
    let d = desenho(&gerar(&rolo_grande(), &[p], false), 0);
    let r = d.croqui();
    let grossos: Vec<_> = d.tracos.iter().filter(|t| t.0 > 1.0).collect();
    assert_eq!(grossos.len(), 2, "{d:?}");
    // C1: horizontal, na menor ordenada (embaixo), ao longo de todo o comprimento.
    let c1 = grossos.iter().find(|t| perto(t.2, t.4)).expect("C1");
    assert!(perto(c1.2, r.y), "C1 embaixo: {c1:?} {r:?}");
    assert!(perto(c1.1.min(c1.3), r.x) && perto(c1.1.max(c1.3), r.x + r.largura));
    // L1: vertical, na menor abscissa (à esquerda).
    let l1 = grossos.iter().find(|t| perto(t.1, t.3)).expect("L1");
    assert!(perto(l1.1, r.x), "L1 à esquerda: {l1:?} {r:?}");
    assert!(perto(l1.2.min(l1.4), r.y) && perto(l1.2.max(l1.4), r.y + r.altura));
}

#[test]
fn croqui_c2_fica_em_cima_e_l2_a_direita() {
    let mut p = peca("A-01-01", "Base");
    p.fitas.c2 = fita();
    p.fitas.l2 = fita();
    let d = desenho(&gerar(&rolo_grande(), &[p], false), 0);
    let r = d.croqui();
    let grossos: Vec<_> = d.tracos.iter().filter(|t| t.0 > 1.0).collect();
    assert_eq!(grossos.len(), 2, "{d:?}");
    let c2 = grossos.iter().find(|t| perto(t.2, t.4)).expect("C2");
    assert!(perto(c2.2, r.y + r.altura), "C2 em cima: {c2:?} {r:?}");
    let l2 = grossos.iter().find(|t| perto(t.1, t.3)).expect("L2");
    assert!(perto(l2.1, r.x + r.largura), "L2 à direita: {l2:?} {r:?}");
}

#[test]
fn seta_do_veio_segue_o_veio_e_fica_no_centro() {
    let mut p = peca("A-01-01", "Base");
    p.veio = Veio::Comprimento;
    let d = desenho(&gerar(&rolo_grande(), std::slice::from_ref(&p), false), 0);
    let r = d.croqui();
    assert_eq!(d.tracos.len(), 1, "{d:?}");
    let (_, x1, y1, x2, y2) = d.tracos[0];
    assert!(perto(y1, y2), "veio no comprimento: seta horizontal");
    assert!(x1 != x2);
    assert!(perto(y1, r.y + r.altura / 2.0));
    assert!(perto((x1 + x2) / 2.0, r.x + r.largura / 2.0));
    assert_eq!(d.pontas, 2);
    p.veio = Veio::Largura;
    let d = desenho(&gerar(&rolo_grande(), &[p.clone()], false), 0);
    let (_, x1, y1, x2, y2) = d.tracos[0];
    assert!(perto(x1, x2), "veio na largura: seta vertical");
    assert!(y1 != y2);
    p.veio = Veio::Indiferente;
    let d = desenho(&gerar(&rolo_grande(), &[p], false), 0);
    assert!(d.tracos.is_empty() && d.pontas == 0);
}

#[test]
fn furo_principal_cheio_e_verso_vazio_nas_posicoes_certas_sem_espelhar_y() {
    let mut p = peca("A-01-01", "Base");
    // Principal perto de C1/L1 (embaixo à esquerda); verso no canto oposto.
    p.usinagens = vec![
        furo(Face::Principal, 100.0, 50.0),
        furo(Face::Verso, 600.0, 450.0),
    ];
    let d = desenho(&gerar(&rolo_grande(), std::slice::from_ref(&p), true), 0);
    let r = d.croqui();
    assert_eq!(d.circulos.len(), 2, "{d:?}");
    let cheio = d.circulos.iter().find(|c| c.2).expect("principal cheio");
    let vazio = d.circulos.iter().find(|c| !c.2).expect("verso vazio");
    let (ex, ey) = no_pdf(&r, &p, 100.0, 50.0);
    assert!(
        perto(cheio.0, ex) && perto(cheio.1, ey),
        "{cheio:?} {ex} {ey}"
    );
    let (ex, ey) = no_pdf(&r, &p, 600.0, 450.0);
    assert!(
        perto(vazio.0, ex) && perto(vazio.1, ey),
        "{vazio:?} {ex} {ey}"
    );
    // y cresce para cima, como a origem C1/L1 embaixo à esquerda.
    assert!(cheio.1 < vazio.1 && cheio.0 < vazio.0);
}

#[test]
fn furo_de_borda_sai_da_borda_certa() {
    let mut p = peca("A-01-01", "Base");
    let mut perfil = rolo_grande();
    perfil.usinagem.faces_usinadas = vec![
        Face::Principal,
        Face::Verso,
        Face::C1,
        Face::C2,
        Face::L1,
        Face::L2,
    ];
    perfil.usinagem.aceita_furo_de_borda = true;
    p.usinagens = vec![
        furo(Face::C1, 200.0, 9.0),
        furo(Face::C2, 300.0, 9.0),
        furo(Face::L1, 100.0, 9.0),
        furo(Face::L2, 400.0, 9.0),
    ];
    let d = desenho(&gerar(&perfil, std::slice::from_ref(&p), true), 0);
    let r = d.croqui();
    assert_eq!(d.tracos.len(), 4, "{d:?}");
    let existe = |a: (f64, f64), b: (f64, f64)| {
        d.tracos
            .iter()
            .any(|t| perto(t.1, a.0) && perto(t.2, a.1) && perto(t.3, b.0) && perto(t.4, b.1))
    };
    let risco = 1.5 * PT;
    // C1: sai da borda de baixo para cima; C2: da de cima para baixo; L1: da esquerda para a
    // direita; L2: da direita para a esquerda.
    let (x, y) = no_pdf(&r, &p, 200.0, 0.0);
    assert!(existe((x, y), (x, y + risco)), "C1 {d:?}");
    let (x, y) = no_pdf(&r, &p, 300.0, 560.0);
    assert!(existe((x, y), (x, y - risco)), "C2 {d:?}");
    let (x, y) = no_pdf(&r, &p, 0.0, 100.0);
    assert!(existe((x, y), (x + risco, y)), "L1 {d:?}");
    let (x, y) = no_pdf(&r, &p, 762.0, 400.0);
    assert!(existe((x, y), (x - risco, y)), "L2 {d:?}");
}

/// Decodifica o Code 128 das barras (retângulos cheios) do PDF com a tabela escrita à parte:
/// devolve o texto, o módulo em pontos e confere início B, verificador e parada.
fn decodificar_code128(d: &Desenho) -> (String, f64) {
    let mut b: Vec<Retangulo> = d.barras.clone();
    b.sort_by(|a, c| a.x.total_cmp(&c.x));
    // O PDF arredonda a 0,01 pt: o módulo vem da média de todas as barras (largura / nº de
    // módulos), não da mais fina.
    let fino = b.iter().map(|r| r.largura).fold(f64::INFINITY, f64::min);
    let soma_largura: f64 = b.iter().map(|r| r.largura).sum();
    let soma_modulos: f64 = b.iter().map(|r| (r.largura / fino).round()).sum();
    let modulo = soma_largura / soma_modulos;
    let origem = b[0].x;
    let mut bits: Vec<bool> = Vec::new();
    for r in &b {
        let ini = ((r.x - origem) / modulo).round() as usize;
        let n = (r.largura / modulo).round() as usize;
        assert!(
            ((r.x - origem) / modulo - ini as f64).abs() < 0.2,
            "barra fora da grade: x {} origem {} módulo {} fino {}",
            r.x,
            origem,
            modulo,
            fino
        );
        while bits.len() < ini {
            bits.push(false);
        }
        bits.extend(std::iter::repeat_n(true, n));
    }
    // Larguras alternadas (barra primeiro) em símbolos de 6 larguras; a parada tem 7.
    let mut larguras: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < bits.len() {
        let v = bits[i];
        let mut n = 0;
        while i < bits.len() && bits[i] == v {
            n += 1;
            i += 1;
        }
        larguras.push(n);
    }
    let texto_de = |l: &[usize]| l.iter().map(|n| n.to_string()).collect::<String>();
    let mut valores = Vec::new();
    let mut resto = &larguras[..];
    while resto.len() > 7 {
        let (s, r) = resto.split_at(6);
        let t = texto_de(s);
        valores.push(
            TABELA_CODE128
                .iter()
                .position(|x| *x == t)
                .expect("símbolo"),
        );
        resto = r;
    }
    assert_eq!(texto_de(resto), TABELA_CODE128[106], "parada");
    assert_eq!(valores[0], 104, "início B");
    let (dados, verificador) = valores[1..].split_at(valores.len() - 2);
    let soma: usize = 104
        + dados
            .iter()
            .enumerate()
            .map(|(i, v)| (i + 1) * v)
            .sum::<usize>();
    assert_eq!(soma % 103, verificador[0], "verificador");
    let texto = dados.iter().map(|v| char::from(32 + *v as u8)).collect();
    (texto, modulo)
}

#[test]
fn code_128_decodifica_o_numero_com_tabela_independente() {
    for numero in ["A-01-04", "AB-123-123", "Z-99-100", "A-01-01"] {
        let d = desenho(&gerar(&rolo_grande(), &[peca(numero, "Base")], false), 0);
        let (lido, modulo) = decodificar_code128(&d);
        assert_eq!(lido, numero);
        // Módulo em pontos inteiros de 203 dpi e no mínimo 0,33 mm.
        let pontos = modulo / PT * 203.0 / 25.4;
        assert!(perto(pontos, pontos.round()), "{numero}: {pontos} pontos");
        assert!(modulo / PT >= 0.33 - 1e-6, "{numero}: {} mm", modulo / PT);
    }
    // A4 3x8 padrão também.
    let d = desenho(&gerar(&perfil(), &[peca("A-01-04", "Base")], false), 0);
    assert_eq!(decodificar_code128(&d).0, "A-01-04");
}

/// Peça com número, corte e material longos, para os formatos pequenos.
fn peca_grande() -> PecaFabricacao {
    let mut p = peca("AB-123-123", "Prateleira");
    p.comprimento_corte = mm(2750.0);
    p.largura_corte = mm(1850.0);
    p
}

/// Rolo sem código de barras (o Code 128 não cabe nas menores etiquetas) com margem e casas.
fn rolo_pequeno(largura: f64, altura: f64, margem: f64, casas: u8) -> Perfil {
    let mut p = rolo(largura, altura);
    p.etiquetas.campos.codigo_de_barras = false;
    p.etiquetas.margem_interna_mm = margem;
    p.medidas.casas_decimais = casas;
    p
}

fn etiqueta_de(perfil: &Perfil, peca: PecaFabricacao, liberada: bool) -> Result<Desenho, String> {
    tentar_etiquetas_pdf(
        perfil,
        "Casa Silva",
        &[peca],
        &|_| "MDF 18 Branco".to_owned(),
        liberada,
    )
    .map(|b| desenho(&b, 0))
}

#[test]
fn numero_corte_e_material_nunca_levam_reticencias_nos_formatos_no_limite() {
    for (w, h, margem, casas, corte) in [
        (30.0, 20.0, 1.0, 1, "Corte: 2750,0 x 1850,0 x 18,0"),
        (40.0, 25.0, 3.0, 2, "Corte: 2750,00 x 1850,00 x 18,00"),
        (40.0, 20.0, 3.0, 2, "Corte: 2750,00 x 1850,00 x 18,00"),
    ] {
        let d = etiqueta_de(&rolo_pequeno(w, h, margem, casas), peca_grande(), true)
            .unwrap_or_else(|e| panic!("{w}x{h}: {e}"));
        for esperado in ["AB-123-123", corte, "MDF 18 Branco"] {
            let t = d
                .textos
                .iter()
                .find(|t| t.3 == esperado)
                .unwrap_or_else(|| panic!("{w}x{h}: falta {esperado:?} em {:?}", d.textos));
            assert!(t.2 >= 5.0 - 1e-9, "{w}x{h}: corpo {} de {esperado:?}", t.2);
        }
        assert!(
            d.textos
                .iter()
                .filter(|t| t.3.contains("AB-")
                    || t.3.starts_with("Corte")
                    || t.3.starts_with("MDF"))
                .all(|t| !t.3.contains('\u{85}')),
            "{w}x{h}: reticências em {:?}",
            d.textos
        );
    }
}

#[test]
fn falta_de_altura_omite_primeiro_obra_e_ambiente_depois_final_e_nome() {
    let textos = |margem: f64| -> Vec<String> {
        etiqueta_de(&rolo_pequeno(40.0, 20.0, margem, 2), peca_grande(), true)
            .expect("cabe")
            .textos
            .into_iter()
            .map(|t| t.3)
            .collect()
    };
    let tem = |v: &[String], t: &str| v.iter().any(|x| x == t);
    // Obra e ambiente saem primeiro: o nome e as medidas finais ficam.
    let a = textos(3.0);
    assert!(
        !tem(&a, "Casa Silva") && !tem(&a, "Cozinha / Balcão"),
        "{a:?}"
    );
    assert!(
        tem(&a, "Prateleira") && tem(&a, "Final: 764,00 x 562,00"),
        "{a:?}"
    );
    // Depois as medidas finais.
    let b = textos(4.0);
    assert!(
        !tem(&b, "Final: 764,00 x 562,00") && tem(&b, "Prateleira"),
        "{b:?}"
    );
    // Por último o nome; o número, o corte e o material nunca saem.
    let c = textos(5.0);
    assert!(!tem(&c, "Prateleira"), "{c:?}");
    assert!(tem(&c, "AB-123-123") && tem(&c, "MDF 18 Branco"), "{c:?}");
    assert!(c.iter().any(|t| t.starts_with("Corte: ")), "{c:?}");
}

#[test]
fn etiqueta_onde_o_essencial_nao_cabe_da_erro_que_aponta_a_peca() {
    // 30 x 20 com margem de 5 mm: 20 x 10 mm úteis, o corte não cabe nem no corpo mínimo.
    let e =
        etiqueta_de(&rolo_pequeno(30.0, 20.0, 5.0, 2), peca_grande(), true).expect_err("não cabe");
    assert!(e.contains("AB-123-123") && e.contains("Prateleira"), "{e}");
    assert!(e.contains("medida de corte") && e.contains("5 pt"), "{e}");
}

#[test]
fn exportacao_com_etiqueta_que_nao_cabe_derruba_so_as_etiquetas() {
    let mut p = rolo(30.0, 20.0);
    p.identificacao.saidas.etiquetas = true;
    let x = exportar(&comum::exemplo().projeto, &p, DATA, &BTreeSet::new()).expect("exportar");
    let erro = x.erro_etiquetas.as_deref().expect("erro das etiquetas");
    assert!(
        erro.contains("código de barras") && erro.contains("A-"),
        "{erro}"
    );
    assert!(!x.geradas.etiquetas);
    assert!(!x.arquivos.contains_key("etiquetas.pdf"));
    assert!(x.arquivos.contains_key("lista.csv") && x.arquivos.contains_key("orcamento.csv"));
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("utf-8");
    assert!(
        resumo.contains("ERRO: as etiquetas não foram geradas"),
        "{resumo}"
    );
}

#[test]
fn modulo_do_codigo_nao_fica_abaixo_do_minimo_e_e_numero_inteiro_de_pontos() {
    // Número de 17 caracteres: 242 módulos (com a zona quieta); em 64 mm úteis o módulo seria
    // 0,26 mm: com o mínimo de 0,33 mm (3 pontos a 203 dpi = 0,375 mm) não cabe.
    let longo = peca("ABCDEF-123-123-45", "Base");
    let mut estreito = perfil();
    estreito.etiquetas.modulo_minimo_mm = 0.33;
    let e = tentar_etiquetas_pdf(
        &estreito,
        "Obra",
        std::slice::from_ref(&longo),
        &|_| "MDF".into(),
        false,
    )
    .expect_err("ilegível");
    assert!(
        e.contains("ABCDEF-123-123-45") && e.contains("código de barras"),
        "{e}"
    );
    // O erro diz o módulo efetivo (pontos e mm) e as larguras, com vírgula decimal.
    assert!(
        e.contains("módulo de 3 pontos (0,375 mm) a 203 dpi")
            && e.contains("precisa de 90,8 mm")
            && e.contains("64,0 mm úteis"),
        "{e}"
    );
    // Com o mínimo padrão (0,25 mm) cabe: 64 / 242 = 0,264 mm, 2 pontos de 203 dpi = 0,25 mm.
    let laser = perfil();
    assert_eq!(laser.etiquetas.modulo_minimo_mm, 0.25);
    let d = desenho(
        &tentar_etiquetas_pdf(&laser, "Obra", &[longo], &|_| "MDF".into(), false).expect("cabe"),
        0,
    );
    let (texto, modulo) = decodificar_code128(&d);
    assert_eq!(texto, "ABCDEF-123-123-45");
    assert!(perto(modulo / PT, 2.0 * 25.4 / 203.0), "{} mm", modulo / PT);
    // Sem `dpi` mais fino que o ponto, 0,1 mm: o módulo mínimo é 1 ponto.
    let mut p = laser.clone();
    p.etiquetas.dpi = 600;
    p.etiquetas.modulo_minimo_mm = 0.1;
    let d = desenho(
        &tentar_etiquetas_pdf(
            &p,
            "Obra",
            &[peca("A-01-01", "Base")],
            &|_| "MDF".into(),
            false,
        )
        .expect("cabe"),
        0,
    );
    let (_, modulo) = decodificar_code128(&d);
    assert!(perto(
        modulo / PT * 600.0 / 25.4,
        (modulo / PT * 600.0 / 25.4).round()
    ));
}

#[test]
fn campos_novos_do_perfil_tem_padrao_e_sao_validados() {
    let c = perfil().etiquetas;
    assert_eq!(
        (c.modulo_minimo_mm, c.dpi, c.margem_interna_mm),
        (0.25, 203, 3.0)
    );
    assert_eq!(
        (c.deslocamento_x_mm, c.deslocamento_y_mm, c.primeira_posicao),
        (0.0, 0.0, 1)
    );
    assert_eq!(c.conteudo_do_codigo, "{numero}");
    // Perfil gravado antes dos campos novos continua valendo, com os padrões.
    let mut json = serde_json::to_value(perfil()).expect("json");
    let etiquetas = json["etiquetas"].as_object_mut().expect("etiquetas");
    for chave in [
        "modulo_minimo_mm",
        "dpi",
        "margem_interna_mm",
        "deslocamento_x_mm",
        "deslocamento_y_mm",
        "primeira_posicao",
        "conteudo_do_codigo",
    ] {
        assert!(etiquetas.remove(chave).is_some(), "{chave}");
    }
    let antigo: Perfil = serde_json::from_value(json).expect("ler");
    assert_eq!(antigo, perfil());
    let invalido = |campo: &str, mexe: &dyn Fn(&mut Perfil)| {
        let mut p = perfil();
        mexe(&mut p);
        assert!(
            p.validar()
                .iter()
                .any(|e| e.campo == format!("etiquetas.{campo}")),
            "{campo}: {:?}",
            p.validar()
        );
    };
    invalido("modulo_minimo_mm", &|p| p.etiquetas.modulo_minimo_mm = 0.05);
    invalido("dpi", &|p| p.etiquetas.dpi = 10);
    invalido("margem_interna_mm", &|p| {
        p.etiquetas.margem_interna_mm = 30.0
    });
    invalido("deslocamento_x_mm", &|p| {
        p.etiquetas.deslocamento_x_mm = 50.0
    });
    invalido("deslocamento_y_mm", &|p| {
        p.etiquetas.deslocamento_y_mm = -50.0
    });
    invalido("primeira_posicao", &|p| p.etiquetas.primeira_posicao = 0);
    invalido("primeira_posicao", &|p| p.etiquetas.primeira_posicao = 25);
}

#[test]
fn margem_interna_e_deslocamento_movem_o_conteudo() {
    let base = |m: f64, dx: f64, dy: f64| {
        let mut p = rolo_grande();
        p.etiquetas.margem_interna_mm = m;
        p.etiquetas.deslocamento_x_mm = dx;
        p.etiquetas.deslocamento_y_mm = dy;
        etiqueta_de(&p, peca("A-01-01", "Base"), true).expect("cabe")
    };
    let primeiro = |d: &Desenho| (d.textos[0].0, d.textos[0].1);
    let (x0, y0) = primeiro(&base(3.0, 0.0, 0.0));
    assert!(perto(x0, 3.0 * PT), "{x0}");
    let (x1, _) = primeiro(&base(5.0, 0.0, 0.0));
    assert!(perto(x1, 5.0 * PT), "{x1}");
    // x para a direita, y para baixo (no PDF, y menor).
    let (x2, y2) = primeiro(&base(3.0, 2.0, 1.5));
    assert!(
        perto(x2, x0 + 2.0 * PT) && perto(y2, y0 - 1.5 * PT),
        "{x2} {y2}"
    );
    let (x3, _) = primeiro(&base(3.0, -1.0, 0.0));
    assert!(perto(x3, x0 - PT));
}

#[test]
fn primeira_posicao_pula_etiquetas_da_folha() {
    let mut p = perfil();
    // Terceira posição: primeira linha, terceira coluna (a partir de 140 mm).
    p.etiquetas.primeira_posicao = 3;
    let pdf = gerar(&p, &varias(1), false);
    assert_eq!(lido(&pdf).paginas, 1);
    let d = desenho(&pdf, 0);
    assert!(d.textos.iter().all(|t| t.0 >= 140.0 * PT), "{:?}", d.textos);
    // Última posição da folha: a primeira etiqueta fecha a página 1, a segunda abre a 2.
    p.etiquetas.primeira_posicao = 24;
    let pdf = gerar(&p, &varias(2), false);
    assert_eq!(lido(&pdf).paginas, 2);
    let (d1, d2) = (desenho(&pdf, 0), desenho(&pdf, 1));
    assert!(
        d1.textos
            .iter()
            .all(|t| t.0 >= 140.0 * PT && t.1 < 40.0 * PT)
    );
    assert!(
        d2.textos
            .iter()
            .all(|t| t.0 < 70.0 * PT && t.1 > 297.0 * PT - 40.0 * PT)
    );
    // Posição 1 (padrão): nenhuma etiqueta pulada.
    let d = desenho(&gerar(&perfil(), &varias(1), false), 0);
    assert!(d.textos.iter().all(|t| t.0 < 70.0 * PT));
}

#[test]
fn bancada_vira_linha_da_etiqueta_e_nunca_se_omite() {
    let rasgo_no_verso = Usinagem::Rasgo {
        face: Face::Verso,
        de: Ponto2::novo(mm(100.0), mm(100.0)),
        ate: Ponto2::novo(mm(300.0), mm(100.0)),
        largura: mm(6.0),
        profundidade: mm(8.0),
        origem: OrigemUsinagem::Manual,
    };
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![rasgo_no_verso];
    // Máquina de um lado só: o rasgo no verso é de bancada.
    let mut perfil = rolo_pequeno(40.0, 20.0, 5.0, 1);
    perfil.usinagem.faces_usinadas = vec![Face::Principal];
    let d = etiqueta_de(&perfil, p.clone(), true).expect("cabe");
    assert!(d.tem_texto("Bancada: rasgo"), "{:?}", d.textos);
    // Com a máquina fazendo as duas faces, não há linha de bancada.
    perfil.usinagem.faces_usinadas = vec![Face::Principal, Face::Verso];
    let d = etiqueta_de(&perfil, p, true).expect("cabe");
    assert!(
        d.texto_que_comeca_com("Bancada").is_none(),
        "{:?}",
        d.textos
    );
}

#[test]
fn aviso_de_furacao_bloqueada_sai_mesmo_sem_croqui_e_sem_furos() {
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![furo(Face::Principal, 50.0, 50.0)];
    let mut perfil = rolo_grande();
    perfil.etiquetas.campos.croqui = false;
    let d = etiqueta_de(&perfil, p.clone(), false).expect("cabe");
    assert!(d.tem_texto("furação não liberada"), "{:?}", d.textos);
    assert!(d.circulos.is_empty());
    // Furos desligados no perfil: nada a avisar.
    perfil.etiquetas.campos.furos = false;
    let d = etiqueta_de(&perfil, p, false).expect("cabe");
    assert!(!d.tem_texto("furação não liberada"));
}

#[test]
fn furo_fora_do_contorno_nao_e_desenhado_e_a_etiqueta_avisa() {
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![
        furo(Face::Principal, 100.0, 100.0),
        furo(Face::Principal, -5.0, 100.0),
        furo(Face::Verso, 900.0, 100.0),
    ];
    let d = etiqueta_de(&rolo_grande(), p, true).expect("cabe");
    assert_eq!(d.circulos.len(), 1, "só o furo de dentro: {:?}", d.circulos);
    assert!(d.tem_texto("furo fora do contorno"), "{:?}", d.textos);
}

#[test]
fn resumo_so_diz_furacao_nao_liberada_por_verificacao() {
    let mut p = perfil();
    p.etiquetas.campos.furos = false;
    let x = exportar(&comum::exemplo().projeto, &p, DATA, &BTreeSet::new()).expect("exportar");
    assert!(x.geradas.furacao_na_etiqueta, "furação liberada");
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("utf-8");
    assert!(
        resumo.contains("- sem furos: desligados no perfil"),
        "{resumo}"
    );
    assert!(!resumo.contains("furação não liberada"), "{resumo}");
}

#[test]
fn rolos_comuns_com_o_padrao_geram_etiqueta_para_numero_de_7_caracteres() {
    for (l, a) in [(50.0, 25.0), (50.0, 30.0), (60.0, 40.0)] {
        let p = rolo(l, a);
        assert_eq!(p.etiquetas.modulo_minimo_mm, 0.25);
        let pdf = tentar_etiquetas_pdf(
            &p,
            "Obra",
            &[peca("A-01-04", "Base")],
            &|_| "MDF".into(),
            false,
        )
        .unwrap_or_else(|e| panic!("{l}x{a}: {e}"));
        let (texto, modulo) = decodificar_code128(&desenho(&pdf, 0));
        assert_eq!(texto, "A-01-04", "{l}x{a}");
        // Número inteiro de pontos (>= 2).
        let pontos = modulo / PT * 203.0 / 25.4;
        assert!(
            pontos > 1.97 && (pontos - pontos.round()).abs() < 0.03,
            "{l}x{a}: {pontos}"
        );
    }
}

#[test]
fn conteudo_do_codigo_valida_variaveis_e_texto() {
    let com = |modelo: &str| {
        let mut p = perfil();
        p.etiquetas.conteudo_do_codigo = modelo.to_owned();
        p.validar()
            .into_iter()
            .any(|e| e.campo == "etiquetas.conteudo_do_codigo")
    };
    assert!(!com("{numero}"));
    assert!(!com("{arquivo_dxf}"));
    assert!(!com("P:{arquivo_dxf}|{numero}"));
    assert!(com("{peca}"));
    assert!(com("{numero"));
    assert!(com("numero}"));
    assert!(com("Ação {numero}"));
    assert!(com(""));
}

fn perfil_dxf_com_codigo(modelo: &str, por_grupo: bool) -> Perfil {
    let mut p = rolo_grande();
    p.identificacao.saidas.dxf = true;
    p.etiquetas.conteudo_do_codigo = modelo.to_owned();
    if por_grupo {
        p.usinagem.arquivo_por = fabricacao::perfil::ArquivoPor::Grupo;
        p.lista.agrupar_iguais = true;
    }
    assert!(p.validar().is_empty(), "{:?}", p.validar());
    p
}

#[test]
fn codigo_de_barras_leva_o_conteudo_do_modelo() {
    let pecas = [peca("A-01-04", "Base")];
    let pdf = |p: &Perfil| {
        tentar_etiquetas_pdf(p, "Obra", &pecas, &|_| "MDF".into(), true).expect("etiqueta")
    };
    let lido = |p: &Perfil| decodificar_code128(&desenho(&pdf(p), 0)).0;
    assert_eq!(lido(&perfil_dxf_com_codigo("{numero}", false)), "A-01-04");
    assert_eq!(
        lido(&perfil_dxf_com_codigo("{arquivo_dxf}", false)),
        "A-01-04"
    );
    assert_eq!(
        lido(&perfil_dxf_com_codigo("P:{arquivo_dxf}|{numero}", false)),
        "P:A-01-04|A-01-04"
    );
}

#[test]
fn com_arquivo_por_grupo_o_codigo_aponta_o_dxf_do_primeiro_numero_do_grupo() {
    let pecas = [peca("A-01-04", "Base"), peca("A-01-05", "Base")];
    let p = perfil_dxf_com_codigo("{arquivo_dxf}", true);
    let pdf = tentar_etiquetas_pdf(&p, "Obra", &pecas, &|_| "MDF".into(), true).expect("etiquetas");
    assert_eq!(decodificar_code128(&desenho(&pdf, 0)).0, "A-01-04");
    assert_eq!(decodificar_code128(&desenho(&pdf, 1)).0, "A-01-04");
    // Por peça (padrão), cada uma tem o seu.
    let p = perfil_dxf_com_codigo("{arquivo_dxf}", false);
    let pdf = tentar_etiquetas_pdf(&p, "Obra", &pecas, &|_| "MDF".into(), true).expect("etiquetas");
    assert_eq!(decodificar_code128(&desenho(&pdf, 1)).0, "A-01-05");
}

#[test]
fn peca_com_dxf_de_verso_leva_a_linha_do_programa_do_verso() {
    let p = perfil_dxf_com_codigo("{numero}", false);
    let sem = peca("A-01-04", "Base");
    let mut com = peca("A-01-05", "Base");
    com.usinagens = vec![furo(Face::Verso, 100.0, 100.0)];
    let pdf = tentar_etiquetas_pdf(&p, "Obra", &[sem, com], &|_| "MDF".into(), true).expect("ok");
    let l = lido(&pdf);
    assert!(contem(&tudo(&l), b"Programa do verso: A-01-05_verso"));
    assert_eq!(conta(&tudo(&l), b"Programa do verso"), 1);
    // Com o DXF desligado, não há arquivo de verso: sem a linha.
    let mut sem_dxf = p.clone();
    sem_dxf.identificacao.saidas.dxf = false;
    let mut com = peca("A-01-05", "Base");
    com.usinagens = vec![furo(Face::Verso, 100.0, 100.0)];
    let pdf = tentar_etiquetas_pdf(&sem_dxf, "Obra", &[com], &|_| "MDF".into(), true).expect("ok");
    assert!(!contem(&tudo(&lido(&pdf)), b"Programa do verso"));
}

/// A borda inclinada (canto diagonal) sai na etiqueta com o comprimento da fita; sem ela, a linha
/// não sai.
#[test]
fn borda_inclinada_sai_na_etiqueta_com_o_comprimento() {
    let mut com = peca("A-01-04", "Base");
    com.bordas_inclinadas = vec![BordaInclinada {
        material: id::<Material>(9),
        comprimento: mm(455.4),
        descontada: mm(1.0),
    }];
    let d = etiqueta_de(&perfil(), com, true).expect("cabe");
    assert!(
        d.texto_que_comeca_com("Fita inclinada: 455,4").is_some(),
        "{:?}",
        d.textos
    );
    let d = etiqueta_de(&perfil(), peca("A-01-04", "Base"), true).expect("cabe");
    assert!(
        d.texto_que_comeca_com("Fita inclinada").is_none(),
        "{:?}",
        d.textos
    );
}

#[test]
fn recorte_em_l_no_croqui_tem_fita_so_no_trecho_da_borda_que_sobrou() {
    // Peça de 762 x 560 mm com o canto de baixo à esquerda recortado (400 x 400 mm): um L, com 6
    // trechos. A fita está na borda de baixo (C1), que só fica na peça de x = 400 a 762 mm.
    let mut p = peca("A-01-01", "Base");
    p.fitas.c1 = fita();
    p.usinagens = vec![Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(0.0), mm(0.0)),
            Ponto2::novo(mm(400.0), mm(0.0)),
            Ponto2::novo(mm(400.0), mm(400.0)),
            Ponto2::novo(mm(0.0), mm(400.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    }];
    let d = desenho(&gerar(&perfil(), &[p], false), 0);
    assert!(d.tem_texto("Com recorte: ver desenho"), "{:?}", d.textos);
    let c = d.croqui();
    let escala = c.largura / 762.0;
    // O contorno do L: 6 trechos em traço 0,4; a fita (traço 2) só no trecho de baixo que sobrou.
    let finos = d.tracos.iter().filter(|t| perto(t.0, 0.4)).count();
    let grossos: Vec<_> = d.tracos.iter().filter(|t| perto(t.0, 2.0)).collect();
    assert_eq!(finos, 5, "{:?}", d.tracos);
    assert_eq!(grossos.len(), 1, "{:?}", d.tracos);
    let (_, x1, y1, x2, y2) = *grossos[0];
    assert!(perto(x1, c.x + 400.0 * escala), "{x1}");
    assert!(perto(x2, c.x + c.largura), "{x2}");
    // C1 (a base) fica embaixo do croqui, como em `croqui_c1_fica_embaixo_e_l1_a_esquerda`.
    assert!(perto(y1, c.y) && perto(y2, c.y), "{y1} {y2} {}", c.y);
}

/// Rolo de `largura` x `altura` mm, sem a validação do perfil (a etiqueta pequena é o caso testado).
fn rolo_de(largura: f64, altura: f64) -> Perfil {
    let mut p = perfil();
    p.etiquetas.formato = FormatoEtiqueta::Rolo {
        largura: mm(largura),
        altura: mm(altura),
    };
    p
}

fn recorte_em_l() -> Usinagem {
    Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(0.0), mm(0.0)),
            Ponto2::novo(mm(400.0), mm(0.0)),
            Ponto2::novo(mm(400.0), mm(400.0)),
            Ponto2::novo(mm(0.0), mm(400.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

#[test]
fn linha_do_recorte_e_opcional_e_nunca_vira_erro_em_etiqueta_pequena() {
    // Em 50 x 20 mm a etiqueta cabe sem a linha do recorte: com ela, a linha sai e nada vira erro.
    let mut com = peca("A-01-01", "Base");
    com.usinagens = vec![recorte_em_l()];
    let sem = peca("A-01-02", "Base");
    let perfil = rolo_de(50.0, 20.0);
    let ok_sem = tentar_etiquetas_pdf(&perfil, "Casa Silva", &[sem], &|_| "MDF".to_owned(), false);
    assert!(ok_sem.is_ok(), "{ok_sem:?}");
    let ok_com = tentar_etiquetas_pdf(&perfil, "Casa Silva", &[com], &|_| "MDF".to_owned(), false);
    assert!(ok_com.is_ok(), "{ok_com:?}");
}

#[test]
fn etiqueta_47_x_19_sai_com_e_sem_recorte_e_com_o_croqui() {
    // Em 47 x 19 mm a peça sai com croqui sem o recorte; com o recorte, o croqui continua.
    let mut com = peca("A-01-01", "Base");
    com.usinagens = vec![recorte_em_l()];
    let sem = peca("A-01-02", "Base");
    let perfil = rolo_de(47.0, 19.0);
    for p in [sem, com] {
        let bytes = tentar_etiquetas_pdf(&perfil, "Casa Silva", &[p], &|_| "MDF".to_owned(), false)
            .expect("a etiqueta cabe");
        assert_eq!(desenho(&bytes, 0).contornos.len(), 1);
    }
}

#[test]
fn linha_do_recorte_aparece_em_etiqueta_de_tamanho_normal() {
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![recorte_em_l()];
    let d = desenho(&gerar(&rolo_de(100.0, 60.0), &[p], false), 0);
    assert!(d.tem_texto("Com recorte: ver desenho"), "{:?}", d.textos);
}

#[test]
fn em_etiqueta_apertada_sai_primeiro_o_nome_e_fica_a_linha_do_recorte() {
    // Em 47 x 23 mm não cabe o nome da peça junto com a linha do recorte: o nome sai antes.
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![recorte_em_l()];
    let d = desenho(&gerar(&rolo_de(47.0, 23.0), &[p], false), 0);
    assert!(!d.tem_texto("Base"), "{:?}", d.textos);
    assert!(d.tem_texto("Com recorte: ver desenho"), "{:?}", d.textos);
    assert_eq!(d.contornos.len(), 1);
}

#[test]
fn canto_diagonal_no_croqui_tem_fita_so_no_que_sobrou_da_borda() {
    // Peça de 762 x 560 mm com o canto (0, 0) cortado num triângulo de 100 mm de cateto. As bordas
    // de baixo (C1) e da esquerda (L1) têm fita, mas os 100 mm que o canto comeu não levam fita.
    let mut p = peca("A-01-01", "Base");
    p.fitas.c1 = fita();
    p.fitas.l1 = fita();
    p.usinagens = vec![Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(0.0), mm(0.0)),
            Ponto2::novo(mm(100.0), mm(0.0)),
            Ponto2::novo(mm(0.0), mm(100.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    }];
    let d = desenho(&gerar(&perfil(), &[p], false), 0);
    let c = d.croqui();
    let escala = c.largura / 762.0;
    // 5 trechos da borda: 2 grossos (a base e a esquerda que sobraram) e 3 finos (a diagonal, o
    // topo e a direita).
    assert_eq!(
        d.tracos.iter().filter(|t| perto(t.0, 0.4)).count(),
        3,
        "{:?}",
        d.tracos
    );
    let grossos: Vec<_> = d.tracos.iter().filter(|t| perto(t.0, 2.0)).collect();
    assert_eq!(grossos.len(), 2, "{:?}", d.tracos);
    let base = grossos
        .iter()
        .find(|t| perto(t.2, t.4))
        .expect("fita da base");
    assert!(perto(base.1, c.x + 100.0 * escala), "{:?}", base);
    assert!(perto(base.3, c.x + c.largura), "{:?}", base);
    let esquerda = grossos
        .iter()
        .find(|t| perto(t.1, t.3))
        .expect("fita da esquerda");
    assert!(
        perto((esquerda.2 - esquerda.4).abs(), 460.0 * escala),
        "{:?}",
        esquerda
    );
}

/// Pontos de um arco de círculo (mm), de `ini` a `fim` graus, em `passos` lados, arredondados ao µm.
fn arco_mm(cx: f64, cy: f64, r: f64, ini: f64, fim: f64, passos: usize) -> Vec<Ponto2> {
    (0..=passos)
        .map(|k| {
            let g = (ini + (fim - ini) * k as f64 / passos as f64).to_radians();
            let um = |v: f64| (v * 1000.0).round() / 1000.0;
            Ponto2::novo(mm(um(cx + r * g.cos())), mm(um(cy + r * g.sin())))
        })
        .collect()
}

/// Disco de raio 400 mm no meio de uma chapa de 800 x 800 mm, com as quatro bordas da chapa com
/// fita. Cada canto é um recorte: o canto (0, 0), ou o do lado oposto, e 54 lados do arco de 400 mm
/// centrado no meio (400, 400), de um meio de borda ao meio da outra. O furo é de 100 mm de
/// diâmetro no centro (72 lados). `fita_do_arco` vai nos quatro recortes dos cantos.
fn disco_de_teste(fita_do_arco: Option<Id<Material>>) -> PecaFabricacao {
    let mut p = peca("A-01-01", "Disco");
    p.comprimento_corte = mm(800.0);
    p.largura_corte = mm(800.0);
    p.fitas.c1 = fita();
    p.fitas.c2 = fita();
    p.fitas.l1 = fita();
    p.fitas.l2 = fita();
    let canto = |cx: f64, cy: f64, ini: f64, fim: f64| {
        let mut c = vec![Ponto2::novo(mm(cx), mm(cy))];
        c.extend(arco_mm(400.0, 400.0, 400.0, ini, fim, 54));
        Usinagem::Recorte {
            contorno: c,
            origem: OrigemUsinagem::Manual,
            fita: fita_do_arco,
        }
    };
    p.usinagens = vec![
        canto(0.0, 0.0, 180.0, 270.0),
        canto(800.0, 0.0, 270.0, 360.0),
        canto(800.0, 800.0, 0.0, 90.0),
        canto(0.0, 800.0, 90.0, 180.0),
        Usinagem::Recorte {
            contorno: arco_mm(400.0, 400.0, 50.0, 0.0, 360.0, 72),
            origem: OrigemUsinagem::Manual,
            fita: None,
        },
    ];
    p
}

#[test]
fn disco_no_croqui_tem_288_trechos_e_nenhuma_fita_fora_da_peca() {
    // Os quatro arcos (4 x 54 = 216) e o furo (72): 288 trechos de borda. As quatro bordas da chapa
    // têm fita, mas elas são retas da chapa, que o disco não tem: nenhuma sai grossa.
    let d = desenho(&gerar(&perfil(), &[disco_de_teste(None)], false), 0);
    assert_eq!(
        d.tracos.iter().filter(|t| perto(t.0, 0.4)).count(),
        288,
        "{:?}",
        d.tracos.len()
    );
    assert_eq!(d.tracos.iter().filter(|t| perto(t.0, 2.0)).count(), 0);
}

#[test]
fn disco_com_fita_nos_quatro_cantos_tem_216_trechos_grossos() {
    // A fita está nos quatro recortes (os arcos): os 216 trechos dos arcos saem grossos. O furo, sem
    // fita, continua com 72 trechos finos.
    let fita_do_arco = Some(id::<Material>(9));
    let d = desenho(&gerar(&perfil(), &[disco_de_teste(fita_do_arco)], false), 0);
    assert_eq!(
        d.tracos.iter().filter(|t| perto(t.0, 2.0)).count(),
        216,
        "{:?}",
        d.tracos.len()
    );
    assert_eq!(
        d.tracos.iter().filter(|t| perto(t.0, 0.4)).count(),
        72,
        "{:?}",
        d.tracos.len()
    );
}

#[test]
fn canto_diagonal_com_fita_no_croqui_tem_a_diagonal_grossa() {
    // Chapa de 762 x 560 mm com o canto (0, 0) cortado num triângulo de 100 mm de cateto. Só o
    // recorte leva fita (na diagonal); as bordas da chapa não têm. Cinco trechos: a diagonal grossa
    // e os quatro da borda finos.
    let mut p = peca("A-01-01", "Base");
    p.usinagens = vec![Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(0.0), mm(0.0)),
            Ponto2::novo(mm(100.0), mm(0.0)),
            Ponto2::novo(mm(0.0), mm(100.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: Some(id::<Material>(9)),
    }];
    let d = desenho(&gerar(&perfil(), &[p], false), 0);
    let c = d.croqui();
    let escala = c.largura / 762.0;
    assert_eq!(
        d.tracos.iter().filter(|t| perto(t.0, 0.4)).count(),
        4,
        "{:?}",
        d.tracos
    );
    let grossos: Vec<_> = d.tracos.iter().filter(|t| perto(t.0, 2.0)).collect();
    assert_eq!(grossos.len(), 1, "{:?}", d.tracos);
    // A diagonal vai de (100, 0) a (0, 100) mm: 100 mm em x e 100 mm em y no croqui.
    let (_, x1, y1, x2, y2) = *grossos[0];
    assert!(perto((x1 - x2).abs(), 100.0 * escala), "{:?}", grossos[0]);
    assert!(perto((y1 - y2).abs(), 100.0 * escala), "{:?}", grossos[0]);
}

/// Peça de 699 x 499 mm de corte (chapa de 700 x 500 com fita de 1 mm em C1 e L1, descontada), com
/// um recorte de fita no canto (0, 0) que, em coordenadas de corte, vai de (-1, -1) a (99, -1) e a
/// (-1, 69) mm. Montada à mão com o que `pecas_do_projeto` daria.
fn peca_com_diagonal_com_fita() -> PecaFabricacao {
    let mut p = peca("A-01-01", "Base");
    p.comprimento_corte = mm(699.0);
    p.largura_corte = mm(499.0);
    p.fitas.c1 = fita();
    p.fitas.l1 = fita();
    p.so_tem_chanfro = true;
    p.usinagens = vec![Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(-1.0), mm(-1.0)),
            Ponto2::novo(mm(99.0), mm(-1.0)),
            Ponto2::novo(mm(-1.0), mm(69.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: Some(id::<Material>(9)),
    }];
    p
}

#[test]
fn diagonal_com_fita_no_croqui_sai_grossa_com_o_arredondamento_do_micrometro() {
    // O cruzamento da diagonal sai arredondado ao µm, então o meio do trecho fica a até 2 µm da reta
    // e não exatamente nela. A diagonal tem de sair com traço de 2,0 (hoje sai 0,4).
    let d = desenho(&gerar(&perfil(), &[peca_com_diagonal_com_fita()], false), 0);
    let diagonais: Vec<_> = d
        .tracos
        .iter()
        .filter(|t| (t.1 - t.3).abs() > 1.0 && (t.2 - t.4).abs() > 1.0)
        .collect();
    assert_eq!(diagonais.len(), 1, "{:?}", d.tracos);
    assert!(perto(diagonais[0].0, 2.0), "{:?}", diagonais[0]);
}

#[test]
fn aresta_sem_fita_a_0_1_mm_da_diagonal_com_fita_continua_fina() {
    // Um segundo recorte, sem fita, com a hipotenusa paralela à da diagonal e deslocada 0,07 mm em x
    // e em y (quase 0,1 mm perpendicular). Ele tem de sair fino: o limite de 2 µm não o puxa.
    let mut p = peca_com_diagonal_com_fita();
    p.usinagens.push(Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(-0.93), mm(-0.93)),
            Ponto2::novo(mm(99.07), mm(-0.93)),
            Ponto2::novo(mm(-0.93), mm(69.07)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    });
    let d = desenho(&gerar(&perfil(), &[p], false), 0);
    let diagonais: Vec<_> = d
        .tracos
        .iter()
        .filter(|t| (t.1 - t.3).abs() > 1.0 && (t.2 - t.4).abs() > 1.0)
        .collect();
    assert!(!diagonais.is_empty(), "{:?}", d.tracos);
    assert!(
        diagonais.iter().all(|t| perto(t.0, 0.4)),
        "a aresta sem fita saiu grossa: {:?}",
        d.tracos
    );
}
