//! Peça do desenho como chapa: medidas, posição, eixos e o canto, em milímetros.
//! Medidas inventadas, em milímetros. Os ajudantes seguem os de `tests/peca_fechada.rs`. Tolerância de 1e-6 mm, salvo
//! onde o teste diz outra.

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;
use std::time::Duration;

use glam::{DMat4, DVec3};
use modelo::{Id, Material as MaterialDoProjeto};
use modelo_livre::desenho;
use modelo_livre::juntar::{Juntado, juntar};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::placa::{MotivoDeFicar, PecaDoDesenho, PlacaPlana, pecas_do_desenho};
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::transformar;
use modelo_livre::{AlvoRef, ModeloLivre};
use sketchcraft::model::{Definition, Face, Instance, Vertex};

const TOL_MM: f64 = 1e-6;
const CIMA: DVec3 = DVec3::Z;

/// Ponto em milímetros, convertido para metros (o núcleo trabalha em metros).
fn pm(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z) / 1000.0
}

fn perto_vec(obtido: DVec3, esperado: DVec3, tol: f64) -> bool {
    obtido.distance(esperado) <= tol
}

/// Desenha uma caixa de `lados_mm` (x, y, z) com o canto mínimo em `o_mm`: retângulo no chão, puxado para cima.
fn desenha_caixa(m: &mut ModeloLivre, o_mm: [f64; 3], lados_mm: [f64; 3]) {
    let o = pm(o_mm[0], o_mm[1], o_mm[2]);
    let (l0, l1) = (lados_mm[0] / 1000.0, lados_mm[1] / 1000.0);
    let cantos = [
        o,
        o + DVec3::new(l0, 0.0, 0.0),
        o + DVec3::new(l0, l1, 0.0),
        o + DVec3::new(0.0, l1, 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, cantos, None).expect("retângulo da caixa");
    puxa_para_cima(m, d.faces[0], lados_mm[2] / 1000.0);
}

/// Puxa a face para o lado da normal (igual ao `puxa` de `tests/peca_fechada.rs`).
fn puxa_para_cima(m: &mut ModeloLivre, face: u32, altura: f64) {
    let s = if m.modelo().normal(face).z > 0.0 {
        altura
    } else {
        -altura
    };
    puxar(m, face, s, None).expect("puxar");
}

/// Caixa em grupo do usuário "Peca" (como o `agrupa` de `tests/peca_fechada.rs`).
fn agrupa_caixa(m: &mut ModeloLivre, o_mm: [f64; 3], lados_mm: [f64; 3]) {
    let antes: std::collections::BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    desenha_caixa(m, o_mm, lados_mm);
    let novas: Vec<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    m.operar(None, |x| {
        x.group(&novas, "Peca".into())?;
        Ok(())
    })
    .expect("agrupar");
}

fn todas_as_faces(m: &ModeloLivre) -> Vec<AlvoRef> {
    m.modelo().faces.keys().map(|f| AlvoRef::Face(*f)).collect()
}

/// Gira todas as faces do modelo pela matriz `t`.
fn gira(m: &mut ModeloLivre, t: DMat4) {
    let alvos = todas_as_faces(m);
    transformar(m, &alvos, t, None).expect("girar");
}

fn pecas(m: &ModeloLivre) -> Vec<PecaDoDesenho> {
    pecas_do_desenho(m, CIMA)
}

/// A medida da única peça do desenho; qualquer outro resultado derruba o teste com o motivo.
fn placa_unica(m: &ModeloLivre) -> PlacaPlana {
    let todas = pecas(m);
    assert_eq!(todas.len(), 1, "uma peça: {todas:?}");
    match &todas[0].medida {
        Ok(pl) => pl.clone(),
        Err(motivo) => panic!("a peça não é placa: {motivo}"),
    }
}

/// Os vértices do modelo, em milímetros.
fn vertices_mm(m: &ModeloLivre) -> Vec<DVec3> {
    m.modelo().vertices.values().map(|v| v.p * 1000.0).collect()
}

/// Os 8 cantos da caixa a partir de `canto + eixos`: a face principal e a do verso, com comprimento e largura.
fn cantos_reconstruidos(pl: &PlacaPlana) -> Vec<DVec3> {
    let c = pl.eixo_comprimento * pl.comprimento_mm;
    let w = pl.eixo_largura * pl.largura_mm;
    let n = pl.normal * -pl.espessura_mm;
    let mut saida = Vec::new();
    for s in [0.0, 1.0] {
        for t in [0.0, 1.0] {
            for k in [0.0, 1.0] {
                saida.push(pl.canto_mm + c * s + w * t + n * k);
            }
        }
    }
    saida
}

/// Área (mm²) das sobras e dos furos de uma chapa recortada: o dobro do shoelace, em µm, dividido por 2 (µm²) e por 10^6.
fn area_recortes_mm2(pl: &PlacaPlana) -> f64 {
    pl.recortes_um
        .iter()
        .map(|r| {
            let n = r.len();
            let dobro: i128 = (0..n)
                .map(|i| {
                    let (a, b) = (r[i], r[(i + 1) % n]);
                    a[0] as i128 * b[1] as i128 - b[0] as i128 * a[1] as i128
                })
                .sum();
            dobro as f64 / 2.0 / 1e6
        })
        .sum()
}

/// Confere a caixa 600 × 400 × 18 da prova 1 (comprimento, largura e espessura, eixos de mão direita).
fn confere_600_400_18(pl: &PlacaPlana) {
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 400.0).abs() <= TOL_MM,
        "largura {}",
        pl.largura_mm
    );
    assert!(
        (pl.espessura_mm - 18.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
    assert!(
        pl.eixo_comprimento
            .cross(pl.eixo_largura)
            .distance(pl.normal)
            <= 1e-9,
        "mão direita"
    );
}

#[test]
fn caixa_deitada_mede_600_400_18_com_canto_e_eixos() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    let pl = placa_unica(&m);
    confere_600_400_18(&pl);
    assert!(
        perto_vec(pl.normal, DVec3::Z, 1e-9),
        "normal +Z: {:?}",
        pl.normal
    );
    assert!(
        perto_vec(pl.canto_mm, DVec3::new(100.0, 200.0, 318.0), TOL_MM),
        "canto {:?}",
        pl.canto_mm
    );
    assert!(
        perto_vec(pl.eixo_comprimento, DVec3::X, 1e-9),
        "comprimento em +X: {:?}",
        pl.eixo_comprimento
    );
    assert!(
        perto_vec(pl.eixo_largura, DVec3::Y, 1e-9),
        "largura em +Y: {:?}",
        pl.eixo_largura
    );
}

#[test]
fn caixa_girada_mantem_medidas_e_cantos() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    gira(
        &mut m,
        DMat4::from_rotation_x(20.0_f64.to_radians())
            * DMat4::from_rotation_z(30.0_f64.to_radians()),
    );
    let pl = placa_unica(&m);
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= 1e-4,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 400.0).abs() <= 1e-4,
        "largura {}",
        pl.largura_mm
    );
    assert!(
        (pl.espessura_mm - 18.0).abs() <= 1e-4,
        "espessura {}",
        pl.espessura_mm
    );
    let verts = vertices_mm(&m);
    for c in cantos_reconstruidos(&pl) {
        assert!(
            verts.iter().any(|v| v.distance(c) <= 1e-4),
            "canto {c:?} não bate com nenhum vértice"
        );
    }
}

#[test]
fn caixas_em_pe_viram_normal_menos_x_a_esquerda_e_mais_x_a_direita() {
    let mut m = ModeloLivre::novo();
    // 18 mm de espessura em X, 400 de largura em Y, 720 de altura em Z.
    desenha_caixa(&mut m, [0.0, 0.0, 0.0], [18.0, 400.0, 720.0]);
    desenha_caixa(&mut m, [500.0, 0.0, 0.0], [18.0, 400.0, 720.0]);
    let todas = pecas(&m);
    assert_eq!(todas.len(), 2, "duas peças: {todas:?}");
    let pls: Vec<PlacaPlana> = todas
        .iter()
        .map(|p| match &p.medida {
            Ok(pl) => pl.clone(),
            Err(motivo) => panic!("a peça não é placa: {motivo}"),
        })
        .collect();
    for pl in &pls {
        assert!(
            (pl.comprimento_mm - 720.0).abs() <= TOL_MM,
            "comprimento {}",
            pl.comprimento_mm
        );
        assert!(
            perto_vec(pl.eixo_comprimento, DVec3::Z, 1e-9),
            "comprimento em Z: {:?}",
            pl.eixo_comprimento
        );
        assert!(
            (pl.espessura_mm - 18.0).abs() <= TOL_MM,
            "espessura {}",
            pl.espessura_mm
        );
    }
    assert!(
        pls.iter().any(|pl| perto_vec(pl.normal, -DVec3::X, 1e-9)),
        "uma com normal −X (a da esquerda): {pls:?}"
    );
    assert!(
        pls.iter().any(|pl| perto_vec(pl.normal, DVec3::X, 1e-9)),
        "uma com normal +X (a da direita): {pls:?}"
    );
}

#[test]
fn linha_de_borda_a_borda_na_face_de_cima_nao_muda_a_placa() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    let faces_antes = m.modelo().faces.len();
    // A linha vai de uma borda à outra da face de cima (z = 318 mm), dividindo-a em duas.
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(100.0, 400.0, 318.0),
        pm(700.0, 400.0, 318.0),
        None,
    )
    .expect("linha de borda a borda");
    assert!(
        m.modelo().faces.len() > faces_antes,
        "a linha dividiu a face"
    );
    let pl = placa_unica(&m);
    confere_600_400_18(&pl);
}

#[test]
fn linha_de_borda_a_borda_na_borda_nao_muda_a_placa() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    let faces_antes = m.modelo().faces.len();
    // Linha na lateral de y = 200 mm, de uma aresta vertical à outra, dividindo a lateral.
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(100.0, 200.0, 309.0),
        pm(700.0, 200.0, 309.0),
        None,
    )
    .expect("linha na borda");
    assert!(
        m.modelo().faces.len() > faces_antes,
        "a linha dividiu a borda"
    );
    let pl = placa_unica(&m);
    confere_600_400_18(&pl);
}

#[test]
fn peca_dentro_de_grupo_girado_mede_igual() {
    let mut m = ModeloLivre::novo();
    agrupa_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    gira(
        &mut m,
        DMat4::from_rotation_x(20.0_f64.to_radians())
            * DMat4::from_rotation_z(30.0_f64.to_radians()),
    );
    let todas = pecas(&m);
    assert_eq!(todas.len(), 1, "uma peça: {todas:?}");
    assert_eq!(todas[0].nome, "Peca", "o nome do grupo");
    assert!(todas[0].grupo.is_some(), "a peça segue no grupo");
    let pl = match &todas[0].medida {
        Ok(pl) => pl.clone(),
        Err(motivo) => panic!("a peça não é placa: {motivo}"),
    };
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= 1e-4,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 400.0).abs() <= 1e-4,
        "largura {}",
        pl.largura_mm
    );
    assert!(
        (pl.espessura_mm - 18.0).abs() <= 1e-4,
        "espessura {}",
        pl.espessura_mm
    );
}

// ---------------------------------------------------------------------------------------------------------------------
// Peças que ficam desenho, tamanhos de peça e pintura.

fn motivo_unico(m: &ModeloLivre) -> MotivoDeFicar {
    let todas = pecas(m);
    assert_eq!(todas.len(), 1, "uma peça: {todas:?}");
    match &todas[0].medida {
        Ok(pl) => panic!("a peça saiu placa, devia ficar desenho: {pl:?}"),
        Err(motivo) => *motivo,
    }
}

/// A face do modelo cuja normal aponta mais para `dir`.
fn face_virada(m: &ModeloLivre, dir: DVec3) -> u32 {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .max_by(|a, b| md.normal(*a).dot(dir).total_cmp(&md.normal(*b).dot(dir)))
        .expect("uma face")
}

/// As faces do modelo cuja normal é `dir` (quase, com cosseno acima de 0,99).
fn faces_viradas(m: &ModeloLivre, dir: DVec3) -> Vec<u32> {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .filter(|f| md.normal(*f).dot(dir) > 0.99)
        .collect()
}

/// Um retângulo em mm, no plano `z_mm`; devolve a face desenhada.
fn retangulo_mm(m: &mut ModeloLivre, x0: f64, x1: f64, y0: f64, y1: f64, z_mm: f64) -> u32 {
    let cantos = [
        pm(x0, y0, z_mm),
        pm(x1, y0, z_mm),
        pm(x1, y1, z_mm),
        pm(x0, y1, z_mm),
    ];
    desenho::desenhar_retangulo(m, None, cantos, None)
        .expect("retângulo")
        .faces[0]
}

/// Puxa a face `altura_mm` (negativo: para baixo), como o `puxa` de `tests/peca_fechada.rs`.
fn puxa_mm(m: &mut ModeloLivre, face: u32, altura_mm: f64) {
    puxa_para_cima(m, face, altura_mm / 1000.0);
}

/// Contorno fechado por linhas (mm, no plano `z_mm`), como o L de `tests/peca_fechada.rs`.
fn contorno_por_linhas(m: &mut ModeloLivre, pts_mm: &[(f64, f64)], z_mm: f64) {
    for (i, &(ax, ay)) in pts_mm.iter().enumerate() {
        let (bx, by) = pts_mm[(i + 1) % pts_mm.len()];
        desenho::desenhar_linha(m, None, pm(ax, ay, z_mm), pm(bx, by, z_mm), None)
            .expect("linha do contorno");
    }
}

/// Põe as faces novas (criadas depois de `antes`) num grupo do usuário "Peca".
fn agrupa_novas(m: &mut ModeloLivre, antes: &BTreeSet<u32>) -> u32 {
    let novas: Vec<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    let mut gid = 0;
    m.operar(None, |x| {
        gid = x.group(&novas, "Peca".into())?;
        Ok(())
    })
    .expect("agrupar");
    gid
}

fn faces_do_modelo(m: &ModeloLivre) -> BTreeSet<u32> {
    m.modelo().faces.keys().copied().collect()
}

/// O vértice de `x` na posição `q` (m), criando-o se não existe. Posições exatas: as do prisma abaixo.
fn vertice(x: &mut sketchcraft::model::Model, q: DVec3) -> u32 {
    if let Some((id, _)) = x.vertices.iter().find(|(_, v)| v.p == q) {
        return *id;
    }
    let id = novo_id(x);
    x.vertices.insert(id, Vertex { p: q, group: None });
    id
}

/// Um id novo, do contador do modelo: vértices e faces dividem o mesmo espaço de ids.
fn novo_id(x: &mut sketchcraft::model::Model) -> u32 {
    let id = x.next_id + 1;
    x.next_id = id;
    id
}

/// Põe no modelo as faces dos quadros dados (mm), sem o `puxar`: serve para vazios e formas inclinadas.
fn quadros_no_modelo(m: &mut ModeloLivre, quadros_mm: &[[(f64, f64, f64); 4]]) {
    m.operar(None, |x| {
        for quadro in quadros_mm {
            let outer: Vec<u32> = quadro
                .iter()
                .map(|&(a, b, c)| vertice(x, pm(a, b, c)))
                .collect();
            let id = novo_id(x);
            x.faces.insert(
                id,
                Face {
                    outer,
                    ..Default::default()
                },
            );
        }
        Ok(())
    })
    .expect("faces no modelo");
}

/// Prisma com as laterais inclinadas (oblíquo): base de 600 × 500 mm e topo deslocado 200 mm em X, 18 mm acima.
fn prisma_inclinado(m: &mut ModeloLivre) {
    let quadros_mm: [[(f64, f64, f64); 4]; 6] = [
        [
            (0.0, 0.0, 0.0),
            (600.0, 0.0, 0.0),
            (600.0, 500.0, 0.0),
            (0.0, 500.0, 0.0),
        ],
        [
            (200.0, 0.0, 18.0),
            (800.0, 0.0, 18.0),
            (800.0, 500.0, 18.0),
            (200.0, 500.0, 18.0),
        ],
        [
            (0.0, 0.0, 0.0),
            (600.0, 0.0, 0.0),
            (800.0, 0.0, 18.0),
            (200.0, 0.0, 18.0),
        ],
        [
            (0.0, 500.0, 0.0),
            (600.0, 500.0, 0.0),
            (800.0, 500.0, 18.0),
            (200.0, 500.0, 18.0),
        ],
        [
            (0.0, 0.0, 0.0),
            (0.0, 500.0, 0.0),
            (200.0, 500.0, 18.0),
            (200.0, 0.0, 18.0),
        ],
        [
            (600.0, 0.0, 0.0),
            (600.0, 500.0, 0.0),
            (800.0, 500.0, 18.0),
            (800.0, 0.0, 18.0),
        ],
    ];
    quadros_no_modelo(m, &quadros_mm);
}

#[test]
fn entalhe_em_l_vira_chapa_com_sobra_de_400_por_300() {
    let mut m = ModeloLivre::novo();
    let l = [
        (0.0, 0.0),
        (600.0, 0.0),
        (600.0, 200.0),
        (200.0, 200.0),
        (200.0, 500.0),
        (0.0, 500.0),
    ];
    contorno_por_linhas(&mut m, &l, 0.0);
    let base = face_virada(&m, DVec3::Z);
    puxa_mm(&mut m, base, 18.0);
    let pl = placa_unica(&m);
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 500.0).abs() <= TOL_MM,
        "largura {}",
        pl.largura_mm
    );
    assert_eq!(pl.recortes_um.len(), 1);
    assert_eq!(pl.recortes_um[0].len(), 4);
    assert!(
        (area_recortes_mm2(&pl) - 120_000.0).abs() <= 1e-3,
        "sobra {}",
        area_recortes_mm2(&pl)
    );
}

#[test]
fn furo_que_atravessa_vira_chapa_com_recorte_de_100_por_100() {
    let mut m = ModeloLivre::novo();
    let base = retangulo_mm(&mut m, 0.0, 600.0, 0.0, 500.0, 0.0);
    puxa_mm(&mut m, base, 18.0);
    let furo = retangulo_mm(&mut m, 250.0, 350.0, 200.0, 300.0, 18.0);
    puxa_mm(&mut m, furo, -18.0);
    let pl = placa_unica(&m);
    assert!((pl.comprimento_mm - 600.0).abs() <= TOL_MM);
    assert!((pl.largura_mm - 500.0).abs() <= TOL_MM);
    assert_eq!(pl.recortes_um.len(), 1, "um furo: {:?}", pl.recortes_um);
    assert!((area_recortes_mm2(&pl) - 10_000.0).abs() <= 1e-3);
}

#[test]
fn canto_cortado_a_45_graus_vira_chapa_com_sobra_de_5000_mm2() {
    let mut m = ModeloLivre::novo();
    let poligono = [
        (0.0, 0.0),
        (600.0, 0.0),
        (600.0, 500.0),
        (100.0, 500.0),
        (0.0, 400.0),
    ];
    contorno_por_linhas(&mut m, &poligono, 0.0);
    let base = face_virada(&m, DVec3::Z);
    puxa_mm(&mut m, base, 18.0);
    let pl = placa_unica(&m);
    assert!((pl.comprimento_mm - 600.0).abs() <= TOL_MM);
    assert!((pl.largura_mm - 500.0).abs() <= TOL_MM);
    assert_eq!(pl.recortes_um.len(), 1);
    assert!((area_recortes_mm2(&pl) - 5_000.0).abs() <= 1e-3);
}

#[test]
fn cilindro_de_24_lados_raio_400_altura_18_vira_chapa_facetada() {
    let mut m = ModeloLivre::novo();
    let d = desenho::desenhar_circulo(&mut m, None, DVec3::ZERO, DVec3::Z, DVec3::X, 0.4, 24, None)
        .expect("círculo");
    puxa_para_cima(&mut m, d.faces[0], 0.018);
    // Medidas pela própria conta: o polígono de 24 lados sai com os lados do retângulo que o envolve (quadrado).
    let pl = placa_unica(&m);
    assert!(
        (pl.comprimento_mm - pl.largura_mm).abs() <= 1e-3,
        "quadrada: {} × {}",
        pl.comprimento_mm,
        pl.largura_mm
    );
    assert!((pl.espessura_mm - 18.0).abs() <= TOL_MM);
    assert_eq!(
        pl.recortes_um.len(),
        4,
        "um recorte por canto: {:?}",
        pl.recortes_um
    );
}

#[test]
fn cilindro_raio_15_altura_600_e_borda_inclinada() {
    let mut m = ModeloLivre::novo();
    let d = desenho::desenhar_circulo(
        &mut m,
        None,
        DVec3::ZERO,
        DVec3::Z,
        DVec3::X,
        0.015,
        24,
        None,
    )
    .expect("círculo");
    puxa_para_cima(&mut m, d.faces[0], 0.6);
    assert_eq!(motivo_unico(&m), MotivoDeFicar::BordaInclinada);
}

#[test]
fn rebaixo_de_5_mm_que_nao_atravessa_e_espessura_varia() {
    let mut m = ModeloLivre::novo();
    let base = retangulo_mm(&mut m, 0.0, 600.0, 0.0, 500.0, 0.0);
    puxa_mm(&mut m, base, 18.0);
    let bolso = retangulo_mm(&mut m, 250.0, 350.0, 200.0, 300.0, 18.0);
    puxa_mm(&mut m, bolso, -5.0);
    assert_eq!(motivo_unico(&m), MotivoDeFicar::EspessuraVaria);
}

#[test]
fn lado_inclinado_e_borda_inclinada() {
    let mut m = ModeloLivre::novo();
    prisma_inclinado(&mut m);
    assert_eq!(motivo_unico(&m), MotivoDeFicar::BordaInclinada);
}

#[test]
fn caixa_sem_uma_face_e_nao_fechada() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [0.0, 0.0, 0.0], [600.0, 500.0, 18.0]);
    let topo = face_virada(&m, DVec3::Z);
    m.operar(None, |x| {
        x.faces.remove(&topo);
        Ok(())
    })
    .expect("tirar o topo");
    assert_eq!(motivo_unico(&m), MotivoDeFicar::NaoFechada);
}

#[test]
fn caixa_oca_com_vazio_dentro_e_espessura_varia() {
    let mut m = ModeloLivre::novo();
    let antes = faces_do_modelo(&m);
    desenha_caixa(&mut m, [0.0, 0.0, 0.0], [600.0, 500.0, 400.0]);
    // O vazio: cubo de 200 mm desenhado longe (puxar não cava dentro de sólido), levado para dentro com `transformar`
    // e virado para dentro, como o `virar` de `tests/peca_fechada.rs`. Fica no mesmo grupo da caixa de fora.
    let de_fora = faces_do_modelo(&m);
    desenha_caixa(&mut m, [3000.0, 0.0, 0.0], [200.0, 200.0, 200.0]);
    let vazio: Vec<u32> = faces_do_modelo(&m).difference(&de_fora).copied().collect();
    let alvos: Vec<AlvoRef> = vazio.iter().map(|f| AlvoRef::Face(*f)).collect();
    transformar(
        &mut m,
        &alvos,
        DMat4::from_translation(DVec3::new(-2.8, 0.15, 0.1)),
        None,
    )
    .expect("leva o vazio para dentro");
    m.operar(None, |x| {
        for f in &vazio {
            x.faces.get_mut(f).expect("face do vazio").reverse();
        }
        Ok(())
    })
    .expect("vira o vazio");
    agrupa_novas(&mut m, &antes);
    assert_eq!(motivo_unico(&m), MotivoDeFicar::EspessuraVaria);
}

#[test]
fn face_solta_linha_solta_e_modelo_vazio_nao_aparecem() {
    let vazio = ModeloLivre::novo();
    assert!(pecas(&vazio).is_empty(), "modelo vazio: lista vazia");

    let mut so_face = ModeloLivre::novo();
    let _ = retangulo_mm(&mut so_face, 0.0, 600.0, 0.0, 500.0, 0.0);
    assert!(pecas(&so_face).is_empty(), "face solta não é peça");

    let mut so_linha = ModeloLivre::novo();
    desenho::desenhar_linha(
        &mut so_linha,
        None,
        pm(0.0, 0.0, 0.0),
        pm(600.0, 0.0, 0.0),
        None,
    )
    .expect("linha solta");
    assert!(pecas(&so_linha).is_empty(), "linha solta não é peça");
}

#[test]
fn grupo_oculto_e_oculta_bloqueado_e_bloqueada_e_etiqueta_oculta_e_oculta() {
    let mut oculto = ModeloLivre::novo();
    let antes = faces_do_modelo(&oculto);
    desenha_caixa(&mut oculto, [0.0, 0.0, 0.0], [600.0, 400.0, 18.0]);
    let g = agrupa_novas(&mut oculto, &antes);
    oculto
        .operar(None, |x| {
            x.groups.get_mut(&g).expect("grupo de teste").hidden = true;
            Ok(())
        })
        .expect("ocultar");
    assert_eq!(motivo_unico(&oculto), MotivoDeFicar::Oculta);

    let mut etiquetado = ModeloLivre::novo();
    let antes = faces_do_modelo(&etiquetado);
    desenha_caixa(&mut etiquetado, [0.0, 0.0, 0.0], [600.0, 400.0, 18.0]);
    let g = agrupa_novas(&mut etiquetado, &antes);
    etiquetado
        .operar(None, |x| {
            x.tags.insert("Sumida".to_string(), false);
            x.set_tag(&[g], Some("Sumida".to_string()))?;
            Ok(())
        })
        .expect("etiqueta oculta");
    assert_eq!(motivo_unico(&etiquetado), MotivoDeFicar::Oculta);

    let mut bloqueado = ModeloLivre::novo();
    let antes = faces_do_modelo(&bloqueado);
    desenha_caixa(&mut bloqueado, [0.0, 0.0, 0.0], [600.0, 400.0, 18.0]);
    let g = agrupa_novas(&mut bloqueado, &antes);
    bloqueado
        .operar(None, |x| {
            x.groups.get_mut(&g).expect("grupo de teste").locked = true;
            Ok(())
        })
        .expect("bloquear");
    assert_eq!(motivo_unico(&bloqueado), MotivoDeFicar::Bloqueada);
}

#[test]
fn instancia_de_componente_e_componente_com_o_nome_dela() {
    let mut peca = ModeloLivre::novo();
    desenha_caixa(&mut peca, [0.0, 0.0, 0.0], [200.0, 200.0, 200.0]);
    let modelo_da_peca = peca.modelo().clone();
    let mut m = ModeloLivre::novo();
    let id_instancia = m
        .operar(None, |r| {
            let d = r.next_id + 1;
            let i = d + 1;
            r.next_id = i;
            r.definitions.insert(
                d,
                Definition {
                    name: "parafuso".into(),
                    model: Arc::new(modelo_da_peca),
                    ..Default::default()
                },
            );
            r.instances.insert(
                i,
                Instance {
                    def: d,
                    name: "parafuso1".into(),
                    transform: DMat4::IDENTITY,
                    tag: None,
                    hidden: false,
                    attrs: Default::default(),
                    parent: None,
                },
            );
            Ok(i)
        })
        .expect("instância de teste");
    let todas = pecas(&m);
    assert_eq!(todas.len(), 1, "uma instância: {todas:?}");
    assert_eq!(todas[0].instancia, Some(id_instancia));
    assert!(
        todas[0].faces.is_empty(),
        "instância não tem faces na lista"
    );
    assert_eq!(todas[0].nome, "parafuso1");
    assert_eq!(todas[0].medida, Err(MotivoDeFicar::Componente));
}

#[test]
fn quadrada_em_pe_500_500_18_tem_comprimento_em_z() {
    let mut m = ModeloLivre::novo();
    // 500 em X, 18 em Y, 500 em Z: as duas medidas grandes são iguais, e o comprimento é a que está mais em pé.
    desenha_caixa(&mut m, [0.0, 0.0, 0.0], [500.0, 18.0, 500.0]);
    let pl = placa_unica(&m);
    assert!(
        (pl.comprimento_mm - 500.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 500.0).abs() <= TOL_MM,
        "largura {}",
        pl.largura_mm
    );
    assert!(
        (pl.espessura_mm - 18.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
    assert!(
        perto_vec(pl.eixo_comprimento, DVec3::Z, 1e-9),
        "comprimento em Z: {:?}",
        pl.eixo_comprimento
    );
}

#[test]
fn vareta_20_30_600_tem_comprimento_600_largura_30_e_espessura_20() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [0.0, 0.0, 0.0], [20.0, 30.0, 600.0]);
    let pl = placa_unica(&m);
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 30.0).abs() <= TOL_MM,
        "largura {}",
        pl.largura_mm
    );
    assert!(
        (pl.espessura_mm - 20.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
    assert!(
        perto_vec(pl.eixo_comprimento, DVec3::Z, 1e-9),
        "comprimento em Z: {:?}",
        pl.eixo_comprimento
    );
}

// Pintura (teste 9). Cada material é um id novo do projeto; o nome da pintura é o da face pintada.

fn tinta() -> Tinta {
    let material: Id<MaterialDoProjeto> = Id::novo();
    Tinta::do_projeto(material, [200, 100, 50])
}

fn pinta(m: &mut ModeloLivre, faces: &[u32], t: &Tinta) {
    pintar(m, faces, Some(t), Quais::Todas, None).expect("pinta");
}

fn nome_de(m: &ModeloLivre, face: u32) -> String {
    m.modelo().faces[&face]
        .material
        .clone()
        .expect("face pintada")
}

#[test]
fn cima_com_a_sem_perda_e_veio_no_comprimento() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    let topo = faces_viradas(&m, DVec3::Z);
    assert_eq!(topo.len(), 1, "uma face de cima");
    pinta(&mut m, &topo, &tinta());
    let pl = placa_unica(&m);
    let pintura = pl.pintura.clone().expect("pintura de A");
    assert_eq!(pintura.material, nome_de(&m, topo[0]));
    assert!(pintura.veio_no_comprimento, "o veio corre nos 600");
    assert!(!pl.perde_pintura, "sem perda");
    assert!(!pl.pinturas_diferentes, "uma pintura só");
}

#[test]
fn cima_dividida_60_40_com_a_e_b_fica_a_e_perde_b() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    // Linha de y 200 a 600 em x = 460 mm: a parte da esquerda tem 360 de 600 (60%).
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(460.0, 200.0, 318.0),
        pm(460.0, 600.0, 318.0),
        None,
    )
    .expect("linha que divide a cima");
    let topos = faces_viradas(&m, DVec3::Z);
    assert_eq!(topos.len(), 2, "a cima dividida em duas");
    let (esquerda, direita): (Vec<u32>, Vec<u32>) = topos
        .iter()
        .copied()
        .partition(|f| m.modelo().center(*f).x < 0.46);
    let a = tinta();
    let b = tinta();
    pinta(&mut m, &esquerda, &a);
    pinta(&mut m, &direita, &b);
    let pl = placa_unica(&m);
    let pintura = pl.pintura.clone().expect("pintura");
    assert_eq!(pintura.material, nome_de(&m, esquerda[0]), "A, a de 60%");
    assert!(pl.pinturas_diferentes, "A e B na mesma face grande");
    assert!(pl.perde_pintura, "B se perde");
}

#[test]
fn cima_com_a_e_baixo_com_b_de_mesma_area_fica_a_principal() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    let topo = faces_viradas(&m, DVec3::Z);
    let baixo = faces_viradas(&m, -DVec3::Z);
    let a = tinta();
    let b = tinta();
    pinta(&mut m, &topo, &a);
    pinta(&mut m, &baixo, &b);
    let pl = placa_unica(&m);
    assert_eq!(
        pl.pintura.expect("pintura").material,
        nome_de(&m, topo[0]),
        "A, a principal"
    );
    assert!(pl.pinturas_diferentes);
    assert!(pl.perde_pintura);
}

#[test]
fn cima_sem_pintura_e_baixo_com_b_fica_b() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    let baixo = faces_viradas(&m, -DVec3::Z);
    pinta(&mut m, &baixo, &tinta());
    let pl = placa_unica(&m);
    assert_eq!(
        pl.pintura.expect("pintura").material,
        nome_de(&m, baixo[0]),
        "B"
    );
    assert!(!pl.perde_pintura, "só B está pintada");
}

#[test]
fn so_uma_borda_pintada_da_none_e_perde() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    let lateral = faces_viradas(&m, DVec3::X);
    assert_eq!(lateral.len(), 1, "uma lateral");
    pinta(&mut m, &lateral, &tinta());
    let pl = placa_unica(&m);
    assert!(pl.pintura.is_none(), "nenhuma face grande pintada");
    assert!(pl.perde_pintura, "a borda pintada se perde");
}

#[test]
fn seis_faces_com_a_sem_perda() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    let todas: Vec<u32> = m.modelo().faces.keys().copied().collect();
    assert_eq!(todas.len(), 6, "seis faces");
    pinta(&mut m, &todas, &tinta());
    let pl = placa_unica(&m);
    assert!(pl.pintura.is_some(), "A nas seis");
    assert!(!pl.perde_pintura, "sem perda");
    assert!(!pl.pinturas_diferentes, "uma pintura só");
}

#[test]
fn placa_em_seis_tiras_com_a_veio_nao_corre_no_comprimento() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    // Cinco linhas de y 200 a 600, em x = 200, 300, 400, 500 e 600 mm: seis tiras de 100 × 400.
    for x in [200.0, 300.0, 400.0, 500.0, 600.0] {
        desenho::desenhar_linha(&mut m, None, pm(x, 200.0, 318.0), pm(x, 600.0, 318.0), None)
            .expect("linha da tira");
    }
    let tiras = faces_viradas(&m, DVec3::Z);
    assert_eq!(tiras.len(), 6, "seis tiras");
    pinta(&mut m, &tiras, &tinta());
    let pl = placa_unica(&m);
    let pintura = pl.pintura.expect("A nas tiras");
    assert!(
        !pintura.veio_no_comprimento,
        "o veio de cada tira corre nos 400, não nos 600"
    );
}

#[test]
fn placa_em_seis_tiras_embaixo_com_a_sem_pintura_em_cima_veio_nao_corre_no_comprimento() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    // Cinco linhas de y 200 a 600, em x = 200, 300, 400, 500 e 600 mm, na face de baixo (z = 300): seis tiras de
    // 100 × 400. A face de cima fica sem pintura.
    for x in [200.0, 300.0, 400.0, 500.0, 600.0] {
        desenho::desenhar_linha(&mut m, None, pm(x, 200.0, 300.0), pm(x, 600.0, 300.0), None)
            .expect("linha da tira de baixo");
    }
    let tiras = faces_viradas(&m, -DVec3::Z);
    assert_eq!(tiras.len(), 6, "seis tiras embaixo");
    assert_eq!(
        faces_viradas(&m, DVec3::Z).len(),
        1,
        "a face de cima sem divisão"
    );
    pinta(&mut m, &tiras, &tinta());
    let pl = placa_unica(&m);
    let pintura = pl.pintura.clone().expect("A nas tiras de baixo");
    assert_eq!(
        pintura.material,
        nome_de(&m, tiras[0]),
        "a pintura é a das tiras"
    );
    assert!(
        !pintura.veio_no_comprimento,
        "o veio das tiras corre nos 400, e a pintura vem só do lado de baixo"
    );
}

// ---------------------------------------------------------------------------------------------------------------------
// Placa em pé com a espessura em Y, e placa de 20 tiras em cima e embaixo.

/// Retângulo no plano x–z, em y = `y_mm` (x e z em mm): a face que `puxa` a espessura em Y.
fn retangulo_xz_mm(m: &mut ModeloLivre, x0: f64, x1: f64, z0: f64, z1: f64, y_mm: f64) -> u32 {
    let cantos = [
        pm(x0, y_mm, z0),
        pm(x1, y_mm, z0),
        pm(x1, y_mm, z1),
        pm(x0, y_mm, z1),
    ];
    desenho::desenhar_retangulo(m, None, cantos, None)
        .expect("retângulo em x–z")
        .faces[0]
}

#[test]
fn placa_em_pe_com_espessura_em_y_tem_normal_menos_y_sem_centro_para_decidir() {
    let mut m = ModeloLivre::novo();
    // 500 × 500 no plano x–z, 18 mm em Y. Uma peça só: o centro do desenho é o da peça, então não há o que
    // afastar; a normal sai do sentido padrão, −Y.
    let f = retangulo_xz_mm(&mut m, 0.0, 500.0, 0.0, 500.0, 0.0);
    let s = if m.modelo().normal(f).y > 0.0 {
        0.018
    } else {
        -0.018
    };
    puxar(&mut m, f, s, None).expect("puxa em Y");
    let pl = placa_unica(&m);
    assert!(
        (pl.comprimento_mm - 500.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 500.0).abs() <= TOL_MM,
        "largura {}",
        pl.largura_mm
    );
    assert!(
        (pl.espessura_mm - 18.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
    assert!(
        perto_vec(pl.normal, -DVec3::Y, 1e-9),
        "normal −Y, sem centro para decidir: {:?}",
        pl.normal
    );
}

#[test]
fn placa_600_400_50_com_20_tiras_em_cima_e_embaixo_mede_600_400_50() {
    let mut m = ModeloLivre::novo();
    let base = retangulo_mm(&mut m, 0.0, 600.0, 0.0, 400.0, 0.0);
    puxa_mm(&mut m, base, 50.0);
    // 19 linhas de borda a borda em cada face grande (z = 0 e z = 50): 20 tiras de 30 × 400 mm em cada uma.
    for z in [0.0, 50.0] {
        for k in 1..20 {
            let x = 30.0 * f64::from(k);
            desenho::desenhar_linha(&mut m, None, pm(x, 0.0, z), pm(x, 400.0, z), None)
                .expect("linha da tira");
        }
    }
    let pl = placa_unica(&m);
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 400.0).abs() <= TOL_MM,
        "largura {}",
        pl.largura_mm
    );
    assert!(
        (pl.espessura_mm - 50.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
}

// Pintura pelo total das duas faces grandes, sarrafo medido pela cima e o teto de cantos.

fn retangulo_yz_mm(m: &mut ModeloLivre, y0: f64, y1: f64, z0: f64, z1: f64) -> u32 {
    let cantos = [
        pm(0.0, y0, z0),
        pm(0.0, y1, z0),
        pm(0.0, y1, z1),
        pm(0.0, y0, z1),
    ];
    desenho::desenhar_retangulo(m, None, cantos, None)
        .expect("retângulo da frente")
        .faces[0]
}

#[test]
fn pintura_vence_pelo_total_das_duas_faces_grandes() {
    // Cima A 45% e B 55%; baixo A 45% e C 55%. A tem 216.000 mm² (vence); B, 132.000 mm².
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(370.0, 200.0, 318.0),
        pm(370.0, 600.0, 318.0),
        None,
    )
    .expect("linha da cima");
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(370.0, 200.0, 300.0),
        pm(370.0, 600.0, 300.0),
        None,
    )
    .expect("linha do baixo");
    let topo = faces_viradas(&m, DVec3::Z);
    let fundo = faces_viradas(&m, -DVec3::Z);
    assert_eq!(topo.len(), 2, "cima dividida");
    assert_eq!(fundo.len(), 2, "baixo dividido");
    let (topo_a, topo_b): (Vec<u32>, Vec<u32>) = topo
        .iter()
        .copied()
        .partition(|f| m.modelo().center(*f).x < 0.37);
    let (fundo_a, fundo_c): (Vec<u32>, Vec<u32>) = fundo
        .iter()
        .copied()
        .partition(|f| m.modelo().center(*f).x < 0.37);
    let a = tinta();
    pinta(&mut m, &topo_a, &a);
    pinta(&mut m, &topo_b, &tinta());
    pinta(&mut m, &fundo_a, &a);
    pinta(&mut m, &fundo_c, &tinta());
    let pl = placa_unica(&m);
    assert_eq!(
        pl.pintura.expect("pintura").material,
        nome_de(&m, topo_a[0]),
        "A pelo total"
    );
}

#[test]
fn pintura_meia_cima_com_a_e_baixo_todo_b_fica_b() {
    // Cima A em metade (120.000 mm²), baixo todo B (240.000 mm²): B.
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [100.0, 200.0, 300.0], [600.0, 400.0, 18.0]);
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(400.0, 200.0, 318.0),
        pm(400.0, 600.0, 318.0),
        None,
    )
    .expect("linha da metade");
    let topo = faces_viradas(&m, DVec3::Z);
    let (metade_a, _resto): (Vec<u32>, Vec<u32>) = topo
        .iter()
        .copied()
        .partition(|f| m.modelo().center(*f).x < 0.4);
    let fundo = faces_viradas(&m, -DVec3::Z);
    pinta(&mut m, &metade_a, &tinta());
    let b = tinta();
    pinta(&mut m, &fundo, &b);
    let pl = placa_unica(&m);
    assert_eq!(
        pl.pintura.expect("pintura").material,
        nome_de(&m, fundo[0]),
        "B, o de maior total"
    );
}

#[test]
fn sarrafo_desenhado_pela_frente_mede_pela_cima() {
    // 600 × 30 × 30: a face de cima e a de frente têm a mesma área; a de cima (cima = Z) é a principal.
    let mut m = ModeloLivre::novo();
    let frente = retangulo_xz_mm(&mut m, 0.0, 600.0, 0.0, 30.0, 0.0);
    puxar(&mut m, frente, 0.03, None).expect("puxar");
    let topo = faces_viradas(&m, DVec3::Z);
    assert_eq!(topo.len(), 1, "uma face de cima");
    pinta(&mut m, &topo, &tinta());
    let pl = placa_unica(&m);
    assert!(
        perto_vec(pl.normal, DVec3::Z, 1e-9),
        "a principal é a de cima: {:?}",
        pl.normal
    );
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.espessura_mm - 30.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
    assert_eq!(
        pl.pintura.expect("A na cima").material,
        nome_de(&m, topo[0])
    );
    assert!(!pl.perde_pintura, "sem perda");
}

#[test]
fn sarrafo_desenhado_pelo_lado_mede_pela_cima() {
    // 30 × 600 × 30: mesmo caso, com o comprimento em Y.
    let mut m = ModeloLivre::novo();
    let lado = retangulo_yz_mm(&mut m, 0.0, 600.0, 0.0, 30.0);
    puxar(&mut m, lado, 0.03, None).expect("puxar");
    let topo = faces_viradas(&m, DVec3::Z);
    assert_eq!(topo.len(), 1, "uma face de cima");
    pinta(&mut m, &topo, &tinta());
    let pl = placa_unica(&m);
    assert!(
        perto_vec(pl.normal, DVec3::Z, 1e-9),
        "a principal é a de cima: {:?}",
        pl.normal
    );
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(pl.pintura.is_some(), "A na cima");
    assert!(!pl.perde_pintura, "sem perda");
}

#[test]
fn sarrafo_de_secao_quadrada_em_pe_nao_da_panic() {
    let mut m = ModeloLivre::novo();
    desenha_caixa(&mut m, [0.0, 0.0, 0.0], [30.0, 30.0, 600.0]);
    let pl = placa_unica(&m);
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= TOL_MM,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.espessura_mm - 30.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
}

#[test]
fn modelo_acima_do_teto_de_cantos_da_uma_peca_por_instancia_e_visibilidade_das_caixas() {
    let mut m = modelo_livre::casos::modelo_acima_do_teto_de_cantos();
    // Uma caixa solta de faces, longe das instâncias (que estão de 0 a 200 mm em X).
    desenha_caixa(&mut m, [5000.0, 0.0, 0.0], [600.0, 400.0, 18.0]);
    // Uma caixa num grupo oculto, também longe.
    let antes = faces_do_modelo(&m);
    desenha_caixa(&mut m, [5000.0, 1000.0, 0.0], [600.0, 400.0, 18.0]);
    let oculto = agrupa_novas(&mut m, &antes);
    m.operar(None, |x| {
        x.groups.get_mut(&oculto).expect("grupo oculto").hidden = true;
        Ok(())
    })
    .expect("ocultar");
    assert!(
        m.modelo().over_corner_budget(),
        "o modelo continua acima do teto de cantos"
    );

    let todas = pecas(&m);
    let instancias = todas.iter().filter(|p| p.instancia.is_some()).count();
    assert_eq!(instancias, 21, "uma peça por instância (21 no caso)");
    assert_eq!(todas.len(), 23, "21 instâncias, a caixa solta e a oculta");
    let de_faces: Vec<&PecaDoDesenho> = todas.iter().filter(|p| p.instancia.is_none()).collect();
    assert_eq!(de_faces.len(), 2, "duas peças de faces");
    let oks = de_faces.iter().filter(|p| p.medida.is_ok()).count();
    let ocultas = de_faces
        .iter()
        .filter(|p| p.medida == Err(MotivoDeFicar::Oculta))
        .count();
    assert_eq!(oks, 1, "a caixa solta sai com medida");
    assert_eq!(ocultas, 1, "a caixa do grupo oculto sai Oculta");
    let solta = de_faces.iter().find(|p| p.medida.is_ok()).expect("a solta");
    let pl = solta.medida.as_ref().expect("medida");
    assert!(
        (pl.comprimento_mm - 600.0).abs() <= 1e-3 && (pl.espessura_mm - 18.0).abs() <= 1e-3,
        "a caixa solta mede 600 × 18: {pl:?}"
    );
}

// ---------------------------------------------------------------------------------------------------------------------
// Peça que vira chapa com recortes (etapa 4a): giro, espelho, divisão, grupo, peças encostadas, furo cego, borda
// inclinada e área.

/// O L de 600 × 500 com o entalhe de 400 × 300 (mm), no plano `z = 0`.
fn l_no_plano() -> Vec<(f64, f64)> {
    vec![
        (0.0, 0.0),
        (600.0, 0.0),
        (600.0, 200.0),
        (200.0, 200.0),
        (200.0, 500.0),
        (0.0, 500.0),
    ]
}

/// O L puxado 18 mm para cima.
fn l_puxado(m: &mut ModeloLivre) {
    contorno_por_linhas(m, &l_no_plano(), 0.0);
    let base = face_virada(m, DVec3::Z);
    puxa_mm(m, base, 18.0);
}

/// Confere a chapa do L: 600 × 500 × 18, um recorte (a sobra de 400 × 300 = 120 000 mm²).
fn confere_l_600_500_18(pl: &PlacaPlana) {
    let (maior, menor) = (
        pl.comprimento_mm.max(pl.largura_mm),
        pl.comprimento_mm.min(pl.largura_mm),
    );
    assert!((maior - 600.0).abs() <= TOL_MM, "maior lado {maior}");
    assert!((menor - 500.0).abs() <= TOL_MM, "menor lado {menor}");
    assert!(
        (pl.espessura_mm - 18.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
    assert_eq!(pl.recortes_um.len(), 1, "um recorte: {:?}", pl.recortes_um);
    let area = area_recortes_mm2(pl);
    assert!((area - 120_000.0).abs() <= 1e-3, "sobra {area}");
}

/// Um polígono (mm) como uma face do modelo, sem o `puxar`.
fn poligono_no_modelo(m: &mut ModeloLivre, pts_mm: &[(f64, f64, f64)]) {
    m.operar(None, |x| {
        let outer: Vec<u32> = pts_mm
            .iter()
            .map(|&(a, b, c)| vertice(x, pm(a, b, c)))
            .collect();
        let id = novo_id(x);
        x.faces.insert(
            id,
            Face {
                outer,
                ..Default::default()
            },
        );
        Ok(())
    })
    .expect("face no modelo");
}

/// Prisma do L com o topo deslocado 50 mm em X: as bordas todas inclinadas.
fn prisma_l_inclinado(m: &mut ModeloLivre) {
    let base = l_no_plano();
    let n = base.len();
    let mut faces: Vec<Vec<(f64, f64, f64)>> = vec![
        base.iter().map(|&(x, y)| (x, y, 0.0)).collect(),
        base.iter().map(|&(x, y)| (x + 50.0, y, 18.0)).collect(),
    ];
    for k in 0..n {
        let (a, b) = (base[k], base[(k + 1) % n]);
        faces.push(vec![
            (a.0, a.1, 0.0),
            (b.0, b.1, 0.0),
            (b.0 + 50.0, b.1, 18.0),
            (a.0 + 50.0, a.1, 18.0),
        ]);
    }
    for f in &faces {
        poligono_no_modelo(m, f);
    }
}

/// Distância de `p` ao segmento `a`–`b` (mm, no plano).
fn dist_segmento(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * abx + (p.1 - a.1) * aby) / (abx * abx + aby * aby)).clamp(0.0, 1.0);
    let (qx, qy) = (a.0 + t * abx, a.1 + t * aby);
    ((p.0 - qx).powi(2) + (p.1 - qy).powi(2)).sqrt()
}

/// Menor distância de `p` às arestas de `poli` (mm, no plano).
fn dist_ao_contorno(poli: &[(f64, f64)], p: (f64, f64)) -> f64 {
    let n = poli.len();
    (0..n)
        .map(|k| dist_segmento(p, poli[k], poli[(k + 1) % n]))
        .fold(f64::INFINITY, f64::min)
}

/// `p` está dentro de `poli` (regra do raio, em ponto flutuante; a borda é tratada por quem chama).
fn dentro_do_poligono(poli: &[(f64, f64)], p: (f64, f64)) -> bool {
    let n = poli.len();
    let mut dentro = false;
    for k in 0..n {
        let (a, b) = (poli[k], poli[(k + 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1) {
            dentro = !dentro;
        }
    }
    dentro
}

/// Põe cada ponto dos recortes de volta no espaço (a partir do canto, nos eixos) e confere que todo vértice da face
/// principal está no retângulo menos os recortes, a até 0,002 mm.
fn confere_vertices_fora_dos_recortes(m: &ModeloLivre, pl: &PlacaPlana) {
    const TOL: f64 = 0.002;
    let recortes: Vec<Vec<(f64, f64)>> = pl
        .recortes_um
        .iter()
        .map(|r| {
            r.iter()
                .map(|p| (p[0] as f64 / 1000.0, p[1] as f64 / 1000.0))
                .collect()
        })
        .collect();
    let altura = pl.canto_mm.dot(pl.normal);
    for r in &pl.recortes_um {
        for p in r {
            let q = pl.canto_mm
                + pl.eixo_comprimento * (p[0] as f64 / 1000.0)
                + pl.eixo_largura * (p[1] as f64 / 1000.0);
            assert!(
                (q.dot(pl.normal) - altura).abs() <= TOL,
                "recorte fora da face: {q:?}"
            );
        }
    }
    let mut conferidos = 0;
    for v in vertices_mm(m) {
        if (v.dot(pl.normal) - altura).abs() > 1e-3 {
            continue;
        }
        conferidos += 1;
        let d = v - pl.canto_mm;
        let (x, y) = (d.dot(pl.eixo_comprimento), d.dot(pl.eixo_largura));
        assert!(
            x >= -TOL && x <= pl.comprimento_mm + TOL && y >= -TOL && y <= pl.largura_mm + TOL,
            "vértice fora do retângulo: ({x}, {y})"
        );
        for r in &recortes {
            assert!(
                !dentro_do_poligono(r, (x, y)) || dist_ao_contorno(r, (x, y)) <= TOL,
                "vértice dentro de um recorte: ({x}, {y})"
            );
        }
    }
    assert!(conferidos >= 4, "vértices da face principal: {conferidos}");
    // Todo ponto de recorte que não é canto da chapa é vértice do desenho, a até 0,002 mm no espaço. Um recorte
    // espelhado ou deslocado não tem vértice no desenho e cai aqui.
    let vertices = vertices_mm(m);
    for r in &pl.recortes_um {
        for p in r {
            let (x, y) = (p[0] as f64 / 1000.0, p[1] as f64 / 1000.0);
            let canto = (x.abs() <= TOL || (x - pl.comprimento_mm).abs() <= TOL)
                && (y.abs() <= TOL || (y - pl.largura_mm).abs() <= TOL);
            if canto {
                continue;
            }
            let q = pl.canto_mm + pl.eixo_comprimento * x + pl.eixo_largura * y;
            assert!(
                vertices.iter().any(|v| v.distance(q) <= TOL),
                "ponto de recorte sem vértice do desenho: ({x}, {y}) em {q:?}"
            );
        }
    }
}

#[test]
fn l_girado_30_graus_no_plano_mede_600_500_18() {
    let mut m = ModeloLivre::novo();
    l_puxado(&mut m);
    gira(&mut m, DMat4::from_rotation_z(PI / 6.0));
    let pl = placa_unica(&m);
    confere_l_600_500_18(&pl);
    confere_vertices_fora_dos_recortes(&m, &pl);
}

#[test]
fn l_em_pe_mede_600_500_18() {
    let mut m = ModeloLivre::novo();
    l_puxado(&mut m);
    gira(&mut m, DMat4::from_rotation_x(FRAC_PI_2));
    let pl = placa_unica(&m);
    confere_l_600_500_18(&pl);
    confere_vertices_fora_dos_recortes(&m, &pl);
}

#[test]
fn l_espelhado_reconstroi_os_vertices_do_desenho() {
    let mut m = ModeloLivre::novo();
    l_puxado(&mut m);
    gira(&mut m, DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0)));
    let pl = placa_unica(&m);
    confere_l_600_500_18(&pl);
    confere_vertices_fora_dos_recortes(&m, &pl);
}

#[test]
fn l_com_face_de_cima_dividida_por_linha_mede_600_500_18() {
    let mut m = ModeloLivre::novo();
    l_puxado(&mut m);
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(0.0, 100.0, 18.0),
        pm(600.0, 100.0, 18.0),
        None,
    )
    .expect("linha na face de cima");
    let pl = placa_unica(&m);
    confere_l_600_500_18(&pl);
    confere_vertices_fora_dos_recortes(&m, &pl);
}

#[test]
fn l_dentro_de_grupo_girado_mede_igual() {
    let mut m = ModeloLivre::novo();
    l_puxado(&mut m);
    agrupa_novas(&mut m, &BTreeSet::new());
    gira(&mut m, DMat4::from_rotation_z(PI / 6.0));
    let pl = placa_unica(&m);
    confere_l_600_500_18(&pl);
    confere_vertices_fora_dos_recortes(&m, &pl);
}

#[test]
fn duas_caixas_encostadas_viram_duas_chapas() {
    let mut m = ModeloLivre::novo();
    agrupa_caixa(&mut m, [0.0, 0.0, 0.0], [300.0, 400.0, 18.0]);
    agrupa_caixa(&mut m, [300.0, 0.0, 0.0], [300.0, 400.0, 18.0]);
    let todas = pecas(&m);
    assert_eq!(todas.len(), 2, "duas peças: {todas:?}");
    for p in &todas {
        let pl = p.medida.as_ref().expect("cada uma é chapa");
        assert!((pl.comprimento_mm.max(pl.largura_mm) - 400.0).abs() <= TOL_MM);
        assert!((pl.comprimento_mm.min(pl.largura_mm) - 300.0).abs() <= TOL_MM);
        assert!(pl.recortes_um.is_empty());
    }
}

#[test]
fn furo_cego_num_l_segue_espessura_varia() {
    let mut m = ModeloLivre::novo();
    l_puxado(&mut m);
    let furo = retangulo_mm(&mut m, 250.0, 350.0, 200.0, 300.0, 18.0);
    puxa_mm(&mut m, furo, -5.0);
    assert_eq!(motivo_unico(&m), MotivoDeFicar::EspessuraVaria);
}

#[test]
fn l_com_bordas_inclinadas_segue_borda_inclinada() {
    let mut m = ModeloLivre::novo();
    prisma_l_inclinado(&mut m);
    assert_eq!(motivo_unico(&m), MotivoDeFicar::BordaInclinada);
}

#[test]
fn area_do_l_menos_a_sobra_e_180_000_mm2() {
    let mut m = ModeloLivre::novo();
    l_puxado(&mut m);
    let pl = placa_unica(&m);
    // 600 × 500 − 400 × 300 = 180 000 mm² (a face do desenho).
    let area_peca = pl.comprimento_mm * pl.largura_mm - area_recortes_mm2(&pl);
    assert!(
        (area_peca - 180_000.0).abs() <= 1.0,
        "área da peça {area_peca}"
    );
}

// ---- 5b-1: a peça com curva (versão arredondada, eixo e aviso) ----

/// Um círculo de `lados` lados, no plano z = `z_mm`, de centro `centro_mm` e raio `raio_mm`; devolve a face.
fn circulo_mm(
    m: &mut ModeloLivre,
    centro_mm: (f64, f64),
    z_mm: f64,
    raio_mm: f64,
    lados: usize,
) -> u32 {
    desenho::desenhar_circulo(
        m,
        None,
        pm(centro_mm.0, centro_mm.1, z_mm),
        DVec3::Z,
        DVec3::X,
        raio_mm / 1000.0,
        lados,
        None,
    )
    .expect("círculo")
    .faces[0]
}

/// Confere o tampo de 800 mm (disco de raio 400 num quadrado de 800): medidas da versão arredondada, a curva dos cantos
/// (os pontos fora dos cantos do quadrado estão a 400 ± 0,002 mm do centro) e o desvio entre corda e curva (até 0,05 mm).
fn confere_disco_800(pl: &PlacaPlana) {
    let arr = pl
        .arredondada
        .as_deref()
        .expect("a peça com curva tem versão arredondada");
    assert!(
        (arr.comprimento_mm - 800.0).abs() <= 1e-6,
        "comprimento {}",
        arr.comprimento_mm
    );
    assert!(
        (arr.largura_mm - 800.0).abs() <= 1e-6,
        "largura {}",
        arr.largura_mm
    );
    let centro = [400_000.0_f64, 400_000.0];
    let canto = |p: [i64; 2]| (p[0] == 0 || p[0] == 800_000) && (p[1] == 0 || p[1] == 800_000);
    let sobre_a_borda = |p: [i64; 2]| p[0] == 0 || p[0] == 800_000 || p[1] == 0 || p[1] == 800_000;
    let distancia = |p: [f64; 2]| ((p[0] - centro[0]).powi(2) + (p[1] - centro[1]).powi(2)).sqrt();
    // As quatro sobras de canto vêm primeiro; os furos (se há) vêm depois e não são o contorno.
    for recorte in arr.recortes_um.iter().take(4) {
        let n = recorte.len();
        for &p in recorte {
            if !canto(p) {
                let d = distancia([p[0] as f64, p[1] as f64]);
                // Em µm: a folga do raio é de 2 µm (0,002 mm). Sobre a borda da chapa a folga é outra: o
                // `recortes_da_placa` encosta na borda o que está a até 20 µm dela, para não deixar lasca. No disco
                // de 800 com vértice no eixo, o ponto (402327, 800000) fica a 400,0068 mm do centro: a curva passa em
                // y = 799993, 7 µm da borda, e o ponto vai para a borda. Por isso, sobre a borda, a folga é de 2 µm
                // para dentro e de 20 µm + 2 µm para fora.
                let (para_dentro, para_fora) = if sobre_a_borda(p) {
                    (2.0, 22.0)
                } else {
                    (2.0, 2.0)
                };
                assert!(
                    d >= 400_000.0 - para_dentro && d <= 400_000.0 + para_fora,
                    "ponto a {d} µm do centro: {p:?}"
                );
            }
        }
        for i in 0..n {
            let (a, b) = (recorte[i], recorte[(i + 1) % n]);
            if canto(a) || canto(b) {
                continue;
            }
            let meio = [(a[0] + b[0]) as f64 / 2.0, (a[1] + b[1]) as f64 / 2.0];
            let desvio = 400_000.0 - distancia(meio);
            assert!(desvio <= 50.0 + 1.0, "corda desviada {desvio} µm da curva");
        }
    }
}

/// O disco de 24 lados, raio 400, puxado 18 mm para cima, no desenho livre.
fn disco_de_24_puxado(m: &mut ModeloLivre) {
    let d = desenho::desenhar_circulo(m, None, DVec3::ZERO, DVec3::Z, DVec3::X, 0.4, 24, None)
        .expect("círculo");
    puxa_para_cima(m, d.faces[0], 0.018);
}

#[test]
fn disco_de_24_lados_raio_400_vira_tampo_redondo_de_800() {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    let pl = placa_unica(&m);
    confere_disco_800(&pl);
    assert_eq!(pl.recortes_um.len(), 4, "a facetada: um recorte por canto");
    assert_eq!(
        pl.arredondada.as_deref().map(|a| a.recortes_um.len()),
        Some(4)
    );
    assert!(!pl.curva_em_lados_retos, "arco não é curva em lados retos");
}

#[test]
fn disco_girado_3_e_7_5_graus_continua_tampo_de_800() {
    for graus in [3.0_f64, 7.5] {
        let mut m = ModeloLivre::novo();
        disco_de_24_puxado(&mut m);
        gira(&mut m, DMat4::from_rotation_z(graus.to_radians()));
        let pl = placa_unica(&m);
        confere_disco_800(&pl);
        assert_eq!(
            pl.arredondada.as_deref().map(|a| a.recortes_um.len()),
            Some(4),
            "{graus} graus"
        );
    }
}

#[test]
fn disco_em_pe_vira_tampo_redondo_de_800() {
    let mut m = ModeloLivre::novo();
    let d = desenho::desenhar_circulo(&mut m, None, DVec3::ZERO, DVec3::X, DVec3::Y, 0.4, 24, None)
        .expect("círculo em pé");
    puxa_mm(&mut m, d.faces[0], 18.0);
    confere_disco_800(&placa_unica(&m));
}

#[test]
fn disco_num_grupo_girado_mede_igual() {
    let mut m = ModeloLivre::novo();
    let antes = faces_do_modelo(&m);
    disco_de_24_puxado(&mut m);
    agrupa_novas(&mut m, &antes);
    gira(
        &mut m,
        DMat4::from_rotation_x(20.0_f64.to_radians())
            * DMat4::from_rotation_z(30.0_f64.to_radians()),
    );
    confere_disco_800(&placa_unica(&m));
}

#[test]
fn disco_com_furo_redondo_no_centro_tem_furo_com_area_de_circulo() {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    let furo = circulo_mm(&mut m, (0.0, 0.0), 18.0, 50.0, 24);
    puxa_mm(&mut m, furo, -18.0);
    let pl = placa_unica(&m);
    confere_disco_800(&pl);
    let arr = pl.arredondada.as_deref().expect("versão arredondada");
    assert_eq!(arr.recortes_um.len(), 5, "quatro cantos e o furo");
    let furo_mm2 = area_recortes_mm2(&PlacaPlana {
        recortes_um: vec![arr.recortes_um[4].clone()],
        ..arr.clone()
    });
    let circulo = PI * 50.0 * 50.0;
    assert!(
        (furo_mm2 - circulo).abs() / circulo < 2e-3,
        "furo {furo_mm2} mm²"
    );
}

#[test]
fn disco_com_furo_redondo_fora_do_centro_tem_furo_com_area_de_circulo() {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    let furo = circulo_mm(&mut m, (200.0, 100.0), 18.0, 50.0, 24);
    puxa_mm(&mut m, furo, -18.0);
    let pl = placa_unica(&m);
    let arr = pl.arredondada.as_deref().expect("versão arredondada");
    assert_eq!(arr.recortes_um.len(), 5, "quatro cantos e o furo");
    // Centro e raio do furo no espaço (mm): a média dos pontos é o centro (200, 100) e todo ponto está a 50 mm dele,
    // com folga de 0,01 mm. Conta no espaço, para não depender do eixo que a chapa escolheu.
    let no_espaco = |p: &[i64; 2]| {
        arr.canto_mm
            + arr.eixo_comprimento * (p[0] as f64 / 1000.0)
            + arr.eixo_largura * (p[1] as f64 / 1000.0)
    };
    let furo_mm: Vec<DVec3> = arr.recortes_um[4].iter().map(no_espaco).collect();
    let centro = furo_mm.iter().fold(DVec3::ZERO, |acc, q| acc + *q) / furo_mm.len() as f64;
    assert!(
        (centro.x - 200.0).abs() <= 0.01 && (centro.y - 100.0).abs() <= 0.01,
        "centro {centro:?} mm"
    );
    for q in &furo_mm {
        let d = (q.x - 200.0).hypot(q.y - 100.0);
        assert!((d - 50.0).abs() <= 0.01, "raio {d} mm: {q:?}");
    }
    let furo_mm2 = area_recortes_mm2(&PlacaPlana {
        recortes_um: vec![arr.recortes_um[4].clone()],
        ..arr.clone()
    });
    let circulo = PI * 50.0 * 50.0;
    assert!(
        (furo_mm2 - circulo).abs() / circulo < 2e-3,
        "furo {furo_mm2} mm²"
    );
}

#[test]
fn area_da_versao_arredondada_passa_a_do_desenho_e_fica_perto_de_pi_r2() {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    let pl = placa_unica(&m);
    let arr = pl.arredondada.as_deref().expect("versão arredondada");
    let area_facetada = 640_000.0 - area_recortes_mm2(&pl);
    let area_arredondada = 640_000.0 - area_recortes_mm2(arr);
    let pi_r2 = PI * 400.0 * 400.0;
    assert!(
        area_arredondada > area_facetada,
        "{area_arredondada} <= {area_facetada}"
    );
    assert!(
        (area_arredondada - pi_r2).abs() / pi_r2 < 2e-4,
        "área {area_arredondada} mm²"
    );
}

#[test]
fn canto_de_raio_50_em_retangulo_600_por_400_mede_exato_e_tem_quatro_sobras() {
    let mut m = ModeloLivre::novo();
    let mut pts = Vec::new();
    for (cx, cy, a0) in [
        (50.0, 50.0, 180.0),
        (550.0, 50.0, 270.0),
        (550.0, 350.0, 0.0),
        (50.0, 350.0, 90.0),
    ] {
        for k in 0..=6 {
            let a = (a0 + 15.0 * k as f64).to_radians();
            pts.push((cx + 50.0 * a.cos(), cy + 50.0 * a.sin()));
        }
    }
    contorno_por_linhas(&mut m, &pts, 0.0);
    let base = face_virada(&m, DVec3::Z);
    puxa_mm(&mut m, base, 18.0);
    let pl = placa_unica(&m);
    let arr = pl.arredondada.as_deref().expect("versão arredondada");
    assert!(
        (arr.comprimento_mm - 600.0).abs() <= 1e-6,
        "comprimento {}",
        arr.comprimento_mm
    );
    assert!(
        (arr.largura_mm - 400.0).abs() <= 1e-6,
        "largura {}",
        arr.largura_mm
    );
    assert_eq!(arr.recortes_um.len(), 4, "um canto por recorte");
    // Quatro cantos de raio 50: 2500 − π·2500/4 = 536,505 mm² cada, mais a corda por dentro do arco: 18 segmentos de
    // 5 graus (15 graus por lado, três partes), cada um com (R²/2)·(θ − sen θ) mm².
    let theta = 5.0_f64.to_radians();
    let por_canto = 536.505 + 18.0 * 1250.0 * (theta - theta.sin());
    let sobras = area_recortes_mm2(arr);
    assert!(
        (sobras - 4.0 * por_canto).abs() <= 0.05,
        "sobras {sobras} mm²"
    );
}

#[test]
fn octogono_fica_octogono_sem_versao_arredondada() {
    let mut m = ModeloLivre::novo();
    let pts: Vec<(f64, f64)> = (0..8)
        .map(|k| {
            let a = (45.0 * k as f64).to_radians();
            (400.0 + 400.0 * a.cos(), 400.0 + 400.0 * a.sin())
        })
        .collect();
    contorno_por_linhas(&mut m, &pts, 0.0);
    let base = face_virada(&m, DVec3::Z);
    puxa_mm(&mut m, base, 18.0);
    let pl = placa_unica(&m);
    assert!(pl.arredondada.is_none(), "octógono não tem curva");
    assert!(!pl.curva_em_lados_retos);
}

#[test]
fn elipse_de_48_lados_fica_com_aviso_e_sem_versao_arredondada() {
    let mut m = ModeloLivre::novo();
    let pts: Vec<(f64, f64)> = (0..48)
        .map(|k| {
            let a = (360.0 * k as f64 / 48.0).to_radians();
            (400.0 + 400.0 * a.cos(), 250.0 + 250.0 * a.sin())
        })
        .collect();
    contorno_por_linhas(&mut m, &pts, 0.0);
    let base = face_virada(&m, DVec3::Z);
    puxa_mm(&mut m, base, 18.0);
    let pl = placa_unica(&m);
    assert!(pl.arredondada.is_none(), "elipse não vira arco");
    assert!(pl.curva_em_lados_retos, "o aviso de curva em lados retos");
    assert!(
        (pl.comprimento_mm - 800.0).abs() <= 1e-3,
        "comprimento {}",
        pl.comprimento_mm
    );
    assert!(
        (pl.largura_mm - 500.0).abs() <= 1e-3,
        "largura {}",
        pl.largura_mm
    );
}

// ---- 5b-2, parte A: veio no disco e a peça juntada com curva ----

/// Dois vetores alinhados (módulo do cosseno, 1e-6).
fn alinhado(a: DVec3, b: DVec3) -> bool {
    a.dot(b).abs() >= 0.999999
}

#[test]
fn disco_no_chao_com_veio_manda_o_eixo_do_veio_para_x_ou_y() {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    let topo = faces_viradas(&m, DVec3::Z);
    assert_eq!(topo.len(), 1, "uma face de cima");
    pinta(&mut m, &topo, &tinta());
    let pl = placa_unica(&m);
    let pintura = pl.pintura.clone().expect("pintura de cima");
    // Face redonda no chão: o veio vale para X ou Y do objeto. A chapa aponta para o eixo que guarda o veio.
    let eixo_do_veio = if pintura.veio_no_comprimento {
        pl.eixo_comprimento
    } else {
        pl.eixo_largura
    };
    assert!(
        alinhado(eixo_do_veio, DVec3::X) || alinhado(eixo_do_veio, DVec3::Y),
        "eixo do veio {eixo_do_veio:?} não é X nem Y"
    );
}

#[test]
fn disco_em_pe_com_veio_manda_o_eixo_do_veio_para_z() {
    let mut m = ModeloLivre::novo();
    let d = desenho::desenhar_circulo(&mut m, None, DVec3::ZERO, DVec3::X, DVec3::Y, 0.4, 24, None)
        .expect("círculo em pé");
    puxa_mm(&mut m, d.faces[0], 18.0);
    let lado = face_virada(&m, DVec3::X);
    pinta(&mut m, &[lado], &tinta());
    let pl = placa_unica(&m);
    let pintura = pl.pintura.clone().expect("pintura da face em pé");
    // Face redonda em pé: o veio corre no Z. A chapa aponta para o eixo que guarda o veio.
    let eixo_do_veio = if pintura.veio_no_comprimento {
        pl.eixo_comprimento
    } else {
        pl.eixo_largura
    };
    assert!(
        alinhado(eixo_do_veio, DVec3::Z),
        "eixo do veio {eixo_do_veio:?}"
    );
}

/// A primeira face de `faces`, como alvo do Juntar.
fn primeira_face(faces: &BTreeSet<u32>) -> AlvoRef {
    AlvoRef::Face(*faces.iter().next().expect("uma face"))
}

/// As faces do grupo `gid`.
fn faces_do_grupo(m: &ModeloLivre, gid: u32) -> BTreeSet<u32> {
    m.modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group == Some(gid))
        .map(|(id, _)| *id)
        .collect()
}

/// Caixa solta (sem grupo), desenhada com o canto em `o` (m) e medidas `l` (m, x, y, z).
fn caixa_solta(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) -> BTreeSet<u32> {
    let antes = faces_do_modelo(m);
    let cantos = [
        o,
        o + DVec3::new(l[0], 0.0, 0.0),
        o + DVec3::new(l[0], l[1], 0.0),
        o + DVec3::new(0.0, l[1], 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, cantos, None).expect("retângulo solto");
    puxa_para_cima(m, d.faces[0], l[2]);
    faces_do_modelo(m).difference(&antes).copied().collect()
}

/// Leva os vértices das faces `faces` pelo vetor `d` (m), por `operar` (sem fundir vértices).
fn levar(m: &mut ModeloLivre, faces: &BTreeSet<u32>, d: DVec3) {
    let vertices: BTreeSet<u32> = faces
        .iter()
        .flat_map(|f| {
            m.modelo().faces[f]
                .loops()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        })
        .collect();
    m.operar(None, |x| {
        for v in &vertices {
            if let Some(vert) = x.vertices.get_mut(v) {
                vert.p += d;
            }
        }
        Ok(())
    })
    .expect("levar");
}

/// Juntar que tem de dar certo, com prazo de 5 s (como em `tests/juntar.rs`).
fn juntar_ok(m: &mut ModeloLivre, alvos: &[AlvoRef]) -> Juntado {
    juntar(m, alvos, Some(Duration::from_secs(5))).expect("juntar")
}

#[test]
fn disco_juntado_com_caixa_que_sobra_pela_curva_fica_arredondado() {
    // Disco: centro na origem, raio 400 mm, 24 lados, z de 0 a 18 mm, agrupado logo depois de feito.
    let mut m = ModeloLivre::novo();
    let antes = faces_do_modelo(&m);
    let d = desenho::desenhar_circulo(&mut m, None, DVec3::ZERO, DVec3::Z, DVec3::X, 0.4, 24, None)
        .expect("círculo");
    puxa_para_cima(&mut m, d.faces[0], 0.018);
    let disco = agrupa_novas(&mut m, &antes);
    // Caixa: x de 300 a 700 mm, y de -100 a 100 mm, z de 0 a 18 mm (mesma altura). Desenhada longe e levada.
    let caixa = caixa_solta(&mut m, pm(5000.0, 5000.0, 0.0), [0.4, 0.2, 0.018]);
    levar(&mut m, &caixa, pm(300.0 - 5000.0, -100.0 - 5000.0, 0.0));
    let alvos = [
        primeira_face(&faces_do_grupo(&m, disco)),
        primeira_face(&caixa),
    ];
    let j = juntar_ok(&mut m, &alvos);
    assert!(!j.faces.is_empty(), "a peça juntada tem faces");
    let pl = placa_unica(&m);
    let arredondada = pl
        .arredondada
        .as_deref()
        .expect("a curva que sobrou vira arco: arredondada é Some");
    // Os pontos do arco que sobrou ficam a 400 ± 0,002 mm do centro (o eixo Z passa pelo centro do disco). Exceção: a
    // ponta de cada lado parcial, onde o arco é cortado pela aresta reta da caixa (y = ±100 mm). Pelo contrato 5a,
    // regra 2, e pelo plano, seção 6, item 5, essa ponta fica onde o desenho a pôs, e o raio dela vai até o da própria
    // ponta: a conta dá x = 386,835 mm e raio 399,551 mm (a corda do arco naquele ponto).
    let pontos: Vec<DVec3> = arredondada
        .recortes_um
        .iter()
        .flatten()
        .map(|[x, y]| {
            arredondada.canto_mm
                + arredondada.eixo_comprimento * (*x as f64 / 1000.0)
                + arredondada.eixo_largura * (*y as f64 / 1000.0)
        })
        .collect();
    let perto_do_arco: Vec<DVec3> = pontos
        .iter()
        .copied()
        .filter(|p| (raio_no_plano(p) - 400.0).abs() < 1.0)
        .collect();
    let no_circulo: Vec<DVec3> = perto_do_arco
        .iter()
        .copied()
        .filter(|p| (raio_no_plano(p) - 400.0).abs() <= 0.002)
        .collect();
    let encontros: Vec<DVec3> = perto_do_arco
        .iter()
        .copied()
        .filter(|p| (raio_no_plano(p) - 400.0).abs() > 0.002)
        .collect();
    assert!(
        no_circulo.len() >= 200,
        "pontos do arco a 400 ± 0,002 mm: {}",
        no_circulo.len()
    );
    assert_eq!(encontros.len(), 2, "dois pontos de encontro: {encontros:?}");
    assert!(
        encontros.iter().any(|e| e.y > 0.0) && encontros.iter().any(|e| e.y < 0.0),
        "um encontro em cada aresta, em y = +100 e y = -100: {encontros:?}"
    );
    for e in &encontros {
        assert!((e.y.abs() - 100.0).abs() <= 0.002, "y do encontro: {e:?}");
        assert!((e.x - 386.835).abs() <= 0.002, "x do encontro: {e:?}");
        assert!(
            (raio_no_plano(e) - 399.551).abs() <= 0.002,
            "raio do encontro: {}",
            raio_no_plano(e)
        );
    }
}

/// O raio, em mm, de um ponto do plano do disco (distância ao eixo Z que passa pelo centro).
fn raio_no_plano(p: &DVec3) -> f64 {
    (p.x * p.x + p.y * p.y).sqrt()
}

// ---- correção 1 (modelo_livre): linha no disco, escala e disco girado ----

/// A versão arredondada da única peça de `m`.
fn arredondada_de(m: &ModeloLivre) -> PlacaPlana {
    placa_unica(m)
        .arredondada
        .as_deref()
        .cloned()
        .expect("versão arredondada")
}

/// O disco sem nenhuma linha desenhada: a referência dos testes da linha.
fn disco_sem_linha_arredondado() -> PlacaPlana {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    arredondada_de(&m)
}

/// Ponto (mm) de um vértice do disco de 24 lados, raio 400, no ângulo `graus` (o primeiro vértice no eixo X).
fn vertice_do_disco(graus: f64) -> (f64, f64) {
    let a = graus.to_radians();
    (400.0 * a.cos(), 400.0 * a.sin())
}

/// O meio da corda do disco entre os vértices `g0` e `g1` (graus), em mm.
fn meio_da_corda(g0: f64, g1: f64) -> (f64, f64) {
    let (p, q) = (vertice_do_disco(g0), vertice_do_disco(g1));
    ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0)
}

/// Onde a reta de altura `y` (mm) corta o lado entre os vértices `g0` e `g1` (graus) do disco.
fn corte_no_lado(y: f64, g0: f64, g1: f64) -> (f64, f64) {
    let (p, q) = (vertice_do_disco(g0), vertice_do_disco(g1));
    let t = (y - p.1) / (q.1 - p.1);
    (p.0 + t * (q.0 - p.0), y)
}

/// O disco de 24 lados, raio 400, puxado 18 mm, com uma linha reta (mm) desenhada no plano `z_mm` (0: face de baixo;
/// 18: face de cima).
fn disco_com_linha(z_mm: f64, a: (f64, f64), b: (f64, f64)) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    desenho::desenhar_linha(&mut m, None, pm(a.0, a.1, z_mm), pm(b.0, b.1, z_mm), None)
        .expect("linha");
    m
}

/// Dois conjuntos de recortes (µm) batem ponto a ponto com folga de 1 µm; a ordem dos recortes e dos pontos não importa.
fn mesmos_recortes_com_folga(a: &[Vec<[i64; 2]>], b: &[Vec<[i64; 2]>]) -> bool {
    let perto_de = |p: [i64; 2], r: &[[i64; 2]]| {
        r.iter()
            .any(|q| (p[0] - q[0]).abs() <= 1 && (p[1] - q[1]).abs() <= 1)
    };
    let iguais = |ra: &[[i64; 2]], rb: &[[i64; 2]]| {
        ra.len() == rb.len()
            && ra.iter().all(|&p| perto_de(p, rb))
            && rb.iter().all(|&q| perto_de(q, ra))
    };
    a.len() == b.len() && a.iter().all(|ra| b.iter().any(|rb| iguais(ra, rb)))
}

/// A versão arredondada de `m` é a de `sem`: comprimento, largura e recortes (folga de 1 µm).
fn confere_mesma_arredondada(m: &ModeloLivre, sem: &PlacaPlana) {
    let com = arredondada_de(m);
    assert!(
        (com.comprimento_mm - sem.comprimento_mm).abs() <= 1e-3,
        "comprimento {}",
        com.comprimento_mm
    );
    assert!(
        (com.largura_mm - sem.largura_mm).abs() <= 1e-3,
        "largura {}",
        com.largura_mm
    );
    assert!(
        mesmos_recortes_com_folga(&com.recortes_um, &sem.recortes_um),
        "recortes {:?}",
        com.recortes_um
    );
}

#[test]
fn linha_na_face_de_cima_entre_meios_de_lados_nao_muda_a_arredondada() {
    let sem = disco_sem_linha_arredondado();
    let (a, b) = (meio_da_corda(0.0, 15.0), meio_da_corda(165.0, 180.0));
    confere_mesma_arredondada(&disco_com_linha(18.0, a, b), &sem);
}

#[test]
fn linha_na_face_de_baixo_entre_meios_de_lados_nao_muda_a_arredondada() {
    let sem = disco_sem_linha_arredondado();
    let (a, b) = (meio_da_corda(0.0, 15.0), meio_da_corda(165.0, 180.0));
    confere_mesma_arredondada(&disco_com_linha(0.0, a, b), &sem);
}

#[test]
fn linha_em_y_300_na_face_de_cima_nao_muda_a_arredondada() {
    let sem = disco_sem_linha_arredondado();
    let (a, b) = (
        corte_no_lado(300.0, 45.0, 60.0),
        corte_no_lado(300.0, 120.0, 135.0),
    );
    confere_mesma_arredondada(&disco_com_linha(18.0, a, b), &sem);
}

#[test]
fn linha_em_y_300_na_face_de_baixo_nao_muda_a_arredondada() {
    let sem = disco_sem_linha_arredondado();
    let (a, b) = (
        corte_no_lado(300.0, 45.0, 60.0),
        corte_no_lado(300.0, 120.0, 135.0),
    );
    confere_mesma_arredondada(&disco_com_linha(0.0, a, b), &sem);
}

/// O disco de 24 lados, raio 400, puxado 18 mm, com o furo redondo do centro (raio 50, 24 lados) vazado na face de
/// cima. Com `com_linha`, uma reta na face de cima liga o vértice 0 do furo (50, 0) ao vértice 0 do disco (400, 0).
fn disco_com_furo_e_linha(com_linha: bool) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    let furo = circulo_mm(&mut m, (0.0, 0.0), 18.0, 50.0, 24);
    puxa_mm(&mut m, furo, -18.0);
    if com_linha {
        let (ini, fim) = (pm(50.0, 0.0, 18.0), pm(400.0, 0.0, 18.0));
        let vertices = vertices_mm(&m);
        assert!(
            vertices.iter().any(|v| v.distance(ini * 1000.0) <= 1e-6),
            "início sem vértice do furo"
        );
        assert!(
            vertices.iter().any(|v| v.distance(fim * 1000.0) <= 1e-6),
            "fim sem vértice do disco"
        );
        desenho::desenhar_linha(&mut m, None, ini, fim, None).expect("linha");
    }
    m
}

#[test]
fn linha_da_borda_do_furo_ate_a_borda_do_disco_nao_muda_os_recortes() {
    let sem = arredondada_de(&disco_com_furo_e_linha(false));
    confere_mesma_arredondada(&disco_com_furo_e_linha(true), &sem);
}

#[test]
fn l_dentro_de_grupo_com_escala_2_mede_1200_1000_36_e_vertices_conferem() {
    let mut m = ModeloLivre::novo();
    l_puxado(&mut m);
    agrupa_novas(&mut m, &BTreeSet::new());
    gira(&mut m, DMat4::from_scale(DVec3::splat(2.0)));
    let pl = placa_unica(&m);
    let (maior, menor) = (
        pl.comprimento_mm.max(pl.largura_mm),
        pl.comprimento_mm.min(pl.largura_mm),
    );
    assert!((maior - 1200.0).abs() <= TOL_MM, "maior lado {maior}");
    assert!((menor - 1000.0).abs() <= TOL_MM, "menor lado {menor}");
    assert!(
        (pl.espessura_mm - 36.0).abs() <= TOL_MM,
        "espessura {}",
        pl.espessura_mm
    );
    assert_eq!(pl.recortes_um.len(), 1, "um recorte: {:?}", pl.recortes_um);
    let area = area_recortes_mm2(&pl);
    assert!((area - 480_000.0).abs() <= 1e-3, "sobra {area}");
    confere_vertices_fora_dos_recortes(&m, &pl);
}

#[test]
fn disco_girado_7_5_graus_arredondada_no_espaco_fica_a_400_mm_do_centro() {
    let mut m = ModeloLivre::novo();
    disco_de_24_puxado(&mut m);
    gira(&mut m, DMat4::from_rotation_z(7.5_f64.to_radians()));
    let pl = placa_unica(&m);
    let arr = pl.arredondada.as_deref().expect("versão arredondada");
    let (mut conferidos, mut maior_erro) = (0usize, 0.0_f64);
    for recorte in &arr.recortes_um {
        for p in recorte {
            // Os quatro cantos da chapa (0 ou 800 mm em cada eixo) não são do arco: ficam fora da conta.
            let canto = (p[0] == 0 || p[0] == 800_000) && (p[1] == 0 || p[1] == 800_000);
            if canto {
                continue;
            }
            let q = arr.canto_mm
                + arr.eixo_comprimento * (p[0] as f64 / 1000.0)
                + arr.eixo_largura * (p[1] as f64 / 1000.0);
            maior_erro = maior_erro.max((q.x.hypot(q.y) - 400.0).abs());
            conferidos += 1;
        }
    }
    assert!(conferidos > 100, "pontos conferidos: {conferidos}");
    assert!(
        maior_erro <= 0.003,
        "erro de {maior_erro} mm do centro do disco"
    );
}
