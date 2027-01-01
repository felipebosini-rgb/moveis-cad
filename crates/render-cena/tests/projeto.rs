//! Provas da foto final do projeto aberto: a prova das texturas, o UV, as peças, as opções, os
//! erros, a origem, o afastamento do desenho, a ligação material → textura → arquivo, o
//! determinismo e a cena sem textura. Não precisa do Cycles nem de GPU.

use std::path::{Path, PathBuf};

use modelo::{Id, Projecao};
use render_cena::{
    CenaRender, ErroDaFoto, LIMITE_DE_PECAS, MaterialRender, OpcoesDaFoto, cena_de_texturas,
    cena_do_projeto_de_exemplo, exportar_para_pasta,
};
use serde_json::Value;
use vista3d::exportacao::png::{FormatoPng, codificar_png};
use vista3d::matematica::{cruz, dot, escalar, normalizar, somar, subtrair};
use vista3d::realista::texturas::imagem::{Codificacao, decodificar, decodificar_com};
use vista3d::realista::texturas::{ImagemDoCatalogo, MapaDeRugosidade, MapasFoto, TexturaCena};
use vista3d::{Aparencia, CameraVista, CenaVista, MalhaMundo, ReferenciaObjeto, VeioAparencia};

/// Pasta temporária própria do teste, apagada no fim (mesmo se o teste cair).
struct Pasta(PathBuf);

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pasta_de(teste: &str) -> Pasta {
    let p = std::env::temp_dir().join(format!("render-cena-{teste}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    Pasta(p)
}

fn opcoes(nome: &str) -> OpcoesDaFoto {
    let (_, mut o) = cena_de_texturas();
    o.nome = nome.into();
    o
}

fn png_liso(cor: [u8; 3], lado: u32) -> Vec<u8> {
    let dados: Vec<u8> = (0..lado * lado).flat_map(|_| cor).collect();
    codificar_png(lado, lado, &dados, FormatoPng::Rgb8Srgb, &[]).expect("PNG de teste")
}

/// Lê o `.glb` de `nome` na pasta: (JSON, BIN). Lê o cabeçalho e o JSON; o BIN é o resto do
/// arquivo, sem conferir o tamanho declarado.
fn abrir(pasta: &Path, nome: &str) -> (Value, Vec<u8>) {
    let glb = std::fs::read(pasta.join(format!("{nome}.glb"))).expect("o .glb existe");
    assert_eq!(&glb[0..4], b"glTF");
    let tam_json = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json = serde_json::from_slice(&glb[20..20 + tam_json]).expect("JSON do glTF");
    let inicio_bin = 20 + tam_json + 8;
    (json, glb[inicio_bin..].to_vec())
}

/// Os valores float de um acessor (VEC2, VEC3 ou SCALAR, sem stride).
fn floats(json: &Value, bin: &[u8], acessor: usize) -> Vec<f32> {
    let a = &json["accessors"][acessor];
    let v = &json["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
    let comp = match a["type"].as_str().unwrap() {
        "VEC3" => 3,
        "VEC2" => 2,
        _ => 1,
    };
    let inicio =
        (v["byteOffset"].as_u64().unwrap_or(0) + a["byteOffset"].as_u64().unwrap_or(0)) as usize;
    let n = a["count"].as_u64().unwrap() as usize * comp;
    (0..n)
        .map(|i| f32::from_le_bytes(bin[inicio + 4 * i..inicio + 4 * i + 4].try_into().unwrap()))
        .collect()
}

/// Pares (posição, UV) de todos os vértices de todas as primitivas que têm UV.
fn vertices_com_uv(json: &Value, bin: &[u8]) -> Vec<([f32; 3], [f32; 2])> {
    let mut saida = Vec::new();
    for malha in json["meshes"].as_array().unwrap() {
        let atributos = &malha["primitives"][0]["attributes"];
        let pos = floats(json, bin, atributos["POSITION"].as_u64().unwrap() as usize);
        let uv = floats(
            json,
            bin,
            atributos["TEXCOORD_0"].as_u64().unwrap() as usize,
        );
        for (p, t) in pos.chunks(3).zip(uv.chunks(2)) {
            saida.push(([p[0], p[1], p[2]], [t[0], t[1]]));
        }
    }
    saida
}

/// Todas as posições de todas as primitivas, com ou sem UV.
fn posicoes_do_glb(json: &Value, bin: &[u8]) -> Vec<[f32; 3]> {
    let mut saida = Vec::new();
    for malha in json["meshes"].as_array().unwrap() {
        let pos = floats(
            json,
            bin,
            malha["primitives"][0]["attributes"]["POSITION"]
                .as_u64()
                .unwrap() as usize,
        );
        saida.extend(pos.chunks(3).map(|p| [p[0], p[1], p[2]]));
    }
    saida
}

fn arquivos_com(pasta: &Path, prefixo: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(prefixo)
        })
        .collect();
    v.sort();
    v
}

/// Segue um índice de textura do material (`{"index": n}`): `textures[n]` → `images[source]` →
/// o arquivo na pasta.
fn arquivo_do_indice(json: &Value, pasta: &Path, indice: &Value) -> PathBuf {
    let textura = &json["textures"][indice["index"].as_u64().unwrap() as usize];
    let imagem = &json["images"][textura["source"].as_u64().unwrap() as usize];
    pasta.join(imagem["uri"].as_str().unwrap())
}

/// Uma cena com triângulos. Cada triângulo `k` tem a aparência `por_triangulo[k]` e a cor
/// `cores[k]`; todos levam o mesmo UV em mm `uv`.
fn cena_de_triangulos(
    aparencias: Vec<Aparencia>,
    texturas: Vec<TexturaCena>,
    por_triangulo: &[u32],
    cores: &[[u8; 4]],
    uv: [f32; 2],
) -> CenaVista {
    let n = por_triangulo.len();
    let mut posicoes = Vec::new();
    let mut triangulos = Vec::new();
    for k in 0..n {
        let x = k as f64 * 2000.0;
        let base = (3 * k) as u32;
        posicoes.push([x, 0.0, 0.0]);
        posicoes.push([x + 1000.0, 0.0, 0.0]);
        posicoes.push([x, 1000.0, 0.0]);
        triangulos.push([base, base + 1, base + 2]);
    }
    let uvs = vec![[uv, uv, uv]; n];
    let malha = MalhaMundo {
        posicoes,
        triangulos,
        cores: cores.to_vec(),
        aparencias: por_triangulo.to_vec(),
        uvs,
        ..Default::default()
    };
    let mut cena = CenaVista::vazia();
    cena.aparencias = aparencias;
    cena.texturas = texturas;
    cena.adicionar(
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        "Teste".into(),
        malha,
    );
    cena
}

fn aparencia_com_textura(textura: u32, rugosidade: f32) -> Aparencia {
    Aparencia {
        textura_cor: Some(textura),
        ..Aparencia::opaca("Teste", [255, 255, 255], rugosidade, 0.0)
    }
}

// 1. Prova das texturas: UV, cor no canto certo e relevo igual ao de entrada.
#[test]
fn prova_das_texturas_orienta_uv_cor_e_relevo() {
    let pasta = pasta_de("prova");
    let (cena, o) = cena_de_texturas();
    let foto = exportar_para_pasta(&cena, &o, &pasta.0).expect("exporta a prova");
    assert!(foto.avisos.is_empty(), "sem aviso: {:?}", foto.avisos);

    let (json, bin) = abrir(&pasta.0, "texturas");
    let pares = vertices_com_uv(&json, &bin);
    let perto = |p: [f32; 3], q: [f32; 3]| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-6);
    // Placa 1: x de −500 a −100 mm, z de −200 a 200 mm (origem 0). Em metros, Y e Z trocados.
    let canto_tl = pares
        .iter()
        .find(|(p, _)| perto(*p, [-0.5, 0.2, 0.0]))
        .expect("canto (−500, 0, 200) mm");
    assert_eq!(canto_tl.1, [0.0, 0.0]);
    let canto_br = pares
        .iter()
        .find(|(p, _)| perto(*p, [-0.1, -0.2, 0.0]))
        .expect("canto (−100, 0, −200) mm");
    assert_eq!(canto_br.1, [1.0, 1.0]);

    // A cor da placa 1 é a foto: o canto de cima à esquerda é vermelho.
    let cores = arquivos_com(&pasta.0, "cor_");
    assert_eq!(
        cores.len(),
        3,
        "uma foto por placa: vermelha, cinza e metálica"
    );
    let vermelho = cores.iter().any(|c| {
        let img = decodificar(&std::fs::read(c).unwrap()).unwrap();
        let p = &img.dados[0..3];
        p[0] > 150 && p[1] < 80 && p[2] < 80
    });
    assert!(
        vermelho,
        "o PNG da cor tem vermelho no canto de cima à esquerda"
    );

    // O relevo sai igual, byte a byte, ao mapa de entrada.
    let relevo = arquivos_com(&pasta.0, "rel_");
    assert_eq!(relevo.len(), 1);
    let entrada = cena.texturas[1].mapas.relevo.as_ref().unwrap();
    let antes = decodificar_com(&entrada.bytes, Codificacao::Dados).unwrap();
    let depois = decodificar_com(&std::fs::read(&relevo[0]).unwrap(), Codificacao::Dados).unwrap();
    assert_eq!(antes.dados, depois.dados);

    // A placa 3 tem mapa de rugosidade: o G do PNG é o R do mapa (77 à esquerda, 230 à direita).
    // O decodificador devolve RGBA: 4 bytes por pixel.
    let rugosidade = arquivos_com(&pasta.0, "rug_");
    assert_eq!(rugosidade.len(), 1);
    let rug = decodificar_com(&std::fs::read(&rugosidade[0]).unwrap(), Codificacao::Dados).unwrap();
    assert_eq!(rug.dados[1], 77, "pixel da esquerda");
    assert_eq!(rug.dados[63 * 4 + 1], 230, "pixel da direita");
}

// A placa 3 é inclinada para refletir o sol na câmera: a normal (sentido da frente, pelos cantos 0,
// 1 e 2) é normalizar(s + v), com s o sol do programa e v a direção do centro da placa ao olho.
#[test]
fn placa_3_tem_a_normal_que_reflete_o_sol_na_camera() {
    let (cena, _) = cena_de_texturas();
    let malha = &cena.objetos[2].malha;
    let [a, b, c] = malha.triangulos[0].map(|k| malha.posicoes[k as usize]);
    let frente = normalizar(escalar(cruz(subtrair(b, a), subtrair(c, a)), -1.0));
    let s = normalizar([0.5, -0.7, 0.5]);
    let v = normalizar(subtrair([0.0, -2000.0, 0.0], [0.0, 0.0, -450.0]));
    let esperada = normalizar(somar(s, v));
    assert!(
        dot(frente, esperada) > 0.999_999,
        "normal {frente:?}, esperada {esperada:?}"
    );
}

// 2. Os exemplos de UV da seção 4, e a escala que troca só o U.
fn uv_do_glb(
    teste: &str,
    uv: [f32; 2],
    tamanho: [f32; 2],
    veio: Option<VeioAparencia>,
) -> [f32; 2] {
    let pasta = pasta_de(teste);
    let tex = TexturaCena::foto(png_liso([200, 200, 200], 64), tamanho);
    let a = Aparencia {
        veio,
        ..aparencia_com_textura(0, 0.55)
    };
    let cena = cena_de_triangulos(vec![a], vec![tex], &[1], &[[255; 4]], uv);
    exportar_para_pasta(&cena, &opcoes(teste), &pasta.0).expect("exporta");
    let (json, bin) = abrir(&pasta.0, teste);
    vertices_com_uv(&json, &bin)[0].1
}

fn perto_de(a: [f32; 2], b: [f32; 2]) {
    assert!(
        (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5,
        "{a:?} != {b:?}"
    );
}

#[test]
fn uv_sem_giro_divide_pelo_tamanho() {
    perto_de(
        uv_do_glb("uv_sem_giro", [1375.0, 925.0], [2750.0, 1850.0], None),
        [0.5, 0.5],
    );
}

#[test]
fn uv_com_giro_de_90_graus_gira_no_sentido_do_shader() {
    let veio = VeioAparencia {
        direcao_graus: 90.0,
        escala_mm: 0.0,
    };
    perto_de(
        uv_do_glb("uv_giro", [50.0, 0.0], [100.0, 100.0], Some(veio)),
        [0.0, 0.5],
    );
}

#[test]
fn escala_do_veio_troca_so_o_u() {
    let veio = VeioAparencia {
        direcao_graus: 0.0,
        escala_mm: 300.0,
    };
    perto_de(
        uv_do_glb("uv_escala", [1375.0, 925.0], [2750.0, 1850.0], Some(veio)),
        [1375.0 / 300.0, 0.5],
    );
}

// 4. Materiais com a mesma foto: um arquivo só.
#[test]
fn mesma_foto_em_dois_materiais_e_um_arquivo_so() {
    let pasta = pasta_de("mesma_foto");
    let tex = TexturaCena::foto(png_liso([90, 60, 30], 64), [400.0, 400.0]);
    let cena = cena_de_triangulos(
        vec![aparencia_com_textura(0, 0.3), aparencia_com_textura(0, 0.6)],
        vec![tex],
        &[1, 2],
        &[[255; 4]; 2],
        [100.0, 100.0],
    );
    let foto = exportar_para_pasta(&cena, &opcoes("mesma"), &pasta.0).unwrap();
    assert_eq!(arquivos_com(&pasta.0, "cor_").len(), 1);
    assert_eq!(foto.texturas, 1);
    let (json, _) = abrir(&pasta.0, "mesma");
    assert_eq!(json["images"].as_array().unwrap().len(), 1);
}

// 5. Foto ilegível: aviso com o nome do material, cor base lisa, sem UV e sem textura.
#[test]
fn foto_ilegivel_usa_cor_base_linear_sem_uv_e_avisa_o_material() {
    let pasta = pasta_de("ilegivel");
    let tex = TexturaCena::foto(b"isto nao e uma imagem".to_vec(), [400.0, 400.0]);
    let a = Aparencia {
        textura_cor: Some(0),
        ..Aparencia::opaca("Freijó", [200, 40, 90], 0.55, 0.0)
    };
    let cena = cena_de_triangulos(vec![a], vec![tex], &[1], &[[255; 4]], [1.0, 1.0]);
    let foto = exportar_para_pasta(&cena, &opcoes("ilegivel"), &pasta.0).expect("sai com sucesso");
    assert_eq!(foto.avisos.len(), 1);
    assert!(
        foto.avisos[0].starts_with("material \"Freijó\": foto ilegível ("),
        "{:?}",
        foto.avisos
    );
    assert_eq!(foto.texturas, 0);

    let (json, bin) = abrir(&pasta.0, "ilegivel");
    assert!(json["images"].is_null(), "sem textura, sem imagens");
    let material = &json["materials"][0];
    let pbr = &material["pbrMetallicRoughness"];
    let esperado = MaterialRender::de_srgb("x", [200, 40, 90, 255], 0.55, 0.0).cor_linear;
    let fator: Vec<f64> = pbr["baseColorFactor"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    for k in 0..4 {
        assert!(
            (fator[k] - f64::from(esperado[k])).abs() < 1e-6,
            "canal {k}"
        );
    }
    assert!((pbr["roughnessFactor"].as_f64().unwrap() - 0.55).abs() < 1e-6);
    assert!(pbr["baseColorTexture"].is_null());
    let atributos = &json["meshes"][0]["primitives"][0]["attributes"];
    assert!(atributos.get("TEXCOORD_0").is_none(), "sem UV");
    assert_eq!(posicoes_do_glb(&json, &bin).len(), 3);
}

#[test]
fn mapa_ilegivel_so_ele_fica_de_fora() {
    let pasta = pasta_de("mapa_ilegivel");
    let tex = TexturaCena {
        mapas: MapasFoto {
            relevo: Some(ImagemDoCatalogo::nova(b"lixo".to_vec())),
            rugosidade: None,
        },
        ..TexturaCena::foto(png_liso([150, 150, 150], 64), [400.0, 400.0])
    };
    let cena = cena_de_triangulos(
        vec![aparencia_com_textura(0, 0.55)],
        vec![tex],
        &[1],
        &[[255; 4]],
        [1.0, 1.0],
    );
    let foto = exportar_para_pasta(&cena, &opcoes("mapa"), &pasta.0).expect("sai com sucesso");
    assert_eq!(foto.avisos.len(), 1);
    assert!(foto.avisos[0].starts_with("material \"Teste\": mapa de relevo ilegível ("));
    assert_eq!(arquivos_com(&pasta.0, "cor_").len(), 1);
    assert!(arquivos_com(&pasta.0, "rel_").is_empty());
}

// Ligação: material → textures[index] → images[source].uri → arquivo com os pixels certos.
#[test]
fn ligacao_das_texturas_chega_aos_arquivos_certos() {
    let pasta = pasta_de("ligacao");
    let cor = png_liso([200, 40, 90], 64);
    let rugosidade = png_liso([90, 0, 0], 64);
    let relevo = png_liso([10, 200, 30], 64);
    let tex = TexturaCena {
        mapas: MapasFoto {
            relevo: Some(ImagemDoCatalogo::nova(relevo)),
            rugosidade: Some(MapaDeRugosidade {
                imagem: ImagemDoCatalogo::nova(rugosidade),
            }),
        },
        ..TexturaCena::foto(cor, [400.0, 400.0])
    };
    let cena = cena_de_triangulos(
        vec![aparencia_com_textura(0, 0.55)],
        vec![tex],
        &[1],
        &[[255; 4]],
        [100.0, 100.0],
    );
    exportar_para_pasta(&cena, &opcoes("ligacao"), &pasta.0).expect("exporta");
    let (json, _) = abrir(&pasta.0, "ligacao");
    let material = &json["materials"][0];
    let pbr = &material["pbrMetallicRoughness"];

    assert_eq!(pbr["roughnessFactor"].as_f64(), Some(1.0));
    let base = arquivo_do_indice(&json, &pasta.0, &pbr["baseColorTexture"]);
    let mr = arquivo_do_indice(&json, &pasta.0, &pbr["metallicRoughnessTexture"]);
    let normal = arquivo_do_indice(&json, &pasta.0, &material["normalTexture"]);
    assert!(
        base != mr && mr != normal && base != normal,
        "três arquivos diferentes"
    );

    let cor_lida = decodificar(&std::fs::read(&base).unwrap()).unwrap();
    assert_eq!(
        &cor_lida.dados[0..3],
        &[200, 40, 90],
        "cor no baseColorTexture"
    );
    let rug_lida = decodificar_com(&std::fs::read(&mr).unwrap(), Codificacao::Dados).unwrap();
    assert_eq!(
        &rug_lida.dados[0..3],
        &[255, 90, 255],
        "rugosidade em G, 255 em R e B"
    );
    let normal_lida =
        decodificar_com(&std::fs::read(&normal).unwrap(), Codificacao::Dados).unwrap();
    assert_eq!(&normal_lida.dados[0..3], &[10, 200, 30], "relevo como está");
}

// 6. Aparência 0: uma peça por cor; aparência fora da tabela: como 0.
#[test]
fn aparencia_zero_separa_peca_por_cor() {
    let pasta = pasta_de("zero");
    let cena = cena_de_triangulos(
        Vec::new(),
        Vec::new(),
        &[0, 0],
        &[[255, 0, 0, 255], [0, 0, 255, 255]],
        [0.0, 0.0],
    );
    let foto = exportar_para_pasta(&cena, &opcoes("zero"), &pasta.0).unwrap();
    assert_eq!(foto.pecas, 2);
}

#[test]
fn aparencia_zero_dois_objetos_da_mesma_cor_um_material() {
    let pasta = pasta_de("mesma_cor");
    let mut cena = CenaVista::vazia();
    for nome in ["Parede A", "Parede B"] {
        let malha = MalhaMundo {
            posicoes: vec![[0.0; 3], [1000.0, 0.0, 0.0], [0.0, 1000.0, 0.0]],
            triangulos: vec![[0, 1, 2]],
            cores: vec![[200, 40, 90, 255]],
            ..Default::default()
        };
        cena.adicionar(
            ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
            nome.into(),
            malha,
        );
    }
    let foto = exportar_para_pasta(&cena, &opcoes("paredes"), &pasta.0).unwrap();
    assert_eq!(foto.pecas, 2, "uma peça por objeto");
    let (json, _) = abrir(&pasta.0, "paredes");
    assert_eq!(
        json["materials"].as_array().unwrap().len(),
        1,
        "um material só"
    );
    assert_eq!(json["materials"][0]["name"], "cor #c8285a");
}

#[test]
fn aparencia_fora_da_tabela_vale_como_zero() {
    let pasta = pasta_de("fora_da_tabela");
    let mesma_cor = cena_de_triangulos(
        Vec::new(),
        Vec::new(),
        &[5, 5],
        &[[255, 0, 0, 255], [255, 0, 0, 255]],
        [0.0, 0.0],
    );
    assert_eq!(
        exportar_para_pasta(&mesma_cor, &opcoes("fora"), &pasta.0)
            .unwrap()
            .pecas,
        1
    );
    let duas_cores = cena_de_triangulos(
        Vec::new(),
        Vec::new(),
        &[5, 5],
        &[[255, 0, 0, 255], [0, 0, 255, 255]],
        [0.0, 0.0],
    );
    assert_eq!(
        exportar_para_pasta(&duas_cores, &opcoes("fora2"), &pasta.0)
            .unwrap()
            .pecas,
        2
    );
}

// Só as texturas que um triângulo usa geram arquivo e aviso.
#[test]
fn aparencia_com_foto_ilegivel_que_ninguem_usa_nao_gera_nada() {
    let pasta = pasta_de("so_usada");
    let boa = TexturaCena::foto(png_liso([200, 40, 90], 64), [400.0, 400.0]);
    let ruim = TexturaCena::foto(b"nada".to_vec(), [400.0, 400.0]);
    let cena = cena_de_triangulos(
        vec![
            aparencia_com_textura(0, 0.55),
            aparencia_com_textura(1, 0.55),
        ],
        vec![boa, ruim],
        &[1],
        &[[255; 4]],
        [1.0, 1.0],
    );
    let foto = exportar_para_pasta(&cena, &opcoes("so_usada"), &pasta.0).unwrap();
    assert!(foto.avisos.is_empty(), "nenhum aviso: {:?}", foto.avisos);
    assert_eq!(arquivos_com(&pasta.0, "cor_").len(), 1);
}

// Triângulo com NaN: pulado com um aviso; os outros saem.
#[test]
fn triangulo_com_nan_e_pulado_com_um_aviso() {
    let pasta = pasta_de("nan");
    let mut cena = cena_de_triangulos(
        Vec::new(),
        Vec::new(),
        &[0, 0],
        &[[255, 0, 0, 255], [0, 255, 0, 255]],
        [0.0, 0.0],
    );
    cena.objetos[0].malha.posicoes[3][0] = f64::NAN;
    let foto = exportar_para_pasta(&cena, &opcoes("nan"), &pasta.0).expect("sai com sucesso");
    assert_eq!(foto.triangulos, 1);
    assert_eq!(foto.avisos.len(), 1);
    assert!(foto.avisos[0].contains("não finita"), "{:?}", foto.avisos);
    let (json, bin) = abrir(&pasta.0, "nan");
    assert_eq!(posicoes_do_glb(&json, &bin).len(), 3);
}

// Afastamento do desenho: 2 mm à frente na normal do triângulo.
#[test]
fn afastamento_do_desenho_empurra_2_mm_na_normal() {
    let (a, b) = (pasta_de("afasta_a"), pasta_de("afasta_b"));
    let cena = cena_de_triangulos(
        Vec::new(),
        Vec::new(),
        &[0],
        &[[255, 0, 0, 255]],
        [0.0, 0.0],
    );
    let mut afastada = cena.clone();
    afastada.objetos[0].afastamento_do_desenho_mm = 2.0;
    let o = opcoes("afasta");
    exportar_para_pasta(&cena, &o, &a.0).unwrap();
    exportar_para_pasta(&afastada, &o, &b.0).unwrap();
    let (ja, ba) = abrir(&a.0, "afasta");
    let (jb, bb) = abrir(&b.0, "afasta");
    let pa = posicoes_do_glb(&ja, &ba);
    let pb = posicoes_do_glb(&jb, &bb);
    assert_eq!(pa.len(), pb.len());
    // A normal do triângulo é +Z em mm, que no glTF é +Y: 2 mm são 0,002 m em Y.
    for (p, q) in pa.iter().zip(&pb) {
        assert!((q[0] - p[0]).abs() < 1e-6, "x parado");
        assert!(
            (q[1] - p[1] - 0.002).abs() < 1e-6,
            "2 mm para cima (+Y glTF)"
        );
        assert!((q[2] - p[2]).abs() < 1e-6, "z parado");
    }
}

// 7. Erros: nada é criado.
/// (nome do caso, cena, opções, o erro esperado).
type Caso = (
    &'static str,
    CenaVista,
    OpcoesDaFoto,
    fn(&ErroDaFoto) -> bool,
);

#[test]
fn erros_nao_criam_a_pasta() {
    let (cena_ok, base) = cena_de_texturas();
    let casos: Vec<Caso> = vec![
        ("vazia", CenaVista::vazia(), base.clone(), |e| {
            matches!(e, ErroDaFoto::CenaVazia)
        }),
        (
            "paralela",
            cena_ok.clone(),
            OpcoesDaFoto {
                sem_sombra: Vec::new(),
                so_para_a_camera: Vec::new(),
                camera: CameraVista {
                    projecao: Projecao::Ortogonal { altura: 1000.0 },
                    ..base.camera
                },
                ..base.clone()
            },
            |e| matches!(e, ErroDaFoto::VistaParalela),
        ),
        (
            "olho_no_alvo",
            cena_ok.clone(),
            camera_com(&base, [1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 40.0),
            |e| matches!(e, ErroDaFoto::CameraInvalida(_)),
        ),
        (
            "nan",
            cena_ok.clone(),
            camera_com(&base, [f64::NAN, 0.0, 0.0], [0.0, 0.0, 0.0], 40.0),
            |e| matches!(e, ErroDaFoto::CameraInvalida(_)),
        ),
        (
            "angulo_zero",
            cena_ok.clone(),
            camera_com(&base, [0.0, -2000.0, 0.0], [0.0; 3], 0.0),
            |e| matches!(e, ErroDaFoto::CameraInvalida(_)),
        ),
        (
            "angulo_171",
            cena_ok.clone(),
            camera_com(&base, [0.0, -2000.0, 0.0], [0.0; 3], 171.0),
            |e| matches!(e, ErroDaFoto::CameraInvalida(_)),
        ),
    ];
    for (nome, cena, o, esperado) in casos {
        let pasta = pasta_de(&format!("erro_{nome}"));
        let erro = exportar_para_pasta(&cena, &o, &pasta.0).expect_err(nome);
        assert!(esperado(&erro), "{nome}: {erro}");
        assert!(!pasta.0.exists(), "{nome}: a pasta não pode ser criada");
    }
    // Nomes inválidos, e nomes reservados do Windows (que casam com a regra de caracteres).
    let nomes = [
        "a/b",
        "a..b",
        "Maiuscula",
        "",
        "con",
        "nul",
        "prn",
        "aux",
        "com0",
        "com1",
        "com9",
        "lpt0",
        "lpt9",
    ];
    for (i, nome) in nomes.iter().enumerate() {
        let pasta = pasta_de(&format!("nome_{i}"));
        let o = OpcoesDaFoto {
            sem_sombra: Vec::new(),
            so_para_a_camera: Vec::new(),
            nome: (*nome).into(),
            ..base.clone()
        };
        let erro = exportar_para_pasta(&cena_ok, &o, &pasta.0).expect_err(nome);
        assert!(matches!(erro, ErroDaFoto::NomeInvalido(_)), "{nome}");
        assert!(!pasta.0.exists(), "{nome}: a pasta não pode ser criada");
    }
}

fn camera_com(base: &OpcoesDaFoto, olho: [f64; 3], alvo: [f64; 3], fov: f64) -> OpcoesDaFoto {
    OpcoesDaFoto {
        sem_sombra: Vec::new(),
        so_para_a_camera: Vec::new(),
        camera: CameraVista {
            olho,
            alvo,
            projecao: Projecao::Perspectiva {
                campo_de_visao: fov,
            },
            ..base.camera
        },
        ..base.clone()
    }
}

// Opções: um caso inválido por campo. Erro confere o campo, e a pasta não é criada.
#[test]
fn opcao_invalida_diz_o_campo_e_nao_cria_a_pasta() {
    type Mudanca = fn(&mut OpcoesDaFoto);
    let casos: Vec<(&str, Mudanca)> = vec![
        ("saida.largura", |o| o.saida.largura = 0),
        ("saida.largura", |o| o.saida.largura = 16385),
        ("saida.altura", |o| o.saida.altura = 0),
        ("saida.largura x saida.altura", |o| {
            o.saida.largura = 16384;
            o.saida.altura = 16384;
        }),
        ("saida.amostras", |o| o.saida.amostras = 0),
        ("saida.amostras", |o| o.saida.amostras = 1_000_001),
        ("exposicao_ev", |o| o.realista.exposicao_ev = f32::NAN),
        ("exposicao_ev", |o| o.realista.exposicao_ev = 26.0),
        ("exposicao_ev", |o| o.realista.exposicao_ev = -10.5),
        ("camera.alvo", |o| o.camera.alvo = [0.001, -2000.0, 0.0]),
        ("camera.cima", |o| o.camera.cima = [1e-7, 0.0, 0.0]),
    ];
    let (cena, base) = cena_de_texturas();
    for (i, (campo, mudar)) in casos.into_iter().enumerate() {
        let pasta = pasta_de(&format!("opcao_{i}"));
        let mut o = base.clone();
        mudar(&mut o);
        let erro = exportar_para_pasta(&cena, &o, &pasta.0).expect_err(campo);
        let confere = match &erro {
            ErroDaFoto::OpcaoInvalida(m) => m.starts_with(campo),
            ErroDaFoto::CameraInvalida(_) => campo.starts_with("camera"),
            _ => false,
        };
        assert!(confere, "{campo}: {erro}");
        assert!(!pasta.0.exists(), "{campo}: a pasta não pode ser criada");
    }
}

#[test]
fn pecas_demais_nao_cria_a_pasta() {
    let n = LIMITE_DE_PECAS + 1;
    // Cor diferente em cada triângulo de aparência 0: uma peça por triângulo.
    let cores: Vec<[u8; 4]> = (0..n)
        .map(|i| {
            [
                (i & 255) as u8,
                ((i >> 8) & 255) as u8,
                ((i >> 16) & 255) as u8,
                255,
            ]
        })
        .collect();
    let cena = cena_de_triangulos(Vec::new(), Vec::new(), &vec![0; n], &cores, [0.0, 0.0]);
    let pasta = pasta_de("pecas_demais");
    match exportar_para_pasta(&cena, &opcoes("muitas"), &pasta.0) {
        Err(ErroDaFoto::PecasDemais { pecas }) => assert_eq!(pecas, n),
        outro => panic!("esperava PecasDemais, veio {outro:?}"),
    }
    assert!(!pasta.0.exists(), "a pasta não pode ser criada");
}

// Falha de gravação e foto anterior: o .json antigo sai antes de qualquer gravação.
#[test]
fn exportar_de_novo_sobra_so_o_json_novo() {
    let pasta = pasta_de("de_novo");
    let (cena, o) = cena_de_texturas();
    exportar_para_pasta(&cena, &o, &pasta.0).unwrap();
    let mut nova = o.clone();
    nova.saida.largura = 333;
    exportar_para_pasta(&cena, &nova, &pasta.0).unwrap();
    let jsons = arquivos_com(&pasta.0, "texturas.json");
    assert_eq!(jsons.len(), 1);
    let json: CenaRender = serde_json::from_slice(&std::fs::read(&jsons[0]).unwrap()).unwrap();
    assert_eq!(json.saida.largura, 333, "o JSON é o da foto nova");
}

#[test]
fn falha_de_gravacao_nao_deixa_o_json_antigo() {
    let pasta = pasta_de("falha_gravacao");
    let (cena, o) = cena_de_texturas();
    exportar_para_pasta(&cena, &o, &pasta.0).unwrap();
    assert!(pasta.0.join("texturas.json").exists());
    // Uma pasta no lugar do .glb faz a gravação do .glb falhar.
    std::fs::remove_file(pasta.0.join("texturas.glb")).unwrap();
    std::fs::create_dir(pasta.0.join("texturas.glb")).unwrap();
    let erro = exportar_para_pasta(&cena, &o, &pasta.0).expect_err("o .glb não pode ser gravado");
    assert!(matches!(erro, ErroDaFoto::Disco(_)), "{erro}");
    assert!(
        !pasta.0.join("texturas.json").exists(),
        "o JSON antigo saiu"
    );
}

// 8. Cena deslocada em 500 km: o .glb e a câmera saem iguais aos da cena original.
#[test]
fn cena_deslocada_em_500_km_sai_igual() {
    const DESLOCAMENTO: f64 = 5.0e8;
    let (cena, o) = cena_de_texturas();
    let mut deslocada = cena.clone();
    for obj in &mut deslocada.objetos {
        for p in &mut obj.malha.posicoes {
            p[0] += DESLOCAMENTO;
            p[1] += DESLOCAMENTO;
        }
        obj.caixa.min[0] += DESLOCAMENTO;
        obj.caixa.min[1] += DESLOCAMENTO;
        obj.caixa.max[0] += DESLOCAMENTO;
        obj.caixa.max[1] += DESLOCAMENTO;
    }
    let mut o_deslocada = o.clone();
    o_deslocada.camera.olho[0] += DESLOCAMENTO;
    o_deslocada.camera.olho[1] += DESLOCAMENTO;
    o_deslocada.camera.alvo[0] += DESLOCAMENTO;
    o_deslocada.camera.alvo[1] += DESLOCAMENTO;

    let pa = pasta_de("deslocada_a");
    let pb = pasta_de("deslocada_b");
    exportar_para_pasta(&cena, &o, &pa.0).unwrap();
    exportar_para_pasta(&deslocada, &o_deslocada, &pb.0).unwrap();

    let (ja, ba) = abrir(&pa.0, "texturas");
    let (jb, bb) = abrir(&pb.0, "texturas");
    let (va, vb) = (vertices_com_uv(&ja, &ba), vertices_com_uv(&jb, &bb));
    assert_eq!(va.len(), vb.len());
    for ((p, t), (q, u)) in va.iter().zip(&vb) {
        for k in 0..3 {
            assert!((p[k] - q[k]).abs() < 1e-6, "vértice {p:?} x {q:?}");
        }
        assert_eq!(t, u);
    }
    let cam_a: CenaRender =
        serde_json::from_slice(&std::fs::read(pa.0.join("texturas.json")).unwrap()).unwrap();
    let cam_b: CenaRender =
        serde_json::from_slice(&std::fs::read(pb.0.join("texturas.json")).unwrap()).unwrap();
    for k in 0..3 {
        assert!((cam_a.camera.olho[k] - cam_b.camera.olho[k]).abs() < 1e-6);
        assert!((cam_a.camera.alvo[k] - cam_b.camera.alvo[k]).abs() < 1e-6);
    }
}

// Origem pela câmera: um triângulo a 500 km não muda os vértices perto da câmera.
#[test]
fn triangulo_a_500_km_nao_muda_os_vertices_perto_da_camera() {
    let (cena, o) = cena_de_texturas();
    let mut com_longe = cena.clone();
    let longe = MalhaMundo {
        posicoes: vec![
            [5.0e8, 0.0, 0.0],
            [5.0e8 + 1000.0, 0.0, 0.0],
            [5.0e8, 1000.0, 0.0],
        ],
        triangulos: vec![[0, 1, 2]],
        cores: vec![[255, 255, 255, 255]],
        ..Default::default()
    };
    com_longe.adicionar(
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        "Longe".into(),
        longe,
    );
    let pa = pasta_de("longe_a");
    let pb = pasta_de("longe_b");
    exportar_para_pasta(&cena, &o, &pa.0).unwrap();
    exportar_para_pasta(&com_longe, &o, &pb.0).unwrap();
    let (ja, ba) = abrir(&pa.0, "texturas");
    let (jb, bb) = abrir(&pb.0, "texturas");
    let perto = posicoes_do_glb(&ja, &ba);
    let com = posicoes_do_glb(&jb, &bb);
    for p in &perto {
        assert!(
            com.iter()
                .any(|q| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-6)),
            "o vértice {p:?} mudou com o triângulo longe"
        );
    }
}

// 9. Determinismo: a mesma cena dá os mesmos bytes, em todos os arquivos. (A cena de exemplo com
// obra tem texturas geradas em 2048, lentas em debug: a prova dela é o teste unitário em `projeto.rs`.)
#[test]
fn exportar_duas_vezes_dá_os_mesmos_bytes() {
    let (cena, o) = cena_de_texturas();
    let pa = pasta_de("det_a");
    let pb = pasta_de("det_b");
    exportar_para_pasta(&cena, &o, &pa.0).unwrap();
    exportar_para_pasta(&cena, &o, &pb.0).unwrap();
    let listar = |p: &Path| {
        let mut nomes: Vec<String> = std::fs::read_dir(p)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        nomes.sort();
        nomes
    };
    let nomes = listar(&pa.0);
    assert_eq!(nomes, listar(&pb.0));
    assert!(nomes.contains(&"texturas.glb".to_string()));
    for n in nomes {
        assert_eq!(
            std::fs::read(pa.0.join(&n)).unwrap(),
            std::fs::read(pb.0.join(&n)).unwrap(),
            "{n}"
        );
    }
}

// 10. Cena sem textura: o JSON do glTF não tem images, textures nem samplers. (A cena de exemplo
// com obra tem texturas, por isso a prova usa triângulos de cor lisa.)
#[test]
fn cena_sem_textura_nao_tem_images_textures_nem_samplers() {
    let pasta = pasta_de("sem_textura");
    let cena = cena_de_triangulos(
        Vec::new(),
        Vec::new(),
        &[0, 0],
        &[[255, 0, 0, 255], [0, 0, 255, 255]],
        [0.0, 0.0],
    );
    exportar_para_pasta(&cena, &opcoes("sem_textura"), &pasta.0).unwrap();
    let (json, _) = abrir(&pasta.0, "sem_textura");
    for chave in ["images", "textures", "samplers"] {
        assert!(
            json.get(chave).is_none(),
            "{chave} não pode existir sem textura"
        );
    }
}

/// A câmera do projeto de exemplo é a da foto final (perspectiva, 55 graus).
#[test]
fn projeto_de_exemplo_usa_camera_de_55_graus() {
    let (_, o) = cena_do_projeto_de_exemplo(320, 180, 4);
    assert_eq!(
        o.camera.projecao,
        Projecao::Perspectiva {
            campo_de_visao: 55.0
        }
    );
    assert_eq!(o.nome, "projeto");
}

// Os móveis do exemplo viram para a sala: as costas encostam em y = 0 e nenhuma chapa tem y negativo.
#[test]
fn moveis_do_exemplo_ficam_com_as_costas_em_y_zero() {
    let (cena, _) = cena_do_projeto_de_exemplo(320, 180, 4);
    let chapas: Vec<_> = cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { .. }))
        .collect();
    assert!(!chapas.is_empty(), "o exemplo tem chapas de móvel");
    for o in chapas {
        assert!(
            o.caixa.min[1] >= -1e-6,
            "{}: y mínimo {}",
            o.nome,
            o.caixa.min[1]
        );
    }
}

// F1: semente acima de 4 000 000 000 é opção inválida; 4 000 000 000 ainda passa.
#[test]
fn semente_acima_de_4_bilhoes_e_opcao_invalida() {
    let pasta = pasta_de("semente");
    let (cena, mut o) = cena_de_texturas();
    o.nome = "semente".into();
    o.saida.semente = 4_000_000_001;
    match exportar_para_pasta(&cena, &o, &pasta.0) {
        Err(ErroDaFoto::OpcaoInvalida(m)) => assert!(m.contains("saida.semente"), "{m}"),
        outro => panic!("esperava OpcaoInvalida, veio {outro:?}"),
    }
    assert!(!pasta.0.exists(), "a pasta não pode ser criada");
    o.saida.semente = 4_000_000_000;
    exportar_para_pasta(&cena, &o, &pasta.0).expect("4 000 000 000 é o limite e passa");
}

// UV não finito numa aparência com textura: o triângulo sai de fora, com um aviso.
#[test]
fn uv_nan_com_textura_e_pulado_com_um_aviso() {
    let pasta = pasta_de("uv_nan_textura");
    let mut cena = cena_de_triangulos(
        vec![aparencia_com_textura(0, 0.5)],
        vec![TexturaCena::foto(
            png_liso([200, 30, 30], 4),
            [1000.0, 1000.0],
        )],
        &[1, 1],
        &[[255, 0, 0, 255], [0, 255, 0, 255]],
        [0.0, 0.0],
    );
    cena.objetos[0].malha.uvs[0][1][0] = f32::NAN;
    let foto =
        exportar_para_pasta(&cena, &opcoes("uv_nan_textura"), &pasta.0).expect("sai com sucesso");
    assert_eq!(foto.triangulos, 1);
    assert_eq!(foto.avisos.len(), 1);
    assert!(foto.avisos[0].contains("não finita"), "{:?}", foto.avisos);
}

// UV não finito sem textura: o UV não sai no .glb, então o triângulo entra normalmente.
#[test]
fn uv_nan_sem_textura_entra_normalmente() {
    let pasta = pasta_de("uv_nan_sem");
    let mut cena = cena_de_triangulos(
        Vec::new(),
        Vec::new(),
        &[0, 0],
        &[[255, 0, 0, 255], [0, 255, 0, 255]],
        [0.0, 0.0],
    );
    cena.objetos[0].malha.uvs[0][1][0] = f32::NAN;
    let foto =
        exportar_para_pasta(&cena, &opcoes("uv_nan_sem"), &pasta.0).expect("sai com sucesso");
    assert_eq!(foto.triangulos, 2);
    assert!(foto.avisos.is_empty(), "{:?}", foto.avisos);
    let (json, bin) = abrir(&pasta.0, "uv_nan_sem");
    assert_eq!(posicoes_do_glb(&json, &bin).len(), 6);
}

// Olho grande demais para f32 depois de converter (1e300 mm): opção inválida, e a pasta não é criada.
#[test]
fn olho_grande_demais_para_f32_e_opcao_invalida() {
    let pasta = pasta_de("olho_f32");
    let (cena, mut o) = cena_de_texturas();
    o.nome = "olho_f32".into();
    o.camera.olho = [1e300, -2000.0, 0.0];
    match exportar_para_pasta(&cena, &o, &pasta.0) {
        Err(ErroDaFoto::OpcaoInvalida(m)) => assert!(m.contains("camera.olho"), "{m}"),
        outro => panic!("esperava OpcaoInvalida, veio {outro:?}"),
    }
    assert!(!pasta.0.exists(), "a pasta não pode ser criada");
}

// F2: posição grande demais para f32 (1e300 mm) também sai como não finita depois da conversão.
#[test]
fn triangulo_grande_demais_para_f32_e_pulado_com_um_aviso() {
    let pasta = pasta_de("f32_grande");
    let mut cena = cena_de_triangulos(
        Vec::new(),
        Vec::new(),
        &[0, 0],
        &[[255, 0, 0, 255], [0, 255, 0, 255]],
        [0.0, 0.0],
    );
    cena.objetos[0].malha.posicoes[3][0] = 1e300;
    let foto =
        exportar_para_pasta(&cena, &opcoes("f32_grande"), &pasta.0).expect("sai com sucesso");
    assert_eq!(foto.triangulos, 1);
    assert_eq!(foto.avisos.len(), 1);
}

/// Uma cena com dois objetos de um triângulo cada, "Teto" e "Parede", com as referências delas.
fn cena_teto_e_parede() -> (CenaVista, ReferenciaObjeto, ReferenciaObjeto) {
    let mut cena = CenaVista::vazia();
    let mut refs = Vec::new();
    for nome in ["Teto", "Parede"] {
        let malha = MalhaMundo {
            posicoes: vec![[0.0; 3], [1000.0, 0.0, 0.0], [0.0, 1000.0, 0.0]],
            triangulos: vec![[0, 1, 2]],
            cores: vec![[200, 200, 200, 255]],
            ..Default::default()
        };
        let referencia = ReferenciaObjeto::ModeloLivre { objeto: Id::novo() };
        cena.adicionar(referencia, nome.into(), malha);
        refs.push(referencia);
    }
    (cena, refs[0], refs[1])
}

#[test]
fn referencia_so_para_a_camera_vira_o_extra_so_na_peca_marcada() {
    let pasta = pasta_de("so_para_a_camera");
    let (cena, teto, _parede) = cena_teto_e_parede();
    let mut o = opcoes("so_camera");
    o.so_para_a_camera = vec![teto];
    let foto = exportar_para_pasta(&cena, &o, &pasta.0).unwrap();
    assert!(foto.avisos.is_empty(), "sem aviso: {:?}", foto.avisos);
    let (json, _) = abrir(&pasta.0, "so_camera");
    let nos = json["nodes"].as_array().unwrap();
    let do_teto: Vec<&Value> = nos.iter().filter(|n| n["name"] == "Teto").collect();
    let da_parede: Vec<&Value> = nos.iter().filter(|n| n["name"] == "Parede").collect();
    assert!(!do_teto.is_empty() && !da_parede.is_empty());
    for no in do_teto {
        assert_eq!(
            no["extras"],
            serde_json::json!({ "so_para_a_camera": true })
        );
    }
    for no in da_parede {
        assert!(no.get("extras").is_none(), "a parede não é marcada: {no}");
    }
}

#[test]
fn referencias_fora_da_cena_viram_um_aviso_por_lista() {
    let pasta = pasta_de("refs_fora");
    let (cena, _teto, _parede) = cena_teto_e_parede();
    let mut o = opcoes("refs_fora");
    o.sem_sombra = vec![
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
    ];
    o.so_para_a_camera = vec![ReferenciaObjeto::ModeloLivre { objeto: Id::novo() }];
    let foto = exportar_para_pasta(&cena, &o, &pasta.0).unwrap();
    assert!(
        foto.avisos.contains(
            &"2 referência(s) de sem_sombra não estão na cena e ficaram de fora".to_string()
        ),
        "{:?}",
        foto.avisos
    );
    assert!(
        foto.avisos.contains(
            &"1 referência(s) de so_para_a_camera não estão na cena e ficaram de fora".to_string()
        ),
        "{:?}",
        foto.avisos
    );
    assert_eq!(foto.avisos.len(), 2, "{:?}", foto.avisos);
}
