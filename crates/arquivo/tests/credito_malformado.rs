//! Crédito malformado no arquivo, de ponta a ponta (CC-BY 4.0): um `.axarq` com o crédito de um objeto
//! estragado (texto gigante, caractere de controle, link que não é https, campo que não é texto, crédito
//! que não é um objeto) abre sem erro, o programa lê o que dá, e ao salvar regrava a versão limpa.
//! Dado de fora nunca impede abrir o projeto.

mod comum;

use std::fs;

use arquivo::*;
use comum::*;
use modelo::{Id, LIMITE_TEXTO_DO_CREDITO, ObjetoMalha, Uuid, VERSAO_FORMATO};
use serde_json::{Value, json};

/// O objeto de malha do exemplo v26 que leva o crédito (ver `formato_v26.rs`).
fn id_do_objeto() -> Id<ObjetoMalha> {
    Id::de_uuid(Uuid::from_u128(0x3c))
}

const CHAVE_DO_OBJETO: &str = "00000000-0000-0000-0000-00000000003c";

/// As entradas do exemplo v26 (o arquivo real, que não é regravado), com o crédito do objeto trocado
/// por `credito` no `projeto.json`.
fn arquivo_com_credito(credito: Value) -> Vec<Entrada> {
    let bytes = fs::read(dados("exemplo-v26.axarq")).expect("o exemplo v26 existe");
    let mut entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v26 abre");
    let projeto = entradas
        .iter_mut()
        .find(|e| e.nome == "projeto.json")
        .expect("o exemplo tem projeto.json");
    let mut v: Value = serde_json::from_slice(&projeto.bytes).expect("projeto.json é JSON");
    v["malhas"][CHAVE_DO_OBJETO]["credito"] = credito;
    projeto.bytes = serde_json::to_vec_pretty(&v).unwrap();
    entradas
}

/// Abre o arquivo (gravado numa pasta temporária) e devolve o aberto.
fn abrir(entradas: &[Entrada], nome: &str) -> (PastaTemp, Aberto, std::path::PathBuf) {
    let pasta = PastaTemp::nova(nome);
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("arquivo.axarq");
    fs::write(&caminho, em_bytes(entradas)).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).expect("abre sem erro"));
    (pasta, a, caminho)
}

fn credito_do_objeto(projeto: &modelo::Projeto) -> Option<modelo::CreditoDoObjeto> {
    projeto
        .malhas()
        .obter(id_do_objeto())
        .and_then(|m| m.credito.clone())
}

#[test]
fn credito_estragado_abre_le_o_que_da_e_regrava_limpo() {
    let estragado = json!({
        "titulo": "a".repeat(1000),
        "autor": "Ma\u{0007}ria\u{0000} Teste",
        "url": "http://exemplo.org/obra",
        "licenca": "CC-BY-4.0",
        "alterado": "redimensionada",
        "fonte": "Acervo de exemplo",
    });
    let (_pasta, mut a, caminho) = abrir(&arquivo_com_credito(estragado), "estragado");

    // Abrir uma versão anterior avisa uma vez; o crédito é só dado de fora.
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 26, programa }] if *programa == VERSAO_FORMATO
        ),
        "{:?}",
        a.avisos
    );
    let lido = credito_do_objeto(&a.projeto).expect("o crédito continua no objeto");
    assert_eq!(lido.titulo.chars().count(), LIMITE_TEXTO_DO_CREDITO);
    assert_eq!(lido.autor, "Maria Teste");
    assert_eq!(lido.url, "http://exemplo.org/obra", "http fica como texto");
    assert_eq!(lido.licenca, "CC-BY-4.0");

    // Ao salvar, a versão limpa é o que vai para o arquivo; abrir de novo dá o mesmo crédito.
    a.documento.salvar(&a.projeto).expect("salva sem erro");
    let bytes = fs::read(&caminho).unwrap();
    let relido = Pacote::de_entradas(
        ConteinerDeTeste
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap(),
        &Limites::default(),
    )
    .expect("o arquivo regravado abre");
    assert_eq!(credito_do_objeto(&relido.projeto), Some(lido));
}

#[test]
fn credito_que_nao_e_um_objeto_nao_impede_abrir_e_some_ao_salvar() {
    for ruim in [
        json!("isto não é um crédito"),
        json!(42),
        json!(null),
        json!(["titulo", "autor"]),
        json!({"licenca": "CC-BY-4.0", "alterado": "só a licença"}),
    ] {
        let (_pasta, mut a, caminho) = abrir(&arquivo_com_credito(ruim.clone()), "ruim");
        assert_eq!(
            credito_do_objeto(&a.projeto),
            None,
            "credito {ruim} vira None"
        );
        a.documento.salvar(&a.projeto).expect("salva sem erro");
        let bytes = fs::read(&caminho).unwrap();
        let entradas = ConteinerDeTeste
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap();
        let projeto = entradas
            .iter()
            .find(|e| e.nome == "projeto.json")
            .expect("projeto.json");
        let v: Value = serde_json::from_slice(&projeto.bytes).unwrap();
        assert!(
            v["malhas"][CHAVE_DO_OBJETO].get("credito").is_none(),
            "crédito inválido não é gravado de volta"
        );
    }
}

#[test]
fn credito_valido_no_arquivo_sobrevive_ida_e_volta() {
    let valido = json!({
        "titulo": "Geladeira de teste (original)",
        "autor": "Autora de Teste",
        "url": "https://exemplo.org/obras/geladeira",
        "licenca": "CC-BY-4.0",
        "alterado": "redimensionada e sem a porta",
        "fonte": "Acervo de exemplo",
    });
    let (_pasta, mut a, caminho) = abrir(&arquivo_com_credito(valido.clone()), "valido");
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 26, programa }] if *programa == VERSAO_FORMATO
        ),
        "{:?}",
        a.avisos
    );
    let antes = credito_do_objeto(&a.projeto).expect("crédito lido");
    assert_eq!(antes.url, "https://exemplo.org/obras/geladeira");
    a.documento.salvar(&a.projeto).expect("salva");
    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerDeTeste
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let projeto = entradas
        .iter()
        .find(|e| e.nome == "projeto.json")
        .expect("projeto.json");
    let v: Value = serde_json::from_slice(&projeto.bytes).unwrap();
    assert_eq!(v["malhas"][CHAVE_DO_OBJETO]["credito"], valido);
}

/// Crédito com campo faltando ou que não é texto, texto de direção e url enorme: o crédito que sobra
/// abre e regrava, o que não é texto vira vazio, a url acima do teto não vira link, e o `alterado` de 600
/// caracteres do licenciador não é cortado.
#[test]
fn credito_com_campos_faltando_ou_de_outro_tipo_fica_o_que_sobra_e_regrava() {
    let quase_completo = json!({
        "titulo": "Cadeira CC\u{202E}0.4 \u{200B}YB",
        "autor": 7,
        "url": format!("https://exemplo.org/{}", "a".repeat(2100)),
        "licenca": "CC BY 4.0",
        "alterado": "a".repeat(600),
        "aviso": "Copyright 2026 Maria de Teste. Sem garantias.",
    });
    let (_pasta, mut a, caminho) = abrir(&arquivo_com_credito(quase_completo), "quase");
    let lido = credito_do_objeto(&a.projeto).expect("o título sobra: o crédito fica");
    assert_eq!(
        lido.titulo, "Cadeira CC0.4 YB",
        "direção e largura zero saem"
    );
    assert_eq!(lido.autor, "", "autor que não é texto vira vazio");
    assert_eq!(lido.fonte, "", "fonte ausente vira vazia");
    assert_eq!(lido.url, "", "url acima do teto vira vazia, não cortada");
    assert_eq!(lido.licenca, "CC BY 4.0", "a licença como veio");
    assert_eq!(
        lido.alterado.chars().count(),
        600,
        "o licenciador não é cortado"
    );
    assert_eq!(
        lido.aviso.as_deref(),
        Some("Copyright 2026 Maria de Teste. Sem garantias.")
    );

    a.documento.salvar(&a.projeto).expect("salva sem erro");
    let bytes = fs::read(&caminho).unwrap();
    let relido = Pacote::de_entradas(
        ConteinerDeTeste
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap(),
        &Limites::default(),
    )
    .expect("o arquivo regravado abre");
    assert_eq!(credito_do_objeto(&relido.projeto), Some(lido));
}
