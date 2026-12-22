//! Os dois pacotes do acervo (principal e de objetos) lidos como um conjunto, e as regras do pacote de
//! objetos. Cada teste monta pastas temporárias com `acervo.json` e arquivos de verdade.

use std::fs;
use std::path::Path;

use acervo::{Acervos, EstadoDoPacote, Papel, TipoDePacote, sha256_hex};
use serde_json::{Value, json};
use tempfile::TempDir;

const LICENCA_CC0: &str = "texto da CC0-1.0 de teste\n";
const LICENCA_APACHE: &str = "texto da Apache-2.0 de teste\n";

/// Pasta com os textos de licença (que toda pasta de pacote tem) e um `acervo.json` com `manifesto`.
/// Os arquivos `(caminho, bytes)` são gravados e o sha256/tamanho do manifesto deve ser o deles.
fn montar_pacote(pasta: &Path, manifesto: Value, arquivos: &[(&str, &[u8])]) {
    fs::create_dir_all(pasta.join("LICENCAS")).expect("pasta LICENCAS");
    fs::write(pasta.join("LICENCAS/CC0-1.0.txt"), LICENCA_CC0).expect("CC0");
    fs::write(pasta.join("LICENCAS/Apache-2.0.txt"), LICENCA_APACHE).expect("Apache");
    for (caminho, bytes) in arquivos {
        let alvo = pasta.join(caminho);
        fs::create_dir_all(alvo.parent().expect("pai")).expect("pasta do arquivo");
        fs::write(alvo, bytes).expect("arquivo");
    }
    let texto = serde_json::to_string_pretty(&manifesto).expect("json");
    fs::write(pasta.join("acervo.json"), texto).expect("acervo.json");
}

/// Item de objeto como o pacote de objetos o quer: subcategoria, apoio, medida e miniatura.
fn objeto(id: &str, nome: &str, glb: &[u8], com_miniatura: bool) -> Value {
    let codigo = id.split('/').nth(1).expect("codigo");
    let mut arquivos = vec![json!({
        "caminho": format!("objetos/{codigo}.glb"),
        "papel": "objeto",
        "sha256": sha256_hex(glb),
        "bytes": glb.len(),
    })];
    if com_miniatura {
        arquivos.push(json!({
            "caminho": format!("objetos/{codigo}-miniatura.jpg"),
            "papel": "miniatura",
            "sha256": sha256_hex(MINIATURA),
            "bytes": MINIATURA.len(),
        }));
    }
    json!({
        "id": id,
        "revisao": 1,
        "nome": nome,
        "categoria": "objeto",
        "fonte": "Poly Haven",
        "url": format!("https://polyhaven.com/a/{codigo}"),
        "autor": "Autor de teste",
        "licenca": "CC0-1.0",
        "obtido_em": "2026-12-20",
        "arquivos": arquivos,
        "alterado": "sem alteração",
        "subcategoria": "decoracao",
        "apoio": "bancada",
        "medida_mm": [100.0, 100.0, 200.0],
    })
}

/// Item de céu do pacote principal (para ter um item de cada pacote).
fn ceu(id: &str, hdr: &[u8]) -> (Value, Vec<(&'static str, Vec<u8>)>) {
    let codigo = id.split('/').nth(1).expect("codigo");
    let caminho = format!("ceus/{codigo}.hdr");
    let item = json!({
        "id": id,
        "revisao": 1,
        "nome": "Céu de teste",
        "categoria": "ceu",
        "fonte": "Poly Haven",
        "url": format!("https://polyhaven.com/a/{codigo}"),
        "autor": "Autor de teste",
        "licenca": "CC0-1.0",
        "obtido_em": "2026-12-20",
        "arquivos": [{
            "caminho": caminho,
            "papel": "ceu",
            "sha256": sha256_hex(hdr),
            "bytes": hdr.len(),
        }],
        "alterado": "sem alteração",
    });
    (item, vec![("ceu", hdr.to_vec())])
}

/// Miniatura de teste: não precisa ser JPEG de verdade para a conferência de pasta (só tamanho e sha256).
const MINIATURA: &[u8] = b"\xFF\xD8\xFF\xE0miniatura de teste";
/// GLB de teste: cabeçalho `glTF` seguido de bytes quaisquer (a leitura do pacote não decodifica o GLB).
fn glb_de_tamanho(bytes: usize) -> Vec<u8> {
    let mut v = b"glTF".to_vec();
    v.resize(bytes, 7);
    v
}

fn manifesto(versao: &str, itens: Vec<Value>) -> Value {
    json!({ "formato": 1, "versao": versao, "itens": itens })
}

fn pacote_de_objetos(pasta: &Path, itens: Vec<(&str, &str, &[u8], bool)>) {
    let mut lista = Vec::new();
    let mut arquivos: Vec<(String, Vec<u8>)> = Vec::new();
    for (id, nome, glb, miniatura) in itens {
        let codigo = id.split('/').nth(1).expect("codigo").to_string();
        arquivos.push((format!("objetos/{codigo}.glb"), glb.to_vec()));
        if miniatura {
            arquivos.push((
                format!("objetos/{codigo}-miniatura.jpg"),
                MINIATURA.to_vec(),
            ));
        }
        lista.push(objeto(id, nome, glb, miniatura));
    }
    let refs: Vec<(&str, &[u8])> = arquivos
        .iter()
        .map(|(c, b)| (c.as_str(), b.as_slice()))
        .collect();
    montar_pacote(pasta, manifesto("acervo-objetos-v1", lista), &refs);
}

#[test]
fn os_dois_pacotes_viram_um_conjunto_na_ordem_principal_e_objetos() {
    let raiz = TempDir::new().expect("raiz");
    let principal = raiz.path().join("acervo");
    let objetos = raiz.path().join("acervo-objetos");
    let (item_ceu, arquivos_ceu) = ceu("polyhaven/quarry_01", b"#?RADIANCE\nteste\n");
    let refs_ceu: Vec<(&str, &[u8])> = arquivos_ceu
        .iter()
        .map(|(_, b)| ("ceus/quarry_01.hdr", b.as_slice()))
        .collect();
    montar_pacote(
        &principal,
        manifesto("acervo-v1", vec![item_ceu]),
        &refs_ceu,
    );
    let glb = glb_de_tamanho(64);
    pacote_de_objetos(
        &objetos,
        vec![("polyhaven/vaso_01", "Vaso de teste", glb.as_slice(), true)],
    );

    let conjunto = Acervos::abrir(Some(&principal), Some(&objetos));
    assert!(matches!(
        conjunto.estado(TipoDePacote::Principal),
        EstadoDoPacote::Instalado(_)
    ));
    assert!(matches!(
        conjunto.estado(TipoDePacote::Objetos),
        EstadoDoPacote::Instalado(_)
    ));
    let ids: Vec<&str> = conjunto.itens().iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["polyhaven/quarry_01", "polyhaven/vaso_01"]);
    assert_eq!(conjunto.total_de_itens(), 2);
    let do_vaso = conjunto
        .acervo_do_item("polyhaven/vaso_01")
        .expect("o vaso tem pacote");
    assert_eq!(do_vaso.tipo(), TipoDePacote::Objetos);
    assert_eq!(
        conjunto
            .ler_arquivo("polyhaven/vaso_01", Papel::Objeto)
            .expect("lê o GLB do vaso"),
        glb
    );
    assert_eq!(
        conjunto
            .ler_arquivo("polyhaven/vaso_01", Papel::Miniatura)
            .expect("lê a miniatura"),
        MINIATURA
    );
}

#[test]
fn id_repetido_entre_pacotes_vale_o_do_principal() {
    let raiz = TempDir::new().expect("raiz");
    let principal = raiz.path().join("acervo");
    let objetos = raiz.path().join("acervo-objetos");
    let (mut item_ceu, arquivos_ceu) = ceu("polyhaven/vaso_01", b"#?RADIANCE\nteste\n");
    item_ceu["nome"] = json!("Nome do principal");
    let refs: Vec<(&str, &[u8])> = arquivos_ceu
        .iter()
        .map(|(_, b)| ("ceus/vaso_01.hdr", b.as_slice()))
        .collect();
    montar_pacote(&principal, manifesto("acervo-v1", vec![item_ceu]), &refs);
    let glb = glb_de_tamanho(64);
    pacote_de_objetos(
        &objetos,
        vec![("polyhaven/vaso_01", "Nome do objetos", glb.as_slice(), true)],
    );

    let conjunto = Acervos::abrir(Some(&principal), Some(&objetos));
    assert_eq!(
        conjunto.total_de_itens(),
        1,
        "o id repetido aparece uma vez"
    );
    assert_eq!(
        conjunto.item("polyhaven/vaso_01").expect("item").nome,
        "Nome do principal"
    );
    assert_eq!(
        conjunto
            .acervo_do_item("polyhaven/vaso_01")
            .expect("pacote")
            .tipo(),
        TipoDePacote::Principal
    );
}

#[test]
fn principal_estragado_nao_derruba_o_pacote_de_objetos() {
    let raiz = TempDir::new().expect("raiz");
    let principal = raiz.path().join("acervo");
    let objetos = raiz.path().join("acervo-objetos");
    fs::create_dir_all(&principal).expect("pasta");
    fs::write(principal.join("acervo.json"), b"{ nao e json").expect("grava");
    let glb = glb_de_tamanho(64);
    pacote_de_objetos(
        &objetos,
        vec![("polyhaven/vaso_01", "Vaso", glb.as_slice(), true)],
    );

    let conjunto = Acervos::abrir(Some(&principal), Some(&objetos));
    match conjunto.estado(TipoDePacote::Principal) {
        EstadoDoPacote::Estragado(motivo) => {
            assert!(motivo.contains("JSON"), "motivo: {motivo}")
        }
        outro => panic!("o principal devia estar estragado: {outro:?}"),
    }
    assert!(conjunto.instalado(TipoDePacote::Objetos).is_some());
    assert_eq!(conjunto.total_de_itens(), 1);
}

#[test]
fn so_o_pacote_de_objetos_instalado_ja_funciona() {
    let raiz = TempDir::new().expect("raiz");
    let objetos = raiz.path().join("acervo-objetos");
    let glb = glb_de_tamanho(64);
    pacote_de_objetos(
        &objetos,
        vec![("polyhaven/vaso_01", "Vaso", glb.as_slice(), true)],
    );

    let conjunto = Acervos::abrir(None, Some(&objetos));
    assert_eq!(
        conjunto.estado(TipoDePacote::Principal),
        &EstadoDoPacote::Ausente
    );
    assert_eq!(conjunto.total_de_itens(), 1);
    assert!(conjunto.ha_algum_instalado());
}

#[test]
fn objeto_sem_miniatura_no_pacote_de_objetos_e_recusado_com_motivo() {
    let raiz = TempDir::new().expect("raiz");
    let objetos = raiz.path().join("acervo-objetos");
    let glb = glb_de_tamanho(64);
    pacote_de_objetos(
        &objetos,
        vec![("polyhaven/vaso_01", "Vaso", glb.as_slice(), false)],
    );

    let conjunto = Acervos::abrir(None, Some(&objetos));
    match conjunto.estado(TipoDePacote::Objetos) {
        EstadoDoPacote::Estragado(motivo) => assert!(motivo.contains("miniatura"), "{motivo}"),
        outro => panic!("devia estar estragado por falta de miniatura: {outro:?}"),
    }
}

#[test]
fn glb_de_mais_de_3_mib_no_pacote_de_objetos_e_recusado() {
    let raiz = TempDir::new().expect("raiz");
    let objetos = raiz.path().join("acervo-objetos");
    let glb = glb_de_tamanho(3 * 1024 * 1024 + 1);
    pacote_de_objetos(
        &objetos,
        vec![("polyhaven/grande_01", "Grande", glb.as_slice(), true)],
    );

    let conjunto = Acervos::abrir(None, Some(&objetos));
    match conjunto.estado(TipoDePacote::Objetos) {
        EstadoDoPacote::Estragado(motivo) => assert!(motivo.contains("3 MiB"), "{motivo}"),
        outro => panic!("devia estar estragado pelo tamanho do GLB: {outro:?}"),
    }
}

#[test]
fn pacote_de_outro_tipo_na_pasta_errada_e_estragado() {
    let raiz = TempDir::new().expect("raiz");
    let objetos = raiz.path().join("acervo-objetos");
    let glb = glb_de_tamanho(64);
    pacote_de_objetos(
        &objetos,
        vec![("polyhaven/vaso_01", "Vaso", glb.as_slice(), true)],
    );

    // A pasta de objetos entregue como se fosse o principal.
    let conjunto = Acervos::abrir(Some(&objetos), None);
    match conjunto.estado(TipoDePacote::Principal) {
        EstadoDoPacote::Estragado(motivo) => {
            assert!(motivo.contains("deveria trazer"), "{motivo}")
        }
        outro => panic!("devia estar estragado por tipo: {outro:?}"),
    }
    assert_eq!(conjunto.total_de_itens(), 0);
}

#[test]
fn objetos_do_pacote_principal_continuam_valendo_sem_miniatura() {
    let raiz = TempDir::new().expect("raiz");
    let principal = raiz.path().join("acervo");
    let glb = glb_de_tamanho(64);
    // Um objeto sem subcategoria, sem medida e sem miniatura é válido no principal (como hoje).
    let mut item = objeto("polyhaven/decor_01", "Decoração", &glb, false);
    item.as_object_mut().expect("objeto").remove("apoio");
    item.as_object_mut().expect("objeto").remove("medida_mm");
    item.as_object_mut().expect("objeto").remove("subcategoria");
    montar_pacote(
        &principal,
        manifesto("acervo-v1", vec![item]),
        &[("objetos/decor_01.glb", glb.as_slice())],
    );

    let conjunto = Acervos::abrir(Some(&principal), None);
    assert!(
        conjunto.instalado(TipoDePacote::Principal).is_some(),
        "{:?}",
        conjunto.estado(TipoDePacote::Principal)
    );
}
