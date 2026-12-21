//! A `medida_mm` do acervo é a caixa que o editor põe na cena ao inserir o objeto. A curadoria mede o GLB
//! com `acervo::curadoria::medida_do_glb`; aqui essa medida é conferida contra a caixa da decoração inserida
//! (`Sessao::inserir_objeto_do_acervo`). Com o pacote do acervo instalado em `acervo/`, confere os 37 objetos
//! do repositório; sem ele, avisa e passa.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use acervo::{Acervo, Categoria, Papel};
use editor::Sessao;
use modelo::{Id, ObjetoMalha};
use serde_json::{Value, json};
use vista3d::ReferenciaObjeto;

const OBJETO: &str = "quaternius/Cadeira01";

struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let caminho = std::env::temp_dir().join(format!(
            "axiordos-medida-acervo-{}-{n}-{nome}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).expect("cria a pasta temporária");
        Pasta(caminho)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Um `.glb` mínimo: uma caixa de `c` x `l` x `e` **metros** (canto na origem, Y para cima), com a
/// translação dada. Na cena, a caixa é X = c, Y = e e Z = l, em mm.
fn glb_caixa(c: f64, l: f64, e: f64, translacao: [f64; 3]) -> Vec<u8> {
    let posicoes = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    let indices: [u16; 36] = [
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend((v as f32).to_le_bytes());
        }
    }
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "translation": translacao}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
             "min": [0.0, 0.0, 0.0], "max": [c, l, e]},
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 96},
            {"buffer": 0, "byteOffset": 96, "byteLength": 72}
        ],
        "buffers": [{"byteLength": 168}]
    });
    let mut texto = serde_json::to_vec(&raiz).unwrap();
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let mut blocos = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

fn registro(caminho: &str, papel: &str, bytes: &[u8]) -> Value {
    json!({
        "caminho": caminho,
        "papel": papel,
        "sha256": acervo::sha256_hex(bytes),
        "bytes": bytes.len(),
    })
}

/// Um acervo de teste com um só objeto (o `glb` dado), com a medida conferida pela curadoria.
fn acervo_de_teste(nome: &str, glb: &[u8]) -> (Pasta, Acervo) {
    let pasta = Pasta::nova(nome);
    let raiz = pasta.0.clone();
    for dir in ["objetos", "LICENCAS"] {
        fs::create_dir_all(raiz.join(dir)).unwrap();
    }
    fs::write(
        raiz.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        raiz.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    fs::write(raiz.join("objetos/Cadeira01.glb"), glb).unwrap();
    let medida = acervo::curadoria::medida_do_glb(glb).expect("mede o GLB de teste");
    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [{
            "id": OBJETO,
            "revisao": 1,
            "nome": "Cadeira de teste",
            "categoria": "objeto",
            "fonte": "Quaternius",
            "url": "https://exemplo.invalido/cadeira",
            "autor": "Quaternius",
            "licenca": "CC0-1.0",
            "obtido_em": "2026-12-05",
            "arquivos": [registro("objetos/Cadeira01.glb", "objeto", glb)],
            "alterado": "sem alteração",
            "subcategoria": "cadeira",
            "medida_mm": medida.map(|lado| (lado * 10.0).round() / 10.0),
            "apoio": "chao"
        }]
    });
    fs::write(
        raiz.join("acervo.json"),
        serde_json::to_vec(&manifesto).unwrap(),
    )
    .unwrap();
    let acervo = Acervo::abrir(&raiz).expect("abre o acervo de teste");
    (pasta, acervo)
}

/// A caixa (mínimo e máximo, mm, Z para cima) da decoração inserida do acervo.
fn caixa_inserida(acervo: &Acervo, id: &str) -> ([f64; 3], [f64; 3]) {
    let mut s = Sessao::nova();
    let malha: Id<ObjetoMalha> = s
        .inserir_objeto_do_acervo(acervo, id, None)
        .expect("insere o objeto do acervo");
    let cena = s.cena();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha })
        .expect("a decoração está na cena");
    (objeto.caixa.min, objeto.caixa.max)
}

fn dimensoes(caixa: ([f64; 3], [f64; 3])) -> [f64; 3] {
    let (min, max) = caixa;
    [max[0] - min[0], max[1] - min[1], max[2] - min[2]]
}

#[test]
fn a_medida_da_curadoria_e_a_caixa_que_o_editor_poe_na_cena() {
    // Os três casos: a caixa cheia, uma translação no nó e uma peça fina (3 cm).
    let casos = [
        (1.0, 0.5, 0.4, [0.0, 0.0, 0.0]),
        (0.8, 0.45, 0.5, [2.0, -1.0, 0.3]),
        (2.5, 0.031, 1.2, [0.0, 0.0, 0.0]),
    ];
    for (c, l, e, translacao) in casos {
        let glb = glb_caixa(c, l, e, translacao);
        let (_pasta, acervo) = acervo_de_teste("caixa", &glb);
        let dims = dimensoes(caixa_inserida(&acervo, OBJETO));
        let medida = acervo::curadoria::medida_do_glb(&glb).expect("mede");
        // Eixo para cima do glTF (Y): X = c, Y = e (profundidade) e Z = l (altura), em mm.
        let esperada = [c * 1000.0, e * 1000.0, l * 1000.0];
        for k in 0..3 {
            assert!(
                (dims[k] - esperada[k]).abs() < 1e-3,
                "lado {k}: a cena tem {} e a geometria {}",
                dims[k],
                esperada[k]
            );
            assert!(
                (dims[k] - medida[k]).abs() < 1e-6,
                "lado {k}: a curadoria mede {} e a cena tem {}",
                medida[k],
                dims[k]
            );
        }
    }
}

#[test]
fn os_objetos_do_pacote_batem_com_a_medida_do_manifesto() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../acervo");
    if !raiz.join("objetos").is_dir() {
        eprintln!(
            "aviso: acervo/objetos/ não existe (o pacote não foi baixado); \
             a conferência dos 37 objetos contra a caixa real fica para depois do download"
        );
        return;
    }
    let acervo = Acervo::abrir(&raiz).expect("a pasta do repositório abre");
    let objetos: Vec<_> = acervo
        .manifesto()
        .itens
        .iter()
        .filter(|item| item.categoria == Categoria::Objeto)
        .collect();
    assert_eq!(objetos.len(), 37, "o acervo tem 37 objetos");
    for item in objetos {
        let medida_do_manifesto = item.medida_mm.expect("objeto com medida_mm");
        let glb = acervo
            .ler_arquivo(&item.id, Papel::Objeto)
            .expect("lê o GLB");
        let medida = acervo::curadoria::medida_do_glb(&glb).expect("mede o GLB");
        let dims = dimensoes(caixa_inserida(&acervo, &item.id));
        for k in 0..3 {
            assert!(
                (dims[k] - medida[k]).abs() < 1e-6,
                "{}: lado {k}: a curadoria mede {} e a cena tem {}",
                item.id,
                medida[k],
                dims[k]
            );
            // O manifesto guarda 0,1 mm: a diferença com a caixa real é no máximo meio décimo.
            assert!(
                (dims[k] - medida_do_manifesto[k]).abs() <= 0.05 + 1e-6,
                "{}: lado {k}: o manifesto diz {} e a cena tem {}",
                item.id,
                medida_do_manifesto[k],
                dims[k]
            );
        }
    }
}
