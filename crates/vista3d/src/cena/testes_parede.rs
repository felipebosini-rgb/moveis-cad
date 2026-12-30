//! Testes da malha de parede com as pontas da junção (B2a): sólido fechado, normais para fora, volume
//! certo e pontas nos cantos da junção. Paredes de 150 mm, `Centro`, altura 2700 mm.
//!
//! As contas à mão estão nos comentários de cada teste. O volume é a soma, com sinal, dos tetraedros da
//! origem (divergência): positivo quando as normais saem para fora.

use std::collections::HashMap;

use modelo::juncao::{AvisoDaJuncao, ParedeGeo, juntar};
use modelo::{
    Ambiente, Fase, Id, LadoReferencia, Material, Nivel, Parede, PontoPlanta, Projeto,
    TipoMaterial, Transformacao,
};

use super::{
    CenaVista, CenasImportadas, ChavesDasTexturas, ImagensDoCatalogo, MalhasDoModeloLivre,
    ParedesADemolir, ReferenciaObjeto,
};

use super::ObjetoVista;
use super::malha::{EixoLocal, MalhaMundo};
use super::parede::{faces_da_parede, malha_com_pontas};
use crate::matematica::{V3, cruz, dot, normalizar, subtrair};

const ALTURA: f64 = 2700.0;

fn parede_de(de: (f64, f64), ate: (f64, f64)) -> Parede {
    Parede {
        ambiente: Id::<Ambiente>::novo(),
        nivel: None,
        inicio: PontoPlanta::novo(de.0, de.1),
        fim: PontoPlanta::novo(ate.0, ate.1),
        espessura: 150.0,
        altura: ALTURA,
        lado_referencia: LadoReferencia::Centro,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

/// A `ParedeGeo` de uma parede, sem junção ainda.
fn geo_de(de: (f64, f64), ate: (f64, f64)) -> ParedeGeo {
    ParedeGeo::nova(Id::novo(), &parede_de(de, ate)).expect("parede com corpo")
}

/// `geo_de` com o sentido dado: com `inverte`, a parede vai de `ate` até `de` (a quina pode ser o fim dela).
fn geo_no_sentido(de: (f64, f64), ate: (f64, f64), inverte: bool) -> ParedeGeo {
    if inverte {
        geo_de(ate, de)
    } else {
        geo_de(de, ate)
    }
}

/// Como `geo_de`, com `lado_referencia` dado.
fn geo_com_lado(de: (f64, f64), ate: (f64, f64), lado: LadoReferencia) -> ParedeGeo {
    let mut p = parede_de(de, ate);
    p.lado_referencia = lado;
    ParedeGeo::nova(Id::novo(), &p).expect("parede com corpo")
}

/// Como `geo_de`, com espessura e `lado_referencia` dados.
fn geo_com_lado_espessura(
    de: (f64, f64),
    ate: (f64, f64),
    espessura: f64,
    lado: LadoReferencia,
) -> ParedeGeo {
    let mut p = parede_de(de, ate);
    p.espessura = espessura;
    p.lado_referencia = lado;
    ParedeGeo::nova(Id::novo(), &p).expect("parede com corpo")
}

/// O sistema local da parede no mundo: x ao longo de `u`, y pela normal `n` a partir da face `f[0]`, z para
/// cima. Assim `t(x, y, z) = inicio + u·x + n·(y + f[0]) + z`.
fn t_da(g: &ParedeGeo) -> Transformacao {
    Transformacao {
        translacao: [
            g.inicio.0 + g.n.0 * g.f[0],
            g.inicio.1 + g.n.1 * g.f[0],
            0.0,
        ],
        rotacao: [[g.u.0, g.n.0, 0.0], [g.u.1, g.n.1, 0.0], [0.0, 0.0, 1.0]],
    }
}

fn malha(g: &ParedeGeo, vaos: &[[f64; 4]]) -> MalhaMundo {
    malha_com_pontas(&t_da(g), g, vaos, [200, 200, 200, 255])
}

/// O volume da malha, em mm³ (soma com sinal dos tetraedros da origem).
fn volume(m: &MalhaMundo) -> f64 {
    m.triangulos
        .iter()
        .map(|t| {
            let p = |k: u32| m.posicoes[k as usize];
            dot(p(t[0]), cruz(p(t[1]), p(t[2]))) / 6.0
        })
        .sum()
}

/// A malha é fechada: cada aresta de triângulo aparece um número PAR de vezes. Copiada de `testes.rs`, que
/// exige exatamente 2; aqui aceita 4, porque duas faces de um nó podem passar pela mesma aresta.
fn fechada(m: &MalhaMundo) -> bool {
    let mut contagem: HashMap<(u32, u32), u32> = HashMap::new();
    for t in &m.triangulos {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *contagem.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    contagem.values().all(|&n| n % 2 == 0)
}

/// Sólido fechado, com normais para fora (volume positivo).
fn solido(m: &MalhaMundo) -> bool {
    !m.triangulos.is_empty() && fechada(m) && volume(m) > 0.0
}

/// A malha tem um vértice em `p` (mm, no mundo).
fn tem_ponto(m: &MalhaMundo, p: V3) -> bool {
    m.posicoes.iter().any(|q| {
        (q[0] - p[0]).abs() < 1e-6 && (q[1] - p[1]).abs() < 1e-6 && (q[2] - p[2]).abs() < 1e-6
    })
}

/// Tolerância de um milhão: o erro relativo do volume fica abaixo de 1e-6.
fn perto_de_volume(obtido: f64, esperado: f64) -> bool {
    (obtido - esperado).abs() <= 1e-6 * esperado.abs().max(1.0)
}

#[test]
fn l_tem_as_pontas_da_juncao_e_o_volume_de_cada_parede() {
    // Canto na origem: A (0,0)-(4000,0) e B (0,0)-(0,3000). As pontas da junção dão o canto externo
    // (-75,-75) e o interno (75,75). A: região (-75,-75), (4000,-75), (4000,75), (75,75): área
    // (4075 + 3925) / 2 x 150 = 4000 x 150 = 600000 mm²; volume 600000 x 2700 = 1,62e9 mm³. B: região
    // (-75,-75), (75,75), (75,3000), (-75,3000): 3000 x 150 = 450000 mm²; volume 1,215e9 mm³.
    let mut v = vec![
        geo_de((0.0, 0.0), (4000.0, 0.0)),
        geo_de((0.0, 0.0), (0.0, 3000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let (a, b) = (malha(&v[0], &[]), malha(&v[1], &[]));
    assert!(solido(&a), "A não é sólido fechado");
    assert!(solido(&b), "B não é sólido fechado");
    for m in [&a, &b] {
        assert!(
            tem_ponto(m, [-75.0, -75.0, 0.0]),
            "canto externo (-75,-75) sumiu"
        );
        assert!(
            tem_ponto(m, [75.0, 75.0, ALTURA]),
            "canto interno (75,75) sumiu"
        );
    }
    assert!(
        perto_de_volume(volume(&a), 1.62e9),
        "volume de A: {}",
        volume(&a)
    );
    assert!(
        perto_de_volume(volume(&b), 1.215e9),
        "volume de B: {}",
        volume(&b)
    );
}

#[test]
fn t_encosta_a_ponta_na_face_e_o_volume_fecha() {
    // A (0,0)-(4000,0) não muda: região 4000 x 150 = 600000 mm², volume 1,62e9 mm³. B (2000,0)-(2000,3000)
    // começa na face interna de A (y = 75): região x de 1925 a 2075, y de 75 a 3000: 150 x 2925 = 438750 mm²,
    // volume 438750 x 2700 = 1,184625e9 mm³.
    let mut v = vec![
        geo_de((0.0, 0.0), (4000.0, 0.0)),
        geo_de((2000.0, 0.0), (2000.0, 3000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let (a, b) = (malha(&v[0], &[]), malha(&v[1], &[]));
    assert!(solido(&a) && solido(&b), "T com malha aberta");
    assert!(
        perto_de_volume(volume(&a), 1.62e9),
        "volume de A: {}",
        volume(&a)
    );
    assert!(
        perto_de_volume(volume(&b), 1.184625e9),
        "volume de B: {}",
        volume(&b)
    );
}

#[test]
fn porta_encostada_no_fim_tira_o_volume_do_vao() {
    // Parede de 0 a 2000, vão de 1100 a 2000 (encostado no fim), de 0 a 2100 de altura. Volume: 2000 x 150
    // x 2700 = 810e6 mm³, menos o vão 900 x 150 x 2100 = 283,5e6 mm³: 526,5e6 mm³.
    let g = geo_de((0.0, 0.0), (2000.0, 0.0));
    let m = malha(&g, &[[1100.0, 2000.0, 0.0, 2100.0]]);
    assert!(solido(&m), "porta encostada no fim não é sólido fechado");
    assert!(
        perto_de_volume(volume(&m), 526.5e6),
        "volume: {}",
        volume(&m)
    );
}

#[test]
fn parede_sem_juncao_bate_com_a_caixa_com_vaos() {
    // Parede de 0 a 2000 com um vão de 500 a 1000, de 900 a 2100: 720e6 mm³ (810e6 - 500 x 1200 x 150).
    // A malha tem a mesma caixa (mínimo e máximo de cada eixo) e o mesmo volume de
    // `MalhaMundo::caixa_com_vaos_veio` com os mesmos vãos.
    let g = geo_de((0.0, 0.0), (2000.0, 0.0));
    let vaos = [[500.0, 1000.0, 900.0, 2100.0]];
    let t = t_da(&g);
    let nova = malha(&g, &vaos);
    let caixa = MalhaMundo::caixa_com_vaos_veio(
        &t,
        2000.0,
        150.0,
        ALTURA,
        &vaos,
        [200, 200, 200, 255],
        EixoLocal::X,
    );
    assert!(
        solido(&nova),
        "parede sem junção com vão não é sólido fechado"
    );
    assert!(
        perto_de_volume(volume(&nova), 720e6),
        "volume: {}",
        volume(&nova)
    );
    assert!(
        perto_de_volume(volume(&nova), volume(&caixa)),
        "{} x {}",
        volume(&nova),
        volume(&caixa)
    );
    let caixa_de = |m: &MalhaMundo| {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &m.posicoes {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    };
    let (lo_n, hi_n) = caixa_de(&nova);
    let (lo_c, hi_c) = caixa_de(&caixa);
    for k in 0..3 {
        assert!(
            (lo_n[k] - lo_c[k]).abs() < 1e-6 && (hi_n[k] - hi_c[k]).abs() < 1e-6,
            "caixa no eixo {k}"
        );
    }
}

#[test]
fn dois_vaos_com_alturas_diferentes_que_se_encostam() {
    // Parede de 0 a 3000. Vão 1: de 500 a 1000, de 0 a 1000 de altura (75e6 mm³). Vão 2: de 1000 a 1500,
    // de 0 a 2000 (150e6 mm³). Eles se encostam em x = 1000. Volume: 3000 x 150 x 2700 = 1215e6 mm³, menos
    // 225e6 mm³ = 990e6 mm³.
    let g = geo_de((0.0, 0.0), (3000.0, 0.0));
    let m = malha(
        &g,
        &[[500.0, 1000.0, 0.0, 1000.0], [1000.0, 1500.0, 0.0, 2000.0]],
    );
    assert!(solido(&m), "dois vãos encostados não dão sólido fechado");
    assert!(perto_de_volume(volume(&m), 990e6), "volume: {}", volume(&m));
}

#[test]
fn face_larga_do_l_entra_inteira_e_a_ponta_nao() {
    // Mesmo L da origem. A face larga de A, em y = -75 (normal (0,-1,0)), vai de x = -75 a 4000. A ponta
    // em esquadria (o corte diagonal de (-75,-75) a (75,75)) tem outra normal e fica de fora.
    let mut v = vec![
        geo_de((0.0, 0.0), (4000.0, 0.0)),
        geo_de((0.0, 0.0), (0.0, 3000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let a = malha(&v[0], &[]);
    let idx = faces_da_parede(&a, [0.0, -1.0, 0.0]);
    assert!(!idx.is_empty(), "a face larga não entrou");
    let (mut x_min, mut x_max) = (f64::INFINITY, f64::NEG_INFINITY);
    for &i in &idx {
        for &k in &a.triangulos[i] {
            let p = a.posicoes[k as usize];
            assert!(
                (p[1] + 75.0).abs() < 1e-6,
                "vértice fora da face larga: {p:?}"
            );
            x_min = x_min.min(p[0]);
            x_max = x_max.max(p[0]);
        }
    }
    assert!(
        (x_min + 75.0).abs() < 1e-6 && (x_max - 4000.0).abs() < 1e-6,
        "a face larga não vai de -75 a 4000: {x_min} a {x_max}"
    );
}

#[test]
fn medidas_ruins_dao_malha_vazia_sem_panico() {
    // Altura zero, espessura zero e comprimento não finito: nenhuma malha, sem pânico.
    let mut g = geo_de((0.0, 0.0), (2000.0, 0.0));
    g.altura = 0.0;
    assert!(
        malha(&g, &[]).triangulos.is_empty(),
        "altura zero deu malha"
    );
    let mut g = geo_de((0.0, 0.0), (2000.0, 0.0));
    g.espessura = 0.0;
    assert!(
        malha(&g, &[]).triangulos.is_empty(),
        "espessura zero deu malha"
    );
    let mut g = geo_de((0.0, 0.0), (2000.0, 0.0));
    g.comprimento = f64::NAN;
    assert!(
        malha(&g, &[[1.0, 2.0, 0.0, 1.0]]).triangulos.is_empty(),
        "comprimento NaN deu malha"
    );
}

/// A soma dos volumes das paredes sem vãos.
fn soma_volumes(v: &[ParedeGeo]) -> f64 {
    v.iter().map(|g| volume(&malha(g, &[]))).sum()
}

#[test]
fn no_de_tres_paredes_do_j1_soma_a_uniao() {
    // J1: A (0,0)-(4000,0), B (4000,0)-(8000,0), C (4000,0)-(4000,-3000), 150 mm, Centro. A faixa
    // [0,8000] x [-75,75] tem 1.200.000 mm². C, abaixo da faixa, é [3925,4075] x [-3000,-75]: 150 x 2925 =
    // 438.750 mm². União: 1.638.750 mm² x 2700 = 4,424625e9 mm³.
    let mut v = vec![
        geo_de((0.0, 0.0), (4000.0, 0.0)),
        geo_de((4000.0, 0.0), (8000.0, 0.0)),
        geo_de((4000.0, 0.0), (4000.0, -3000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    for g in &v {
        assert!(solido(&malha(g, &[])), "parede do nó com malha aberta");
    }
    assert!(
        perto_de_volume(soma_volumes(&v), 4.424625e9),
        "soma do nó: {}",
        soma_volumes(&v)
    );
}

#[test]
fn cruz_de_quatro_soma_a_uniao() {
    // Quatro paredes de 2000 mm que chegam no centro (0,0), 150 mm. A faixa horizontal tem 4000 x 150 =
    // 600.000 mm²; a vertical, 150 x 4000 = 600.000 mm², menos o quadrado do centro, 22.500 mm². União:
    // 1.177.500 mm² x 2700 = 3,17925e9 mm³.
    let mut v = vec![
        geo_de((-2000.0, 0.0), (0.0, 0.0)),
        geo_de((0.0, 0.0), (2000.0, 0.0)),
        geo_de((0.0, 0.0), (0.0, 2000.0)),
        geo_de((0.0, -2000.0), (0.0, 0.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    for g in &v {
        assert!(solido(&malha(g, &[])), "parede da cruz com malha aberta");
    }
    assert!(
        perto_de_volume(soma_volumes(&v), 3.17925e9),
        "soma da cruz: {}",
        soma_volumes(&v)
    );
}

#[test]
fn porta_de_900_no_canto_deixa_a_cunha_ate_o_alto() {
    // L de 2000 e 2000 com o canto na origem. Porta de 900 no início de A (x de 0 a 900, até 2100 de altura).
    // A área de A com x entre 0 e 75 é a de y de -75 a x: integral de (x + 75) = 8437,5 mm². De 75 a 900 são
    // 825 x 150 = 123.750 mm². Total do vão: 132.187,5 mm². Mas a cunha do canto, um triângulo de catetos
    // 75 (75 x 75 / 2 = 2812,5 mm²), o triângulo (0,-75), (75,75), (0,0), fica inteira até o alto: tirado 129.375 mm²
    // x 2100 = 271.687.500 mm³. A tem 810e6 - 271.687.500 = 538.312.500 mm³. B não tem vão: 810e6 mm³.
    let mut v = vec![
        geo_de((0.0, 0.0), (2000.0, 0.0)),
        geo_de((0.0, 0.0), (0.0, 2000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let a = malha(&v[0], &[[0.0, 900.0, 0.0, 2100.0]]);
    let b = malha(&v[1], &[]);
    assert!(solido(&a) && solido(&b), "porta no canto com malha aberta");
    assert!(
        perto_de_volume(volume(&a), 538_312_500.0),
        "volume de A com a porta no canto: {}",
        volume(&a)
    );
    assert!(
        perto_de_volume(volume(&b), 810e6),
        "volume de B: {}",
        volume(&b)
    );
}

#[test]
fn porta_no_fim_da_parede_a_no_canto_tem_a_cunha_do_canto_de_dentro() {
    // A de (0,0) a (2000,0) e B de (2000,0) a (2000,2000), 150 mm, Centro. Porta de 1100 a 2000 no fim de A, até 2100.
    // É o espelho em x de `porta_de_900_no_canto_deixa_a_cunha_ate_o_alto`: o volume de A é o mesmo, 538.312.500 mm³.
    // O canto de dentro é (1925, 75) em z = 0; o ponto (2000, 75) não é quina e não pode estar na malha.
    let mut v = vec![
        geo_de((0.0, 0.0), (2000.0, 0.0)),
        geo_de((2000.0, 0.0), (2000.0, 2000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let a = malha(&v[0], &[[1100.0, 2000.0, 0.0, 2100.0]]);
    let b = malha(&v[1], &[]);
    assert!(solido(&a) && solido(&b), "porta no fim com malha aberta");
    assert!(
        perto_de_volume(volume(&a), 538_312_500.0),
        "volume de A com a porta no fim: {}",
        volume(&a)
    );
    assert!(
        perto_de_volume(volume(&b), 810e6),
        "volume de B: {}",
        volume(&b)
    );
    assert!(
        tem_ponto(&a, [1925.0, 75.0, 0.0]),
        "sem o canto de dentro (1925, 75)"
    );
    assert!(
        !tem_ponto(&a, [2000.0, 75.0, 0.0]),
        "tem o ponto falso (2000, 75)"
    );
}

#[test]
fn janela_a_40_mm_do_canto_deixa_a_cunha_inteira() {
    // Mesmo L. Janela de x de 40 a 900 e z de 900 a 1500. Com x entre 40 e 75, a área é a de y de -75 a x:
    // integral de (x + 75), de 40 a 75, = 4637,5 mm². De 75 a 900: 123.750 mm². Total do vão: 128.387,5 mm².
    // A cunha do canto, o triângulo (40,-75), (75,75), (40,40) (2012,5 mm²), fica inteira até o alto: tirado
    // 126.375 mm² x 600 = 75.825.000 mm³. A tem 810e6 - 75.825.000 = 734.175.000 mm³.
    let mut v = vec![
        geo_de((0.0, 0.0), (2000.0, 0.0)),
        geo_de((0.0, 0.0), (0.0, 2000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let a = malha(&v[0], &[[40.0, 900.0, 900.0, 1500.0]]);
    assert!(solido(&a), "janela a 40 mm do canto com malha aberta");
    assert!(
        perto_de_volume(volume(&a), 734_175_000.0),
        "volume de A com a janela: {}",
        volume(&a)
    );
}

#[test]
fn lado_de_referencia_no_l_soma_a_mesma_uniao_nos_dois_lados() {
    // L de 4000 e 3000, 150 mm, com `lado_referencia` Esquerdo e depois Direito nas duas paredes. A união
    // é 4000 x 150 + 3000 x 150 = 1.050.000 mm², qualquer que seja o lado: 2,835e9 mm³. Cada parede de A
    // fica de um lado só da sua linha, com 150 de largura em y.
    for lado in [LadoReferencia::Esquerdo, LadoReferencia::Direito] {
        let mut v = vec![
            geo_com_lado((0.0, 0.0), (4000.0, 0.0), lado),
            geo_com_lado((0.0, 0.0), (0.0, 3000.0), lado),
        ];
        let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
        juntar(&mut v, &mut avisos);
        let a = malha(&v[0], &[]);
        assert!(solido(&a) && solido(&malha(&v[1], &[])), "{lado:?}");
        let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &a.posicoes {
            y0 = y0.min(p[1]);
            y1 = y1.max(p[1]);
        }
        assert!(
            (y1 - y0 - 150.0).abs() < 1e-6 && (y0.abs() < 1e-6 || y1.abs() < 1e-6),
            "{lado:?}: A vai de {y0} a {y1}"
        );
        assert!(
            perto_de_volume(soma_volumes(&v), 2.835e9),
            "{lado:?}: soma {}",
            soma_volumes(&v)
        );
    }
}

#[test]
fn degrau_entre_paredes_de_espessuras_diferentes_soma_a_uniao() {
    // Montagem de `no_de_paredes_teste.rs` (degrau): W1 (0,0)-(4000,0) 150; W2 (4000,0)-(8000,0) 300; W3
    // (4000,0)-(4000,-3000) 150, Centro. União: W1 600.000 + W2 1.200.000 + a parte de W3 abaixo das outras
    // duas: [3925,4000] x [-3000,-75] = 75 x 2925 = 219.375 mm², e [4000,4075] x [-3000,-150] = 75 x 2850
    // = 213.750 mm². Total 2.233.125 mm² x 2700 = 6,0294375e9 mm³.
    let c = LadoReferencia::Centro;
    let mut v = vec![
        geo_com_lado_espessura((0.0, 0.0), (4000.0, 0.0), 150.0, c),
        geo_com_lado_espessura((4000.0, 0.0), (8000.0, 0.0), 300.0, c),
        geo_com_lado_espessura((4000.0, 0.0), (4000.0, -3000.0), 150.0, c),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    for g in &v {
        assert!(solido(&malha(g, &[])), "parede do degrau com malha aberta");
    }
    assert!(
        perto_de_volume(soma_volumes(&v), 6.0294375e9),
        "soma do degrau: {}",
        soma_volumes(&v)
    );
}

#[test]
fn vao_da_parede_inteira_some_a_parede_e_o_que_sobra_acima_fica() {
    // Parede de 0 a 2000. Vão de 0 a 2000 e de 0 a 2700: não sobra nada, malha vazia. Vão de 0 a 2000 e de 0
    // a 2100: sobra a faixa de 2100 a 2700, 2000 x 150 x 600 = 180e6 mm³.
    let g = geo_de((0.0, 0.0), (2000.0, 0.0));
    assert!(
        malha(&g, &[[0.0, 2000.0, 0.0, 2700.0]])
            .triangulos
            .is_empty(),
        "parede inteira vazada deu malha"
    );
    let m = malha(&g, &[[0.0, 2000.0, 0.0, 2100.0]]);
    assert!(solido(&m), "faixa acima do vão não é sólido fechado");
    assert!(perto_de_volume(volume(&m), 180e6), "volume: {}", volume(&m));
}

/// Gerador congruencial simples, com semente fixa: a mesma sequência em todas as rodadas.
struct Sorteio(u64);

impl Sorteio {
    /// Um número em [0, 1).
    fn prox(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.prox()
    }
}

#[test]
fn sorteio_de_300_l_com_vaos_fecha_e_tem_o_volume_certo() {
    // 300 cantos em L, paredes de 600 a 4000 mm, até 3 vãos por canto (dois por parede no máximo, sem bater
    // no canto nem na outra ponta). Volume esperado de cada parede: comprimento x 150 x 2700, menos
    // largura x 150 x altura de cada vão, que não encosta nas pontas.
    let mut s = Sorteio(20251229);
    for i in 0..300 {
        let a = s.entre(600.0, 4000.0).floor();
        let b = s.entre(600.0, 4000.0).floor();
        let comp = [a, b];
        let mut cursor = [100.0, 100.0];
        let mut vaos: [Vec<[f64; 4]>; 2] = [Vec::new(), Vec::new()];
        let n = s.entre(0.0, 4.0).floor() as usize;
        for _ in 0..n {
            let k = if s.prox() < 0.5 { 0 } else { 1 };
            let x0 = (cursor[k] + s.entre(0.0, 300.0)).floor();
            let x1 = (x0 + s.entre(300.0, 600.0)).floor();
            if x1 > comp[k] - 100.0 {
                continue;
            }
            let z0 = s.entre(0.0, 300.0).floor();
            let z1 = s.entre(1200.0, 2600.0).floor();
            vaos[k].push([x0, x1, z0, z1]);
            cursor[k] = x1 + 100.0;
        }
        let mut v = vec![geo_de((0.0, 0.0), (a, 0.0)), geo_de((0.0, 0.0), (0.0, b))];
        let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
        juntar(&mut v, &mut avisos);
        for k in 0..2 {
            let m = malha(&v[k], &vaos[k]);
            let tirado: f64 = vaos[k]
                .iter()
                .map(|p| (p[1] - p[0]) * 150.0 * (p[3] - p[2]))
                .sum();
            let esperado = comp[k] * 150.0 * ALTURA - tirado;
            assert!(
                solido(&m) && perto_de_volume(volume(&m), esperado),
                "sorteio {i}, parede {k}: comprimentos {a} e {b}, vãos {:?}: volume {} (esperado {esperado})",
                vaos[k],
                volume(&m)
            );
        }
    }
}

#[test]
fn sorteio_de_300_nos_de_3_e_4_paredes_em_angulos_quaisquer() {
    // 300 nós de 3 ou 4 paredes que começam no mesmo ponto, com ângulos sorteados em décimos de grau (ao
    // menos 1 grau entre duas paredes do mesmo nó), espessuras de 90 a 250 mm, lados de referência
    // sorteados e início até 50.000 mm da origem. Cada parede com malha é sólida e fechada.
    let mut s = Sorteio(20251228);
    let mut falhas: Vec<String> = Vec::new();
    let mut testadas = 0;
    for i in 0..300 {
        let n = if s.prox() < 0.5 { 3 } else { 4 };
        let (x0, y0) = (
            s.entre(-50000.0, 50000.0).floor(),
            s.entre(-50000.0, 50000.0).floor(),
        );
        let mut angulos: Vec<f64> = Vec::new();
        while angulos.len() < n {
            let a = s.entre(0.0, 3600.0).floor();
            let distinto = angulos.iter().all(|b| {
                let d = (a - b).abs();
                d.min(3600.0 - d) >= 10.0
            });
            if distinto {
                angulos.push(a);
            }
        }
        let mut v = Vec::new();
        for &a in &angulos {
            let r = (a / 10.0).to_radians();
            let c = s.entre(1000.0, 3000.0).floor();
            let esp = s.entre(90.0, 250.0).floor();
            let lado = match (s.prox() * 3.0) as u32 {
                0 => LadoReferencia::Esquerdo,
                1 => LadoReferencia::Direito,
                _ => LadoReferencia::Centro,
            };
            let ate = (x0 + c * r.cos(), y0 + c * r.sin());
            v.push(geo_com_lado_espessura((x0, y0), ate, esp, lado));
        }
        let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
        juntar(&mut v, &mut avisos);
        for (k, g) in v.iter().enumerate() {
            let m = malha(g, &[]);
            if m.triangulos.is_empty() {
                continue;
            }
            testadas += 1;
            if !solido(&m) {
                falhas.push(format!(
                    "nó {i}, parede {k}: início ({x0}, {y0}), comprimento {}, espessura {}, lado {:?}, ângulos {:?}",
                    g.comprimento, g.espessura, g.lado_referencia, angulos
                ));
            }
        }
    }
    // Sem essa conta, um sorteio que não gerasse malha passaria em silêncio.
    assert!(testadas > 900, "só {testadas} paredes com malha");
    assert!(
        falhas.is_empty(),
        "{} de {testadas} paredes não fecharam; a primeira: {}",
        falhas.len(),
        falhas[0]
    );
}

/// Uma parede a montar: início, fim e fase.
type ParedeDeTeste = ((f64, f64), (f64, f64), Fase);

/// Um projeto com uma parede por entrada, (início, fim, fase), todas em `Centro`, 150 mm, 2700 de altura. Devolve
/// o projeto e os ids das paredes, na ordem da entrada.
fn projeto_de(paredes: &[ParedeDeTeste]) -> (Projeto, Vec<Id<Parede>>) {
    let mut projeto = Projeto::novo("paredes juntas");
    let (ids, _) = projeto
        .transacao("paredes", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: ALTURA,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let mut ids = Vec::new();
            for &(de, ate, fase) in paredes {
                let mut p = parede_de(de, ate);
                p.ambiente = ambiente;
                p.fase = fase;
                ids.push(tx.inserir(p));
            }
            Ok(ids)
        })
        .expect("transacao");
    (projeto, ids)
}

fn cena_de(projeto: &Projeto, a_demolir: ParedesADemolir) -> CenaVista {
    CenaVista::montar_da_obra(
        projeto,
        &CenasImportadas::new(),
        &ImagensDoCatalogo::new(),
        &MalhasDoModeloLivre::new(),
        &mut ChavesDasTexturas::new(),
        a_demolir,
    )
}

/// A malha da parede `id` na cena 3D.
fn malha_na_cena(cena: &CenaVista, id: Id<Parede>) -> &MalhaMundo {
    &cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Parede { parede: id })
        .expect("parede na cena 3D")
        .malha
}

#[test]
fn l_tem_as_quinas_de_fora_e_de_dentro_nas_duas_paredes() {
    // L: A (0,0)-(4000,0) e B (0,0)-(0,3000), 150 mm, Centro. Quina de fora (-75,-75) e de dentro (75,75).
    let (projeto, ids) = projeto_de(&[
        ((0.0, 0.0), (4000.0, 0.0), Fase::Existente),
        ((0.0, 0.0), (0.0, 3000.0), Fase::Existente),
    ]);
    let cena = cena_de(&projeto, ParedesADemolir::Contam);
    for id in ids {
        let m = malha_na_cena(&cena, id);
        assert!(tem_ponto(m, [-75.0, -75.0, 0.0]), "sem a quina de fora");
        assert!(tem_ponto(m, [75.0, 75.0, 0.0]), "sem a quina de dentro");
    }
}

#[test]
fn parede_de_4000_entre_duas_de_3000_mede_4150_por_fora_e_3850_por_dentro() {
    // U: M (0,0)-(4000,0) entre W1 (0,0)-(0,3000) e W2 (4000,0)-(4000,3000). As quinas de M: de fora
    // (-75,-75) e (4075,-75), a 4075 + 75 = 4150 mm; de dentro (75,75) e (3925,75), a 3925 - 75 = 3850 mm.
    let (projeto, ids) = projeto_de(&[
        ((0.0, 0.0), (4000.0, 0.0), Fase::Existente),
        ((0.0, 0.0), (0.0, 3000.0), Fase::Existente),
        ((4000.0, 0.0), (4000.0, 3000.0), Fase::Existente),
    ]);
    let cena = cena_de(&projeto, ParedesADemolir::Contam);
    let m = malha_na_cena(&cena, ids[0]);
    for p in [
        [-75.0, -75.0, 0.0],
        [4075.0, -75.0, 0.0],
        [75.0, 75.0, 0.0],
        [3925.0, 75.0, 0.0],
    ] {
        assert!(tem_ponto(m, p), "sem a quina {p:?}");
    }
}

#[test]
fn parede_solta_tem_a_mesma_malha_da_caixa_com_vaos_veio() {
    // Sem vizinha, a malha é a caixa: u = (1, 0), n = (0, 1), f[0] = -75 (Centro). O sistema é a translação
    // (0, -75, 0) e nenhuma rotação.
    let (projeto, ids) = projeto_de(&[((0.0, 0.0), (2000.0, 0.0), Fase::Existente)]);
    let cena = cena_de(&projeto, ParedesADemolir::Contam);
    let m = malha_na_cena(&cena, ids[0]);
    let t = Transformacao {
        translacao: [0.0, -75.0, 0.0],
        rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };
    let caixa =
        MalhaMundo::caixa_com_vaos_veio(&t, 2000.0, 150.0, ALTURA, &[], [0; 4], EixoLocal::X);
    assert_eq!(
        m.triangulos, caixa.triangulos,
        "triângulos diferentes da caixa"
    );
    assert_eq!(
        m.posicoes.len(),
        caixa.posicoes.len(),
        "vértices diferentes"
    );
    for (a, b) in m.posicoes.iter().zip(&caixa.posicoes) {
        for k in 0..3 {
            assert!((a[k] - b[k]).abs() < 1e-6, "vértice {a:?} e {b:?}");
        }
    }
}

#[test]
fn demolir_escondida_deixa_a_parede_reta_e_contam_faz_a_esquadria() {
    // L: A (0,0)-(4000,0) fica; B (0,0)-(0,3000) é demolida. Escondida (NaoContam), a A fica reta: tem (0,-75)
    // e não tem a quina (-75,-75). Com Contam, a B entra na junção e a A tem (-75,-75).
    let (projeto, ids) = projeto_de(&[
        ((0.0, 0.0), (4000.0, 0.0), Fase::Existente),
        ((0.0, 0.0), (0.0, 3000.0), Fase::Demolir),
    ]);
    let escondida = cena_de(&projeto, ParedesADemolir::NaoContam);
    let a = malha_na_cena(&escondida, ids[0]);
    assert!(tem_ponto(a, [0.0, -75.0, 0.0]), "A reta sem a ponta de 0");
    assert!(
        !tem_ponto(a, [-75.0, -75.0, 0.0]),
        "A com esquadria, a vizinha escondida contou"
    );
    let mostrada = cena_de(&projeto, ParedesADemolir::Contam);
    let a = malha_na_cena(&mostrada, ids[0]);
    assert!(
        tem_ponto(a, [-75.0, -75.0, 0.0]),
        "com Contam, sem a esquadria"
    );
}

/// Uma parede a montar num projeto com níveis: início, fim, altura, índice do nível (se houver) e se a face
/// direita leva o material do projeto.
struct ParedeNova {
    de: (f64, f64),
    ate: (f64, f64),
    altura: f64,
    nivel: Option<usize>,
    com_material: bool,
}

/// Um projeto com os níveis dados (nome, elevação; pé-direito 2700) e as paredes dadas. Devolve o projeto e
/// os ids das paredes, na ordem da entrada.
fn projeto_com(niveis: &[(&str, f64)], paredes: &[ParedeNova]) -> (Projeto, Vec<Id<Parede>>) {
    let mut projeto = Projeto::novo("paredes com nível");
    let (ids, _) = projeto
        .transacao("paredes", |tx| {
            let mut ids_nivel: Vec<Id<Nivel>> = Vec::new();
            for &(nome, elevacao) in niveis {
                ids_nivel.push(tx.inserir(Nivel {
                    nome: nome.into(),
                    elevacao,
                    pe_direito: ALTURA,
                    ordem: 0,
                    etiquetas: vec![],
                }));
            }
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: ALTURA,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let material = tx.inserir(Material {
                nome: "Madeira".into(),
                codigo: "M".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Outro,
                cor: Some([200, 120, 60]),
                textura: None,
                aparencia: None,
            });
            let mut ids = Vec::new();
            for p in paredes {
                let mut parede = parede_de(p.de, p.ate);
                parede.ambiente = ambiente;
                parede.altura = p.altura;
                parede.nivel = p.nivel.map(|k| ids_nivel[k]);
                if p.com_material {
                    parede.material_face_direita = Some(material);
                    parede.material_face_esquerda = Some(material);
                }
                ids.push(tx.inserir(parede));
            }
            Ok(ids)
        })
        .expect("transacao");
    (projeto, ids)
}

/// A normal unitária do triângulo `i` da malha.
fn normal_do_triangulo(m: &MalhaMundo, i: usize) -> V3 {
    let t = m.triangulos[i];
    let p = |k: usize| m.posicoes[t[k] as usize];
    normalizar(cruz(subtrair(p(1), p(0)), subtrair(p(2), p(0))))
}

/// O objeto da parede `id` na cena 3D.
fn objeto_na_cena(cena: &CenaVista, id: Id<Parede>) -> &ObjetoVista {
    cena.objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Parede { parede: id })
        .expect("parede na cena 3D")
}

#[test]
fn paredes_de_niveis_diferentes_no_mesmo_canto_nao_se_juntam() {
    // L com A (0,0)-(4000,0) no Térreo e B (0,0)-(0,3000) no Superior, a 2800. Sem junção, A é reta na
    // origem: tem (0,-75) e não tem a quina de fora (-75,-75). As duas são sólidas.
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0), ("Superior", 2800.0)],
        &[
            ParedeNova {
                de: (0.0, 0.0),
                ate: (4000.0, 0.0),
                altura: ALTURA,
                nivel: Some(0),
                com_material: false,
            },
            ParedeNova {
                de: (0.0, 0.0),
                ate: (0.0, 3000.0),
                altura: ALTURA,
                nivel: Some(1),
                com_material: false,
            },
        ],
    );
    let cena = cena_de(&projeto, ParedesADemolir::Contam);
    let a = malha_na_cena(&cena, ids[0]);
    assert!(tem_ponto(a, [0.0, -75.0, 0.0]), "A sem a ponta reta");
    assert!(
        !tem_ponto(a, [-75.0, -75.0, 0.0]),
        "A se juntou à de outro nível"
    );
    assert!(
        solido(a) && solido(malha_na_cena(&cena, ids[1])),
        "uma das paredes não é sólida"
    );
}

#[test]
fn alturas_2700_e_1000_no_mesmo_canto_sao_solidas() {
    // L com A de 2700 e B de 1000 no mesmo nível (sem nível). As duas são sólidas e fechadas.
    let (projeto, ids) = projeto_com(
        &[],
        &[
            ParedeNova {
                de: (0.0, 0.0),
                ate: (4000.0, 0.0),
                altura: 2700.0,
                nivel: None,
                com_material: false,
            },
            ParedeNova {
                de: (0.0, 0.0),
                ate: (0.0, 3000.0),
                altura: 1000.0,
                nivel: None,
                com_material: false,
            },
        ],
    );
    let cena = cena_de(&projeto, ParedesADemolir::Contam);
    assert!(
        solido(malha_na_cena(&cena, ids[0])),
        "A de 2700 não é sólida"
    );
    assert!(
        solido(malha_na_cena(&cena, ids[1])),
        "B de 1000 não é sólida"
    );
}

#[test]
fn material_na_face_larga_do_l_so_pega_a_face_e_a_ponta_fica_com_a_parede() {
    // L com material nas duas faces de A. Só os triângulos das faces largas (normal ±y) levam o material; os
    // demais, inclusive a ponta em 45 graus, ficam com a aparência da parede.
    let (projeto, ids) = projeto_com(
        &[],
        &[
            ParedeNova {
                de: (0.0, 0.0),
                ate: (4000.0, 0.0),
                altura: ALTURA,
                nivel: None,
                com_material: true,
            },
            ParedeNova {
                de: (0.0, 0.0),
                ate: (0.0, 3000.0),
                altura: ALTURA,
                nivel: None,
                com_material: false,
            },
        ],
    );
    let cena = cena_de(&projeto, ParedesADemolir::Contam);
    let m = malha_na_cena(&cena, ids[0]);
    // As duas faces largas (normal ±y), pela normal de cada triângulo, sem a função que o B2b usa. A ponta em
    // 45 graus tem normal de 0,707 em y: com 0,5 a função a pegaria, e este teste cai.
    let face: Vec<usize> = (0..m.triangulos.len())
        .filter(|&i| normal_do_triangulo(m, i)[1].abs() > 0.999)
        .collect();
    assert!(!face.is_empty(), "sem face larga");
    let base = m.aparencias[(0..m.triangulos.len())
        .find(|i| !face.contains(i))
        .expect("triângulo fora da face")];
    let com_material = m.aparencias[face[0]];
    assert_ne!(com_material, base, "a face larga não levou o material");
    assert_eq!(m.aparencias.len(), m.triangulos.len());
    for (i, &aparencia) in m.aparencias.iter().enumerate() {
        let esperado = if face.contains(&i) {
            com_material
        } else {
            base
        };
        assert_eq!(aparencia, esperado, "triângulo {i} com a aparência errada");
    }
}

#[test]
fn uv_da_face_larga_do_l_segue_o_mundo_tambem_com_s_negativo() {
    // Face larga de A (y = -75): a distância em UV é a do mundo, com u = x e v = z em mm. O canto (-75,-75) tem
    // x negativo.
    let (projeto, ids) = projeto_com(
        &[],
        &[
            ParedeNova {
                de: (0.0, 0.0),
                ate: (4000.0, 0.0),
                altura: ALTURA,
                nivel: None,
                com_material: false,
            },
            ParedeNova {
                de: (0.0, 0.0),
                ate: (0.0, 3000.0),
                altura: ALTURA,
                nivel: None,
                com_material: false,
            },
        ],
    );
    let cena = cena_de(&projeto, ParedesADemolir::Contam);
    let m = malha_na_cena(&cena, ids[0]);
    let mut negativos = 0;
    for i in faces_da_parede(m, [0.0, -1.0, 0.0]) {
        let uvs = m.uvs[i];
        for (k, p) in m.vertices_do_triangulo(i).iter().enumerate() {
            assert!(
                (f64::from(uvs[k][0]) - p[0]).abs() < 1e-3,
                "u {uvs:?} {p:?}"
            );
            assert!(
                (f64::from(uvs[k][1]) - p[2]).abs() < 1e-3,
                "v {uvs:?} {p:?}"
            );
            if p[0] < 0.0 {
                negativos += 1;
            }
        }
    }
    assert!(negativos > 0, "nenhum vértice com x negativo na face larga");
}

#[test]
fn dimensoes_da_parede_sao_comprimento_espessura_e_altura() {
    let (projeto, ids) = projeto_com(
        &[],
        &[ParedeNova {
            de: (0.0, 0.0),
            ate: (4000.0, 0.0),
            altura: ALTURA,
            nivel: None,
            com_material: false,
        }],
    );
    let cena = cena_de(&projeto, ParedesADemolir::Contam);
    assert_eq!(
        objeto_na_cena(&cena, ids[0]).dimensoes_mm,
        Some([4000.0, 150.0, 2700.0])
    );
}

#[test]
fn l_nao_tem_vertice_de_face_em_75_menos_75() {
    // Item 1 da revisão: o x de cada face é o da sua própria ponta. Na face de fora da A, o x = 75 não é quina
    // (a quina de dentro está em y = 75): não pode aparecer um vértice em (75, -75).
    let mut v = vec![
        geo_de((0.0, 0.0), (4000.0, 0.0)),
        geo_de((0.0, 0.0), (0.0, 3000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let a = malha(&v[0], &[]);
    assert!(
        !tem_ponto(&a, [75.0, -75.0, 0.0]),
        "vértice falso em (75, -75)"
    );
    assert!(
        !tem_ponto(&a, [75.0, -75.0, 2700.0]),
        "vértice falso em (75, -75) no alto"
    );
}

#[test]
fn l_a_50_graus_tem_as_duas_verticais_do_canto_com_a_altura_inteira() {
    // Canto agudo: A (0,0)-(4000,0) e B de (0,0) a 3000 mm, a 50 graus de A. Cada vértice da base perto da origem
    // com o mesmo (x, y) no alto é uma vertical do canto (a de fora e a de dentro), e tem de ser aresta, de z 0 a
    // 2700. A quina aguda não pode sumir pela face larga ser "plana".
    let rad = 50f64.to_radians();
    let fim_b = (3000.0 * rad.cos(), 3000.0 * rad.sin());
    let mut v = vec![geo_de((0.0, 0.0), (4000.0, 0.0)), geo_de((0.0, 0.0), fim_b)];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let a = malha(&v[0], &[]);
    let mut verticais = 0;
    for (i, p) in a.posicoes.iter().enumerate() {
        // A de fora (x < 0) e a de dentro (x > 0, em (160,8; 75), no corte de 25 graus): com a quina de 5 graus
        // (B2d), as duas são arestas.
        if p[2].abs() > 1e-6 || p[0].hypot(p[1]) > 200.0 {
            continue;
        }
        let no_alto = a.posicoes.iter().position(|q| {
            (q[0] - p[0]).abs() < 1e-6 && (q[1] - p[1]).abs() < 1e-6 && (q[2] - ALTURA).abs() < 1e-6
        });
        if let Some(j) = no_alto {
            let chave = [i.min(j) as u32, i.max(j) as u32];
            assert!(a.arestas.contains(&chave), "vertical em {p:?} não é aresta");
            verticais += 1;
        }
    }
    assert_eq!(verticais, 2, "as verticais de fora e de dentro do canto");
}

/// Os pares de pontas (em mm, ordenados) das arestas da malha que ficam no piso da face de fora (y = -75, z = 0).
fn arestas_do_piso_de_fora(m: &MalhaMundo) -> Vec<(f64, f64)> {
    let mut xs: Vec<(f64, f64)> = Vec::new();
    for ar in &m.arestas {
        let (p, q) = (m.posicoes[ar[0] as usize], m.posicoes[ar[1] as usize]);
        let no_piso = |v: V3| (v[1] + 75.0).abs() < 1e-6 && v[2].abs() < 1e-6;
        if no_piso(p) && no_piso(q) {
            xs.push((p[0].min(q[0]), p[0].max(q[0])));
        }
    }
    xs.sort_by(|a, b| a.partial_cmp(b).expect("x finito"));
    xs
}

#[test]
fn face_de_fora_do_l_no_piso_tem_uma_aresta_de_menos_75_a_4000() {
    // L: A (0,0)-(4000,0). A face de fora (y = -75) no piso vai de x = -75 (a quina) a 4000 (a ponta da A): uma
    // aresta só, sem vão.
    let mut v = vec![
        geo_de((0.0, 0.0), (4000.0, 0.0)),
        geo_de((0.0, 0.0), (0.0, 3000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let a = malha(&v[0], &[]);
    assert_eq!(arestas_do_piso_de_fora(&a), vec![(-75.0, 4000.0)]);
}

#[test]
fn face_de_fora_do_l_com_janela_no_piso_tem_a_mesma_aresta_de_menos_75_a_4000() {
    // Mesmo L, com janela de x 1000 a 2200 e z de 900 a 1500: a janela não corta o piso.
    let mut v = vec![
        geo_de((0.0, 0.0), (4000.0, 0.0)),
        geo_de((0.0, 0.0), (0.0, 3000.0)),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let a = malha(&v[0], &[[1000.0, 2200.0, 900.0, 1500.0]]);
    assert_eq!(arestas_do_piso_de_fora(&a), vec![(-75.0, 4000.0)]);
}

/// As arestas da malha como pares de posições (cada posição em µm inteiros, ordenada), sem ordem.
fn conjunto_de_arestas(m: &MalhaMundo) -> Vec<[[i64; 3]; 2]> {
    let chave = |v: V3| [0, 1, 2].map(|k| (v[k] * 1000.0).round() as i64);
    let mut r: Vec<[[i64; 3]; 2]> = m
        .arestas
        .iter()
        .map(|ar| {
            let (p, q) = (
                chave(m.posicoes[ar[0] as usize]),
                chave(m.posicoes[ar[1] as usize]),
            );
            if p <= q { [p, q] } else { [q, p] }
        })
        .collect();
    r.sort_unstable();
    r
}

#[test]
fn parede_solta_com_porta_e_janela_tem_as_arestas_da_caixa_com_vaos() {
    // Mesma parede, por `malha_com_pontas` direto e por `caixa_com_vaos_veio`: o mesmo conjunto de arestas (pares
    // de posições, sem ordem).
    let g = geo_de((0.0, 0.0), (2000.0, 0.0));
    let vaos = [
        [300.0, 1000.0, 0.0, 2100.0],
        [1300.0, 1800.0, 900.0, 1500.0],
    ];
    let direto = malha_com_pontas(&t_da(&g), &g, &vaos, [0; 4]);
    let caixa = MalhaMundo::caixa_com_vaos_veio(
        &t_da(&g),
        2000.0,
        150.0,
        ALTURA,
        &vaos,
        [0; 4],
        EixoLocal::X,
    );
    assert_eq!(conjunto_de_arestas(&direto), conjunto_de_arestas(&caixa));
}

#[test]
fn sorteio_de_300_paredes_retas_com_vaos_nas_pontas_e_encostados() {
    // 300 paredes retas (sem junção), de 800 a 4000 mm, com 0 a 3 vãos em sequência: o primeiro pode começar na
    // ponta (x = 0), um vão pode encostar no anterior, e o último pode acabar no comprimento. Cada parede é
    // sólida e tem o volume comprimento x 150 x 2700 menos largura x 150 x altura de cada vão.
    let mut s = Sorteio(20251229);
    for i in 0..300 {
        let c = s.entre(800.0, 4000.0).floor();
        let n = s.entre(0.0, 4.0).floor() as usize;
        let mut vaos: Vec<[f64; 4]> = Vec::new();
        let mut cursor = 0.0;
        for _ in 0..n {
            if cursor >= c {
                break;
            }
            // Encostado no anterior (ou na ponta) na metade dos casos; senão, com uma folga de até 200 mm.
            let folga = if s.prox() < 0.5 {
                0.0
            } else {
                s.entre(0.0, 200.0).floor()
            };
            let x0 = (cursor + folga).min(c);
            let x1 = (x0 + s.entre(200.0, 900.0).floor()).min(c);
            if x1 <= x0 {
                break;
            }
            let z0 = s.entre(0.0, 300.0).floor();
            let z1 = s.entre(1200.0, 2700.0).floor();
            vaos.push([x0, x1, z0, z1]);
            cursor = x1;
        }
        let g = geo_de((0.0, 0.0), (c, 0.0));
        let m = malha(&g, &vaos);
        let tirado: f64 = vaos
            .iter()
            .map(|v| (v[1] - v[0]) * 150.0 * (v[3] - v[2]))
            .sum();
        let esperado = c * 150.0 * ALTURA - tirado;
        assert!(
            solido(&m) && perto_de_volume(volume(&m), esperado),
            "parede {i}, comprimento {c}, vãos {vaos:?}: volume {} (esperado {esperado})",
            volume(&m)
        );
    }
}

/// A área (mm²) das peças da parede com os vãos `vaos` (em `s`), pela função da planta (`pecas_da_parede`, que já
/// põe a cunha e as fatias de fora).
fn area_das_pecas(g: &ParedeGeo, vaos: &[(f64, f64)]) -> f64 {
    modelo::juncao::pecas_da_parede(g, vaos)
        .iter()
        .map(|p| {
            let n = p.len();
            let dupla: f64 = (0..n)
                .map(|k| {
                    let (a, b) = (p[k], p[(k + 1) % n]);
                    a.0 * b.1 - b.0 * a.1
                })
                .sum();
            dupla.abs() / 2.0
        })
        .sum()
}

/// O perímetro (mm) das peças da parede com os vãos `vaos` (em `s`).
fn perimetro_das_pecas(g: &ParedeGeo, vaos: &[(f64, f64)]) -> f64 {
    modelo::juncao::pecas_da_parede(g, vaos)
        .iter()
        .map(|p| {
            let n = p.len();
            (0..n)
                .map(|k| {
                    let (a, b) = (p[k], p[(k + 1) % n]);
                    ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt()
                })
                .sum::<f64>()
        })
        .sum()
}

/// Limite (mm³) do arredondamento da malha. A malha é gravada em micrômetros inteiros: cada vértice anda no máximo
/// 0,5 µm em x e em y, então a área de cada peça muda no máximo perímetro x 0,0005 x √2 mm² (0,000708 mm x perímetro).
/// O perímetro é o da planta vazia mais o de cada vão (a peça com só aquele vão), e o volume muda no máximo
/// 0,0005 x √2 x esse perímetro x altura.
fn limite_do_arredondamento(g: &ParedeGeo, vaos: &[[f64; 4]]) -> f64 {
    let total = perimetro_das_pecas(g, &[])
        + vaos
            .iter()
            .map(|v| perimetro_das_pecas(g, &[(v[0], v[1])]))
            .sum::<f64>();
    0.0005 * std::f64::consts::SQRT_2 * total * g.altura
}

/// A conta das peças com as coordenadas LOCAIS arredondadas a micrômetros (a mesma conta de `local_um`): a área e o
/// volume que a malha teria se fosse exata no µm. Vértices em (s, t) = (s, f − f[0]), como na malha.
fn volume_da_conta_arredondada(g: &ParedeGeo, vaos: &[[f64; 4]]) -> f64 {
    let arredonda = |v: f64| (v * 1000.0).round() / 1000.0;
    let area = |vs: &[(f64, f64)]| -> f64 {
        modelo::juncao::pecas_da_parede(g, vs)
            .iter()
            .map(|p| {
                let pontos: Vec<(f64, f64)> = p
                    .iter()
                    .map(|q| {
                        let (dx, dy) = (q.0 - g.inicio.0, q.1 - g.inicio.1);
                        let s = dx * g.u.0 + dy * g.u.1;
                        let t = dx * g.n.0 + dy * g.n.1 - g.f[0];
                        (arredonda(s), arredonda(t))
                    })
                    .collect();
                let n = pontos.len();
                let dupla: f64 = (0..n)
                    .map(|k| {
                        let (a, b) = (pontos[k], pontos[(k + 1) % n]);
                        a.0 * b.1 - b.0 * a.1
                    })
                    .sum();
                dupla.abs() / 2.0
            })
            .sum()
    };
    let a0 = area(&[]);
    let tirado: f64 = vaos
        .iter()
        .map(|v| (a0 - area(&[(v[0], v[1])])) * (v[3] - v[2]))
        .sum();
    a0 * g.altura - tirado
}

/// Vãos sorteados numa parede de comprimento `c`: 0 a 3, podendo começar em 0, acabar no comprimento e encostar um
/// no outro. Devolve `[x0, x1, z0, z1]` em mm, sem sobreposição.
fn vaos_sorteados(s: &mut Sorteio, c: f64) -> Vec<[f64; 4]> {
    let n = s.entre(0.0, 4.0).floor() as usize;
    let mut vaos: Vec<[f64; 4]> = Vec::new();
    let mut cursor = 0.0;
    for _ in 0..n {
        if cursor >= c {
            break;
        }
        let folga = if s.prox() < 0.5 {
            0.0
        } else {
            s.entre(0.0, 200.0).floor()
        };
        let x0 = (cursor + folga).min(c);
        let x1 = (x0 + s.entre(200.0, 900.0).floor()).min(c);
        if x1 <= x0 {
            break;
        }
        let z0 = s.entre(0.0, 300.0).floor();
        let z1 = s.entre(1200.0, 2700.0).floor();
        vaos.push([x0, x1, z0, z1]);
        cursor = x1;
    }
    vaos
}

/// Confere uma parede com vãos contra a conta das peças: volume = A(vazio) x altura − Σ [A(vazio) − A(só o vão)] x
/// (topo − base), para vãos que não se sobrepõem. Um vão de ponta a ponta: só que a malha, se houver, é sólida.
fn confere_pela_area_das_pecas(entrada: &str, g: &ParedeGeo, vaos: &[[f64; 4]], m: &MalhaMundo) {
    let c = g.comprimento;
    if vaos.iter().any(|v| v[0] <= 0.0 && v[1] >= c) {
        assert!(
            m.triangulos.is_empty() || solido(m),
            "{entrada}: vão de ponta a ponta e malha aberta"
        );
        return;
    }
    let a0 = area_das_pecas(g, &[]);
    let tirado: f64 = vaos
        .iter()
        .map(|v| (a0 - area_das_pecas(g, &[(v[0], v[1])])) * (v[3] - v[2]))
        .sum();
    let esperado = a0 * g.altura - tirado;
    let limite = limite_do_arredondamento(g, vaos);
    assert!(
        solido(m) && (volume(m) - esperado).abs() <= limite,
        "{entrada}: vãos {vaos:?}: volume da malha {} e da conta {esperado}, limite {limite}",
        volume(m)
    );
}

#[test]
fn sorteio_de_300_l_com_vaos_bate_com_a_conta_das_pecas() {
    // 300 cantos em L de 800 a 4000 mm, com 0 a 3 vãos por parede (ver `vaos_sorteados`).
    let mut s = Sorteio(20251230);
    for i in 0..300 {
        let (a, b) = (
            s.entre(800.0, 4000.0).floor(),
            s.entre(800.0, 4000.0).floor(),
        );
        let (inv_a, inv_b) = (s.prox() < 0.5, s.prox() < 0.5);
        let mut v = vec![
            geo_no_sentido((0.0, 0.0), (a, 0.0), inv_a),
            geo_no_sentido((0.0, 0.0), (0.0, b), inv_b),
        ];
        let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
        juntar(&mut v, &mut avisos);
        for (k, c) in [a, b].into_iter().enumerate() {
            let vaos = vaos_sorteados(&mut s, c);
            let m = malha(&v[k], &vaos);
            confere_pela_area_das_pecas(&format!("L {i}, parede {k}"), &v[k], &vaos, &m);
        }
    }
}

#[test]
fn sorteio_de_300_nos_com_vaos_bate_com_a_conta_das_pecas() {
    // 300 nós de 3 ou 4 paredes que começam no mesmo ponto, com ângulos em décimos de grau (ao menos 1 grau entre
    // paredes do nó), espessuras de 90 a 250 e lados de referência sorteados; 0 a 3 vãos por parede.
    let mut s = Sorteio(20251231);
    for i in 0..300 {
        let n = if s.prox() < 0.5 { 3 } else { 4 };
        let (x0, y0) = (
            s.entre(-50000.0, 50000.0).floor(),
            s.entre(-50000.0, 50000.0).floor(),
        );
        let mut angulos: Vec<f64> = Vec::new();
        while angulos.len() < n {
            let a = s.entre(0.0, 3600.0).floor();
            let distinto = angulos.iter().all(|b| {
                let d = (a - b).abs();
                d.min(3600.0 - d) >= 10.0
            });
            if distinto {
                angulos.push(a);
            }
        }
        let mut v = Vec::new();
        let mut comprimentos = Vec::new();
        for &a in &angulos {
            let r = (a / 10.0).to_radians();
            let c = s.entre(1000.0, 3000.0).floor();
            let esp = s.entre(90.0, 250.0).floor();
            let lado = match (s.prox() * 3.0) as u32 {
                0 => LadoReferencia::Esquerdo,
                1 => LadoReferencia::Direito,
                _ => LadoReferencia::Centro,
            };
            let ate = (x0 + c * r.cos(), y0 + c * r.sin());
            let inverte = s.prox() < 0.5;
            let g = if inverte {
                geo_com_lado_espessura(ate, (x0, y0), esp, lado)
            } else {
                geo_com_lado_espessura((x0, y0), ate, esp, lado)
            };
            v.push(g);
            comprimentos.push(c);
        }
        let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
        juntar(&mut v, &mut avisos);
        for k in 0..v.len() {
            let vaos = vaos_sorteados(&mut s, comprimentos[k]);
            let m = malha(&v[k], &vaos);
            confere_pela_area_das_pecas(
                &format!("nó {i}, parede {k}, ângulos {angulos:?}"),
                &v[k],
                &vaos,
                &m,
            );
        }
    }
}

/// Entrada 6 do sorteio de nós com vãos (semente 20251231): a malha e a conta das peças diferem em 453,6 mm³, que é
/// arredondamento a micrômetro (a conta com as coordenadas arredondadas bate a 1e-9, e o desvio cabe no limite
/// `limite_do_arredondamento`). Fica fixa para que nenhuma mudança de regra a esconda.
#[test]
fn entrada_6_do_sorteio_de_nos_com_vaos_e_arredondamento_a_micrometro() {
    let (x0, y0) = (41996.0, 48641.0);
    let paredes: [(f64, f64, f64, LadoReferencia); 4] = [
        (599.0, 1242.0, 180.0, LadoReferencia::Centro),
        (1044.0, 1631.0, 193.0, LadoReferencia::Centro),
        (843.0, 2773.0, 210.0, LadoReferencia::Direito),
        (2201.0, 1671.0, 195.0, LadoReferencia::Direito),
    ];
    let mut v: Vec<ParedeGeo> = paredes
        .iter()
        .map(|&(a, c, esp, lado)| {
            let r = (a / 10.0).to_radians();
            let ate = (x0 + c * r.cos(), y0 + c * r.sin());
            geo_com_lado_espessura((x0, y0), ate, esp, lado)
        })
        .collect();
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    let vaos = [[88.0, 911.0, 136.0, 1714.0], [986.0, 1242.0, 6.0, 1282.0]];
    let m = malha(&v[0], &vaos);
    // A prova: a conta das peças com as coordenadas locais em micrômetros bate com a malha a 1e-9.
    let arredondada = volume_da_conta_arredondada(&v[0], &vaos);
    assert!(
        (volume(&m) - arredondada).abs() <= 1e-9 * arredondada.abs(),
        "malha {} e conta arredondada {arredondada}: não é arredondamento",
        volume(&m)
    );
    confere_pela_area_das_pecas("entrada 6, parede 0", &v[0], &vaos, &m);
}
