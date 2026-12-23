//! Provas do método de células (etapa 2B, parte A, rodada 1; ver `src/celulas.rs`): pares de formas na mesma face nas
//! duas ordens, divisórias desses casos, sequências aleatórias, círculo que cruza a borda e grupo bloqueado.
//!
//! Sem `geo`: a sobreposição se mede por amostras. Um ponto dentro de duas faces do mesmo plano é defeito; a soma das
//! áreas do topo não pode passar da área do contorno; e o sólido tem de fechar com o volume certo.

use glam::DVec3;
use modelo_livre::desenho::{self, ErroDesenho};
use modelo_livre::{AlvoRef, ModeloLivre};
use sketchcraft::csg;
use sketchcraft::model::{FaceColors, FaceUv, TexPlace};

const TOPO: f64 = 0.75;
const AREA_TOPO: f64 = 0.24;
const VOLUME: f64 = 0.18;

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// A caixa de referência (0,6 × 0,4 × 0,75 m), como grupo "Caixa". Devolve o modelo e o id do grupo.
fn caixa() -> (ModeloLivre, u32) {
    let base = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.4, 0.0),
        p(0.0, 0.4, 0.0),
    ];
    let polys = csg::prism(&base, p(0.0, 0.0, TOPO), None);
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |modelo| csg::to_group(modelo, &polys, "Caixa"))
        .expect("a caixa entra");
    (m, g)
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> [DVec3; 4] {
    [
        p(x0, y0, TOPO),
        p(x1, y0, TOPO),
        p(x1, y1, TOPO),
        p(x0, y1, TOPO),
    ]
}

/// Faces do topo (no plano z = TOPO, normal para cima).
fn faces_do_topo(m: &ModeloLivre) -> Vec<u32> {
    let modelo = m.modelo();
    modelo
        .faces
        .iter()
        .filter(|(id, f)| {
            (modelo.p(f.outer[0]).z - TOPO).abs() < 1e-9 && modelo.normal(**id).z > 0.9
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Soma das áreas das faces do topo (com os furos descontados).
fn area_topo(m: &ModeloLivre) -> f64 {
    faces_do_topo(m)
        .iter()
        .map(|id| m.modelo().face_area(*id))
        .sum()
}

/// Quantos pontos de uma grade dentro do topo caem em mais de uma face (zero: nada se sobrepõe).
fn sobreposicoes(m: &ModeloLivre) -> usize {
    let faces = faces_do_topo(m);
    let mut ruins = 0;
    for i in 0..30 {
        for j in 0..20 {
            let x = 0.6 * (i as f64 + 0.37) / 30.0;
            let y = 0.4 * (j as f64 + 0.53) / 20.0;
            let q = p(x, y, TOPO);
            let dentro = faces.iter().filter(|f| m.modelo().contains(**f, q)).count();
            if dentro > 1 {
                ruins += 1;
            }
        }
    }
    ruins
}

fn volume(m: &ModeloLivre, g: u32) -> f64 {
    let mut c = m.modelo().clone();
    csg::solid_info(&mut c, g).expect("volume do grupo")
}

/// As três provas de um estado sem defeito, para um topo que fica todo coberto por faces.
fn conferir_topo_inteiro(m: &ModeloLivre, g: u32, quadro: &str) {
    assert!(m.modelo().everything_is_solid(), "{quadro}: o sólido abriu");
    assert!(
        (volume(m, g) - VOLUME).abs() < 1e-9,
        "{quadro}: volume {}",
        volume(m, g)
    );
    assert_eq!(sobreposicoes(m), 0, "{quadro}: faces sobrepostas");
    assert!(
        (area_topo(m) - AREA_TOPO).abs() < 1e-9,
        "{quadro}: a soma das áreas do topo é {}",
        area_topo(m)
    );
}

// ---------------------------------------------------------------------------
// Pares de formas na mesma face, nas duas ordens
// ---------------------------------------------------------------------------

/// Uma forma do par: retângulo (cantos) ou círculo (centro, raio, lados).
#[derive(Clone, Copy, Debug)]
enum Forma {
    Ret([f64; 4]),
    Circ(f64, f64, f64, usize),
}

fn desenha(m: &mut ModeloLivre, g: u32, f: Forma) -> Result<(), ErroDesenho> {
    match f {
        Forma::Ret(c) => {
            desenho::desenhar_retangulo(m, Some(g), rect(c[0], c[1], c[2], c[3]), None).map(|_| ())
        }
        Forma::Circ(x, y, r, n) => desenho::desenhar_circulo(
            m,
            Some(g),
            p(x, y, TOPO),
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 0.0),
            r,
            n,
            None,
        )
        .map(|_| ()),
    }
}

/// Os pares da revisão (achados 1 e 2), e os de `sonda_b`.
fn pares() -> Vec<(&'static str, Forma, Forma)> {
    vec![
        (
            "vizinhos com lado comum inteiro",
            Forma::Ret([0.1, 0.1, 0.3, 0.3]),
            Forma::Ret([0.3, 0.1, 0.5, 0.3]),
        ),
        (
            "vizinhos com lado comum parcial",
            Forma::Ret([0.1, 0.1, 0.3, 0.3]),
            Forma::Ret([0.3, 0.15, 0.5, 0.35]),
        ),
        (
            "cruz",
            Forma::Ret([0.1, 0.15, 0.5, 0.25]),
            Forma::Ret([0.2, 0.05, 0.3, 0.35]),
        ),
        (
            "dentro com lado comum",
            Forma::Ret([0.1, 0.1, 0.5, 0.3]),
            Forma::Ret([0.2, 0.1, 0.4, 0.25]),
        ),
        (
            "dentro com canto comum",
            Forma::Ret([0.1, 0.1, 0.5, 0.3]),
            Forma::Ret([0.1, 0.1, 0.3, 0.2]),
        ),
        (
            "círculo com retângulo",
            Forma::Ret([0.1, 0.1, 0.3, 0.3]),
            Forma::Circ(0.3, 0.2, 0.08, 24),
        ),
        (
            "dois retângulos que se cruzam no canto",
            Forma::Ret([0.1, 0.1, 0.3, 0.25]),
            Forma::Ret([0.2, 0.2, 0.45, 0.35]),
        ),
        (
            "retângulo na borda com outro cruzando",
            Forma::Ret([0.2, 0.0, 0.4, 0.2]),
            Forma::Ret([0.3, 0.1, 0.5, 0.3]),
        ),
        (
            "retângulos de 1 mm cruzados (cruzamento relativo)",
            Forma::Ret([0.3, 0.2, 0.3008, 0.2008]),
            Forma::Ret([0.3004, 0.2004, 0.3012, 0.2012]),
        ),
        (
            "retângulos que tocam a borda (item 5 da revisão)",
            Forma::Ret([0.1, 0.25, 0.25, 0.4]),
            Forma::Ret([0.15, 0.0, 0.45, 0.1]),
        ),
        (
            "outro par que tocava a borda (item 5)",
            Forma::Ret([0.1, 0.0, 0.35, 0.25]),
            Forma::Ret([0.25, 0.1, 0.45, 0.4]),
        ),
    ]
}

#[test]
fn pares_na_mesma_face_nas_duas_ordens_fecham_o_solido_sem_sobrepor() {
    for (nome, a, b) in pares() {
        for (ordem, (primeira, segunda)) in [("ordem 1", (a, b)), ("ordem 2", (b, a))] {
            let (mut m, g) = caixa();
            desenha(&mut m, g, primeira).unwrap_or_else(|e| panic!("{nome} ({ordem}): {e}"));
            desenha(&mut m, g, segunda).unwrap_or_else(|e| panic!("{nome} ({ordem}): {e}"));
            conferir_topo_inteiro(&m, g, &format!("{nome} ({ordem})"));
        }
    }
}

#[test]
fn apagar_cada_divisoria_desses_pares_nunca_some_o_topo() {
    for (nome, a, b) in pares() {
        let (mut m, g) = caixa();
        desenha(&mut m, g, a).expect("primeira forma");
        desenha(&mut m, g, b).expect("segunda forma");
        let divisorias: Vec<u32> = m
            .modelo()
            .edges
            .iter()
            .filter(|(_, e)| {
                let fs = m.modelo().faces_using_edge(e.a, e.b);
                fs.len() == 2 && fs.iter().all(|f| m.modelo().normal(*f).z > 0.999)
            })
            .map(|(id, _)| *id)
            .collect();
        for e in divisorias {
            if !m.modelo().edges.contains_key(&e) {
                continue;
            }
            desenho::apagar(&mut m, &[AlvoRef::Aresta(e)], None)
                .unwrap_or_else(|err| panic!("{nome}: apagar a divisória: {err}"));
            assert!(
                !faces_do_topo(&m).is_empty(),
                "{nome}: o topo sumiu ao apagar a divisória {e}"
            );
            conferir_topo_inteiro(&m, g, &format!("{nome}, apagada a divisória {e}"));
        }
    }
}

// ---------------------------------------------------------------------------
// Sequências aleatórias
// ---------------------------------------------------------------------------

/// Gerador de números (xorshift), para as sequências.
struct Sorteio(u64);

impl Sorteio {
    fn proximo(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn ate(&mut self, n: u64) -> u64 {
        self.proximo() % n
    }
    fn metro(&mut self, ate: f64, passo: Option<f64>) -> f64 {
        let x = (self.proximo() % 1_000_000) as f64 / 1_000_000.0 * ate;
        match passo {
            Some(s) => (x / s).round() * s,
            None => x,
        }
    }
}

/// Uma forma sorteada, inteira dentro do topo (sem tocar a borda): sem isso, a caixa deixa de ser sólida por desenho
/// que sai dela, e a prova do sólido não se aplica.
fn forma_dentro(r: &mut Sorteio, grade: bool) -> Forma {
    let passo = if grade { Some(0.05) } else { None };
    if r.ate(3) == 0 {
        let (x, y) = (0.1 + r.metro(0.4, passo), 0.1 + r.metro(0.2, passo));
        Forma::Circ(x, y, 0.02 + r.metro(0.05, None), 3 + r.ate(20) as usize)
    } else {
        let x0 = 0.05 + r.metro(0.4, passo);
        let y0 = 0.05 + r.metro(0.2, passo);
        let w = 0.02 + r.metro(0.3, passo);
        let h = 0.02 + r.metro(0.2, passo);
        let x1 = (x0 + w).min(0.55);
        let y1 = (y0 + h).min(0.35);
        if x1 - x0 < 0.011 || y1 - y0 < 0.011 {
            return Forma::Ret([0.2, 0.2, 0.3, 0.3]);
        }
        Forma::Ret([x0, y0, x1, y1])
    }
}

#[test]
fn sequencia_aleatoria_dentro_do_topo_fecha_o_solido_a_cada_passo() {
    for (semente, grade) in [(7u64, true), (11, false), (23, true), (31, false)] {
        let mut r = Sorteio(semente.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..6 {
            let (mut m, g) = caixa();
            let mut passos = Vec::new();
            for _ in 0..5 {
                let f = forma_dentro(&mut r, grade);
                passos.push(f);
                // a recusa é possível (face estreita demais), e não muda nada: o modelo segue sólido
                let antes = m.modelo().clone();
                match desenha(&mut m, g, f) {
                    Ok(()) => {}
                    Err(_) => assert_eq!(
                        serde_json::to_string(&antes).unwrap(),
                        serde_json::to_string(m.modelo()).unwrap(),
                        "recusa mudou o modelo"
                    ),
                }
                assert_eq!(
                    sobreposicoes(&m),
                    0,
                    "semente {semente}, passos {passos:?}: faces sobrepostas"
                );
                assert!(
                    m.modelo().everything_is_solid(),
                    "semente {semente}, passos {passos:?}: o sólido abriu"
                );
                assert!(
                    (volume(&m, g) - VOLUME).abs() < 1e-9,
                    "semente {semente}, passos {passos:?}: volume {}",
                    volume(&m, g)
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Círculo que cruza a borda, e grupo bloqueado
// ---------------------------------------------------------------------------

/// As arestas do círculo: lados do polígono, com as duas pontas a `raio` do centro e o meio a menos de 2% de distância
/// do lado (a de uma corda da caixa, entre dois cruzamentos, tem o meio longe do círculo e não entra).
fn arestas_do_circulo(m: &ModeloLivre, centro: DVec3, raio: f64) -> Vec<u32> {
    let modelo = m.modelo();
    modelo
        .edges
        .iter()
        .filter(|(_, e)| {
            let (a, b) = (modelo.p(e.a), modelo.p(e.b));
            let meio = (a + b) * 0.5;
            (a.distance(centro) - raio).abs() < 1e-9
                && (b.distance(centro) - raio).abs() < 1e-9
                && meio.distance(centro) > 0.98 * raio
        })
        .map(|(id, _)| *id)
        .collect()
}

#[test]
fn circulo_que_cruza_a_borda_tem_a_mesma_curva_e_apagar_uma_tira_todas() {
    let (mut m, g) = caixa();
    let centro = p(0.05, 0.2, TOPO);
    desenho::desenhar_circulo(
        &mut m,
        Some(g),
        centro,
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.1,
        24,
        None,
    )
    .expect("círculo que sai pela borda");
    let arestas = arestas_do_circulo(&m, centro, 0.1);
    assert!(
        arestas.len() >= 24,
        "o círculo tem {} arestas",
        arestas.len()
    );
    let curvas: std::collections::BTreeSet<Option<u32>> = arestas
        .iter()
        .map(|id| m.modelo().edges[id].curve)
        .collect();
    assert_eq!(
        curvas.len(),
        1,
        "as arestas do círculo têm curvas diferentes: {curvas:?}"
    );
    assert!(
        curvas.iter().next().unwrap().is_some(),
        "o círculo não tem curva"
    );
    // só as arestas do círculo têm curva: a aresta da caixa que a borda partiu não ganha
    let so_do_circulo = m
        .modelo()
        .edges
        .iter()
        .all(|(id, e)| e.curve.is_none() || arestas.contains(id));
    assert!(
        so_do_circulo,
        "uma aresta que não é do círculo ganhou curva"
    );
    desenho::apagar(&mut m, &[AlvoRef::Aresta(arestas[0])], None).expect("apaga uma");
    assert!(
        arestas_do_circulo(&m, centro, 0.1).is_empty(),
        "sobrou aresta do círculo"
    );
    assert!(m.modelo().everything_is_solid());
}

#[test]
fn grupo_bloqueado_recusa_desenhar_e_apagar_com_a_mesma_frase_sem_mudar_nada() {
    let (mut m, g) = caixa();
    m.operar(None, |modelo| {
        if let Some(grupo) = modelo.groups.get_mut(&g) {
            grupo.locked = true;
        }
        Ok(())
    })
    .expect("bloqueia");
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let e = desenho::desenhar_linha(&mut m, Some(g), p(0.1, 0.1, TOPO), p(0.5, 0.3, TOPO), None)
        .unwrap_err();
    assert!(e.to_string().contains("o grupo está bloqueado"), "{e}");
    let topo = faces_do_topo(&m);
    let e = desenho::apagar(&mut m, &[AlvoRef::Face(topo[0])], None).unwrap_err();
    assert!(e.to_string().contains("o grupo está bloqueado"), "{e}");
    assert_eq!(
        antes,
        serde_json::to_string(m.modelo()).unwrap(),
        "o modelo mudou"
    );
}

// ---------------------------------------------------------------------------
// Regras do método de células sem prova antes (rodada 2, item 1c)
// ---------------------------------------------------------------------------

/// Faces do plano horizontal z = `z` (normal para cima), e a área delas.
fn faces_no_plano(m: &ModeloLivre, z: f64) -> Vec<u32> {
    let modelo = m.modelo();
    modelo
        .faces
        .iter()
        .filter(|(id, f)| {
            (modelo.p(f.outer[0]).z - z).abs() < 1e-9 && modelo.normal(**id).z.abs() > 0.9
        })
        .map(|(id, _)| *id)
        .collect()
}

#[test]
fn a_maior_celula_fica_com_o_id_da_face_antiga() {
    // Corda x = 0,1 de borda a borda do topo (0,6 × 0,4): parte em 0,1 × 0,4 = 0,04 m² e 0,5 × 0,4 = 0,2 m².
    // A maior (0,2 m²) fica com o id do topo antigo; a menor é face nova.
    let (mut m, g) = caixa();
    let velho = faces_do_topo(&m)[0];
    desenho::desenhar_linha(&mut m, Some(g), p(0.1, 0.0, TOPO), p(0.1, 0.4, TOPO), None)
        .expect("corda do topo");
    let topo = faces_do_topo(&m);
    assert_eq!(topo.len(), 2, "a corda parte o topo em duas faces");
    assert!(
        m.modelo().faces.contains_key(&velho),
        "a maior célula perdeu o id antigo"
    );
    assert!(
        (m.modelo().face_area(velho) - 0.2).abs() < 1e-12,
        "a face de id antigo é a de 0,2 m²"
    );
    let novo = topo
        .iter()
        .find(|f| **f != velho)
        .copied()
        .expect("a outra face");
    assert!(
        (m.modelo().face_area(novo) - 0.04).abs() < 1e-12,
        "a menor é a face nova de 0,04 m²"
    );
}

#[test]
fn material_grupo_visibilidade_e_rotulo_passam_para_as_duas_metades() {
    // O topo tem material, está oculto e leva um rótulo (`tex`). A corda x = 0,1 o parte; as duas metades herdam
    // os quatro campos, e o grupo continua o da caixa.
    let (mut m, g) = caixa();
    let velho = faces_do_topo(&m)[0];
    let rotulo = TexPlace {
        material: "Carvalho".into(),
        u: [1.0, 0.0, 0.0],
        v: [0.0, 1.0, 0.0],
        origin: [0.0, 0.0, TOPO],
    };
    m.operar(None, |modelo| {
        modelo
            .materials
            .insert("Carvalho".into(), Default::default());
        let f = modelo.faces.get_mut(&velho).expect("o topo");
        f.material = Some("Carvalho".into());
        f.hidden = true;
        f.tex = Some(rotulo.clone());
        Ok(())
    })
    .expect("o topo ganha material, visibilidade e rótulo");
    desenho::desenhar_linha(&mut m, Some(g), p(0.1, 0.0, TOPO), p(0.1, 0.4, TOPO), None)
        .expect("corda do topo");
    let topo = faces_do_topo(&m);
    assert_eq!(topo.len(), 2);
    for f in topo {
        let face = &m.modelo().faces[&f];
        assert_eq!(face.material.as_deref(), Some("Carvalho"), "material");
        assert!(face.hidden, "visibilidade");
        assert_eq!(face.group, Some(g), "grupo");
        assert_eq!(face.tex.as_ref(), Some(&rotulo), "rótulo");
    }
}

#[test]
fn celula_vazia_sem_aresta_do_traco_nao_ressuscita() {
    // Um quadrado solto (0,1 m) em z = 1, com a face apagada: ficam as quatro arestas, um laço sem face. Uma linha
    // que entra no laço e sai por um lado não tem lado no contorno do laço: o laço não pode virar face de novo.
    let mut m = ModeloLivre::novo();
    let quadrado = [
        p(0.0, 0.0, 1.0),
        p(0.1, 0.0, 1.0),
        p(0.1, 0.1, 1.0),
        p(0.0, 0.1, 1.0),
    ];
    let f = desenho::desenhar_retangulo(&mut m, None, quadrado, None).expect("quadrado solto");
    desenho::apagar(&mut m, &[AlvoRef::Face(f.faces[0])], None).expect("apaga a face");
    assert!(
        faces_no_plano(&m, 1.0).is_empty(),
        "sem face depois de apagar"
    );
    desenho::desenhar_linha(&mut m, None, p(0.05, 0.05, 1.0), p(0.5, 0.05, 1.0), None)
        .expect("linha que entra no laço");
    assert!(
        faces_no_plano(&m, 1.0).is_empty(),
        "o laço vazio não ganhou face"
    );
}

#[test]
fn face_que_nao_e_tocada_fica_com_id_uv_e_cor_por_vertice() {
    // Duas metades do topo (corda x = 0,3). A da direita recebe uv e cor por vértice; um retângulo dentro da
    // da esquerda não a toca: ela continua com o mesmo id, o mesmo uv e as mesmas cores.
    let (mut m, g) = caixa();
    desenho::desenhar_linha(&mut m, Some(g), p(0.3, 0.0, TOPO), p(0.3, 0.4, TOPO), None)
        .expect("corda");
    let direita = faces_do_topo(&m)
        .into_iter()
        .find(|f| m.modelo().center(*f).x > 0.3)
        .expect("metade da direita");
    m.operar(None, |modelo| {
        let f = modelo.faces.get_mut(&direita).expect("a metade");
        f.uv = Some(FaceUv {
            outer: vec![[0.1, 0.2], [0.3, 0.4], [0.5, 0.6], [0.7, 0.8]],
            holes: vec![],
        });
        f.vcol = Some(FaceColors {
            outer: vec![[1.0, 0.0, 0.0, 1.0]; 4],
            holes: vec![],
        });
        Ok(())
    })
    .expect("uv e cor");
    let antes = m.modelo().faces[&direita].clone();
    desenho::desenhar_retangulo(&mut m, Some(g), rect(0.05, 0.05, 0.15, 0.15), None)
        .expect("retângulo dentro da metade da esquerda");
    assert_eq!(
        m.modelo().faces.get(&direita),
        Some(&antes),
        "a metade não tocada mudou"
    );
}

#[test]
fn planos_das_faces_que_tem_lado_do_contorno_partem_a_face_de_baixo() {
    // Retângulo em pé (plano x = 0,3) cujo lado de baixo está sobre o topo, de borda a borda: o plano do topo
    // (dono desse lado) entra na lista, e o topo parte em duas faces de 0,12 m² = 0,24 m² no total.
    let (mut m, g) = caixa();
    let em_pe = [
        p(0.3, 0.0, TOPO),
        p(0.3, 0.4, TOPO),
        p(0.3, 0.4, TOPO + 0.1),
        p(0.3, 0.0, TOPO + 0.1),
    ];
    desenho::desenhar_retangulo(&mut m, Some(g), em_pe, None).expect("retângulo em pé");
    assert_eq!(
        faces_do_topo(&m).len(),
        2,
        "o topo partiu pelo lado de baixo"
    );
    assert!(
        (area_topo(&m) - AREA_TOPO).abs() < 1e-9,
        "o topo não ganhou nem perdeu área"
    );
}
