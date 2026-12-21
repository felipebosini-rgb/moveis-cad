//! Testes das lacunas do núcleo (etapa 0, VENDORED.md): arredondar e chanfrar, espessura, puxar em conjunto, loft,
//! escala, cópia em giro, e um fuzz determinístico. Tudo pela porta `ModeloLivre::operar`.
//!
//! Os volumes esperados são contas à mão (a conta está no comentário de cada teste); nunca vêm do próprio núcleo.

use glam::{DMat4, DVec3};
use modelo_livre::{ErroLivre, ModeloLivre};
use sketchcraft::csg::{self, Poly};
use sketchcraft::loft::{LoftSpec, Profile};
use sketchcraft::model::{Id, Model};
use sketchcraft::roundcorner::Mode;
use std::f64::consts::PI;
use std::time::{Duration, Instant};

/// Tolerância de volume em m³ (1e-9 m³ é um cubo de 1 mm).
const TOL: f64 = 1e-9;

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Retângulo horizontal em z = `z`, anti-horário visto de cima.
fn rect(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + h, z),
        p(x, y + h, z),
    ]
}

/// Caixa (metros) como poliedro fechado do núcleo.
fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None)
}

fn serializado(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("o modelo se serializa")
}

fn volume(m: &ModeloLivre, gid: Id) -> Option<f64> {
    let mut c = m.modelo().clone();
    csg::solid_info(&mut c, gid)
}

fn fechado(m: &ModeloLivre) -> bool {
    m.modelo().everything_is_solid()
}

fn confere(v: Option<f64>, esperado: f64, quem: &str) {
    let v = v.unwrap_or_else(|| panic!("{quem}: sem volume (o sólido não fecha)"));
    assert!(
        (v - esperado).abs() <= TOL.max(esperado * 1e-9),
        "{quem}: volume {v} m³, esperado {esperado} m³"
    );
}

/// Caixa 0,60 x 0,40 x 0,72 m (V = 0,6 · 0,4 · 0,72 = 0,1728 m³) como grupo.
const V_CAIXA: f64 = 0.1728;

fn com_caixa() -> (ModeloLivre, Id) {
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.60, 0.40, 0.72), "carcaça")
        })
        .expect("a caixa entra");
    (m, g)
}

/// Aresta do grupo `gid` entre os pontos `a` e `b` (em qualquer ordem).
fn aresta_entre(m: &Model, gid: Id, a: DVec3, b: DVec3) -> Option<Id> {
    m.edges.iter().find_map(|(&id, e)| {
        let (pa, pb) = (m.p(e.a), m.p(e.b));
        let mesma = |x: DVec3, y: DVec3| (x - y).length() < 1e-9;
        let ok = e.group == Some(gid)
            && ((mesma(pa, a) && mesma(pb, b)) || (mesma(pa, b) && mesma(pb, a)));
        ok.then_some(id)
    })
}

/// Face (do grupo `gid`) com todos os pontos na altura `z`.
fn face_na_altura(m: &Model, gid: Id, z: f64) -> Option<Id> {
    m.faces.iter().find_map(|(&id, f)| {
        let todos = f.outer.iter().all(|v| (m.p(*v).z - z).abs() < 1e-9);
        (f.group == Some(gid) && todos).then_some(id)
    })
}

// ---------------------------------------------------------------------------
// round_corner: chanfro e arredondamento
// ---------------------------------------------------------------------------

/// Volume tirado por uma aresta de comprimento `L` ao arredondar com raio `r` e `n` trechos.
/// Conta à mão: a quina do sólido, menos o arco. A área entre a quina e o arco é r²·(1 − π/4). Trocando o arco por
/// uma poligonal de n cordas (trechos de ângulo θ = π/(2n)), cada corda corta do arco um segmento circular de área
/// (r²/2)·(θ − sen θ); são n delas. Logo, área retirada = r²·[(1 − π/4) + (n/2)·(θ − sen θ)]. Para n = 1 (chanfro),
/// (1 − π/4) + ½·(π/2 − 1) = ½, e a área é r²/2, o triângulo do chanfro.
fn volume_tirado(r: f64, n: usize, comprimento: f64) -> f64 {
    let theta = PI / (2.0 * n as f64);
    r * r * ((1.0 - PI / 4.0) + n as f64 * 0.5 * (theta - theta.sin())) * comprimento
}

#[test]
fn chanfro_numa_aresta_de_caixa_tira_r2_sobre_2_vezes_o_comprimento() {
    // V − r²/2 · L = 0,1728 − (0,02²/2) · 0,60 = 0,1728 − 0,00012 = 0,17268 m³
    let (mut m, g) = com_caixa();
    let eid = aresta_entre(m.modelo(), g, p(0.0, 0.0, 0.0), p(0.6, 0.0, 0.0))
        .expect("aresta de x em y=0, z=0");
    let rel = m
        .operar(None, |m| {
            m.round_corner(&[eid], &[], 0.02, 1, Mode::Chamfer)
        })
        .expect("chanfro");
    let novo = rel.groups[0];
    confere(volume(&m, novo), V_CAIXA - 0.0002 * 0.60, "chanfro");
    assert!(fechado(&m), "o chanfro abriu o sólido");
}

#[test]
fn arredondado_com_n_segmentos_bate_com_a_area_do_poligono_inscrito() {
    // V − L · r²·[(1 − π/4) + (n/2)(θ − sen θ)], θ = π/(2n); ver `volume_tirado`
    for n in [2usize, 4, 8] {
        let (mut m, g) = com_caixa();
        let eid = aresta_entre(m.modelo(), g, p(0.0, 0.0, 0.0), p(0.6, 0.0, 0.0)).expect("aresta");
        let rel = m
            .operar(None, |m| m.round_corner(&[eid], &[], 0.02, n, Mode::Round))
            .unwrap_or_else(|e| panic!("arredondar com {n} trechos: {e}"));
        assert!(!rel.clamped, "o raio 0,02 cabe; não pode ter sido reduzido");
        let esperado = V_CAIXA - volume_tirado(0.02, n, 0.60);
        confere(
            volume(&m, rel.groups[0]),
            esperado,
            &format!("arredondado com {n} trechos"),
        );
        assert!(fechado(&m), "{n} trechos abriram o sólido");
    }
}

#[test]
fn raio_maior_que_a_peca_e_reduzido_e_avisado_e_o_solido_continua_fechado() {
    // O núcleo não recusa um raio grande demais: reduz ao que as faces ao lado da aresta aceitam (ele avisa, em
    // `clamped`). DECISÃO (correções do PR 1A, item 11): fica assim, não é erro. Para a caixa de 0,40 m de largura o
    // raio aplicado é 0,392 m (calculado pelo núcleo a partir das faces ao lado da aresta); a conta fixa esse valor e confere o volume.
    let (mut m, g) = com_caixa();
    let eid = aresta_entre(m.modelo(), g, p(0.0, 0.0, 0.0), p(0.6, 0.0, 0.0)).expect("aresta");
    let rel = m
        .operar(None, |m| m.round_corner(&[eid], &[], 5.0, 4, Mode::Round))
        .expect("o raio grande é reduzido, não recusado");
    assert!(rel.clamped, "o núcleo tinha de avisar que reduziu");
    assert!(
        (rel.radius - 0.392).abs() < 1e-9,
        "raio usado {}, esperado 0,392 m",
        rel.radius
    );
    confere(
        volume(&m, rel.groups[0]),
        V_CAIXA - volume_tirado(0.392, 4, 0.60),
        "raio reduzido",
    );
    assert!(fechado(&m));
}

#[test]
fn raio_invalido_ou_aresta_inexistente_dao_erro_e_o_modelo_fica_como_estava() {
    let (mut m, g) = com_caixa();
    let eid = aresta_entre(m.modelo(), g, p(0.0, 0.0, 0.0), p(0.6, 0.0, 0.0)).expect("aresta");
    let antes = serializado(&m);
    for raio in [f64::NAN, 0.0, -0.02, f64::INFINITY] {
        let r = m.operar(None, |m| {
            m.round_corner(&[eid], &[], raio, 4, Mode::Round)
                .map(|_| ())
        });
        assert!(
            matches!(r, Err(ErroLivre::Operacao(_))),
            "raio {raio}: {r:?}"
        );
        assert_eq!(serializado(&m), antes, "raio {raio} mexeu no modelo");
    }
    let r = m.operar(None, |m| {
        m.round_corner(&[999_999], &[], 0.02, 4, Mode::Round)
            .map(|_| ())
    });
    assert!(
        matches!(r, Err(ErroLivre::Operacao(_))),
        "aresta inexistente: {r:?}"
    );
    assert_eq!(serializado(&m), antes);
    // e a caixa ainda rende o arredondamento depois dos erros
    assert!(
        m.operar(None, |m| m.round_corner(&[eid], &[], 0.02, 4, Mode::Round))
            .is_ok()
    );
}

// ---------------------------------------------------------------------------
// thicken e joint_push_pull
// ---------------------------------------------------------------------------

#[test]
fn face_vira_chapa_de_volume_area_vezes_d_dos_dois_lados() {
    // face 0,60 x 0,72 = 0,432 m²; chapa de 18 mm: 0,432 · 0,018 = 0,007776 m³
    let mut m = ModeloLivre::novo();
    let f = m
        .operar(None, |m| m.add_polygon(&rect(0.0, 0.0, 0.6, 0.72, 0.0)))
        .expect("face");
    let gid = m
        .operar(None, |m| m.group(&[f], "porta".to_string()))
        .expect("grupo");
    let antes = serializado(&m);
    // um lado
    let mut um = m.clone();
    um.operar(None, |m| m.thicken(&[f], Some(gid), 0.018, false))
        .expect("espessura de um lado");
    confere(volume(&um, gid), 0.432 * 0.018, "espessura de um lado");
    assert!(fechado(&um));
    // o outro sinal vai para o outro lado, com o mesmo volume
    let mut outro = m.clone();
    outro
        .operar(None, |m| m.thicken(&[f], Some(gid), -0.018, false))
        .expect("espessura para o outro lado");
    confere(
        volume(&outro, gid),
        0.432 * 0.018,
        "espessura para o outro lado",
    );
    // dos dois lados: |d| no total, metade de cada lado
    let mut dos = m.clone();
    dos.operar(None, |m| m.thicken(&[f], Some(gid), 0.018, true))
        .expect("espessura dos dois lados");
    confere(volume(&dos, gid), 0.432 * 0.018, "espessura dos dois lados");
    assert!(fechado(&dos));
    assert_eq!(serializado(&m), antes);
}

#[test]
fn espessura_com_distancia_ruim_e_recusada_e_o_modelo_fica_como_estava() {
    let mut m = ModeloLivre::novo();
    let f = m
        .operar(None, |m| m.add_polygon(&rect(0.0, 0.0, 0.6, 0.72, 0.0)))
        .expect("face");
    let gid = m
        .operar(None, |m| m.group(&[f], "porta".to_string()))
        .expect("grupo");
    let antes = serializado(&m);
    for d in [f64::NAN, 0.0, 1e9, f64::INFINITY] {
        let r = m.operar(None, |m| m.thicken(&[f], Some(gid), d, false).map(|_| ()));
        assert!(
            matches!(r, Err(ErroLivre::Operacao(_))),
            "distância {d}: {r:?}"
        );
        assert_eq!(serializado(&m), antes, "distância {d} mexeu no modelo");
    }
}

#[test]
fn puxar_em_conjunto_o_topo_de_uma_caixa_soma_area_vezes_d() {
    // tampo 0,60 x 0,40 = 0,24 m²; puxar 18 mm para cima: V + 0,24 · 0,018 = 0,1728 + 0,00432 = 0,17712 m³.
    // Para baixo (−18 mm): V − 0,00432 = 0,16848 m³.
    let (mut m, g) = com_caixa();
    let topo = face_na_altura(m.modelo(), g, 0.72).expect("tampo");
    let antes = serializado(&m);
    let mut cima = m.clone();
    cima.operar(None, |m| m.joint_push_pull(&[topo], 0.018))
        .expect("puxar para cima");
    confere(volume(&cima, g), V_CAIXA + 0.24 * 0.018, "puxar para cima");
    assert!(fechado(&cima));
    let mut baixo = m.clone();
    baixo
        .operar(None, |m| m.joint_push_pull(&[topo], -0.018))
        .expect("empurrar para baixo");
    confere(
        volume(&baixo, g),
        V_CAIXA - 0.24 * 0.018,
        "empurrar para baixo",
    );
    assert!(fechado(&baixo));
    for d in [f64::NAN, 0.0, 1e9] {
        let r = m.operar(None, |m| m.joint_push_pull(&[topo], d).map(|_| ()));
        assert!(matches!(r, Err(ErroLivre::Operacao(_))), "puxar {d}: {r:?}");
        assert_eq!(serializado(&m), antes, "puxar {d} mexeu no modelo");
    }
}

// ---------------------------------------------------------------------------
// loft: prisma, tronco de pirâmide, perfil inválido
// ---------------------------------------------------------------------------

fn perfil_fechado(pontos: Vec<DVec3>) -> Profile {
    Profile {
        points: pontos.iter().map(|v| v.to_array()).collect(),
        closed: true,
        start: None,
    }
}

fn spec_de_dois(a: Vec<DVec3>, b: Vec<DVec3>) -> LoftSpec {
    LoftSpec {
        profiles: vec![perfil_fechado(a), perfil_fechado(b)],
        rails: vec![],
        segments: 1,
        smooth: false,
        caps: true,
        closed: Some(true),
        sources: vec![],
        rail_sources: vec![],
    }
}

#[test]
fn loft_de_dois_retangulos_iguais_e_um_prisma() {
    // A · h = 0,6 · 0,4 · 0,72 = 0,1728 m³
    let mut m = ModeloLivre::novo();
    let spec = spec_de_dois(
        rect(0.0, 0.0, 0.6, 0.4, 0.0),
        rect(0.0, 0.0, 0.6, 0.4, 0.72),
    );
    let gid = m
        .operar(None, |m| m.loft_make(&spec).map(|(g, _)| g))
        .expect("prisma");
    confere(volume(&m, gid), V_CAIXA, "prisma");
    assert!(fechado(&m));
}

#[test]
fn loft_de_dois_retangulos_homotetas_e_um_tronco_de_piramide() {
    // V = h/3 · (A1 + A2 + √(A1·A2)); A1 = 0,6 · 0,4 = 0,24; A2 = 0,3 · 0,2 = 0,06; h = 0,9
    // V = 0,9/3 · (0,24 + 0,06 + √0,0144) = 0,3 · (0,30 + 0,12) = 0,126 m³
    let mut m = ModeloLivre::novo();
    let spec = spec_de_dois(
        rect(-0.3, -0.2, 0.6, 0.4, 0.0),
        rect(-0.15, -0.1, 0.3, 0.2, 0.9),
    );
    let gid = m
        .operar(None, |m| m.loft_make(&spec).map(|(g, _)| g))
        .expect("tronco");
    confere(volume(&m, gid), 0.126, "tronco de pirâmide");
    assert!(fechado(&m));
}

#[test]
fn loft_com_perfil_invalido_da_erro_e_o_modelo_fica_como_estava() {
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    // dois pontos não formam perfil fechado
    let dois = LoftSpec {
        profiles: vec![
            perfil_fechado(vec![p(0.0, 0.0, 0.0), p(1.0, 0.0, 0.0)]),
            perfil_fechado(rect(0.0, 0.0, 1.0, 1.0, 1.0)),
        ],
        ..spec_de_dois(vec![], vec![])
    };
    let r = m.operar(None, |m| m.loft_make(&dois).map(|_| ()));
    assert!(matches!(r, Err(ErroLivre::Operacao(_))), "{r:?}");
    // ponto NaN
    let nan = spec_de_dois(
        vec![p(f64::NAN, 0.0, 0.0), p(1.0, 0.0, 0.0), p(1.0, 1.0, 0.0)],
        rect(0.0, 0.0, 1.0, 1.0, 1.0),
    );
    let r = m.operar(None, |m| m.loft_make(&nan).map(|_| ()));
    assert!(matches!(r, Err(ErroLivre::Operacao(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

// ---------------------------------------------------------------------------
// transform e scale
// ---------------------------------------------------------------------------

#[test]
fn escala_multiplica_o_volume_pelo_cubo_do_fator() {
    // fator 2 em tudo: V · 2³ = 0,1728 · 8 = 1,3824 m³
    let (mut m, g) = com_caixa();
    m.operar(None, |m| m.scale(&[g], DVec3::ZERO, DVec3::splat(2.0)))
        .expect("escala 2");
    confere(volume(&m, g), V_CAIXA * 8.0, "escala 2");
    assert!(fechado(&m));
}

#[test]
fn escala_repetida_ate_o_limite_e_recusada_e_o_modelo_fica_no_ultimo_estado_bom() {
    // caixa a 60 m da origem; cada escala por 10 leva o canto a 10 vezes mais longe. Uma vez: x até 606 m (dentro);
    // duas vezes: x até 6060 m (fora de ±1000 m). Fica com a primeira: volume 0,1728 · 10³ = 172,8 m³.
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(60.0, 0.0, 0.0, 0.6, 0.4, 0.72), "longe")
        })
        .expect("caixa longe");
    let mut boas = 0;
    loop {
        let antes = serializado(&m);
        match m.operar(None, |m| m.scale(&[g], DVec3::ZERO, DVec3::splat(10.0))) {
            Ok(_) => {
                boas += 1;
                assert!(boas < 5, "a escala nunca chegou ao limite");
            }
            Err(e) => {
                assert!(
                    matches!(e, ErroLivre::ForaDoLimite { .. }),
                    "esperado ForaDoLimite: {e:?}"
                );
                assert_eq!(serializado(&m), antes, "a escala recusada mexeu no modelo");
                break;
            }
        }
    }
    assert_eq!(boas, 1, "devia caber uma escala por 10");
    confere(volume(&m, g), V_CAIXA * 1000.0, "último estado bom");
}

#[test]
fn escala_que_achata_e_recusada() {
    // fator zero em z: o núcleo apagaria as faces colapsadas e deixaria uma casca sem volume. A porta recusa.
    let (mut m, g) = com_caixa();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        m.transform(&[g], DMat4::from_scale(DVec3::new(1.0, 1.0, 0.0)))
            .map(|_| ())
    });
    // singular: o núcleo recusa a matriz (patch 18 em transform.rs), e o modelo fica como estava
    assert!(matches!(r, Err(ErroLivre::Operacao(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn espelho_mantem_o_solido_e_o_volume() {
    // fator −1 em x: o núcleo vira as faces do avesso e o volume fica 0,1728 m³
    let (mut m, g) = com_caixa();
    m.operar(None, |m| {
        m.scale(&[g], DVec3::ZERO, DVec3::new(-1.0, 1.0, 1.0))
    })
    .expect("espelho");
    confere(volume(&m, g), V_CAIXA, "espelho");
    assert!(fechado(&m));
}

// ---------------------------------------------------------------------------
// rotate_array: número de cópias e posição por trigonometria
// ---------------------------------------------------------------------------

#[test]
fn copias_em_giro_tem_o_numero_certo_e_cada_uma_no_angulo_certo() {
    // caixa de 0,1 m com centro em (1,05; 0,05; 0,05); 4 cópias, a k-ésima girada k · 30° em torno de z.
    // Centro da k-ésima: (x·cos φ − y·sen φ, x·sen φ + y·cos φ, 0,05) com φ = 30°·k.
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(1.0, 0.0, 0.0, 0.1, 0.1, 0.1), "raio")
        })
        .expect("caixa");
    let copias = m
        .operar(None, |m| {
            m.rotate_array(&[g], DVec3::ZERO, DVec3::Z, 30.0, 4)
        })
        .expect("cópias em giro");
    assert_eq!(copias.len(), 4, "4 cópias");
    assert_eq!(m.modelo().groups.len(), 5, "o original mais 4 cópias");
    for (k, cid) in copias.iter().enumerate() {
        let phi = (30.0 * (k + 1) as f64).to_radians();
        let (x, y) = (1.05, 0.05);
        let esperado = p(
            x * phi.cos() - y * phi.sin(),
            x * phi.sin() + y * phi.cos(),
            0.05,
        );
        let pontos: Vec<DVec3> = m
            .modelo()
            .vertices
            .values()
            .filter(|v| v.group == Some(*cid))
            .map(|v| v.p)
            .collect();
        assert_eq!(pontos.len(), 8, "cada cópia é uma caixa");
        let centro = pontos.iter().copied().sum::<DVec3>() / pontos.len() as f64;
        assert!(
            (centro - esperado).length() < 1e-9,
            "cópia {}: centro {centro:?}, esperado {esperado:?}",
            k + 1
        );
    }
}

#[test]
fn angulo_nan_ou_infinito_no_giro_nao_deixa_copia_nenhuma() {
    // o núcleo deixava as cópias feitas antes do erro; a porta desfaz tudo
    let (mut m, g) = com_caixa();
    let antes = serializado(&m);
    let vertices = m.modelo().vertices.len();
    for grau in [f64::NAN, f64::INFINITY] {
        let r = m.operar(None, |m| {
            m.rotate_array(&[g], DVec3::ZERO, DVec3::Z, grau, 3)
                .map(|_| ())
        });
        assert!(
            matches!(r, Err(ErroLivre::Operacao(_))),
            "ângulo {grau}: {r:?}"
        );
        assert_eq!(serializado(&m), antes, "ângulo {grau} deixou cópia");
        assert_eq!(m.modelo().vertices.len(), vertices);
    }
}

#[test]
fn ponto_enorme_no_to_group_da_erro_de_limite_e_nao_panico() {
    // Antes do patch 16 (csg.rs, `to_group`), um ponto de coordenada enorme fazia a grade de soldagem estourar a
    // soma das células (pânico em depuração). Agora a operação termina e a porta recusa a coordenada fora do limite.
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        csg::to_group(m, &caixa(1e300, 0.0, 0.0, 0.2, 0.2, 0.2), "enorme")
    });
    assert!(matches!(r, Err(ErroLivre::ForaDoLimite { .. })), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

// ---------------------------------------------------------------------------
// Fuzz determinístico: semente fixa, entradas boas e ruins, pela porta
// ---------------------------------------------------------------------------

/// xorshift64*: pequeno, sem dependências, reproduzível.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    /// Um número: quase sempre razoável (uma chance em 12 de ser ruim: NaN, infinito, zero, negativo enorme ou 1e9).
    fn numero(&mut self, a: f64, b: f64) -> f64 {
        if self.pick(12) != 0 {
            return self.range(a, b);
        }
        match self.pick(5) {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => 0.0,
            3 => -1e300,
            _ => 1e9,
        }
    }
    fn ponto(&mut self) -> DVec3 {
        p(
            self.numero(-2.0, 2.0),
            self.numero(-2.0, 2.0),
            self.numero(-2.0, 2.0),
        )
    }
}

#[test]
fn fuzz_pela_porta_erro_deixa_o_modelo_igual_e_sucesso_passa_nas_checagens() {
    // 200 sequências de 12 passos. Em todo erro, o modelo é o mesmo (comparado pela serialização); em todo sucesso,
    // o modelo passa de novo nas checagens (`de_model`). Nenhum passo pode dar pânico (`Interno`).
    let inicio = Instant::now();
    let mut rng = Rng(0x00C0_FFEE_1A1A_0002);
    let (mut ok, mut erro) = (0usize, 0usize);
    let mut motivos: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for _ in 0..200 {
        let mut m = ModeloLivre::novo();
        // começa com duas caixas boas, para que as operações tenham o que mexer
        for k in 0..2 {
            let x = k as f64 * 0.8;
            let _ = m.operar(None, move |m| {
                csg::to_group(m, &caixa(x, 0.0, 0.0, 0.6, 0.4, 0.72), "fuzz")
            });
        }
        for _ in 0..12 {
            let antes = serializado(&m);
            let grupos: Vec<Id> = m.modelo().groups.keys().copied().collect();
            let faces: Vec<Id> = m.modelo().faces.keys().copied().collect();
            let arestas: Vec<Id> = m.modelo().edges.keys().copied().collect();
            let escolhido = |v: &Vec<Id>, rng: &mut Rng| -> Id {
                if v.is_empty() || rng.pick(10) == 0 {
                    999_999
                } else {
                    v[rng.pick(v.len())]
                }
            };
            let prazo = if rng.pick(12) == 0 {
                Some(Duration::ZERO)
            } else {
                None
            };
            let r: Result<(), ErroLivre> = match rng.pick(9) {
                0 => {
                    let (x, y, z) = (
                        rng.numero(-1.0, 1.0),
                        rng.numero(-1.0, 1.0),
                        rng.numero(-0.2, 0.2),
                    );
                    let (w, d, h) = (
                        rng.numero(0.001, 1.5),
                        rng.numero(0.001, 1.5),
                        rng.numero(0.001, 1.5),
                    );
                    m.operar(prazo, move |m| {
                        let polys = csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None);
                        csg::to_group(m, &polys, "fuzz").map(|_| ())
                    })
                }
                1 if grupos.len() >= 2 => {
                    let (a, b) = (escolhido(&grupos, &mut rng), escolhido(&grupos, &mut rng));
                    let op = ["union", "subtract", "intersect"][rng.pick(3)];
                    m.operar(prazo, move |m| csg::solid(m, op, &[a, b]).map(|_| ()))
                }
                2 => {
                    let g = escolhido(&grupos, &mut rng);
                    let (c, ax, graus) = (rng.ponto(), rng.ponto(), rng.numero(-720.0, 720.0));
                    m.operar(prazo, move |m| m.rotate(&[g], c, ax, graus).map(|_| ()))
                }
                3 => {
                    let g = escolhido(&grupos, &mut rng);
                    let (c, f) = (rng.ponto(), rng.ponto());
                    m.operar(prazo, move |m| m.scale(&[g], c, f).map(|_| ()))
                }
                4 => {
                    let f = escolhido(&faces, &mut rng);
                    let d = rng.numero(-2.0, 2.0);
                    m.operar(prazo, move |m| m.pushpull(f, d).map(|_| ()))
                }
                5 => {
                    let g = escolhido(&grupos, &mut rng);
                    let (c, ax, graus) = (rng.ponto(), rng.ponto(), rng.numero(-400.0, 400.0));
                    let n = rng.pick(6);
                    m.operar(prazo, move |m| {
                        m.rotate_array(&[g], c, ax, graus, n).map(|_| ())
                    })
                }
                6 => {
                    let e = escolhido(&arestas, &mut rng);
                    let (raio, n) = (rng.numero(0.001, 0.3), 1 + rng.pick(6));
                    let modo = [Mode::Round, Mode::Chamfer, Mode::CornerOnly][rng.pick(3)];
                    m.operar(prazo, move |m| {
                        m.round_corner(&[e], &[], raio, n, modo).map(|_| ())
                    })
                }
                7 => {
                    let t = DMat4::from_scale(p(
                        rng.numero(-3.0, 3.0),
                        rng.numero(-3.0, 3.0),
                        rng.numero(-3.0, 3.0),
                    ));
                    let g = escolhido(&grupos, &mut rng);
                    m.operar(prazo, move |m| m.transform(&[g], t).map(|_| ()))
                }
                _ => {
                    let f = escolhido(&faces, &mut rng);
                    let (d, ambos) = (rng.numero(-0.05, 0.05), rng.pick(2) == 0);
                    m.operar(prazo, move |m| m.thicken(&[f], None, d, ambos).map(|_| ()))
                }
            };
            match r {
                Ok(()) => {
                    ok += 1;
                    let copia = m.modelo().clone();
                    assert!(
                        ModeloLivre::de_model(copia).is_ok(),
                        "um sucesso não passou nas checagens"
                    );
                }
                Err(e) => {
                    erro += 1;
                    let nome = format!("{e:?}");
                    let nome = nome.split(['(', ' ', '{']).next().unwrap_or("").to_string();
                    *motivos.entry(nome).or_insert(0) += 1;
                    assert!(!matches!(e, ErroLivre::Interno(_)), "pânico do núcleo: {e}");
                    assert_eq!(serializado(&m), antes, "o erro `{e}` mexeu no modelo");
                }
            }
        }
    }
    let dt = inicio.elapsed();
    eprintln!("fuzz: {ok} passos ok, {erro} erros, nenhum pânico, em {dt:?}: {motivos:?}");
    assert!(ok > 0 && erro > 0, "o fuzz tem de exercitar sucesso e erro");
    assert!(dt < Duration::from_secs(60), "fuzz lento demais: {dt:?}");
}
