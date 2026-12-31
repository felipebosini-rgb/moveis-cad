//! Provas da foto final do projeto aberto: a prova das texturas, o UV, as peças, os erros, a
//! origem deslocada, o determinismo e a cena sem textura. Não precisa do Cycles nem de GPU.

use std::path::{Path, PathBuf};

use modelo::{Id, Projecao};
use render_cena::{
    CenaRender, ErroDaFoto, OpcoesDaFoto, cena_de_texturas, cena_do_projeto_de_exemplo,
    exportar_para_pasta,
};
use serde_json::Value;
use vista3d::exportacao::png::{FormatoPng, codificar_png};
use vista3d::realista::texturas::imagem::{Codificacao, decodificar, decodificar_com};
use vista3d::realista::texturas::{ImagemDoCatalogo, MapasFoto, TexturaCena};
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

/// Lê o `.glb` de `nome` na pasta: (JSON, BIN). Confere cabeçalho e tamanhos.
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

/// Pares (posição, UV) de todos os vértices de todas as primitivas do `.glb`.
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
    assert_eq!(cores.len(), 2, "uma foto colorida e uma cinza");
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
    let antes = decodificar_com(&entrada.bytes, Codificacao::Normal).unwrap();
    let depois = decodificar_com(&std::fs::read(&relevo[0]).unwrap(), Codificacao::Normal).unwrap();
    assert_eq!(antes.dados, depois.dados);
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

// 4. Materiais com a mesma foto: um arquivo; padrão com duas rugosidades: um de cor, dois de rugosidade.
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

// 5. Foto ilegível: aviso, cor lisa, sem textura; mapa ilegível: só ele falta.
#[test]
fn foto_ilegivel_avisa_e_fica_com_cor_lisa() {
    let pasta = pasta_de("foto_ilegivel");
    let tex = TexturaCena::foto(b"isto nao e uma imagem".to_vec(), [400.0, 400.0]);
    let cena = cena_de_triangulos(
        vec![aparencia_com_textura(0, 0.55)],
        vec![tex],
        &[1],
        &[[255; 4]],
        [1.0, 1.0],
    );
    let foto = exportar_para_pasta(&cena, &opcoes("ilegivel"), &pasta.0).expect("sai com sucesso");
    assert_eq!(foto.avisos.len(), 1);
    assert_eq!(foto.texturas, 0);
    let (json, _) = abrir(&pasta.0, "ilegivel");
    assert!(json["images"].is_null(), "sem textura, sem imagens");
    assert!(json["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"].is_null());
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
    assert_eq!(arquivos_com(&pasta.0, "cor_").len(), 1);
    assert!(arquivos_com(&pasta.0, "rel_").is_empty());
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

// 7. Erros: nada é criado.
/// (nome do caso, cena, opções, o erro esperado).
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
        let r = exportar_para_pasta(&cena, &o, &pasta.0);
        let erro = r.expect_err(nome);
        assert!(esperado(&erro), "{nome}: {erro}");
        assert!(!pasta.0.exists(), "{nome}: a pasta não pode ser criada");
    }
    for nome in ["a/b", "a..b", "Maiuscula", ""] {
        let pasta = pasta_de(&format!("nome_{}", nome.len()));
        let o = OpcoesDaFoto {
            nome: nome.into(),
            ..base.clone()
        };
        let erro = exportar_para_pasta(&cena_ok, &o, &pasta.0).expect_err(nome);
        assert!(matches!(erro, ErroDaFoto::NomeInvalido(_)), "{nome}");
        assert!(!pasta.0.exists(), "{nome}: a pasta não pode ser criada");
    }
}

fn camera_com(base: &OpcoesDaFoto, olho: [f64; 3], alvo: [f64; 3], fov: f64) -> OpcoesDaFoto {
    OpcoesDaFoto {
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

/// Fora de teste, a câmera do projeto de exemplo é a da prova (perspectiva, 60 graus).
#[test]
fn projeto_de_exemplo_usa_camera_de_60_graus() {
    let (_, o) = cena_do_projeto_de_exemplo(320, 180, 4);
    assert_eq!(
        o.camera.projecao,
        Projecao::Perspectiva {
            campo_de_visao: 60.0
        }
    );
    assert_eq!(o.nome, "projeto");
}
