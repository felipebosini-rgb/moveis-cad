//! Peça do desenho como chapa (V1a, testes 1 a 5 do contrato): medidas, posição, eixos e o canto, em milímetros.
//! Medidas inventadas, em milímetros. Os ajudantes seguem os de `tests/peca_fechada.rs`. Tolerância de 1e-6 mm, salvo
//! onde o teste diz outra.

use glam::{DMat4, DVec3};
use modelo_livre::desenho;
use modelo_livre::placa::{PecaDoDesenho, PlacaPlana, pecas_do_desenho};
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::transformar;
use modelo_livre::{AlvoRef, ModeloLivre};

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
