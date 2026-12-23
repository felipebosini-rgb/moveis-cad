//! Testes do desenho e do apagar no modelo livre (etapa 2B, parte A), pela porta pública. Os números esperados saem
//! de conta feita à mão, no comentário de cada teste. A caixa de referência tem 0,60 × 0,40 × 0,75 m, no grupo
//! "Caixa"; o topo é a face de z = 0,75 m. Volume da caixa: 0,60 × 0,40 × 0,75 = 0,18 m³.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::{DMat4, DQuat, DVec3};
use modelo_livre::alvos::AlvosLivres;
use modelo_livre::desenho::{self, ErroDesenho, PontoDeGrupo, contexto_do_desenho};
use modelo_livre::{AlvoRef, ErroLivre, ModeloLivre, de_geometria, para_geometria, verificar};
use sketchcraft::csg::{self, Poly};
use sketchcraft::fix::FixScope;
use sketchcraft::model::{Definition, Instance, Model};

const TOPO: f64 = 0.75;
const VOLUME_CAIXA: f64 = 0.18;

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn retangulo(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + h, z),
        p(x, y + h, z),
    ]
}

fn caixa_em(x: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&retangulo(x, 0.0, w, d, 0.0), p(0.0, 0.0, h), None)
}

/// A caixa de referência, como grupo "Caixa". Devolve o modelo e o id do grupo.
fn com_caixa() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |modelo| {
            csg::to_group(modelo, &caixa_em(0.0, 0.6, 0.4, TOPO), "Caixa")
        })
        .expect("a caixa entra");
    (m, g)
}

/// Um ponto para escolher o grupo: o alvo (se a captura pegou um) e o ponto.
fn ponto(alvo: Option<AlvoRef>, ponto: DVec3) -> PontoDeGrupo {
    PontoDeGrupo { alvo, ponto }
}

/// Um ponto longe de tudo (as caixas dos testes cabem em 0,6 m): só o alvo decide.
fn longe() -> DVec3 {
    p(9.0, 9.0, 9.0)
}

fn texto(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("o modelo se escreve")
}

/// Volume do grupo, em m³ (o núcleo calcula; a conta à mão está em cada teste).
fn volume(m: &ModeloLivre, g: u32) -> f64 {
    let mut c = m.modelo().clone();
    csg::solid_info(&mut c, g).expect("volume do grupo")
}

/// Área das faces do topo (normal para cima, no plano z).
fn area_no_plano(m: &ModeloLivre, z: f64) -> f64 {
    let modelo = m.modelo();
    modelo
        .faces
        .keys()
        .filter(|id| {
            let n = modelo.normal(**id);
            let altura = modelo.p(modelo.faces[*id].outer[0]).z;
            n.z > 0.999 && (altura - z).abs() < 1e-9
        })
        .map(|id| modelo.face_area(*id))
        .sum()
}

fn faces_do_topo(m: &ModeloLivre) -> Vec<u32> {
    let modelo = m.modelo();
    modelo
        .faces
        .keys()
        .filter(|id| {
            let n = modelo.normal(**id);
            n.z > 0.999 && (modelo.p(modelo.faces[*id].outer[0]).z - TOPO).abs() < 1e-9
        })
        .copied()
        .collect()
}

/// A aresta cujas pontas são `a` e `b` (em qualquer ordem), se existe.
fn aresta_entre(m: &ModeloLivre, a: DVec3, b: DVec3) -> Option<u32> {
    let modelo = m.modelo();
    modelo
        .edges
        .iter()
        .find(|(_, e)| {
            let (pa, pb) = (modelo.p(e.a), modelo.p(e.b));
            (pa.distance(a) < 1e-9 && pb.distance(b) < 1e-9)
                || (pa.distance(b) < 1e-9 && pb.distance(a) < 1e-9)
        })
        .map(|(id, _)| *id)
}

/// Os lados (pares de vértices consecutivos, fechando o laço) de um laço de face.
fn pairs_do_laco(laco: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    (0..laco.len()).map(move |i| (laco[i], laco[(i + 1) % laco.len()]))
}

/// Ida e volta pelo formato do projeto: o que sai é o que entra, sem reparo.
fn ida_e_volta(m: &ModeloLivre) {
    let geometria = para_geometria(m).expect("a geometria se grava");
    let (de, reparos) = de_geometria(&geometria).expect("a geometria se lê");
    assert!(reparos.is_empty(), "a ida e volta reparou: {reparos:?}");
    assert_eq!(texto(&de), texto(m), "a ida e volta mudou o modelo");
}

fn sem_erro_de_nucleo_interno(e: &ErroDesenho) {
    assert!(
        !matches!(e, ErroDesenho::Nucleo(ErroLivre::Interno(_))),
        "pânico dentro da operação: {e:?}"
    );
}

// ---------------------------------------------------------------------------
// Linha: a face que a linha fecha, o contorno longo, a borda a borda e o cruzamento
// ---------------------------------------------------------------------------

#[test]
fn quatro_linhas_fazem_uma_face_com_a_area_certa() {
    // quadrado de 0,30 × 0,20 m: área 0,30 × 0,20 = 0,06 m²
    let mut m = ModeloLivre::novo();
    let cantos = [
        p(0.0, 0.0, 0.0),
        p(0.3, 0.0, 0.0),
        p(0.3, 0.2, 0.0),
        p(0.0, 0.2, 0.0),
    ];
    let mut ultimo = None;
    for i in 0..4 {
        ultimo = Some(
            desenho::desenhar_linha(&mut m, None, cantos[i], cantos[(i + 1) % 4], None)
                .expect("linha"),
        );
    }
    let ultimo = ultimo.expect("quatro linhas");
    assert_eq!(m.modelo().faces.len(), 1, "as quatro linhas fazem uma face");
    assert_eq!(ultimo.faces.len(), 1, "a quarta linha é a que nasce a face");
    assert!(ultimo.mudou);
    let area = m.modelo().face_area(ultimo.faces[0]);
    assert!((area - 0.06).abs() < 1e-12, "área {area}, esperado 0,06 m²");
    ida_e_volta(&m);
}

#[test]
fn triangulo_de_tres_linhas_tem_a_area_da_base_vezes_altura_sobre_dois() {
    // base 0,40 m, altura 0,30 m: área ½ × 0,40 × 0,30 = 0,06 m²
    let mut m = ModeloLivre::novo();
    let cantos = [p(0.0, 0.0, 0.0), p(0.4, 0.0, 0.0), p(0.0, 0.3, 0.0)];
    for i in 0..3 {
        desenho::desenhar_linha(&mut m, None, cantos[i], cantos[(i + 1) % 3], None).expect("linha");
    }
    assert_eq!(m.modelo().faces.len(), 1);
    let id = *m.modelo().faces.keys().next().expect("a face");
    let area = m.modelo().face_area(id);
    assert!((area - 0.06).abs() < 1e-12, "área {area}, esperado 0,06 m²");
    ida_e_volta(&m);
}

#[test]
fn contorno_de_20_lados_linha_a_linha_fecha_com_a_area_certa() {
    // polígono regular de 20 lados, raio 0,5 m: área ½ × n × r² × sen(2π/n) = ½ × 20 × 0,25 × sen 18° = 0,7725425 m².
    // O núcleo só acha contorno de até 14 arestas; o último lado tem de fechar pela cadeia (desenho.rs).
    let n = 20;
    let pontos: Vec<DVec3> = (0..n)
        .map(|k| {
            let t = std::f64::consts::TAU * k as f64 / n as f64;
            p(0.5 * t.cos(), 0.5 * t.sin(), 0.0)
        })
        .collect();
    let mut m = ModeloLivre::novo();
    let mut ultimo = None;
    for k in 0..n {
        ultimo = Some(
            desenho::desenhar_linha(&mut m, None, pontos[k], pontos[(k + 1) % n], None)
                .expect("lado"),
        );
    }
    assert_eq!(
        m.modelo().faces.len(),
        1,
        "o contorno de 20 lados fecha uma face"
    );
    let f = ultimo.expect("vinte lados").faces;
    assert_eq!(f.len(), 1, "o último lado é o que fecha a face");
    let area = m.modelo().face_area(f[0]);
    let esperado = 0.5 * 20.0 * 0.25 * (std::f64::consts::TAU / 20.0).sin();
    assert!(
        (area - esperado).abs() < 1e-9,
        "área {area}, esperado {esperado}"
    );
    ida_e_volta(&m);
}

#[test]
fn linha_de_borda_a_borda_no_topo_parte_em_duas_e_a_caixa_segue_solida() {
    let (mut m, g) = com_caixa();
    assert_eq!(m.modelo().faces.len(), 6);
    let d = desenho::desenhar_linha(&mut m, Some(g), p(0.0, 0.2, TOPO), p(0.6, 0.2, TOPO), None)
        .expect("linha");
    // o topo (1 face) vira duas; a linha nasce como 1 face nova e as arestas nascidas são as da divisão
    assert_eq!(m.modelo().faces.len(), 7, "o topo partido em duas faces");
    assert_eq!(d.faces.len(), 1);
    assert!(d.mudou);
    assert!(
        m.modelo().everything_is_solid(),
        "a caixa deixou de ser sólido fechado"
    );
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12, "volume mudou");
    assert!(
        (area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9,
        "a área do topo mudou"
    );
    ida_e_volta(&m);
}

#[test]
fn caminho_de_duas_linhas_de_borda_a_borda_parte_o_topo_e_segue_solido() {
    // P na borda esquerda, M no meio, Q na borda direita: o topo fica com duas partes
    let (mut m, g) = com_caixa();
    desenho::desenhar_linha(&mut m, Some(g), p(0.0, 0.1, TOPO), p(0.3, 0.25, TOPO), None)
        .expect("primeira");
    assert_eq!(
        m.modelo().faces.len(),
        6,
        "uma linha que termina no meio não faz face"
    );
    desenho::desenhar_linha(&mut m, Some(g), p(0.3, 0.25, TOPO), p(0.6, 0.1, TOPO), None)
        .expect("segunda");
    assert_eq!(
        m.modelo().faces.len(),
        7,
        "o caminho de duas linhas parte o topo em duas"
    );
    assert!(m.modelo().everything_is_solid());
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
    assert!((area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9);
    ida_e_volta(&m);
}

#[test]
fn caminho_de_tres_linhas_de_borda_a_borda_parte_o_topo_e_segue_solido() {
    let (mut m, g) = com_caixa();
    desenho::desenhar_linha(&mut m, Some(g), p(0.0, 0.1, TOPO), p(0.2, 0.25, TOPO), None)
        .expect("1");
    desenho::desenhar_linha(
        &mut m,
        Some(g),
        p(0.2, 0.25, TOPO),
        p(0.4, 0.25, TOPO),
        None,
    )
    .expect("2");
    assert_eq!(m.modelo().faces.len(), 6);
    desenho::desenhar_linha(&mut m, Some(g), p(0.4, 0.25, TOPO), p(0.6, 0.1, TOPO), None)
        .expect("3");
    assert_eq!(
        m.modelo().faces.len(),
        7,
        "o caminho de três linhas parte o topo em duas"
    );
    assert!(m.modelo().everything_is_solid());
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
    ida_e_volta(&m);
}

#[test]
fn linha_que_cruza_outra_parte_as_duas() {
    // horizontal de 0,4 m; a vertical a cruza no meio. Cada uma fica com duas arestas: 4 no total.
    let mut m = ModeloLivre::novo();
    desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.0), p(0.4, 0.0, 0.0), None)
        .expect("horizontal");
    assert_eq!(m.modelo().edges.len(), 1);
    desenho::desenhar_linha(&mut m, None, p(0.2, -0.2, 0.0), p(0.2, 0.2, 0.0), None)
        .expect("vertical");
    assert_eq!(
        m.modelo().edges.len(),
        4,
        "as duas linhas partidas no cruzamento"
    );
    assert!(aresta_entre(&m, p(0.0, 0.0, 0.0), p(0.2, 0.0, 0.0)).is_some());
    assert!(aresta_entre(&m, p(0.2, 0.0, 0.0), p(0.4, 0.0, 0.0)).is_some());
    assert!(aresta_entre(&m, p(0.2, -0.2, 0.0), p(0.2, 0.0, 0.0)).is_some());
    assert!(aresta_entre(&m, p(0.2, 0.0, 0.0), p(0.2, 0.2, 0.0)).is_some());
    ida_e_volta(&m);
}

#[test]
fn linha_colinear_com_aresta_existente_para_nos_vertices_dela_e_nao_se_sobrepoe() {
    // uma aresta já existe de (0,2; 0; 0) a (0,3; 0; 0), no eixo x. A linha de 0 a 0,4 m passa pelos dois vértices
    // dela, que são colineares e não cruzam a linha (o núcleo não corta colineares): sem o corte nos vértices do
    // grupo, sobraria uma aresta de 0 a 0,4 por cima da existente. Com o corte: três arestas, uma por trecho.
    let mut m = ModeloLivre::novo();
    desenho::desenhar_linha(&mut m, None, p(0.2, 0.0, 0.0), p(0.3, 0.0, 0.0), None)
        .expect("existente");
    desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.0), p(0.4, 0.0, 0.0), None)
        .expect("horizontal");
    assert!(
        aresta_entre(&m, p(0.0, 0.0, 0.0), p(0.4, 0.0, 0.0)).is_none(),
        "a linha cobriu a aresta existente"
    );
    assert_eq!(
        m.modelo().edges.len(),
        3,
        "três trechos, a existente não se repete"
    );
    assert!(aresta_entre(&m, p(0.0, 0.0, 0.0), p(0.2, 0.0, 0.0)).is_some());
    assert!(aresta_entre(&m, p(0.2, 0.0, 0.0), p(0.3, 0.0, 0.0)).is_some());
    assert!(aresta_entre(&m, p(0.3, 0.0, 0.0), p(0.4, 0.0, 0.0)).is_some());
    ida_e_volta(&m);
}

#[test]
fn caminho_de_16_linhas_com_pontas_na_borda_fecha_pela_cadeia_e_parte_o_topo() {
    // Ziguezague de 15 pontos dentro do topo, de P na borda esquerda a Q na borda direita: 16 linhas. O núcleo só
    // acha contorno de até 14 arestas, então a última linha não fecha a face sozinha; a cadeia de arestas soltas
    // (P … Q) com o contorno externo do topo fecha, e o topo fica em duas partes, sem sobra, com volume certo.
    let (mut m, g) = com_caixa();
    let mut pontos = vec![p(0.0, 0.2, TOPO)];
    for k in 1..16 {
        let x = 0.6 * k as f64 / 16.0;
        let y = if k % 2 == 1 { 0.32 } else { 0.08 };
        pontos.push(p(x, y, TOPO));
    }
    pontos.push(p(0.6, 0.2, TOPO));
    for w in pontos.windows(2) {
        desenho::desenhar_linha(&mut m, Some(g), w[0], w[1], None).expect("trecho");
    }
    assert_eq!(
        m.modelo().faces.len(),
        7,
        "a cadeia partiu o topo em duas faces"
    );
    assert!((area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9);
    assert!(m.modelo().everything_is_solid());
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
    ida_e_volta(&m);
}

#[test]
fn linha_sobre_aresta_que_ja_existe_nao_muda_nada() {
    let (mut m, g) = com_caixa();
    let antes = texto(&m);
    let d = desenho::desenhar_linha(&mut m, Some(g), p(0.0, 0.0, TOPO), p(0.6, 0.0, TOPO), None)
        .expect("linha");
    assert!(!d.mudou, "linha sobre aresta existente não mudou o modelo");
    assert!(d.arestas.is_empty() && d.faces.is_empty());
    assert_eq!(texto(&m), antes, "o modelo ficou diferente");
}

#[test]
fn apagar_o_topo_e_retracar_uma_aresta_devolve_o_topo() {
    // Apagar a face do topo deixa as doze arestas. Uma delas, de novo: o contorno de quatro arestas volta a ser face.
    let (mut m, g) = com_caixa();
    let topo = faces_do_topo(&m);
    assert_eq!(topo.len(), 1);
    desenho::apagar(&mut m, &[AlvoRef::Face(topo[0])], None).expect("apaga o topo");
    assert_eq!(m.modelo().faces.len(), 5);
    assert_eq!(m.modelo().edges.len(), 12, "apagar a face deixa as arestas");
    let d = desenho::desenhar_linha(&mut m, Some(g), p(0.0, 0.0, TOPO), p(0.6, 0.0, TOPO), None)
        .expect("retraça");
    assert!(d.mudou, "retraçar a aresta do topo tem de voltar a face");
    assert_eq!(m.modelo().faces.len(), 6);
    assert!((area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9);
    assert!(m.modelo().everything_is_solid());
}

/// Uma caixa de `w` x `d` x `h` no grupo "Caixa", com a base em z = 0. `girada`: a caixa inteira girada em torno de
/// (1; 2; 3), 0,7 rad, para as faces não ficarem alinhadas aos eixos. Devolve o modelo, o grupo e as seis faces, cada
/// uma com os quatro cantos em ordem.
fn caixa_para_diagonais(
    w: f64,
    d: f64,
    h: f64,
    girada: bool,
) -> (ModeloLivre, u32, Vec<[DVec3; 4]>) {
    let r = if girada {
        DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7)
    } else {
        DQuat::IDENTITY
    };
    let base: Vec<DVec3> = retangulo(0.0, 0.0, w, d, 0.0)
        .iter()
        .map(|q| r * *q)
        .collect();
    let altura = r * p(0.0, 0.0, h);
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |modelo| {
            csg::to_group(modelo, &csg::prism(&base, altura, None), "Caixa")
        })
        .expect("a caixa entra");
    let b = &base;
    let t: Vec<DVec3> = b.iter().map(|q| *q + altura).collect();
    let faces = vec![
        [b[0], b[1], b[2], b[3]],
        [t[0], t[1], t[2], t[3]],
        [b[0], b[1], t[1], t[0]],
        [b[1], b[2], t[2], t[1]],
        [b[2], b[3], t[3], t[2]],
        [b[3], b[0], t[0], t[3]],
    ];
    (m, g, faces)
}

#[test]
fn apagar_qualquer_diagonal_de_face_da_caixa_devolve_a_face_inteira() {
    // P1 (etapa 2C, parte A): desenhar a diagonal de uma face e apagá-la não pode apagar a face. Quatro caixas (duas
    // medidas, cada uma reta e girada), 6 faces e 2 diagonais por caixa: 48 casos. Em cada um, apagar a diagonal deixa
    // 6 faces, sólido fechado e o volume da caixa (0,6 x 0,4 x 0,75 = 0,18 m³; 0,6 x 0,6 x 0,6 = 0,216 m³). A causa
    // estava em `refazer_plano`: a amostra do centro do triângulo caía em cima da diagonal apagada.
    for (w, d, h) in [(0.6, 0.4, 0.75), (0.6, 0.6, 0.6)] {
        for girada in [false, true] {
            let (base, g, faces) = caixa_para_diagonais(w, d, h, girada);
            let volume_da_caixa = volume(&base, g);
            for (i, face) in faces.iter().enumerate() {
                for (a, b) in [(face[0], face[2]), (face[1], face[3])] {
                    let caso = format!(
                        "caixa {w}x{d}x{h} girada={girada}, face {i}, diagonal {a:?}-{b:?}"
                    );
                    let mut m = base.clone();
                    desenho::desenhar_linha(&mut m, Some(g), a, b, None)
                        .unwrap_or_else(|e| panic!("{caso}: a diagonal não entrou: {e}"));
                    let diagonal = aresta_entre(&m, a, b).expect("a diagonal existe");
                    desenho::apagar(&mut m, &[AlvoRef::Aresta(diagonal)], None)
                        .unwrap_or_else(|e| panic!("{caso}: apagar falhou: {e}"));
                    assert_eq!(m.modelo().faces.len(), 6, "{caso}: a face sumiu");
                    assert!(m.modelo().everything_is_solid(), "{caso}: a caixa abriu");
                    let v = volume(&m, g);
                    assert!(
                        (v - volume_da_caixa).abs() < 1e-9,
                        "{caso}: volume {v} em vez de {volume_da_caixa}"
                    );
                }
            }
        }
    }
}

#[test]
fn medida_exata_de_600_mm_vira_vertice_a_0_6_m_com_erro_menor_que_1e_12() {
    // 600 mm digitados viram 0,6 m (a conta é do chamador; aqui a porta recebe o 0,6 exato). O vértice nasce
    // em 0,6 m com erro menor que 1e-12 em cada eixo, na caixa, e no retângulo solto.
    let (mut m, g) = com_caixa();
    desenho::desenhar_linha(&mut m, Some(g), p(0.0, 0.2, TOPO), p(0.6, 0.2, TOPO), None)
        .expect("linha");
    let v = m
        .modelo()
        .vertices
        .values()
        .find(|v| (v.p.x - 0.6).abs() < 1e-9 && (v.p.y - 0.2).abs() < 1e-9)
        .expect("o vértice da medida");
    assert!((v.p.x - 0.6).abs() < 1e-12, "x = {}", v.p.x);
    assert!((v.p.y - 0.2).abs() < 1e-12 && (v.p.z - TOPO).abs() < 1e-12);
    let mut solto = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut solto,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.6, 0.0, 0.0),
            p(0.6, 0.3, 0.0),
            p(0.0, 0.3, 0.0),
        ],
        None,
    )
    .expect("retângulo de 600 mm");
    let x_max = solto
        .modelo()
        .vertices
        .values()
        .map(|v| v.p.x)
        .fold(f64::MIN, f64::max);
    assert!((x_max - 0.6).abs() < 1e-12, "x máximo {x_max}");
    ida_e_volta(&m);
    ida_e_volta(&solto);
}

#[test]
fn linha_menor_que_0_01_mm_e_recusada_e_o_modelo_fica() {
    let mut m = ModeloLivre::novo();
    desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.0), p(0.3, 0.0, 0.0), None).expect("linha");
    let antes = texto(&m);
    let e = desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.0), p(0.000009, 0.0, 0.0), None)
        .unwrap_err();
    assert_eq!(e, ErroDesenho::Curto);
    assert_eq!(texto(&m), antes);
}

#[test]
fn linha_com_pontos_iguais_e_recusada_como_curta() {
    let mut m = ModeloLivre::novo();
    let e = desenho::desenhar_linha(&mut m, None, p(0.1, 0.1, 0.0), p(0.1, 0.1, 0.0), None)
        .unwrap_err();
    assert_eq!(e, ErroDesenho::Curto);
    assert!(m.modelo().edges.is_empty());
}

#[test]
fn contorno_que_passa_por_fora_de_face_com_mais_de_14_arestas_fecha_a_face() {
    // Um contorno de 15 lados soltos que usa a aresta da frente da caixa (já com face) e passa por fora dela fecha
    // uma face nova: a meia circunferência (15 cordas). A área é a do polígono inscrito: 15 · ½ · r² · sen(π/15).
    let (mut m, g) = com_caixa();
    let a = p(0.0, 0.0, TOPO);
    let b = p(0.6, 0.0, TOPO);
    // caminho de fora: meia circunferência de raio 0,3 m com centro (0,3; 0), abaixo da frente (y < 0), de b até a.
    // São 15 lados soltos (b-P1 … P14-a) que não se tocam por fora e não cruzam a caixa.
    let mut pontos = vec![b];
    for k in 1..15 {
        let t = std::f64::consts::PI * k as f64 / 15.0;
        pontos.push(p(0.3 + 0.3 * t.cos(), -0.3 * t.sin(), TOPO));
    }
    pontos.push(a);
    let faces_antes = m.modelo().faces.len();
    for w in pontos.windows(2) {
        desenho::desenhar_linha(&mut m, Some(g), w[0], w[1], None).expect("lado");
    }
    assert_eq!(
        m.modelo().faces.len(),
        faces_antes + 1,
        "o contorno fechado vira uma face nova"
    );
    let r = 0.3_f64;
    let esperada = 15.0 * 0.5 * r * r * (std::f64::consts::PI / 15.0).sin();
    let (id, area) = m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.outer.len() == 16)
        .map(|(id, _)| (*id, m.modelo().face_area(*id)))
        .expect("a face da meia circunferência");
    assert!(
        (area - esperada).abs() < 1e-9,
        "área da meia circunferência: {area} em vez de {esperada} (face {id})"
    );
}

// ---------------------------------------------------------------------------
// Retângulo e círculo: dentro, na borda, no canto, atravessando, lado comum
// ---------------------------------------------------------------------------

#[test]
fn retangulo_dentro_do_topo_vira_furo_mais_face_e_segue_fechado() {
    let (mut m, g) = com_caixa();
    let d = desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.2, 0.1, TOPO),
            p(0.4, 0.1, TOPO),
            p(0.4, 0.2, TOPO),
            p(0.2, 0.2, TOPO),
        ],
        None,
    )
    .expect("retângulo");
    assert_eq!(d.faces.len(), 1, "a face nova do retângulo");
    assert!(d.mudou);
    // o topo (com o furo) e a face nova, as duas no plano do topo
    let topo = faces_do_topo(&m);
    assert_eq!(topo.len(), 2, "o topo com furo e a face nova");
    let com_furo: Vec<u32> = topo
        .iter()
        .copied()
        .filter(|f| !m.modelo().faces[f].holes.is_empty())
        .collect();
    assert_eq!(com_furo.len(), 1, "um só topo com furo");
    assert_eq!(m.modelo().faces[&com_furo[0]].holes.len(), 1);
    assert!((area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9);
    assert!(m.modelo().everything_is_solid());
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
    // 0,24 do topo − 0,02 do furo + 0,02 da face nova (0,2 × 0,1 = 0,02) = 0,24
    assert!((m.modelo().face_area(d.faces[0]) - 0.02).abs() < 1e-12);
    ida_e_volta(&m);
}

#[test]
fn retangulo_no_canto_do_topo_parte_a_face_e_segue_solido() {
    // canto (0,0) da caixa, 0,2 × 0,1 m: encosta em duas arestas do topo. A área do topo continua 0,24 m².
    let (mut m, g) = com_caixa();
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.0, 0.0, TOPO),
            p(0.2, 0.0, TOPO),
            p(0.2, 0.1, TOPO),
            p(0.0, 0.1, TOPO),
        ],
        None,
    )
    .expect("retângulo");
    assert!(m.modelo().everything_is_solid(), "o canto abriu a caixa");
    assert!((area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9);
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
    ida_e_volta(&m);
}

#[test]
fn retangulo_encostado_na_borda_parte_a_face_e_segue_solido() {
    // lado de 0,2 m sobre a aresta da frente do topo: a face é partida em duas, a caixa segue fechada
    let (mut m, g) = com_caixa();
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.2, 0.0, TOPO),
            p(0.4, 0.0, TOPO),
            p(0.4, 0.1, TOPO),
            p(0.2, 0.1, TOPO),
        ],
        None,
    )
    .expect("retângulo");
    assert_eq!(faces_do_topo(&m).len(), 2, "o topo partido em duas");
    assert!(m.modelo().everything_is_solid());
    assert!((area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9);
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
    ida_e_volta(&m);
}

#[test]
fn retangulo_que_passa_da_borda_parte_o_topo_e_a_parte_de_fora_vira_face() {
    // retângulo de x 0,5 a 0,8 e y 0,1 a 0,3 (0,3 × 0,2 = 0,06 m²). Dentro da caixa: 0,1 × 0,2 = 0,02 m²; de fora:
    // 0,2 × 0,2 = 0,04 m². Área das faces do plano do topo: 0,24 − 0,02 (o que o retângulo tirou) + 0,02 (a parte
    // de dentro, agora face própria) + 0,04 (a de fora) = 0,28 m².
    let (mut m, g) = com_caixa();
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.5, 0.1, TOPO),
            p(0.8, 0.1, TOPO),
            p(0.8, 0.3, TOPO),
            p(0.5, 0.3, TOPO),
        ],
        None,
    )
    .expect("retângulo");
    assert!(
        (area_no_plano(&m, TOPO) - 0.28).abs() < 1e-9,
        "área {}",
        area_no_plano(&m, TOPO)
    );
    ida_e_volta(&m);
}

#[test]
fn retangulos_com_lado_comum_em_planos_perpendiculares_partilham_a_aresta() {
    // A no chão (z = 0), B na parede x = 0,2 m, sobre o lado comum (0,2; 0; 0)-(0,2; 0,1; 0)
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.2, 0.0, 0.0),
            p(0.2, 0.1, 0.0),
            p(0.0, 0.1, 0.0),
        ],
        None,
    )
    .expect("A");
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.2, 0.0, 0.0),
            p(0.2, 0.1, 0.0),
            p(0.2, 0.1, 0.15),
            p(0.2, 0.0, 0.15),
        ],
        None,
    )
    .expect("B");
    assert_eq!(m.modelo().faces.len(), 2);
    // 4 + 4 arestas, uma compartilhada: 7
    assert_eq!(m.modelo().edges.len(), 7, "o lado comum é uma só aresta");
    let comum = aresta_entre(&m, p(0.2, 0.0, 0.0), p(0.2, 0.1, 0.0)).expect("a aresta comum");
    let (a, b) = {
        let e = &m.modelo().edges[&comum];
        (e.a, e.b)
    };
    let usam = m
        .modelo()
        .faces
        .values()
        .filter(|f| {
            f.loops()
                .any(|l| pairs_do_laco(l).any(|(x, y)| (x == a && y == b) || (x == b && y == a)))
        })
        .count();
    assert_eq!(usam, 2, "a aresta comum é usada pelas duas faces");
    ida_e_volta(&m);
}

#[test]
fn retangulo_repetido_nao_muda_o_modelo() {
    let (mut m, g) = com_caixa();
    let cantos = [
        p(0.2, 0.1, TOPO),
        p(0.4, 0.1, TOPO),
        p(0.4, 0.2, TOPO),
        p(0.2, 0.2, TOPO),
    ];
    desenho::desenhar_retangulo(&mut m, Some(g), cantos, None).expect("primeiro");
    let antes = texto(&m);
    let d = desenho::desenhar_retangulo(&mut m, Some(g), cantos, None).expect("segundo");
    assert!(!d.mudou);
    assert_eq!(texto(&m), antes);
}

#[test]
fn aresta_do_grupo_que_cruza_um_lado_parte_no_cruzamento_e_o_lado_passa_por_ele() {
    // Uma vertical de (0,2; -0,1) a (0,2; 0,3), solta, e um retângulo de 0,4 × 0,1 no chão, cujos lados de
    // comprimento cruzam a vertical em (0,2; 0) e (0,2; 0,1), sem vértice nesses pontos. A vertical parte nos dois
    // cruzamentos, e cada lado do retângulo ganha o vértice do cruzamento. A corda (0,2; 0)-(0,2; 0,1) corta o
    // retângulo em dois: o SketchUp faz o mesmo, e a face de cima sai em duas faces de 0,2 × 0,1 = 0,02 m² cada
    // (soma 0,04 m²). Cada uma tem 4 cantos.
    let mut m = ModeloLivre::novo();
    desenho::desenhar_linha(&mut m, None, p(0.2, -0.1, 0.0), p(0.2, 0.3, 0.0), None)
        .expect("vertical");
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.4, 0.0, 0.0),
            p(0.4, 0.1, 0.0),
            p(0.0, 0.1, 0.0),
        ],
        None,
    )
    .expect("retângulo");
    let faces: Vec<u32> = m.modelo().faces.keys().copied().collect();
    assert_eq!(
        faces.len(),
        2,
        "a corda do cruzamento corta o retângulo em duas faces"
    );
    for f in &faces {
        assert_eq!(
            m.modelo().faces[f].outer.len(),
            4,
            "cada metade tem 4 cantos"
        );
        assert!(
            (m.modelo().face_area(*f) - 0.02).abs() < 1e-12,
            "0,2 x 0,1 = 0,02 m²"
        );
    }
    let soma: f64 = faces.iter().map(|f| m.modelo().face_area(*f)).sum();
    assert!((soma - 0.04).abs() < 1e-12, "as duas metades somam 0,04 m²");
    assert!(
        aresta_entre(&m, p(0.2, -0.1, 0.0), p(0.2, 0.3, 0.0)).is_none(),
        "a vertical não partiu"
    );
    assert!(aresta_entre(&m, p(0.2, -0.1, 0.0), p(0.2, 0.0, 0.0)).is_some());
    assert!(aresta_entre(&m, p(0.2, 0.1, 0.0), p(0.2, 0.3, 0.0)).is_some());
    ida_e_volta(&m);
}

#[test]
fn vertice_ao_longo_de_um_lado_do_retangulo_entra_no_contorno() {
    // um vértice já existe em (0,2; 0; 0), na ponta de uma linha solta que sai para baixo; o retângulo de 0,4 × 0,1
    // passa por ele no meio do lado de baixo: o contorno tem 5 cantos, e a face tem os mesmos 0,04 m².
    let mut m = ModeloLivre::novo();
    desenho::desenhar_linha(&mut m, None, p(0.2, 0.0, 0.0), p(0.2, -0.1, 0.0), None)
        .expect("ponta");
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.4, 0.0, 0.0),
            p(0.4, 0.1, 0.0),
            p(0.0, 0.1, 0.0),
        ],
        None,
    )
    .expect("retângulo");
    let f = *m.modelo().faces.keys().next().expect("a face");
    assert_eq!(
        m.modelo().faces[&f].outer.len(),
        5,
        "o vértice do lado entrou no contorno"
    );
    assert!((m.modelo().face_area(f) - 0.04).abs() < 1e-12);
    ida_e_volta(&m);
}

#[test]
fn retangulo_com_lado_abaixo_de_0_01_mm_e_recusado() {
    let mut m = ModeloLivre::novo();
    let e = desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.000005, 0.0, 0.0),
            p(0.000005, 0.2, 0.0),
            p(0.0, 0.2, 0.0),
        ],
        None,
    )
    .unwrap_err();
    assert_eq!(e, ErroDesenho::Curto);
    assert!(m.modelo().faces.is_empty());
}

#[test]
fn circulo_dentro_do_topo_tem_a_area_do_poligono_e_curva_propria() {
    // círculo de raio 0,1 m com 24 lados, no topo: área do polígono ½ × 24 × 0,01 × sen(2π/24) = 0,12 × sen 15°
    let (mut m, g) = com_caixa();
    let d = desenho::desenhar_circulo(
        &mut m,
        Some(g),
        p(0.3, 0.2, TOPO),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.1,
        24,
        None,
    )
    .expect("círculo");
    assert_eq!(d.faces.len(), 1);
    let area = m.modelo().face_area(d.faces[0]);
    let esperado = 0.5 * 24.0 * 0.1 * 0.1 * (std::f64::consts::TAU / 24.0).sin();
    assert!(
        (area - esperado).abs() < 1e-12,
        "área {area}, esperado {esperado}"
    );
    // o topo com furo tem 0,24 − esperado (face_area desconta o furo); com a face do círculo, o plano soma 0,24
    let com_furo = faces_do_topo(&m)
        .into_iter()
        .find(|f| !m.modelo().faces[f].holes.is_empty())
        .expect("o topo com furo");
    assert!(
        (m.modelo().face_area(com_furo) - (0.24 - esperado)).abs() < 1e-9,
        "o topo não descontou o círculo"
    );
    assert!(
        (area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9,
        "o plano do topo não fecha em 0,24"
    );
    assert!(m.modelo().everything_is_solid());
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
    // as 24 arestas do círculo têm a mesma curva, nova; as da caixa não têm curva
    let com_curva_no_alvo = AlvosLivres::de_modelo(&m)
        .arestas
        .iter()
        .filter(|a| a.curva.is_some())
        .count();
    assert_eq!(com_curva_no_alvo, 24, "o alvo da aresta expõe a curva");
    let curvas: Vec<Option<u32>> = m.modelo().edges.values().map(|e| e.curve).collect();
    let com: Vec<u32> = curvas.iter().flatten().copied().collect();
    assert_eq!(com.len(), 24, "uma curva de 24 arestas");
    assert!(com.iter().all(|c| *c == com[0]), "todas com a mesma curva");
    assert_eq!(
        curvas.iter().filter(|c| c.is_none()).count(),
        12,
        "as doze da caixa seguem sem curva"
    );
    ida_e_volta(&m);
}

#[test]
fn circulo_na_frente_da_caixa_fica_como_furo_e_face() {
    // círculo de raio 0,1 m na face da frente (y = 0), centro (0,3; 0; 0,3)
    let (mut m, g) = com_caixa();
    let d = desenho::desenhar_circulo(
        &mut m,
        Some(g),
        p(0.3, 0.0, 0.3),
        p(0.0, 1.0, 0.0),
        p(1.0, 0.0, 0.0),
        0.1,
        16,
        None,
    )
    .expect("círculo");
    assert_eq!(d.faces.len(), 1);
    assert!(m.modelo().everything_is_solid());
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
    ida_e_volta(&m);
}

#[test]
fn circulo_com_parametros_ruins_e_recusado_como_medida() {
    let mut m = ModeloLivre::novo();
    let c = p(0.0, 0.0, 0.0);
    let z = p(0.0, 0.0, 1.0);
    let x = p(1.0, 0.0, 0.0);
    for (lados, raio, normal, u) in [
        (2usize, 0.1, z, x),
        (361, 0.1, z, x),
        (8, 0.0, z, x),
        (8, -0.1, z, x),
        (8, 0.1, DVec3::ZERO, x),
        (8, 0.1, z, z),
    ] {
        let e =
            desenho::desenhar_circulo(&mut m, None, c, normal, u, raio, lados, None).unwrap_err();
        assert!(
            matches!(e, ErroDesenho::Medida(_)),
            "{lados} lados, raio {raio}: {e:?}"
        );
    }
    assert!(m.modelo().faces.is_empty());
}

#[test]
fn circulo_com_3_e_360_lados_e_aceito() {
    let mut m = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.0, 0.0, 0.0),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.2,
        3,
        None,
    )
    .expect("3 lados");
    desenho::desenhar_circulo(
        &mut m,
        None,
        p(1.0, 0.0, 0.0),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.2,
        360,
        None,
    )
    .expect("360 lados");
    assert_eq!(m.modelo().faces.len(), 2);
}

#[test]
fn circulo_partido_por_linha_mantem_a_curva_nos_pedacos() {
    // (VENDORED, patch 21) círculo no topo, e uma linha que corta uma de suas arestas no meio: o pedaço de cada lado
    // continua na curva. Apagar uma das arestas apaga todas, inclusive os pedaços.
    let (mut m, g) = com_caixa();
    desenho::desenhar_circulo(
        &mut m,
        Some(g),
        p(0.3, 0.2, TOPO),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.1,
        24,
        None,
    )
    .expect("círculo");
    // raio a 7,5° do centro (0,3; 0,2): cruza no meio da aresta entre os vértices 0 e 1 do polígono de 24 lados.
    // Começa fora do círculo e termina dentro, sem passar por vértice.
    let (cos, sen) = (
        (std::f64::consts::PI / 24.0).cos(),
        (std::f64::consts::PI / 24.0).sin(),
    );
    let dir = p(cos, sen, 0.0);
    let centro = p(0.3, 0.2, TOPO);
    desenho::desenhar_linha(
        &mut m,
        Some(g),
        centro + dir * 0.2,
        centro + dir * 0.05,
        None,
    )
    .expect("corta");
    let com_curva = m
        .modelo()
        .edges
        .values()
        .filter(|e| e.curve.is_some())
        .count();
    assert!(
        com_curva > 24,
        "a aresta cortada deu dois pedaços com a curva ({com_curva})"
    );
    let um = m
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| e.curve.is_some())
        .map(|(id, _)| *id)
        .expect("uma aresta da curva");
    desenho::apagar(&mut m, &[AlvoRef::Aresta(um)], None).expect("apaga a curva");
    assert!(
        m.modelo().edges.values().all(|e| e.curve.is_none()),
        "sobrou pedaço da curva"
    );
}

#[test]
fn apagar_uma_aresta_do_circulo_tira_o_circulo_todo_e_o_topo_volta_inteiro() {
    let (mut m, g) = com_caixa();
    desenho::desenhar_circulo(
        &mut m,
        Some(g),
        p(0.3, 0.2, TOPO),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.1,
        24,
        None,
    )
    .expect("círculo");
    let uma = m
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| e.curve.is_some())
        .map(|(id, _)| *id)
        .expect("aresta da curva");
    let r = desenho::apagar(&mut m, &[AlvoRef::Aresta(uma)], None).expect("apaga");
    assert!(r.mudou);
    assert!(
        m.modelo().edges.values().all(|e| e.curve.is_none()),
        "sobrou aresta do círculo"
    );
    assert_eq!(
        m.modelo().faces.len(),
        6,
        "o topo voltou a ser uma face sem furo"
    );
    assert!((area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9);
    assert!(m.modelo().everything_is_solid());
    assert!((volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12);
}

// ---------------------------------------------------------------------------
// Apagar: faces, arestas, coplanares, furo aberto, divisória, instância, tudo
// ---------------------------------------------------------------------------

#[test]
fn apagar_aresta_entre_coplanares_devolve_uma_face() {
    // A e B no chão, lado a lado, 0,2 × 0,1 m cada: a aresta comum some e a face fica com 0,04 m²
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.0, 0.0, 0.0),
            p(0.2, 0.0, 0.0),
            p(0.2, 0.1, 0.0),
            p(0.0, 0.1, 0.0),
        ],
        None,
    )
    .expect("A");
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.2, 0.0, 0.0),
            p(0.4, 0.0, 0.0),
            p(0.4, 0.1, 0.0),
            p(0.2, 0.1, 0.0),
        ],
        None,
    )
    .expect("B");
    assert_eq!(m.modelo().faces.len(), 2);
    let comum = aresta_entre(&m, p(0.2, 0.0, 0.0), p(0.2, 0.1, 0.0)).expect("a aresta comum");
    let r = desenho::apagar(&mut m, &[AlvoRef::Aresta(comum)], None).expect("apaga");
    assert_eq!(m.modelo().faces.len(), 1, "duas coplanares viram uma");
    assert_eq!(r.faces.len(), 1, "uma das duas saiu na fusão");
    let f = *m.modelo().faces.keys().next().expect("a face");
    // 0,4 × 0,1 = 0,04 m² (cada uma tinha 0,02 m²)
    assert!((m.modelo().face_area(f) - 0.04).abs() < 1e-12);
    ida_e_volta(&m);
}

#[test]
fn apagar_aresta_da_caixa_tira_as_duas_faces_que_a_usam() {
    let (mut m, g) = com_caixa();
    let aresta =
        aresta_entre(&m, p(0.0, 0.0, TOPO), p(0.6, 0.0, TOPO)).expect("aresta da frente do topo");
    let r = desenho::apagar(&mut m, &[AlvoRef::Aresta(aresta)], None).expect("apaga");
    assert_eq!(r.faces.len(), 2, "o topo e a frente");
    assert_eq!(m.modelo().faces.len(), 4);
    assert!(!m.modelo().everything_is_solid());
    ida_e_volta(&m);
    let _ = g;
}

#[test]
fn apagar_face_deixa_as_arestas_no_lugar() {
    let (mut m, _) = com_caixa();
    let topo = faces_do_topo(&m);
    let r = desenho::apagar(&mut m, &[AlvoRef::Face(topo[0])], None).expect("apaga");
    assert_eq!(r.faces, vec![topo[0]]);
    assert!(r.arestas.is_empty(), "nenhuma aresta saiu");
    assert_eq!(m.modelo().faces.len(), 5);
    assert_eq!(m.modelo().edges.len(), 12);
}

#[test]
fn apagar_um_objeto_inteiro_pelos_seus_alvos_deixa_o_modelo_vazio() {
    let (mut m, _) = com_caixa();
    let alvos = AlvosLivres::de_modelo(&m);
    let mut lista: Vec<AlvoRef> = alvos.faces.iter().map(|f| AlvoRef::Face(f.id)).collect();
    lista.extend(alvos.arestas.iter().map(|a| AlvoRef::Aresta(a.id)));
    desenho::apagar(&mut m, &lista, None).expect("apaga o objeto");
    assert!(m.vazio());
    assert!(m.modelo().faces.is_empty() && m.modelo().edges.is_empty());
    ida_e_volta(&m);
}

#[test]
fn apagar_tudo_e_depois_desenhar_do_zero_de_novo() {
    let (mut m, _) = com_caixa();
    let lista: Vec<AlvoRef> = AlvosLivres::de_modelo(&m)
        .faces
        .iter()
        .map(|f| AlvoRef::Face(f.id))
        .chain(
            AlvosLivres::de_modelo(&m)
                .arestas
                .iter()
                .map(|a| AlvoRef::Aresta(a.id)),
        )
        .collect();
    desenho::apagar(&mut m, &lista, None).expect("apaga tudo");
    assert!(m.vazio());
    let d = desenho::desenhar_retangulo(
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
    .expect("de novo do zero");
    assert_eq!(d.faces.len(), 1);
    assert_eq!(m.modelo().faces.len(), 1);
}

#[test]
fn apagar_divisoria_e_uma_das_faces_deixa_so_o_que_nao_e_delas() {
    // topo partido por uma divisória (aresta de x 0,3 de y 0 a 0,4); apaga a divisória e uma das duas partes:
    // a parte que sobrou também sai, porque a aresta que a prendia sumiu (aresta apagada leva as faces que a usam)
    let (mut m, g) = com_caixa();
    desenho::desenhar_linha(&mut m, Some(g), p(0.3, 0.0, TOPO), p(0.3, 0.4, TOPO), None)
        .expect("divisória");
    assert_eq!(m.modelo().faces.len(), 7);
    let divisoria = aresta_entre(&m, p(0.3, 0.0, TOPO), p(0.3, 0.4, TOPO)).expect("a divisória");
    let topo = faces_do_topo(&m);
    assert_eq!(topo.len(), 2);
    desenho::apagar(
        &mut m,
        &[AlvoRef::Face(topo[0]), AlvoRef::Aresta(divisoria)],
        None,
    )
    .expect("apaga");
    assert!(
        faces_do_topo(&m).is_empty(),
        "as duas partes do topo saíram"
    );
    // a caixa tem 6 faces; a divisória fez 7; saíram as duas partes do topo: 5 (frente, fundo, lados e base)
    assert_eq!(m.modelo().faces.len(), 5);
}

#[test]
fn apagar_divisoria_deixa_partidas_as_arestas_da_borda_lacuna_aceita() {
    // LACUNA ACEITA (desenho.rs): apagar a divisória funde as duas partes do topo, mas as arestas da borda continuam
    // partidas no ponto da divisória. O topo fica com seis cantos, não quatro. Este teste fixa o comportamento.
    let (mut m, g) = com_caixa();
    desenho::desenhar_linha(&mut m, Some(g), p(0.3, 0.0, TOPO), p(0.3, 0.4, TOPO), None)
        .expect("divisória");
    let divisoria = aresta_entre(&m, p(0.3, 0.0, TOPO), p(0.3, 0.4, TOPO)).expect("a divisória");
    desenho::apagar(&mut m, &[AlvoRef::Aresta(divisoria)], None).expect("apaga a divisória");
    let topo = faces_do_topo(&m);
    assert_eq!(topo.len(), 1, "as duas partes se fundem");
    assert_eq!(
        m.modelo().faces[&topo[0]].outer.len(),
        6,
        "as arestas da borda ficaram partidas"
    );
    assert!((area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9);
}

#[test]
fn linha_que_liga_furo_ao_contorno_externo_nao_parte_a_face() {
    // Um retângulo no topo vira furo; apaga a face de dentro (o furo fica aberto); uma linha do canto do furo até a
    // borda esquerda não faz face nova: a fenda não divide o topo (uma face com o furo), e a linha fica solta.
    let (mut m, g) = com_caixa();
    let d = desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.2, 0.1, TOPO),
            p(0.4, 0.1, TOPO),
            p(0.4, 0.2, TOPO),
            p(0.2, 0.2, TOPO),
        ],
        None,
    )
    .expect("retângulo");
    desenho::apagar(&mut m, &[AlvoRef::Face(d.faces[0])], None).expect("apaga a face de dentro");
    assert_eq!(m.modelo().faces.len(), 6);
    desenho::desenhar_linha(&mut m, Some(g), p(0.2, 0.1, TOPO), p(0.0, 0.1, TOPO), None)
        .expect("linha");
    assert_eq!(
        m.modelo().faces.len(),
        6,
        "a linha do furo à borda não fez face"
    );
    let topo = faces_do_topo(&m);
    assert_eq!(topo.len(), 1);
    assert_eq!(
        m.modelo().faces[&topo[0]].holes.len(),
        1,
        "o furo continua aberto"
    );
    assert!(
        aresta_entre(&m, p(0.0, 0.1, TOPO), p(0.2, 0.1, TOPO)).is_some(),
        "a linha ficou"
    );
    assert!(
        (area_no_plano(&m, TOPO) - 0.22).abs() < 1e-9,
        "0,24 menos o furo de 0,02"
    );
    ida_e_volta(&m);
}

#[test]
fn apagar_aresta_que_fecha_um_furo_mantem_a_face_inteira() {
    // retângulo dentro do topo; apaga a face de dentro: o topo fica com furo aberto. Apagar uma aresta do furo
    // (sem curva) fecha o furo: a face do topo fica inteira, e as outras arestas do furo continuam como linhas.
    let (mut m, g) = com_caixa();
    let d = desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.2, 0.1, TOPO),
            p(0.4, 0.1, TOPO),
            p(0.4, 0.2, TOPO),
            p(0.2, 0.2, TOPO),
        ],
        None,
    )
    .expect("retângulo");
    desenho::apagar(&mut m, &[AlvoRef::Face(d.faces[0])], None).expect("apaga a face de dentro");
    let furo_antes = m.modelo().faces[&faces_do_topo(&m)[0]].holes.len();
    assert_eq!(furo_antes, 1);
    let do_furo = aresta_entre(&m, p(0.2, 0.1, TOPO), p(0.4, 0.1, TOPO)).expect("aresta do furo");
    let r =
        desenho::apagar(&mut m, &[AlvoRef::Aresta(do_furo)], None).expect("apaga a aresta do furo");
    assert!(r.faces.is_empty(), "a face do topo não sumiu");
    let topo = faces_do_topo(&m);
    assert_eq!(topo.len(), 1);
    assert!(m.modelo().faces[&topo[0]].holes.is_empty(), "o furo fechou");
    assert!(
        (area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9,
        "a face não ficou inteira"
    );
    // as outras três arestas do furo ficaram como linhas
    assert!(aresta_entre(&m, p(0.4, 0.1, TOPO), p(0.4, 0.2, TOPO)).is_some());
    assert!(aresta_entre(&m, p(0.4, 0.2, TOPO), p(0.2, 0.2, TOPO)).is_some());
    assert!(aresta_entre(&m, p(0.2, 0.2, TOPO), p(0.2, 0.1, TOPO)).is_some());
}

#[test]
fn apagar_instancia_tira_o_componente_da_cena_e_mantem_a_definicao() {
    let (peca, _) = com_caixa();
    let mut m = Model::default();
    m.definitions.insert(
        1,
        Definition {
            name: "peca".into(),
            model: Arc::new(peca.modelo().clone()),
            ..Default::default()
        },
    );
    m.instances.insert(
        500,
        Instance {
            def: 1,
            name: "t".into(),
            transform: DMat4::IDENTITY,
            tag: None,
            hidden: false,
            attrs: BTreeMap::new(),
            parent: None,
        },
    );
    m.next_id = 500;
    let (mut obj, _) = ModeloLivre::de_model(m).expect("abre");
    assert_eq!(AlvosLivres::de_modelo(&obj).instancias.len(), 1);
    let r = desenho::apagar(&mut obj, &[AlvoRef::Instancia(500)], None).expect("apaga");
    assert_eq!(r.instancias, vec![500]);
    assert!(obj.modelo().instances.is_empty());
    assert_eq!(
        obj.modelo().definitions.len(),
        1,
        "a definição fica na biblioteca"
    );
    assert!(obj.vazio());
}

#[test]
fn apagar_vertice_e_lista_vazia_dao_nada_para_apagar() {
    let (mut m, _) = com_caixa();
    let v = *m.modelo().vertices.keys().next().expect("um vértice");
    let antes = texto(&m);
    assert_eq!(
        desenho::apagar(&mut m, &[AlvoRef::Vertice(v)], None).unwrap_err(),
        ErroDesenho::NadaParaApagar
    );
    assert_eq!(
        desenho::apagar(&mut m, &[], None).unwrap_err(),
        ErroDesenho::NadaParaApagar
    );
    assert_eq!(texto(&m), antes);
}

#[test]
fn apagar_ids_que_ja_nao_existem_sao_ignorados() {
    let (mut m, _) = com_caixa();
    let r = desenho::apagar(
        &mut m,
        &[AlvoRef::Face(999_999), AlvoRef::Aresta(999_998)],
        None,
    )
    .expect("não é erro");
    assert!(!r.mudou);
    assert_eq!(m.modelo().faces.len(), 6);
}

#[test]
fn apagar_em_grupo_bloqueado_e_recusado_e_o_modelo_fica() {
    let (mut m, g) = com_caixa();
    m.operar(None, |modelo| {
        if let Some(grupo) = modelo.groups.get_mut(&g) {
            grupo.locked = true;
        }
        Ok(())
    })
    .expect("bloqueia");
    let antes = texto(&m);
    let topo = faces_do_topo(&m);
    let e = desenho::apagar(&mut m, &[AlvoRef::Face(topo[0])], None).unwrap_err();
    assert!(matches!(e, ErroDesenho::Nucleo(_)), "{e:?}");
    assert_eq!(texto(&m), antes, "o modelo mudou mesmo com erro");
}

// ---------------------------------------------------------------------------
// Grupo onde se desenha (A1)
// ---------------------------------------------------------------------------

#[test]
fn grupo_do_alvo_do_primeiro_ponto_e_o_que_vale() {
    let (mut m, g) = com_caixa();
    desenho::desenhar_linha(&mut m, None, p(2.0, 0.0, 0.0), p(2.3, 0.0, 0.0), None).expect("solta");
    let topo = faces_do_topo(&m)[0];
    assert_eq!(
        contexto_do_desenho(
            &m,
            ponto(Some(AlvoRef::Face(topo)), longe()),
            ponto(None, longe())
        ),
        Some(g)
    );
    let solta = aresta_entre(&m, p(2.0, 0.0, 0.0), p(2.3, 0.0, 0.0)).expect("a solta");
    assert_eq!(
        contexto_do_desenho(
            &m,
            ponto(Some(AlvoRef::Aresta(solta)), longe()),
            ponto(Some(AlvoRef::Face(topo)), longe())
        ),
        None,
        "o primeiro é solto"
    );
    let v = m
        .modelo()
        .vertices
        .iter()
        .find(|(_, v)| v.group == Some(g))
        .map(|(id, _)| *id)
        .expect("vértice da caixa");
    assert_eq!(
        contexto_do_desenho(
            &m,
            ponto(Some(AlvoRef::Vertice(v)), longe()),
            ponto(None, longe())
        ),
        Some(g)
    );
}

#[test]
fn sem_alvo_no_primeiro_usa_o_do_segundo_e_instancia_nao_da_grupo() {
    let (m, g) = com_caixa();
    let topo = faces_do_topo(&m)[0];
    assert_eq!(
        contexto_do_desenho(
            &m,
            ponto(Some(AlvoRef::Instancia(77)), longe()),
            ponto(Some(AlvoRef::Face(topo)), longe())
        ),
        Some(g)
    );
    assert_eq!(
        contexto_do_desenho(
            &m,
            ponto(Some(AlvoRef::Instancia(77)), longe()),
            ponto(None, longe())
        ),
        None,
        "sem alvo útil: solto, mesmo com um grupo de topo único (A1)"
    );
    assert_eq!(
        contexto_do_desenho(
            &m,
            ponto(Some(AlvoRef::Face(999_999)), longe()),
            ponto(Some(AlvoRef::Face(topo)), longe())
        ),
        Some(g),
        "alvo que não existe não conta"
    );
}

#[test]
fn sem_alvo_com_geometria_solta_visivel_fica_solto() {
    let (mut m, _) = com_caixa();
    desenho::desenhar_linha(&mut m, None, p(2.0, 0.0, 0.0), p(2.3, 0.0, 0.0), None).expect("solta");
    assert_eq!(
        contexto_do_desenho(&m, ponto(None, longe()), ponto(None, longe())),
        None
    );
}

#[test]
fn sem_alvo_fica_solto_mesmo_com_um_grupo_de_topo() {
    // A1: sem alvo útil o desenho é solto, com um grupo de topo ou com dois (o contorno no piso não entra na caixa).
    let (mut m, _g) = com_caixa();
    assert_eq!(
        contexto_do_desenho(&m, ponto(None, longe()), ponto(None, longe())),
        None
    );
    m.operar(None, |modelo| {
        csg::to_group(modelo, &caixa_em(1.0, 0.2, 0.2, 0.2), "Outra").map(|_| ())
    })
    .expect("outra caixa");
    assert_eq!(
        contexto_do_desenho(&m, ponto(None, longe()), ponto(None, longe())),
        None,
        "dois grupos de topo: solto"
    );
}

#[test]
fn sem_nada_no_modelo_fica_solto() {
    assert_eq!(
        contexto_do_desenho(
            &ModeloLivre::novo(),
            ponto(None, longe()),
            ponto(None, longe())
        ),
        None
    );
}

/// O grupo `g` do modelo é sólido por si só (o escopo é só o grupo; a geometria solta não entra).
fn grupo_e_solido(m: &ModeloLivre, g: u32) -> bool {
    let escopo = FixScope {
        groups: Some(BTreeSet::from([Some(g)])),
    };
    m.modelo().is_solid(&escopo)
}

#[test]
fn ponto_sem_alvo_sobre_a_aresta_da_caixa_entra_no_grupo() {
    // D1 (etapa 2C, parte A): a captura veio de outro objeto (sem alvo), mas o ponto cai na aresta de baixo da caixa.
    // Vale para o primeiro ponto e para o segundo; a até 1 µm da aresta conta, a 2 µm (fora da face) não conta.
    let (m, g) = com_caixa();
    let sobre = p(0.3, 0.0, 0.0);
    assert_eq!(
        contexto_do_desenho(&m, ponto(None, sobre), ponto(None, longe())),
        Some(g),
        "o primeiro ponto sobre a aresta"
    );
    assert_eq!(
        contexto_do_desenho(&m, ponto(None, longe()), ponto(None, sobre)),
        Some(g),
        "o segundo ponto sobre a aresta"
    );
    assert_eq!(
        contexto_do_desenho(&m, ponto(None, p(0.3, -0.9e-6, 0.0)), ponto(None, longe())),
        Some(g),
        "a 0,9 µm da aresta: conta"
    );
    assert_eq!(
        contexto_do_desenho(&m, ponto(None, p(0.3, -2e-6, 0.0)), ponto(None, longe())),
        None,
        "a 2 µm da aresta e fora da face: solto"
    );
}

#[test]
fn ponto_sem_alvo_sobre_a_face_da_caixa_entra_no_grupo_so_dentro_do_contorno() {
    // D1: o ponto sobre o topo (dentro do contorno) conta a até 1 µm do plano; fora do contorno, não.
    let (m, g) = com_caixa();
    assert_eq!(
        contexto_do_desenho(
            &m,
            ponto(None, p(0.3, 0.2, TOPO + 5e-7)),
            ponto(None, longe())
        ),
        Some(g),
        "meio micrômetro acima do topo, dentro do contorno"
    );
    assert_eq!(
        contexto_do_desenho(
            &m,
            ponto(None, p(0.3, 0.2, TOPO + 2e-6)),
            ponto(None, longe())
        ),
        None,
        "2 µm acima do topo"
    );
    assert_eq!(
        contexto_do_desenho(&m, ponto(None, p(0.7, 0.2, TOPO)), ponto(None, longe())),
        None,
        "no plano do topo, mas fora do contorno"
    );
}

#[test]
fn retangulo_no_piso_com_um_lado_sobre_a_aresta_de_baixo_da_caixa_entra_no_grupo() {
    // D1: o retângulo no piso (z = 0) tem o lado de baixo da caixa como um dos seus lados (y = 0, de x = 0,1 a 0,4).
    // Sem alvo, o canto sobre a aresta dá o grupo da caixa, e o retângulo entra nele. Lacuna aceita: o grupo não fica
    // sólido, porque a aresta de baixo passa a ter três faces (a caixa, a frente e o retângulo). O mesmo acontece com a
    // aresta capturada como alvo, que já entrava no grupo antes desta regra.
    let (mut m, g) = com_caixa();
    let c = retangulo(0.1, -0.2, 0.3, 0.2, 0.0);
    let ctx = contexto_do_desenho(&m, ponto(None, c[0]), ponto(None, c[2]));
    assert_eq!(ctx, Some(g), "o canto sobre a aresta da caixa");
    desenho::desenhar_retangulo(&mut m, ctx, [c[0], c[1], c[2], c[3]], None)
        .expect("retângulo no piso");
    let no_grupo = m
        .modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group == Some(g))
        .map(|(id, _)| m.modelo().face_area(*id))
        .any(|a| (a - 0.06).abs() < 1e-9);
    assert!(
        no_grupo,
        "o retângulo de 0,06 m² devia estar no grupo da caixa"
    );
}

#[test]
fn contorno_no_piso_sem_alvo_fica_solto_e_nao_abre_a_caixa() {
    // A1: caixa em grupo e retângulo no piso (z = 0), longe dela, sem alvo nenhum. O desenho sai solto; se entrasse no
    // grupo, o contorno aberto deixaria o grupo com arestas de uma face só, e ele deixaria de ser sólido.
    let (mut m, g) = com_caixa();
    assert!(grupo_e_solido(&m, g), "a caixa de partida é sólida");
    let c = retangulo(0.8, 0.0, 0.2, 0.2, 0.0);
    let ctx = contexto_do_desenho(&m, ponto(None, c[0]), ponto(None, c[2]));
    assert_eq!(ctx, None, "sem alvo, o desenho é solto");
    desenho::desenhar_retangulo(&mut m, ctx, [c[0], c[1], c[2], c[3]], None)
        .expect("retângulo no piso");
    assert!(
        m.modelo().faces.values().any(|f| f.group.is_none()),
        "o retângulo devia ter ido para a geometria solta"
    );
    assert!(
        grupo_e_solido(&m, g),
        "o grupo da caixa deixou de ser sólido"
    );
    assert!(
        (volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12,
        "volume da caixa mudou"
    );
}

#[test]
fn contorno_no_piso_com_canto_na_ponta_da_caixa_entra_no_grupo() {
    // A1: o mesmo retângulo no piso, mas com um canto no vértice (0,6; 0,4; 0) da caixa. Esse alvo dá o grupo da caixa,
    // e os vértices e as arestas novos ficam nele.
    let (mut m, g) = com_caixa();
    let ponta = m
        .modelo()
        .vertices
        .iter()
        .find(|(_, v)| v.group == Some(g) && v.p.distance(p(0.6, 0.4, 0.0)) < 1e-9)
        .map(|(id, _)| *id)
        .expect("vértice da ponta da caixa no piso");
    let ctx = contexto_do_desenho(
        &m,
        ponto(Some(AlvoRef::Vertice(ponta)), longe()),
        ponto(None, longe()),
    );
    assert_eq!(ctx, Some(g), "o canto na ponta da caixa dá o grupo dela");
    let c = retangulo(0.6, 0.4, 0.2, 0.2, 0.0);
    let antes: BTreeSet<u32> = m.modelo().vertices.keys().copied().collect();
    desenho::desenhar_retangulo(&mut m, ctx, [c[0], c[1], c[2], c[3]], None)
        .expect("retângulo preso à ponta");
    let novos: Vec<u32> = m
        .modelo()
        .vertices
        .keys()
        .filter(|id| !antes.contains(id))
        .copied()
        .collect();
    assert_eq!(novos.len(), 3, "três cantos novos (o quarto é a ponta)");
    for id in novos {
        assert_eq!(
            m.modelo().vertices[&id].group,
            Some(g),
            "canto novo fora do grupo da caixa"
        );
    }
}

#[test]
fn desenho_cai_no_grupo_pedido_e_o_grupo_ativo_volta() {
    let (mut m, g) = com_caixa();
    let outro = m
        .operar(None, |modelo| {
            csg::to_group(modelo, &caixa_em(1.0, 0.2, 0.2, 0.2), "Outra")
        })
        .expect("outra");
    m.operar(None, |modelo| {
        modelo.active_group = Some(outro);
        Ok(())
    })
    .expect("ativa a outra");
    let d = desenho::desenhar_linha(&mut m, Some(g), p(0.0, 0.2, TOPO), p(0.6, 0.2, TOPO), None)
        .expect("linha");
    assert_eq!(
        m.modelo().active_group,
        Some(outro),
        "o grupo ativo voltou ao de antes"
    );
    for id in &d.arestas {
        assert_eq!(
            m.modelo().edges[id].group,
            Some(g),
            "a aresta caiu fora do grupo pedido"
        );
    }
    for id in &d.faces {
        assert_eq!(
            m.modelo().faces[id].group,
            Some(g),
            "a face caiu fora do grupo pedido"
        );
    }
}

#[test]
fn grupo_que_sumiu_e_recusado_sem_mexer_no_modelo() {
    let (mut m, _) = com_caixa();
    let antes = texto(&m);
    let e = desenho::desenhar_linha(
        &mut m,
        Some(9_999),
        p(0.0, 0.0, 0.0),
        p(0.3, 0.0, 0.0),
        None,
    )
    .unwrap_err();
    assert!(
        matches!(e, ErroDesenho::Nucleo(ErroLivre::Inconsistente(_))),
        "{e:?}"
    );
    assert_eq!(texto(&m), antes);
}

// ---------------------------------------------------------------------------
// Entradas ruins, mensagens e modelo intacto
// ---------------------------------------------------------------------------

#[test]
fn entrada_nan_e_infinita_e_medida_e_o_modelo_fica() {
    let (mut m, g) = com_caixa();
    let antes = texto(&m);
    let nan = p(f64::NAN, 0.0, 0.0);
    let inf = p(f64::INFINITY, 0.0, 0.0);
    let ok = p(0.1, 0.1, TOPO);
    let casos = [
        desenho::desenhar_linha(&mut m, Some(g), nan, ok, None).unwrap_err(),
        desenho::desenhar_linha(&mut m, Some(g), ok, inf, None).unwrap_err(),
        desenho::desenhar_retangulo(&mut m, Some(g), [ok, nan, ok, ok], None).unwrap_err(),
        desenho::desenhar_retangulo(&mut m, Some(g), [ok, p(0.3, 0.1, TOPO), inf, ok], None)
            .unwrap_err(),
        desenho::desenhar_circulo(
            &mut m,
            Some(g),
            nan,
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 0.0),
            0.1,
            8,
            None,
        )
        .unwrap_err(),
        desenho::desenhar_circulo(
            &mut m,
            Some(g),
            ok,
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 0.0),
            f64::NAN,
            8,
            None,
        )
        .unwrap_err(),
    ];
    for e in casos {
        assert!(matches!(e, ErroDesenho::Medida(_)), "{e:?}");
    }
    assert_eq!(texto(&m), antes);
}

#[test]
fn mensagens_de_erro_sao_em_portugues() {
    let operacao = ErroDesenho::Nucleo(ErroLivre::Operacao("points are not on one plane".into()));
    let texto_op = operacao.to_string();
    assert!(
        !texto_op.contains("points") && !texto_op.contains("plane"),
        "mensagem em inglês: {texto_op}"
    );
    assert!(texto_op.contains("não"), "{texto_op}");
    assert!(ErroDesenho::Curto.to_string().contains("0,01 mm"));
    assert!(
        ErroDesenho::NadaParaApagar
            .to_string()
            .contains("nada para apagar")
    );
    assert!(
        ErroDesenho::Medida("o raio tem de ser maior que zero")
            .to_string()
            .contains("o raio tem de ser maior que zero")
    );
    let interno = ErroDesenho::Nucleo(ErroLivre::Interno("index out of bounds".into())).to_string();
    assert!(!interno.contains("index"), "{interno}");
}

#[test]
fn modelo_intacto_quando_a_linha_e_recusada_pela_porta() {
    let (mut m, g) = com_caixa();
    let antes = texto(&m);
    // dois pontos fora do limite de coordenada: a porta recusa (ForaDoLimite), e nada muda
    let e = desenho::desenhar_linha(
        &mut m,
        Some(g),
        p(0.0, 0.0, TOPO),
        p(2_000.0, 0.0, TOPO),
        None,
    )
    .unwrap_err();
    assert!(
        matches!(e, ErroDesenho::Nucleo(ErroLivre::ForaDoLimite { .. })),
        "{e:?}"
    );
    assert_eq!(texto(&m), antes);
}

// ---------------------------------------------------------------------------
// Sequência aleatória: nunca pânico, verificar sempre passa
// ---------------------------------------------------------------------------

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
    fn ate(&mut self, n: u64) -> u64 {
        self.prox() % n
    }
    fn grade(&mut self, maximo: u64) -> f64 {
        self.ate(maximo + 1) as f64 * 0.05
    }
}

#[test]
fn duzentos_passos_aleatorios_na_grade_nunca_entram_em_panico() {
    // Semente fixa. Grade de 50 mm sobre a caixa: linhas, retângulos e círculos (no topo e no chão) e apagar de
    // alvos escolhidos ao acaso. Cada passo: ou dá certo, ou dá um erro esperado; `verificar` passa sempre.
    let (mut m, g) = com_caixa();
    let mut sorte = Sorte(0x9E37_79B9_7F4A_7C15);
    let mut feitos = 0usize;
    for _ in 0..200 {
        let resultado: Result<(), ErroDesenho> = match sorte.ate(4) {
            0 => {
                let (a, b) = (
                    p(
                        sorte.grade(12),
                        sorte.grade(8),
                        if sorte.ate(2) == 0 { 0.0 } else { TOPO },
                    ),
                    p(
                        sorte.grade(12),
                        sorte.grade(8),
                        if sorte.ate(2) == 0 { 0.0 } else { TOPO },
                    ),
                );
                desenho::desenhar_linha(&mut m, Some(g), a, b, None).map(|_| ())
            }
            1 => {
                let (x, y) = (sorte.grade(11), sorte.grade(7));
                let (w, h) = (sorte.grade(4) + 0.05, sorte.grade(4) + 0.05);
                let z = if sorte.ate(2) == 0 { 0.0 } else { TOPO };
                desenho::desenhar_retangulo(
                    &mut m,
                    Some(g),
                    [
                        p(x, y, z),
                        p(x + w, y, z),
                        p(x + w, y + h, z),
                        p(x, y + h, z),
                    ],
                    None,
                )
                .map(|_| ())
            }
            2 => {
                let (cx, cy) = (sorte.grade(12), sorte.grade(8));
                let raio = sorte.grade(3) + 0.05;
                let lados = 3 + sorte.ate(22) as usize;
                desenho::desenhar_circulo(
                    &mut m,
                    Some(g),
                    p(cx, cy, TOPO),
                    p(0.0, 0.0, 1.0),
                    p(1.0, 0.0, 0.0),
                    raio,
                    lados,
                    None,
                )
                .map(|_| ())
            }
            _ => {
                let alvos = AlvosLivres::de_modelo(&m);
                let mut escolhidos: Vec<AlvoRef> = Vec::new();
                for _ in 0..(1 + sorte.ate(3)) {
                    let n_faces = alvos.faces.len() as u64;
                    let n_arestas = alvos.arestas.len() as u64;
                    if n_faces + n_arestas == 0 {
                        break;
                    }
                    let escolha = sorte.ate(n_faces + n_arestas);
                    if escolha < n_faces {
                        escolhidos.push(AlvoRef::Face(alvos.faces[escolha as usize].id));
                    } else {
                        escolhidos.push(AlvoRef::Aresta(
                            alvos.arestas[(escolha - n_faces) as usize].id,
                        ));
                    }
                }
                if escolhidos.is_empty() {
                    Ok(())
                } else {
                    desenho::apagar(&mut m, &escolhidos, None).map(|_| ())
                }
            }
        };
        if let Err(e) = &resultado {
            sem_erro_de_nucleo_interno(e);
        } else {
            feitos += 1;
        }
        assert!(
            verificar(m.modelo(), m.modelo()).is_ok(),
            "o modelo deixou de passar em verificar"
        );
        ida_e_volta(&m);
    }
    assert!(
        feitos > 20,
        "quase nada deu certo ({feitos}); a sequência não está testando nada"
    );
    ida_e_volta(&m);
}

// ---------------------------------------------------------------------------
// Tolerância de plano (rodada 2, item 1b): ponto a até 10 µm de uma face que ele toca vai para o plano
// ---------------------------------------------------------------------------

/// Retângulo de 0,2 × 0,1 m dentro do topo, com os quatro cantos deslocados `dz` em Z (z = 0,75 + dz).
fn retangulo_dentro_do_topo_deslocado(dz: f64) -> (ModeloLivre, u32, desenho::Desenhado) {
    let (mut m, g) = com_caixa();
    let z = TOPO + dz;
    let d = desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            p(0.2, 0.1, z),
            p(0.4, 0.1, z),
            p(0.4, 0.2, z),
            p(0.2, 0.2, z),
        ],
        None,
    )
    .expect("retângulo deslocado do topo");
    (m, g, d)
}

#[test]
fn retangulo_a_2_micrometros_do_topo_desce_ao_plano_e_o_topo_segue_solido() {
    // 2 µm acima do topo: os quatro cantos vão para z = 0,75 e a forma vira furo + face, como o caso exato.
    // Conta: topo 0,24 − furo 0,02 + face nova 0,02 = 0,24 m² no plano; volume da caixa intacto.
    for dz in [2e-6, -2e-6] {
        let (m, g, d) = retangulo_dentro_do_topo_deslocado(dz);
        assert_eq!(d.faces.len(), 1, "dz = {dz}: a face nova do retângulo");
        assert!(
            m.modelo().everything_is_solid(),
            "dz = {dz}: o sólido fica fechado"
        );
        assert!(
            (volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12,
            "dz = {dz}: volume"
        );
        assert!(
            (area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9,
            "dz = {dz}: área do topo"
        );
        for v in &m.modelo().faces[&d.faces[0]].outer {
            assert!(
                (m.modelo().p(*v).z - TOPO).abs() < 1e-12,
                "dz = {dz}: canto da face nova fora do plano"
            );
        }
        ida_e_volta(&m);
    }
}

#[test]
fn retangulo_a_10_micrometros_do_topo_desce_ao_plano_e_o_topo_segue_solido() {
    // 10 µm, o desvio máximo (o PLANAR do núcleo): acima e abaixo, com a mesma conta do teste de 2 µm.
    for dz in [1e-5, -1e-5] {
        let (m, g, d) = retangulo_dentro_do_topo_deslocado(dz);
        assert_eq!(d.faces.len(), 1, "dz = {dz}: a face nova do retângulo");
        assert_eq!(
            faces_do_topo(&m).len(),
            2,
            "dz = {dz}: topo com furo e face nova"
        );
        assert!(
            m.modelo().everything_is_solid(),
            "dz = {dz}: o sólido fica fechado"
        );
        assert!(
            (volume(&m, g) - VOLUME_CAIXA).abs() < 1e-12,
            "dz = {dz}: volume"
        );
        assert!(
            (area_no_plano(&m, TOPO) - 0.24).abs() < 1e-9,
            "dz = {dz}: área do topo"
        );
        ida_e_volta(&m);
    }
}

#[test]
fn retangulo_a_20_micrometros_do_topo_nao_desce_e_o_modelo_fica_aberto() {
    // Fora da tolerância (o dobro do PLANAR): o ponto não é levado ao plano. A face nova fica no plano deslocado,
    // solta, e o modelo fica aberto (é o que o desenho faz hoje fora do plano; não é encaixe).
    let (m, _g, d) = retangulo_dentro_do_topo_deslocado(2e-5);
    assert_eq!(d.faces.len(), 1);
    for v in &m.modelo().faces[&d.faces[0]].outer {
        assert!(
            (m.modelo().p(*v).z - (TOPO + 2e-5)).abs() < 1e-12,
            "o canto não devia descer ao plano"
        );
    }
    assert!(
        !m.modelo().everything_is_solid(),
        "a face solta deixa o modelo aberto"
    );
}

#[test]
fn ponto_a_meio_micrometro_do_canto_entra_no_canto_existente() {
    // Ponta a 0,7 µm do canto (0, 0, 0,75) do topo, e 0,7 µm acima dele: cai no vértice (1 µm), que vale.
    // Conta: a linha nasce de um vértice só; o vértice novo é só a outra ponta (0,3; 0,2; 0,75).
    let (mut m, g) = com_caixa();
    let vertices_antes = m.modelo().vertices.len();
    let d = desenho::desenhar_linha(
        &mut m,
        Some(g),
        p(5e-7, 5e-7, TOPO + 5e-7),
        p(0.3, 0.2, TOPO),
        None,
    )
    .expect("linha que nasce num canto");
    assert!(d.mudou);
    assert_eq!(
        m.modelo().vertices.len(),
        vertices_antes + 1,
        "só a outra ponta é vértice novo"
    );
    assert!(aresta_entre(&m, p(0.0, 0.0, TOPO), p(0.3, 0.2, TOPO)).is_some());
    ida_e_volta(&m);
}

#[test]
fn ponto_a_meio_micrometro_de_aresta_do_topo_cai_sobre_a_aresta() {
    // Ponta a 0,5 µm da aresta x = 0 do topo e 0,5 µm acima do plano. A aresta vale: o vértice novo é o ponto da
    // aresta, com x = 0 e z = 0,75 exatos (não o ponto deslocado).
    let (mut m, g) = com_caixa();
    let vertices_antes = m.modelo().vertices.len();
    desenho::desenhar_linha(
        &mut m,
        Some(g),
        p(5e-7, 0.2, TOPO + 5e-7),
        p(0.3, 0.2, TOPO),
        None,
    )
    .expect("linha que nasce numa aresta");
    assert_eq!(
        m.modelo().vertices.len(),
        vertices_antes + 2,
        "o corte da aresta e a outra ponta"
    );
    let na_aresta = m.modelo().vertices.values().any(|v| {
        v.p.x.abs() < 1e-15 && (v.p.y - 0.2).abs() < 1e-15 && (v.p.z - TOPO).abs() < 1e-15
    });
    assert!(na_aresta, "o corte da aresta fica exato sobre ela");
    ida_e_volta(&m);
}

// ---------------------------------------------------------------------------
// Geometria a partir da base (rodada 2, item 2): `para_geometria_a_partir` dá o mesmo que `para_geometria`
// ---------------------------------------------------------------------------

#[test]
fn geometria_a_partir_da_base_e_igual_a_geometria_inteira_a_cada_passo() {
    // 60 passos de linha, retângulo, círculo e apagar aresta, com semente fixa, sobre a caixa e na grade de 50 mm.
    // A cada passo, a geometria que sai de `para_geometria_a_partir(antes, geometria_antes, depois)` é a mesma que
    // `para_geometria(depois)`, bit a bit (a igualdade de `GeometriaLivre` compara o texto de cada célula).
    let (mut m, g) = com_caixa();
    let mut geo = para_geometria(&m).expect("geometria");
    let mut semente: u64 = 0x2B2B_2B2B;
    let mut sorteio = |n: u64| {
        semente = semente
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (semente >> 33) % n
    };
    let grade = |k: u64| k as f64 * 0.05;
    let mut mudaram = 0;
    for passo in 0..60 {
        let antes = m.clone();
        match sorteio(4) {
            0 => {
                let a = p(grade(sorteio(13)), grade(sorteio(9)), TOPO);
                let b = p(grade(sorteio(13)), grade(sorteio(9)), TOPO);
                if a.distance(b) >= 0.01 {
                    let _ = desenho::desenhar_linha(&mut m, Some(g), a, b, None);
                }
            }
            1 => {
                let (x, y) = (grade(sorteio(10)), grade(sorteio(6)));
                let w = grade(1 + sorteio(4));
                let h = grade(1 + sorteio(4));
                let _ = desenho::desenhar_retangulo(
                    &mut m,
                    Some(g),
                    [
                        p(x, y, TOPO),
                        p(x + w, y, TOPO),
                        p(x + w, y + h, TOPO),
                        p(x, y + h, TOPO),
                    ],
                    None,
                );
            }
            2 => {
                let (x, y) = (grade(2 + sorteio(8)), grade(2 + sorteio(4)));
                let raio = grade(1 + sorteio(3));
                let lados = 3 + sorteio(10) as usize;
                let _ = desenho::desenhar_circulo(
                    &mut m,
                    Some(g),
                    p(x, y, TOPO),
                    p(0.0, 0.0, 1.0),
                    p(1.0, 0.0, 0.0),
                    raio,
                    lados,
                    None,
                );
            }
            _ => {
                let n = m.modelo().edges.len() as u64;
                if n > 0 {
                    let id = *m
                        .modelo()
                        .edges
                        .keys()
                        .nth(sorteio(n) as usize)
                        .expect("aresta");
                    let _ = desenho::apagar(&mut m, &[AlvoRef::Aresta(id)], None);
                }
            }
        }
        let a_partir =
            modelo_livre::para_geometria_a_partir(&antes, &geo, &m).expect("a partir da base");
        let inteira = para_geometria(&m).expect("inteira");
        assert_eq!(
            a_partir, inteira,
            "passo {passo}: a geometria a partir da base difere da inteira"
        );
        if inteira != geo {
            mudaram += 1;
        }
        geo = inteira;
    }
    assert!(
        mudaram > 30,
        "só {mudaram} de 60 passos mudaram o modelo: a prova ficaria fraca"
    );
}

// --- Rodada 4, item 3: a divisória é só entre faces quase coplanares de verdade ------------------------------------

/// Duas águas com a cumeeira em x = 0,3 m: a plana (z = 0) e a inclinada, que sobe `graus` a partir da cumeeira.
/// Devolve o modelo e o id da aresta da cumeeira.
fn duas_aguas(graus: f64) -> (ModeloLivre, u32) {
    let h = 0.3 * graus.to_radians().tan();
    let mut m = ModeloLivre::novo();
    let mut l = |a: DVec3, b: DVec3| {
        desenho::desenhar_linha(&mut m, None, a, b, None).expect("linha");
    };
    l(p(0.0, 0.0, 0.0), p(0.3, 0.0, 0.0));
    l(p(0.3, 0.0, 0.0), p(0.3, 0.4, 0.0));
    l(p(0.3, 0.4, 0.0), p(0.0, 0.4, 0.0));
    l(p(0.0, 0.4, 0.0), p(0.0, 0.0, 0.0));
    l(p(0.3, 0.0, 0.0), p(0.6, 0.0, h));
    l(p(0.6, 0.0, h), p(0.6, 0.4, h));
    l(p(0.6, 0.4, h), p(0.3, 0.4, 0.0));
    let d = m.modelo();
    let cumeeira = *d
        .edges
        .iter()
        .find(|(_, e)| d.p(e.a).x == 0.3 && d.p(e.b).x == 0.3)
        .expect("cumeeira")
        .0;
    (m, cumeeira)
}

#[test]
fn apagar_a_cumeeira_de_duas_aguas_quase_coplanares_tira_as_duas_faces_e_a_aresta() {
    // 0,5 e 1 grau e 2,5 graus: a diferença é pequena, mas são duas faces com um ângulo, não uma face só. Apagar a
    // aresta que as separa tira as duas (regra: apagar aresta remove as faces que ela sustenta), e a aresta vai junto.
    for graus in [0.5, 1.0, 2.5] {
        let (mut m, cumeeira) = duas_aguas(graus);
        assert_eq!(m.modelo().faces.len(), 2, "{graus} graus: duas águas");
        desenho::apagar(&mut m, &[AlvoRef::Aresta(cumeeira)], None)
            .unwrap_or_else(|e| panic!("{graus} graus: apagar recusou: {e}"));
        assert_eq!(
            m.modelo().faces.len(),
            0,
            "{graus} graus: as duas águas somem"
        );
        assert!(
            !m.modelo().edges.contains_key(&cumeeira),
            "{graus} graus: a cumeeira some junto"
        );
    }
}

#[test]
fn apagar_a_aresta_de_faces_coplanares_junta_as_duas() {
    // Duas faces no mesmo plano (0 graus): a aresta entre elas é divisória, e apagá-la junta as duas numa face só.
    let (mut m, cumeeira) = duas_aguas(0.0);
    assert_eq!(m.modelo().faces.len(), 2);
    desenho::apagar(&mut m, &[AlvoRef::Aresta(cumeeira)], None).expect("apagar");
    assert_eq!(m.modelo().faces.len(), 1, "as duas faces viram uma");
    assert!(!m.modelo().edges.contains_key(&cumeeira));
}

#[test]
fn apagar_a_aresta_entre_faces_a_3_e_10_graus_tira_as_duas() {
    // Os casos que já estavam certos continuam: 3 e 10 graus tiram as duas faces e a aresta.
    for graus in [3.0, 10.0] {
        let (mut m, cumeeira) = duas_aguas(graus);
        desenho::apagar(&mut m, &[AlvoRef::Aresta(cumeeira)], None).expect("apagar");
        assert_eq!(m.modelo().faces.len(), 0, "{graus} graus");
    }
}

/// Dois quadrados de 1 m com a aresta comum em x = 1 m; o de lá termina `desvio` metros acima do plano do de cá.
fn dois_quadrados_de_um_metro(desvio: f64) -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    for (a, b) in [
        (p(0.0, 0.0, 0.0), p(1.0, 0.0, 0.0)),
        (p(1.0, 0.0, 0.0), p(1.0, 1.0, 0.0)),
        (p(1.0, 1.0, 0.0), p(0.0, 1.0, 0.0)),
        (p(0.0, 1.0, 0.0), p(0.0, 0.0, 0.0)),
        (p(1.0, 0.0, 0.0), p(2.0, 0.0, desvio)),
        (p(2.0, 0.0, desvio), p(2.0, 1.0, desvio)),
        (p(2.0, 1.0, desvio), p(1.0, 1.0, 0.0)),
    ] {
        desenho::desenhar_linha(&mut m, None, a, b, None).expect("linha");
    }
    let d = m.modelo();
    let comum = *d
        .edges
        .iter()
        .find(|(_, e)| d.p(e.a).x == 1.0 && d.p(e.b).x == 1.0)
        .expect("aresta comum")
        .0;
    (m, comum)
}

#[test]
fn normais_quase_iguais_com_vertice_fora_do_plano_nao_sao_divisoria() {
    // 20 e 40 micrômetros em 1 m: 1 - cosseno fica em 2e-10 e 8e-10, dentro do limiar de 1e-9. Quem recusa a
    // divisória é a conferência dos vértices contra o plano da outra face. Sem ela, sobram uma face e a aresta.
    for desvio in [20e-6, 40e-6] {
        let (mut m, comum) = dois_quadrados_de_um_metro(desvio);
        let d = m.modelo();
        let n: Vec<DVec3> = d.faces.keys().map(|f| d.normal(*f).normalize()).collect();
        assert_eq!(n.len(), 2, "{desvio}: duas faces");
        assert!(
            n[0].dot(n[1]) > 1.0 - 1e-9,
            "{desvio}: o limiar do ângulo sozinho aceitaria"
        );
        desenho::apagar(&mut m, &[AlvoRef::Aresta(comum)], None).expect("apagar");
        let d = m.modelo();
        assert_eq!(d.faces.len(), 0, "{desvio}: as duas faces somem");
        assert!(
            !d.edges
                .values()
                .any(|e| d.p(e.a).x == 1.0 && d.p(e.b).x == 1.0),
            "{desvio}: a aresta comum some, sem voltar com outro id"
        );
    }
}

// --- Rodada 4, item 4: o círculo cabe no teto com 20 mil entidades no modelo ---------------------------------------

/// Medição, não regressão: 769 caixas (19 994 entidades) e um círculo no topo da primeira, mediana de 5 cópias. Os
/// tetos são os do contrato: 24 e 96 lados até 100 ms, 360 até 300 ms. Rodar em release, um de cada vez:
/// `cargo test --release -p modelo_livre --test desenho circulo_com_20_mil -- --ignored --nocapture`.
#[test]
#[ignore = "medição: rode em release com --ignored --nocapture"]
fn circulo_com_20_mil_entidades_cabe_no_teto() {
    let base = modelo_livre::casos::caixas_diretas(769);
    println!(
        "entidades {}",
        modelo_livre::contar_entidades(base.modelo())
    );
    for (lados, teto_ms) in [(24usize, 100.0), (96, 100.0), (360, 300.0)] {
        let mut tempos: Vec<f64> = (0..5)
            .map(|_| {
                let mut m = base.clone();
                let t = std::time::Instant::now();
                desenho::desenhar_circulo(
                    &mut m,
                    None,
                    p(0.3, 0.3, 0.6),
                    DVec3::Z,
                    DVec3::X,
                    0.1,
                    lados,
                    None,
                )
                .expect("círculo");
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        tempos.sort_by(f64::total_cmp);
        let mediana = tempos[2];
        println!("círculo {lados} lados: {mediana:.0} ms (teto {teto_ms:.0} ms)");
        assert!(
            mediana <= teto_ms,
            "círculo de {lados} lados: {mediana:.0} ms passa do teto de {teto_ms:.0} ms"
        );
    }
}
