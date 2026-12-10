//! Peças comuns dos testes: gerador de .skp sintético (pelo próprio escritor da OpenSKP) e opções.
//!
//! Tudo aqui é sintético (nenhum arquivo de pessoa). Coordenadas em polegadas, a unidade interna do formato.
#![allow(dead_code)]

pub mod medicao;

use std::path::{Path, PathBuf};

use leitor_skp::Opcoes;
use openskp::create::{
    DefinitionOptions, FaceOptions, InstanceOptions, TextureMaterialOptions, UvPoint, create,
};

/// Opções do produto, mas sem a trava de leituras simultâneas: os testes de um mesmo binário rodam em
/// paralelo, e alguns deixam threads soltas de propósito. A trava é testada em `ocupado.rs`.
pub fn opcoes_padrao() -> Opcoes {
    Opcoes {
        leituras_simultaneas_maximas: usize::MAX,
        ..Opcoes::default()
    }
}

/// Um .skp pequeno: uma face vermelha de 100 x 100 na raiz, e uma definição "Caixa" com uma face de
/// 50 x 50 colocada duas vezes. São 8 triângulos nas definições (cada face com 2 triângulos de frente
/// e 2 de verso, nas duas definições: a raiz e a "Caixa") e 2 instâncias.
pub fn gerar_skp() -> Vec<u8> {
    let mut b = create();
    let vermelho = b
        .add_material("Vermelho", [255, 0, 0], None)
        .expect("material");
    // A definição vem antes de qualquer face da raiz (o escritor recusa a ordem inversa).
    let mut definicao = b
        .add_component_definition("Caixa", &DefinitionOptions::default())
        .expect("definição");
    definicao
        .add_face(
            &[
                [0.0, 0.0, 0.0],
                [50.0, 0.0, 0.0],
                [50.0, 50.0, 0.0],
                [0.0, 50.0, 0.0],
            ],
            &FaceOptions::default(),
        )
        .expect("face da definição");
    let handle = definicao.close().expect("fechar a definição");
    b.add_face(
        &[
            [0.0, 0.0, 0.0],
            [100.0, 0.0, 0.0],
            [100.0, 100.0, 0.0],
            [0.0, 100.0, 0.0],
        ],
        &FaceOptions {
            material: Some(vermelho),
            ..Default::default()
        },
    )
    .expect("face da raiz");
    for x in [200.0, 300.0] {
        b.add_instance(
            handle,
            &InstanceOptions {
                translation: [x, 0.0, 0.0],
                ..Default::default()
            },
        )
        .expect("instância");
    }
    b.to_bytes().expect("bytes do .skp")
}

/// Uma cadeia de componentes, para testar os limites da montagem. A base é uma face; cada uma das
/// `profundidade` definições seguintes tem `por_nivel` instâncias da anterior (deslocadas, para não
/// empilhar no mesmo lugar); a raiz tem uma instância da última. A montagem tem, no total,
/// `por_nivel^0 + ... + por_nivel^profundidade` instâncias: com `por_nivel = 2` e profundidade 13,
/// são 16.383. Tudo sintético, pelo escritor da OpenSKP.
pub fn gerar_cadeia(profundidade: usize, por_nivel: usize) -> Vec<u8> {
    let mut b = create();
    let quadrado = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    // A definição vem antes de quem a usa (o escritor recusa a ordem inversa).
    let mut anterior = {
        let mut base = b
            .add_component_definition("N0", &DefinitionOptions::default())
            .expect("definição da base");
        base.add_face(&quadrado, &FaceOptions::default())
            .expect("face da base");
        base.close().expect("fechar a base")
    };
    for nivel in 1..=profundidade {
        let mut definicao = b
            .add_component_definition(&format!("N{nivel}"), &DefinitionOptions::default())
            .expect("definição da cadeia");
        for i in 0..por_nivel {
            definicao
                .add_instance(
                    anterior,
                    &InstanceOptions {
                        translation: [i as f64 * 20.0, 0.0, 0.0],
                        ..Default::default()
                    },
                )
                .expect("instância da anterior");
        }
        anterior = definicao.close().expect("fechar a definição da cadeia");
    }
    b.add_instance(anterior, &InstanceOptions::default())
        .expect("instância na raiz");
    b.to_bytes().expect("bytes da cadeia")
}

/// PNG pequeno com listras (3 canais), feito pela própria OpenSKP.
pub fn png_de_madeira() -> Vec<u8> {
    let (largura, altura) = (16u32, 16u32);
    let mut pixels = Vec::with_capacity((largura * altura * 3) as usize);
    for y in 0..altura {
        for _x in 0..largura {
            // Listras horizontais (veio "de U" = na direção do eixo X do desenho).
            let escuro = (y / 4) % 2 == 0;
            let cor = if escuro {
                [120u8, 74, 36]
            } else {
                [196u8, 150, 92]
            };
            pixels.extend_from_slice(&cor);
        }
    }
    openskp::glb_textures::encode_png_u8(&pixels, largura, altura, 3).expect("PNG de teste")
}

/// Uma chapa de 24 x 12 x 0,75 polegadas (610 x 305 x 19 mm) feita de seis faces. As duas faces
/// grandes (topo e base) levam a textura de madeira com UV explícito, alinhada ao eixo X. Serve para
/// ver se o veio chega até o importador.
pub fn gerar_chapa_texturizada() -> Vec<u8> {
    let mut b = create();
    let madeira = b
        .add_texture_material_bytes(
            "Madeira",
            &png_de_madeira(),
            &TextureMaterialOptions::default(),
        )
        .expect("textura de madeira");
    let (c, l, e) = (24.0, 12.0, 0.75);
    let uv = |p: [f64; 3], u: f64, v: f64| -> UvPoint { (p, [u, v]) };
    // Topo (z = e) e base (z = 0): mesma malha de UV, com os três primeiros pontos dando o mapa afim.
    let topo = [[0.0, 0.0, e], [c, 0.0, e], [c, l, e], [0.0, l, e]];
    let base = [[0.0, 0.0, 0.0], [c, 0.0, 0.0], [c, l, 0.0], [0.0, l, 0.0]];
    for quad in [topo, base] {
        b.add_face(
            &quad,
            &FaceOptions {
                material: Some(madeira),
                back_material: Some(madeira),
                front_uv: Some(vec![
                    uv(quad[0], 0.0, 0.0),
                    uv(quad[1], 1.0, 0.0),
                    uv(quad[2], 1.0, 1.0),
                ]),
                ..Default::default()
            },
        )
        .expect("face texturizada");
    }
    // Quatro laterais, sem material.
    let laterais = [
        [[0.0, 0.0, 0.0], [c, 0.0, 0.0], [c, 0.0, e], [0.0, 0.0, e]],
        [[c, 0.0, 0.0], [c, l, 0.0], [c, l, e], [c, 0.0, e]],
        [[c, l, 0.0], [0.0, l, 0.0], [0.0, l, e], [c, l, e]],
        [[0.0, l, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, e], [0.0, l, e]],
    ];
    for lateral in laterais {
        b.add_face(&lateral, &FaceOptions::default())
            .expect("face lateral");
    }
    b.to_bytes().expect("bytes da chapa")
}

/// Lista os .skp do primeiro nível da pasta, em ordem de nome.
pub fn listar_skp(pasta: &Path) -> Vec<PathBuf> {
    let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta)
        .unwrap_or_else(|e| panic!("pasta de arquivos .skp ilegível: {e}"))
        .filter_map(Result::ok)
        .map(|entrada| entrada.path())
        .filter(|caminho| {
            caminho.is_file()
                && caminho
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("skp"))
        })
        .collect();
    arquivos.sort();
    arquivos
}
