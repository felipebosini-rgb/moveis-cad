//! Contorno paralelo (etapa 2C, parte D): a conta (D1) e as provas do D3, pela porta pública. Os números esperados saem
//! de conta feita à mão, no comentário de cada teste. Metros.

use std::f64::consts::PI;

use glam::DVec3;
use modelo_livre::ModeloLivre;
use modelo_livre::desenho::{
    self, ErroDesenho, contorno_paralelo, desenhar_retangulo, pontos_do_contorno_paralelo,
    pontos_do_contorno_paralelo_de,
};
use modelo_livre::puxar::puxar;
use sketchcraft::csg;
use sketchcraft::model::{Id, Model};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn texto(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("o modelo se escreve")
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Um sólido (prisma) de `base` (no plano z = 0, ordem dos lados) até `h`, num grupo. Devolve o id do grupo.
fn prisma(m: &mut ModeloLivre, base: &[DVec3], h: f64) -> Id {
    let polys = csg::prism(base, p(0.0, 0.0, h), None);
    m.operar(None, |m| csg::to_group(m, &polys, "c"))
        .expect("o prisma entra")
}

fn retangulo(x: f64, y: f64, w: f64, h: f64) -> Vec<DVec3> {
    vec![
        p(x, y, 0.0),
        p(x + w, y, 0.0),
        p(x + w, y + h, 0.0),
        p(x, y + h, 0.0),
    ]
}

/// A maior face plana na altura `z` (normal vertical). Num prisma, é o topo.
fn maior_face_plana(m: &ModeloLivre, z: f64) -> Id {
    let modelo: &Model = m.modelo();
    *modelo
        .faces
        .keys()
        .filter(|id| {
            let n = modelo.normal(**id);
            let altura = modelo.p(modelo.faces[*id].outer[0]).z;
            n.z.abs() > 0.999 && (altura - z).abs() < 1e-9
        })
        .max_by(|a, b| modelo.face_area(**a).total_cmp(&modelo.face_area(**b)))
        .expect("uma face plana na altura")
}

fn volume(m: &ModeloLivre, g: Id) -> Option<f64> {
    let mut c = m.modelo().clone();
    csg::solid_info(&mut c, g)
}

/// Área (m²) da face `id`.
fn area(m: &ModeloLivre, id: Id) -> f64 {
    m.modelo().face_area(id)
}

/// Os vértices (x, y) de um contorno, para comparar com a conta à mão.
fn xy(pts: &[DVec3]) -> Vec<(f64, f64)> {
    pts.iter().map(|q| (q.x, q.y)).collect()
}

fn iguais(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (p.0 - q.0).abs() < 1e-9 && (p.1 - q.1).abs() < 1e-9)
}

// ----- D1: a conta do contorno ----------------------------------------------------------------------------------------

#[test]
fn d1_retangulo_600x400_com_50_para_dentro_e_500x300() {
    // 600 x 400 mm, canto na origem. 50 mm para dentro: 600 - 2x50 = 500 por 400 - 2x50 = 300, canto em (50, 50).
    let base = retangulo(0.0, 0.0, 0.6, 0.4);
    let pts = pontos_do_contorno_paralelo_de(&base, 0.05).expect("cabe");
    assert!(iguais(
        &xy(&pts),
        &[(0.05, 0.05), (0.55, 0.05), (0.55, 0.35), (0.05, 0.35)]
    ));
}

#[test]
fn d1_retangulo_600x400_com_50_para_fora_e_700x500() {
    // 50 mm para fora: 600 + 2x50 = 700 por 400 + 2x50 = 500, canto em (-50, -50).
    let base = retangulo(0.0, 0.0, 0.6, 0.4);
    let pts = pontos_do_contorno_paralelo_de(&base, -0.05).expect("cabe");
    assert!(iguais(
        &xy(&pts),
        &[(-0.05, -0.05), (0.65, -0.05), (0.65, 0.45), (-0.05, 0.45)]
    ));
}

#[test]
fn d1_distancia_que_nao_cabe_no_retangulo_e_recusada() {
    // A metade da menor largura, 200 mm, é o limite: a 250 mm os lados paralelos se encontram (vizinhos paralelos).
    let base = retangulo(0.0, 0.0, 0.6, 0.4);
    assert_eq!(
        pontos_do_contorno_paralelo_de(&base, 0.25),
        Err(ErroDesenho::NaoCabe)
    );
    // E a 199 mm cabe: sobra 2 mm de altura.
    assert!(pontos_do_contorno_paralelo_de(&base, 0.199).is_ok());
}

#[test]
fn d1_octogono_regular_muda_o_apotema_de_d() {
    // Octógono de raio R = 0,2 m: apótema a = R cos(pi/8). Para dentro 0,05: apótema a - 0,05, e cada vértice sai no
    // raio (a - 0,05) / cos(pi/8). Confere o raio de todos os vértices.
    let n = 8;
    let r = 0.2;
    let base: Vec<DVec3> = (0..n)
        .map(|k| {
            let t = 2.0 * PI * k as f64 / n as f64;
            p(r * t.cos(), r * t.sin(), 0.0)
        })
        .collect();
    let a = r * (PI / n as f64).cos();
    let raio_esperado = (a - 0.05) / (PI / n as f64).cos();
    let pts = pontos_do_contorno_paralelo_de(&base, 0.05).expect("cabe");
    assert_eq!(pts.len(), n);
    for q in pts {
        assert!(perto(q.length(), raio_esperado), "raio {}", q.length());
    }
}

#[test]
fn d1_vertice_no_meio_de_um_lado_nao_atrapalha() {
    // Retângulo 600 x 400 com um vértice em (300, 0), no meio do lado de baixo: é o mesmo retângulo, 4 cantos.
    // Para dentro 50: 500 x 300 de novo, canto em (50, 50). Sem juntar o colineares a interseção não existe.
    let base = vec![
        p(0.0, 0.0, 0.0),
        p(0.3, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.4, 0.0),
        p(0.0, 0.4, 0.0),
    ];
    let pts = pontos_do_contorno_paralelo_de(&base, 0.05).expect("cabe");
    assert!(iguais(
        &xy(&pts),
        &[(0.05, 0.05), (0.55, 0.05), (0.55, 0.35), (0.05, 0.35)]
    ));
}

#[test]
fn d1_l_com_canto_reentrante_para_dentro() {
    // L: (0,0) (600,0) (600,200) (300,200) (300,400) (0,400), em mm. Para dentro 50: o lado y=200 desce a y=150, o x=300
    // vai a x=250, e os lados externos andam 50. Vértices: (50,50) (550,50) (550,150) (250,150) (250,350) (50,350).
    // Área: 500 x 100 + 200 x 200 = 90 000 mm² (a L inteira tem 180 000 mm²).
    let base = vec![
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.2, 0.0),
        p(0.3, 0.2, 0.0),
        p(0.3, 0.4, 0.0),
        p(0.0, 0.4, 0.0),
    ];
    let pts = pontos_do_contorno_paralelo_de(&base, 0.05).expect("cabe");
    assert!(iguais(
        &xy(&pts),
        &[
            (0.05, 0.05),
            (0.55, 0.05),
            (0.55, 0.15),
            (0.25, 0.15),
            (0.25, 0.35),
            (0.05, 0.35)
        ]
    ));
}

#[test]
fn d1_l_com_canto_reentrante_para_fora() {
    // Mesma L, para fora 50: o canto reentrante vai para (350, 250). Vértices: (-50,-50) (650,-50) (650,250) (350,250)
    // (350,450) (-50,450).
    let base = vec![
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.2, 0.0),
        p(0.3, 0.2, 0.0),
        p(0.3, 0.4, 0.0),
        p(0.0, 0.4, 0.0),
    ];
    let pts = pontos_do_contorno_paralelo_de(&base, -0.05).expect("cabe");
    assert!(iguais(
        &xy(&pts),
        &[
            (-0.05, -0.05),
            (0.65, -0.05),
            (0.65, 0.25),
            (0.35, 0.25),
            (0.35, 0.45),
            (-0.05, 0.45)
        ]
    ));
}

#[test]
fn d1_canto_chanfrado_menor_que_a_distancia_some_e_os_vizinhos_se_encontram() {
    // Quadrado 300 x 300 com o canto (0,0) cortado por um chanfro de 20 mm nos dois lados. O chanfro some quando os
    // lados vizinhos se encontram: t = 20 / (2 - raiz(2)) = 34,14 mm. Aí o canto é (34,14; 34,14) e anda até (50, 50)
    // com os 50 mm. O resultado é o quadrado 200 x 200 de (50,50) a (250,250): 4 vértices.
    let base = vec![
        p(0.02, 0.0, 0.0),
        p(0.3, 0.0, 0.0),
        p(0.3, 0.3, 0.0),
        p(0.0, 0.3, 0.0),
        p(0.0, 0.02, 0.0),
    ];
    let pts = pontos_do_contorno_paralelo_de(&base, 0.05).expect("cabe");
    assert!(iguais(
        &xy(&pts),
        &[(0.05, 0.05), (0.25, 0.05), (0.25, 0.25), (0.05, 0.25)]
    ));
}

// ----- D3: provas pela porta do modelo -------------------------------------------------------------------------------

#[test]
fn d3_retangulo_livre_600x400_com_50_grava_face_500x300_e_fica_fechado() {
    // Retângulo solto no piso (sem grupo): ganha uma face de 500 x 300 = 0,15 m² dentro, com a face de fora em anel.
    let mut m = ModeloLivre::novo();
    desenhar_retangulo(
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
    .expect("o retângulo entra");
    let externa = maior_face_plana(&m, 0.0);
    let antes = m.modelo().faces.len();
    let d = contorno_paralelo(&mut m, externa, 0.05, None).expect("cabe");
    assert!(d.mudou);
    assert!(m.modelo().faces.len() > antes);
    // a face de 0,15 m²: a de dentro
    let dentro = m
        .modelo()
        .faces
        .keys()
        .filter(|id| perto(area(&m, **id), 0.15))
        .count();
    assert_eq!(dentro, 1);
}

#[test]
fn d3_contorno_que_ja_existe_nao_muda_nada() {
    // Depois de gravar 50 para dentro, gravar de novo o mesmo contorno não cria nada: mudou = false.
    let mut m = ModeloLivre::novo();
    desenhar_retangulo(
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
    .expect("o retângulo entra");
    let externa = maior_face_plana(&m, 0.0);
    contorno_paralelo(&mut m, externa, 0.05, None).expect("cabe");
    let depois = texto(&m);
    let d = contorno_paralelo(&mut m, externa, 0.05, None).expect("cabe");
    assert!(!d.mudou, "gravar o mesmo contorno disse que mudou");
    assert_eq!(texto(&m), depois);
}

#[test]
fn d3_distancia_grande_demais_recusa_e_o_modelo_fica_como_estava() {
    // 250 mm num retângulo de 400 mm de altura: não cabe. Recusa com a frase, e o modelo não muda.
    let mut m = ModeloLivre::novo();
    desenhar_retangulo(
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
    .expect("o retângulo entra");
    let externa = maior_face_plana(&m, 0.0);
    let antes = texto(&m);
    let erro = contorno_paralelo(&mut m, externa, 0.25, None).expect_err("não cabe");
    assert_eq!(erro, ErroDesenho::NaoCabe);
    assert_eq!(erro.to_string(), "Essa distância não cabe neste contorno.");
    assert_eq!(texto(&m), antes);
}

#[test]
fn d3_distancia_nao_numerica_e_medida_recusada_sem_mudar_nada() {
    // NaN e infinito são `Medida` (a frase de número), nunca chegam ao modelo.
    let mut m = ModeloLivre::novo();
    desenhar_retangulo(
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
    .expect("o retângulo entra");
    let externa = maior_face_plana(&m, 0.0);
    let antes = texto(&m);
    for d in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let erro = contorno_paralelo(&mut m, externa, d, None).expect_err("recusa");
        assert!(matches!(erro, ErroDesenho::Medida(_)), "{d}: {erro:?}");
    }
    assert_eq!(texto(&m), antes);
}

#[test]
fn d3_distancia_menor_que_0_01_mm_nao_e_desenho() {
    // 0,005 mm: recusa com `Medida`, o modelo não muda.
    let mut m = ModeloLivre::novo();
    desenhar_retangulo(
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
    .expect("o retângulo entra");
    let externa = maior_face_plana(&m, 0.0);
    let erro = contorno_paralelo(&mut m, externa, 0.000005, None).expect_err("recusa");
    assert!(matches!(erro, ErroDesenho::Medida(_)));
}

#[test]
fn d3_prevista_e_gravada_usam_os_mesmos_pontos() {
    // A conta da prévia (`pontos_do_contorno_paralelo`) é a que a gravação usa: os cantos do quadrado 500 x 300 saem
    // iguais nos dois caminhos. Sem o modelo, a prévia usa o contorno guardado (`_de`), e tem de dar o mesmo.
    let mut m = ModeloLivre::novo();
    desenhar_retangulo(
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
    .expect("o retângulo entra");
    let externa = maior_face_plana(&m, 0.0);
    let da_face = pontos_do_contorno_paralelo(&m, externa, 0.05).expect("cabe");
    let do_guardado =
        pontos_do_contorno_paralelo_de(&m.modelo().pts(&m.modelo().faces[&externa].outer), 0.05)
            .expect("cabe");
    assert_eq!(da_face, do_guardado);
    assert!(iguais(
        &xy(&da_face),
        &[(0.05, 0.05), (0.55, 0.05), (0.55, 0.35), (0.05, 0.35)]
    ));
}

#[test]
fn d3_face_inclinada_fica_no_plano_dela() {
    // Retângulo 600 x 400 num plano inclinado (eixo u = (cos 30, 0, sin 30), v = (0, 1, 0)). Para dentro 50: 500 x 300,
    // e todos os pontos continuam no plano (distância ao plano de origem zero, a menos de 1e-9).
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let u = p(c, 0.0, s);
    let v = p(0.0, 1.0, 0.0);
    let o = p(0.0, 0.0, 1.0);
    let cantos = [o, o + u * 0.6, o + u * 0.6 + v * 0.4, o + v * 0.4];
    let base: Vec<DVec3> = cantos.to_vec();
    let pts = pontos_do_contorno_paralelo_de(&base, 0.05).expect("cabe");
    let n = u.cross(v);
    for q in &pts {
        assert!((*q - o).dot(n).abs() < 1e-9);
    }
    // o canto anda 50 mm em u e 50 em v: (o + 0,05 u + 0,05 v)
    assert!((pts[0] - (o + u * 0.05 + v * 0.05)).length() < 1e-9);
    // e grava: a face de dentro tem 0,15 m²
    let mut m = ModeloLivre::novo();
    desenhar_retangulo(&mut m, None, cantos, None).expect("o retângulo inclinado entra");
    let externa = m
        .modelo()
        .faces
        .keys()
        .copied()
        .max_by(|a, b| {
            m.modelo()
                .face_area(*a)
                .total_cmp(&m.modelo().face_area(*b))
        })
        .expect("uma face");
    contorno_paralelo(&mut m, externa, 0.05, None).expect("cabe");
    let achou = m.modelo().faces.keys().any(|id| perto(area(&m, *id), 0.15));
    assert!(achou);
}

#[test]
fn d3_tampo_da_caixa_segue_fechado_e_com_o_mesmo_volume() {
    // Caixa 0,6 x 0,4 x 0,75 m: volume 0,18 m³. Contorno de 50 mm no topo, para dentro: a caixa segue sólida e fechada,
    // com o mesmo volume (o contorno não cria volume nem abre casca).
    let mut m = ModeloLivre::novo();
    let g = prisma(&mut m, &retangulo(0.0, 0.0, 0.6, 0.4), 0.75);
    let topo = maior_face_plana(&m, 0.75);
    contorno_paralelo(&mut m, topo, 0.05, None).expect("cabe");
    let v = volume(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.18), "volume {v}");
    // e o contorno novo entrou no grupo da caixa
    let do_grupo = m
        .modelo()
        .faces
        .values()
        .filter(|f| f.group == Some(g))
        .count();
    assert!(do_grupo >= 7, "{do_grupo} faces no grupo");
}

#[test]
fn d3_anel_puxado_leva_o_miolo_para_baixo() {
    // Caixa 0,6 x 0,4 x 0,75 m; contorno de 50 mm no topo para dentro: o miolo é 0,5 x 0,3 = 0,15 m². Puxar o miolo
    // 0,2 m para baixo tira 0,15 x 0,2 = 0,03 m³: volume 0,18 - 0,03 = 0,15 m³ (a gaveta).
    let mut m = ModeloLivre::novo();
    let g = prisma(&mut m, &retangulo(0.0, 0.0, 0.6, 0.4), 0.75);
    let topo = maior_face_plana(&m, 0.75);
    contorno_paralelo(&mut m, topo, 0.05, None).expect("cabe");
    let miolo = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|id| perto(area(&m, *id), 0.15))
        .find(|id| m.modelo().faces[id].group == Some(g))
        .expect("o miolo");
    let r = puxar(&mut m, miolo, -0.2, None).expect("a gaveta cabe");
    assert!(r.mudou);
    let v = volume(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.15), "volume {v}");
}

#[test]
fn d3_contorno_para_fora_do_tampo_fica_no_plano_da_face() {
    // Para fora de uma face do tampo, o contorno cai no ar: fica no plano dela, no grupo da face (como o retângulo que
    // passa da borda). O volume da caixa não muda.
    let mut m = ModeloLivre::novo();
    let g = prisma(&mut m, &retangulo(0.0, 0.0, 0.6, 0.4), 0.75);
    let topo = maior_face_plana(&m, 0.75);
    let d = contorno_paralelo(&mut m, topo, -0.05, None).expect("cabe");
    assert!(d.mudou);
    // Referência (o contrato, item 7): o Retângulo que passa da borda do tampo também deixa o grupo sem sólido fechado,
    // porque a face que sai no ar é uma folha. Aqui o mesmo: sem volume, mas as faces novas são do grupo e no plano.
    let mut ref_m = ModeloLivre::novo();
    let ref_g = prisma(&mut ref_m, &retangulo(0.0, 0.0, 0.6, 0.4), 0.75);
    let cantos = [
        p(0.5, 0.1, 0.75),
        p(0.7, 0.1, 0.75),
        p(0.7, 0.3, 0.75),
        p(0.5, 0.3, 0.75),
    ];
    desenhar_retangulo(&mut ref_m, Some(ref_g), cantos, None)
        .expect("o retângulo que passa da borda entra");
    assert_eq!(volume(&ref_m, ref_g), None);
    assert_eq!(volume(&m, g), None);
    for id in &d.faces {
        let f = &m.modelo().faces[id];
        assert_eq!(f.group, Some(g));
        for q in m.modelo().pts(&f.outer) {
            assert!((q.z - 0.75).abs() < 1e-9);
        }
    }
}

#[test]
fn d3_contorno_que_cruza_um_furo_e_partido_como_o_retangulo() {
    // Topo 0,6 x 0,4 com um retângulo de furo em x 0,48..0,56, y 0,10..0,20 (ele cruza a linha x = 0,55 do contorno de
    // 50 mm). O contorno não é recusado: parte a face como o retângulo faria. O volume segue 0,18 m³.
    let mut m = ModeloLivre::novo();
    let g = prisma(&mut m, &retangulo(0.0, 0.0, 0.6, 0.4), 0.75);
    let topo = maior_face_plana(&m, 0.75);
    let cantos = [
        p(0.48, 0.10, 0.75),
        p(0.56, 0.10, 0.75),
        p(0.56, 0.20, 0.75),
        p(0.48, 0.20, 0.75),
    ];
    desenhar_retangulo(&mut m, Some(g), cantos, None).expect("o furo entra");
    let externa = m
        .modelo()
        .faces
        .keys()
        .copied()
        .find(|id| {
            let f = &m.modelo().faces[id];
            f.group == Some(g) && !f.holes.is_empty() && m.modelo().normal(*id).z > 0.99
        })
        .unwrap_or(topo);
    let r = contorno_paralelo(&mut m, externa, 0.05, None);
    assert!(r.is_ok(), "{r:?}");
    let v = volume(&m, g).expect("sólido fechado");
    assert!(perto(v, 0.18), "volume {v}");
}

#[test]
fn d3_pontos_do_contorno_ignoram_furos_so_olham_o_externo() {
    // A conta é só do contorno externo: 4 vértices, mesmo com um furo dentro da face.
    let mut m = ModeloLivre::novo();
    let _g = prisma(&mut m, &retangulo(0.0, 0.0, 0.6, 0.4), 0.75);
    let topo = maior_face_plana(&m, 0.75);
    let pts = pontos_do_contorno_paralelo(&m, topo, 0.05).expect("cabe");
    assert_eq!(pts.len(), 4);
}

#[test]
fn d3_distancia_ao_contorno_dentro_e_fora() {
    // Quadrado 600 x 400 (no plano z=0). Ponto (0,3; 0,2) está dentro, a 0,2 m da lateral esquerda? Não: a 0,3 m da
    // lateral esquerda (x=0), a 0,2 m da de baixo (y=0), a 0,2 m da de cima (y=0,4), e a 0,3 m da direita: a mais
    // perto é 0,2 m. Ponto (-0,1; 0,2) está fora, a 0,1 m da lateral esquerda.
    let base = retangulo(0.0, 0.0, 0.6, 0.4);
    let (d, dentro) =
        desenho::distancia_ao_contorno(&base, p(0.3, 0.2, 0.0)).expect("tem contorno");
    assert!(dentro);
    assert!(perto(d, 0.2), "{d}");
    let (d, dentro) =
        desenho::distancia_ao_contorno(&base, p(-0.1, 0.2, 0.0)).expect("tem contorno");
    assert!(!dentro);
    assert!(perto(d, 0.1), "{d}");
}

// ----- D3: campanha com polígonos convexos e em L ----------------------------------------------------------------------

/// Gerador pseudoaleatório (xorshift), a mesma sequência em toda rodada.
struct Sorteio(u64);
impl Sorteio {
    fn prox(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// Número em [0, 1).
    fn real(&mut self) -> f64 {
        (self.prox() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Área com sinal (m²) de um contorno 2D (x, y).
fn area_xy(pts: &[DVec3]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| pts[i].x * pts[(i + 1) % n].y - pts[(i + 1) % n].x * pts[i].y)
        .sum::<f64>()
        / 2.0
}

#[test]
fn d3_campanha_convexos_cada_vertice_fica_no_semiplano_de_cada_lado() {
    // Propriedade: num polígono convexo, o contorno deslocado é a interseção dos semiplanos dos lados deslocados de d.
    // Então cada vértice satisfaz todas as desigualdades, com igualdade em dois lados. Sorteia polígonos regulares de
    // 3 a 12 lados, raios de 0,1 a 0,5 m e distâncias de -0,08 a 0,08 m (só as que cabem).
    let mut r = Sorteio(0x9e3779b97f4a7c15);
    let mut cabem = 0;
    for _ in 0..200 {
        let n = 3 + (r.real() * 10.0) as usize;
        let raio = 0.1 + 0.4 * r.real();
        let d = -0.08 + 0.16 * r.real();
        let base: Vec<DVec3> = (0..n)
            .map(|k| {
                let t = 2.0 * PI * k as f64 / n as f64;
                p(raio * t.cos(), raio * t.sin(), 0.0)
            })
            .collect();
        let Ok(pts) = pontos_do_contorno_paralelo_de(&base, d) else {
            // Só pode recusar quando o lado some (d passa do apótema para dentro).
            assert!(d > 0.0, "n {n} raio {raio} d {d}: recusou para fora");
            continue;
        };
        cabem += 1;
        assert_eq!(pts.len(), n, "n {n} raio {raio} d {d}");
        for q in &pts {
            assert!(q.is_finite());
            for i in 0..n {
                let a = base[i];
                let b = base[(i + 1) % n];
                let e = (b - a).normalize();
                // normal para dentro (anti-horário)
                let m = p(-e.y, e.x, 0.0);
                let c = a.dot(m);
                assert!(q.dot(m) >= c + d - 1e-9, "fora do semiplano: n {n} d {d}");
            }
        }
    }
    assert!(cabem > 100, "poucas distâncias couberam: {cabem}");
}

#[test]
fn d3_campanha_l_area_muda_no_sentido_de_d() {
    // Propriedade em L: para dentro a área diminui; para fora ela cresce. Os resultados que não cabem são recusados, e
    // o modelo (aqui só a conta) não tem NaN nem infinito.
    let mut r = Sorteio(0x2545f4914f6cdd1d);
    let mut cabem = 0;
    for _ in 0..200 {
        let w = 0.2 + 0.4 * r.real();
        let h = 0.2 + 0.4 * r.real();
        let fw = 0.2 + (w - 0.2) * r.real();
        let fh = 0.2 + (h - 0.2) * r.real();
        // L: (0,0) (w,0) (w,fh) (fw,fh) (fw,h) (0,h)
        let base = vec![
            p(0.0, 0.0, 0.0),
            p(w, 0.0, 0.0),
            p(w, fh, 0.0),
            p(fw, fh, 0.0),
            p(fw, h, 0.0),
            p(0.0, h, 0.0),
        ];
        let d = -0.06 + 0.12 * r.real();
        if d.abs() < 1e-3 {
            continue;
        }
        let a0 = area_xy(&base).abs();
        if let Ok(pts) = pontos_do_contorno_paralelo_de(&base, d) {
            cabem += 1;
            for q in &pts {
                assert!(q.is_finite());
            }
            let a1 = area_xy(&pts).abs();
            if d > 0.0 {
                assert!(a1 < a0, "para dentro, a área cresceu: {a0} -> {a1}");
            } else {
                assert!(a1 > a0, "para fora, a área diminuiu: {a0} -> {a1}");
            }
        }
    }
    assert!(cabem > 100, "poucas distâncias couberam: {cabem}");
}

#[test]
fn d1_contorno_que_se_cruza_e_recusado_sem_mudar_nada() {
    // Chevron: (0,0) (1,0) (1,1) (0,5;0,6) (0,1) em metros, com o canto reentrante em (0,5; 0,6). Para dentro d, o canto
    // reentrante desce para y = 0,6 - 1,28 d (conta: as duas retas dos lados do canto, somadas) e cruza o lado de baixo
    // (y = d) em d = 0,6 / 2,28 = 0,263 m. Até 0,26 m cabe (5 vértices); a 0,30 m se cruza: recusa, sem nenhum lado que
    // tenha sumido antes (os vizinhos do canto não são paralelos), então é a checagem de cruzamento que recusa.
    let base = vec![
        p(0.0, 0.0, 0.0),
        p(1.0, 0.0, 0.0),
        p(1.0, 1.0, 0.0),
        p(0.5, 0.6, 0.0),
        p(0.0, 1.0, 0.0),
    ];
    assert_eq!(
        pontos_do_contorno_paralelo_de(&base, 0.26)
            .expect("cabe")
            .len(),
        5
    );
    assert_eq!(
        pontos_do_contorno_paralelo_de(&base, 0.30),
        Err(ErroDesenho::NaoCabe)
    );
}

#[test]
fn d2_circulo_offset_arestas_novas_formam_uma_curva_so() {
    // Círculo de 24 lados, raio R = 0,2 m, num disco solto. Apótema a = R cos(pi/24). Para dentro 0,05: cada vértice do
    // contorno novo sai no raio R - 0,05 / cos(pi/24). As 24 arestas novas recebem uma `curve` nova, a mesma para todas,
    // diferente da do círculo (apagar uma apaga a outra inteira).
    let mut m = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.0, 0.0, 0.0),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.2,
        24,
        None,
    )
    .expect("o círculo entra");
    let disco = m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.outer.len() == 24)
        .map(|(id, _)| *id)
        .expect("o disco");
    let curva_do_circulo = m
        .modelo()
        .edges
        .values()
        .find_map(|e| e.curve)
        .expect("o círculo tem curva");
    let raio_esperado = 0.2 - 0.05 / (PI / 24.0).cos();
    for q in pontos_do_contorno_paralelo(&m, disco, 0.05).expect("cabe") {
        assert!(perto(q.length(), raio_esperado), "raio {}", q.length());
    }
    let d = contorno_paralelo(&mut m, disco, 0.05, None).expect("cabe");
    let novas: Vec<Id> = d
        .arestas
        .iter()
        .copied()
        .filter(|id| m.modelo().edges.get(id).and_then(|e| e.curve).is_some())
        .collect();
    assert_eq!(novas.len(), 24, "as 24 arestas novas com curva");
    let curvas: std::collections::BTreeSet<Id> = novas
        .iter()
        .filter_map(|id| m.modelo().edges[id].curve)
        .collect();
    assert_eq!(curvas.len(), 1, "uma curva só para o contorno novo");
    assert!(!curvas.contains(&curva_do_circulo));
}

/// Há um cruzamento próprio entre dois lados que não são vizinhos (conta por força bruta, com folga de 1 nm).
fn se_cruza_si(pts: &[DVec3]) -> bool {
    let n = pts.len();
    let orient = |a: DVec3, b: DVec3, c: DVec3| (b - a).x * (c - a).y - (b - a).y * (c - a).x;
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let (c, d) = (pts[j], pts[(j + 1) % n]);
            let d1 = orient(c, d, a);
            let d2 = orient(c, d, b);
            let d3 = orient(a, b, c);
            let d4 = orient(a, b, d);
            if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
                return true;
            }
        }
    }
    false
}

#[test]
fn d1_campanha_poligonos_estrelados_resultado_aceito_nunca_se_cruza() {
    // Propriedade: todo contorno deslocado que a conta aceita é um polígono simples, com a mesma orientação do original.
    // Polígonos estrelados (raios sorteados, ângulos em ordem, então podem ser côncavos) de 5 a 12 vértices, distâncias
    // de -0,15 a 0,15 m. Quem não cabe é recusado; quem cabe não se cruza.
    let mut r = Sorteio(0x51afd7ed558ccd);
    let mut aceitos = 0;
    for _ in 0..400 {
        let n = 5 + (r.real() * 8.0) as usize;
        let mut angulos: Vec<f64> = (0..n).map(|_| 2.0 * PI * r.real()).collect();
        angulos.sort_by(|a, b| a.total_cmp(b));
        let base: Vec<DVec3> = angulos
            .iter()
            .map(|t| {
                let raio = 0.1 + 0.4 * r.real();
                p(raio * t.cos(), raio * t.sin(), 0.0)
            })
            .collect();
        let d = -0.15 + 0.3 * r.real();
        if let Ok(pts) = pontos_do_contorno_paralelo_de(&base, d) {
            aceitos += 1;
            assert!(!se_cruza_si(&pts), "contorno cruzado aceito: n {n} d {d}");
        }
    }
    assert!(aceitos > 50, "poucos aceitos: {aceitos}");
}

// ----- revisão da parte D ---------------------------------------------------------------------------------------------

#[test]
fn d3_grupo_bloqueado_recusa_e_nada_muda() {
    // O grupo da caixa bloqueado: a mesma recusa do Retângulo no mesmo grupo, e o modelo fica como estava.
    let mut m = ModeloLivre::novo();
    let g = prisma(&mut m, &retangulo(0.0, 0.0, 0.6, 0.4), 0.75);
    let topo = maior_face_plana(&m, 0.75);
    m.operar(None, |mo| {
        if let Some(grupo) = mo.groups.get_mut(&g) {
            grupo.locked = true;
        }
        Ok(())
    })
    .expect("bloqueia");
    let antes = texto(&m);
    let erro = contorno_paralelo(&mut m, topo, 0.05, None).expect_err("bloqueado");
    let cantos = [
        p(0.05, 0.05, 0.75),
        p(0.55, 0.05, 0.75),
        p(0.55, 0.35, 0.75),
        p(0.05, 0.35, 0.75),
    ];
    let do_retangulo = desenhar_retangulo(&mut m, Some(g), cantos, None).expect_err("bloqueado");
    assert_eq!(erro, do_retangulo);
    assert!(erro.to_string().contains("bloqueado"), "{erro}");
    assert_eq!(texto(&m), antes);
}

#[test]
fn d3_perto_do_sumico_grava_o_contorno_inteiro_ou_recusa() {
    // Quadrado e círculos com o contorno novo quase num ponto (de 1 mm a 1 nm do sumiço). Ou nasce uma face com os n
    // lados da prévia, ou recusa e nada muda: nunca uma aresta perdida nem um círculo com menos lados (o núcleo solda
    // pontos a 1 µm).
    for n in [4usize, 24, 360] {
        for r in [0.005, 0.05, 0.3] {
            for folga in [1e-3, 1e-4, 1e-5, 5e-6, 2e-6, 1e-6, 5e-7, 1e-7, 1e-9] {
                let mut m = ModeloLivre::novo();
                let (c, z, x) = (p(0.3, 0.2, 0.0), DVec3::Z, DVec3::X);
                desenho::desenhar_circulo(&mut m, None, c, z, x, r, n, None).expect("entra");
                let f = maior_face_plana(&m, 0.0);
                let antes = texto(&m);
                let (arestas, faces) = (m.modelo().edges.len(), m.modelo().faces.len());
                let d = r * (PI / n as f64).cos() - folga;
                match contorno_paralelo(&mut m, f, d, None) {
                    Ok(_) => {
                        let nasceram = (
                            m.modelo().edges.len() - arestas,
                            m.modelo().faces.len() - faces,
                        );
                        assert_eq!(nasceram, (n, 1), "n {n} r {r} folga {folga:e}");
                    }
                    Err(_) => assert_eq!(texto(&m), antes, "n {n} r {r} folga {folga:e}"),
                }
            }
        }
    }
}

#[test]
fn d3_anel_solto_puxado_100_e_fechado_com_o_miolo_no_piso() {
    // Caixilho: retângulo solto de 600 x 400, contorno de 50 para dentro, o anel puxado 100 mm. Volume da casca do anel:
    // (0,6 x 0,4 - 0,5 x 0,3) x 0,1 = 0,009 m³. O miolo de 0,15 m² continua no piso, com o vão aberto em cima.
    let mut m = ModeloLivre::novo();
    let c = retangulo(0.0, 0.0, 0.6, 0.4);
    desenhar_retangulo(&mut m, None, [c[0], c[1], c[2], c[3]], None).expect("entra");
    let externa = maior_face_plana(&m, 0.0);
    contorno_paralelo(&mut m, externa, 0.05, None).expect("cabe");
    let achar = |m: &ModeloLivre, furos: usize| {
        *m.modelo()
            .faces
            .iter()
            .find(|(_, f)| f.holes.len() == furos)
            .expect("a face")
            .0
    };
    let (anel, miolo) = (achar(&m, 1), achar(&m, 0));
    assert!(puxar(&mut m, anel, 0.1, None).expect("puxa").mudou);
    let modelo = m.modelo();
    assert!(perto(modelo.face_area(miolo), 0.15));
    assert!(
        modelo
            .pts(&modelo.faces[&miolo].outer)
            .iter()
            .all(|q| q.z == 0.0)
    );
    let mut usos = std::collections::BTreeMap::new();
    let mut volume = 0.0;
    for (id, f) in modelo.faces.iter().filter(|(id, _)| **id != miolo) {
        for l in f.loops() {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                *usos.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        let furos: Vec<Vec<DVec3>> = f.holes.iter().map(|h| modelo.pts(h)).collect();
        let tris =
            sketchcraft::geom::triangulate(&modelo.pts(&f.outer), &furos, modelo.normal(*id));
        volume += tris
            .iter()
            .map(|t| t[0].dot(t[1].cross(t[2])) / 6.0)
            .sum::<f64>();
    }
    assert!(usos.values().all(|n| *n == 2), "a casca do anel não fecha");
    assert!(perto(volume, 0.009), "volume {volume}");
}

#[test]
fn d1_aceito_numa_distancia_e_aceito_em_toda_fracao_dela() {
    // Um contorno que se divide em dois no meio do caminho e volta a parecer simples seria aceito em d e recusado antes
    // dela. Halteres (duas salas e um corredor), peças em C e estrelas, para dentro e para fora: aceito em d, aceito em
    // cada 1/16 de d, e todo canto do contorno novo está a pelo menos |d| do antigo.
    let mut r = Sorteio(0x7c15_9e37_79b9_7f4a);
    let mut aceitos = 0;
    for k in 0..900 {
        let mut f = |a: f64, b: f64| a + (b - a) * r.real();
        let base: Vec<DVec3> = match k % 3 {
            0 => {
                let (a, b, l, c) = (f(0.1, 0.5), f(0.1, 0.5), f(0.05, 0.5), f(0.02, 0.09));
                let i = f(-0.05, 0.05);
                [
                    (0.0, 0.0),
                    (a, i),
                    (a, 0.2),
                    (a + l, 0.2),
                    (a + l, 0.0),
                    (a + l + b, i),
                    (a + l + b, 0.5),
                    (a + l, 0.5),
                    (a + l, 0.2 + c),
                    (a, 0.2 + c),
                    (a, 0.45),
                    (0.0, 0.5),
                ]
                .iter()
                .map(|(x, y)| p(*x, *y, 0.0))
                .collect()
            }
            1 => {
                let (w, h) = (f(0.3, 1.0), f(0.3, 1.0));
                let (b1, b2, g) = (f(0.03, 0.13), f(0.03, 0.13), f(0.03, 0.2));
                [
                    (0.0, 0.0),
                    (w, 0.0),
                    (w, b1),
                    (g, b1),
                    (g, h - b2),
                    (w, h - b2),
                    (w, h),
                    (0.0, h),
                ]
                .iter()
                .map(|(x, y)| p(*x, *y, 0.0))
                .collect()
            }
            _ => (0..12)
                .map(|i| {
                    let (t, q) = (2.0 * PI * i as f64 / 12.0, f(0.1, 0.6));
                    p(q * t.cos(), q * t.sin(), 0.0)
                })
                .collect(),
        };
        let d = f(-0.1, 0.12);
        let Ok(pts) = pontos_do_contorno_paralelo_de(&base, d) else {
            continue;
        };
        aceitos += 1;
        for q in &pts {
            let (h, dentro) = desenho::distancia_ao_contorno(&base, *q).expect("plano");
            assert!(h >= d.abs() - 2e-9, "{k}: canto a {h}, menos que {d}");
            assert_eq!(dentro, d > 0.0, "{k}: canto do lado errado");
        }
        for i in 1..16 {
            let fracao = d * f64::from(i) / 16.0;
            assert!(
                pontos_do_contorno_paralelo_de(&base, fracao).is_ok(),
                "{k}: aceito em {d} e recusado em {fracao}"
            );
        }
    }
    assert!(aceitos > 200, "poucos aceitos: {aceitos}");
}
