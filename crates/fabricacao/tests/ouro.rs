//! Arquivos de ouro: o mesmo projeto e o mesmo perfil geram sempre os mesmos bytes.
//!
//! Os arquivos ficam em `tests/dados/`. Para regravar (e explicar no PR por quê):
//! `REGRAVAR_OURO=1 cargo test -p fabricacao --test ouro`.

mod comum;

use std::collections::BTreeSet;
use std::path::PathBuf;

use fabricacao::perfil::{Codificacao, FitaComo, MedidaEnviada, SeparadorColunas};
use fabricacao::{
    ErroExportacao, Exportacao, Perfil, chave_do_aviso, exportar, perfis_de_fabrica, sha256_hex,
};

const DATA: &str = "2026-12-04";

/// SHA-256 de `tests/dados/orcamento.csv`.
///
/// Este arquivo é copiado para marcenaria-app/tools/fixtures/axiordos-orcamento.csv e lido por
/// tools/teste-contrato-axiordos.js; se mudar, atualize lá também.
const SHA256_DO_ORCAMENTO: &str =
    "2ee559e61401ccc7899048ca8c2a26747c2308ab62a2b9c68db932e8761de884";

fn perfil_opencutlist() -> Perfil {
    let p = perfis_de_fabrica().remove(0);
    assert_eq!(p.identificacao.nome, "Lista OpenCutList");
    p
}

fn exportar_exemplo(perfil: &Perfil) -> Exportacao {
    let e = comum::exemplo();
    exportar(&e.projeto, perfil, DATA, &BTreeSet::new()).unwrap_or_else(|erro| match erro {
        ErroExportacao::Bloqueada {
            erros,
            avisos_pendentes,
        } => panic!("bloqueada: erros {erros:#?} avisos {avisos_pendentes:#?}"),
        outro => panic!("{outro}"),
    })
}

fn caminho_do_ouro(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("dados")
        .join(nome)
}

fn conferir_com_o_ouro(nome: &str, bytes: &[u8]) {
    let caminho = caminho_do_ouro(nome);
    if std::env::var_os("REGRAVAR_OURO").is_some_and(|v| v == "1") {
        std::fs::write(&caminho, bytes).expect("regravar ouro");
        return;
    }
    let ouro = std::fs::read(&caminho).unwrap_or_else(|e| panic!("sem ouro {nome}: {e}"));
    assert!(
        ouro == bytes,
        "{nome} difere do ouro.\n--- ouro ---\n{}\n--- gerado ---\n{}",
        String::from_utf8_lossy(&ouro),
        String::from_utf8_lossy(bytes)
    );
}

#[test]
fn arquivos_de_ouro() {
    let e = exportar_exemplo(&perfil_opencutlist());
    assert_eq!(
        e.arquivos.keys().map(String::as_str).collect::<Vec<_>>(),
        ["etiquetas.pdf", "lista.csv", "orcamento.csv", "resumo.txt"]
    );
    for (nome, bytes) in &e.arquivos {
        conferir_com_o_ouro(nome, bytes);
    }
}

#[test]
fn mesmas_entradas_mesmos_bytes() {
    let e = comum::exemplo();
    let perfil = perfil_opencutlist();
    let a = exportar(&e.projeto, &perfil, DATA, &BTreeSet::new()).expect("a");
    let b = exportar(&e.projeto, &perfil, DATA, &BTreeSet::new()).expect("b");
    assert_eq!(a, b);
    // E um projeto montado de novo (outros identificadores) dá os mesmos arquivos.
    let c = exportar_exemplo(&perfil);
    assert_eq!(a.arquivos, c.arquivos);
}

#[test]
fn sha256_do_orcamento_de_ouro_fixo() {
    let bytes = std::fs::read(caminho_do_ouro("orcamento.csv")).expect("ouro do orçamento");
    assert_eq!(
        sha256_hex(&bytes),
        SHA256_DO_ORCAMENTO,
        "orcamento.csv mudou: copie para marcenaria-app/tools/fixtures/axiordos-orcamento.csv e atualize a constante"
    );
}

fn linhas(bytes: &[u8]) -> Vec<String> {
    let texto = String::from_utf8(bytes.to_vec()).expect("utf-8");
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    texto.split("\r\n").map(str::to_owned).collect()
}

#[test]
fn lista_segue_o_perfil() {
    let mut p = perfil_opencutlist();
    p.lista.separador = SeparadorColunas::Tabulacao;
    p.lista.codificacao = Codificacao::Utf8;
    p.lista.agrupar_iguais = false;
    p.medidas.medida_enviada = MedidaEnviada::Final;
    p.medidas.casas_decimais = 2;
    p.medidas.separador_decimal = fabricacao::perfil::SeparadorDecimal::Ponto;
    p.medidas.escrever_unidade = true;
    p.lista.fita_como = FitaComo::Simbolo;
    let e = exportar_exemplo(&p);
    let lista = &e.arquivos["lista.csv"];
    assert_ne!(&lista[..3], &[0xEF, 0xBB, 0xBF], "sem BOM");
    let l = linhas(lista);
    // cabeçalho + 10 peças (sem agrupar) + 5 ferragens + linha vazia depois do último CRLF
    assert_eq!(l.len(), 1 + 10 + 5 + 1);
    assert!(l[0].starts_with("Número\tNome\tQuantidade\t"));
    let base: Vec<&str> = l
        .iter()
        .map(String::as_str)
        .find(|x| x.contains("\tBase\t"))
        .expect("base")
        .split('\t')
        .collect();
    assert_eq!(base[3], "563.00 mm", "de corte continua de corte");
    assert_eq!(base[6], "564.00 mm", "Comprimento = enviada (final)");
    assert_eq!(base[11], "X", "símbolo na borda ymin");
    // as colunas do orçamento não mudam com o perfil
    assert_eq!(
        e.arquivos["orcamento.csv"],
        exportar_exemplo(&perfil_opencutlist()).arquivos["orcamento.csv"]
    );
}

#[test]
fn material_e_fita_pelo_codigo_externo_do_perfil() {
    let mut e = comum::exemplo();
    let mut p = perfil_opencutlist();
    p.identificacao.sistema_codigo_externo = Some("fornecedor x".to_owned());
    p.lista.fita_como = FitaComo::Codigo;
    let (mdf, fita) = (e.mdf18, e.fita1);
    e.projeto
        .transacao("códigos", |tx| {
            tx.alterar(mdf, |m: &mut modelo::Material| {
                m.codigos_externos
                    .insert("fornecedor x".into(), "MDF-BR-18".into());
            })?;
            tx.alterar(fita, |m: &mut modelo::Material| {
                m.codigos_externos
                    .insert("fornecedor x".into(), "FT-BR-1".into());
            })
        })
        .expect("alterar");
    // FB007 avisa dos materiais sem código: aceita tudo para exportar.
    let r = exportar(&e.projeto, &p, DATA, &BTreeSet::new());
    let Err(ErroExportacao::Bloqueada {
        avisos_pendentes, ..
    }) = r
    else {
        panic!("esperava aviso FB007 pendente: {r:?}");
    };
    assert!(avisos_pendentes.iter().all(|v| v.codigo == "FB007"));
    let aceitos: BTreeSet<String> = avisos_pendentes.iter().map(chave_do_aviso).collect();
    let ok = exportar(&e.projeto, &p, DATA, &aceitos).expect("com ciente");
    let texto = String::from_utf8(ok.arquivos["lista.csv"].clone()).expect("utf-8");
    assert!(
        texto.contains(";MDF-BR-18;Chapa;Cozinha;FT-BR-1;"),
        "{texto}"
    );
    // quem não tem código sai pelo nome
    assert!(texto.contains(";MDF Branco 15;"));
    // os avisos aceitos ficam no resumo
    let resumo = String::from_utf8(ok.arquivos["resumo.txt"].clone()).expect("utf-8");
    assert!(resumo.contains("Avisos aceitos: "), "{resumo}");
    assert!(resumo.contains("FB007"), "{resumo}");
    // o orçamento é fixo: sempre pelo nome do catálogo
    assert!(String::from_utf8_lossy(&ok.arquivos["orcamento.csv"]).contains(";MDF Branco 18;"));
}

#[test]
fn campo_com_separador_e_aspas_sai_escapado() {
    let e = exportar_exemplo(&perfil_opencutlist());
    let texto = String::from_utf8(e.arquivos["lista.csv"].clone()).expect("utf-8");
    assert!(
        texto.contains("\"Frente; gaveta \"\"grande\"\"\";"),
        "{texto}"
    );
    assert!(texto.starts_with('\u{feff}'));
    assert!(texto.ends_with("\r\n"));
}

#[test]
fn orcamento_sai_mesmo_sem_a_lista_ligada() {
    let mut p = perfil_opencutlist();
    p.identificacao.saidas.lista = false;
    let e = exportar_exemplo(&p);
    assert!(!e.arquivos.contains_key("lista.csv"));
    assert!(e.arquivos.contains_key("orcamento.csv"));
    p.identificacao.saidas.orcamento = false;
    p.identificacao.saidas.etiquetas = false;
    let e = exportar_exemplo(&p);
    assert_eq!(e.arquivos.keys().collect::<Vec<_>>(), ["resumo.txt"]);
}

fn perfil_com_plano() -> Perfil {
    let mut p = perfil_opencutlist();
    p.identificacao.saidas.plano = true;
    p
}

#[test]
fn plano_de_ouro() {
    let e = exportar_exemplo(&perfil_com_plano());
    assert!(e.geradas.plano);
    assert_eq!(e.erro_plano, None);
    let pdf = &e.arquivos["plano.pdf"];
    let lido = comum::leitor_pdf::ler(pdf);
    // Resumo + uma página por chapa inteira.
    let resumo = String::from_utf8(e.arquivos["resumo.txt"].clone()).expect("utf-8");
    let chapas: usize = resumo
        .lines()
        .find_map(|l| l.strip_prefix("Plano de corte: "))
        .and_then(|l| l.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("resumo sem plano: {resumo}"));
    assert_eq!(lido.paginas, 1 + chapas);
    // O plano entra no SHA-256 do resumo.
    assert!(
        resumo.contains(&format!("{}  plano.pdf", sha256_hex(pdf))),
        "{resumo}"
    );
    conferir_com_o_ouro("plano.pdf", pdf);
    // Mesmos bytes duas vezes.
    assert_eq!(e.arquivos, exportar_exemplo(&perfil_com_plano()).arquivos);
}

#[test]
fn plano_desligado_nao_sai_e_nao_muda_o_resto() {
    let sem = exportar_exemplo(&perfil_opencutlist());
    assert!(!sem.arquivos.contains_key("plano.pdf"));
    assert!(!sem.geradas.plano);
    let com = exportar_exemplo(&perfil_com_plano());
    for nome in ["lista.csv", "orcamento.csv", "etiquetas.pdf"] {
        assert_eq!(sem.arquivos[nome], com.arquivos[nome], "{nome}");
    }
}

#[test]
fn plano_nao_depende_da_usinagem() {
    // Perfil de DXF + plano: FB009 (furação não conferida) bloqueia o DXF, não o plano.
    let mut p = perfil_com_plano();
    p.identificacao.saidas.dxf = true;
    let e = exportar_exemplo(&p);
    assert!(e.geradas.plano, "{:?}", e.geradas);
    assert!(e.arquivos.contains_key("plano.pdf"));
}
