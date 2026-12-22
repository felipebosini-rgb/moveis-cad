//! Curadoria (feature `curadoria`): entrada gerada na hora, layout e ZIP reprodutível, e as recusas.
//!
//! Rode com `cargo test -p acervo --features curadoria`.
#![cfg(feature = "curadoria")]

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use acervo::curadoria::{curar, medida_do_glb};
use acervo::{Acervo, Conferencia, ler_manifesto, sha256_hex};
use image::{GenericImageView, GrayImage, ImageFormat, ImageReader, Luma, RgbImage};
use serde_json::{Value, json};
use tempfile::TempDir;

fn raiz_do_repositorio() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ceu_do_vista3d() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../vista3d/ativos/quarry_01_1k.hdr")
}

/// PNG de cor 3000 x 1500 com um degradê (conteúdo fixo, sem aleatoriedade).
fn gerar_cor(caminho: &Path) {
    let imagem = RgbImage::from_fn(3000, 1500, |x, y| {
        image::Rgb([(x * 255 / 3000) as u8, (y * 255 / 1500) as u8, 128])
    });
    imagem
        .save_with_format(caminho, ImageFormat::Png)
        .expect("grava a cor");
}

fn gerar_relevo(caminho: &Path) {
    let imagem = RgbImage::from_fn(3000, 1500, |x, y| {
        image::Rgb([(128 + (x % 64)) as u8, (128 + (y % 64)) as u8, 255])
    });
    imagem
        .save_with_format(caminho, ImageFormat::Png)
        .expect("grava o relevo");
}

fn gerar_rugosidade(caminho: &Path) {
    let imagem = GrayImage::from_fn(3000, 1500, |x, y| Luma([((x + y) % 256) as u8]));
    imagem
        .save_with_format(caminho, ImageFormat::Png)
        .expect("grava a rugosidade");
}

/// Entrada completa: um material (cor, relevo, rugosidade), o céu Quarry e um valores.json.
fn montar_entrada(raiz: &Path) -> PathBuf {
    let entrada = raiz.join("entrada");
    let material = entrada.join("ambientcg__Wood049");
    fs::create_dir_all(&material).expect("pasta do material");
    gerar_cor(&material.join("cor.png"));
    gerar_relevo(&material.join("relevo.png"));
    gerar_rugosidade(&material.join("rugosidade.png"));

    let ceu = entrada.join("polyhaven__quarry_01");
    fs::create_dir_all(&ceu).expect("pasta do céu");
    fs::copy(ceu_do_vista3d(), ceu.join("ceu.hdr")).expect("copia o céu do vista3d");

    let valores = entrada.join("teste__physicallybased");
    fs::create_dir_all(&valores).expect("pasta dos valores");
    fs::write(
        valores.join("valores.json"),
        br#"{"materiais": {"madeira": {"rugosidade": 0.6}}}"#,
    )
    .expect("grava os valores");
    entrada
}

fn lista_completa() -> Value {
    json!({
        "versao": "acervo-v1",
        "itens": [
            {
                "id": "ambientcg/Wood049",
                "revisao": 1,
                "nome": "Carvalho",
                "categoria": "madeira",
                "fonte": "ambientCG",
                "url": "https://ambientcg.com/view?id=Wood049",
                "autor": "ambientCG",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "tamanho_mm": [600.0, 600.0]
            },
            {
                "id": "polyhaven/quarry_01",
                "revisao": 1,
                "nome": "Pedreira (céu de dia)",
                "categoria": "ceu",
                "fonte": "Poly Haven",
                "url": "https://polyhaven.com/a/quarry_01",
                "autor": "Poly Haven",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "alterado_extra": "cópia de 1K pela curadoria de teste"
            },
            {
                "id": "teste/physicallybased",
                "revisao": 1,
                "nome": "Valores físicos de teste",
                "categoria": "valores",
                "fonte": "Teste",
                "url": "https://exemplo.org/valores",
                "autor": "Teste",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05"
            }
        ]
    })
}

fn escrever_lista(raiz: &Path, lista: &Value) -> PathBuf {
    let caminho = raiz.join("lista.json");
    fs::write(
        &caminho,
        serde_json::to_vec_pretty(lista).expect("serializa"),
    )
    .expect("grava a lista");
    caminho
}

/// Copia os textos de licença do repositório para a pasta, como faz quem instala o acervo.
fn copiar_licencas(saida: &Path) {
    let destino = saida.join("LICENCAS");
    fs::create_dir_all(&destino).expect("pasta de licenças");
    for nome in ["CC0-1.0.txt", "Apache-2.0.txt"] {
        fs::copy(
            raiz_do_repositorio().join("acervo/LICENCAS").join(nome),
            destino.join(nome),
        )
        .expect("copia a licença");
    }
}

fn curar_em(
    raiz: &Path,
    nome_saida: &str,
    lista: &Path,
    entrada: &Path,
) -> Result<acervo::curadoria::Resumo, acervo::ErroAcervo> {
    curar(lista, entrada, &raiz.join(nome_saida))
}

#[test]
fn curadoria_gera_o_layout_o_manifesto_e_o_zip() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = montar_entrada(raiz.path());
    let lista = escrever_lista(raiz.path(), &lista_completa());
    let resumo = curar_em(raiz.path(), "saida", &lista, &entrada).expect("a curadoria roda");
    let saida = raiz.path().join("saida");

    let cor = ImageReader::open(saida.join("materiais/ambientcg-wood049/cor.jpg"))
        .expect("abre a cor")
        .with_guessed_format()
        .expect("formato");
    assert_eq!(cor.format(), Some(ImageFormat::Jpeg));
    assert_eq!(cor.decode().expect("decodifica").dimensions(), (2048, 1024));

    let miniatura = ImageReader::open(saida.join("materiais/ambientcg-wood049/miniatura.jpg"))
        .expect("abre a miniatura")
        .decode()
        .expect("decodifica a miniatura");
    assert_eq!(miniatura.dimensions(), (256, 128));

    let rugosidade = ImageReader::open(saida.join("materiais/ambientcg-wood049/rugosidade.jpg"))
        .expect("abre a rugosidade")
        .decode()
        .expect("decodifica a rugosidade");
    assert_eq!(
        rugosidade.color(),
        image::ColorType::L8,
        "rugosidade em tons de cinza"
    );

    let relevo = ImageReader::open(saida.join("materiais/ambientcg-wood049/relevo.jpg"))
        .expect("abre o relevo")
        .decode()
        .expect("decodifica o relevo");
    assert_eq!(relevo.dimensions(), (2048, 1024));

    assert_eq!(
        fs::read(saida.join("ceus/quarry_01.hdr")).expect("o céu saiu"),
        fs::read(ceu_do_vista3d()).expect("o céu original"),
        "o céu é copiado sem mudar"
    );
    assert!(saida.join("valores/physicallybased.json").is_file());

    let manifesto_gravado = fs::read(saida.join("acervo.json")).expect("o manifesto saiu");
    ler_manifesto(&manifesto_gravado).expect("o manifesto gravado é válido");
    assert_eq!(resumo.manifesto.itens.len(), 3);
    let alterado_cor = &resumo.manifesto.itens[0].alterado;
    assert!(
        alterado_cor.contains("reduzido de 3000x1500 para 2048x1024 px"),
        "{alterado_cor}"
    );
    assert!(resumo.manifesto.itens[1].alterado.contains("cópia de 1K"));
    assert!(
        !resumo.manifesto.itens[1].alterado.contains("sem alteração"),
        "com alterado_extra o céu não diz \"sem alteração\": {}",
        resumo.manifesto.itens[1].alterado
    );

    // ZIP: sem acervo.json nem LICENCAS, em ordem alfabética, com os métodos certos.
    let zip_bytes = fs::read(&resumo.zip).expect("o ZIP existe");
    assert_eq!(resumo.zip_bytes, zip_bytes.len() as u64);
    assert_eq!(resumo.zip_sha256, sha256_hex(&zip_bytes));
    assert_eq!(
        resumo.zip.file_name().and_then(|n| n.to_str()),
        Some("acervo-v1.zip")
    );

    let mut arquivo =
        zip::ZipArchive::new(File::open(&resumo.zip).expect("abre o ZIP")).expect("é um ZIP");
    let mut nomes = Vec::new();
    for indice in 0..arquivo.len() {
        let entrada = arquivo.by_index(indice).expect("entrada");
        let nome = entrada.name().expect("nome em UTF-8").into_owned();
        let esperado = if nome.ends_with(".json") {
            zip::CompressionMethod::Deflated
        } else {
            zip::CompressionMethod::Stored
        };
        assert_eq!(entrada.compression(), esperado, "método de {nome}");
        nomes.push(nome);
    }
    let mut ordenados = nomes.clone();
    ordenados.sort();
    assert_eq!(nomes, ordenados, "entradas em ordem alfabética");
    assert!(
        !nomes
            .iter()
            .any(|n| n == "acervo.json" || n.starts_with("LICENCAS/"))
    );
    assert_eq!(
        nomes.len(),
        resumo
            .manifesto
            .itens
            .iter()
            .map(|i| i.arquivos.len())
            .sum::<usize>()
    );

    // Fluxo de instalação: descompacta o ZIP numa pasta acervo/ nova, com o manifesto e as licenças
    // (que vêm do Git). Essa pasta é que tem de abrir e conferir sem problemas.
    let instalado = raiz.path().join("instalado");
    fs::create_dir_all(&instalado).expect("pasta instalada");
    arquivo.extract(&instalado).expect("descompacta o ZIP");
    fs::copy(saida.join("acervo.json"), instalado.join("acervo.json")).expect("manifesto");
    copiar_licencas(&instalado);
    let acervo = Acervo::abrir(&instalado).expect("a pasta instalada abre");
    let problemas = acervo.conferir(Conferencia::Completa);
    assert!(problemas.is_empty(), "{problemas:?}");
}

#[test]
fn a_mesma_entrada_da_o_mesmo_zip_byte_a_byte() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = montar_entrada(raiz.path());
    let lista = escrever_lista(raiz.path(), &lista_completa());
    let primeiro = curar_em(raiz.path(), "um", &lista, &entrada).expect("primeira rodada");
    let segundo = curar_em(raiz.path(), "dois", &lista, &entrada).expect("segunda rodada");
    assert_eq!(
        fs::read(&primeiro.zip).expect("ZIP 1"),
        fs::read(&segundo.zip).expect("ZIP 2"),
        "ZIP reprodutível"
    );
    assert_eq!(primeiro.zip_sha256, segundo.zip_sha256);
    assert_eq!(
        fs::read(raiz.path().join("um/acervo.json")).expect("manifesto 1"),
        fs::read(raiz.path().join("dois/acervo.json")).expect("manifesto 2"),
    );
}

#[test]
fn objeto_com_mais_de_3_mib_e_recusado() {
    let raiz = TempDir::new().expect("pasta temporária");
    let objeto = raiz.path().join("entrada/teste__grande");
    fs::create_dir_all(&objeto).expect("pasta");
    let mut glb = b"glTF".to_vec();
    glb.resize(4 * 1024 * 1024, 0);
    fs::write(objeto.join("objeto.glb"), glb).expect("grava o GLB");
    let lista = escrever_lista(
        raiz.path(),
        &json!({
            "versao": "acervo-v1",
            "itens": [{
                "id": "teste/grande", "revisao": 1, "nome": "Objeto grande", "categoria": "objeto",
                "fonte": "Teste", "url": "https://exemplo.org/grande", "autor": "Teste",
                "licenca": "CC0-1.0", "obtido_em": "2026-12-05"
            }]
        }),
    );
    let erro = curar_em(raiz.path(), "saida", &lista, &raiz.path().join("entrada")).unwrap_err();
    assert!(erro.to_string().contains("limite"), "{erro}");
}

#[test]
fn arquivo_de_nome_desconhecido_na_entrada_e_recusado() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = montar_entrada(raiz.path());
    fs::write(entrada.join("ambientcg__Wood049/foto-do-celular.png"), b"x").expect("grava");
    let lista = escrever_lista(raiz.path(), &lista_completa());
    let erro = curar_em(raiz.path(), "saida", &lista, &entrada).unwrap_err();
    assert!(erro.to_string().contains("desconhecido"), "{erro}");
}

#[test]
fn dois_arquivos_do_mesmo_papel_na_entrada_sao_recusados() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = montar_entrada(raiz.path());
    fs::copy(
        entrada.join("ambientcg__Wood049/cor.png"),
        entrada.join("ambientcg__Wood049/cor.jpg"),
    )
    .expect("copia");
    let lista = escrever_lista(raiz.path(), &lista_completa());
    let erro = curar_em(raiz.path(), "saida", &lista, &entrada).unwrap_err();
    assert!(erro.to_string().contains("mais de um"), "{erro}");
}

#[test]
fn imagem_que_nao_e_png_nem_jpeg_e_recusada() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = montar_entrada(raiz.path());
    fs::write(
        entrada.join("ambientcg__Wood049/cor.png"),
        b"isto nao e uma imagem",
    )
    .expect("grava");
    let lista = escrever_lista(raiz.path(), &lista_completa());
    assert!(curar_em(raiz.path(), "saida", &lista, &entrada).is_err());
}

#[test]
fn id_com_caminho_perigoso_e_recusado_antes_de_tocar_no_disco() {
    let raiz = TempDir::new().expect("pasta temporária");
    let lista = escrever_lista(
        raiz.path(),
        &json!({
            "versao": "acervo-v1",
            "itens": [{
                "id": "teste/..", "revisao": 1, "nome": "Mau", "categoria": "valores",
                "fonte": "Teste", "url": "https://exemplo.org/x", "autor": "Teste",
                "licenca": "CC0-1.0", "obtido_em": "2026-12-05"
            }]
        }),
    );
    let erro = curar_em(raiz.path(), "saida", &lista, &raiz.path().join("entrada")).unwrap_err();
    assert!(erro.to_string().contains("id"), "{erro}");
}

/// PNG pequeno (64 x 32): para os casos de recusa, que não precisam de imagem grande.
fn png_pequeno(caminho: &Path) {
    fs::create_dir_all(caminho.parent().expect("tem pasta")).expect("pasta");
    RgbImage::from_pixel(64, 32, image::Rgb([10, 20, 30]))
        .save_with_format(caminho, ImageFormat::Png)
        .expect("grava o PNG pequeno");
}

fn item_material_da_lista(id: &str) -> Value {
    json!({
        "id": id, "revisao": 1, "nome": "Mat", "categoria": "madeira", "fonte": "Teste",
        "url": "https://exemplo.org/m", "autor": "Teste", "licenca": "CC0-1.0",
        "obtido_em": "2026-12-05", "tamanho_mm": [600.0, 600.0]
    })
}

#[test]
fn item_recusado_no_fim_nao_deixa_arquivo_gravado() {
    // O primeiro item é bom; o segundo tem um nome reservado (CON). Nada pode ter sido gravado.
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = raiz.path().join("entrada");
    png_pequeno(&entrada.join("ambientcg__Wood049/cor.png"));
    png_pequeno(&entrada.join("ambientcg__Wood049/rugosidade.png"));
    let objeto = entrada.join("teste__CON");
    fs::create_dir_all(&objeto).expect("pasta do objeto");
    fs::write(objeto.join("objeto.glb"), b"glTF\x02\0\0\0").expect("grava o GLB");
    let lista = escrever_lista(
        raiz.path(),
        &json!({
            "versao": "acervo-v1",
            "itens": [
                item_material_da_lista("ambientcg/Wood049"),
                {
                    "id": "teste/CON", "revisao": 1, "nome": "Obj", "categoria": "objeto",
                    "fonte": "Teste", "url": "https://exemplo.org/o", "autor": "Teste",
                    "licenca": "CC0-1.0", "obtido_em": "2026-12-05"
                }
            ]
        }),
    );
    let saida = raiz.path().join("saida");
    let erro = curar(&lista, &entrada, &saida).unwrap_err();
    assert!(erro.to_string().to_uppercase().contains("CON"), "{erro}");
    assert!(!saida.join("materiais/ambientcg-wood049/cor.jpg").exists());
    assert!(!saida.join("objetos/con.glb").exists());
    assert!(!saida.join("acervo.json").exists());
}

#[test]
fn caminho_repetido_sem_diferenciar_caixa_nao_grava_nada() {
    // Dois ids que dão a mesma pasta de material (`a-b-c`): recusa antes de sobrescrever o primeiro.
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = raiz.path().join("entrada");
    for pasta in ["a-b__c", "a__b-c"] {
        png_pequeno(&entrada.join(pasta).join("cor.png"));
        png_pequeno(&entrada.join(pasta).join("rugosidade.png"));
    }
    let lista = escrever_lista(
        raiz.path(),
        &json!({
            "versao": "acervo-v1",
            "itens": [item_material_da_lista("a-b/c"), item_material_da_lista("a/b-c")]
        }),
    );
    let saida = raiz.path().join("saida");
    let erro = curar(&lista, &entrada, &saida).unwrap_err();
    assert!(erro.to_string().contains("repetido"), "{erro}");
    assert!(!saida.join("materiais/a-b-c/cor.jpg").exists());
    assert!(!saida.join("acervo.json").exists());
}

#[test]
fn valores_json_acima_do_limite_e_recusado() {
    // valores.json tem limite de 4 MiB (como a lista): 5 MiB de espaços depois do JSON é recusado.
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = raiz.path().join("entrada");
    let pasta = entrada.join("teste__vals");
    fs::create_dir_all(&pasta).expect("pasta");
    let mut conteudo = br#"{"ferro": {"metal": 1.0}}"#.to_vec();
    conteudo.resize(5 * 1024 * 1024, b' ');
    fs::write(pasta.join("valores.json"), &conteudo).expect("grava");
    let lista = escrever_lista(
        raiz.path(),
        &json!({
            "versao": "acervo-v1",
            "itens": [{
                "id": "teste/vals", "revisao": 1, "nome": "Valores", "categoria": "valores",
                "fonte": "Teste", "url": "https://exemplo.org/v", "autor": "Teste",
                "licenca": "CC0-1.0", "obtido_em": "2026-12-05"
            }]
        }),
    );
    let erro = curar(&lista, &entrada, &raiz.path().join("saida")).unwrap_err();
    assert!(erro.to_string().contains("valores.json"), "{erro}");
}

/// GLB mínimo com a malha dada: posições em metros, com Y para cima (glTF), e os índices dos triângulos.
fn glb_com_malha(posicoes: &[[f32; 3]], indices: &[u16]) -> Vec<u8> {
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend_from_slice(&v.to_le_bytes());
        }
    }
    let inicio_dos_indices = bin.len();
    for indice in indices {
        bin.extend_from_slice(&indice.to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    // `f32::min` e `f32::max` ignoram NaN, então o mínimo e o máximo do accessor ficam finitos.
    let minimo: [f32; 3] =
        std::array::from_fn(|k| posicoes.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min));
    let maximo: [f32; 3] = std::array::from_fn(|k| {
        posicoes
            .iter()
            .map(|p| p[k])
            .fold(f32::NEG_INFINITY, f32::max)
    });
    let json = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": posicoes.len(), "type": "VEC3",
             "min": minimo, "max": maximo},
            {"bufferView": 1, "componentType": 5123, "count": indices.len(), "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": inicio_dos_indices},
            {"buffer": 0, "byteOffset": inicio_dos_indices, "byteLength": indices.len() * 2}
        ],
        "buffers": [{"byteLength": bin.len()}]
    });
    let mut texto = serde_json::to_vec(&json).expect("serializa o JSON do GLB");
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let total = 12 + 8 + texto.len() + 8 + bin.len();
    let mut glb = Vec::new();
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(texto.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&texto);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

/// GLB mínimo com um quadrilátero de vértices (0,0,0), (a,0,0), (0,b,0) e (0,0,c), em metros e com Y para
/// cima (glTF). No programa, a caixa é X = a, Y = c e Z = b, em mm (vezes 1000).
fn glb_com_caixa(a: f32, b: f32, c: f32) -> Vec<u8> {
    glb_com_malha(
        &[[0.0, 0.0, 0.0], [a, 0.0, 0.0], [0.0, b, 0.0], [0.0, 0.0, c]],
        &[0, 1, 2, 0, 2, 3],
    )
}

/// Entrada com um só objeto (`polyhaven__mesa_teste/objeto.glb`).
fn entrada_de_objeto(raiz: &Path, glb: &[u8]) -> PathBuf {
    let entrada = raiz.join("entrada");
    let pasta = entrada.join("polyhaven__mesa_teste");
    fs::create_dir_all(&pasta).expect("pasta do objeto");
    fs::write(pasta.join("objeto.glb"), glb).expect("grava o GLB");
    entrada
}

/// Lista com um objeto; `campos` entra no item (subcategoria, apoio, medida_mm...).
fn lista_de_objeto(categoria: &str, campos: Value) -> Value {
    let mut item = json!({
        "id": "polyhaven/mesa_teste",
        "revisao": 1,
        "nome": "Mesa de teste",
        "categoria": categoria,
        "fonte": "Poly Haven",
        "url": "https://polyhaven.com/a/side_table_01",
        "autor": "Poly Haven",
        "licenca": "CC0-1.0",
        "obtido_em": "2026-12-05"
    });
    let destino = item.as_object_mut().expect("objeto");
    for (chave, valor) in campos.as_object().expect("campos") {
        destino.insert(chave.clone(), valor.clone());
    }
    json!({"versao": "acervo-v1", "itens": [item]})
}

#[test]
fn objeto_recebe_medida_do_glb_arredondada_e_os_campos_da_lista() {
    // a = 0,8 m (X), b = 0,45 m (altura, Z), c = 0,5 m (profundidade, Y): 800 x 500 x 450 mm.
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(0.8, 0.45, 0.5));
    let lista = escrever_lista(
        raiz.path(),
        &lista_de_objeto("objeto", json!({"subcategoria": "mesa", "apoio": "chao"})),
    );
    let resumo = curar_em(raiz.path(), "saida", &lista, &entrada).expect("a curadoria roda");
    let item = &resumo.manifesto.itens[0];
    assert_eq!(item.subcategoria, Some(acervo::Subcategoria::Mesa));
    assert_eq!(item.apoio, Some(acervo::Apoio::Chao));
    assert_eq!(item.medida_mm, Some([800.0, 500.0, 450.0]));
}

#[test]
fn medida_da_lista_dentro_da_tolerancia_passa_e_fora_e_recusada() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(0.8, 0.45, 0.5));
    // Tolerância: o maior entre 5 mm e 2% do valor da lista. Aqui, 803 x 498 x 452 dá diferença de 3, 2 e 2 mm.
    let dentro = lista_de_objeto(
        "objeto",
        json!({"subcategoria": "mesa", "apoio": "chao", "medida_mm": [803.0, 498.0, 452.0]}),
    );
    let lista = escrever_lista(raiz.path(), &dentro);
    curar_em(raiz.path(), "saida_ok", &lista, &entrada).expect("dentro da tolerância passa");

    // Altura de 300 mm na lista contra 450 do modelo: 150 mm de diferença, bem acima de 6 mm.
    let fora = lista_de_objeto(
        "objeto",
        json!({"subcategoria": "mesa", "apoio": "chao", "medida_mm": [800.0, 500.0, 300.0]}),
    );
    let lista = escrever_lista(raiz.path(), &fora);
    let erro = curar_em(raiz.path(), "saida_recusada", &lista, &entrada)
        .expect_err("fora da tolerância é recusado");
    assert!(erro.to_string().contains("tolerância"), "{erro}");
    assert!(!raiz.path().join("saida_recusada").exists(), "nada gravado");
}

#[test]
fn objeto_sem_subcategoria_ou_apoio_na_lista_e_recusado() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(0.8, 0.45, 0.5));
    let sem_subcategoria = escrever_lista(
        raiz.path(),
        &lista_de_objeto("objeto", json!({"apoio": "chao"})),
    );
    let erro = curar_em(raiz.path(), "s1", &sem_subcategoria, &entrada).expect_err("recusado");
    assert!(erro.to_string().contains("subcategoria"), "{erro}");

    let sem_apoio = escrever_lista(
        raiz.path(),
        &lista_de_objeto("objeto", json!({"subcategoria": "mesa"})),
    );
    let erro = curar_em(raiz.path(), "s2", &sem_apoio, &entrada).expect_err("recusado");
    assert!(erro.to_string().contains("apoio"), "{erro}");
}

#[test]
fn campos_de_objeto_em_outra_categoria_sao_recusados() {
    let raiz = TempDir::new().expect("pasta temporária");
    // Pasta vazia: o item é de madeira, então não tem como ser o GLB de um objeto.
    let entrada = raiz.path().join("entrada");
    fs::create_dir_all(entrada.join("polyhaven__mesa_teste")).expect("pasta do item");
    let lista = escrever_lista(
        raiz.path(),
        &lista_de_objeto("madeira", json!({"subcategoria": "mesa"})),
    );
    let erro = curar_em(raiz.path(), "saida", &lista, &entrada).expect_err("recusado");
    assert!(erro.to_string().contains("só valem para objeto"), "{erro}");
}

#[test]
fn glb_que_nao_le_ou_sem_triangulo_e_recusado_com_mensagem() {
    let raiz = TempDir::new().expect("pasta temporária");
    let mut quebrado = glb_com_caixa(0.8, 0.45, 0.5);
    quebrado.truncate(20);
    let entrada = entrada_de_objeto(raiz.path(), &quebrado);
    let lista = escrever_lista(
        raiz.path(),
        &lista_de_objeto("objeto", json!({"subcategoria": "mesa", "apoio": "chao"})),
    );
    let erro = curar_em(raiz.path(), "saida", &lista, &entrada).expect_err("recusado");
    assert!(erro.to_string().contains("GLB"), "{erro}");

    // Sem nenhum triângulo, a recusa é a mesma: a mensagem diz que o modelo não tem triângulos.
    let sem_triangulo = glb_com_malha(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], &[]);
    let entrada = entrada_de_objeto(raiz.path(), &sem_triangulo);
    let erro =
        curar_em(raiz.path(), "saida_sem_triangulo", &lista, &entrada).expect_err("recusado");
    assert!(erro.to_string().contains("triângulos"), "{erro}");
    assert!(
        !raiz.path().join("saida_sem_triangulo").exists(),
        "nada gravado"
    );
}

#[test]
fn tolerancia_da_medida_da_lista_e_a_maior_entre_5_mm_e_2_por_cento_nas_bordas() {
    // Lado de 100 mm: a tolerância é 5 mm (2% daria 2). Lado de 1000 mm: 20 mm (2%; 5 mm daria 5).
    let casos: [(f32, [f64; 3], bool); 4] = [
        (0.1, [104.0, 100.0, 100.0], true),
        (0.1, [106.0, 100.0, 100.0], false),
        (1.0, [1015.0, 1000.0, 1000.0], true),
        (1.0, [1025.0, 1000.0, 1000.0], false),
    ];
    for (n, (lado, medida, passa)) in casos.into_iter().enumerate() {
        let raiz = TempDir::new().expect("pasta temporária");
        let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(lado, lado, lado));
        let lista = escrever_lista(
            raiz.path(),
            &lista_de_objeto(
                "objeto",
                json!({"subcategoria": "mesa", "apoio": "chao", "medida_mm": medida}),
            ),
        );
        let resultado = curar_em(raiz.path(), "saida", &lista, &entrada);
        let motivo = resultado
            .as_ref()
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert_eq!(resultado.is_ok(), passa, "caso {n} ({medida:?}): {motivo}");
    }
}

/// Confere a medida (L × P × A, em mm, sem arredondar) com a esperada, a menos de 1 µm.
fn assert_medida(medida: [f64; 3], esperada: [f64; 3]) {
    for k in 0..3 {
        assert!(
            (medida[k] - esperada[k]).abs() < 1e-3,
            "lado {k}: {} em vez de {}",
            medida[k],
            esperada[k]
        );
    }
}

#[test]
fn medida_ignora_triangulo_sem_area_ou_nao_finito_como_o_editor() {
    // A peça de 800 x 500 x 450 mm, mais triângulos que o editor descarta: três índices iguais, três
    // vértices em linha e um com coordenada NaN. Longe da peça, nenhum deles pode aumentar a caixa.
    let posicoes = [
        [0.0, 0.0, 0.0],
        [0.8, 0.0, 0.0],
        [0.0, 0.45, 0.0],
        [0.0, 0.0, 0.5],
        [5.0, 5.0, 5.0],
        [5.0, 5.0, 5.0],
        [5.5, 5.5, 5.5],
        [6.0, 6.0, 6.0],
        [f32::NAN, 0.0, 0.0],
        [1.0, 1.0, 1.0],
        [-1.0, 2.0, 3.0],
    ];
    let indices: [u16; 15] = [0, 1, 2, 0, 2, 3, 4, 4, 4, 5, 6, 7, 8, 9, 10];
    let medida = medida_do_glb(&glb_com_malha(&posicoes, &indices)).expect("a peça é medida");
    assert_medida(medida, [800.0, 500.0, 450.0]);
}

#[test]
fn modelo_so_com_triangulo_sem_area_e_recusado_como_sem_triangulo() {
    // Três vértices em linha reta: nenhum triângulo tem área, então o modelo não tem triângulos.
    let glb = glb_com_malha(
        &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        &[0, 1, 2],
    );
    let erro = medida_do_glb(&glb).expect_err("sem triângulo com área, a medida é recusada");
    assert!(erro.contains("não tem triângulos"), "{erro}");
}

#[test]
fn medir_pasta_instalada_devolve_a_mesma_medida_do_manifesto() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(0.8, 0.45, 0.5));
    let lista = escrever_lista(
        raiz.path(),
        &lista_de_objeto("objeto", json!({"subcategoria": "mesa", "apoio": "chao"})),
    );
    curar_em(raiz.path(), "saida", &lista, &entrada).expect("a curadoria roda");
    let saida = raiz.path().join("saida");
    copiar_licencas(&saida);
    let medidas = acervo::curadoria::medir_pasta(&saida).expect("mede a pasta");
    assert_eq!(
        medidas,
        vec![("polyhaven/mesa_teste".to_string(), [800.0, 500.0, 450.0])]
    );
}

#[test]
fn miniatura_de_objeto_entra_no_pacote_de_objetos_com_o_nome_do_codigo() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(0.8, 0.45, 0.5));
    png_pequeno(&entrada.join("polyhaven__mesa_teste/miniatura.png"));
    let mut lista = lista_de_objeto("objeto", json!({"subcategoria": "mesa", "apoio": "chao"}));
    lista["versao"] = json!("acervo-objetos-v1");
    let lista = escrever_lista(raiz.path(), &lista);
    let resumo = curar_em(raiz.path(), "saida", &lista, &entrada).expect("a curadoria roda");
    let item = &resumo.manifesto.itens[0];
    let miniatura = item
        .arquivos
        .iter()
        .find(|a| a.papel == acervo::Papel::Miniatura)
        .expect("a miniatura do objeto entra no pacote");
    assert_eq!(miniatura.caminho, "objetos/mesa_teste-miniatura.png");
    assert!(
        raiz.path()
            .join("saida/objetos/mesa_teste-miniatura.png")
            .is_file()
    );
}

#[test]
fn objeto_sem_miniatura_no_pacote_de_objetos_e_recusado_antes_de_gravar() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(0.8, 0.45, 0.5));
    let mut lista = lista_de_objeto("objeto", json!({"subcategoria": "mesa", "apoio": "chao"}));
    lista["versao"] = json!("acervo-objetos-v1");
    let lista = escrever_lista(raiz.path(), &lista);
    let erro = curar_em(raiz.path(), "saida", &lista, &entrada).expect_err("sem miniatura, recusa");
    assert!(erro.to_string().contains("miniatura"), "{erro}");
    assert!(!raiz.path().join("saida/acervo.json").exists());
}

#[test]
fn miniatura_que_nao_e_imagem_e_recusada() {
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(0.8, 0.45, 0.5));
    fs::write(
        entrada.join("polyhaven__mesa_teste/miniatura.jpg"),
        b"\xFF\xD8\xFFisto nao e uma imagem",
    )
    .expect("grava a miniatura falsa");
    let mut lista = lista_de_objeto("objeto", json!({"subcategoria": "mesa", "apoio": "chao"}));
    lista["versao"] = json!("acervo-objetos-v1");
    let lista = escrever_lista(raiz.path(), &lista);
    let erro = curar_em(raiz.path(), "saida", &lista, &entrada).expect_err("imagem ilegível");
    assert!(erro.to_string().contains("ilegível"), "{erro}");
}

#[test]
fn laudo_do_preparar_objeto_na_pasta_do_item_nao_e_recusado() {
    // A pasta de saída de `preparar-objeto` (objeto, miniatura e laudo.json) serve direto de entrada.
    let raiz = TempDir::new().expect("pasta temporária");
    let entrada = entrada_de_objeto(raiz.path(), &glb_com_caixa(0.8, 0.45, 0.5));
    png_pequeno(&entrada.join("polyhaven__mesa_teste/miniatura.png"));
    fs::write(entrada.join("polyhaven__mesa_teste/laudo.json"), b"{}\n").expect("grava o laudo");
    let mut lista = lista_de_objeto("objeto", json!({"subcategoria": "mesa", "apoio": "chao"}));
    lista["versao"] = json!("acervo-objetos-v1");
    let lista = escrever_lista(raiz.path(), &lista);
    let resumo = curar_em(raiz.path(), "saida", &lista, &entrada).expect("a curadoria roda");
    assert_eq!(resumo.manifesto.itens.len(), 1);
    assert!(!raiz.path().join("saida/objetos/laudo.json").exists());
}
