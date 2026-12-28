//! Peça do desenho como chapa: medidas, posição, eixos e o canto, em milímetros.
//! Medidas inventadas, em milímetros. Os ajudantes seguem os de `tests/peca_fechada.rs`. Tolerância de 1e-6 mm, salvo
//! onde o teste diz outra.

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::{DMat4, DVec3};
use modelo::{Id, Material as MaterialDoProjeto};
use modelo_livre::desenho;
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
fn entalhe_em_l_e_recortada() {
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
    assert_eq!(motivo_unico(&m), MotivoDeFicar::Recortada);
}

#[test]
fn furo_que_atravessa_e_recortada() {
    let mut m = ModeloLivre::novo();
    let base = retangulo_mm(&mut m, 0.0, 600.0, 0.0, 500.0, 0.0);
    puxa_mm(&mut m, base, 18.0);
    let furo = retangulo_mm(&mut m, 250.0, 350.0, 200.0, 300.0, 18.0);
    puxa_mm(&mut m, furo, -18.0);
    assert_eq!(motivo_unico(&m), MotivoDeFicar::Recortada);
}

#[test]
fn canto_cortado_a_45_graus_e_recortada() {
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
    assert_eq!(motivo_unico(&m), MotivoDeFicar::Recortada);
}

#[test]
fn cilindro_de_24_lados_raio_400_altura_18_e_recortada() {
    let mut m = ModeloLivre::novo();
    let d = desenho::desenhar_circulo(&mut m, None, DVec3::ZERO, DVec3::Z, DVec3::X, 0.4, 24, None)
        .expect("círculo");
    puxa_para_cima(&mut m, d.faces[0], 0.018);
    assert_eq!(motivo_unico(&m), MotivoDeFicar::Recortada);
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
