//! Puxar (etapa 2C, parte B): o limite (B3), o cálculo do puxar (B1, B4) e as provas B6. Cada teste diz de qual item é.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use glam::{DVec2, DVec3};
use modelo_livre::desenho;
use modelo_livre::puxar::{ErroPuxar, Limite, limite_do_puxar, puxar};
use modelo_livre::{
    AlvoRef, ErroLivre, LARGURA_MINIMA_M, ModeloLivre, de_geometria, para_geometria,
    para_geometria_a_partir,
};
use sketchcraft::csg;
use sketchcraft::model::{Id, Model, pairs};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn rect(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + h, z),
        p(x, y + h, z),
    ]
}

/// Uma caixa de `w` x `d` x `h` (metros) com canto em (x, y, 0), no grupo que a operação cria, e o id do grupo.
fn caixa_em(m: &mut ModeloLivre, x: f64, y: f64, w: f64, d: f64, h: f64) -> Id {
    let polys = csg::prism(&rect(x, y, w, d, 0.0), p(0.0, 0.0, h), None);
    m.operar(None, |m| csg::to_group(m, &polys, "c"))
        .expect("a caixa entra")
}

/// A caixa de 0,6 x 0,56 x 0,72 m, canto na origem.
fn caixa(m: &mut ModeloLivre) -> Id {
    caixa_em(m, 0.0, 0.0, 0.6, 0.56, 0.72)
}

/// A face do modelo cujo centro está mais perto de `c`.
fn face_em(m: &ModeloLivre, c: DVec3) -> Id {
    let modelo: &Model = m.modelo();
    *modelo
        .faces
        .keys()
        .min_by(|a, b| {
            modelo
                .center(**a)
                .distance(c)
                .total_cmp(&modelo.center(**b).distance(c))
        })
        .expect("uma face")
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

// ----- B3: limite ---------------------------------------------------------------------------------------------------

#[test]
fn b3_topo_da_caixa_para_cima_nao_tem_limite() {
    // B3: nada acima do topo: caminho livre (None)
    let mut m = ModeloLivre::novo();
    caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    assert_eq!(limite_do_puxar(&m, topo, true), Ok(None));
}

#[test]
fn b3_topo_da_caixa_para_baixo_chega_exato_no_piso() {
    // B3: o piso é paralelo e está a 0,72 m no caminho: encosta, e o limite é a altura exata
    let mut m = ModeloLivre::novo();
    caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let lim = limite_do_puxar(&m, topo, false)
        .expect("ok")
        .expect("há limite");
    assert!(lim.encosta, "{lim:?}");
    assert!(perto(lim.distancia, 0.72), "{lim:?}");
}

#[test]
fn b3_retangulo_no_piso_para_cima_bate_na_parede_sem_encosto() {
    // B3: uma parede em pé (vertical, de z = 0,3 a 1,0 m) sobre o retângulo do piso: a parede é parede (não paralela),
    // então a distância é a altura menos 0,05 mm, sem encosto
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.6, 0.0, 0.0),
            p(0.6, 0.56, 0.0),
            p(0.0, 0.56, 0.0),
        ],
        None,
    )
    .expect("piso");
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.3, 0.1, 0.3),
            p(0.3, 0.5, 0.3),
            p(0.3, 0.5, 1.0),
            p(0.3, 0.1, 1.0),
        ],
        None,
    )
    .expect("parede");
    let piso = face_em(&m, p(0.3, 0.28, 0.0));
    let lim = limite_do_puxar(&m, piso, true)
        .expect("ok")
        .expect("há limite");
    assert!(!lim.encosta, "{lim:?}");
    assert!(perto(lim.distancia, 0.3 - 5e-5), "{lim:?}");
}

// ----- B1: soma de bordas (primeira prova: a caixa puxada com medida digitada) -------------------------------------

/// Volume do grupo (m³), pelo núcleo. Sem sólido fechado, `None`.
fn volume_do_grupo(m: &ModeloLivre, g: Id) -> Option<f64> {
    let mut c = m.modelo().clone();
    csg::solid_info(&mut c, g)
}

#[test]
fn b1_caixa_puxada_para_fora_e_solido_fechado_com_volume_esperado() {
    // B1: 0,6 x 0,56 x 0,72 m; puxa o topo 0,20 m para cima: prisma de 0,6 x 0,56 x 0,20 m soma ao volume
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let r = puxar(&mut m, topo, 0.2, None).expect("o puxar cabe");
    assert!(r.mudou);
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.6 * 0.56 * 0.92), "volume {v}");
    // as 4 laterais novas são coplanares às paredes da caixa e se fundem nelas (B5): fundo, 4 paredes altas, topo
    let do_grupo = m
        .modelo()
        .faces
        .values()
        .filter(|f| f.group == Some(g))
        .count();
    assert_eq!(do_grupo, 6);
    assert_eq!(r.face, Some(topo));
}

// ----- B6.1: caixa 600 x 560 x 720 mm, cada face para fora e para dentro -------------------------------------------

/// Vértices, arestas e faces do modelo inteiro (a caixa é o único conteúdo do teste).
fn contagem(m: &ModeloLivre) -> (usize, usize, usize) {
    let mo = m.modelo();
    (mo.vertices.len(), mo.edges.len(), mo.faces.len())
}

#[test]
fn b6_1_caixa_cada_face_mais_e_menos_37_5_mm() {
    // V = 0,6 x 0,56 x 0,72 = 0,24192 m³. Puxar d (com sinal, na normal mostrada) soma A x d; sempre 8/12/6.
    let v0 = 0.6 * 0.56 * 0.72;
    let centros = [
        (p(0.3, 0.28, 0.72), 0.6 * 0.56),
        (p(0.3, 0.28, 0.0), 0.6 * 0.56),
        (p(0.3, 0.0, 0.36), 0.6 * 0.72),
        (p(0.3, 0.56, 0.36), 0.6 * 0.72),
        (p(0.0, 0.28, 0.36), 0.56 * 0.72),
        (p(0.6, 0.28, 0.36), 0.56 * 0.72),
    ];
    for (c, area) in centros {
        for d in [0.0375_f64, -0.0375] {
            let mut m = ModeloLivre::novo();
            let g = caixa(&mut m);
            let f = face_em(&m, c);
            let r =
                puxar(&mut m, f, d, None).unwrap_or_else(|e| panic!("face em {c:?}, d {d}: {e}"));
            assert!(r.mudou);
            let v = volume_do_grupo(&m, g).unwrap_or_else(|| panic!("sem sólido em {c:?} d {d}"));
            assert!(perto(v, v0 + area * d), "face em {c:?}, d {d}: volume {v}");
            assert_eq!(contagem(&m), (8, 12, 6), "face em {c:?}, d {d}");
        }
    }
}

#[test]
fn b6_1_topo_mais_e_menos_100_mm() {
    // topo +100: V + 0,6 x 0,56 x 0,1; topo -100: V - o mesmo
    let v0 = 0.6 * 0.56 * 0.72;
    let a = 0.6 * 0.56;
    for d in [0.1_f64, -0.1] {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        let topo = face_em(&m, p(0.3, 0.28, 0.72));
        puxar(&mut m, topo, d, None).expect("o topo cabe");
        let v = volume_do_grupo(&m, g).expect("sólido fechado");
        assert!(perto(v, v0 + a * d), "d {d}: volume {v}");
        assert_eq!(contagem(&m), (8, 12, 6), "d {d}");
    }
}

// ----- B6.2: figuras soltas no piso, para cima e para baixo --------------------------------------------------------

/// Volume pela divergência das faces do grupo (só as de borda do sólido: o teste não usa folha), com cada face
/// orientada pela própria normal. Confere a orientação que o puxar gravou.
fn volume_por_divergencia(m: &ModeloLivre, grupo: Option<Id>) -> f64 {
    let mo = m.modelo();
    let mut v = 0.0;
    for (id, f) in mo.faces.iter().filter(|(_, f)| f.group == grupo) {
        let n = mo.normal(*id);
        let furos: Vec<Vec<DVec3>> = f.holes.iter().map(|h| mo.pts(h)).collect();
        for t in sketchcraft::geom::triangulate(&mo.pts(&f.outer), &furos, n) {
            v += t[0].dot(t[1].cross(t[2])) / 6.0;
        }
    }
    v
}

/// Cada aresta usada por uma quantidade par de faces do grupo (sólido fechado, sem folha).
fn uso_par(m: &ModeloLivre, grupo: Option<Id>) -> bool {
    let mo = m.modelo();
    let mut usos: std::collections::HashMap<(Id, Id), usize> = std::collections::HashMap::new();
    for f in mo.faces.values().filter(|f| f.group == grupo) {
        for l in f.loops() {
            for (a, b) in sketchcraft::model::pairs(l) {
                *usos.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    usos.values().all(|n| n % 2 == 0)
}

/// Um polígono no piso (z = 0), desenhado com linhas que fecham no primeiro ponto, no grupo solto.
fn poligono_no_piso(m: &mut ModeloLivre, pts: &[DVec3]) {
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        desenho::desenhar_linha(m, None, a, b, None).expect("a linha entra");
    }
}

#[test]
fn b6_2_retangulo_solto_para_cima_e_para_baixo() {
    // V = 0,6 x 0,56 x 0,2 nos dois sentidos: o retângulo solto vira caixa fechada para qualquer lado
    for d in [0.2_f64, -0.2] {
        let mut m = ModeloLivre::novo();
        desenho::desenhar_retangulo(
            &mut m,
            None,
            [
                p(0.0, 0.0, 0.0),
                p(0.6, 0.0, 0.0),
                p(0.6, 0.56, 0.0),
                p(0.0, 0.56, 0.0),
            ],
            None,
        )
        .expect("o retângulo entra");
        let f = face_em(&m, p(0.3, 0.28, 0.0));
        puxar(&mut m, f, d, None).unwrap_or_else(|e| panic!("d {d}: {e}"));
        let v = volume_por_divergencia(&m, None);
        assert!(perto(v.abs(), 0.6 * 0.56 * 0.2), "d {d}: volume {v}");
        assert!(uso_par(&m, None), "d {d}: aresta sem par");
        assert_eq!(contagem(&m), (8, 12, 6), "d {d}");
    }
}

#[test]
fn b6_2_triangulo_e_l_soltos_para_cima() {
    // triângulo: área 0,6 x 0,56 / 2; L de 0,6 x 0,4 com braço de 0,2 x 0,2 (área 0,6 x 0,4 - 0,4 x 0,2 = 0,16)
    let tri = [p(0.0, 0.0, 0.0), p(0.6, 0.0, 0.0), p(0.0, 0.56, 0.0)];
    let l = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.2, 0.0),
        p(0.2, 0.2, 0.0),
        p(0.2, 0.4, 0.0),
        p(0.0, 0.4, 0.0),
    ];
    for (nome, pts, area) in [
        ("triangulo", &tri[..], 0.6 * 0.56 / 2.0),
        ("l", &l[..], 0.6 * 0.2 + 0.2 * 0.2),
    ] {
        let mut m = ModeloLivre::novo();
        poligono_no_piso(&mut m, pts);
        let c = pts.iter().fold(DVec3::ZERO, |a, q| a + *q) / pts.len() as f64;
        let f = face_em(&m, c);
        puxar(&mut m, f, 0.1, None).unwrap_or_else(|e| panic!("{nome}: {e}"));
        let v = volume_por_divergencia(&m, None);
        assert!(perto(v.abs(), area * 0.1), "{nome}: volume {v}");
        assert!(uso_par(&m, None), "{nome}: aresta sem par");
    }
}

#[test]
fn b6_2_circulo_solto_de_24_e_360_lados_com_raios_de_5_a_30_mm() {
    // área do polígono regular: ½ n r² sen(2π/n); volume = área x 0,05 m
    for lados in [24_usize, 360] {
        for r in [0.005_f64, 0.010, 0.020, 0.030] {
            let mut m = ModeloLivre::novo();
            desenho::desenhar_circulo(
                &mut m,
                None,
                p(0.0, 0.0, 0.0),
                p(0.0, 0.0, 1.0),
                p(1.0, 0.0, 0.0),
                r,
                lados,
                None,
            )
            .expect("o círculo entra");
            let f = face_em(&m, p(0.0, 0.0, 0.0));
            puxar(&mut m, f, 0.05, None).unwrap_or_else(|e| panic!("n {lados} r {r}: {e}"));
            let area =
                0.5 * lados as f64 * r * r * (2.0 * std::f64::consts::PI / lados as f64).sin();
            let v = volume_por_divergencia(&m, None);
            assert!(
                (v - area * 0.05).abs() < 1e-12,
                "n {lados} r {r}: volume {v}, esperado {}",
                area * 0.05
            );
            assert!(uso_par(&m, None), "n {lados} r {r}: aresta sem par");
        }
    }
}

// ----- B6.3: rebaixo, ressalto e furo passante no topo da caixa ----------------------------------------------------

/// Retângulo 0,2 x 0,16 m (área 0,032 m²) no topo da caixa (z = 0,72), no grupo `g`; devolve a face do retângulo.
fn retangulo_no_topo(m: &mut ModeloLivre, g: Id) -> Id {
    desenho::desenhar_retangulo(
        m,
        Some(g),
        [
            p(0.2, 0.2, 0.72),
            p(0.4, 0.2, 0.72),
            p(0.4, 0.36, 0.72),
            p(0.2, 0.36, 0.72),
        ],
        None,
    )
    .expect("o retângulo entra no topo");
    // o retângulo é a face de 4 vértices, sem furo, no nível do topo (o topo com o furo tem furo e é outra face)
    let modelo: &Model = m.modelo();
    *modelo
        .faces
        .iter()
        .find(|(_, f)| {
            f.holes.is_empty()
                && f.outer.len() == 4
                && f.outer.iter().all(|v| (modelo.p(*v).z - 0.72).abs() < 1e-9)
                && f.outer.iter().all(|v| {
                    let q = modelo.p(*v);
                    (0.2 - 1e-9..=0.4 + 1e-9).contains(&q.x)
                        && (0.2 - 1e-9..=0.36 + 1e-9).contains(&q.y)
                })
        })
        .map(|(id, _)| id)
        .expect("o retângulo do topo")
}

/// Furo passante: V - A + F - (contornos de furo) = 0, pela contagem do modelo inteiro (a caixa é o único conteúdo).
fn euler_do_furo(m: &ModeloLivre) -> i64 {
    let mo = m.modelo();
    let contornos: usize = mo.faces.values().map(|f| f.holes.len()).sum();
    mo.vertices.len() as i64 - mo.edges.len() as i64 + mo.faces.len() as i64 - contornos as i64
}

#[test]
fn b6_3_rebaixo_e_ressalto_no_topo() {
    // a = 0,2 x 0,16 = 0,032 m²; rebaixo de 0,1 tira a x 0,1; ressalto de 0,1 põe a x 0,1
    let v0 = 0.6 * 0.56 * 0.72;
    let a = 0.2 * 0.16;
    for d in [-0.1_f64, 0.1] {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        let r = retangulo_no_topo(&mut m, g);
        let puxado = puxar(&mut m, r, d, None).unwrap_or_else(|e| panic!("d {d}: {e}"));
        assert!(puxado.mudou);
        let v = volume_do_grupo(&m, g).expect("sólido fechado");
        assert!(perto(v, v0 + a * d), "d {d}: volume {v}");
        assert!(uso_par(&m, Some(g)), "d {d}: aresta sem par");
    }
}

#[test]
fn b6_3_furo_passante_com_o_limite_exato() {
    // o retângulo do topo puxado para baixo pela altura toda (0,72): furo passante, V - A + F - contornos = 0
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let r = retangulo_no_topo(&mut m, g);
    puxar(&mut m, r, -0.72, None).expect("o furo passa");
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.6 * 0.56 * 0.72 - 0.032 * 0.72), "volume {v}");
    assert_eq!(euler_do_furo(&m), 0, "V-A+F-contornos");
}

// ----- B6.4: peça em L (o perfil de segunda_rodada.rs, extrudado 0,4 m em y) --------------------------------------

/// A peça em L e o id do grupo. Perfil no plano XZ: 0,6 de base até 0,3; braço de 0,3 até 0,72.
fn peca_em_l_b6(m: &mut ModeloLivre) -> Id {
    let perfil = vec![
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.0, 0.3),
        p(0.3, 0.0, 0.3),
        p(0.3, 0.0, 0.72),
        p(0.0, 0.0, 0.72),
    ];
    m.operar(None, |m| {
        csg::to_group(m, &csg::prism(&perfil, p(0.0, 0.4, 0.0), None), "L")
    })
    .expect("a peça em L entra")
}

#[test]
fn b6_4_degrau_subido_ate_o_nivel_vira_caixa() {
    // o degrau (topo em z 0,3, x de 0,3 a 0,6) sobe 0,42 até 0,72: o perfil vira retângulo 0,6 x 0,72
    let mut m = ModeloLivre::novo();
    let g = peca_em_l_b6(&mut m);
    let degrau = face_em(&m, p(0.45, 0.2, 0.3));
    puxar(&mut m, degrau, 0.42, None).expect("o degrau sobe");
    assert_eq!(contagem(&m), (8, 12, 6));
    assert!(perto(
        volume_do_grupo(&m, g).expect("sólido"),
        0.6 * 0.4 * 0.72
    ));
}

#[test]
fn b6_4_topo_alto_descido_ate_o_nivel_vira_caixa() {
    // o topo do braço (z 0,72) desce 0,42 até 0,3: o perfil vira retângulo 0,6 x 0,3
    let mut m = ModeloLivre::novo();
    let g = peca_em_l_b6(&mut m);
    let topo = face_em(&m, p(0.15, 0.2, 0.72));
    puxar(&mut m, topo, -0.42, None).expect("o topo desce");
    assert_eq!(contagem(&m), (8, 12, 6));
    assert!(perto(
        volume_do_grupo(&m, g).expect("sólido"),
        0.6 * 0.4 * 0.3
    ));
}

#[test]
fn b6_4_topo_empurrado_0_72_tira_o_braco_e_0_9_da_limite_720() {
    // V da peça = (0,6 x 0,3 + 0,3 x 0,42) x 0,4 = 0,1224 m³. Empurrar a coluna x 0 a 0,3, z 0 a 0,72, tira 0,3 x 0,72 x 0,4
    // = 0,0864 m³: sobra a caixa 0,3 x 0,3 x 0,4 = 0,036 m³, com 8 vértices
    let mut m = ModeloLivre::novo();
    peca_em_l_b6(&mut m);
    let topo = face_em(&m, p(0.15, 0.2, 0.72));
    let r = puxar(&mut m, topo, -0.9, None);
    assert_eq!(r, Err(ErroPuxar::Limite { mm: 720.0 }), "0,9 passa do chão");
    let mut m = ModeloLivre::novo();
    let g2 = peca_em_l_b6(&mut m);
    let topo = face_em(&m, p(0.15, 0.2, 0.72));
    puxar(&mut m, topo, -0.72, None).expect("0,72 cabe exato");
    assert_eq!(contagem(&m), (8, 12, 6));
    assert!(perto(
        volume_do_grupo(&m, g2).expect("sólido"),
        0.3 * 0.3 * 0.4
    ));
}

// ----- B6.10: inverso; B4: erros; B6.11: modelo intacto em erro ----------------------------------------------------

#[test]
fn b6_10_puxar_e_empurrar_de_volta_devolve_o_volume_e_a_contagem() {
    // +d e depois -d: mesmo volume e mesma contagem (9 da B6.10 sem divisória juntada: a caixa, 8/12/6)
    let v0 = 0.6 * 0.56 * 0.72;
    for (c, d) in [
        (p(0.3, 0.28, 0.72), 0.05_f64),
        (p(0.0, 0.28, 0.36), 0.0375),
        (p(0.3, 0.0, 0.36), 0.2),
    ] {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        let f = face_em(&m, c);
        puxar(&mut m, f, d, None).expect("vai");
        let f2 = face_em(&m, c + DVec3::new(0.0, 0.0, 0.0) * d);
        puxar(&mut m, f2, -d, None).expect("volta");
        assert!(
            perto(volume_do_grupo(&m, g).expect("sólido"), v0),
            "{c:?} d {d}"
        );
        assert_eq!(contagem(&m), (8, 12, 6), "{c:?} d {d}");
    }
}

#[test]
fn b4_pequena_zero_e_inexistente() {
    let mut m = ModeloLivre::novo();
    caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    // 0,04 mm: menor que 0,05 mm
    assert_eq!(puxar(&mut m, topo, 0.00004, None), Err(ErroPuxar::Pequena));
    // zero: nada muda
    let r = puxar(&mut m, topo, 0.0, None).expect("zero é aceito");
    assert!(!r.mudou);
    // face que não existe
    assert_eq!(
        puxar(&mut m, 999_999, 0.1, None),
        Err(ErroPuxar::Inexistente)
    );
    // medida que não é número
    assert!(matches!(
        puxar(&mut m, topo, f64::NAN, None),
        Err(ErroPuxar::Medida(_))
    ));
    assert!(matches!(
        puxar(&mut m, topo, f64::INFINITY, None),
        Err(ErroPuxar::Medida(_))
    ));
}

#[test]
fn b4_limite_em_milimetros_quando_o_piso_barra() {
    // o topo da caixa descido 0,8 m: o piso fica a 0,72 m; a mensagem diz o máximo em mm
    let mut m = ModeloLivre::novo();
    caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    assert_eq!(
        puxar(&mut m, topo, -0.8, None),
        Err(ErroPuxar::Limite { mm: 720.0 })
    );
    let texto = ErroPuxar::Limite { mm: 720.0 }.to_string();
    assert!(texto.contains("720 mm"), "{texto}");
}

#[test]
fn b6_11_modelo_intacto_em_todo_erro() {
    // cada recusa deixa vértices, arestas e faces exatamente como estavam
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let antes = (
        m.modelo().vertices.clone(),
        m.modelo().edges.clone(),
        m.modelo().faces.clone(),
    );
    let v_antes = volume_do_grupo(&m, g);
    for (f, d) in [
        (topo, -0.8),
        (topo, 0.00001),
        (999_999, 0.1),
        (topo, f64::NAN),
    ] {
        assert!(puxar(&mut m, f, d, None).is_err(), "d {d}");
        let depois = (
            m.modelo().vertices.clone(),
            m.modelo().edges.clone(),
            m.modelo().faces.clone(),
        );
        assert!(depois == antes, "o modelo mudou depois de recusar d {d}");
        assert_eq!(volume_do_grupo(&m, g), v_antes);
    }
}

// ----- B6.5: peça em C; B6.6: contorno encostado; B6.7: anel com miolo; B6.8: rabo de andorinha ------------------

/// Uma peça de perfil (no plano XZ) extrudada 0,4 m em y, no grupo que a operação cria.
fn perfil_xz(m: &mut ModeloLivre, perfil: &[DVec3], nome: &str) -> Id {
    m.operar(None, |m| {
        csg::to_group(m, &csg::prism(perfil, p(0.0, 0.4, 0.0), None), nome)
    })
    .expect("a peça entra")
}

#[test]
fn b6_5_peca_em_c_fecha_o_vao_e_depois_da_limite() {
    // U de 0,9 de largura, 0,72 de altura, vão de 0,3 até 0,6 entre os braços (z de 0,2 a 0,72).
    // A face de dentro do braço da esquerda (x = 0,3) puxada 0,3 chega à do braço da direita: fecha o vão.
    let perfil = [
        p(0.0, 0.0, 0.0),
        p(0.9, 0.0, 0.0),
        p(0.9, 0.0, 0.72),
        p(0.6, 0.0, 0.72),
        p(0.6, 0.0, 0.2),
        p(0.3, 0.0, 0.2),
        p(0.3, 0.0, 0.72),
        p(0.0, 0.0, 0.72),
    ];
    let mut m = ModeloLivre::novo();
    let g = perfil_xz(&mut m, &perfil, "C");
    let dentro = face_em(&m, p(0.3, 0.2, 0.46));
    puxar(&mut m, dentro, 0.3, None).expect("o vão fecha exato");
    // U: 0,9 x 0,2 + 2 x 0,3 x 0,52 = 0,492 m²; o vão soma 0,3 x 0,52 = 0,156 m²; x 0,4 m de profundidade
    let v = volume_do_grupo(&m, g).expect("sólido");
    assert!(perto(v, (0.492 + 0.156) * 0.4), "volume {v}");
}

#[test]
fn b6_5_peca_em_c_alem_do_vao_da_limite() {
    let perfil = [
        p(0.0, 0.0, 0.0),
        p(0.9, 0.0, 0.0),
        p(0.9, 0.0, 0.72),
        p(0.6, 0.0, 0.72),
        p(0.6, 0.0, 0.2),
        p(0.3, 0.0, 0.2),
        p(0.3, 0.0, 0.72),
        p(0.0, 0.0, 0.72),
    ];
    let mut m = ModeloLivre::novo();
    perfil_xz(&mut m, &perfil, "C");
    let dentro = face_em(&m, p(0.3, 0.2, 0.46));
    assert!(matches!(
        puxar(&mut m, dentro, 0.35, None),
        Err(ErroPuxar::Limite { .. })
    ));
}

#[test]
fn b6_6_contorno_encostado_no_grupo_da_caixa_funde_e_soma() {
    // retângulo 0,3 x 0,56 no piso, encostado na aresta x = 0,6 da caixa, no MESMO grupo: puxado 0,2, funde
    let v0 = 0.6 * 0.56 * 0.72;
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.6, 0.0, 0.0),
            p(0.9, 0.0, 0.0),
            p(0.9, 0.56, 0.0),
            p(0.6, 0.56, 0.0),
        ],
        None,
    )
    .expect("o retângulo entra");
    let f = face_em(&m, p(0.75, 0.28, 0.0));
    let sinal = if m.modelo().normal(f).z > 0.0 {
        1.0
    } else {
        -1.0
    };
    // para cima, com o sinal da normal que aponta para cima: o piso da caixa fica no mesmo plano (z = 0)
    puxar(&mut m, f, 0.2 * sinal, None).expect("o contorno puxa");
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, v0 + 0.3 * 0.56 * 0.2), "volume {v}");
}

#[test]
fn b6_6_contorno_encostado_no_grupo_solto_nao_funde() {
    // o mesmo retângulo num grupo solto: a caixa segue intacta, e o retângulo vira o seu próprio prisma
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.6, 0.0, 0.0),
            p(0.9, 0.0, 0.0),
            p(0.9, 0.56, 0.0),
            p(0.6, 0.56, 0.0),
        ],
        None,
    )
    .expect("o retângulo entra");
    let f = face_em(&m, p(0.75, 0.28, 0.0));
    let sinal = if m.modelo().normal(f).z > 0.0 {
        1.0
    } else {
        -1.0
    };
    puxar(&mut m, f, 0.2 * sinal, None).expect("o retângulo puxa");
    let v_caixa = volume_do_grupo(&m, g).expect("a caixa é sólido");
    assert!(
        perto(v_caixa, 0.6 * 0.56 * 0.72),
        "a caixa mudou: {v_caixa}"
    );
    let v_solto = volume_por_divergencia(&m, None).abs();
    assert!(perto(v_solto, 0.3 * 0.56 * 0.2), "prisma solto: {v_solto}");
}

#[test]
fn b6_7_anel_de_offset_com_miolo() {
    // retângulo 0,6 x 0,56 com retângulo 0,2 x 0,16 dentro (ambos no piso, grupo solto): puxa o anel 0,1.
    // O anel é o prisma de 0,6 x 0,56 menos 0,2 x 0,16, com fundo e laterais; o miolo fica como folha
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.6, 0.0, 0.0),
            p(0.6, 0.56, 0.0),
            p(0.0, 0.56, 0.0),
        ],
        None,
    )
    .expect("o retângulo de fora entra");
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.2, 0.2, 0.0),
            p(0.4, 0.2, 0.0),
            p(0.4, 0.36, 0.0),
            p(0.2, 0.36, 0.0),
        ],
        None,
    )
    .expect("o miolo entra");
    let anel = *m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.holes.len() == 1)
        .map(|(id, _)| id)
        .expect("o anel tem um furo");
    let miolo = *m
        .modelo()
        .faces
        .iter()
        .find(|(id, f)| **id != anel && f.holes.is_empty() && f.outer.len() == 4)
        .map(|(id, _)| id)
        .expect("o miolo");
    let sinal = if m.modelo().normal(anel).z > 0.0 {
        1.0
    } else {
        -1.0
    };
    puxar(&mut m, anel, 0.1 * sinal, None).expect("o anel puxa");
    let v = volume_por_divergencia(&m, None).abs();
    assert!(
        perto(v, (0.6 * 0.56 - 0.2 * 0.16) * 0.1),
        "anel: volume {v}"
    );
    // sólido fechado sem contar o miolo (folha)
    let mo = m.modelo();
    let mut usos: std::collections::HashMap<(Id, Id), usize> = std::collections::HashMap::new();
    for f in mo
        .faces
        .iter()
        .filter(|(id, _)| **id != miolo)
        .map(|(_, f)| f)
    {
        for l in f.loops() {
            for (a, b) in sketchcraft::model::pairs(l) {
                *usos.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    assert!(usos.values().all(|n| n % 2 == 0), "aresta sem par no anel");
    assert!(mo.faces.contains_key(&miolo), "o miolo ficou");
}

#[test]
fn b6_8_rabo_de_andorinha_puxar_o_fundo_da_limite_zero() {
    // bloco 0,9 x 0,4 x 0,72 com rabo de andorinha no topo: boca 0,3 (z 0,72), fundo 0,4 (z 0,62), fundura 0,1.
    // O fundo puxado para cima encosta nas laterais que se estreitam: limite 0
    let perfil = [
        p(0.0, 0.0, 0.0),
        p(0.9, 0.0, 0.0),
        p(0.9, 0.0, 0.72),
        p(0.6, 0.0, 0.72),
        p(0.65, 0.0, 0.62),
        p(0.25, 0.0, 0.62),
        p(0.3, 0.0, 0.72),
        p(0.0, 0.0, 0.72),
    ];
    let mut m = ModeloLivre::novo();
    perfil_xz(&mut m, &perfil, "rabo");
    let fundo = face_em(&m, p(0.45, 0.2, 0.62));
    assert_eq!(
        limite_do_puxar(&m, fundo, true).map(|l| l.map(|l| l.distancia)),
        Ok(Some(0.0))
    );
    assert_eq!(
        puxar(&mut m, fundo, 0.05, None),
        Err(ErroPuxar::Limite { mm: 0.0 })
    );
}

// ----- B6.9 (partes): divisória que sobe junto; Sumiria; parede interna ----------------------------------------

#[test]
fn b6_9_linha_vertical_na_frente_sobe_junto_com_o_topo() {
    // a frente da caixa dividida por uma linha de cima a baixo (x = 0,3): 7 faces; topo +100 mm, a divisória sobe junto
    let v0 = 0.6 * 0.56 * 0.72;
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_linha(&mut m, Some(g), p(0.3, 0.0, 0.0), p(0.3, 0.0, 0.72), None)
        .expect("a linha entra");
    assert_eq!(contagem(&m).2, 7, "a frente dividida: 7 faces antes");
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    let v = volume_do_grupo(&m, g).expect("sólido");
    assert!(perto(v, v0 + 0.6 * 0.56 * 0.1), "volume {v}");
    assert_eq!(contagem(&m).2, 7, "a divisória sobe junto: 7 faces");
}

#[test]
fn b4_sumiria_topo_ate_o_fundo_apaga_a_caixa_e_nada_muda() {
    // o topo descido 0,72 chega ao fundo: não sobra peça de borda; recusa, e o modelo fica como estava
    let mut m = ModeloLivre::novo();
    caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let antes = m.modelo().faces.clone();
    assert_eq!(puxar(&mut m, topo, -0.72, None), Err(ErroPuxar::Sumiria));
    assert!(m.modelo().faces == antes, "o modelo mudou");
}

#[test]
fn b4_parede_interna_entre_o_topo_e_o_piso_e_recusada() {
    // uma parede (retângulo vertical) dentro do volume da caixa, no mesmo grupo: o topo não puxa
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.3, 0.0, 0.0),
            p(0.3, 0.56, 0.0),
            p(0.3, 0.56, 0.72),
            p(0.3, 0.0, 0.72),
        ],
        None,
    )
    .expect("a parede entra");
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let r = puxar(&mut m, topo, 0.1, None);
    assert!(matches!(r, Err(ErroPuxar::ParedeInterna)), "{r:?}");
}

// ----- B6.12: campanha com semente fixa ----------------------------------------------------------------------------

/// Gerador de números pseudo-aleatórios (xorshift64): semente fixa, sem dependência nova.
struct Sorte(u64);

impl Sorte {
    fn prox(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// Número em [0, 1).
    fn unit(&mut self) -> f64 {
        (self.prox() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Semente da campanha: a padrão, ou a de `CAMPANHA_SEMENTE` (decimal), para rodar outras sementes.
fn semente(padrao: u64) -> u64 {
    std::env::var("CAMPANHA_SEMENTE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(padrao)
}

/// Área de uma face (contorno menos furos), pelo núcleo.
fn area_da_face(m: &ModeloLivre, f: Id) -> f64 {
    let mo = m.modelo();
    let face = &mo.faces[&f];
    let n = mo.normal(f);
    let furos: Vec<Vec<DVec3>> = face.holes.iter().map(|h| mo.pts(h)).collect();
    sketchcraft::geom::triangulate(&mo.pts(&face.outer), &furos, n)
        .iter()
        .map(|t| 0.5 * (t[1] - t[0]).cross(t[2] - t[0]).dot(n))
        .sum()
}

/// Möller-Trumbore: o raio de `o` em `d` corta o triângulo `t` à frente da origem.
fn raio_acerta_triangulo(o: DVec3, d: DVec3, t: [DVec3; 3]) -> bool {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let h = d.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-14 {
        return false;
    }
    let f = 1.0 / a;
    let s = o - t[0];
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let qv = s.cross(e1);
    let v = f * d.dot(qv);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    f * e2.dot(qv) > 1e-12
}

/// Se `q` está no prisma que a puxada varre: entre o plano da face e o plano dela deslocado `dist` ao longo de `n`, e
/// dentro do contorno da face (com furos), no plano.
fn no_prisma_da_puxada(antes: &Model, face: Id, dist: f64, q: DVec3) -> bool {
    let n = antes.normal(face);
    let f = &antes.faces[&face];
    let p0 = antes.p(f.outer[0]);
    let h = (q - p0).dot(n);
    let (lo, hi) = (dist.min(0.0), dist.max(0.0));
    if h < lo - 1e-9 || h > hi + 1e-9 {
        return false;
    }
    let (u, v) = sketchcraft::geom::basis(n);
    let em2 = |x: DVec3| DVec2::new((x - p0).dot(u), (x - p0).dot(v));
    let qq = em2(q);
    let mut dentro = false;
    let contornos: Vec<Vec<DVec3>> = std::iter::once(antes.pts(&f.outer))
        .chain(f.holes.iter().map(|hh| antes.pts(hh)))
        .collect();
    for c in contornos {
        let pts: Vec<DVec2> = c.iter().map(|x| em2(*x)).collect();
        let k = pts.len();
        for i in 0..k {
            let (a, b) = (pts[i], pts[(i + 1) % k]);
            if (a.y > qq.y) != (b.y > qq.y) && qq.x < a.x + (qq.y - a.y) * (b.x - a.x) / (b.y - a.y)
            {
                dentro = !dentro;
            }
        }
    }
    dentro
}

#[test]
fn b6_12_campanha_com_semente_fixa() {
    // Caixas giradas, com um retângulo de 20 a 120 mm num lado, e às vezes divisória, folha solta ou círculo; uma
    // puxada aleatória de uma face do grupo, em passos de 0,2 mm até 0,9 m (medidas que não são múltiplos de 50 mm).
    // Em cada passo, com o sólido antes conhecido: nada de pânico; sólido fechado; o volume muda pelo sinal previsto
    // (o lado do material antes da operação: ar do lado do movimento soma, material do lado do movimento subtrai) e
    // pela área vezes a distância; e, por amostragem de pontos, o resultado é o antigo mais ou menos o prisma. Toda
    // recusa é prevista e não muda o modelo.
    let mut sorte = Sorte(semente(0x2C0B6));
    let mut resultados: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut ok_passos = 0usize;
    let mut com_amostra = 0usize;
    let mut sem_conferencia = 0usize;
    let passos: usize = std::env::var("CAMPANHA_PASSOS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500);
    for passo in 0..passos {
        let (w, d_, h) = (
            0.3 + 0.5 * sorte.unit(),
            0.3 + 0.5 * sorte.unit(),
            0.3 + 0.5 * sorte.unit(),
        );
        let giro = sorte.unit() * std::f64::consts::TAU;
        let (c, s) = (giro.cos(), giro.sin());
        let gira = |q: DVec3| DVec3::new(q.x * c - q.y * s, q.x * s + q.y * c, q.z);
        let base: Vec<DVec3> = rect(0.0, 0.0, w, d_, 0.0).into_iter().map(gira).collect();
        let altura = gira(p(0.0, 0.0, h));
        let mut m = ModeloLivre::novo();
        let polys = csg::prism(&base, altura, None);
        let g = m
            .operar(None, |m| csg::to_group(m, &polys, "c"))
            .expect("a caixa entra");
        // um retângulo de 20 a 120 mm no meio de uma face do grupo: rebaixo ou parede
        let faces_g: Vec<Id> = m
            .modelo()
            .faces
            .iter()
            .filter(|(_, f)| f.group == Some(g))
            .map(|(i, _)| *i)
            .collect();
        let alvo = faces_g[(sorte.prox() % faces_g.len() as u64) as usize];
        let n_alvo = m.modelo().normal(alvo);
        let centro = m.modelo().center(alvo);
        let (u, v) = sketchcraft::geom::basis(n_alvo);
        let meia_a = 0.01 + 0.05 * sorte.unit();
        let meia_b = 0.01 + 0.05 * sorte.unit();
        let canto = |(a, b): (f64, f64)| centro + u * a + v * b;
        let cantos = [
            canto((-meia_a, -meia_b)),
            canto((meia_a, -meia_b)),
            canto((meia_a, meia_b)),
            canto((-meia_a, meia_b)),
        ];
        let _ = desenho::desenhar_retangulo(&mut m, Some(g), cantos, None);
        // a forma extra desta rodada: 0 nada, 1 divisória no meio da caixa, 2 folha solta ao lado, 3 círculo na face
        let forma = sorte.prox() % 4;
        match forma {
            1 => {
                let x = w * 0.5;
                let cs = [
                    gira(p(x, 0.0, 0.0)),
                    gira(p(x, d_, 0.0)),
                    gira(p(x, d_, h)),
                    gira(p(x, 0.0, h)),
                ];
                let _ = desenho::desenhar_retangulo(&mut m, Some(g), cs, None);
            }
            2 => {
                let x = w + 0.3;
                let cs = [
                    gira(p(x, 0.0, 0.0)),
                    gira(p(x + 0.2, 0.0, 0.0)),
                    gira(p(x + 0.2, 0.0, 0.2)),
                    gira(p(x, 0.0, 0.2)),
                ];
                let _ = desenho::desenhar_retangulo(&mut m, Some(g), cs, None);
            }
            3 => {
                let _ =
                    desenho::desenhar_circulo(&mut m, Some(g), centro, n_alvo, u, 0.04, 24, None);
            }
            _ => {}
        }
        // puxada aleatória de uma face do grupo: 0,2 mm, até 0,9 m
        let faces_g: Vec<Id> = m
            .modelo()
            .faces
            .iter()
            .filter(|(_, f)| f.group == Some(g))
            .map(|(i, _)| *i)
            .collect();
        let f = faces_g[(sorte.prox() % faces_g.len() as u64) as usize];
        let passos_mm = (sorte.prox() % 9001) as f64 - 4500.0;
        let dist = passos_mm * 0.0002;
        if dist.abs() < 1e-9 {
            continue;
        }
        let area = area_da_face(&m, f);
        let antes = m.clone();
        let antes_faces = m.modelo().faces.clone();
        // a casca de borda antes (D7): sem casca fechada (parede interna), não se confere volume nem amostra
        let casca_antes = casca_de_borda(&m, Some(g));
        // o sinal previsto: o lado do movimento tem material (corta, sinal -) ou não (soma, sinal +)
        let n_f = m.modelo().normal(f);
        let ponto_na_face = {
            let t = triangulos_da_face_teste(&m, f);
            (t[0] + t[1] + t[2]) / 3.0
        };
        let lado = dist.signum();
        let sinal_previsto = match &casca_antes {
            Some(c) if dentro_da_casca(&m, c, ponto_na_face + n_f * lado * 1e-4) => -1.0,
            _ => 1.0,
        };
        let amostras: Vec<DVec3> = {
            let mo = m.modelo();
            let (lo, hi) = mo.vertices.values().fold(
                (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
                |(lo, hi), v| (lo.min(v.p), hi.max(v.p)),
            );
            let mut pts = Vec::new();
            for _ in 0..150 {
                pts.push(DVec3::new(
                    lo.x + (hi.x - lo.x) * sorte.unit(),
                    lo.y + (hi.y - lo.y) * sorte.unit(),
                    lo.z + (hi.z - lo.z) * sorte.unit(),
                ));
            }
            pts
        };
        let dentro_antes: Vec<bool> = match &casca_antes {
            Some(c) => amostras
                .iter()
                .map(|q| dentro_da_casca(&antes, c, *q))
                .collect(),
            None => Vec::new(),
        };
        // a menos de 10 µm de um limite com encosto, a puxada vai ao limite exato (B3): o volume e a amostra usam o alcance
        let limite = limite_do_puxar(&m, f, dist > 0.0).ok().flatten();
        let dist_feita = dist.signum() * alcance_esperado(limite, dist.abs());
        match puxar(&mut m, f, dist, None) {
            Ok(_) => {
                ok_passos += 1;
                *resultados.entry("ok").or_default() += 1;
                let Some(c_antes) = casca_antes else {
                    sem_conferencia += 1;
                    continue;
                };
                let c_depois = casca_de_borda(&m, Some(g)).unwrap_or_else(|| {
                    panic!(
                        "passo {passo}: casca aberta depois do puxar (forma {forma}, dist {dist})"
                    )
                });
                let dv = volume_da_casca(&m, &c_depois) - volume_da_casca(&antes, &c_antes);
                let esperado = sinal_previsto * area * dist_feita.abs();
                assert!(
                    (dv - esperado).abs() < 1e-9,
                    "passo {passo}: dv {dv} esperado {esperado} (sinal previsto {sinal_previsto}, dist {dist}, forma {forma}, area {area}, folha {})",
                    !c_antes.contains(&f)
                );
                com_amostra += 1;
                for (q, dentro) in amostras.iter().zip(&dentro_antes) {
                    let prisma = no_prisma_da_puxada(antes.modelo(), f, dist_feita, *q);
                    let esperado_dentro = if sinal_previsto > 0.0 {
                        *dentro || prisma
                    } else {
                        *dentro && !prisma
                    };
                    let depois = dentro_da_casca(&m, &c_depois, *q);
                    assert!(
                        depois == esperado_dentro,
                        "passo {passo}: ponto {q:?} dentro antes {dentro}, prisma {prisma}, depois {depois}: atravessou"
                    );
                }
            }
            Err(e) => {
                let tipo = match &e {
                    ErroPuxar::Pequena => "Pequena",
                    ErroPuxar::Limite { .. } => "Limite",
                    ErroPuxar::Sumiria => "Sumiria",
                    ErroPuxar::Enterrada => "Enterrada",
                    ErroPuxar::ParedeInterna => "ParedeInterna",
                    ErroPuxar::Sobreposto => "Sobreposto",
                    ErroPuxar::Inexistente => "Inexistente",
                    ErroPuxar::Medida(_) => "Medida",
                    ErroPuxar::Nucleo(_) => "Nucleo",
                };
                *resultados.entry(tipo).or_default() += 1;
                assert!(
                    m.modelo().faces == antes_faces,
                    "passo {passo}: recusa {tipo} mudou o modelo"
                );
                // Recusa legítima por resto estreito: a parede que nasce sobre um lado da face puxada tem a largura desse
                // lado, e o topo que para a poucos micrômetros de um vértice deixa uma sobra dessa altura (num bico, a
                // largura medida é metade da altura). Abaixo de 10 µm a porta recusa (`FaceEstreita`); com um lado menor
                // que a folga do plano (2 µm), quem recusa é a conferência (`Sobreposto`). Fora disso, é defeito.
                let lado = menor_lado(&antes, f);
                let nivel = vertice_mais_perto_do_topo(&antes, f, dist);
                let prevista = match &e {
                    ErroPuxar::Nucleo(ErroLivre::FaceEstreita { .. }) => {
                        lado < LARGURA_MINIMA_M || nivel < 2.0 * LARGURA_MINIMA_M
                    }
                    ErroPuxar::Nucleo(_) => false,
                    ErroPuxar::Sobreposto => lado < LARGURA_MINIMA_M,
                    _ => true,
                };
                assert!(
                    prevista,
                    "passo {passo}: recusa inesperada {e} (menor lado {lado:e} m; vértice mais perto do topo {nivel:e} m)"
                );
            }
        }
    }
    eprintln!(
        "CAMPANHA ok={ok_passos} conferidas={com_amostra} sem_casca_fechada={sem_conferencia} {resultados:?}"
    );
    assert!(ok_passos > 0);
    // e são raras: medido de 1 a 4 em 20 mil passos
    let estreitas =
        resultados.get("Nucleo").unwrap_or(&0) + resultados.get("Sobreposto").unwrap_or(&0);
    assert!(
        estreitas <= 1 + passos / 1000,
        "{estreitas} recusas por lado estreito em {passos} passos"
    );
}

/// O menor lado do contorno e dos furos de uma face, em metros.
fn menor_lado(m: &ModeloLivre, f: Id) -> f64 {
    let mo = m.modelo();
    mo.faces[&f]
        .loops()
        .flat_map(|l| {
            pairs(l)
                .map(|(a, b)| mo.p(a).distance(mo.p(b)))
                .collect::<Vec<_>>()
        })
        .fold(f64::INFINITY, f64::min)
}

/// A menor distância (acima de 1 nm) entre o nível em que o topo para e um vértice do modelo, em metros.
fn vertice_mais_perto_do_topo(m: &ModeloLivre, f: Id, dist: f64) -> f64 {
    let mo = m.modelo();
    let (n, p0) = (mo.normal(f), mo.p(mo.faces[&f].outer[0]));
    mo.vertices
        .values()
        .map(|v| ((v.p - p0).dot(n) - dist).abs())
        .filter(|x| *x > 1e-9)
        .fold(f64::INFINITY, f64::min)
}

/// Os triângulos de uma face (contorno menos furos), pelo núcleo.
fn triangulos_da_face_teste(m: &ModeloLivre, f: Id) -> [DVec3; 3] {
    let mo = m.modelo();
    let face = &mo.faces[&f];
    let furos: Vec<Vec<DVec3>> = face.holes.iter().map(|h| mo.pts(h)).collect();
    sketchcraft::geom::triangulate(&mo.pts(&face.outer), &furos, mo.normal(f))[0]
}

/// A casca de borda do grupo `g`, conferida de fora de `puxar.rs` (D7). Tira, uma a uma e até não sobrar, as faces que
/// têm aresta de uso 1 entre as que sobram: a folha tem aresta livre e sai, e a aresta que ela dividia com o sólido volta
/// a ter dois usos. O que sobra precisa ter uso par em toda aresta e sentidos que se cancelam; senão não é casca fechada
/// e a função devolve `None` (casca aberta, ou parede interna, que esta conta não separa do volume).
fn casca_de_borda(m: &ModeloLivre, g: Option<Id>) -> Option<Vec<Id>> {
    let mo = m.modelo();
    let mut vivas: BTreeSet<Id> = mo
        .faces
        .iter()
        .filter(|(_, f)| f.group == g)
        .map(|(id, _)| *id)
        .collect();
    loop {
        let mut usos: HashMap<(Id, Id), usize> = HashMap::new();
        for id in &vivas {
            for l in mo.faces[id].loops() {
                for (a, b) in pairs(l) {
                    *usos.entry((a.min(b), a.max(b))).or_default() += 1;
                }
            }
        }
        let sai: Vec<Id> = vivas
            .iter()
            .filter(|id| {
                mo.faces[*id]
                    .loops()
                    .any(|l| pairs(l).any(|(a, b)| usos[&(a.min(b), a.max(b))] == 1))
            })
            .copied()
            .collect();
        if sai.is_empty() {
            break;
        }
        for id in sai {
            vivas.remove(&id);
        }
    }
    let casca: Vec<Id> = vivas.into_iter().collect();
    (uso_par_de(m, &casca) && sentidos_cancelam(m, &casca)).then_some(casca)
}

/// Volume de uma casca de faces (a divergência, com cada face orientada pela própria normal). Só vale para casca fechada.
fn volume_da_casca(m: &ModeloLivre, faces: &[Id]) -> f64 {
    triangulos_de(m, faces)
        .iter()
        .map(|t| t[0].dot(t[1].cross(t[2])) / 6.0)
        .sum()
}

/// Se `q` está dentro da casca: paridade de cruzamentos de um raio em direção fixa com os triângulos das faces dadas.
fn dentro_da_casca(m: &ModeloLivre, casca: &[Id], q: DVec3) -> bool {
    let dir = DVec3::new(0.577_350_3, 0.381_9, 0.723_7).normalize();
    triangulos_de(m, casca)
        .iter()
        .filter(|t| raio_acerta_triangulo(q, dir, **t))
        .count()
        % 2
        == 1
}

// ----- B6.13: tempo (rodar em release: cargo test --release -- --ignored b6_13) -------------------------------------

/// Um modelo com `n` caixas pequenas, cada uma no seu grupo, fora da caixa da prova: o peso do resto do modelo.
fn modelo_com_caixas(n: usize) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    for i in 0..n {
        let x = (i % 40) as f64 * 0.5;
        let y = (i / 40) as f64 * 0.5;
        let polys = csg::prism(&rect(x, y, 0.2, 0.2, 0.0), p(0.0, 0.0, 0.2), None);
        m.operar(None, |m| csg::to_group(m, &polys, "outra"))
            .expect("a caixa entra");
    }
    m
}

/// As caixas de `modelo_com_caixas(n)` e a caixa do topo, todas num grupo só (R4: o tempo "no mesmo grupo" é com tudo
/// num grupo). Devolve o modelo e o grupo.
fn modelo_num_grupo(n: usize) -> (ModeloLivre, Id) {
    let mut polys = Vec::new();
    for i in 0..n {
        let x = (i % 40) as f64 * 0.5;
        let y = (i / 40) as f64 * 0.5;
        polys.extend(csg::prism(
            &rect(x, y, 0.2, 0.2, 0.0),
            p(0.0, 0.0, 0.2),
            None,
        ));
    }
    polys.extend(csg::prism(
        &rect(10.0, 10.0, 0.6, 0.56, 0.0),
        p(0.0, 0.0, 0.72),
        None,
    ));
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| csg::to_group(m, &polys, "tudo"))
        .expect("as caixas entram no mesmo grupo");
    (m, g)
}

#[test]
#[ignore = "tempo: rode com --release"]
fn b6_13_tempo_com_5_e_20_mil_entidades() {
    // D4: 5 mil entidades cabem em 300 ms e 20 mil em 600 ms (release, máquina livre). Mede a primeira e a segunda
    // puxada do círculo de 360 lados, em grupo próprio e no mesmo grupo das caixas (tudo num grupo só, R4).
    // R4 (rodada 3): com as arestas do grupo listadas uma vez por operação e `fundir` olhando só as do prisma, a meta cabe
    // também com tudo num grupo só. Medido (release, 3 rodadas): 5 mil, 93 a 105 e 161 a 190 ms; 20 mil, 423 a 447 e 498
    // a 523 ms (1a e 2a puxada).
    use std::time::Instant;
    for (n, titulo, tetos) in [
        (200_usize, "5 mil", [300_u128; 4]),
        (800, "20 mil", [600; 4]),
    ] {
        let mut m = modelo_com_caixas(n);
        let caixa_g = caixa_em(&mut m, 10.0, 10.0, 0.6, 0.56, 0.72);
        let entidades = m.modelo().vertices.len() + m.modelo().edges.len() + m.modelo().faces.len();
        // 4 lados: a face de cima da caixa, para cima
        let topo = face_em(&m, p(10.3, 10.28, 0.72));
        let t = Instant::now();
        let lim = limite_do_puxar(&m, topo, true);
        let t_lim = t.elapsed();
        let t = Instant::now();
        puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
        let t_p4 = t.elapsed();
        // 360 lados: um círculo de raio 0,1 no piso de outro grupo, puxado 0,05 e de novo 0,05
        let mut m2 = modelo_com_caixas(n);
        desenho::desenhar_circulo(
            &mut m2,
            None,
            p(0.0, 0.0, 0.0),
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 0.0),
            0.1,
            360,
            None,
        )
        .expect("o círculo entra");
        let circ = face_em(&m2, p(0.0, 0.0, 0.0));
        let t = Instant::now();
        puxar(&mut m2, circ, 0.05, None).expect("o círculo puxa");
        let t_p360 = t.elapsed();
        let topo_c = face_em(&m2, p(0.0, 0.0, 0.05));
        let t = Instant::now();
        puxar(&mut m2, topo_c, 0.05, None).expect("o círculo puxa de novo");
        let t_p360b = t.elapsed();
        // o mesmo círculo no grupo das caixas (tudo num grupo só, R4): a primeira e a segunda puxada
        let (mut m3, caixa_m3) = modelo_num_grupo(n);
        desenho::desenhar_circulo(
            &mut m3,
            Some(caixa_m3),
            p(-3.0, -3.0, 0.0),
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 0.0),
            0.1,
            360,
            None,
        )
        .expect("o círculo entra no grupo");
        let circ3 = face_em(&m3, p(-3.0, -3.0, 0.0));
        let t = Instant::now();
        puxar(&mut m3, circ3, 0.05, None).expect("o círculo puxa no grupo");
        let t_mesmo = t.elapsed();
        let topo3 = face_em(&m3, p(-3.0, -3.0, 0.05));
        let t = Instant::now();
        puxar(&mut m3, topo3, 0.05, None).expect("o círculo puxa de novo no grupo");
        let t_mesmo_b = t.elapsed();
        let _ = caixa_g;
        eprintln!(
            "TEMPO {titulo}: entidades {entidades}; limite {t_lim:?} {lim:?}; puxar 4 lados {t_p4:?}; \
             puxar 360 lados {t_p360:?}; 2a puxada 360 {t_p360b:?}; mesmo grupo {t_mesmo:?}; 2a mesmo grupo {t_mesmo_b:?}"
        );
        assert!(t_lim.as_millis() <= 20, "limite {t_lim:?} > 20 ms");
        assert!(t_p4.as_millis() <= 100, "puxar 4 lados {t_p4:?} > 100 ms");
        for ((nome, t), teto_ms) in [
            ("360 lados", t_p360),
            ("2a puxada 360", t_p360b),
            ("mesmo grupo", t_mesmo),
            ("2a mesmo grupo", t_mesmo_b),
        ]
        .into_iter()
        .zip(tetos)
        {
            assert!(t.as_millis() <= teto_ms, "{nome} {t:?} > {teto_ms} ms");
        }
    }
}

// ----- B6.9 (mais): material do topo, folha enterrada, distância a 5 µm do limite; textos das recusas -----------

#[test]
fn b6_9_topo_com_material_proprio_fica_com_ele() {
    // a caixa de cinza com o topo de carvalho: puxado, o topo novo tem o material dele (6 faces)
    let mut m = ModeloLivre::novo();
    m.operar(None, |m| {
        m.materials.insert("Cinza".into(), Default::default());
        m.materials.insert("Carvalho".into(), Default::default());
        Ok(())
    })
    .expect("os materiais entram");
    let polys = csg::prism(
        &rect(0.0, 0.0, 0.6, 0.56, 0.0),
        p(0.0, 0.0, 0.72),
        Some("Cinza".to_string()),
    );
    let g = m
        .operar(None, |m| csg::to_group(m, &polys, "c"))
        .expect("a caixa entra");
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    m.operar(None, |m| {
        m.faces.get_mut(&topo).expect("o topo").material = Some("Carvalho".to_string());
        Ok(())
    })
    .expect("o material muda");
    let r = puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    assert_eq!(contagem(&m), (8, 12, 6));
    let novo = r.face.expect("o topo tem id");
    assert_eq!(
        m.modelo().faces[&novo].material.as_deref(),
        Some("Carvalho")
    );
    assert!(perto(
        volume_do_grupo(&m, g).expect("sólido"),
        0.6 * 0.56 * 0.82
    ));
}

#[test]
fn b4_folha_enterrada_dentro_de_um_volume_e_recusada() {
    // um retângulo solto dentro da caixa (no mesmo grupo): tem material dos dois lados
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.1, 0.1, 0.36),
            p(0.4, 0.1, 0.36),
            p(0.4, 0.4, 0.36),
            p(0.1, 0.4, 0.36),
        ],
        None,
    )
    .expect("o retângulo entra dentro da caixa");
    let dentro = face_em(&m, p(0.25, 0.25, 0.36));
    assert_eq!(puxar(&mut m, dentro, 0.05, None), Err(ErroPuxar::Enterrada));
}

#[test]
fn b6_9_distancia_a_5_micrometros_do_limite_vai_ao_exato() {
    // a parede da esquerda do L (x = 0) puxada para dentro 0,3 - 5 µm: a primeira coisa no caminho é a face paralela
    // do braço (x = 0,3), então a distância vai ao exato (0,3) e o resultado é a caixa 0,3 x 0,3 x 0,4 de 6 faces
    let mut m = ModeloLivre::novo();
    let g = peca_em_l_b6(&mut m);
    let parede = face_em(&m, p(0.0, 0.2, 0.36));
    // a normal mostrada aponta para -x: para dentro (+x) a distância é negativa
    let sinal = if m.modelo().normal(parede).x < 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(&mut m, parede, sinal * (0.3 - 0.000005), None).expect("chega ao braço");
    assert_eq!(contagem(&m), (8, 12, 6));
    assert!(perto(
        volume_do_grupo(&m, g).expect("sólido"),
        0.3 * 0.3 * 0.4
    ));
}

#[test]
fn b4_textos_das_recusas() {
    // a frase de quem usa: o zero diz que os lados se atravessam; o limite em mm é truncado, sem passar do que cabe
    assert_eq!(
        ErroPuxar::Limite { mm: 0.0 }.to_string(),
        "Esta face não pode ir para esse lado: os lados se atravessam."
    );
    assert_eq!(
        ErroPuxar::Limite { mm: 299.0 }.to_string(),
        "Aqui dá para puxar no máximo 299 mm: depois disso a peça se atravessa."
    );
}

// ----- B6 (completar): as provas que faltavam ----------------------------------------------------------------------
// Conta à mão: cada teste diz o valor esperado no comentário; a saída do programa só confirma.

/// Um raio de `p` na direção `d` cruza o triângulo (Möller–Trumbore, dos dois lados, t > 0).
fn raio_cruza(p: DVec3, d: DVec3, t: &[DVec3; 3]) -> bool {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let h = d.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-14 {
        return false;
    }
    let f = 1.0 / a;
    let s = p - t[0];
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = f * d.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    f * e2.dot(q) > 1e-12
}

/// Os triângulos (com furos) das faces dadas.
fn triangulos_de(m: &ModeloLivre, faces: &[Id]) -> Vec<[DVec3; 3]> {
    let mo = m.modelo();
    faces
        .iter()
        .flat_map(|id| {
            let f = &mo.faces[id];
            let furos: Vec<Vec<DVec3>> = f.holes.iter().map(|h| mo.pts(h)).collect();
            sketchcraft::geom::triangulate(&mo.pts(&f.outer), &furos, mo.normal(*id))
        })
        .collect()
}

/// Volume de uma casca, com cada triângulo orientado para fora pela paridade: a casca pode estar do avesso ou com
/// sentidos misturados (as faces não são viradas). Um ponto logo ao lado de cada triângulo, no sentido da normal
/// dele, está fora se o raio para fora cruza um número par de triângulos (todos conta). Faces num plano z = 0 dão zero.
fn volume_pela_paridade(m: &ModeloLivre, faces: &[Id]) -> f64 {
    let tris = triangulos_de(m, faces);
    let dir = DVec3::new(0.4, 0.7, 0.6).normalize();
    let mut v = 0.0;
    for t in &tris {
        let g = (t[1] - t[0]).cross(t[2] - t[0]);
        let c = (t[0] + t[1] + t[2]) / 3.0;
        let p = c + g.normalize_or_zero() * 1e-7;
        let cruz = tris.iter().filter(|u| raio_cruza(p, dir, u)).count();
        let sinal = if cruz % 2 == 1 { -1.0 } else { 1.0 };
        v += sinal * t[0].dot(t[1].cross(t[2])) / 6.0;
    }
    v
}

/// Cada aresta das faces dadas é usada, num sentido, tantas vezes quanto no outro (sentidos que se cancelam).
fn sentidos_cancelam(m: &ModeloLivre, faces: &[Id]) -> bool {
    let mo = m.modelo();
    let mut cont: HashMap<(Id, Id), i64> = HashMap::new();
    for id in faces {
        for l in mo.faces[id].loops() {
            for (a, b) in pairs(l) {
                *cont.entry((a, b)).or_default() += 1;
            }
        }
    }
    cont.iter()
        .all(|((a, b), n)| cont.get(&(*b, *a)).copied().unwrap_or(0) == *n)
}

/// Uso par de toda aresta das faces dadas (sem contar folha: quem chama passa só as de borda).
fn uso_par_de(m: &ModeloLivre, faces: &[Id]) -> bool {
    let mo = m.modelo();
    let mut usos: HashMap<(Id, Id), usize> = HashMap::new();
    for id in faces {
        for l in mo.faces[id].loops() {
            for (a, b) in pairs(l) {
                *usos.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    usos.values().all(|n| n % 2 == 0)
}

/// As faces de um grupo (`None`: o grupo solto).
fn faces_de(m: &ModeloLivre, g: Option<Id>) -> Vec<Id> {
    m.modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group == g)
        .map(|(id, _)| *id)
        .collect()
}

/// Tira a caixa do seu grupo e a deixa no grupo solto (o núcleo desfaz o grupo e as faces sobem para o nível de cima).
fn solto(m: &mut ModeloLivre, g: Id) {
    m.operar(None, |mo| mo.ungroup(g))
        .expect("a caixa fica solta");
}

/// Um tronco de pirâmide de base retangular (w x d em z = 0, centrado em (cx, cy)) até z = h, com o topo (w2 x d2),
/// feito de seis polígonos planos (base, topo e quatro lados) e costurado pelo `to_group`. Com w2/w = d2/d é um tronco
/// de pirâmide de verdade; com w2 > w, é um funil (pirâmide invertida).
fn tronco_de_piramide(
    m: &mut ModeloLivre,
    (cx, cy): (f64, f64),
    (w, d): (f64, f64),
    (w2, d2): (f64, f64),
    h: f64,
) -> Id {
    let cantos = |lw: f64, ld: f64, z: f64| {
        [
            p(cx - lw / 2.0, cy - ld / 2.0, z),
            p(cx + lw / 2.0, cy - ld / 2.0, z),
            p(cx + lw / 2.0, cy + ld / 2.0, z),
            p(cx - lw / 2.0, cy + ld / 2.0, z),
        ]
    };
    let base = cantos(w, d, 0.0);
    let topo = cantos(w2, d2, h);
    let mut faces = vec![base.to_vec(), topo.to_vec()];
    for i in 0..4 {
        let j = (i + 1) % 4;
        faces.push(vec![base[i], base[j], topo[j], topo[i]]);
    }
    let polys: Vec<csg::Poly> = faces
        .into_iter()
        .map(|pts| csg::Poly::new(pts, None).expect("uma face do tronco"))
        .collect();
    m.operar(None, |mo| csg::to_group(mo, &polys, "tronco"))
        .expect("o tronco entra")
}

/// Uma caixa de tampo aberto: o retângulo do topo sai, e fica só a casca de 5 faces.
fn caixa_sem_tampo(m: &mut ModeloLivre, h: f64) -> Id {
    let g = caixa_em(m, 0.0, 0.0, 0.6, 0.56, h);
    let topo = face_em(m, p(0.3, 0.28, h));
    desenho::apagar(m, &[AlvoRef::Face(topo)], None).expect("apaga o tampo");
    g
}

// ----- B6.2: figuras soltas para baixo; face com furo para os dois lados -------------------------------------------

#[test]
fn b6_2_figuras_soltas_para_baixo() {
    // triângulo (área 0,6 x 0,56 / 2 = 0,168 m²) e L (0,6 x 0,2 + 0,2 x 0,2 = 0,16 m²), puxados 0,1 para baixo (contra
    // a normal, que aponta para cima): volume = área x 0,1, e a casca é fechada
    let tri = [p(0.0, 0.0, 0.0), p(0.6, 0.0, 0.0), p(0.0, 0.56, 0.0)];
    let l = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.2, 0.0),
        p(0.2, 0.2, 0.0),
        p(0.2, 0.4, 0.0),
        p(0.0, 0.4, 0.0),
    ];
    for (nome, pts, area, dentro) in [
        ("triangulo", &tri[..], 0.6 * 0.56 / 2.0, p(0.2, 0.15, 0.0)),
        ("l", &l[..], 0.6 * 0.2 + 0.2 * 0.2, p(0.3, 0.1, 0.0)),
    ] {
        let mut m = ModeloLivre::novo();
        poligono_no_piso(&mut m, pts);
        let f = face_em(&m, dentro);
        puxar(&mut m, f, -0.1, None).unwrap_or_else(|e| panic!("{nome}: {e}"));
        let v = volume_por_divergencia(&m, None);
        assert!(perto(v.abs(), area * 0.1), "{nome}: volume {v}");
        assert!(uso_par(&m, None), "{nome}: aresta sem par");
    }
}

#[test]
fn b6_2_circulo_solto_para_baixo() {
    // ½ n r² sen(2π/n) x 0,05 m, com n = 24 e 360 e r de 5 a 30 mm, puxado para baixo
    for lados in [24_usize, 360] {
        for r in [0.005_f64, 0.010, 0.020, 0.030] {
            let mut m = ModeloLivre::novo();
            desenho::desenhar_circulo(
                &mut m,
                None,
                p(0.0, 0.0, 0.0),
                p(0.0, 0.0, 1.0),
                p(1.0, 0.0, 0.0),
                r,
                lados,
                None,
            )
            .expect("o círculo entra");
            let f = face_em(&m, p(0.0, 0.0, 0.0));
            puxar(&mut m, f, -0.05, None).unwrap_or_else(|e| panic!("n {lados} r {r}: {e}"));
            let area =
                0.5 * lados as f64 * r * r * (2.0 * std::f64::consts::PI / lados as f64).sin();
            let v = volume_por_divergencia(&m, None);
            assert!(
                (v.abs() - area * 0.05).abs() < 1e-12,
                "n {lados} r {r}: volume {v}, esperado {}",
                area * 0.05
            );
            assert!(uso_par(&m, None), "n {lados} r {r}: aresta sem par");
        }
    }
}

#[test]
fn b6_2_face_com_furo_puxada_para_os_dois_lados() {
    // o tampo da caixa com um retângulo de 0,2 x 0,16 dentro: o tampo com furo é um anel de 0,336 - 0,032 = 0,304 m².
    // Para cima, o anel soma 0,304 x 0,1 = 0,0304 m³ (V0 = 0,24192). Para baixo, o anel sai: 0,24192 - 0,0304.
    let v0 = 0.6 * 0.56 * 0.72;
    for d in [0.1_f64, -0.1] {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        retangulo_no_topo(&mut m, g);
        let anel = *m
            .modelo()
            .faces
            .iter()
            .find(|(_, f)| f.holes.len() == 1 && f.group == Some(g))
            .map(|(id, _)| id)
            .expect("o tampo com furo");
        puxar(&mut m, anel, d, None).unwrap_or_else(|e| panic!("d {d}: {e}"));
        let v = volume_do_grupo(&m, g).expect("sólido fechado");
        assert!(perto(v, v0 + 0.304 * d), "d {d}: volume {v}");
        assert!(uso_par(&m, Some(g)), "d {d}: aresta sem par");
    }
}

// ----- B6.3: retângulo de 100 mm no fundo, rebaixo de baixo, rasgo no canto, círculo passante ----------------------

#[test]
fn b6_3_retangulo_de_100_mm_no_fundo_some_junto_com_o_furo() {
    // o fundo ganha um quadrado de 100 x 100 mm dentro da projeção do furo (0,2 a 0,4 x 0,2 a 0,36). O furo passante
    // leva o quadrado junto: volume V0 - 0,032 x 0,72 = 0,21888 (o quadrado tinha 0,01 m² e não entra na conta),
    // e V - A + F - contornos = 0 (16 vértices, 24 arestas, 10 faces, 2 contornos de furo)
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.25, 0.22, 0.0),
            p(0.35, 0.22, 0.0),
            p(0.35, 0.32, 0.0),
            p(0.25, 0.32, 0.0),
        ],
        None,
    )
    .expect("o quadrado entra no fundo");
    let r = retangulo_no_topo(&mut m, g);
    let sinal = if m.modelo().normal(r).z > 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(&mut m, r, 0.72 * sinal, None).expect("o furo passa");
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.6 * 0.56 * 0.72 - 0.032 * 0.72), "volume {v}");
    assert_eq!(euler_do_furo(&m), 0, "V-A+F-contornos");
    assert_eq!(faces_de(&m, Some(g)).len(), 10, "o quadrado do fundo sumiu");
    assert!(uso_par(&m, Some(g)));
}

#[test]
fn b6_3_rebaixo_de_baixo_cobre_so_parte_da_projecao_e_o_furo_para_no_teto() {
    // rebaixo de baixo: 0,2 x 0,2 m no piso (x 0,3 a 0,5; y 0,3 a 0,5), 0,3 m para cima: V = 0,24192 - 0,04 x 0,3 = 0,22992.
    // Furo do topo (0,2 a 0,4 x 0,2 a 0,36) para baixo: o teto do rebaixo, a 0,3 m, é a primeira coisa do caminho
    // (paralela, encosta): limite 0,72 - 0,30 = 0,42 m = 420 mm. Puxado 0,42: sai 0,032 x 0,42 = 0,01344:
    // V = 0,22992 - 0,01344 = 0,21648.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.3, 0.3, 0.0),
            p(0.5, 0.3, 0.0),
            p(0.5, 0.5, 0.0),
            p(0.3, 0.5, 0.0),
        ],
        None,
    )
    .expect("o rebaixo entra");
    let rebaixo = face_em(&m, p(0.4, 0.4, 0.0));
    let s = if m.modelo().normal(rebaixo).z > 0.0 {
        1.0
    } else {
        -1.0
    };
    puxar(&mut m, rebaixo, 0.3 * s, None).expect("o rebaixo sobe 0,3");
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(
        perto(v, 0.6 * 0.56 * 0.72 - 0.04 * 0.3),
        "rebaixo: volume {v}"
    );
    let r = retangulo_no_topo(&mut m, g);
    let baixo = if m.modelo().normal(r).z > 0.0 {
        -1.0
    } else {
        1.0
    };
    assert_eq!(
        puxar(&mut m, r, 0.72 * baixo, None),
        Err(ErroPuxar::Limite { mm: 420.0 }),
        "o teto do rebaixo para o furo"
    );
    puxar(&mut m, r, 0.42 * baixo, None).expect("chega exato ao teto");
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.21648), "volume {v}");
    assert!(uso_par(&m, Some(g)));
}

#[test]
fn b6_3_retangulo_no_canto_encostado_na_borda_e_rasgo_passante() {
    // o retângulo 0,2 x 0,16 com um lado sobre a aresta x = 0,6 do topo: o furo corta a parede do lado.
    // V = 0,24192 - 0,032 x 0,72 = 0,21888. Sem contorno interno: V - A + F = 2 (esfera), pela contagem do modelo
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.4, 0.2, 0.72),
            p(0.6, 0.2, 0.72),
            p(0.6, 0.36, 0.72),
            p(0.4, 0.36, 0.72),
        ],
        None,
    )
    .expect("o retângulo entra no canto");
    let r = face_em(&m, p(0.5, 0.28, 0.72));
    let baixo = if m.modelo().normal(r).z > 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(&mut m, r, 0.72 * baixo, None).expect("o rasgo passa");
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.6 * 0.56 * 0.72 - 0.032 * 0.72), "volume {v}");
    let mo = m.modelo();
    assert_eq!(
        mo.vertices.len() as i64 - mo.edges.len() as i64 + mo.faces.len() as i64,
        2,
        "V-A+F = 2"
    );
    assert!(uso_par(&m, Some(g)));
}

#[test]
fn b6_3_circulo_furo_passante() {
    // círculo de 24 lados e raio 0,05 no tampo: área ½ x 24 x 0,05² x sen(15°) = 0,0077646 m²; passante: V0 - A x 0,72;
    // V - A + F - contornos = 0 (V = 8 + 2n, A = 12 + 3n, F = 6 + n, contornos = 2)
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_circulo(
        &mut m,
        Some(g),
        p(0.3, 0.28, 0.72),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.05,
        24,
        None,
    )
    .expect("o círculo entra no tampo");
    let c = *m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.holes.is_empty() && f.outer.len() == 24)
        .map(|(id, _)| id)
        .expect("o disco");
    let baixo = if m.modelo().normal(c).z > 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(&mut m, c, 0.72 * baixo, None).expect("o furo passa");
    let area = 0.5 * 24.0 * 0.05 * 0.05 * (2.0 * std::f64::consts::PI / 24.0).sin();
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.6 * 0.56 * 0.72 - area * 0.72), "volume {v}");
    assert_eq!(euler_do_furo(&m), 0, "V-A+F-contornos");
}

// ----- B6.5: fundo do vão da peça em C ----------------------------------------------------------------------------

#[test]
fn b6_5_fundo_do_vao_ate_a_frente_vira_caixa_e_alem_nao_tem_limite() {
    // U de 0,9 x 0,72 com vão de 0,3 a 0,6 (z de 0,2 a 0,72), 0,4 de profundidade. Área do U = 0,492 m²; V = 0,1968.
    // O fundo do vão (z = 0,2) sobe 0,52 até a frente (z = 0,72): preenche o vão, e vira caixa 0,9 x 0,72 x 0,4:
    // V = 0,9 x 0,72 x 0,4 = 0,2592 (8/12/6). Mais 0,08 (0,6 - 0,52): sem limite, V = 0,1968 + 0,3 x 0,4 x 0,6 = 0,2688.
    let perfil = [
        p(0.0, 0.0, 0.0),
        p(0.9, 0.0, 0.0),
        p(0.9, 0.0, 0.72),
        p(0.6, 0.0, 0.72),
        p(0.6, 0.0, 0.2),
        p(0.3, 0.0, 0.2),
        p(0.3, 0.0, 0.72),
        p(0.0, 0.0, 0.72),
    ];
    let mut m = ModeloLivre::novo();
    let g = perfil_xz(&mut m, &perfil, "C");
    let fundo = face_em(&m, p(0.45, 0.2, 0.2));
    assert!(m.modelo().normal(fundo).z > 0.0, "o fundo olha para cima");
    puxar(&mut m, fundo, 0.52, None).expect("o fundo sobe até a frente");
    assert_eq!(contagem(&m), (8, 12, 6), "vira caixa: {:?}", contagem(&m));
    assert!(perto(volume_do_grupo(&m, g).expect("sólido"), 0.2592));

    let mut m = ModeloLivre::novo();
    let g = perfil_xz(&mut m, &perfil, "C");
    let fundo = face_em(&m, p(0.45, 0.2, 0.2));
    puxar(&mut m, fundo, 0.6, None).expect("além da frente não tem limite");
    assert!(
        perto(volume_do_grupo(&m, g).expect("sólido"), 0.2688),
        "além"
    );
}

// ----- B6.7: anel para baixo ----------------------------------------------------------------------------------------

#[test]
fn b6_7_anel_puxado_para_baixo() {
    // anel 0,6 x 0,56 com miolo 0,2 x 0,16 (solto), puxado 0,1 contra a normal: soma (0,336 - 0,032) x 0,1 = 0,0304.
    // O miolo continua no piso.
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.6, 0.0, 0.0),
            p(0.6, 0.56, 0.0),
            p(0.0, 0.56, 0.0),
        ],
        None,
    )
    .expect("o externo entra");
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.2, 0.2, 0.0),
            p(0.4, 0.2, 0.0),
            p(0.4, 0.36, 0.0),
            p(0.2, 0.36, 0.0),
        ],
        None,
    )
    .expect("o miolo entra");
    let anel = *m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.holes.len() == 1)
        .map(|(id, _)| id)
        .expect("o anel");
    let miolo = *m
        .modelo()
        .faces
        .iter()
        .find(|(id, f)| **id != anel && f.holes.is_empty() && f.outer.len() == 4)
        .map(|(id, _)| id)
        .expect("o miolo");
    let baixo = if m.modelo().normal(anel).z > 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(&mut m, anel, 0.1 * baixo, None).expect("o anel desce");
    let borda: Vec<Id> = faces_de(&m, None)
        .into_iter()
        .filter(|id| *id != miolo)
        .collect();
    let v = volume_pela_paridade(&m, &borda).abs();
    assert!(perto(v, 0.0304), "anel para baixo: volume {v}");
    assert!(uso_par_de(&m, &borda), "aresta sem par");
    assert!(m.modelo().faces.contains_key(&miolo), "o miolo ficou");
}

// ----- B6.8: pirâmide truncada (para fora, para dentro, lateral), funil e parede no meio da face -----------------

#[test]
fn b6_8_piramide_truncada_para_fora_e_para_dentro() {
    // tronco 0,6 x 0,56 na base, 0,3 x 0,28 no topo, 0,4 de altura: V = H/3 (A1 + sqrt(A1 A2) + A2)
    // = 0,4/3 x (0,336 + 0,168 + 0,084) = 0,0784. Topo (0,084 m²) para cima 0,1: V + 0,0084 = 0,0868.
    // Topo para baixo 0,1: a caixa do topo sai por dentro: V - 0,0084 = 0,0700.
    for (d, esperado) in [(0.1_f64, 0.0868_f64), (-0.1, 0.0700)] {
        let mut m = ModeloLivre::novo();
        let g = tronco_de_piramide(&mut m, (0.3, 0.28), (0.6, 0.56), (0.3, 0.28), 0.4);
        assert!(
            perto(volume_do_grupo(&m, g).expect("sólido"), 0.0784),
            "tronco"
        );
        let topo = face_em(&m, p(0.3, 0.28, 0.4));
        puxar(&mut m, topo, d, None).unwrap_or_else(|e| panic!("d {d}: {e}"));
        let v = volume_do_grupo(&m, g).expect("sólido fechado");
        assert!(perto(v, esperado), "d {d}: volume {v}");
        assert!(uso_par(&m, Some(g)), "d {d}: aresta sem par");
    }
}

#[test]
fn b6_8_lateral_inclinada_para_fora_e_para_dentro() {
    // lateral do tronco: trapézio de bases 0,56 (em z = 0) e 0,28 (em z = 0,4), altura inclinada
    // sqrt(0,15² + 0,4²) = 0,4272: A = ½ (0,56 + 0,28) x 0,4272 = 0,179424 m². Para fora 0,01: V = 0,0784 + 0,00179424.
    // Para dentro 0,01 a regra B3 dá limite 0: a base (no lado do movimento) encosta na aresta de baixo da lateral, que
    // está na altura 0. Esta prova afirma o que a regra manda; a questão de a lateral poder entrar cortando a base
    // fica para o revisor (ver o relatório).
    let area = 0.5 * (0.56 + 0.28) * (0.15_f64 * 0.15 + 0.4 * 0.4).sqrt();
    let mut m = ModeloLivre::novo();
    let g = tronco_de_piramide(&mut m, (0.3, 0.28), (0.6, 0.56), (0.3, 0.28), 0.4);
    let lateral = face_em(&m, p(0.075, 0.28, 0.2));
    // a normal mostrada da lateral esquerda aponta para fora (-x): para fora é d > 0 nesse caso
    let fora = if m.modelo().normal(lateral).x < 0.0 {
        1.0
    } else {
        -1.0
    };
    let antes = para_geometria(&m).expect("geometria");
    assert_eq!(
        puxar(&mut m, lateral, -0.01 * fora, None),
        Err(ErroPuxar::Limite { mm: 0.0 }),
        "para dentro: a base encosta na aresta"
    );
    assert!(
        para_geometria(&m).expect("geometria") == antes,
        "a recusa não mudou nada"
    );
    puxar(&mut m, lateral, 0.01 * fora, None).expect("para fora cabe");
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.0784 + area * 0.01), "para fora: volume {v}");
    assert!(uso_par(&m, Some(g)), "aresta sem par");
}

#[test]
fn b6_8_funil_puxar_o_topo_largo_para_dentro_tem_limite_zero() {
    // pirâmide invertida (funil): base 0,3 x 0,28, topo 0,6 x 0,56, 0,4 de altura. O topo largo é a borda de partida das
    // laterais, que se estreitam para baixo: a primeira coisa no caminho é a própria aresta do topo, a altura 0.
    let mut m = ModeloLivre::novo();
    let g = tronco_de_piramide(&mut m, (0.3, 0.28), (0.3, 0.28), (0.6, 0.56), 0.4);
    assert!(
        perto(volume_do_grupo(&m, g).expect("sólido"), 0.0784),
        "funil"
    );
    let topo = face_em(&m, p(0.3, 0.28, 0.4));
    let s = if m.modelo().normal(topo).z > 0.0 {
        1.0
    } else {
        -1.0
    };
    assert_eq!(
        limite_do_puxar(&m, topo, s < 0.0).map(|l| l.map(|l| (l.distancia, l.encosta))),
        Ok(Some((0.0, false)))
    );
    let antes = para_geometria(&m).expect("geometria");
    assert_eq!(
        puxar(&mut m, topo, -0.05 * s, None),
        Err(ErroPuxar::Limite { mm: 0.0 })
    );
    assert!(
        para_geometria(&m).expect("geometria") == antes,
        "o funil ficou como estava"
    );
}

#[test]
fn b6_8_parede_que_nasce_no_meio_da_face_tem_limite_zero() {
    // parede vertical de 0,2 x 0,2 m, com a aresta de baixo sobre o tampo (y = 0,2, z = 0,72), no meio da face:
    // ao subir o tampo, a parede começa na altura 0: limite 0.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.2, 0.2, 0.72),
            p(0.4, 0.2, 0.72),
            p(0.4, 0.2, 0.92),
            p(0.2, 0.2, 0.92),
        ],
        None,
    )
    .expect("a parede entra");
    let topo = face_em(&m, p(0.5, 0.45, 0.72));
    let s = if m.modelo().normal(topo).z > 0.0 {
        1.0
    } else {
        -1.0
    };
    assert_eq!(
        limite_do_puxar(&m, topo, s > 0.0).map(|l| l.map(|l| (l.distancia, l.encosta))),
        Ok(Some((0.0, false)))
    );
    assert_eq!(
        puxar(&mut m, topo, 0.1 * s, None),
        Err(ErroPuxar::Limite { mm: 0.0 })
    );
    assert_eq!(faces_de(&m, Some(g)).len(), 7, "a parede ficou");
}

// ----- B6.9: os casos de borda que faltavam --------------------------------------------------------------------------

/// Inverte o sentido das faces dadas (contorno e furos), como se o desenho tivesse sido feito ao contrário.
fn inverter(m: &mut ModeloLivre, ids: &[Id]) {
    let ids = ids.to_vec();
    m.operar(None, |mo| {
        for id in &ids {
            let f = mo.faces.get_mut(id).expect("a face existe");
            f.outer.reverse();
            for h in f.holes.iter_mut() {
                h.reverse();
            }
        }
        Ok(())
    })
    .expect("as faces viram");
}

#[test]
fn b6_9_face_com_sentido_trocado() {
    // o tampo com o sentido trocado: a normal mostrada aponta para baixo, então +0,1 vai para dentro (subtrai):
    // V = 0,24192 - 0,336 x 0,1 = 0,20832. Sem virar as antigas, o volume sai pela paridade.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    inverter(&mut m, &[topo]);
    assert!(
        m.modelo().normal(topo).z < 0.0,
        "a normal agora aponta para baixo"
    );
    puxar(&mut m, topo, 0.1, None).expect("o tampo desce");
    let v = volume_pela_paridade(&m, &faces_de(&m, Some(g)));
    assert!(perto(v, 0.20832), "volume {v}");
    assert!(uso_par_de(&m, &faces_de(&m, Some(g))), "aresta sem par");
}

#[test]
fn b6_9_casca_toda_do_avesso() {
    // a caixa inteira do avesso: o tampo, com a normal mostrada para dentro, +0,1 desce: V = 0,20832
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let todas = faces_de(&m, Some(g));
    inverter(&mut m, &todas);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("o tampo desce");
    let v = volume_pela_paridade(&m, &faces_de(&m, Some(g)));
    assert!(perto(v, 0.20832), "volume {v}");
    assert!(uso_par_de(&m, &faces_de(&m, Some(g))), "aresta sem par");
}

#[test]
fn b6_9_parede_interna_do_anel_de_7_empurrada_20_mm() {
    // anel 0,6 x 0,56 com miolo 0,2 x 0,16, puxado 0,1 para cima: V = 0,0304. A parede interna (o lado x = 0,2,
    // 0,16 x 0,1 = 0,016 m²) empurrada 0,02 para o miolo soma 0,016 x 0,02 = 0,00032: V = 0,03072. Empurrada 0,02
    // para o material do anel subtrai: V = 0,03008. Nenhuma das duas recusa com ParedeInterna.
    for (sentido, esperado) in [(1.0_f64, 0.03072_f64), (-1.0, 0.03008)] {
        let mut m = ModeloLivre::novo();
        desenho::desenhar_retangulo(
            &mut m,
            None,
            [
                p(0.0, 0.0, 0.0),
                p(0.6, 0.0, 0.0),
                p(0.6, 0.56, 0.0),
                p(0.0, 0.56, 0.0),
            ],
            None,
        )
        .expect("o externo entra");
        desenho::desenhar_retangulo(
            &mut m,
            None,
            [
                p(0.2, 0.2, 0.0),
                p(0.4, 0.2, 0.0),
                p(0.4, 0.36, 0.0),
                p(0.2, 0.36, 0.0),
            ],
            None,
        )
        .expect("o miolo entra");
        let anel = *m
            .modelo()
            .faces
            .iter()
            .find(|(_, f)| f.holes.len() == 1)
            .map(|(id, _)| id)
            .expect("o anel");
        puxar(&mut m, anel, 0.1, None).expect("o anel sobe");
        let parede = face_em(&m, p(0.2, 0.28, 0.05));
        let para_miolo = if m.modelo().normal(parede).x > 0.0 {
            1.0
        } else {
            -1.0
        };
        puxar(&mut m, parede, 0.02 * para_miolo * sentido, None)
            .unwrap_or_else(|e| panic!("sentido {sentido}: {e}"));
        // o miolo é folha: no piso, dentro do vão, sem furo, com a normal para cima (o pedaço de base do prisma, que é
        // borda, tem a normal para baixo). Sobra o pedaço que o prisma não cobriu (sentido +), ou o miolo inteiro (sentido -)
        let todas = faces_de(&m, None);
        let miolo = |id: &Id| {
            let mo = m.modelo();
            let f = &mo.faces[id];
            f.holes.is_empty()
                && mo.normal(*id).z > 0.5
                && f.outer.iter().all(|v| {
                    let q = mo.p(*v);
                    q.z.abs() < 1e-9
                        && q.x >= 0.2 - 1e-9
                        && q.x <= 0.4 + 1e-9
                        && q.y >= 0.2 - 1e-9
                        && q.y <= 0.36 + 1e-9
                })
        };
        let borda: Vec<Id> = todas.iter().copied().filter(|id| !miolo(id)).collect();
        assert_eq!(todas.len() - borda.len(), 1, "o miolo é uma folha só");
        let v = volume_pela_paridade(&m, &borda);
        assert!(perto(v, esperado), "sentido {sentido}: volume {v}");
        assert!(uso_par_de(&m, &borda), "sentido {sentido}: aresta sem par");
    }
}

#[test]
fn b6_9_caixa_ao_lado_de_outra_com_parede_interna_no_grupo_solto() {
    // duas caixas soltas (grupo solto), separadas; a da direita tem uma parede interna em x = 1,3 que divide o volume.
    // Puxar a de esquerda (tampo +0,1) funciona: V = 0,24192 + 0,0336 = 0,27552, e a da direita fica como estava.
    let mut m = ModeloLivre::novo();
    let a = caixa_em(&mut m, -1.0, 0.0, 0.6, 0.56, 0.72);
    solto(&mut m, a);
    let b = caixa_em(&mut m, 1.0, 0.0, 0.6, 0.56, 0.72);
    solto(&mut m, b);
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(1.3, 0.0, 0.0),
            p(1.3, 0.56, 0.0),
            p(1.3, 0.56, 0.72),
            p(1.3, 0.0, 0.72),
        ],
        None,
    )
    .expect("a parede interna entra");
    let direita_antes: BTreeMap<Id, Vec<DVec3>> = m
        .modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.outer.iter().all(|v| m.modelo().p(*v).x > 0.9))
        .map(|(id, f)| (*id, f.outer.iter().map(|v| m.modelo().p(*v)).collect()))
        .collect();
    let topo = face_em(&m, p(-0.7, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("a caixa da esquerda sobe");
    let esquerda: Vec<Id> = faces_de(&m, None)
        .into_iter()
        .filter(|id| {
            m.modelo().faces[id]
                .outer
                .iter()
                .all(|v| m.modelo().p(*v).x < -0.3)
        })
        .collect();
    let v = volume_pela_paridade(&m, &esquerda);
    assert!(perto(v, 0.27552), "esquerda: volume {v}");
    assert!(uso_par_de(&m, &esquerda), "esquerda: aresta sem par");
    let direita_depois: BTreeMap<Id, Vec<DVec3>> = m
        .modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.outer.iter().all(|v| m.modelo().p(*v).x > 0.9))
        .map(|(id, f)| (*id, f.outer.iter().map(|v| m.modelo().p(*v)).collect()))
        .collect();
    assert!(direita_antes == direita_depois, "a caixa da direita mudou");
}

#[test]
fn b6_9_tampa_sobre_a_boca_de_um_rebaixo_e_parede_interna() {
    // lacuna aceita do briefing: uma tampa sobre a boca do rebaixo tem três usos na aresta da boca (tampo, parede do
    // rebaixo e tampa), e o puxar recusa com ParedeInterna
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let r = retangulo_no_topo(&mut m, g);
    let baixo = if m.modelo().normal(r).z > 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(&mut m, r, 0.1 * baixo, None).expect("o rebaixo entra");
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.2, 0.2, 0.72),
            p(0.4, 0.2, 0.72),
            p(0.4, 0.36, 0.72),
            p(0.2, 0.36, 0.72),
        ],
        None,
    )
    .expect("a tampa entra sobre a boca");
    let tampa = face_em(&m, p(0.3, 0.28, 0.72));
    assert!(matches!(
        puxar(&mut m, tampa, 0.1, None),
        Err(ErroPuxar::ParedeInterna)
    ));
}

#[test]
fn b6_9_dois_quadrantes_opostos_do_tampo() {
    // o tampo cortado em quatro por x = 0,3 e y = 0,28. Puxar o quadrante NE e o SW (opostos, só se tocam num ponto)
    // 0,1 para cima: V = 0,24192 + 2 x 0,3 x 0,28 x 0,1 = 0,25872. Para baixo: 0,24192 - 0,0168 = 0,22512.
    for (d, esperado) in [(0.1_f64, 0.25872_f64), (-0.1, 0.22512)] {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        desenho::desenhar_linha(&mut m, Some(g), p(0.3, 0.0, 0.72), p(0.3, 0.56, 0.72), None)
            .expect("a linha x = 0,3");
        desenho::desenhar_linha(
            &mut m,
            Some(g),
            p(0.0, 0.28, 0.72),
            p(0.6, 0.28, 0.72),
            None,
        )
        .expect("a linha y = 0,28");
        let ne = face_em(&m, p(0.45, 0.42, 0.72));
        let sw = face_em(&m, p(0.15, 0.14, 0.72));
        let s = if m.modelo().normal(ne).z > 0.0 {
            1.0
        } else {
            -1.0
        };
        puxar(&mut m, ne, d * s, None).unwrap_or_else(|e| panic!("NE d {d}: {e}"));
        puxar(&mut m, sw, d * s, None).unwrap_or_else(|e| panic!("SW d {d}: {e}"));
        let todas = faces_de(&m, Some(g));
        let v = volume_pela_paridade(&m, &todas);
        assert!(perto(v, esperado), "d {d}: volume {v}");
        assert!(uso_par_de(&m, &todas), "d {d}: aresta sem par");
        assert!(
            sentidos_cancelam(&m, &todas),
            "d {d}: sentidos não cancelam"
        );
    }
}

#[test]
fn b6_9_rebaixo_centrado_e_depois_puxar_a_borda_do_tampo() {
    // rebaixo centrado 0,2 x 0,16 para baixo 0,1: V = 0,24192 - 0,0032 = 0,23872. Depois, a borda do tampo (o anel,
    // 0,304 m²) desce 0,05: V = 0,23872 - 0,0152 = 0,22352.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let r = retangulo_no_topo(&mut m, g);
    let baixo = if m.modelo().normal(r).z > 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(&mut m, r, 0.1 * baixo, None).expect("o rebaixo entra");
    assert!(
        perto(volume_do_grupo(&m, g).expect("sólido"), 0.23872),
        "rebaixo"
    );
    let borda = *m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.holes.len() == 1 && f.group == Some(g))
        .map(|(id, _)| id)
        .expect("a borda do tampo");
    let baixo_borda = if m.modelo().normal(borda).z > 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(&mut m, borda, 0.05 * baixo_borda, None).expect("a borda desce");
    assert!(
        perto(volume_do_grupo(&m, g).expect("sólido"), 0.22352),
        "borda"
    );
    assert!(uso_par(&m, Some(g)), "aresta sem par");
}

#[test]
fn b6_9_anel_no_tampo_para_cima_e_para_baixo() {
    // o tampo com um miolo (retângulo 0,2 x 0,16 no tampo). O anel sobe 0,1 (V + 0,0304) ou desce 0,1 (V - 0,0304);
    // o miolo fica: para cima, no fundo do poço; para baixo, no topo do pilar. Ele não some nem vira parede.
    for (d, esperado) in [(0.1_f64, 0.24192 + 0.0304), (-0.1, 0.24192 - 0.0304)] {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        let miolo = retangulo_no_topo(&mut m, g);
        let anel = *m
            .modelo()
            .faces
            .iter()
            .find(|(_, f)| f.holes.len() == 1 && f.group == Some(g))
            .map(|(id, _)| id)
            .expect("o anel");
        puxar(&mut m, anel, d, None).unwrap_or_else(|e| panic!("d {d}: {e}"));
        let v = volume_do_grupo(&m, g).expect("sólido fechado");
        assert!(perto(v, esperado), "d {d}: volume {v}");
        assert!(
            m.modelo().faces.contains_key(&miolo),
            "d {d}: o miolo ficou"
        );
        assert!(uso_par(&m, Some(g)), "d {d}: aresta sem par");
    }
}

#[test]
fn b6_9_caixa_com_folha_pendurada() {
    // uma folha de 0,3 x 0,56 pendurada na aresta do tampo com a lateral direita (a folha sai para fora, e desce
    // 0,2 até x = 0,9). Ela é folha (sem borda). Puxada para o lado da caixa, encosta na aresta do tampo: limite 0.
    // Puxada para fora 0,1: soma a área da folha, sqrt(0,3² + 0,2²) x 0,56 x 0,1: V = 0,24192 + sqrt(0,13) x 0,056.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.6, 0.0, 0.72),
            p(0.9, 0.0, 0.52),
            p(0.9, 0.56, 0.52),
            p(0.6, 0.56, 0.72),
        ],
        None,
    )
    .expect("a folha pendura");
    let folha = face_em(&m, p(0.75, 0.28, 0.62));
    let n = m.modelo().normal(folha);
    let para_caixa = if (p(0.3, 0.28, 0.36) - p(0.75, 0.28, 0.62)).dot(n) > 0.0 {
        1.0
    } else {
        -1.0
    };
    assert_eq!(
        puxar(&mut m, folha, 0.1 * para_caixa, None),
        Err(ErroPuxar::Limite { mm: 0.0 }),
        "para a caixa, a folha encosta na aresta"
    );
    puxar(&mut m, folha, -0.1 * para_caixa, None).expect("para fora, a folha sai");
    let v = volume_pela_paridade(&m, &faces_de(&m, Some(g)));
    assert!(
        perto(v.abs(), 0.24192 + 0.13_f64.sqrt() * 0.056),
        "volume {v}"
    );
}

#[test]
fn b6_9_folha_em_pe_encostada_na_lateral_do_retangulo_puxado_nos_dois_sentidos() {
    // retângulo solto de 0,3 x 0,3 e uma folha em pé (x = 0,3, z de 0 a 0,5) encostada na aresta dele. Puxado 0,2 para
    // cima: V = 0,09 x 0,2 = 0,018; a parte da folha que está na lateral do prisma (z de 0 a 0,2) vira lateral, e o
    // resto da folha (z de 0,2 a 0,5) fica como folha. Para baixo: V = 0,018, a folha inteira fica.
    for (d, nome) in [(0.2_f64, "cima"), (-0.2, "baixo")] {
        let mut m = ModeloLivre::novo();
        desenho::desenhar_retangulo(
            &mut m,
            None,
            [
                p(0.0, 0.0, 0.0),
                p(0.3, 0.0, 0.0),
                p(0.3, 0.3, 0.0),
                p(0.0, 0.3, 0.0),
            ],
            None,
        )
        .expect("o retângulo entra");
        desenho::desenhar_retangulo(
            &mut m,
            None,
            [
                p(0.3, 0.0, 0.0),
                p(0.3, 0.3, 0.0),
                p(0.3, 0.3, 0.5),
                p(0.3, 0.0, 0.5),
            ],
            None,
        )
        .expect("a folha em pé entra");
        let retangulo = face_em(&m, p(0.15, 0.15, 0.0));
        let s = if m.modelo().normal(retangulo).z > 0.0 {
            1.0
        } else {
            -1.0
        };
        puxar(&mut m, retangulo, d * s, None).unwrap_or_else(|e| panic!("{nome}: {e}"));
        let teto = if d > 0.0 { 0.2 } else { 0.0 };
        let borda: Vec<Id> = faces_de(&m, None)
            .into_iter()
            .filter(|id| {
                let o = &m.modelo().faces[id].outer;
                !(o.iter().all(|v| (m.modelo().p(*v).x - 0.3).abs() < 1e-9)
                    && o.iter().any(|v| m.modelo().p(*v).z > teto + 1e-9))
            })
            .collect();
        let v = volume_pela_paridade(&m, &borda).abs();
        assert!(perto(v, 0.018), "{nome}: volume {v}");
        assert!(uso_par_de(&m, &borda), "{nome}: aresta sem par");
    }
}

#[test]
fn b6_9_folha_paralela_no_caminho() {
    // retângulo 0,3 x 0,3 no piso, e uma folha em pé paralela ao caminho (plano x = 0,15), flutuando de z = 0,5 a 1,0.
    // O caminho do retângulo é vertical e cruza essa folha: o limite é a altura dela (0,5) menos 0,05 mm.
    // Puxado 0,4: livre, V = 0,09 x 0,4 = 0,036. Puxado 0,6: recusa com a altura do limite em mm (499,95).
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.3, 0.0, 0.0),
            p(0.3, 0.3, 0.0),
            p(0.0, 0.3, 0.0),
        ],
        None,
    )
    .expect("o retângulo entra");
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.15, 0.0, 0.5),
            p(0.15, 0.3, 0.5),
            p(0.15, 0.3, 1.0),
            p(0.15, 0.0, 1.0),
        ],
        None,
    )
    .expect("a folha entra");
    let retangulo = face_em(&m, p(0.15, 0.15, 0.0));
    let s = if m.modelo().normal(retangulo).z > 0.0 {
        1.0
    } else {
        -1.0
    };
    let mut ok = m.clone();
    puxar(&mut ok, retangulo, 0.4 * s, None).expect("0,4 passa à frente da folha");
    let v = volume_pela_paridade(
        &ok,
        &faces_de(&ok, None)
            .into_iter()
            .filter(|id| {
                let o = &ok.modelo().faces[id].outer;
                !o.iter().all(|v| (ok.modelo().p(*v).x - 0.15).abs() < 1e-9)
            })
            .collect::<Vec<_>>(),
    );
    assert!(perto(v.abs(), 0.036), "0,4: volume {v}");
    match puxar(&mut m, retangulo, 0.6 * s, None) {
        Err(ErroPuxar::Limite { mm }) => assert!((mm - 499.95).abs() < 1e-6, "mm {mm}"),
        outro => panic!("esperava Limite, veio {outro:?}"),
    }
}

#[test]
fn b6_9_caixa_sem_tampo_com_50_e_com_720_mm_puxar_parede_da_espessura() {
    // caixa sem tampo (só casca aberta, de folhas): puxar a parede da frente 0,02 para fora dá espessura a ela. O
    // prisma novo (base na parede, 0,6 x h de área, 0,02 de profundidade) soma 0,6 x h x 0,02: com h = 50 mm,
    // 0,0006; com h = 720 mm, 0,00864. A casca do prisma é fechada.
    for h in [0.05_f64, 0.72] {
        let mut m = ModeloLivre::novo();
        let g = caixa_sem_tampo(&mut m, h);
        let parede = face_em(&m, p(0.3, 0.0, h / 2.0));
        let fora = if m.modelo().normal(parede).y < 0.0 {
            1.0
        } else {
            -1.0
        };
        puxar(&mut m, parede, 0.02 * fora, None).unwrap_or_else(|e| panic!("h {h}: {e}"));
        let prisma: Vec<Id> = faces_de(&m, Some(g))
            .into_iter()
            .filter(|id| {
                m.modelo().faces[id]
                    .outer
                    .iter()
                    .all(|v| m.modelo().p(*v).y <= 1e-9 && m.modelo().p(*v).y >= -0.02 - 1e-9)
            })
            .collect();
        let v = volume_pela_paridade(&m, &prisma).abs();
        assert!(perto(v, 0.6 * h * 0.02), "h {h}: volume {v}");
        assert!(uso_par_de(&m, &prisma), "h {h}: aresta sem par");
    }
}

#[test]
fn b6_9_sumiria_com_duas_caixas_no_grupo_solto() {
    // duas caixas soltas: o tampo da primeira desce até o fundo dela. Não sobra peça de borda: Sumiria, e nada muda
    let mut m = ModeloLivre::novo();
    let a = caixa_em(&mut m, -1.0, 0.0, 0.6, 0.56, 0.72);
    solto(&mut m, a);
    let b = caixa_em(&mut m, 1.0, 0.0, 0.6, 0.56, 0.72);
    solto(&mut m, b);
    let topo = face_em(&m, p(-0.7, 0.28, 0.72));
    let antes = para_geometria(&m).expect("geometria");
    assert_eq!(puxar(&mut m, topo, -0.72, None), Err(ErroPuxar::Sumiria));
    assert!(
        para_geometria(&m).expect("geometria") == antes,
        "o modelo mudou"
    );
}

// ----- B6.11 (completar): ida e volta, incremental, modelo intacto em todo erro, grupo bloqueado -------------------

#[test]
fn b6_11_ida_e_volta_pela_geometria_e_incremental_igual_a_completa() {
    // antes de puxar, a geometria; depois, a completa e a incremental (reaproveitando o texto de antes). Devem ser
    // iguais. Volta por `de_geometria`: sem reparo, e a geometria de volta é a mesma.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let antes = m.clone();
    let geo_antes = para_geometria(&antes).expect("geometria de antes");
    puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    let completa = para_geometria(&m).expect("geometria completa");
    let incremental = para_geometria_a_partir(&antes, &geo_antes, &m).expect("incremental");
    assert!(incremental == completa, "a incremental difere da completa");
    let (volta, reparos) = de_geometria(&completa).expect("volta do arquivo");
    assert!(reparos.is_empty(), "reparos na volta: {reparos:?}");
    assert!(
        para_geometria(&volta).expect("de novo") == completa,
        "a volta muda a geometria"
    );
    assert!(perto(
        volume_do_grupo(&volta, g).expect("sólido"),
        0.6 * 0.56 * 0.82
    ));
}

#[test]
fn b6_11_modelo_intacto_em_todo_erro_do_puxar() {
    // cada recusa do B4 (Pequena, Limite, Sumiria, Enterrada, ParedeInterna, Inexistente, Medida) e a do grupo
    // bloqueado deixam a geometria exatamente como estava
    let mut casos: Vec<(&str, ModeloLivre, Id, f64)> = Vec::new();
    {
        let mut m = ModeloLivre::novo();
        caixa(&mut m);
        let topo = face_em(&m, p(0.3, 0.28, 0.72));
        casos.push(("pequena", m.clone(), topo, 0.00004));
        casos.push(("limite", m.clone(), topo, -0.8));
        casos.push(("medida", m.clone(), topo, f64::NAN));
        casos.push(("inexistente", m.clone(), 999_999, 0.1));
        let mut s = ModeloLivre::novo();
        caixa_em(&mut s, 0.0, 0.0, 0.6, 0.56, 0.72);
        let t = face_em(&s, p(0.3, 0.28, 0.72));
        casos.push(("sumiria", s, t, -0.72));
    }
    {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        desenho::desenhar_retangulo(
            &mut m,
            Some(g),
            [
                p(0.1, 0.1, 0.36),
                p(0.4, 0.1, 0.36),
                p(0.4, 0.4, 0.36),
                p(0.1, 0.4, 0.36),
            ],
            None,
        )
        .expect("a folha entra dentro da caixa");
        let dentro = face_em(&m, p(0.25, 0.25, 0.36));
        casos.push(("enterrada", m.clone(), dentro, 0.05));
    }
    {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        desenho::desenhar_retangulo(
            &mut m,
            Some(g),
            [
                p(0.3, 0.0, 0.0),
                p(0.3, 0.56, 0.0),
                p(0.3, 0.56, 0.72),
                p(0.3, 0.0, 0.72),
            ],
            None,
        )
        .expect("a parede entra");
        let topo = face_em(&m, p(0.3, 0.28, 0.72));
        casos.push(("parede interna", m.clone(), topo, 0.1));
    }
    {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        let topo = face_em(&m, p(0.3, 0.28, 0.72));
        m.operar(None, |mo| {
            if let Some(grupo) = mo.groups.get_mut(&g) {
                grupo.locked = true;
            }
            Ok(())
        })
        .expect("bloqueia");
        casos.push(("grupo bloqueado", m.clone(), topo, 0.1));
    }
    for (nome, mut m, f, d) in casos {
        let antes = para_geometria(&m).expect("geometria");
        let r = puxar(&mut m, f, d, None);
        assert!(r.is_err(), "{nome}: deveria recusar, veio {r:?}");
        assert!(
            para_geometria(&m).expect("geometria") == antes,
            "{nome}: o modelo mudou"
        );
    }
}

#[test]
fn b4_grupo_bloqueado_tem_a_mesma_frase_do_desenho() {
    // o grupo bloqueado: o puxar e o apagar dizem a mesma frase
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    m.operar(None, |mo| {
        if let Some(grupo) = mo.groups.get_mut(&g) {
            grupo.locked = true;
        }
        Ok(())
    })
    .expect("bloqueia");
    let do_puxar = puxar(&mut m, topo, 0.1, None).unwrap_err().to_string();
    let do_desenho = desenho::apagar(&mut m, &[AlvoRef::Face(topo)], None)
        .unwrap_err()
        .to_string();
    assert_eq!(
        do_puxar,
        "o grupo está bloqueado; o modelo continua como estava"
    );
    assert_eq!(do_puxar, do_desenho);
}

// ----- B6.12 (completar): campanha com linhas soltas, folhas em pé, piso e caixa girada em ângulo qualquer --------

/// Uma rotação em ângulo qualquer: um giro em z e uma inclinação em x (semente fixa).
fn gira_qualquer(sorte: &mut Sorte) -> glam::DMat3 {
    let a = sorte.unit() * std::f64::consts::TAU;
    let b = sorte.unit() * std::f64::consts::TAU;
    glam::DMat3::from_rotation_z(a) * glam::DMat3::from_rotation_x(b)
}

/// A distância que o motor de fato puxa: com `encosta`, pedida a menos de 1e-5 m do limite vira o limite exato
/// (briefing B3: "Com `encosta`, distância pedida a menos de 1e-5 m do limite vira o limite exato").
fn alcance_esperado(l: Option<Limite>, pedida: f64) -> f64 {
    match l {
        Some(l) if l.encosta && pedida >= l.distancia - 1e-5 => l.distancia,
        _ => pedida,
    }
}

/// Teto de um puxar pelo limite: `None` é livre; com `encosta`, vale a altura exata com a folga de chegada (1e-5).
fn teto_do(l: Option<Limite>) -> f64 {
    match l {
        None => f64::INFINITY,
        Some(l) if l.encosta => l.distancia + 1e-5,
        Some(l) => l.distancia,
    }
}

fn tipo_do_erro(e: &ErroPuxar) -> &'static str {
    match e {
        ErroPuxar::Pequena => "Pequena",
        ErroPuxar::Limite { .. } => "Limite",
        ErroPuxar::Sumiria => "Sumiria",
        ErroPuxar::Enterrada => "Enterrada",
        ErroPuxar::ParedeInterna => "ParedeInterna",
        ErroPuxar::Sobreposto => "Sobreposto",
        ErroPuxar::Inexistente => "Inexistente",
        ErroPuxar::Medida(_) => "Medida",
        ErroPuxar::Nucleo(_) => "Nucleo",
    }
}

#[test]
fn b6_12_campanha_com_linhas_folhas_piso_e_rotacao_qualquer() {
    // Cada passo: uma caixa girada em ângulo qualquer; um retângulo de 50 mm numa face sua (qualquer, inclusive a de
    // baixo), uma linha solta e uma folha em pé no grupo solto (modo A); ou, no modo B, um retângulo solto no piso e
    // uma folha em pé no caminho dele. Então uma puxada aleatória (múltiplos de 10 mm, ou fora deles).
    // Conferido em cada passo: o limite e o puxar concordam (até o limite aceita; além dele, recusa); numa recusa o
    // modelo fica como estava; numa aceita, a casca do grupo é fechada, sentidos se cancelam, o volume novo é o antigo
    // ± área x d (erro < 1e-9 m³), e o grupo solto que não foi puxado não muda. Recusas contadas por tipo.
    let passos: usize = std::env::var("CAMPANHA_PASSOS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500);
    let mut sorte = Sorte(semente(0x2C_5E_ED));
    let mut resultados: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut aceitas = 0usize;
    let mut no_piso = 0usize;
    let mut conferidas = 0usize;
    for passo in 0..passos {
        let (w, d_, h) = (
            0.3 + 0.5 * sorte.unit(),
            0.3 + 0.5 * sorte.unit(),
            0.3 + 0.5 * sorte.unit(),
        );
        let rot = gira_qualquer(&mut sorte);
        let base: Vec<DVec3> = rect(0.0, 0.0, w, d_, 0.0)
            .into_iter()
            .map(|q| rot * q)
            .collect();
        let altura = rot * p(0.0, 0.0, h);
        let polys = csg::prism(&base, altura, None);
        let mut m = ModeloLivre::novo();
        let g = m
            .operar(None, |m| csg::to_group(m, &polys, "c"))
            .expect("a caixa entra");
        let modo_piso = sorte.prox().is_multiple_of(4);
        if modo_piso {
            // modo B: um retângulo solto no piso (longe da caixa) e uma folha em pé no caminho dele, a 0,4 m
            desenho::desenhar_retangulo(
                &mut m,
                None,
                [
                    p(2.0, 0.0, 0.0),
                    p(2.3, 0.0, 0.0),
                    p(2.3, 0.3, 0.0),
                    p(2.0, 0.3, 0.0),
                ],
                None,
            )
            .expect("o retângulo do piso entra");
            desenho::desenhar_retangulo(
                &mut m,
                None,
                [
                    p(2.15, 0.0, 0.4),
                    p(2.15, 0.3, 0.4),
                    p(2.15, 0.3, 0.8),
                    p(2.15, 0.0, 0.8),
                ],
                None,
            )
            .expect("a folha em pé entra");
            no_piso += 1;
        } else {
            // modo A: um desenho de 50 mm numa face da caixa (qualquer), uma linha solta e uma folha em pé soltas
            let faces_g = faces_de(&m, Some(g));
            let alvo = faces_g[(sorte.prox() % faces_g.len() as u64) as usize];
            let n_alvo = m.modelo().normal(alvo);
            let centro = m.modelo().center(alvo);
            let (u, v) = sketchcraft::geom::basis(n_alvo);
            let canto = |(a, b): (f64, f64)| centro + u * a + v * b;
            let pedaco = [
                (-0.025, -0.025),
                (0.025, -0.025),
                (0.025, 0.025),
                (-0.025, 0.025),
            ];
            let cantos = pedaco.map(canto);
            let _ = desenho::desenhar_retangulo(&mut m, Some(g), cantos, None);
            let _ =
                desenho::desenhar_linha(&mut m, None, p(-1.5, 0.0, 0.0), p(-1.5, 0.3, 0.1), None);
            let _ = desenho::desenhar_retangulo(
                &mut m,
                None,
                [
                    p(-1.0, 0.0, 0.0),
                    p(-1.0, 0.2, 0.0),
                    p(-1.0, 0.2, 0.3),
                    p(-1.0, 0.0, 0.3),
                ],
                None,
            );
        }
        // antes de puxar: a caixa é fechada, e o grupo solto está como o desenho deixou
        // no modo piso, puxa sempre o retângulo do piso (todo z = 0); a folha em pé é só obstáculo
        let f = if modo_piso {
            *faces_de(&m, None)
                .iter()
                .find(|id| {
                    m.modelo().faces[id]
                        .outer
                        .iter()
                        .all(|v| m.modelo().p(*v).z.abs() < 1e-9)
                })
                .expect("o retângulo do piso")
        } else {
            let faces_g = faces_de(&m, Some(g));
            faces_g[(sorte.prox() % faces_g.len() as u64) as usize]
        };
        let caixa_antes: Vec<Id> = faces_de(&m, Some(g));
        assert!(
            uso_par_de(&m, &caixa_antes),
            "passo {passo}: a caixa desenhada não é fechada"
        );
        let solto_antes: BTreeMap<Id, Vec<DVec3>> = faces_de(&m, None)
            .into_iter()
            .map(|id| {
                (
                    id,
                    m.modelo().faces[&id]
                        .outer
                        .iter()
                        .map(|v| m.modelo().p(*v))
                        .collect(),
                )
            })
            .collect();
        // a distância: múltiplos de 10 mm, ou qualquer valor entre -0,9 e 0,9 m
        let d = if sorte.prox().is_multiple_of(2) {
            ((sorte.prox() % 181) as f64 - 90.0) * 0.01
        } else {
            sorte.unit() * 1.8 - 0.9
        };
        if d.abs() < 1e-4 {
            continue;
        }
        let para_fora = d > 0.0;
        let limite = limite_do_puxar(&m, f, para_fora).expect("o limite existe");
        let teto = teto_do(limite);
        let puxada = d.signum() * alcance_esperado(limite, d.abs());
        let area = area_da_face(&m, f);
        let grupo_f = m.modelo().faces[&f].group;
        let antes = m.clone();
        // D7: a casca de borda do grupo de f antes; o sinal previsto pelo material do lado do movimento (sinal certo)
        let casca_antes = casca_de_borda(&m, grupo_f);
        let n_f = m.modelo().normal(f);
        let ponto_na_face = {
            let t = triangulos_da_face_teste(&m, f);
            (t[0] + t[1] + t[2]) / 3.0
        };
        let sinal_previsto = match &casca_antes {
            Some(c) if dentro_da_casca(&m, c, ponto_na_face + n_f * d.signum() * 1e-4) => -1.0,
            _ => 1.0,
        };
        let amostras: Vec<DVec3> = {
            let mo = m.modelo();
            let (lo, hi) = mo.vertices.values().fold(
                (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
                |(lo, hi), v| (lo.min(v.p), hi.max(v.p)),
            );
            (0..150)
                .map(|_| {
                    DVec3::new(
                        lo.x + (hi.x - lo.x) * sorte.unit(),
                        lo.y + (hi.y - lo.y) * sorte.unit(),
                        lo.z + (hi.z - lo.z) * sorte.unit(),
                    )
                })
                .collect()
        };
        let dentro_antes: Vec<bool> = match &casca_antes {
            Some(c) => amostras
                .iter()
                .map(|q| dentro_da_casca(&antes, c, *q))
                .collect(),
            None => Vec::new(),
        };
        let geo_antes = para_geometria(&m).expect("geometria");
        let r = puxar(&mut m, f, d, None);
        match &r {
            Ok(_) => {
                aceitas += 1;
                *resultados.entry("ok").or_default() += 1;
                assert!(
                    d.abs() <= teto + 1e-12,
                    "passo {passo}: puxou {d} além do limite {teto}"
                );
                let Some(c_antes) = casca_antes else {
                    panic!("passo {passo}: a casca do grupo de f não fecha antes do puxar");
                };
                let c_depois = casca_de_borda(&m, grupo_f).unwrap_or_else(|| {
                    panic!("passo {passo}: casca aberta depois do puxar (piso {modo_piso}, d {d})")
                });
                let dv = volume_da_casca(&m, &c_depois) - volume_da_casca(&antes, &c_antes);
                let esperado = sinal_previsto * area * puxada.abs();
                assert!(
                    (dv - esperado).abs() < 1e-9,
                    "passo {passo}: dv {dv}, esperado {esperado} (sinal previsto {sinal_previsto}, piso {modo_piso}, d {d})"
                );
                conferidas += 1;
                for (q, dentro) in amostras.iter().zip(&dentro_antes) {
                    let prisma = no_prisma_da_puxada(antes.modelo(), f, puxada, *q);
                    let esperado_dentro = if sinal_previsto > 0.0 {
                        *dentro || prisma
                    } else {
                        *dentro && !prisma
                    };
                    let depois = dentro_da_casca(&m, &c_depois, *q);
                    assert!(
                        depois == esperado_dentro,
                        "passo {passo}: ponto {q:?} dentro antes {dentro}, prisma {prisma}, depois {depois}: atravessou (piso {modo_piso})"
                    );
                }
                if !modo_piso {
                    let solto_depois: BTreeMap<Id, Vec<DVec3>> = faces_de(&m, None)
                        .into_iter()
                        .map(|id| {
                            (
                                id,
                                m.modelo().faces[&id]
                                    .outer
                                    .iter()
                                    .map(|v| m.modelo().p(*v))
                                    .collect(),
                            )
                        })
                        .collect();
                    assert!(
                        solto_depois == solto_antes,
                        "passo {passo}: o grupo solto mudou"
                    );
                }
            }
            Err(e) => {
                let tipo = tipo_do_erro(e);
                *resultados.entry(tipo).or_default() += 1;
                assert!(
                    para_geometria(&m).expect("geometria") == geo_antes,
                    "passo {passo}: recusa {tipo} mudou o modelo"
                );
                // A mesma exceção estreita da campanha 1 (recusa por resto estreito, ver lá): fora dela, é defeito.
                // Semente 5 com 20 mil passos: o topo para a 6,7 µm de um vértice, com a face de 6,7 µm de largura.
                let lado = menor_lado(&antes, f);
                let nivel = vertice_mais_perto_do_topo(&antes, f, d);
                let prevista = match &r {
                    Err(ErroPuxar::Nucleo(ErroLivre::FaceEstreita { .. })) => {
                        lado < LARGURA_MINIMA_M || nivel < 2.0 * LARGURA_MINIMA_M
                    }
                    Err(ErroPuxar::Nucleo(_)) => false,
                    Err(ErroPuxar::Sobreposto) => lado < LARGURA_MINIMA_M,
                    _ => true,
                };
                assert!(
                    prevista,
                    "passo {passo}: recusa inesperada {e} (menor lado {lado:e} m; vértice mais perto do topo {nivel:e} m)"
                );
                if tipo == "Limite" {
                    assert!(
                        d.abs() > teto - 1e-12,
                        "passo {passo}: recusou {d} dentro do limite {teto}"
                    );
                } else {
                    assert!(
                        d.abs() <= teto + 1e-12 || !teto.is_finite() || tipo == "Pequena",
                        "passo {passo}: recusa {tipo} além do limite"
                    );
                }
            }
        }
    }
    eprintln!(
        "CAMPANHA B6.12 passos={passos} aceitas={aceitas} conferidas={conferidas} no_piso={no_piso} {resultados:?}"
    );
    assert!(aceitas > 0);
}

// ----- Correções da parte B, rodada 1 (correcoes-2C-B.md) -----------------------------------------------------------

/// Uma linha de `a` a `b`, no grupo `g` (ou solta).
fn linha(m: &mut ModeloLivre, g: Option<Id>, a: DVec3, b: DVec3) {
    desenho::desenhar_linha(m, g, a, b, None).expect("a linha entra");
}

/// Há uma aresta do modelo entre estes dois pontos (nos dois sentidos)?
fn tem_aresta(m: &ModeloLivre, a: DVec3, b: DVec3) -> bool {
    let mo = m.modelo();
    mo.edges.values().any(|e| {
        let (pa, pb) = (mo.p(e.a), mo.p(e.b));
        ((pa - a).length() < 1e-9 && (pb - b).length() < 1e-9)
            || ((pa - b).length() < 1e-9 && (pb - a).length() < 1e-9)
    })
}

/// Uma caixa de `w` x `d` x `h` com o canto de baixo em (x, y, z), no grupo que a operação cria.
fn caixa_em_z(m: &mut ModeloLivre, x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Id {
    let base: Vec<DVec3> = rect(x, y, w, d, z);
    let polys = csg::prism(&base, p(0.0, 0.0, h), None);
    m.operar(None, |m| csg::to_group(m, &polys, "c"))
        .expect("a caixa entra")
}

#[test]
fn b1_r1_divisoria_na_frente_topo_menos_100_mantem_a_linha() {
    // B1: caixa 600x560x720 com a linha de (300,0,0) a (300,0,720) na frente. Topo -100: a caixa fica de 620 e a linha
    // vai de 0 a 620. Contagem à mão: vértices 4 da base + 4 do topo + (300,0,0) + (300,0,620) = 10; arestas 4 da base
    // + 4 do topo + 4 verticais de canto + 1 da linha + 1 ponto a mais na base da frente + 1 no topo da frente = 15;
    // faces 6 da caixa + a frente dividida = 7. (Hoje a linha some: 8/12/6.)
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    linha(&mut m, Some(g), p(0.3, 0.0, 0.0), p(0.3, 0.0, 0.72));
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let r = puxar(&mut m, topo, -0.1, None).expect("o topo desce");
    assert!(r.mudou);
    assert_eq!(contagem(&m), (10, 15, 7), "a linha de 0 a 620 mm");
    assert!(tem_aresta(&m, p(0.3, 0.0, 0.0), p(0.3, 0.0, 0.62)));
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.6 * 0.56 * 0.62), "volume {v}");
    assert!(uso_par(&m, Some(g)));
}

#[test]
fn b1_r1_divisoria_na_frente_topo_mais_100_sobe_junto() {
    // B1/B5: o mesmo, com o topo +100. A linha sobe junto até 820 (a divisória continua no prisma). Contagem: 10/15/7.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    linha(&mut m, Some(g), p(0.3, 0.0, 0.0), p(0.3, 0.0, 0.72));
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    assert_eq!(contagem(&m), (10, 15, 7));
    assert!(tem_aresta(&m, p(0.3, 0.0, 0.0), p(0.3, 0.0, 0.82)));
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.6 * 0.56 * 0.82), "volume {v}");
    assert!(uso_par(&m, Some(g)));
}

#[test]
fn b1_r1_divisoria_horizontal_na_frente_puxa_a_lateral_e_sobe_junto() {
    // B1/B5: linha horizontal na frente, em z = 0,36, de x = 0 a 0,6. Puxa a lateral direita +100: a frente vai a 0,7 e a
    // linha sobe junto até x = 0,7 (a divisória continua no prisma). Faces: 6 da caixa + a frente dividida = 7.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    linha(&mut m, Some(g), p(0.0, 0.0, 0.36), p(0.6, 0.0, 0.36));
    let lateral = face_em(&m, p(0.6, 0.28, 0.36));
    puxar(&mut m, lateral, 0.1, None).expect("a lateral sai");
    let faces = m
        .modelo()
        .faces
        .values()
        .filter(|f| f.group == Some(g))
        .count();
    assert_eq!(faces, 7);
    assert!(tem_aresta(&m, p(0.0, 0.0, 0.36), p(0.7, 0.0, 0.36)));
    let v = volume_do_grupo(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.7 * 0.56 * 0.72), "volume {v}");
    assert!(uso_par(&m, Some(g)));
}

/// Dois triângulos do plano de `n` (ou de qualquer um) do sólido de B2: a peça girada do caso de `e1_triangulo_degenerado`.
fn face_no(m: &ModeloLivre, c: DVec3, n: DVec3) -> Id {
    let mo = m.modelo();
    *mo.faces
        .keys()
        .find(|f| {
            mo.normal(**f).dot(n).abs() > 0.999
                && (mo.p(mo.faces[f].outer[0]) - c).dot(n).abs() < 1e-6
                && mo.contains(**f, c)
        })
        .expect("a face")
}

#[test]
fn b2_r1_retangulo_no_degrau_girado_tem_caminho_livre_em_todas_as_variacoes() {
    // B2: L com braço até 720 e degrau em z = 300 (x de 300 a 600). Retângulo 130 x 100 no degrau, uma linha do meio do
    // lado até a borda do degrau, tudo girado. Puxar o retângulo para cima é livre: `None`, em 960 variações. Hoje
    // 43 saem `Limite{0}` (o triângulo degenerado do contato com a parede).
    let mut recusados = Vec::new();
    let mut n = 0;
    for lado in 0..4 {
        for meio in [0.3, 0.5, 0.7] {
            for k in 0..40 {
                let giro = k as f64 * 0.157;
                for com_segundo in [false, true] {
                    let r = glam::DMat3::from_rotation_z(giro)
                        * glam::DMat3::from_rotation_x(giro * 1.7);
                    let perf: Vec<DVec3> = [
                        (0., 0.),
                        (0.6, 0.),
                        (0.6, 0.3),
                        (0.3, 0.3),
                        (0.3, 0.72),
                        (0., 0.72),
                    ]
                    .iter()
                    .map(|q| r * p(q.0, 0., q.1))
                    .collect();
                    let mut m = ModeloLivre::novo();
                    let polys = csg::prism(&perf, r * p(0., 0.5, 0.), None);
                    let g = m
                        .operar(None, |m| csg::to_group(m, &polys, "c"))
                        .expect("a peça entra");
                    let (x0, x1, y0, y1) = (0.42, 0.55, 0.2, 0.3);
                    desenho::desenhar_retangulo(
                        &mut m,
                        Some(g),
                        [
                            p(x0, y0, 0.3),
                            p(x1, y0, 0.3),
                            p(x1, y1, 0.3),
                            p(x0, y1, 0.3),
                        ]
                        .map(|q| r * q),
                        None,
                    )
                    .expect("o retângulo entra");
                    let (a, b) = match lado {
                        0 => {
                            let x = x0 + (x1 - x0) * meio;
                            (p(x, y0, 0.3), p(x, 0., 0.3))
                        }
                        1 => {
                            let y = y0 + (y1 - y0) * meio;
                            (p(x1, y, 0.3), p(0.6, y, 0.3))
                        }
                        2 => {
                            let x = x0 + (x1 - x0) * meio;
                            (p(x, y1, 0.3), p(x, 0.5, 0.3))
                        }
                        _ => {
                            let y = y0 + (y1 - y0) * meio;
                            (p(x0, y, 0.3), p(0.3, y, 0.3))
                        }
                    };
                    if com_segundo {
                        let (a2, b2) = match lado {
                            0 | 2 => (a + p(0.01, 0., 0.), b + p(0.01, 0., 0.)),
                            _ => (a + p(0., 0.01, 0.), b + p(0., 0.01, 0.)),
                        };
                        desenho::desenhar_linha(&mut m, Some(g), r * a2, r * b2, None)
                            .expect("linha");
                    }
                    desenho::desenhar_linha(&mut m, Some(g), r * a, r * b, None).expect("linha");
                    let f = face_no(&m, r * p(0.48, 0.25, 0.3), r * DVec3::Z);
                    let s = m.modelo().normal(f).dot(r * DVec3::Z).signum();
                    n += 1;
                    let l = limite_do_puxar(&m, f, s > 0.0);
                    if l != Ok(None) {
                        recusados.push((lado, meio, giro, com_segundo, l));
                    }
                }
            }
        }
    }
    assert_eq!(n, 960);
    assert!(
        recusados.is_empty(),
        "{} de {n} recusadas: {:?}",
        recusados.len(),
        &recusados[..recusados.len().min(4)]
    );
}

#[test]
fn b3_r1_linha_solta_na_frente_do_prisma_fica_inteira() {
    // B3, caso 1: retângulo 600x400 no piso, linha solta de (300,0,0) a (300,0,500). Puxa 200: o prisma sai até 200.
    // A parte de 200 a 500 mm fica solta, e a de 0 a 200 divide a frente da caixa. Faces: 6 + 1 = 7.
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.6, 0.0, 0.0),
            p(0.6, 0.4, 0.0),
            p(0.0, 0.4, 0.0),
        ],
        None,
    )
    .expect("piso");
    linha(&mut m, None, p(0.3, 0.0, 0.0), p(0.3, 0.0, 0.5));
    let piso = face_em(&m, p(0.3, 0.2, 0.0));
    puxar(&mut m, piso, 0.2, None).expect("o piso sobe");
    assert_eq!(m.modelo().faces.len(), 7, "a caixa com a frente dividida");
    assert!(
        tem_aresta(&m, p(0.3, 0.0, 0.2), p(0.3, 0.0, 0.5)),
        "a parte solta acima do prisma sumiu"
    );
    assert!(
        tem_aresta(&m, p(0.3, 0.0, 0.0), p(0.3, 0.0, 0.2)),
        "a parte dentro do prisma sumiu"
    );
}

#[test]
fn b3_r1_linha_solta_no_nivel_do_topo_fica_fora_do_prisma() {
    // B3, caso 3: caixa 600x400x200 e linha solta no nível do topo, de x = -300 a 900 (passa por cima da caixa). Puxa o
    // topo +100: as duas pontas fora da caixa ficam (de -300 a 0 e de 600 a 900, no nível de 200 mm).
    let mut m = ModeloLivre::novo();
    // a linha é do grupo da caixa: o topo se parte em dois, e as pontas fora da caixa são pedaços dela
    let g = caixa_em_z(&mut m, 0.0, 0.0, 0.0, 0.6, 0.4, 0.2);
    linha(&mut m, Some(g), p(-0.3, 0.2, 0.2), p(0.9, 0.2, 0.2));
    let topo = face_em(&m, p(0.3, 0.3, 0.2));
    puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    assert!(
        tem_aresta(&m, p(-0.3, 0.2, 0.2), p(0.0, 0.2, 0.2)),
        "a ponta da esquerda sumiu"
    );
    assert!(
        tem_aresta(&m, p(0.6, 0.2, 0.2), p(0.9, 0.2, 0.2)),
        "a ponta da direita sumiu"
    );
    assert!(uso_par(&m, Some(g)));
}

#[test]
fn b4_r1_circulo_de_24_puxado_tem_verticais_suaves_e_um_topo_com_uma_curva() {
    // B4: círculo de 24 lados no piso, puxado 0,1 m. Contagem à mão: 48 vértices (24 de base, 24 do topo). As 24
    // verticais são suaves (entre faces quase paralelas, 15 graus) e as 24 arestas do topo têm uma curva só.
    let mut m = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut m,
        None,
        DVec3::ZERO,
        DVec3::Z,
        p(1.0, 0.0, 0.0),
        0.1,
        24,
        None,
    )
    .expect("o círculo entra");
    let f = face_em(&m, DVec3::ZERO);
    puxar(&mut m, f, 0.1, None).expect("o círculo sobe");
    let mo = m.modelo();
    assert_eq!(mo.vertices.len(), 48);
    let verticais: Vec<_> = mo
        .edges
        .values()
        .filter(|e| (mo.p(e.a) - mo.p(e.b)).normalize().z.abs() > 0.999)
        .collect();
    assert_eq!(verticais.len(), 24);
    assert_eq!(
        verticais.iter().filter(|e| e.soft).count(),
        24,
        "as verticais têm de ser suaves"
    );
    let topo: Vec<_> = mo
        .edges
        .values()
        .filter(|e| (mo.p(e.a).z - 0.1).abs() < 1e-9 && (mo.p(e.b).z - 0.1).abs() < 1e-9)
        .collect();
    assert_eq!(topo.len(), 24);
    let curvas: std::collections::BTreeSet<_> = topo.iter().filter_map(|e| e.curve).collect();
    assert_eq!(
        curvas.len(),
        1,
        "o topo tem de ter uma curva só: {curvas:?}"
    );
    assert!(
        topo.iter().all(|e| e.curve.is_some()),
        "toda aresta do topo na curva"
    );
}

#[test]
fn b4_r1_cilindro_ja_suave_puxado_mais_50_fica_com_48_vertices() {
    // B4: cilindro de 24 lados feito pelo núcleo (verticais já suaves), topo +50 mm: 48 vértices, não 72. As verticais
    // novas continuam as antigas e herdam `soft`, e o vértice de junção sai.
    let mut m = ModeloLivre::novo();
    let pts: Vec<DVec3> = (0..24)
        .map(|k| {
            let t = std::f64::consts::TAU * k as f64 / 24.0;
            p(0.1 * t.cos(), 0.1 * t.sin(), 0.0)
        })
        .collect();
    let polys = csg::prism(&pts, p(0.0, 0.0, 0.72), None);
    let g = m
        .operar(None, |m| csg::to_group(m, &polys, "c"))
        .expect("o cilindro entra");
    let topo = face_em(&m, p(0.0, 0.0, 0.72));
    puxar(&mut m, topo, 0.05, None).expect("o topo sobe");
    assert_eq!(m.modelo().vertices.len(), 48);
    assert!(uso_par(&m, Some(g)));
    let suaves = m.modelo().edges.values().filter(|e| e.soft).count();
    assert!(suaves >= 24, "as verticais têm de seguir suaves: {suaves}");
}

#[test]
fn b4_r1_dez_puxadas_de_10_mm_dao_o_mesmo_que_uma_de_100_mm() {
    // B4: puxar 10 vezes 10 mm = puxar 100 mm, em contagem e em atributos (soft e curva).
    let mut um = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut um,
        None,
        DVec3::ZERO,
        DVec3::Z,
        p(1.0, 0.0, 0.0),
        0.1,
        24,
        None,
    )
    .expect("o círculo entra");
    let f = face_em(&um, DVec3::ZERO);
    puxar(&mut um, f, 0.1, None).expect("sobe de uma vez");
    let mut dez = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut dez,
        None,
        DVec3::ZERO,
        DVec3::Z,
        p(1.0, 0.0, 0.0),
        0.1,
        24,
        None,
    )
    .expect("o círculo entra");
    for _ in 0..10 {
        // o topo é a face de centro mais alto (a da base não sai do piso; as laterais ficam abaixo dele)
        let mo = dez.modelo();
        let topo = *mo
            .faces
            .keys()
            .max_by(|a, b| mo.center(**a).z.total_cmp(&mo.center(**b).z))
            .expect("topo");
        puxar(&mut dez, topo, 0.01, None).expect("sobe 10 mm");
    }
    assert_eq!(contagem(&um), contagem(&dez));
    let atributos = |m: &ModeloLivre| {
        let mo = m.modelo();
        (
            mo.edges.values().filter(|e| e.soft).count(),
            mo.edges.values().filter(|e| e.curve.is_some()).count(),
        )
    };
    assert_eq!(atributos(&um), atributos(&dez));
}

#[test]
fn b6_r1_contagem_do_topo_partido_mantem_o_id_da_puxada() {
    // D1: uma linha de topo que parte o topo em dois, e a puxada que fecha o topo outra vez: o topo fica com o id da face
    // puxada (`Puxado.face` é `Some`), e não `None`.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    linha(&mut m, Some(g), p(-0.3, 0.2, 0.72), p(0.9, 0.2, 0.72));
    let topo = face_em(&m, p(0.3, 0.4, 0.72));
    let r = puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    assert!(r.face.is_some(), "o topo perdeu o id da puxada: {r:?}");
}

#[test]
fn b6_r1_ressalto_nivelado_volta_a_caixa() {
    // D8: retângulo no tampo, +50 e depois -50 (volta ao nível): o tampo vira um só, e a caixa é 8/12/6.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.2, 0.2, 0.72),
            p(0.4, 0.2, 0.72),
            p(0.4, 0.36, 0.72),
            p(0.2, 0.36, 0.72),
        ],
        None,
    )
    .expect("o retângulo entra");
    let ressalto = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, ressalto, 0.05, None).expect("sobe o ressalto");
    let topo = face_em(&m, p(0.3, 0.28, 0.77));
    puxar(&mut m, topo, -0.05, None).expect("nivela");
    assert_eq!(contagem(&m), (8, 12, 6));
    assert!(uso_par(&m, Some(g)));
}

#[test]
fn b6_r1_caixa_empilhada_e_solta_com_faces_coincidentes_recusa_sobreposto() {
    // D2: a de cima (300x300x300) apoiada na de baixo (600x560x720), as duas soltas. A lateral de cima puxada 50 mm
    // para dentro: a faixa do tampo de baixo ficaria virada e com o material da caixa de cima. Recusa com Sobreposto,
    // e o modelo não muda.
    let mut m = ModeloLivre::novo();
    let a = caixa_em(&mut m, 0.0, 0.0, 0.6, 0.56, 0.72);
    solto(&mut m, a);
    let b = caixa_em_z(&mut m, 0.1, 0.1, 0.72, 0.3, 0.3, 0.3);
    solto(&mut m, b);
    let lateral = face_em(&m, p(0.1, 0.25, 0.87));
    let antes = para_geometria(&m).expect("geometria");
    assert_eq!(
        puxar(&mut m, lateral, -0.05, None),
        Err(ErroPuxar::Sobreposto)
    );
    assert!(
        para_geometria(&m).expect("geometria") == antes,
        "o modelo mudou"
    );
}

#[test]
fn b6_r1_parede_quase_paralela_com_nm_e_um_micrometro_conta_como_parede() {
    // D3: a base de uma lateral 1 nm e 1 µm para dentro (inclinação de 1 nm e de 1 µm em 720 mm). Puxar o topo -100 é
    // livre: a lateral é parede, e o contato dela é a própria borda. Com 0,1 mm a lateral é inclinada para dentro, e o
    // limite é zero (lacuna da revisão: correto pela geometria).
    for e in [1e-9, 1e-6] {
        let mut m = ModeloLivre::novo();
        caixa(&mut m);
        m.operar(None, |m| {
            for v in m.vertices.values_mut() {
                if v.p.x > 0.5 && v.p.z < 0.1 {
                    v.p.x -= e;
                }
            }
            Ok(())
        })
        .expect("a inclinação entra");
        let topo = face_em(&m, p(0.3, 0.28, 0.72));
        assert_eq!(
            puxar(&mut m, topo, -0.1, None).map(|r| r.mudou),
            Ok(true),
            "inclinação {e}"
        );
    }
    let mut m = ModeloLivre::novo();
    caixa(&mut m);
    m.operar(None, |m| {
        for v in m.vertices.values_mut() {
            if v.p.x > 0.5 && v.p.z < 0.1 {
                v.p.x -= 1e-4;
            }
        }
        Ok(())
    })
    .expect("a inclinação entra");
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    assert_eq!(
        puxar(&mut m, topo, -0.1, None),
        Err(ErroPuxar::Limite { mm: 0.0 })
    );
}

#[test]
fn b6_r1_limite_com_casas_decimais_e_truncado() {
    // D6: 15,5 mm diz "15,5 mm" (não "15 mm"); 720 diz "720 mm"; 0,75 mm diz "0,75 mm"; 15,499 mm trunca para "15,49 mm".
    let texto = |mm: f64| ErroPuxar::Limite { mm }.to_string();
    assert!(texto(15.5).contains("15,5 mm"), "{}", texto(15.5));
    assert!(texto(720.0).contains("720 mm"), "{}", texto(720.0));
    assert!(texto(0.75).contains("0,75 mm"), "{}", texto(0.75));
    assert!(texto(15.499).contains("15,49 mm"), "{}", texto(15.499));
    assert!(texto(0.0).contains("não pode"), "{}", texto(0.0));
}

#[test]
fn b3_r1_linha_solta_que_comeca_no_ar_fica_inteira() {
    // B3, caso 2: a mesma puxada (retângulo 600x400 no piso, +200), com a linha solta de (300,0,50) a (300,0,500). Ela
    // começa no ar: a parte de 50 a 200 mm fica dentro do prisma e a de 200 a 500 mm fora. Hoje as duas somem.
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.6, 0.0, 0.0),
            p(0.6, 0.4, 0.0),
            p(0.0, 0.4, 0.0),
        ],
        None,
    )
    .expect("piso");
    linha(&mut m, None, p(0.3, 0.0, 0.05), p(0.3, 0.0, 0.5));
    let piso = face_em(&m, p(0.3, 0.2, 0.0));
    puxar(&mut m, piso, 0.2, None).expect("o piso sobe");
    assert!(
        tem_aresta(&m, p(0.3, 0.0, 0.2), p(0.3, 0.0, 0.5)),
        "a parte solta acima do prisma sumiu"
    );
    assert!(
        tem_aresta(&m, p(0.3, 0.0, 0.05), p(0.3, 0.0, 0.2)),
        "a parte dentro do prisma sumiu"
    );
}

#[test]
fn b6_r1_topo_que_nivela_com_degrau_devolve_o_id_do_topo() {
    // D1: o braço do L (topo z 0,72) desce 0,42 até o nível do degrau (z 0,3). O topo novo (x 0 a 0,6, área 0,24)
    // junta o pedaço do braço com o topo do degrau, que já existia. Antes o `Puxado.face` vinha `None`, com o topo lá.
    let mut m = ModeloLivre::novo();
    let _g = peca_em_l_b6(&mut m);
    let topo = face_em(&m, p(0.15, 0.2, 0.72));
    let r = puxar(&mut m, topo, -0.42, None).expect("o topo desce até o degrau");
    let mo = m.modelo();
    let tampos: Vec<Id> = mo
        .faces
        .keys()
        .copied()
        .filter(|id| mo.normal(*id).z > 0.999 && (mo.center(*id).z - 0.3).abs() < 1e-6)
        .collect();
    assert_eq!(tampos.len(), 1, "o topo não ficou um tampo só: {tampos:?}");
    assert_eq!(
        r.face,
        Some(tampos[0]),
        "o Puxado.face não é o id do topo: {r:?}"
    );
    assert!(
        perto(area_da_face(&m, tampos[0]), 0.6 * 0.4),
        "o tampo não é o topo inteiro"
    );
}

#[test]
fn b6_r1_aresta_com_tres_faces_nao_junta() {
    // D8 (regra B5, exatamente duas faces): a caixa (0,6 x 0,56 x 0,72) e, no mesmo grupo, um retângulo de 1,0 m no
    // nível 0,82, encostado na aresta do topo. Puxar o topo +0,1 põe três faces na aresta (topo, parede nova e o
    // retângulo): a aresta não é usada por exatamente duas, então os dois tampos ficam separados.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.6, 0.0, 0.82),
            p(1.6, 0.0, 0.82),
            p(1.6, 0.56, 0.82),
            p(0.6, 0.56, 0.82),
        ],
        None,
    )
    .expect("o retângulo entra");
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    let mo = m.modelo();
    let tampos = mo
        .faces
        .keys()
        .filter(|id| mo.normal(**id).z > 0.999 && (mo.center(**id).z - 0.82).abs() < 1e-6)
        .count();
    assert_eq!(tampos, 2, "a aresta com três faces foi unida");
}

#[test]
fn b6_r1_rotulo_do_topo_passa_para_o_topo_puxado() {
    // D9: a caixa com rótulo (`tex`) no topo; depois de puxar o topo, o tampo que tem o id da puxada leva o mesmo rótulo.
    let mut m = ModeloLivre::novo();
    caixa(&mut m);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let rotulo = sketchcraft::model::TexPlace {
        material: "Carvalho".into(),
        u: [1.0, 0.0, 0.0],
        v: [0.0, 1.0, 0.0],
        origin: [0.0, 0.0, 0.72],
    };
    m.operar(None, |modelo| {
        modelo
            .materials
            .insert("Carvalho".into(), Default::default());
        modelo.faces.get_mut(&topo).expect("o topo").tex = Some(rotulo.clone());
        Ok(())
    })
    .expect("o rótulo entra");
    let r = puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    let novo = r.face.expect("o topo puxado tem id");
    let mo = m.modelo();
    assert_eq!(
        mo.faces[&novo].tex.as_ref().map(|t| t.material.clone()),
        Some("Carvalho".to_string()),
        "o topo puxado perdeu o rótulo"
    );
}

// ----- Correções da parte B, rodada 2 (correcoes-2C-B.md, "Rodada 2") ----------------------------------------------------

/// Modelo a partir do texto (uma linha por entidade): `V id x y z grupo`, `E id a b grupo`, `F id grupo material
/// contorno [; furo ...]`, com `-` para grupo ou material vazio. Abre pelo `ModeloLivre::de_model` (o mesmo caminho do
/// arquivo), e cada grupo citado entra na tabela de grupos.
fn modelo_do_texto(texto: &str) -> ModeloLivre {
    use sketchcraft::model::{Edge, Face, Group, Vertex};
    let mut mo = Model::default();
    let mut maior: Id = 0;
    let grupo = |s: &str| (s != "-").then(|| s.parse::<Id>().expect("grupo"));
    for linha in texto.lines().filter(|l| !l.trim().is_empty()) {
        let p: Vec<&str> = linha.split_whitespace().collect();
        match p[0] {
            "V" => {
                let id: Id = p[1].parse().expect("id");
                let xyz = DVec3::new(
                    p[2].parse().expect("x"),
                    p[3].parse().expect("y"),
                    p[4].parse().expect("z"),
                );
                mo.vertices.insert(
                    id,
                    Vertex {
                        p: xyz,
                        group: grupo(p[5]),
                    },
                );
                maior = maior.max(id);
            }
            "E" => {
                let id: Id = p[1].parse().expect("id");
                let (a, b) = (p[2].parse().expect("a"), p[3].parse().expect("b"));
                mo.edges.insert(
                    id,
                    Edge {
                        a,
                        b,
                        group: grupo(p[4]),
                        ..Default::default()
                    },
                );
                maior = maior.max(id);
            }
            "F" => {
                let id: Id = p[1].parse().expect("id");
                let material = (p[3] != "-").then(|| p[3].to_string());
                let outer: Vec<Id> = p[4]
                    .split(',')
                    .map(|x| x.parse().expect("vértice"))
                    .collect();
                let holes: Vec<Vec<Id>> = p
                    .get(5)
                    .map(|s| {
                        s.split(';')
                            .map(|h| h.split(',').map(|x| x.parse().expect("vértice")).collect())
                            .collect()
                    })
                    .unwrap_or_default();
                mo.faces.insert(
                    id,
                    Face {
                        outer,
                        holes,
                        material,
                        group: grupo(p[2]),
                        ..Default::default()
                    },
                );
                maior = maior.max(id);
            }
            outro => panic!("linha desconhecida: {outro}"),
        }
    }
    for g in mo
        .faces
        .values()
        .map(|f| f.group)
        .chain(mo.edges.values().map(|e| e.group))
        .flatten()
    {
        mo.groups.entry(g).or_insert(Group {
            name: format!("g{g}"),
            ..Default::default()
        });
    }
    mo.next_id = maior;
    ModeloLivre::de_model(mo).expect("o modelo do texto abre").0
}

/// A geometria do passo 58 da campanha 0x2C0B6 (rodada 1): a caixa girada, um rebaixo no topo e a folha em pé
/// coplanar com a parede y local = 0, a 0,3 m do canto. Despejada do modelo antes do puxar da face 24 (x local = w).
const PASSO_58: &str = r#"
V 2 0.427079263652 0.008631715557 0.000000000000 1
V 3 0.435680415528 -0.416935320944 0.000000000000 1
V 4 0.008601151876 -0.425567036501 0.000000000000 1
V 5 0.000000000000 0.000000000000 0.000000000000 1
V 11 0.000000000000 0.000000000000 0.311729485879 1
V 12 0.008601151876 -0.425567036501 0.311729485879 1
V 13 0.435680415528 -0.416935320944 0.311729485879 1
V 14 0.427079263652 0.008631715557 0.311729485879 1
V 28 0.165751238299 -0.156521448945 0.311729485879 1
V 29 0.165751238299 -0.260413871999 0.311729485879 1
V 30 0.269929177229 -0.260413871999 0.311729485879 1
V 31 0.269929177229 -0.156521448945 0.311729485879 1
V 37 0.014663225498 -0.725505782354 0.000000000000 1
V 38 0.018704607913 -0.925464946255 0.000000000000 1
V 39 0.018704607913 -0.925464946255 0.200000000000 1
V 40 0.014663225498 -0.725505782354 0.200000000000 1
E 6 2 3 1
E 7 3 4 1
E 8 4 5 1
E 9 5 2 1
E 15 11 12 1
E 16 12 13 1
E 17 13 14 1
E 18 14 11 1
E 20 4 12 1
E 21 11 5 1
E 23 3 13 1
E 25 2 14 1
E 32 28 29 1
E 33 29 30 1
E 34 30 31 1
E 35 31 28 1
E 41 37 38 1
E 42 38 39 1
E 43 39 40 1
E 44 40 37 1
F 10 1 - 2,3,4,5
F 19 1 - 11,12,13,14 28,31,30,29
F 22 1 - 4,12,11,5
F 24 1 - 3,13,12,4
F 26 1 - 2,14,13,3
F 27 1 - 2,5,11,14
F 36 1 - 28,29,30,31
F 45 1 - 37,38,39,40
"#;

#[test]
fn b6_r2_passo_58_conta_a_mao_da_geometria_inteira() {
    // Rodada 2, item 1. A parede 24 (largura d = 0,427166 m, altura h = 0,311729 m) sai 0,3098 m. Conta à mão: área
    // d·h = 0,13316039 m²; o prisma soma área x 0,3098 = 0,04125309 m³ (o motor estava certo). O volume de antes é
    // w·d·h = 0,05668024 m³ (w = 0,425654 m). A folha 45 não tem volume e fica de fora da casca.
    // A conta antiga da campanha (faces fechadas, a folha contando como uso) dava dv 0,00860864: a folha tirava da
    // soma as faces 24 e 68, que tocam a aresta que a folha também usa. Não era o puxar.
    let mut m = modelo_do_texto(PASSO_58);
    let g = Some(1);
    let casca_antes = casca_de_borda(&m, g).expect("a caixa com a folha solta é casca fechada");
    assert!(
        !casca_antes.contains(&45),
        "a folha 45 não é casca de borda"
    );
    let v_antes = volume_da_casca(&m, &casca_antes);
    assert!(
        (v_antes - 0.05668024471841109).abs() < 1e-9,
        "volume de antes {v_antes}"
    );
    let antes = m.clone();
    let r = puxar(&mut m, 24, 0.3098, None).expect("a parede sai 0,3098 m");
    assert_eq!(r.face, Some(24));
    let casca_depois = casca_de_borda(&m, g).expect("depois do puxar a casca fecha");
    let dv = volume_da_casca(&m, &casca_depois) - volume_da_casca(&antes, &casca_antes);
    assert!((dv - 0.04125308821524013).abs() < 1e-9, "dv {dv}");
    assert!(
        casca_depois.contains(&24),
        "a face 24 é a parede do prisma, e fica na casca"
    );
}

#[test]
fn b6_r2_passo_58_minimo_caixa_e_folha_coplanar_no_canto_do_prisma() {
    // Rodada 2, item 1: o menor modelo que ainda acusava a conta antiga. Sem giro e sem rebaixo: uma caixa alinhada
    // de w x d x h = 0,425567 x 0,427156 x 0,311729 m e uma folha em pé no plano y = 0 (a da parede de baixo), de
    // x = w + 0,3 a w + 0,5 m e z de 0 a 0,2 m. A parede x = w sai 0,3098 m.
    // Conta à mão: área d·h = 0,133156913 m²; dv = d·h·0,3098 = 0,041252012 m³. A conta antiga dava 0,008612278.
    let (w, d, h) = (0.425567, 0.427156, 0.311729);
    let mut m = ModeloLivre::novo();
    let polys = csg::prism(&rect(0.0, 0.0, w, d, 0.0), p(0.0, 0.0, h), None);
    let g = m
        .operar(None, |m| csg::to_group(m, &polys, "c"))
        .expect("a caixa entra");
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(w + 0.3, 0.0, 0.0),
            p(w + 0.5, 0.0, 0.0),
            p(w + 0.5, 0.0, 0.2),
            p(w + 0.3, 0.0, 0.2),
        ],
        None,
    )
    .expect("a folha entra");
    let folha = face_em(&m, p(w + 0.4, 0.0, 0.1));
    let parede = face_em(&m, p(w, d / 2.0, h / 2.0));
    let casca_antes = casca_de_borda(&m, Some(g)).expect("a caixa é casca fechada");
    let antes = m.clone();
    let r = puxar(&mut m, parede, 0.3098, None).expect("a parede sai 0,3098 m");
    assert_eq!(r.face, Some(parede));
    let casca_depois = casca_de_borda(&m, Some(g)).expect("depois do puxar a casca fecha");
    let dv = volume_da_casca(&m, &casca_depois) - volume_da_casca(&antes, &casca_antes);
    assert!((dv - d * h * 0.3098).abs() < 1e-9, "dv {dv}");
    assert!(
        !casca_depois.contains(&folha),
        "a folha continua fora da casca"
    );
}

#[test]
fn b6_r2_topo_partido_em_dois_fica_com_o_id_do_maior_pedaco() {
    // Rodada 2, item 6 (D1). Caixa de 600 x 560 x 720 mm; uma linha solta, no grupo da caixa, em z = 820 mm (o nível
    // que o topo vai ter), cruza o topo em x = 200 mm. Puxar o topo +100 parte o novo topo em dois pedaços:
    // x de 0 a 200 mm (200 x 560 = 0,112 m²) e x de 200 a 600 mm (400 x 560 = 0,224 m²). O maior leva o id da face
    // puxada (`Puxado.face`), e é o que fica com x do meio para lá.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    linha(&mut m, Some(g), p(0.2, -0.1, 0.82), p(0.2, 0.7, 0.82));
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let r = puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    let no_topo: Vec<Id> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|id| m.modelo().center(*id).z > 0.8)
        .collect();
    assert_eq!(no_topo.len(), 2, "o topo novo partido em dois: {no_topo:?}");
    assert_eq!(r.face, Some(topo), "o id da puxada fica no maior pedaço");
    assert!(
        m.modelo().center(topo).x > 0.3,
        "o maior pedaço é o de x de 200 a 600: centro {:?}",
        m.modelo().center(topo)
    );
    assert!(
        (area_da_face(&m, topo) - 0.224).abs() < 1e-9,
        "área do maior"
    );
}

// ----- Rodada 3 (última do cálculo) ----------------------------------------------------------------------------------

#[test]
fn r3_r2_teto_inclinado_com_pedaco_fino_da_o_mesmo_limite_em_960_variacoes() {
    // Rodada 3, R2 (revisão 2, "limite falso com face inclinada"). C com teto inclinado: degrau em z = 300 (x de 300 a 600)
    // e teto de (300, 500) a (600, 900). Retângulo de x = 420 a 550 no degrau, com uma linha que encosta num lado. A
    // altura exata é em x = 420: 500 + 120·400/300 - 300 = 360 mm, e sem encosto o limite é 360 - 0,05 = 359,95 mm.
    // Hoje, em 74 das 960 variações (giros e 3 linhas), sai outro valor (199,95; 0): um pedaço de contato quase sem
    // área (triângulo degenerado, ou só pela borda) conta para a altura. Com a correção, 960 de 960 dão 359,95 mm.
    let mut erradas = Vec::new();
    let mut n = 0;
    for k in 0..320 {
        let giro = f64::from(k) * 0.0196;
        for (a, b) in [
            (p(0.459, 0.2, 0.3), p(0.459, 0.0, 0.3)),
            (p(0.511, 0.2, 0.3), p(0.511, 0.0, 0.3)),
            (p(0.459, 0.3, 0.3), p(0.459, 0.5, 0.3)),
        ] {
            let r = glam::DMat3::from_rotation_z(giro) * glam::DMat3::from_rotation_x(giro * 1.7);
            let perfil: Vec<DVec3> = [
                (0.0, 0.0),
                (0.6, 0.0),
                (0.6, 0.3),
                (0.3, 0.3),
                (0.3, 0.5),
                (0.6, 0.9),
                (0.6, 1.0),
                (0.0, 1.0),
            ]
            .iter()
            .map(|q| r * p(q.0, 0.0, q.1))
            .collect();
            let mut m = ModeloLivre::novo();
            let polys = csg::prism(&perfil, r * p(0.0, 0.5, 0.0), None);
            let g = m
                .operar(None, |m| csg::to_group(m, &polys, "c"))
                .expect("a peça entra");
            let q = [
                p(0.42, 0.2, 0.3),
                p(0.55, 0.2, 0.3),
                p(0.55, 0.3, 0.3),
                p(0.42, 0.3, 0.3),
            ];
            desenho::desenhar_retangulo(&mut m, Some(g), q.map(|x| r * x), None)
                .expect("o retângulo entra");
            linha(&mut m, Some(g), r * a, r * b);
            let f = face_no(&m, r * p(0.48, 0.25, 0.3), r * DVec3::Z);
            let fora = m.modelo().normal(f).dot(r * DVec3::Z) > 0.0;
            let l = limite_do_puxar(&m, f, fora);
            n += 1;
            match l {
                Ok(Some(l)) if (l.distancia - 0.35995).abs() < 1e-7 && !l.encosta => {}
                outro => erradas.push((giro, outro)),
            }
        }
    }
    assert_eq!(n, 960);
    assert!(
        erradas.is_empty(),
        "{} de {n} limites diferentes de 359,95 mm: {:?}",
        erradas.len(),
        &erradas[..erradas.len().min(4)]
    );
}

#[test]
fn r3_r1_topo_ate_o_nivel_de_folha_maior_que_ele_encosta_e_leva_o_id() {
    // Rodada 3, R1 (revisão 2, regressão de D1). Caixa 600 x 560 x 720 e uma folha 1200 x 560 em z = 900 (x de 300 a
    // 1500), no mesmo grupo. Puxar o topo 180 mm encosta na folha. A sobra da folha (fora da caixa) não é topo: o id da
    // puxada fica no topo, e a sobra continua folha. Hoje é recusado com `Sobreposto`.
    // Vértices 8 da caixa + 2 da borda da folha sobre o topo + 2 da ponta = 12; arestas 12 + 2 + 1 + 3 = 18; faces 6 + 1
    // + 1 = 8. Volume do sólido: 0,6 · 0,56 · 0,9 (a folha não tem volume).
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let q = rect(0.3, 0.0, 1.2, 0.56, 0.9);
    desenho::desenhar_retangulo(&mut m, Some(g), [q[0], q[1], q[2], q[3]], None)
        .expect("a folha entra");
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let r = puxar(&mut m, topo, 0.18, None).expect("o topo encosta na folha");
    assert!(r.mudou);
    assert_eq!(r.face, Some(topo), "o id fica no topo, e não na sobra");
    assert_eq!(contagem(&m), (12, 18, 8));
    let c = m.modelo().center(topo);
    assert!(perto(c.z, 0.9) && c.x < 0.6, "o id ficou no topo: {c:?}");
    // a folha não entra na casca de borda: o volume é o da caixa com o topo a 900 mm
    let casca = casca_de_borda(&m, Some(g)).expect("a caixa é casca fechada");
    let v = volume_da_casca(&m, &casca);
    assert!(perto(v, 0.6 * 0.56 * 0.9), "volume {v}");
}

#[test]
fn r3_r5_aresta_comum_com_dois_usos_so_junta_com_exatamente_dois() {
    // Rodada 3, R5 (guarda `== 2` de `fundir`). Aba horizontal na frente, só de x = 0 a 300, em z = 720; topo +100. A
    // aresta da base sob a aba tem 3 usos e fica: a face da aba se apoia nela. Com `>= 2`, a aresta some e a operação é
    // aceita com 12/17/7. Certo: vértices 11 + 2 = 13; arestas 16 + 3 = 19; faces 7 + 1 = 8.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let q = [
        p(0.0, -0.2, 0.72),
        p(0.3, -0.2, 0.72),
        p(0.3, 0.0, 0.72),
        p(0.0, 0.0, 0.72),
    ];
    desenho::desenhar_retangulo(&mut m, Some(g), q, None).expect("a aba");
    assert_eq!(contagem(&m), (11, 16, 7));
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("sobe");
    assert!(tem_aresta(&m, p(0.0, 0.0, 0.72), p(0.3, 0.0, 0.72)));
    assert_eq!(contagem(&m), (13, 19, 8));
}

#[test]
fn r3_r5_divisoria_na_frente_sobe_junto_com_aba_em_toda_a_frente() {
    // Rodada 3, R5 (rota `arestas_antes` de `fundir`). Divisória vertical na frente em x = 300 e aba em toda a frente em
    // z = 720; topo +100. A divisória chega no vértice da base da aba, e a vertical entre as faixas fica. Sem a rota
    // (aresta antes do puxar, que protege a vertical), a divisória não sobe junto: 14/21/9. Certo: 15/23/10.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    linha(&mut m, Some(g), p(0.3, 0.0, 0.0), p(0.3, 0.0, 0.72));
    let q = [
        p(0.0, -0.2, 0.72),
        p(0.6, -0.2, 0.72),
        p(0.6, 0.0, 0.72),
        p(0.0, 0.0, 0.72),
    ];
    desenho::desenhar_retangulo(&mut m, Some(g), q, None).expect("a aba");
    assert_eq!(contagem(&m), (12, 18, 8));
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("sobe");
    assert!(tem_aresta(&m, p(0.3, 0.0, 0.72), p(0.3, 0.0, 0.82)));
    assert_eq!(contagem(&m), (15, 23, 10));
}

#[test]
fn r3_r5_vertical_nova_herda_oculta_costura_e_curva_da_antiga_alinhada() {
    // Rodada 3, R5 (herança de `hidden`, `seam` e `curve` na vertical, B4). A aresta de canto (0,0,0)-(0,0,0,72) da caixa
    // é oculta, costura e tem uma curva (9001). Puxar o topo 100 mm cria a vertical nova (0,0,0,72)-(0,0,0,82), que
    // continua a aresta antiga alinhada: herda as três (e a curva). Hoje a prova só cobre `soft`.
    let mut m = ModeloLivre::novo();
    caixa(&mut m);
    let canto = {
        let mo = m.modelo();
        *mo.edges
            .iter()
            .find(|(_, e)| {
                let (pa, pb) = (mo.p(e.a), mo.p(e.b));
                ((pa - p(0.0, 0.0, 0.0)).length() < 1e-9
                    && (pb - p(0.0, 0.0, 0.72)).length() < 1e-9)
                    || ((pb - p(0.0, 0.0, 0.0)).length() < 1e-9
                        && (pa - p(0.0, 0.0, 0.72)).length() < 1e-9)
            })
            .expect("a aresta de canto")
            .0
    };
    m.operar(None, |modelo| {
        // o contador de ids passa da curva (9001), senão a próxima peça tomaria um id ocupado
        modelo.next_id = modelo.next_id.max(9002);
        let e = modelo.edges.get_mut(&canto).expect("aresta");
        e.hidden = true;
        e.seam = true;
        e.curve = Some(9001);
        Ok(())
    })
    .expect("a aresta de canto recebe os atributos");
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("o topo sobe");
    let mo = m.modelo();
    // a vertical do canto que sobe até 820 mm: a nova (720 a 820), já juntada à antiga se têm os mesmos atributos
    let nova = mo
        .edges
        .values()
        .find(|e| {
            let (za, zb) = (mo.p(e.a), mo.p(e.b));
            za.x.abs() < 1e-9
                && za.y.abs() < 1e-9
                && zb.x.abs() < 1e-9
                && zb.y.abs() < 1e-9
                && za.z.max(zb.z) > 0.82 - 1e-9
                && za.z.min(zb.z) < 0.72 + 1e-9
        })
        .expect("a vertical nova do canto");
    assert!(nova.hidden, "a vertical nova herda `hidden`");
    assert!(nova.seam, "a vertical nova herda `seam`");
    assert_eq!(nova.curve, Some(9001), "a vertical nova herda a curva");
}

#[test]
fn r3_r8_limite_entre_0_05_e_0_5_mm_diz_o_maximo_e_nao_a_frase_de_zero() {
    // Rodada 3, R8. A frase "não pode ir para esse lado" só cabe quando o limite é zero. Com 0,2 mm ela mente (dá para
    // puxar 0,2 mm): a mensagem diz o máximo, com as casas decimais de D6.
    let texto = |mm: f64| ErroPuxar::Limite { mm }.to_string();
    assert!(texto(0.2).contains("0,2 mm"), "{}", texto(0.2));
    assert!(!texto(0.2).contains("não pode"), "{}", texto(0.2));
    assert!(!texto(0.4).contains("não pode"), "{}", texto(0.4));
    assert!(texto(0.0).contains("não pode"), "{}", texto(0.0));
}

#[test]
fn r3_r8_abaixo_de_0_05_mm_nao_diz_um_maximo_que_a_porta_recusa() {
    // Rodada 3, R8 (fronteira). Abaixo de 0,05 mm a porta recusa qualquer distância por pequena: o máximo não pode ser
    // dito como se coubesse. Então a frase de "não pode" vale até 0,05 mm (sem ele); a partir dele, diz o máximo.
    let texto = |mm: f64| ErroPuxar::Limite { mm }.to_string();
    for mm in [0.0, 0.001, 0.02, 0.049] {
        assert!(texto(mm).contains("não pode"), "{mm}: {}", texto(mm));
    }
    assert!(texto(0.05).contains("0,05 mm"), "{}", texto(0.05));
    assert!(!texto(0.05).contains("não pode"), "{}", texto(0.05));
}

#[test]
fn r3_r9_parede_com_inclinacao_dentro_da_folga_do_plano_conta_como_parede() {
    // Rodada 3, R9 (D3). A folga do plano é 2 µm: a lateral inclinada 1,5 µm e 1,9 µm em 720 mm (dentro da folga) é
    // parede, e puxar o topo -100 é livre (Ok, mudou). Hoje, com 1,5 µm, o limite sai zero e a puxada é recusada.
    for e in [1.5e-6, 1.9e-6] {
        let mut m = ModeloLivre::novo();
        caixa(&mut m);
        m.operar(None, |m| {
            for v in m.vertices.values_mut() {
                if v.p.x > 0.5 && v.p.z < 0.1 {
                    v.p.x -= e;
                }
            }
            Ok(())
        })
        .expect("a inclinação entra");
        let topo = face_em(&m, p(0.3, 0.28, 0.72));
        assert_eq!(
            puxar(&mut m, topo, -0.1, None).map(|r| r.mudou),
            Ok(true),
            "inclinação {e}"
        );
    }
}

#[test]
fn r3_r6_prisma_que_toca_peca_com_parede_interna_diz_a_frase_da_parede() {
    // R6. Caixa 600 x 560 x 720 com uma parede interna em x = 300 (a aresta da frente em x = 300 tem 3 usos) e uma folha
    // 100 x 200 na frente, encostada no plano da frente, 100 mm abaixo da caixa. Subir a folha 400 mm parte a metade
    // esquerda da frente. Sem a parede, sobe; com ela, a recusa manda apagar a parede, e não fala em sobreposição.
    for parede in [false, true] {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        if parede {
            let q = [
                p(0.3, 0.0, 0.0),
                p(0.3, 0.56, 0.0),
                p(0.3, 0.56, 0.72),
                p(0.3, 0.0, 0.72),
            ];
            desenho::desenhar_retangulo(&mut m, Some(g), q, None).expect("a parede");
        }
        let q = rect(0.1, -0.2, 0.1, 0.2, -0.1);
        desenho::desenhar_retangulo(&mut m, Some(g), [q[0], q[1], q[2], q[3]], None)
            .expect("a folha");
        let f = face_em(&m, p(0.15, -0.1, -0.1));
        let sobe = m.modelo().normal(f).z.signum() * 0.4;
        let antes = contagem(&m);
        let r = puxar(&mut m, f, sobe, None).map(|r| r.mudou);
        if parede {
            assert_eq!(r, Err(ErroPuxar::ParedeInterna));
            assert_eq!(contagem(&m), antes);
        } else {
            assert_eq!(r, Ok(true));
        }
    }
}

#[test]
fn r3_r5_linha_que_atravessa_a_faixa_nova_fica_mesmo_com_aresta_da_base_em_comum() {
    // R5 (`fundir`: toda aresta comum às duas faces tem de ser do prisma). Linha solta inclinada no plano da frente, de
    // (200, 720) a (400, 920); topo +100. Ela parte a faixa nova da frente em duas, e as duas encostam na frente antiga
    // pela aresta da base. A primeira se junta; a segunda divide com o resultado a aresta da base (do prisma) e a linha
    // (que não é): não se junta, senão a linha some. Vértices 8 + 3 da linha + 1 da ponta da aresta da base que fica =
    // 12; arestas 12 + 2 da linha + 1 do topo partido + 1 do canto partido + 1 da base que fica = 17; faces 6 + 1 = 7.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    linha(&mut m, Some(g), p(0.2, 0.0, 0.72), p(0.4, 0.0, 0.92));
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    puxar(&mut m, topo, 0.1, None).expect("sobe");
    assert!(tem_aresta(&m, p(0.2, 0.0, 0.72), p(0.3, 0.0, 0.82)));
    assert_eq!(contagem(&m), (12, 17, 7));
}

#[test]
fn r3_r9_folha_torta_perto_da_borda_nao_entra_no_prisma() {
    // R9: a margem não cresce com a parede torta. Folha em pé de z = 100 a 300, a 5,4 µm da borda do topo, torta em
    // 8,2 µm: entra até 11,3 µm no caminho do topo. Com a margem igual à largura, puxar 350 mm era aceito.
    let mut m = ModeloLivre::novo();
    let polys = csg::prism(&rect(0.0, 0.0, 0.4, 0.4, -0.2), p(0.0, 0.0, 0.2), None);
    let g = m
        .operar(None, |m| csg::to_group(m, &polys, "c"))
        .expect("a caixa");
    let (x, inc) = (5.42e-6, -2.24e-6);
    let q = [
        p(x, 0.0, 0.1),
        p(x, 0.4, 0.1),
        p(x + inc, 0.4, 0.3),
        p(x + inc, 0.0, 0.3),
    ];
    desenho::desenhar_retangulo(&mut m, Some(g), q, None).expect("a folha");
    m.operar(None, |m| {
        for v in m.vertices.values_mut() {
            if v.p.z > 0.29 && v.p.y > 0.2 {
                v.p.x += 8.16e-6;
            }
        }
        Ok(())
    })
    .expect("a folha torta");
    let topo = face_em(&m, p(0.2, 0.2, 0.0));
    let r = puxar(&mut m, topo, 0.35, None);
    assert!(matches!(r, Err(ErroPuxar::Limite { .. })), "{r:?}");
}

#[test]
fn r4_pedaco_de_parede_partido_num_plano_quase_igual_nao_fica_dobrado() {
    // Bolso na frente da caixa com a parede direita em dois panos: x = 300 até z = 310, e daí a z = 320 inclinada 1,5 µm.
    // Cada pano cai dentro da folga (2 µm) do plano do outro. Puxar a frente 90 mm para dentro parte os dois panos no
    // primeiro plano; no segundo, o pedaço de id novo tem de ser visto como a parede velha, e sair. Sem isso sobram duas
    // faces iguais, de costas uma para a outra, no ar.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m);
    let q = [
        p(0.2, 0.0, 0.3),
        p(0.3, 0.0, 0.3),
        p(0.3, 0.0, 0.31),
        p(0.3 - 1.5e-6, 0.0, 0.32),
        p(0.2, 0.0, 0.32),
    ];
    for i in 0..5 {
        linha(&mut m, Some(g), q[i], q[(i + 1) % 5]);
    }
    let bolso = face_em(&m, p(0.25, 0.0, 0.31));
    puxar(&mut m, bolso, -0.2, None).expect("o bolso");
    assert_eq!(contagem(&m), (18, 27, 12), "caixa com o bolso de 5 lados");
    let frente = face_em(&m, p(0.3, 0.0, 0.36));
    puxar(&mut m, frente, -0.09, None).expect("a frente entra");
    assert_eq!(
        contagem(&m),
        (18, 27, 12),
        "a forma é a mesma, 90 mm mais curta"
    );
}
