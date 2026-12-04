//! Etiquetas em PDF: estrutura, conteúdo e travas. Ouro em `tests/dados/etiquetas.pdf`
//! (regravado junto com os outros por `REGRAVAR_OURO=1 cargo test -p fabricacao --test ouro`).

mod comum;

use std::collections::BTreeSet;

use comum::leitor_pdf::{Lido, ler};
use fabricacao::para_testes::etiquetas_pdf;
use fabricacao::perfil::FormatoEtiqueta;
use fabricacao::{
    FitaDaBorda, FitasDaPeca, PecaFabricacao, Perfil, exportar, pecas_do_projeto, perfis_de_fabrica,
};
use modelo::{Face, Id, Material, Medida, OrigemUsinagem, Usinagem, Uuid, Veio};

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
        numero_movel: 1,
        nome_ambiente: "Cozinha".into(),
        nome_movel: "Balcão".into(),
        nome: nome.into(),
        chave: None,
        material: id(4),
        espessura: mm(18.0),
        comprimento_final: mm(764.0),
        largura_final: mm(562.0),
        comprimento_corte: mm(762.0),
        largura_corte: mm(560.0),
        fitas: FitasDaPeca::default(),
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
