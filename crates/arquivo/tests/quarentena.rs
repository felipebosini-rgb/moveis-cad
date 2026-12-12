//! Testes da etapa Q4 no pacote `arquivo`:
//! - laudo citado ausente no ZIP abre sem erro;
//! - laudo sem citação não é gravado e é solto ao salvar;
//! - recurso original sem citação some ao salvar, com citação fica;
//! - arquivo hostil com 1 milhão + 1 partes em quarentena é recusado sem pânico.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::sync::Arc;

use arquivo::*;
use comum::*;
use modelo::{ChaveDoLaudo, Id, ObjetoMalha, Recurso, Uuid};

fn fixo<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

#[test]
fn laudo_citado_ausente_no_zip_abre_sem_erro() {
    let projeto = projeto_completo_v17();
    let mut recursos = BTreeMap::new();
    recursos.insert(
        "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.png".to_owned(),
        b"test".to_vec(),
    );
    recursos.insert(
        "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb".to_owned(),
        b"test2".to_vec(),
    );
    recursos.insert(
        "0682c5f2076f099c34cfdd15a9e063849ed437a49677e6fcc5b4198c76575be5.glb".to_owned(),
        b"original".to_vec(),
    );

    // Monta pacote sem nenhum arquivo em laudos/ apesar de a malha citar um laudo.
    let entradas = montar_entradas(
        &manifesto_fixo(),
        &projeto,
        None,
        &recursos,
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(entradas.iter().all(|e| !e.nome.starts_with(PASTA_LAUDOS)));

    let mut zip_bytes = Cursor::new(Vec::new());
    ConteinerZip.escrever(&entradas, &mut zip_bytes).unwrap();
    let lidas = ConteinerZip
        .ler(
            &mut Cursor::new(zip_bytes.into_inner()),
            &Limites::default(),
        )
        .unwrap();

    let pacote = Pacote::de_entradas(lidas, &Limites::default())
        .expect("laudo ausente no ZIP não pode impedir a abertura");
    assert!(pacote.laudos.is_empty());
    assert_eq!(
        pacote.laudos_ausentes(),
        vec!["60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752-1000-v1.json"]
    );
}

#[test]
fn laudo_sem_citacao_nao_e_gravado_e_e_solto_ao_salvar() {
    let pasta = PastaTemp::nova("laudo-orfao");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("projeto.axarq");
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = Arc::new(ConteinerZip);

    let projeto = projeto_completo_v17();
    let mut doc = Documento::novo(&projeto, cfg.clone()).unwrap();
    doc.adicionar_recurso(b"test".to_vec(), "png", "carvalho.png")
        .unwrap();
    doc.adicionar_recurso(b"test2".to_vec(), "glb", "geladeira.skp")
        .unwrap();
    doc.adicionar_recurso(b"original".to_vec(), "glb", "geladeira-original.glb")
        .unwrap();

    let chave_citada = projeto
        .obter(fixo::<ObjetoMalha>(0x3c))
        .unwrap()
        .laudo
        .clone()
        .unwrap();
    let chave_orfa = ChaveDoLaudo {
        hash_recurso: "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff".into(),
        mm_por_unidade: 1000.0,
        versao_regras: 1,
    };
    doc.adicionar_laudo(&chave_citada, br#"{"decisao":"quarentena"}"#.to_vec());
    doc.adicionar_laudo(&chave_orfa, br#"{"decisao":"limpo"}"#.to_vec());

    doc.salvar_como(&caminho, &projeto).unwrap();
    assert!(doc.laudos().contains_key(&chave_citada.nome_arquivo()));
    assert!(!doc.laudos().contains_key(&chave_orfa.nome_arquivo()));
    doc.fechar().unwrap();

    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerZip
        .ler(&mut Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let nomes_laudos: Vec<&str> = entradas
        .iter()
        .filter(|e| e.nome.starts_with(PASTA_LAUDOS))
        .map(|e| e.nome.as_str())
        .collect();
    assert_eq!(
        nomes_laudos,
        vec![format!("{PASTA_LAUDOS}{}", chave_citada.nome_arquivo())]
    );
}

#[test]
fn recurso_original_com_citacao_fica_e_sem_citacao_some_ao_salvar() {
    let pasta = PastaTemp::nova("rec-original");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("projeto.axarq");
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = Arc::new(ConteinerZip);

    let mut projeto = projeto_completo_v17();
    let mut doc = Documento::novo(&projeto, cfg.clone()).unwrap();
    doc.adicionar_recurso(b"test".to_vec(), "png", "carvalho.png")
        .unwrap();
    doc.adicionar_recurso(b"test2".to_vec(), "glb", "geladeira.skp")
        .unwrap();
    let rec_orig = doc
        .adicionar_recurso(b"original".to_vec(), "glb", "geladeira-original.glb")
        .unwrap();
    let nome_orig = nome_do_recurso(&rec_orig);

    // 1. Com citação em recurso_original: fica no ZIP.
    doc.salvar_como(&caminho, &projeto).unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerZip
        .ler(&mut Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    assert!(
        entradas
            .iter()
            .any(|e| e.nome == format!("{PASTA_RECURSOS}{nome_orig}")),
        "recurso_original citado precisa ficar no ZIP"
    );

    // 2. Removendo a citação e o recurso da tabela: some do ZIP e da memória ao salvar.
    let id_orig: Id<Recurso> = fixo(0x04);
    projeto
        .transacao("remover recurso original", |tx| {
            tx.alterar(fixo::<ObjetoMalha>(0x3c), |m| {
                m.recurso_original = None;
            })?;
            tx.remover(id_orig)?;
            Ok(())
        })
        .unwrap();
    doc.salvar(&projeto).unwrap();
    assert!(!doc.recursos().contains_key(&nome_orig));
    doc.fechar().unwrap();

    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerZip
        .ler(&mut Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    assert!(
        entradas
            .iter()
            .all(|e| e.nome != format!("{PASTA_RECURSOS}{nome_orig}")),
        "recurso_original sem citação precisa sumir do ZIP"
    );
}

#[test]
fn arquivo_hostil_com_um_milhao_e_uma_partes_em_quarentena_e_recusado_no_pacote() {
    let projeto = projeto_completo_v17();
    let mut entradas = montar_entradas(
        &manifesto_fixo(),
        &projeto,
        None,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();
    let proj_entry = entradas
        .iter_mut()
        .find(|e| e.nome == NOME_PROJETO)
        .unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&proj_entry.bytes).unwrap();

    // Injeta 1_000_001 partes em quarentena no JSON do objeto de malha.
    let mut partes = Vec::with_capacity(1_000_001);
    for i in 0..1_000_001usize {
        partes.push(serde_json::json!({ "no": i / 1000, "corpo": i % 1000 }));
    }
    let id_str = fixo::<ObjetoMalha>(0x3c).to_string();
    v["malhas"][&id_str]["partes_em_quarentena"] = serde_json::Value::Array(partes);
    proj_entry.bytes = serde_json::to_vec(&v).unwrap();

    let err = Pacote::de_entradas(entradas, &Limites::default())
        .expect_err("arquivo hostil precisa ser recusado com erro claro, sem pânico");
    assert!(
        matches!(
            err,
            ErroPacote::ProjetoInvalido { .. } | ErroPacote::EntradaGrande { .. }
        ),
        "erro inesperado: {err:?}"
    );
}
