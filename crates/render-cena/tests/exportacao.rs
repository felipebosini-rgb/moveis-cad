//! Provas do exportador de cena do render: o `.glb` é bem formado, o JSON volta igual, os eixos
//! estão certos e a saída é determinística. Não precisa do Cycles nem de GPU.

use render_cena::{
    Camera, CenaRender, PecaRender, ProjecaoDaCamera, VERSAO_DA_CENA, cena_de_lateralidade,
    cozinha_de_teste, escrever_glb, para_gltf, para_gltf_direcao,
};
use serde_json::Value;

fn u32_le(b: &[u8], pos: usize) -> usize {
    u32::from_le_bytes(b[pos..pos + 4].try_into().unwrap()) as usize
}

/// Separa o `.glb` em (JSON, BIN), conferindo cabeçalho, tamanhos e alinhamento.
fn abrir_glb(glb: &[u8]) -> (Value, &[u8]) {
    assert_eq!(&glb[0..4], b"glTF");
    assert_eq!(u32_le(glb, 4), 2, "versão do glTF");
    assert_eq!(u32_le(glb, 8), glb.len(), "tamanho total no cabeçalho");
    let tam_json = u32_le(glb, 12);
    assert_eq!(&glb[16..20], b"JSON");
    assert_eq!(tam_json % 4, 0, "trecho JSON alinhado em 4 bytes");
    let json = serde_json::from_slice(&glb[20..20 + tam_json]).expect("JSON do glTF");
    let inicio_bin = 20 + tam_json;
    let tam_bin = u32_le(glb, inicio_bin);
    assert_eq!(&glb[inicio_bin + 4..inicio_bin + 8], b"BIN\0");
    assert_eq!(tam_bin % 4, 0, "trecho BIN alinhado em 4 bytes");
    assert_eq!(
        inicio_bin + 8 + tam_bin,
        glb.len(),
        "o BIN termina no fim do arquivo"
    );
    (json, &glb[inicio_bin + 8..])
}

fn triangulos_de(pecas: &[PecaRender]) -> usize {
    pecas.iter().map(|p| p.triangulos.len()).sum()
}

#[test]
fn glb_da_cozinha_e_bem_formado() {
    let cozinha = cozinha_de_teste(640, 360, 8);
    let glb = escrever_glb(&cozinha.pecas);
    let (json, bin) = abrir_glb(&glb);

    assert_eq!(json["asset"]["version"], "2.0");
    assert_eq!(
        json["buffers"][0]["byteLength"].as_u64().unwrap() as usize,
        bin.len()
    );
    let n_pecas = cozinha
        .pecas
        .iter()
        .filter(|p| !p.triangulos.is_empty())
        .count();
    assert_eq!(json["nodes"].as_array().unwrap().len(), n_pecas);
    assert_eq!(json["meshes"].as_array().unwrap().len(), n_pecas);

    // Todo acessor cabe no BIN; todo índice aponta para um vértice que existe.
    let vistas = json["bufferViews"].as_array().unwrap();
    for v in vistas {
        let fim = v["byteOffset"].as_u64().unwrap() + v["byteLength"].as_u64().unwrap();
        assert!(fim as usize <= bin.len(), "bufferView passa do BIN");
    }
    let mut triangulos = 0usize;
    for malha in json["meshes"].as_array().unwrap() {
        let prim = &malha["primitives"][0];
        let n_vert =
            json["accessors"][prim["attributes"]["POSITION"].as_u64().unwrap() as usize]["count"]
                .as_u64()
                .unwrap() as usize;
        let acessor_ind = &json["accessors"][prim["indices"].as_u64().unwrap() as usize];
        let n_ind = acessor_ind["count"].as_u64().unwrap() as usize;
        assert_eq!(n_ind % 3, 0);
        triangulos += n_ind / 3;
        let vista = &vistas[acessor_ind["bufferView"].as_u64().unwrap() as usize];
        let ini = vista["byteOffset"].as_u64().unwrap() as usize;
        for i in 0..n_ind {
            let ind = u32::from_le_bytes(bin[ini + i * 4..ini + i * 4 + 4].try_into().unwrap());
            assert!(
                (ind as usize) < n_vert,
                "índice {ind} fora de {n_vert} vértices"
            );
        }
        let material = prim["material"].as_u64().unwrap() as usize;
        assert!(material < json["materials"].as_array().unwrap().len());
    }
    assert_eq!(triangulos, triangulos_de(&cozinha.pecas));
}

#[test]
fn glb_e_deterministico() {
    let a = escrever_glb(&cozinha_de_teste(640, 360, 8).pecas);
    let b = escrever_glb(&cozinha_de_teste(640, 360, 8).pecas);
    assert_eq!(a, b, "a mesma cozinha tem de dar os mesmos bytes");
}

#[test]
fn materiais_iguais_sao_aproveitados() {
    let cozinha = cozinha_de_teste(640, 360, 8);
    let glb = escrever_glb(&cozinha.pecas);
    let (json, _) = abrir_glb(&glb);
    let mut distintos: Vec<&render_cena::MaterialRender> = Vec::new();
    for p in cozinha.pecas.iter().filter(|p| !p.triangulos.is_empty()) {
        if !distintos.contains(&&p.material) {
            distintos.push(&p.material);
        }
    }
    let n_pecas = cozinha
        .pecas
        .iter()
        .filter(|p| !p.triangulos.is_empty())
        .count();
    assert!(
        distintos.len() < n_pecas,
        "a cozinha repete materiais (várias portas iguais)"
    );
    assert_eq!(json["materials"].as_array().unwrap().len(), distintos.len());
}

#[test]
fn cor_srgb_vira_linear() {
    let m = render_cena::MaterialRender::de_srgb("teste", [255, 128, 0, 255], 0.5, 0.0);
    assert!((m.cor_linear[0] - 1.0).abs() < 1e-6);
    // sRGB 128 -> 0,2158 linear
    assert!(
        (m.cor_linear[1] - 0.2158).abs() < 1e-3,
        "{}",
        m.cor_linear[1]
    );
    assert_eq!(m.cor_linear[2], 0.0);
}

#[test]
fn eixos_do_programa_para_o_gltf() {
    // Programa: X direita, Y fundo, Z cima (mm). glTF: X direita, Y cima, -Z fundo (m).
    assert_eq!(para_gltf([1000.0, 2000.0, 3000.0]), [1.0, 3.0, -2.0]);
    assert_eq!(para_gltf_direcao([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]);
    assert_eq!(para_gltf_direcao([0.0, 1.0, 0.0]), [0.0, 0.0, -1.0]);
}

#[test]
fn json_da_cena_volta_igual() {
    let cena = cozinha_de_teste(1280, 720, 64).cena;
    assert_eq!(cena.versao, VERSAO_DA_CENA);
    let volta: CenaRender = serde_json::from_str(&cena.para_json()).unwrap();
    assert_eq!(volta, cena);
}

#[test]
fn camera_da_cozinha_olha_para_os_armarios() {
    let c = cozinha_de_teste(1280, 720, 64);
    let cam = &c.cena.camera;
    // A câmera está acima do piso e a uma distância razoável do alvo (1 a 8 m).
    assert!(
        cam.olho[1] > 1.0 && cam.olho[1] < 2.5,
        "altura dos olhos {}",
        cam.olho[1]
    );
    let d = (0..3)
        .map(|i| (cam.olho[i] - cam.alvo[i]).powi(2))
        .sum::<f32>()
        .sqrt();
    assert!((1.0..8.0).contains(&d), "distância {d}");
    let n = c.cena.sol.direcao.iter().map(|v| v * v).sum::<f32>().sqrt();
    assert!(
        (n - 1.0).abs() < 1e-3,
        "a direção do sol tem de ser unitária"
    );
    assert!(c.cena.sol.direcao[1] > 0.3, "sol acima do horizonte");
}

/// Normais dos triângulos para fora: o motor sombreia por face e o sentido do enrolamento
/// decide de que lado fica a "frente" da face.
#[test]
fn caixas_da_lateralidade_tem_triangulos_para_fora() {
    let c = cena_de_lateralidade(320, 180, 4);
    for peca in c.pecas.iter().filter(|p| p.nome != "Piso") {
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for t in &peca.triangulos {
            for p in t {
                for k in 0..3 {
                    min[k] = min[k].min(p[k]);
                    max[k] = max[k].max(p[k]);
                }
            }
        }
        let centro = [0, 1, 2].map(|k| (min[k] + max[k]) / 2.0);
        for t in &peca.triangulos {
            let u = [0, 1, 2].map(|k| t[1][k] - t[0][k]);
            let v = [0, 1, 2].map(|k| t[2][k] - t[0][k]);
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let para_fora = [0, 1, 2].map(|k| t[0][k] - centro[k]);
            let dot: f32 = (0..3).map(|k| n[k] * para_fora[k]).sum();
            assert!(dot > 0.0, "triângulo virado para dentro em {}", peca.nome);
        }
    }
}

#[test]
fn vermelho_fica_a_direita_do_azul_no_arquivo() {
    let c = cena_de_lateralidade(320, 180, 4);
    let x_max = |nome: &str| {
        c.pecas
            .iter()
            .find(|p| p.nome.starts_with(nome))
            .unwrap()
            .triangulos
            .iter()
            .flatten()
            .map(|p| p[0])
            .fold(f32::MIN, f32::max)
    };
    assert!(x_max("Vermelha") > 0.5 && x_max("Azul") < 0.0);
}

#[test]
fn cenas_de_ceu_so_diferem_no_alvo_e_o_glb_vazio_e_valido() {
    let a = render_cena::cena_de_ceu(true);
    let b = render_cena::cena_de_ceu(false);
    assert_eq!(a.cena.sol, b.cena.sol, "o sol é o mesmo nas duas");
    assert_eq!(a.cena.camera.olho, b.cena.camera.olho);
    assert_ne!(a.cena.camera.alvo, b.cena.camera.alvo);
    // O alvo da primeira fica na direção do sol; o da segunda, no lado oposto (horizontal).
    let dir = a.cena.sol.direcao;
    let dot = |v: [f32; 3]| v[0] * dir[0] + v[2] * dir[2];
    assert!(dot(a.cena.camera.alvo) > 0.0 && dot(b.cena.camera.alvo) < 0.0);
    assert_eq!(a.cena.sol.lux, [0.0; 3], "só a luz do céu");
    let glb = escrever_glb(&a.pecas);
    let (json, bin) = abrir_glb(&glb);
    assert_eq!(json["nodes"].as_array().unwrap().len(), 0);
    assert!(bin.is_empty());
}

#[test]
fn projecao_perspectiva_vai_e_volta_no_json() {
    let camera = Camera {
        olho: [0.0, -4.0, 1.0],
        alvo: [0.0, 0.0, 0.45],
        cima: [0.0, 1.0, 0.0],
        projecao: ProjecaoDaCamera::Perspectiva {
            campo_de_visao_graus: 50.0,
        },
        exposicao_ev: 11.0,
    };
    let texto = serde_json::to_string(&camera).unwrap();
    assert!(
        texto.contains(r#""projecao":{"tipo":"perspectiva","campo_de_visao_graus":50.0}"#),
        "{texto}"
    );
    let volta: Camera = serde_json::from_str(&texto).unwrap();
    assert_eq!(volta, camera);
}

#[test]
fn projecao_equirretangular_vai_e_volta_no_json() {
    let camera = Camera {
        olho: [0.0, -4.0, 1.0],
        alvo: [0.0, 0.0, 1.0],
        cima: [0.0, 1.0, 0.0],
        projecao: ProjecaoDaCamera::Equirretangular,
        exposicao_ev: 11.0,
    };
    let texto = serde_json::to_string(&camera).unwrap();
    assert!(
        texto.contains(r#""projecao":{"tipo":"equirretangular"}"#),
        "{texto}"
    );
    let volta: Camera = serde_json::from_str(&texto).unwrap();
    assert_eq!(volta, camera);
}

#[test]
fn versao_do_adaptador_bate_com_a_do_exportador() {
    // O adaptador C++ recusa a cena de outra versão: a constante dele tem de ser a deste pacote.
    let caminho = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../render-cycles/adaptador/main.cpp"
    );
    let fonte = std::fs::read_to_string(caminho).expect("o adaptador existe");
    let versao_do_adaptador = fonte.lines().find_map(|linha| {
        let resto = linha
            .trim()
            .strip_prefix("constexpr unsigned VERSAO_DA_CENA = ")?;
        resto.get(..resto.find(';')?)?.trim().parse::<u32>().ok()
    });
    let versao_do_adaptador =
        versao_do_adaptador.expect("main.cpp tem `constexpr unsigned VERSAO_DA_CENA = N;`");
    assert_eq!(
        versao_do_adaptador, VERSAO_DA_CENA,
        "versão da cena no adaptador"
    );
}

#[test]
fn cena_sem_projecao_e_erro_ao_ler() {
    let cena = cozinha_de_teste(1280, 720, 64).cena;
    let mut json: Value = serde_json::from_str(&cena.para_json()).unwrap();
    json["camera"]
        .as_object_mut()
        .expect("a câmera é um objeto")
        .remove("projecao");
    assert!(serde_json::from_value::<CenaRender>(json).is_err());
}
