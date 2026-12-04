//! Leitura de arquivos `.gltf` (JSON) com buffers externos ou embutidos por `data:`.

mod gltf_comum;
use gltf_comum::*;

use importador::gltf::{ler_glb_com_recursos, ler_gltf};
use importador::recursos::{ErroRecurso, RecursosDaPasta, RecursosEmMemoria, SemRecursos};
use importador::{Formato, ler_arquivo, ler_bytes};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Documento com um painel 600 x 400 x 18 mm num nó.
fn doc_painel() -> Doc {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 400.0, 18.0);
    let n = doc.no(json!({"mesh": m, "name": "painel"}));
    doc.raizes(&[n]);
    doc
}

fn ler_com(json: &[u8], recursos: &RecursosEmMemoria) -> Result<Cena, ErroGltf> {
    ler_gltf(json, recursos, &Opcoes::default())
}

fn erro_de(json: &[u8], recursos: &RecursosEmMemoria) -> ErroGltf {
    ler_com(json, recursos).expect_err("a leitura deveria falhar")
}

/// Pasta temporária com nome único, apagada no fim.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Self {
        let caminho = std::env::temp_dir().join(format!(
            "importador_gltf_pasta_{}_{nome}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&caminho);
        std::fs::create_dir_all(&caminho).expect("criar a pasta de teste");
        Self(caminho)
    }

    fn caminho(&self) -> &Path {
        &self.0
    }

    fn escrever(&self, nome: &str, bytes: &[u8]) -> PathBuf {
        let destino = self.0.join(nome);
        if let Some(pai) = destino.parent() {
            std::fs::create_dir_all(pai).expect("criar subpasta");
        }
        std::fs::write(&destino, bytes).expect("escrever arquivo de teste");
        destino
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Codificador base64 do teste (independente do decodificador do pacote).
fn base64(bytes: &[u8], com_preenchimento: bool) -> String {
    let mut saida = String::new();
    for grupo in bytes.chunks(3) {
        let b = [
            grupo[0],
            grupo.get(1).copied().unwrap_or(0),
            grupo.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let letras = grupo.len() + 1;
        for i in 0..4 {
            if i < letras {
                saida.push(ALFABETO[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else if com_preenchimento {
                saida.push('=');
            }
        }
    }
    saida
}

fn uri_data(bin: &[u8], com_preenchimento: bool) -> String {
    format!(
        "data:application/octet-stream;base64,{}",
        base64(bin, com_preenchimento)
    )
}

fn como_glb(mut cena: Cena) -> Cena {
    cena.formato = Formato::Glb;
    cena
}

// ---------------------------------------------------------------------------
// Equivalência com o .glb
// ---------------------------------------------------------------------------

#[test]
fn o_mesmo_painel_como_glb_e_como_gltf_com_bin_da_cena_igual() {
    let glb = doc_painel().glb();
    let da_glb = ler_glb(&glb, &Opcoes::default()).expect("glb");

    let (json, bin) = doc_painel().gltf("painel.bin");
    let recursos = RecursosEmMemoria::novo().com("painel.bin", bin);
    let da_gltf = ler_com(&json, &recursos).expect("gltf");

    assert_eq!(da_glb.formato, Formato::Glb);
    assert_eq!(da_gltf.formato, Formato::Gltf);
    assert_eq!(como_glb(da_glb.clone()), como_glb(da_gltf));
    let candidata = da_glb.nos[0].candidata.as_ref().expect("candidata");
    assert_medidas(candidata, [600.0, 400.0, 18.0], 1e-3);
}

#[test]
fn json_com_bom_utf8_e_aceito() {
    let (json, bin) = doc_painel().gltf("p.bin");
    let mut com_bom = vec![0xEF, 0xBB, 0xBF];
    com_bom.extend(json);
    let cena = ler_com(&com_bom, &RecursosEmMemoria::novo().com("p.bin", bin)).expect("gltf");
    assert!(cena.nos[0].candidata.is_some());
}

#[test]
fn ler_bytes_com_formato_gltf_usa_os_recursos() {
    let (json, bin) = doc_painel().gltf("p.bin");
    let recursos = RecursosEmMemoria::novo().com("p.bin", bin);
    let cena = ler_bytes(Formato::Gltf, &json, &recursos, &Opcoes::default()).expect("gltf");
    assert_eq!(cena.formato, Formato::Gltf);
    assert!(cena.nos[0].candidata.is_some());
}

// ---------------------------------------------------------------------------
// data: base64
// ---------------------------------------------------------------------------

#[test]
fn data_base64_com_e_sem_preenchimento() {
    let referencia = doc_painel().glb();
    let referencia = ler_glb(&referencia, &Opcoes::default()).expect("glb");
    for com_preenchimento in [true, false] {
        let mut doc = doc_painel();
        let uri = uri_data(&doc.bin, com_preenchimento);
        let (json, _) = doc.gltf(&uri);
        let cena = ler_com(&json, &RecursosEmMemoria::novo()).expect("gltf com data:");
        assert_eq!(
            como_glb(cena),
            como_glb(referencia.clone()),
            "preenchimento: {com_preenchimento}"
        );
    }
}

#[test]
fn data_com_tamanhos_de_resto_diferentes() {
    // O buffer tem 0, 1 e 2 bytes a mais: cobre os três finais possíveis do base64.
    for extra in 0..3usize {
        let mut doc = doc_painel();
        doc.bin.extend(std::iter::repeat_n(7u8, extra));
        for com_preenchimento in [true, false] {
            let uri = uri_data(&doc.bin, com_preenchimento);
            let (json, _) = doc.gltf(&uri);
            let cena = ler_com(&json, &RecursosEmMemoria::novo()).expect("gltf com data:");
            assert!(cena.nos[0].candidata.is_some(), "extra {extra}");
        }
    }
}

#[test]
fn base64_invalido_e_recusado() {
    let bom = base64(&doc_painel().bin, true);
    let casos = [
        format!("data:application/octet-stream;base64,{bom}!"),
        format!(
            "data:application/octet-stream;base64,{} {}",
            &bom[..8],
            &bom[8..]
        ),
        format!(
            "data:application/octet-stream;base64,{}",
            bom.replace('A', "-")
        ),
        // Preenchimento no meio.
        format!("data:application/octet-stream;base64,AA==AAAA{}", &bom[..8]),
        // Resto de um caractere só (impossível).
        "data:application/octet-stream;base64,AAAAA".to_string(),
        // Com preenchimento, mas de tamanho que não é múltiplo de 4.
        "data:application/octet-stream;base64,AAA==".to_string(),
        // Sem a marca base64.
        "data:application/octet-stream,AAAA".to_string(),
        // Sem vírgula.
        "data:application/octet-stream;base64".to_string(),
    ];
    for uri in casos {
        let (json, _) = doc_painel().gltf(&uri);
        match erro_de(&json, &RecursosEmMemoria::novo()) {
            ErroGltf::UriInvalida { buffer: 0, .. } => {}
            outro => panic!("uri {uri:?}: erro inesperado {outro:?}"),
        }
    }
}

#[test]
fn data_maior_que_o_buffer_e_aceito_e_menor_e_erro() {
    let mut doc = doc_painel();
    let mut maior = doc.bin.clone();
    maior.extend([0u8; 16]);
    let uri = uri_data(&maior, true);
    let (json, _) = doc.gltf(&uri);
    assert!(ler_com(&json, &RecursosEmMemoria::novo()).is_ok());

    let mut doc = doc_painel();
    let menor = doc.bin[..doc.bin.len() - 4].to_vec();
    let uri = uri_data(&menor, true);
    let (json, _) = doc.gltf(&uri);
    assert!(matches!(
        erro_de(&json, &RecursosEmMemoria::novo()),
        ErroGltf::TamanhoInconsistente(_)
    ));
}

// ---------------------------------------------------------------------------
// Caminhos
// ---------------------------------------------------------------------------

#[test]
fn dois_buffers_externos() {
    let referencia = doc_painel().glb();
    let referencia = ler_glb(&referencia, &Opcoes::default()).expect("glb");

    let mut doc = doc_painel();
    // bufferView 0 = posições, 1 = índices: cada um num buffer.
    let corte = doc.raiz["bufferViews"][1]["byteOffset"].as_u64().unwrap() as usize;
    let (posicoes, indices) = (doc.bin[..corte].to_vec(), doc.bin[corte..].to_vec());
    doc.raiz["bufferViews"][1]["buffer"] = json!(1);
    doc.raiz["bufferViews"][1]["byteOffset"] = json!(0);
    doc.raiz["buffers"] = json!([
        {"byteLength": posicoes.len(), "uri": "posicoes.bin"},
        {"byteLength": indices.len(), "uri": "sub/indices.bin"}
    ]);
    let json = serde_json::to_vec(&doc.raiz).unwrap();
    let recursos = RecursosEmMemoria::novo()
        .com("posicoes.bin", posicoes)
        .com("sub/indices.bin", indices);
    let cena = ler_com(&json, &recursos).expect("gltf com dois buffers");
    assert_eq!(como_glb(cena), como_glb(referencia));
}

#[test]
fn uri_com_percentual_e_decodificada() {
    let (json, bin) = doc_painel().gltf("meu%20painel%C3%A7%C3%A3o.bin");
    let recursos = RecursosEmMemoria::novo().com("meu painelção.bin", bin);
    let cena = ler_com(&json, &recursos).expect("gltf com %20");
    assert!(cena.nos[0].candidata.is_some());
}

#[test]
fn percentual_invalido_ou_utf8_invalido_e_erro() {
    for uri in ["a%FF.bin", "a%.bin", "a%2.bin", "a%GG.bin", "a%00.bin"] {
        let (json, bin) = doc_painel().gltf(uri);
        let recursos = RecursosEmMemoria::novo().com("a.bin", bin);
        match erro_de(&json, &recursos) {
            ErroGltf::UriInvalida { buffer: 0, .. } => {}
            outro => panic!("uri {uri:?}: erro inesperado {outro:?}"),
        }
    }
}

#[test]
fn esquemas_de_rede_e_de_arquivo_sao_recusados() {
    for uri in [
        "http://exemplo.com/a.bin",
        "https://exemplo.com/a.bin",
        "file:///etc/passwd",
        "FILE:///etc/passwd",
        "ftp://exemplo.com/a.bin",
        "C:/dados/a.bin",
        "",
    ] {
        let (json, bin) = doc_painel().gltf(uri);
        let recursos = RecursosEmMemoria::novo().com("a.bin", bin);
        match erro_de(&json, &recursos) {
            ErroGltf::UriInvalida { buffer: 0, motivo } => {
                assert!(!motivo.is_empty(), "uri {uri:?}");
            }
            outro => panic!("uri {uri:?}: erro inesperado {outro:?}"),
        }
    }
}

#[test]
fn caminho_que_sai_da_pasta_e_recusado() {
    let pasta = Pasta::nova("fora");
    pasta.escrever("segredo.bin", &doc_painel().bin);
    let modelo = pasta.caminho().join("modelo");
    std::fs::create_dir_all(&modelo).unwrap();
    let recursos = RecursosDaPasta::nova(&modelo);
    for uri in [
        "../segredo.bin",
        "%2E%2E/segredo.bin",
        "..%2Fsegredo.bin",
        "..\\segredo.bin",
    ] {
        let (json, _) = doc_painel().gltf(uri);
        match ler_gltf(&json, &recursos, &Opcoes::default()) {
            Err(ErroGltf::Recurso {
                erro: ErroRecurso::ForaDaPasta,
                ..
            }) => {}
            outro => panic!("uri {uri:?}: resultado inesperado {outro:?}"),
        }
    }
}

#[test]
fn bin_faltando_e_erro_de_recurso_com_o_nome() {
    let (json, _) = doc_painel().gltf("falta.bin");
    match erro_de(&json, &RecursosEmMemoria::novo()) {
        ErroGltf::Recurso { nome, erro } => {
            assert_eq!(nome, "falta.bin");
            assert_eq!(erro, ErroRecurso::NaoEncontrado);
        }
        outro => panic!("erro inesperado {outro:?}"),
    }
    let erro = ler_gltf(&json, &SemRecursos, &Opcoes::default()).unwrap_err();
    assert!(erro.to_string().contains("falta.bin"), "{erro}");
}

#[test]
fn bin_truncado_e_erro_e_bin_maior_e_aceito() {
    let (json, bin) = doc_painel().gltf("p.bin");
    let truncado = RecursosEmMemoria::novo().com("p.bin", bin[..bin.len() - 1].to_vec());
    assert!(matches!(
        erro_de(&json, &truncado),
        ErroGltf::TamanhoInconsistente(_)
    ));

    let mut maior = bin.clone();
    maior.extend([9u8; 100]);
    let recursos = RecursosEmMemoria::novo().com("p.bin", maior);
    assert!(ler_com(&json, &recursos).is_ok());
}

#[test]
fn buffer_sem_uri_no_gltf_e_sem_dados() {
    let mut doc = doc_painel();
    let (_, bin) = doc.gltf("x.bin");
    doc.raiz["buffers"] = json!([{"byteLength": bin.len()}]);
    let json = serde_json::to_vec(&doc.raiz).unwrap();
    assert_eq!(
        erro_de(&json, &RecursosEmMemoria::novo()),
        ErroGltf::BufferSemDados { buffer: 0 }
    );
}

#[test]
fn json_invalido_e_erro_de_json() {
    assert!(matches!(
        erro_de(b"{\"asset\":", &RecursosEmMemoria::novo()),
        ErroGltf::JsonInvalido(_)
    ));
    assert!(matches!(
        erro_de(b"", &RecursosEmMemoria::novo()),
        ErroGltf::JsonInvalido(_)
    ));
    let mensagem = erro_de(b"nada", &RecursosEmMemoria::novo()).to_string();
    assert!(!mensagem.contains(".glb"), "{mensagem}");
}

#[test]
fn orcamento_de_bytes_externos_vale_para_a_soma() {
    let (json, bin) = doc_painel().gltf("p.bin");
    let recursos = RecursosEmMemoria::novo().com("p.bin", bin.clone());
    // Cabe por pouco: o arquivo principal mais o .bin.
    let justo = json.len() + bin.len();
    let opcoes = |max: usize| Opcoes {
        limites: limites(|l| l.tamanho_max_bytes = max),
        ..Opcoes::default()
    };
    assert!(ler_gltf(&json, &recursos, &opcoes(justo)).is_ok());
    match ler_gltf(&json, &recursos, &opcoes(justo - 1)) {
        Err(ErroGltf::Recurso {
            erro: ErroRecurso::GrandeDemais { .. },
            ..
        }) => {}
        outro => panic!("resultado inesperado {outro:?}"),
    }
    // O arquivo principal sozinho já passa do limite.
    assert!(matches!(
        ler_gltf(&json, &recursos, &opcoes(json.len() - 1)),
        Err(ErroGltf::LimiteExcedido { .. })
    ));
}

#[test]
fn varios_buffers_dividem_o_mesmo_orcamento() {
    let doc = doc_painel();
    let mut raiz = doc.raiz.clone();
    raiz["buffers"] = json!([
        {"byteLength": doc.bin.len(), "uri": "a.bin"},
        {"byteLength": 4, "uri": "b.bin"}
    ]);
    let json = serde_json::to_vec(&raiz).unwrap();
    let recursos = RecursosEmMemoria::novo()
        .com("a.bin", doc.bin.clone())
        .com("b.bin", vec![0u8; 4]);
    let total = json.len() + doc.bin.len() + 4;
    let opcoes = |max: usize| Opcoes {
        limites: limites(|l| l.tamanho_max_bytes = max),
        ..Opcoes::default()
    };
    assert!(ler_gltf(&json, &recursos, &opcoes(total)).is_ok());
    assert!(matches!(
        ler_gltf(&json, &recursos, &opcoes(total - 1)),
        Err(ErroGltf::Recurso {
            erro: ErroRecurso::GrandeDemais { .. },
            ..
        })
    ));
}

#[test]
fn indice_de_buffer_fora_continua_sendo_erro() {
    let mut doc = doc_painel();
    doc.raiz["bufferViews"][0]["buffer"] = json!(3);
    let (json, bin) = doc.gltf("p.bin");
    let recursos = RecursosEmMemoria::novo().com("p.bin", bin);
    assert!(matches!(
        erro_de(&json, &recursos),
        ErroGltf::IndiceForaDoIntervalo {
            o_que: "buffer",
            ..
        }
    ));
}

// ---------------------------------------------------------------------------
// .glb com buffers externos
// ---------------------------------------------------------------------------

/// `.glb` cujo buffer 0 aponta para `uri` (sem bloco BIN).
fn glb_com_uri(uri: &str) -> (Vec<u8>, Vec<u8>) {
    let mut doc = doc_painel();
    let (json, bin) = doc.gltf(uri);
    let raiz: Value = serde_json::from_slice(&json).unwrap();
    (montar_glb(&raiz, None), bin)
}

#[test]
fn ler_glb_continua_recusando_buffer_externo() {
    let (glb, _) = glb_com_uri("p.bin");
    assert_eq!(
        ler_glb(&glb, &Opcoes::default()).unwrap_err(),
        ErroGltf::BufferExternoNaoSuportado { buffer: 0 }
    );
}

#[test]
fn glb_com_recursos_le_o_buffer_externo() {
    let (glb, bin) = glb_com_uri("p.bin");
    let recursos = RecursosEmMemoria::novo().com("p.bin", bin);
    let cena = ler_glb_com_recursos(&glb, &recursos, &Opcoes::default()).expect("glb");
    assert_eq!(cena.formato, Formato::Glb);
    assert!(cena.nos[0].candidata.is_some());
}

#[test]
fn glb_com_bin_e_buffer_externo_juntos() {
    // Buffer 0 = bloco BIN; buffer 1 = arquivo externo com os índices.
    let mut doc = doc_painel();
    let corte = doc.raiz["bufferViews"][1]["byteOffset"].as_u64().unwrap() as usize;
    let (posicoes, indices) = (doc.bin[..corte].to_vec(), doc.bin[corte..].to_vec());
    doc.raiz["bufferViews"][1]["buffer"] = json!(1);
    doc.raiz["bufferViews"][1]["byteOffset"] = json!(0);
    doc.raiz["buffers"] = json!([
        {"byteLength": posicoes.len()},
        {"byteLength": indices.len(), "uri": "indices.bin"}
    ]);
    let glb = montar_glb(&doc.raiz, Some(&posicoes));
    let recursos = RecursosEmMemoria::novo().com("indices.bin", indices);
    let cena = ler_glb_com_recursos(&glb, &recursos, &Opcoes::default()).expect("glb");
    assert!(cena.nos[0].candidata.is_some());
}

#[test]
fn ler_arquivo_com_glb_e_bin_ao_lado() {
    let pasta = Pasta::nova("glb_bin");
    let (glb, bin) = glb_com_uri("painel.bin");
    let caminho = pasta.escrever("painel.glb", &glb);
    pasta.escrever("painel.bin", &bin);
    let cena = ler_arquivo(&caminho, &Opcoes::default()).expect("glb com .bin");
    assert_eq!(cena.formato, Formato::Glb);
    assert_medidas(
        cena.nos[0].candidata.as_ref().expect("candidata"),
        [600.0, 400.0, 18.0],
        1e-3,
    );
}

#[test]
fn ler_arquivo_com_gltf_em_pasta_com_subpasta() {
    let pasta = Pasta::nova("gltf_pasta");
    let (json, bin) = doc_painel().gltf("dados/meu%20painel.bin");
    let caminho = pasta.escrever("painel.gltf", &json);
    pasta.escrever("dados/meu painel.bin", &bin);
    let cena = ler_arquivo(&caminho, &Opcoes::default()).expect("gltf com pasta");
    assert_eq!(cena.formato, Formato::Gltf);
    assert_medidas(
        cena.nos[0].candidata.as_ref().expect("candidata"),
        [600.0, 400.0, 18.0],
        1e-3,
    );
}

// ---------------------------------------------------------------------------
// Robustez
// ---------------------------------------------------------------------------

#[test]
fn truncar_o_json_em_cada_posicao_nao_causa_panico() {
    let embutido = uri_data(&doc_painel().bin, false);
    for (uri, recursos) in [
        (
            "p.bin".to_string(),
            RecursosEmMemoria::novo().com("p.bin", doc_painel().bin),
        ),
        (embutido, RecursosEmMemoria::novo()),
    ] {
        let (json, _) = doc_painel().gltf(&uri);
        for tamanho in 0..json.len() {
            // Truncar um JSON o deixa inválido em toda posição antes do fecho final.
            assert!(
                ler_gltf(&json[..tamanho], &recursos, &Opcoes::default()).is_err(),
                "tamanho {tamanho}"
            );
        }
        assert!(ler_gltf(&json, &recursos, &Opcoes::default()).is_ok());
    }
}

#[test]
fn bytes_alterados_no_json_nao_causam_panico() {
    let (json, bin) = doc_painel().gltf("p.bin");
    let recursos = RecursosEmMemoria::novo().com("p.bin", bin);
    for posicao in 0..json.len() {
        for troca in [b'0', b'9', b'"', b'-', b'%', 0xFF] {
            let mut alterado = json.clone();
            alterado[posicao] = troca;
            let _ = ler_gltf(&alterado, &recursos, &Opcoes::default());
        }
    }
}

#[test]
fn byte_length_gigante_nao_aloca() {
    let mut doc = doc_painel();
    let (_, bin) = doc.gltf("p.bin");
    doc.raiz["buffers"] = json!([{"byteLength": u64::MAX >> 1, "uri": "p.bin"}]);
    let json = serde_json::to_vec(&doc.raiz).unwrap();
    let recursos = RecursosEmMemoria::novo().com("p.bin", bin);
    assert!(ler_gltf(&json, &recursos, &Opcoes::default()).is_err());
}
