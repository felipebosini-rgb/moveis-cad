//! Folga de plano por face (etapa 2C, parte A2), pela porta pública. Uma face torta, com um canto de 3 a 10 µm fora do
//! plano dos outros, tem de ser reconhecida pelo desenho: a linha de borda a borda parte a face, o retângulo dentro dela
//! vira furo + face, e duas linhas que se cruzam por cima do canto torto dão quatro faces. As contas de área são à mão:
//! o quadrado tem 0,6 × 0,6 = 0,36 m², e a soma das faces tem de dar isso (nunca face sobreposta).
//!
//! O cilindro de 360 lados (raio de 5 a 30 mm) tem uma linha vertical numa faceta e a apaga: as vizinhas ficam iguais.
//! Isso é guarda do resultado, não prova da folga por face: com folga global de 10 µm o mesmo teste passa (ver o
//! comentário do teste do cilindro).

use std::f64::consts::{PI, TAU};

use glam::DVec3;
use modelo_livre::ModeloLivre;
use modelo_livre::desenho::{self};
use sketchcraft::csg;

const AREA_QUADRADO: f64 = 0.36;

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Soma das áreas de todas as faces do modelo (todos os grupos e a geometria solta).
fn area_total(m: &ModeloLivre) -> f64 {
    let modelo = m.modelo();
    modelo.faces.keys().map(|id| modelo.face_area(*id)).sum()
}

/// Um quadrado de 0,6 m no piso (z = 0), solto, com o canto (0,6; 0,6) levantado `dz` metros em z. Os quatro lados são
/// linhas, e a face sai delas; depois do levantamento, a face é torta (o núcleo aceita até 10 µm).
fn quadrado_torto(dz: f64) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let cantos = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.6, 0.0),
        p(0.0, 0.6, 0.0),
    ];
    for i in 0..4 {
        desenho::desenhar_linha(&mut m, None, cantos[i], cantos[(i + 1) % 4], None)
            .expect("lado do quadrado");
    }
    assert_eq!(m.modelo().faces.len(), 1, "os quatro lados fazem uma face");
    m.operar(None, |modelo| {
        let canto = modelo
            .vertices
            .iter()
            .find(|(_, v)| v.p.distance(p(0.6, 0.6, 0.0)) < 1e-9)
            .map(|(id, _)| *id)
            .expect("canto (0,6; 0,6)");
        modelo.vertices.get_mut(&canto).expect("canto").p.z += dz;
        Ok(())
    })
    .expect("levanta o canto");
    m
}

/// Confere que o quadrado de `quadrado_torto` ficou com uma face só e com o canto no lugar (z = dz).
fn conferir_quadrado_torto(m: &ModeloLivre, dz: f64) {
    let modelo = m.modelo();
    assert_eq!(modelo.faces.len(), 1, "dz = {dz}: uma face torta");
    assert!(
        modelo.vertices.values().any(|v| (v.p.z - dz).abs() < 1e-12),
        "dz = {dz}: o canto não foi levantado"
    );
}

#[test]
fn linha_de_borda_a_borda_parte_a_face_torta() {
    // Linha do meio da borda de baixo (0,3; 0; 0) ao meio da borda de cima (0,3; 0,6; dz/2). Os dois pontos estão nas
    // arestas, então o desenho os acha; o que falta é a face reconhecer o plano dela. Conta: 2 faces, área 0,36 m².
    for dz in [3e-6, 5e-6, 9e-6, -5e-6, -9e-6] {
        let mut m = quadrado_torto(dz);
        conferir_quadrado_torto(&m, dz);
        desenho::desenhar_linha(&mut m, None, p(0.3, 0.0, 0.0), p(0.3, 0.6, dz / 2.0), None)
            .expect("linha de borda a borda");
        assert_eq!(
            m.modelo().faces.len(),
            2,
            "dz = {dz}: a linha não partiu a face torta"
        );
        let area = area_total(&m);
        assert!(
            (area - AREA_QUADRADO).abs() < 1e-9,
            "dz = {dz}: área {area} em vez de {AREA_QUADRADO}"
        );
    }
}

#[test]
fn retangulo_dentro_da_face_torta_vira_furo_e_face() {
    // Retângulo de 0,2 × 0,2 m no meio, com os cantos no piso (z = 0): são projetados no plano da face torta, e a face
    // vira uma com furo mais a face nova do retângulo. Conta: 0,36 − 0,04 = 0,32 e 0,04; a soma é 0,36.
    for dz in [3e-6, 5e-6, 9e-6, -9e-6] {
        let mut m = quadrado_torto(dz);
        desenho::desenhar_retangulo(
            &mut m,
            None,
            [
                p(0.2, 0.2, 0.0),
                p(0.4, 0.2, 0.0),
                p(0.4, 0.4, 0.0),
                p(0.2, 0.4, 0.0),
            ],
            None,
        )
        .expect("retângulo dentro da face torta");
        let modelo = m.modelo();
        assert_eq!(modelo.faces.len(), 2, "dz = {dz}: furo mais face nova");
        let com_furo = modelo.faces.values().filter(|f| f.holes.len() == 1).count();
        assert_eq!(com_furo, 1, "dz = {dz}: a face de fora tem o furo");
        let area = area_total(&m);
        assert!(
            (area - AREA_QUADRADO).abs() < 1e-9,
            "dz = {dz}: área {area} em vez de {AREA_QUADRADO}"
        );
    }
}

#[test]
fn duas_linhas_que_se_cruzam_pela_diagonal_do_canto_torto_dao_quatro_faces() {
    // Diagonal do canto (0; 0; 0) ao canto torto (0,6; 0,6; dz): duas faces. Depois, a outra diagonal, de (0; 0,6; 0) a
    // (0,6; 0; 0). As duas retas se cruzam em (0,3; 0,3), mas a da torta está a dz/2 de altura ali: a 2 µm, o cruzamento
    // não existia. Com a folga da face (menos 1 µm), o cruzamento vale, e o resultado são quatro faces.
    for dz in [5e-6, 9e-6, -9e-6] {
        let mut m = quadrado_torto(dz);
        desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.0), p(0.6, 0.6, dz), None)
            .expect("diagonal");
        assert_eq!(
            m.modelo().faces.len(),
            2,
            "dz = {dz}: a diagonal partiu a face torta"
        );
        desenho::desenhar_linha(&mut m, None, p(0.0, 0.6, 0.0), p(0.6, 0.0, 0.0), None)
            .expect("segunda diagonal");
        assert_eq!(
            m.modelo().faces.len(),
            4,
            "dz = {dz}: as duas retas não fizeram quatro faces"
        );
        let area = area_total(&m);
        assert!(
            (area - AREA_QUADRADO).abs() < 1e-9,
            "dz = {dz}: área {area} em vez de {AREA_QUADRADO} (face sobreposta?)"
        );
    }
}

#[test]
fn duas_linhas_de_borda_a_borda_que_se_cruzam_na_face_torta_dao_quatro_faces() {
    // Linha A, de (0,3; 0; 0) a (0,3; 0,6; dz/2), e linha B, de (0; 0,3; 0) a (0,6; 0,3; dz/2). As duas estão na face
    // torta e se cruzam em (0,3; 0,3; dz/4) nas duas, então o cruzamento é exato. Conta: 2 faces depois de A, 4 depois
    // de B, área 0,36 m².
    for dz in [3e-6, 5e-6, 9e-6, -9e-6] {
        let mut m = quadrado_torto(dz);
        desenho::desenhar_linha(&mut m, None, p(0.3, 0.0, 0.0), p(0.3, 0.6, dz / 2.0), None)
            .expect("linha A");
        assert_eq!(m.modelo().faces.len(), 2, "dz = {dz}: a linha A não partiu");
        desenho::desenhar_linha(&mut m, None, p(0.0, 0.3, 0.0), p(0.6, 0.3, dz / 2.0), None)
            .expect("linha B");
        assert_eq!(
            m.modelo().faces.len(),
            4,
            "dz = {dz}: as duas linhas não fizeram quatro faces"
        );
        let area = area_total(&m);
        assert!(
            (area - AREA_QUADRADO).abs() < 1e-9,
            "dz = {dz}: área {area} em vez de {AREA_QUADRADO}"
        );
    }
}

#[test]
fn linha_que_cruza_a_borda_torta_parte_a_borda_pela_folga_do_lado() {
    // Linha de (0,3; 0,3; dz/2), dentro da face, até (0,9; 0,3; 0), fora dela. Ela cruza a borda da direita em
    // (0,6; 0,3; dz/2), onde a borda está, mas no x = 0,6 o lado está a dz/4: 1,25 µm de distância, e a aresta é de uma
    // face só (a regra de aresta não vale). A folga do lado (a da face, menos 1 µm) é o que faz o cruzamento valer.
    // Conta: a borda da direita ganha um vértice (o contorno da face passa de 4 para 5 vértices) e a área fica 0,36 m².
    let dz = 5e-6;
    let mut m = quadrado_torto(dz);
    desenho::desenhar_linha(&mut m, None, p(0.3, 0.3, dz / 2.0), p(0.9, 0.3, 0.0), None)
        .expect("linha que cruza a borda");
    let modelo = m.modelo();
    let face = modelo
        .faces
        .values()
        .find(|f| f.outer.len() >= 4)
        .expect("a face do quadrado");
    assert_eq!(
        face.outer.len(),
        5,
        "a borda da direita não ganhou o vértice do cruzamento"
    );
    let area = area_total(&m);
    assert!(
        (area - AREA_QUADRADO).abs() < 1e-9,
        "área {area} em vez de {AREA_QUADRADO}"
    );
}

#[test]
fn apagar_a_diagonal_do_quadrado_torto_volta_a_face_inteira() {
    // Quadrado torto, diagonal de (0; 0; 0) a (0,6; 0,6; dz) (duas faces, triângulos planos) e apagar a diagonal. Conta:
    // uma face, área 0,36 m² (não 0,18). Quem junta as duas é o núcleo (`heal`, até o `PLANAR` de 10 µm), não a folga de
    // plano por face: a base (folga de 2 µm) dá o mesmo resultado, e trocar a folga da divisória por 2 µm (M13) não
    // derruba nenhum teste. O teste é guarda do resultado.
    for dz in [3e-6, 5e-6, 9e-6, -9e-6] {
        let mut m = quadrado_torto(dz);
        desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.0), p(0.6, 0.6, dz), None)
            .expect("diagonal");
        assert_eq!(m.modelo().faces.len(), 2, "dz = {dz}: as duas faces");
        let diagonal = m
            .modelo()
            .edges
            .iter()
            .find(|(_, e)| {
                let (pa, pb) = (m.modelo().p(e.a), m.modelo().p(e.b));
                (pa.distance(p(0.0, 0.0, 0.0)) < 1e-9 && pb.distance(p(0.6, 0.6, dz)) < 1e-9)
                    || (pb.distance(p(0.0, 0.0, 0.0)) < 1e-9 && pa.distance(p(0.6, 0.6, dz)) < 1e-9)
            })
            .map(|(id, _)| *id)
            .expect("a diagonal");
        desenho::apagar(&mut m, &[modelo_livre::AlvoRef::Aresta(diagonal)], None)
            .expect("apagar a diagonal");
        assert_eq!(m.modelo().faces.len(), 1, "dz = {dz}: uma face só");
        let area = area_total(&m);
        assert!(
            (area - AREA_QUADRADO).abs() < 1e-9,
            "dz = {dz}: área {area} em vez de {AREA_QUADRADO}"
        );
    }
}

#[test]
fn casca_fechada_com_face_torta_segue_fechada() {
    // Caixa de 0,6 × 0,4 × 0,75 num grupo, com o canto de cima (0,6; 0,4; 0,75) levantado 5 µm. Uma linha de borda a
    // borda no topo (de (0,3; 0; 0,75) a (0,3; 0,4; 0,75 + dz/2)) parte o topo em duas faces, e a caixa segue sólida.
    let dz = 5e-6;
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |modelo| {
            csg::to_group(
                modelo,
                &csg::prism(
                    &[
                        p(0.0, 0.0, 0.0),
                        p(0.6, 0.0, 0.0),
                        p(0.6, 0.4, 0.0),
                        p(0.0, 0.4, 0.0),
                    ],
                    p(0.0, 0.0, 0.75),
                    None,
                ),
                "Caixa",
            )
        })
        .expect("a caixa");
    m.operar(None, |modelo| {
        let canto = modelo
            .vertices
            .iter()
            .find(|(_, v)| v.p.distance(p(0.6, 0.4, 0.75)) < 1e-9)
            .map(|(id, _)| *id)
            .expect("canto do topo");
        modelo.vertices.get_mut(&canto).expect("canto").p.z += dz;
        Ok(())
    })
    .expect("levanta o canto do topo");
    desenho::desenhar_linha(
        &mut m,
        Some(g),
        p(0.3, 0.0, 0.75),
        p(0.3, 0.4, 0.75 + dz / 2.0),
        None,
    )
    .expect("linha no topo torto");
    let topo = m
        .modelo()
        .faces
        .values()
        .filter(|f| f.group == Some(g))
        .count();
    assert_eq!(topo, 7, "seis faces da caixa, com o topo partido em duas");
    assert!(
        m.modelo().everything_is_solid(),
        "a caixa com o topo torto abriu"
    );
}

/// Um cilindro de 360 lados, de raio `raio` (metros), altura 0,1 m, num grupo.
fn cilindro(raio: f64) -> (ModeloLivre, u32) {
    let base: Vec<DVec3> = (0..360)
        .map(|k| {
            let t = TAU * k as f64 / 360.0;
            p(raio * t.cos(), raio * t.sin(), 0.0)
        })
        .collect();
    let polys = csg::prism(&base, p(0.0, 0.0, 0.1), None);
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |modelo| csg::to_group(modelo, &polys, "Cilindro"))
        .expect("o cilindro");
    (m, g)
}

/// As faces laterais que não são a faceta 0 (a que tem o centro em 0,5 grau), cada uma como os seus pontos, em ordem
/// fixa. Quem compara antes e depois do desenho vê se alguma vizinha mudou.
fn vizinhas_da_faceta(m: &ModeloLivre) -> Vec<Vec<[i64; 3]>> {
    let modelo = m.modelo();
    let mut saida = Vec::new();
    for id in modelo.faces.keys() {
        let n = modelo.normal(*id).normalize_or_zero();
        if n.z.abs() > 1e-6 {
            continue;
        }
        let pts = modelo.pts(&modelo.faces[id].outer);
        let c = pts.iter().fold(DVec3::ZERO, |a, q| a + *q) / pts.len() as f64;
        let angulo = c.y.atan2(c.x).to_degrees();
        if angulo > 0.0 && angulo < 1.0 {
            continue;
        }
        let mut pontos: Vec<[i64; 3]> = pts
            .iter()
            .map(|q| q.to_array().map(|x| (x * 1e9).round() as i64))
            .collect();
        pontos.sort_unstable();
        saida.push(pontos);
    }
    saida.sort_unstable();
    saida
}

#[test]
fn linha_e_apagar_no_meio_da_faceta_do_cilindro_deixam_as_vizinhas_iguais() {
    // Cilindros de 360 lados e raio de 5, 10, 20 e 30 mm. A linha vai do meio da borda de baixo da faceta 0 ao meio da de
    // cima (vertical, no meio da faceta). Depois de desenhar e de apagar, as faces vizinhas têm os mesmos pontos.
    // Não prova a folga por face: com folga global de 10 µm (mutação feita), este teste passa, e não achei raio nem
    // operação com linha simples em que a mistura aparecesse (raios de 5 a 33 mm, facetas 0, 1, 100 e 359, linhas
    // verticais em várias alturas e linhas de uma faceta à outra). O que ele guarda: a linha numa faceta não mexe nas
    // vizinhas, e apagá-la volta ao sólido de antes.
    let a = PI / 360.0;
    for raio_mm in [5.0, 10.0, 20.0, 30.0] {
        let raio = raio_mm / 1000.0;
        let (mut m, g) = cilindro(raio);
        let antes = vizinhas_da_faceta(&m);
        let faces_antes = m.modelo().faces.len();
        let base = raio * a.cos();
        let meio_baixo = p(base * a.cos(), base * a.sin(), 0.0);
        let meio_cima = p(base * a.cos(), base * a.sin(), 0.1);
        desenho::desenhar_linha(&mut m, Some(g), meio_baixo, meio_cima, None)
            .expect("linha na faceta");
        assert_eq!(
            m.modelo().faces.len(),
            faces_antes + 1,
            "raio {raio_mm} mm: a faceta não partiu em duas"
        );
        assert_eq!(
            vizinhas_da_faceta(&m),
            antes,
            "raio {raio_mm} mm: a linha mexeu numa vizinha"
        );
        // apagar a linha: a faceta volta a ser uma, e as vizinhas continuam iguais
        let linha_id = m
            .modelo()
            .edges
            .iter()
            .find(|(_, e)| {
                let (pa, pb) = (m.modelo().p(e.a), m.modelo().p(e.b));
                (pa.distance(meio_baixo) < 1e-9 && pb.distance(meio_cima) < 1e-9)
                    || (pb.distance(meio_baixo) < 1e-9 && pa.distance(meio_cima) < 1e-9)
            })
            .map(|(id, _)| *id)
            .expect("a aresta da linha");
        desenho::apagar(&mut m, &[modelo_livre::AlvoRef::Aresta(linha_id)], None)
            .expect("apagar a linha");
        assert_eq!(
            m.modelo().faces.len(),
            faces_antes,
            "raio {raio_mm} mm: apagar a linha não voltou ao número de faces"
        );
        assert_eq!(
            vizinhas_da_faceta(&m),
            antes,
            "raio {raio_mm} mm: apagar mexeu numa vizinha"
        );
        assert!(
            m.modelo().everything_is_solid(),
            "raio {raio_mm} mm: o cilindro abriu"
        );
    }
}
