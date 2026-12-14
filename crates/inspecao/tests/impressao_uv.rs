//! Impressão de geometria com UV e veio (N8): dois blocos com a mesma geometria mas com o
//! mapeamento girado (veio horizontal × vertical) não podem dar a mesma impressão, senão a
//! deduplicação junta blocos que não são iguais.

use importador::candidatas::Triangulo;
use importador::cena::{Cena, CenaBruta, Eixo, Formato, Malha, NoBruto, Opcoes, montar};
use inspecao::impressao_de_geometria;

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Um triângulo de 100 mm com as UVs dadas e a marca de veio dada.
fn cena_um_triangulo(uvs: [[f64; 2]; 3], uv_para_veio: bool) -> Cena {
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
            triangulos: vec![Triangulo {
                posicoes: [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]],
                material: None,
                uvs: Some(uvs),
                uv_para_veio,
            }],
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

const UVS: [[f64; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
/// As mesmas UVs giradas 90° (u' = -v, v' = u): o veio passa para a outra direção.
const UVS_GIRADAS: [[f64; 2]; 3] = [[0.0, 0.0], [0.0, 1.0], [-1.0, 1.0]];

#[test]
fn mesma_geometria_e_mesma_uv_dao_a_mesma_impressao() {
    let a = cena_um_triangulo(UVS, true);
    let b = cena_um_triangulo(UVS, true);
    assert_eq!(impressao_de_geometria(&a), impressao_de_geometria(&b));
}

#[test]
fn uv_girada_90_graus_muda_a_impressao() {
    let a = cena_um_triangulo(UVS, true);
    let b = cena_um_triangulo(UVS_GIRADAS, true);
    assert_ne!(
        impressao_de_geometria(&a),
        impressao_de_geometria(&b),
        "blocos com o veio girado não podem virar o mesmo recurso"
    );
}

#[test]
fn uv_para_veio_muda_a_impressao() {
    let a = cena_um_triangulo(UVS, true);
    let b = cena_um_triangulo(UVS, false);
    assert_ne!(
        impressao_de_geometria(&a),
        impressao_de_geometria(&b),
        "pintura herdada (uv_para_veio = false) não pode ser deduplicada com veio real"
    );
}
