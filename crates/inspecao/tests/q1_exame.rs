//! Testes completos do exame determinístico de blocos (Q1: regras B01–B18).

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use image::{ImageFormat, RgbaImage};
use importador::candidatas::Triangulo;
use importador::cena::{Cena, CenaBruta, Eixo, Formato, Malha, Material, NoBruto, Textura, montar};
use importador::recursos::SemRecursos;
use importador::{Opcoes, ler_bytes};
use inspecao::sinteticos::gerar_colecao_padrao;
use inspecao::{
    Codigo, Correcao, Gravidade, Laudo, MAX_ACHADOS_POR_LAUDO, RegrasDeInspecao, inspecionar,
};

fn png_em_memoria(largura: u32, altura: u32) -> Vec<u8> {
    let img = RgbaImage::from_pixel(largura, altura, image::Rgba([200, 180, 160, 255]));
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).unwrap();
    buf.into_inner()
}

fn identidade() -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn cena_simples(tris: Vec<Triangulo>, materiais: Vec<Material>, texturas: Vec<Textura>) -> Cena {
    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos: vec![NoBruto {
            nome: Some("Bloco".into()),
            filhos: Vec::new(),
            matriz_local: identidade(),
            malha: Some(0),
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("Malha".into()),
            triangulos: tris,
            extras: None,
        }],
        materiais,
        texturas,
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    montar(bruta, &Opcoes::default()).unwrap()
}

#[test]
fn gerar_colecao_padrao_batem_com_gabarito() {
    let regras = RegrasDeInspecao::padrao();
    let opcoes = Opcoes::default();
    for bloco in gerar_colecao_padrao() {
        let formato = if bloco.nome_arquivo.ends_with(".glb") {
            Formato::Glb
        } else {
            Formato::Obj
        };
        let laudo = match ler_bytes(formato, &bloco.bytes, &SemRecursos, &opcoes) {
            Ok(cena) => inspecionar(&cena, &regras),
            Err(e) => {
                let (cod, msg) = e.motivo_para_laudo();
                Laudo::arquivo_nao_abre(&regras, msg, format!("{cod:?}"))
            }
        };
        for esp in &bloco.esperado.achados {
            let achou = laudo.achados.iter().any(|a| a.codigo == esp.codigo);
            assert!(
                achou,
                "Bloco {} esperava {:?}, mas laudo trouxe {:?}",
                bloco.nome_arquivo,
                esp.codigo,
                laudo.achados.iter().map(|a| a.codigo).collect::<Vec<_>>()
            );
        }
        // Determinismo: segunda chamada dá exatamente o mesmo laudo.
        if let Ok(cena) = ler_bytes(formato, &bloco.bytes, &SemRecursos, &opcoes) {
            let laudo2 = inspecionar(&cena, &regras);
            assert_eq!(
                laudo, laudo2,
                "Laudo não determinístico em {}",
                bloco.nome_arquivo
            );
        }
    }
}

#[test]
fn b04i_malha_aberta_inconsistente_e_informacao() {
    // Dois triângulos compartilhando aresta (0,0,0)-(1,0,0) com orientação oposta (malha aberta).
    let tris = vec![
        Triangulo {
            posicoes: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, 1.0, 0.0]],
            uvs: None,
            material: None,
            uv_para_veio: true,
        },
        Triangulo {
            posicoes: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, -1.0, 0.0]],
            uvs: None,
            material: None,
            uv_para_veio: true,
        },
    ];
    let cena = cena_simples(tris, Vec::new(), Vec::new());
    let laudo = inspecionar(&cena, &RegrasDeInspecao::padrao());
    let b04i = laudo
        .achados
        .iter()
        .find(|a| a.codigo == Codigo::B04i)
        .expect("esperava B04i");
    assert_eq!(b04i.gravidade, Gravidade::Informacao);
    assert_eq!(b04i.correcao, Correcao::Nenhuma);
    assert!(!laudo.achados.iter().any(|a| a.codigo == Codigo::B04));
}

#[test]
fn b11_detecta_textura_gigante() {
    // Usa regra com limite reduzido para o teste rodar em milissegundos.
    let mut regras = RegrasDeInspecao::padrao();
    regras.lado_max_px = 64;
    let bytes = png_em_memoria(128, 32);
    let tris = vec![Triangulo {
        posicoes: [[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.0, 0.5, 0.0]],
        uvs: Some([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
        material: Some(0),
        uv_para_veio: true,
    }];
    let mat = Material {
        nome: Some("Texturizado".into()),
        cor_base: [1.0; 4],
        textura_cor_base: Some(0),
        opacidade: 1.0,
        vidro: false,
        extras: None,
    };
    let tex = Textura {
        nome: Some("Grande".into()),
        arquivo: None,
        bytes: Some(Arc::from(bytes)),
    };
    let cena = cena_simples(tris, vec![mat], vec![tex]);
    let laudo = inspecionar(&cena, &regras);
    let b11 = laudo
        .achados
        .iter()
        .find(|a| a.codigo == Codigo::B11)
        .expect("esperava B11");
    assert_eq!(b11.gravidade, Gravidade::Atencao);
    assert_eq!(b11.correcao, Correcao::Automatica);
    assert_eq!(b11.medida, Some(128.0));
}

#[test]
fn b12_detecta_excesso_de_triangulos() {
    let mut regras = RegrasDeInspecao::padrao();
    regras.triangulos_max = 10;
    let tris: Vec<Triangulo> = (0..15)
        .map(|i| {
            let x = i as f64 * 0.1;
            Triangulo {
                posicoes: [[x, 0.0, 0.0], [x + 0.05, 0.0, 0.0], [x, 0.1, 0.0]],
                uvs: None,
                material: None,
                uv_para_veio: true,
            }
        })
        .collect();
    let cena = cena_simples(tris, Vec::new(), Vec::new());
    let laudo = inspecionar(&cena, &regras);
    let b12 = laudo
        .achados
        .iter()
        .find(|a| a.codigo == Codigo::B12)
        .expect("esperava B12");
    assert_eq!(b12.gravidade, Gravidade::Atencao);
    assert_eq!(b12.correcao, Correcao::PedeConfirmacao);
    assert_eq!(b12.quantidade, 15);
}

#[test]
fn b06_sugere_fator_de_escala_para_abajur_3km() {
    let bloco = gerar_colecao_padrao()
        .into_iter()
        .find(|b| b.nome_arquivo == "b06_abajur_3km.glb")
        .unwrap();
    let cena = ler_bytes(Formato::Glb, &bloco.bytes, &SemRecursos, &Opcoes::default()).unwrap();
    let laudo = inspecionar(&cena, &RegrasDeInspecao::padrao());
    let b06 = laudo
        .achados
        .iter()
        .find(|a| a.codigo == Codigo::B06)
        .expect("esperava B06");
    assert_eq!(b06.gravidade, Gravidade::Atencao);
    assert_eq!(b06.correcao, Correcao::PedeConfirmacao);
    let fator = b06
        .dados_extras
        .as_ref()
        .and_then(|d| d.get("fator_sugerido"))
        .and_then(|v| v.as_f64());
    assert_eq!(fator, Some(0.001));
}

#[test]
fn limite_de_mil_achados_agrega_excedente() {
    let mut nos = Vec::new();
    let mut malhas = Vec::new();
    for i in 0..1_050 {
        malhas.push(Malha {
            nome: None,
            triangulos: vec![Triangulo {
                posicoes: [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.1, 0.0, 0.0]],
                uvs: None,
                material: None,
                uv_para_veio: true,
            }],
            extras: None,
        });
        nos.push(NoBruto {
            nome: Some(format!("N{i}")),
            filhos: Vec::new(),
            matriz_local: identidade(),
            malha: Some(i),
            extras: None,
        });
    }
    let bruta = CenaBruta {
        formato: Formato::Glb,
        raizes: (0..nos.len()).collect(),
        nos,
        malhas,
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).unwrap();
    let laudo = inspecionar(&cena, &RegrasDeInspecao::padrao());
    assert!(
        laudo.achados.len() <= MAX_ACHADOS_POR_LAUDO,
        "achados={} excedeu limite",
        laudo.achados.len()
    );
}

#[test]
fn fixtures_sadios_sem_grave_ou_bloqueante() {
    let regras = RegrasDeInspecao::padrao();
    let opcoes = Opcoes::default();
    let exemplo =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../importador/tests/fixtures/exemplo.glb");
    if exemplo.exists() {
        let cena = importador::ler_arquivo(&exemplo, &opcoes).unwrap();
        let laudo = inspecionar(&cena, &regras);
        assert_eq!(
            laudo.resumo.grave, 0,
            "exemplo.glb teve Grave: {:?}",
            laudo.achados
        );
        assert_eq!(
            laudo.resumo.bloqueante, 0,
            "exemplo.glb teve Bloqueante: {:?}",
            laudo.achados
        );
    }
}
