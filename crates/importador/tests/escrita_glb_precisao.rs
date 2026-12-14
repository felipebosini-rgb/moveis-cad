//! Precisão da versão limpa GLB longe da origem (N6): a posição de cada vértice relida tem de
//! ficar a menos de 0,01 mm do original, mesmo a vários km da origem. As posições em f32 em metros
//! perdiam 0,22 mm a 5 km; a malha agora é gravada relativa ao centro dela e o deslocamento vai na
//! matriz do nó (f64).

use importador::candidatas::Triangulo;
use importador::cena::{Cena, CenaBruta, Eixo, Formato, Malha, NoBruto, Opcoes, montar};
use importador::escrita_glb::escrever_glb;
use importador::gltf::ler_glb;

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Caixa de `largura × altura × profundidade` (mm) com os vértices já deslocados por `origem`
/// (mm), como um OBJ grava quando o bloco está longe da origem.
fn caixa_em(origem: [f64; 3], largura: f64, altura: f64, profundidade: f64) -> Vec<Triangulo> {
    let p = [
        [0.0, 0.0, 0.0],
        [largura, 0.0, 0.0],
        [largura, altura, 0.0],
        [0.0, altura, 0.0],
        [0.0, 0.0, profundidade],
        [largura, 0.0, profundidade],
        [largura, altura, profundidade],
        [0.0, altura, profundidade],
    ]
    .map(|v| [v[0] + origem[0], v[1] + origem[1], v[2] + origem[2]]);
    let faces = [
        (0, 2, 1),
        (0, 3, 2),
        (4, 5, 6),
        (4, 6, 7),
        (0, 1, 5),
        (0, 5, 4),
        (3, 7, 6),
        (3, 6, 2),
        (0, 4, 7),
        (0, 7, 3),
        (1, 2, 6),
        (1, 6, 5),
    ];
    faces
        .into_iter()
        .map(|(a, b, c)| Triangulo {
            posicoes: [p[a], p[b], p[c]],
            material: None,
            uvs: None,
            uv_para_veio: true,
        })
        .collect()
}

fn cena_mm(triangulos: Vec<Triangulo>) -> Cena {
    let bruta = CenaBruta {
        formato: Formato::Obj,
        nos: vec![NoBruto {
            nome: Some("Bloco".into()),
            filhos: Vec::new(),
            matriz_local: IDENTIDADE,
            malha: Some(0),
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("Bloco".into()),
            triangulos,
            extras: None,
        }],
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    montar(bruta, &Opcoes::default()).expect("montar cena")
}

/// Vértices no mundo (mm), depois de aplicar a matriz global do nó.
fn vertices_mm(cena: &Cena) -> Vec<[f64; 3]> {
    let mut pts = Vec::new();
    for no in &cena.nos {
        let Some(m) = no.malha else { continue };
        for tri in &cena.malhas[m].triangulos {
            for v in tri.posicoes {
                let w = &no.matriz_global;
                let x = w[0] * v[0] + w[4] * v[1] + w[8] * v[2] + w[12];
                let y = w[1] * v[0] + w[5] * v[1] + w[9] * v[2] + w[13];
                let z = w[2] * v[0] + w[6] * v[1] + w[10] * v[2] + w[14];
                pts.push([
                    x * cena.mm_por_unidade,
                    y * cena.mm_por_unidade,
                    z * cena.mm_por_unidade,
                ]);
            }
        }
    }
    pts
}

/// Maior distância (mm) de um vértice relido ao vértice original mais próximo.
fn erro_maximo_mm(original: &[[f64; 3]], relido: &[[f64; 3]]) -> f64 {
    relido
        .iter()
        .map(|r| {
            original
                .iter()
                .map(|o| {
                    ((o[0] - r[0]).powi(2) + (o[1] - r[1]).powi(2) + (o[2] - r[2]).powi(2)).sqrt()
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

fn erro_ida_e_volta_mm(distancia_mm: f64) -> f64 {
    let origem = [distancia_mm, distancia_mm, 0.0];
    let original = cena_mm(caixa_em(origem, 600.0, 400.0, 18.0));
    let esperados = vertices_mm(&original);
    let bytes = escrever_glb(&original).expect("escrever GLB");
    let relida = ler_glb(&bytes, &Opcoes::default()).expect("ler GLB");
    erro_maximo_mm(&esperados, &vertices_mm(&relida))
}

#[test]
fn vertices_ficam_a_menos_de_centesimo_de_mm_de_1_a_9_km() {
    for km in [1.0, 5.0, 9.0] {
        let erro = erro_ida_e_volta_mm(km * 1_000_000.0);
        assert!(
            erro < 0.01,
            "a {km} km da origem o erro de ida e volta é {erro:.6} mm (limite 0,01 mm)"
        );
    }
}

#[test]
fn bloco_perto_da_origem_continua_exato() {
    let erro = erro_ida_e_volta_mm(0.0);
    assert!(erro < 0.001, "perto da origem o erro é {erro:.6} mm");
}
