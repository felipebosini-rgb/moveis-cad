//! Provas da foto 360° (`panorama`) da foto final: a câmera que passa, a que é recusada, o tamanho
//! 2:1 e o nivelamento do alvo no JSON. Não precisa do Cycles nem de GPU.

use std::path::{Path, PathBuf};

use modelo::{Id, Projecao};
use render_cena::{ErroDaFoto, OpcoesDaFoto, Saida, exportar_para_pasta};
use serde_json::Value;
use vista3d::{CameraVista, CenaVista, MalhaMundo, ReferenciaObjeto};

/// Pasta temporária própria do teste, apagada no fim (mesmo se o teste cair).
struct Pasta(PathBuf);

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pasta_de(teste: &str) -> Pasta {
    let p = std::env::temp_dir().join(format!(
        "render-cena-panorama-{teste}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&p);
    Pasta(p)
}

/// Uma cena com um triângulo de cor lisa, sem textura (a exportação não gera PNG).
fn cena_de_um_triangulo() -> CenaVista {
    let malha = MalhaMundo {
        posicoes: vec![[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [0.0, 1000.0, 0.0]],
        triangulos: vec![[0, 1, 2]],
        cores: vec![[200, 120, 40, 255]],
        aparencias: vec![0],
        uvs: vec![[[0.0, 0.0]; 3]],
        ..Default::default()
    };
    let mut cena = CenaVista::vazia();
    cena.adicionar(
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        "Teste".into(),
        malha,
    );
    cena
}

/// Uma câmera de teste: perspectiva de 50 graus, olho e alvo dados, em mm com Z para cima.
fn camera(olho: [f64; 3], alvo: [f64; 3]) -> CameraVista {
    CameraVista {
        olho,
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 50.0,
        },
        perto: 1.0,
        longe: 100_000.0,
    }
}

/// As opções da foto com a câmera, a saída e o modo dados (o resto das opções é o da cena de texturas,
/// que só dá a luz).
fn opcoes(camera: CameraVista, panorama: bool, largura: u32, altura: u32) -> OpcoesDaFoto {
    let (_, base) = render_cena::cena_de_texturas();
    OpcoesDaFoto {
        nome: "panorama".into(),
        saida: Saida {
            limpar_ruido: false,
            largura,
            altura,
            amostras: 4,
            semente: 1,
        },
        camera,
        panorama,
        ..base
    }
}

/// O JSON da foto `panorama` na pasta.
fn json_da_foto(pasta: &Path) -> Value {
    let texto = std::fs::read_to_string(pasta.join("panorama.json")).expect("o JSON existe");
    serde_json::from_str(&texto).expect("o JSON lê")
}

#[test]
fn panorama_com_vista_paralela_exporta_e_sem_panorama_recusa() {
    let cena = cena_de_um_triangulo();
    let paralela = CameraVista {
        projecao: Projecao::Ortogonal { altura: 2000.0 },
        ..camera([0.0, -2000.0, 1600.0], [0.0, 0.0, 1600.0])
    };
    let pasta = pasta_de("paralela_sim");
    exportar_para_pasta(&cena, &opcoes(paralela, true, 4096, 2048), &pasta.0)
        .expect("a foto 360° aceita a vista paralela");
    let json = json_da_foto(&pasta.0);
    assert_eq!(json["camera"]["projecao"]["tipo"], "equirretangular");

    let pasta = pasta_de("paralela_nao");
    let erro = exportar_para_pasta(&cena, &opcoes(paralela, false, 4096, 2048), &pasta.0)
        .expect_err("sem panorama, a vista paralela é recusada");
    assert!(matches!(erro, ErroDaFoto::VistaParalela), "{erro}");
    assert!(!pasta.0.exists(), "a pasta não pode ser criada");
}

#[test]
fn panorama_olhando_reto_para_baixo_e_recusado() {
    let cena = cena_de_um_triangulo();
    // Olho em cima do alvo: a distância horizontal é zero.
    for (nome, alvo) in [("reto", [0.0, 0.0, 0.0]), ("quase", [0.009, 0.0, 0.0])] {
        let pasta = pasta_de(&format!("reto_{nome}"));
        let erro = exportar_para_pasta(
            &cena,
            &opcoes(camera([0.0, 0.0, 1600.0], alvo), true, 4096, 2048),
            &pasta.0,
        )
        .expect_err(nome);
        assert!(
            matches!(&erro, ErroDaFoto::CameraInvalida(m) if m.contains("reto para cima ou para baixo")),
            "{nome}: {erro}"
        );
        assert!(!pasta.0.exists(), "{nome}: a pasta não pode ser criada");
    }
}

#[test]
fn panorama_com_numero_que_nao_e_finito_e_recusado() {
    let cena = cena_de_um_triangulo();
    let pasta = pasta_de("nan");
    let erro = exportar_para_pasta(
        &cena,
        &opcoes(
            camera([0.0, -2000.0, 1600.0], [f64::NAN, 0.0, 1600.0]),
            true,
            4096,
            2048,
        ),
        &pasta.0,
    )
    .expect_err("alvo com NaN");
    assert!(matches!(erro, ErroDaFoto::CameraInvalida(_)), "{erro}");
    assert!(!pasta.0.exists());
}

#[test]
fn panorama_exige_largura_o_dobro_da_altura() {
    let cena = cena_de_um_triangulo();
    let c = camera([0.0, -2000.0, 1600.0], [0.0, 0.0, 1600.0]);
    for (largura, altura) in [(4096, 2047), (2048, 2048), (4097, 2048)] {
        let pasta = pasta_de(&format!("razao_{largura}_{altura}"));
        let erro = exportar_para_pasta(&cena, &opcoes(c, true, largura, altura), &pasta.0)
            .expect_err("razão diferente de 2:1");
        assert!(
            matches!(&erro, ErroDaFoto::OpcaoInvalida(m) if m.contains("dobro da altura")),
            "{largura}x{altura}: {erro}"
        );
        assert!(
            !pasta.0.exists(),
            "{largura}x{altura}: a pasta não pode ser criada"
        );
    }
    let pasta = pasta_de("razao_ok");
    exportar_para_pasta(&cena, &opcoes(c, true, 4096, 2048), &pasta.0)
        .expect("4096 por 2048 é 2:1 e sai");
}

#[test]
fn panorama_com_camera_inclinada_nivela_o_alvo_no_json() {
    let cena = cena_de_um_triangulo();
    // Olho a 1,6 m de altura e 2 m do alvo (no chão): a câmera olha para baixo.
    let pasta = pasta_de("inclinada");
    exportar_para_pasta(
        &cena,
        &opcoes(
            camera([0.0, -2000.0, 1600.0], [0.0, 0.0, 0.0]),
            true,
            4096,
            2048,
        ),
        &pasta.0,
    )
    .expect("a foto 360° com câmera inclinada sai");
    let json = json_da_foto(&pasta.0);
    let olho = &json["camera"]["olho"];
    let alvo = &json["camera"]["alvo"];
    assert_eq!(alvo[1], olho[1], "o alvo fica na altura do olho");
    assert_eq!(json["camera"]["cima"], serde_json::json!([0.0, 1.0, 0.0]));
    assert_eq!(json["camera"]["projecao"]["tipo"], "equirretangular");
}

#[test]
fn sem_panorama_a_perspectiva_sai_como_antes() {
    let cena = cena_de_um_triangulo();
    let pasta = pasta_de("perspectiva");
    exportar_para_pasta(
        &cena,
        &opcoes(
            camera([0.0, -2000.0, 1600.0], [0.0, 0.0, 0.0]),
            false,
            640,
            360,
        ),
        &pasta.0,
    )
    .expect("a perspectiva sem panorama sai");
    let json = json_da_foto(&pasta.0);
    assert_eq!(
        json["camera"]["projecao"],
        serde_json::json!({"tipo": "perspectiva", "campo_de_visao_graus": 50.0})
    );
    // Sem panorama, o alvo não é nivelado: a altura do alvo é a de antes (0 mm, na origem).
    assert_ne!(json["camera"]["alvo"][1], json["camera"]["olho"][1]);
}

#[test]
fn panorama_tem_largura_minima_e_limite_de_pixels() {
    let cena = cena_de_um_triangulo();
    let c = camera([0.0, -2000.0, 1600.0], [0.0, 0.0, 1600.0]);
    let recusados = [
        (32, 16, "pelo menos 64 pixels"),
        (11312, 5656, "grande demais"),
    ];
    for (largura, altura, trecho) in recusados {
        let pasta = pasta_de(&format!("tamanho_{largura}_{altura}"));
        let erro = exportar_para_pasta(&cena, &opcoes(c, true, largura, altura), &pasta.0)
            .expect_err("tamanho fora dos limites da foto 360°");
        assert!(
            matches!(&erro, ErroDaFoto::OpcaoInvalida(m) if m.contains(trecho)),
            "{largura}x{altura}: {erro}"
        );
        assert!(
            !pasta.0.exists(),
            "{largura}x{altura}: a pasta não pode ser criada"
        );
    }
    for (largura, altura) in [(64, 32), (4096, 2048)] {
        let pasta = pasta_de(&format!("tamanho_ok_{largura}_{altura}"));
        exportar_para_pasta(&cena, &opcoes(c, true, largura, altura), &pasta.0)
            .unwrap_or_else(|e| panic!("{largura}x{altura} tem de sair: {e}"));
    }
}

#[test]
fn panorama_nivela_o_alvo_na_altura_do_olho_sem_trocar_x_e_y() {
    // Olho (1000, 2000, 1500) mm e alvo (4000, 6000, 300) mm: a vista vai 3 m em X e 4 m em Y.
    // No glTF (x = X, y = Z, z = -Y), alvo − olho = (3,0 ; 0,0 ; −4,0) m, com o alvo nivelado.
    let cena = cena_de_um_triangulo();
    let pasta = pasta_de("nivel_xy");
    exportar_para_pasta(
        &cena,
        &opcoes(
            camera([1000.0, 2000.0, 1500.0], [4000.0, 6000.0, 300.0]),
            true,
            4096,
            2048,
        ),
        &pasta.0,
    )
    .expect("a foto 360° sai");
    let json = json_da_foto(&pasta.0);
    let olho = &json["camera"]["olho"];
    let alvo = &json["camera"]["alvo"];
    let esperado = [3.0, 0.0, -4.0];
    for k in 0..3 {
        let diferenca = alvo[k].as_f64().unwrap() - olho[k].as_f64().unwrap();
        assert!(
            (diferenca - esperado[k]).abs() < 1e-4,
            "eixo glTF {k}: alvo − olho = {diferenca} m, esperado {} m",
            esperado[k]
        );
    }
}
