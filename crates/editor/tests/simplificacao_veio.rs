//! Simplificação de bloco (X7): a marca `uv_para_veio` de cada triângulo original sobrevive à
//! simplificação. Pintura herdada (UV de projeção padrão, `uv_para_veio = false`) não pode virar
//! veio real depois de a malha ser reduzida e relida.

use editor::simplificacao_bloco::{NivelDeReducao, calcular_previa_simplificacao};
use importador::Acompanhamento;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, CenaBruta, Eixo, Formato, Malha, NoBruto, Opcoes, montar};

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Malha densa (plano de `n × n` quadrados, 2 triângulos cada) com UVs de projeção e
/// `uv_para_veio` dado em todos os triângulos.
fn plano_com_uvs(n: usize, uv_para_veio: bool) -> Cena {
    let mut triangulos = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let (x0, y0) = (i as f64 * 10.0, j as f64 * 10.0);
            let (x1, y1) = (x0 + 10.0, y0 + 10.0);
            let uv = |x: f64, y: f64| [x / 100.0, y / 100.0];
            let p = |x: f64, y: f64| [x, y, 0.0];
            triangulos.push(Triangulo {
                posicoes: [p(x0, y0), p(x1, y0), p(x1, y1)],
                material: None,
                uvs: Some([uv(x0, y0), uv(x1, y0), uv(x1, y1)]),
                uv_para_veio,
            });
            triangulos.push(Triangulo {
                posicoes: [p(x0, y0), p(x1, y1), p(x0, y1)],
                material: None,
                uvs: Some([uv(x0, y0), uv(x1, y1), uv(x0, y1)]),
                uv_para_veio,
            });
        }
    }
    let bruta = CenaBruta {
        formato: Formato::Obj,
        nos: vec![NoBruto {
            nome: Some("Painel".into()),
            filhos: Vec::new(),
            matriz_local: IDENTIDADE,
            malha: Some(0),
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("Painel".into()),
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

#[test]
fn simplificar_nao_transforma_pintura_herdada_em_veio() {
    let cena = plano_com_uvs(30, false);
    let previa = calcular_previa_simplificacao(
        &cena,
        None,
        NivelDeReducao::Media50,
        &Acompanhamento::default(),
    )
    .expect("prévia");
    let triangulos = &previa.cena_simplificada.malhas[0].triangulos;
    assert!(
        triangulos.len() < cena.malhas[0].triangulos.len(),
        "a malha devia ter sido reduzida"
    );
    let com_uv: Vec<_> = triangulos.iter().filter(|t| t.uvs.is_some()).collect();
    assert!(!com_uv.is_empty(), "a simplificação devia manter as UVs");
    assert!(
        com_uv.iter().all(|t| !t.uv_para_veio),
        "a simplificação transformou pintura herdada (uv_para_veio = false) em veio real"
    );
}

#[test]
fn simplificar_mantem_veio_real_como_veio_real() {
    let cena = plano_com_uvs(30, true);
    let previa = calcular_previa_simplificacao(
        &cena,
        None,
        NivelDeReducao::Media50,
        &Acompanhamento::default(),
    )
    .expect("prévia");
    let triangulos = &previa.cena_simplificada.malhas[0].triangulos;
    assert!(
        triangulos
            .iter()
            .filter(|t| t.uvs.is_some())
            .all(|t| t.uv_para_veio)
    );
}
