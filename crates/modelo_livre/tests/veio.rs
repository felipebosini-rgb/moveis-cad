//! Veio da face pintada (P8a): a conta de `veio.rs`, medida pela malha (`uvs`), em milímetros. Metros na geometria;
//! os ajudantes seguem os de `tests/pintar.rs` e `tests/puxar.rs`. Tolerância de 0,01 mm, salvo onde o teste diz.

use std::collections::{BTreeMap, BTreeSet};

use glam::{DMat4, DVec3};
use modelo::{Id, Material as MaterialDoProjeto};
use modelo_livre::alvos::AlvoRef;
use modelo_livre::desenho;
use modelo_livre::malha::{MalhaLivre, malha_do_modelo};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::transformar;
use modelo_livre::{ModeloLivre, caixa_em_mm, de_geometria};
use sketchcraft::csg;
use sketchcraft::model::Material;

const TOL: f64 = 0.01;

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn caixa(lados_mm: [f64; 3]) -> ModeloLivre {
    let geometria = caixa_em_mm(lados_mm).expect("caixa de teste");
    de_geometria(&geometria).expect("abre a caixa").0
}

/// Pinta todas as faces com um material do projeto.
fn pintar_tudo(m: &mut ModeloLivre) {
    let faces: Vec<u32> = m.modelo().faces.keys().copied().collect();
    pintar_ids(m, &faces);
}

fn pintar_ids(m: &mut ModeloLivre, faces: &[u32]) {
    let material: Id<MaterialDoProjeto> = Id::novo();
    let tinta = Tinta::do_projeto(material, [200, 100, 50]);
    pintar(m, faces, Some(&tinta), Quais::Todas, None).expect("pinta");
}

/// A face cuja normal aponta mais para `direcao`.
fn face_virada_para(m: &ModeloLivre, direcao: DVec3) -> u32 {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .max_by(|a, b| {
            md.normal(*a)
                .dot(direcao)
                .total_cmp(&md.normal(*b).dot(direcao))
        })
        .expect("uma face")
}

/// A face do modelo cujo centro está mais perto de `c`.
fn face_em(m: &ModeloLivre, c: DVec3) -> u32 {
    let md = m.modelo();
    *md.faces
        .keys()
        .min_by(|a, b| {
            md.center(**a)
                .distance(c)
                .total_cmp(&md.center(**b).distance(c))
        })
        .expect("uma face")
}

/// Um círculo de 24 lados e raio 300 mm no chão, puxado `distancia` metros para cima.
fn circulo_puxado(distancia: f64) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.0, 0.0, 0.0),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.3,
        24,
        None,
    )
    .expect("o círculo entra");
    let piso = face_em(&m, p(0.0, 0.0, 0.0));
    puxar(&mut m, piso, distancia, None).expect("o puxar cabe");
    m
}

/// Os cantos do triângulo `i` (mm).
fn ponto_mm(malha: &MalhaLivre, i: usize, k: usize) -> DVec3 {
    let v = malha.vertices[malha.triangulos[i].vertices[k] as usize];
    p(v[0], v[1], v[2])
}

/// O (u, v) do canto `k` do triângulo `i` (mm).
fn uv(malha: &MalhaLivre, i: usize, k: usize) -> [f64; 2] {
    let x = malha.uvs[i][k];
    [f64::from(x[0]), f64::from(x[1])]
}

fn todos(malha: &MalhaLivre) -> Vec<usize> {
    (0..malha.triangulos.len()).collect()
}

/// Os triângulos com os três cantos na coordenada `eixo` (0 = X, 1 = Y, 2 = Z) igual a `valor` (mm).
fn plano(malha: &MalhaLivre, eixo: usize, valor: f64) -> Vec<usize> {
    todos(malha)
        .into_iter()
        .filter(|&i| (0..3).all(|k| (ponto_mm(malha, i, k).to_array()[eixo] - valor).abs() < 1e-6))
        .collect()
}

/// Os triângulos que não estão todos no mesmo plano horizontal: a lateral de uma peça puxada.
fn lateral(malha: &MalhaLivre) -> Vec<usize> {
    todos(malha)
        .into_iter()
        .filter(|&i| {
            let z = ponto_mm(malha, i, 0).z;
            !(0..3).all(|k| (ponto_mm(malha, i, k).z - z).abs() < 1e-6)
        })
        .collect()
}

/// O menor ou o maior valor da coordenada `eixo` dos cantos de `tris` (mm).
fn extremo(malha: &MalhaLivre, tris: &[usize], eixo: usize, maximo: bool) -> f64 {
    let valores = tris
        .iter()
        .flat_map(|&i| (0..3).map(move |k| ponto_mm(malha, i, k).to_array()[eixo]));
    if maximo {
        valores.fold(f64::MIN, f64::max)
    } else {
        valores.fold(f64::MAX, f64::min)
    }
}

/// O menor ou o maior u (`eixo` = 0) ou v (`eixo` = 1) dos cantos de `tris` (mm).
fn extremo_uv(malha: &MalhaLivre, tris: &[usize], eixo: usize, maximo: bool) -> f64 {
    let valores = tris
        .iter()
        .flat_map(|&i| (0..3).map(move |k| uv(malha, i, k)[eixo]));
    if maximo {
        valores.fold(f64::MIN, f64::max)
    } else {
        valores.fold(f64::MAX, f64::min)
    }
}

/// Confere, em mm, o u (`eixo` = 0) ou o v (`eixo` = 1) dos cantos de `tris` contra `esperado(ponto)`.
fn confere_eixo(malha: &MalhaLivre, tris: &[usize], eixo: usize, esperado: impl Fn(DVec3) -> f64) {
    assert!(!tris.is_empty(), "nenhum triângulo para conferir");
    for &i in tris {
        assert_eq!(malha.uvs[i].len(), 3);
        for k in 0..3 {
            let q = ponto_mm(malha, i, k);
            let obtido = uv(malha, i, k)[eixo];
            let e = esperado(q);
            assert!(
                (obtido - e).abs() < TOL,
                "triângulo {i}, canto {k}, ponto {q:?}: {obtido:.3} em vez de {e:.3}"
            );
        }
    }
}

/// A distância entre dois cantos do triângulo, em (u, v), é a mesma que no espaço, em mm.
fn escala_real(malha: &MalhaLivre, tris: &[usize]) {
    for &i in tris {
        for (k, l) in [(0, 1), (1, 2), (0, 2)] {
            let no_espaco = (ponto_mm(malha, i, k) - ponto_mm(malha, i, l)).length();
            let (a, b) = (uv(malha, i, k), uv(malha, i, l));
            let no_veio = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
            assert!(
                (no_espaco - no_veio).abs() < TOL,
                "triângulo {i}: {no_espaco:.3} mm no espaço e {no_veio:.3} mm no veio"
            );
        }
    }
}

/// Quantos pontos do modelo (mm) recebem mais de um (u, v) entre `tris`. Numa superfície fechada, só a emenda
/// (o ponto de partida do desenrolar) dá volta: dois pontos, em cima e embaixo.
fn pontos_com_uv_diferente(malha: &MalhaLivre, tris: &[usize]) -> usize {
    let mut mapa: BTreeMap<[i64; 3], BTreeSet<[i64; 2]>> = BTreeMap::new();
    for &i in tris {
        for k in 0..3 {
            let q = ponto_mm(malha, i, k)
                .to_array()
                .map(|c| (c * 100.0).round() as i64);
            let t = uv(malha, i, k).map(|c| (c * 100.0).round() as i64);
            mapa.entry(q).or_default().insert(t);
        }
    }
    mapa.values().filter(|s| s.len() > 1).count()
}

/// Uma caixa com o material do núcleo (sem prefixo do projeto): não tem veio do projeto.
fn caixa_com_material_do_nucleo() -> ModeloLivre {
    let base = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.4, 0.0),
        p(0.0, 0.4, 0.0),
    ];
    let poligonos = csg::prism(&base, p(0.0, 0.0, 0.3), Some("madeira".to_string()));
    let mut m = ModeloLivre::novo();
    m.operar(None, |md| {
        md.materials.insert(
            "madeira".to_string(),
            Material {
                color: [0.5, 0.3, 0.2],
                opacity: 1.0,
                ..Default::default()
            },
        );
        csg::to_group(md, &poligonos, "c")
    })
    .expect("a caixa entra");
    m
}

#[test]
fn caixa_600_400_300_tudo_pintada_tem_veio_nas_faces_certas() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    pintar_tudo(&mut m);
    let malha = malha_do_modelo(&m);
    assert_eq!(malha.uvs.len(), malha.triangulos.len());
    let todos = todos(&malha);
    let xmin = extremo(&malha, &todos, 0, false);
    let ymin = extremo(&malha, &todos, 1, false);
    let zmin = extremo(&malha, &todos, 2, false);
    let zmax = extremo(&malha, &todos, 2, true);
    let xmax = extremo(&malha, &todos, 0, true);
    // a de cima: 600 × 400, u cresce com X; v com Y
    let topo = plano(&malha, 2, zmax);
    confere_eixo(&malha, &topo, 0, |q| q.x - xmin);
    confere_eixo(&malha, &topo, 1, |q| q.y - ymin);
    // a de 400 × 300 (X = máximo): u corre em Y; v é Z (n × u = X × Y)
    let lado = plano(&malha, 0, xmax);
    confere_eixo(&malha, &lado, 0, |q| q.y - ymin);
    confere_eixo(&malha, &lado, 1, |q| q.z - zmin);
    escala_real(&malha, &topo);
    escala_real(&malha, &lado);
}

#[test]
fn so_uma_face_pintada_as_outras_ficam_zero_e_sem_pintura_nao_ha_veio() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let topo_id = face_virada_para(&m, DVec3::Z);
    pintar_ids(&mut m, &[topo_id]);
    let malha = malha_do_modelo(&m);
    assert_eq!(malha.uvs.len(), malha.triangulos.len());
    let topo = plano(&malha, 2, extremo(&malha, &todos(&malha), 2, true));
    assert_eq!(topo.len(), 2, "a face de cima tem dois triângulos");
    let xmin = extremo(&malha, &topo, 0, false);
    let ymin = extremo(&malha, &topo, 1, false);
    confere_eixo(&malha, &topo, 0, |q| q.x - xmin);
    confere_eixo(&malha, &topo, 1, |q| q.y - ymin);
    for i in todos(&malha).into_iter().filter(|i| !topo.contains(i)) {
        assert_eq!(
            malha.uvs[i], [[0.0; 2]; 3],
            "triângulo {i} sem material do projeto"
        );
    }

    let sem_pintura = malha_do_modelo(&caixa([600.0, 400.0, 300.0]));
    assert!(sem_pintura.uvs.is_empty(), "sem pintura, sem veio");

    let nucleo = caixa_com_material_do_nucleo();
    assert!(
        nucleo
            .modelo()
            .faces
            .values()
            .any(|f| f.material.as_deref() == Some("madeira")),
        "a caixa cita o material do núcleo"
    );
    assert!(
        malha_do_modelo(&nucleo).uvs.is_empty(),
        "material do núcleo não tem veio"
    );
}

#[test]
fn porta_em_pe_500_18_1800_tem_u_em_z() {
    let mut m = caixa([500.0, 18.0, 1800.0]);
    pintar_tudo(&mut m);
    let malha = malha_do_modelo(&m);
    let todos = todos(&malha);
    let ymin = extremo(&malha, &todos, 1, false);
    let zmin = extremo(&malha, &todos, 2, false);
    let xmax = extremo(&malha, &todos, 0, true);
    // a frente (Y mínimo): 500 × 1800; u corre em +Z de 0 a 1800
    let frente = plano(&malha, 1, ymin);
    confere_eixo(&malha, &frente, 0, |q| q.z - zmin);
    // v = n × u = (−Y) × Z = −X, desconta o mínimo: vai de 0 a 500
    confere_eixo(&malha, &frente, 1, |q| xmax - q.x);
    escala_real(&malha, &frente);
}

#[test]
fn face_quadrada_em_pe_tem_u_em_z() {
    let mut m = caixa([600.0, 18.0, 600.0]);
    pintar_tudo(&mut m);
    let malha = malha_do_modelo(&m);
    let todos = todos(&malha);
    let ymin = extremo(&malha, &todos, 1, false);
    let zmin = extremo(&malha, &todos, 2, false);
    // quadrada em pé (Y mínimo, 600 × 600): a mais em pé é Z
    let frente = plano(&malha, 1, ymin);
    confere_eixo(&malha, &frente, 0, |q| q.z - zmin);
    escala_real(&malha, &frente);
}

#[test]
fn face_quadrada_deitada_tem_u_em_y() {
    // a de cima de uma caixa 600 × 600 × 18: quadrada e deitada; a mais em pé dos dois eixos é Y
    let mut m = caixa([600.0, 600.0, 18.0]);
    pintar_tudo(&mut m);
    let malha = malha_do_modelo(&m);
    let topo = plano(&malha, 2, 18.0);
    assert!(!topo.is_empty(), "a de cima está em z = 18 mm");
    let ymin_topo = extremo(&malha, &topo, 1, false);
    confere_eixo(&malha, &topo, 0, |q| q.y - ymin_topo);
    escala_real(&malha, &topo);
}

#[test]
fn peca_girada_30_graus_segue_o_lado_girado() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    pintar_tudo(&mut m);
    let alvos: Vec<AlvoRef> = m
        .modelo()
        .faces
        .keys()
        .map(|id| AlvoRef::Face(*id))
        .collect();
    transformar(
        &mut m,
        &alvos,
        DMat4::from_rotation_z(30f64.to_radians()),
        None,
    )
    .expect("a peça gira");
    let malha = malha_do_modelo(&m);
    let zmax = extremo(&malha, &todos(&malha), 2, true);
    let topo = plano(&malha, 2, zmax);
    let d = p(30f64.to_radians().cos(), 30f64.to_radians().sin(), 0.0);
    let m_malha = &malha;
    let umin = topo
        .iter()
        .flat_map(|&i| (0..3).map(move |k| ponto_mm(m_malha, i, k)))
        .map(|q| q.dot(d))
        .fold(f64::MAX, f64::min);
    // o lado de 600 girado: u vai de 0 a 600 ao longo de d
    confere_eixo(&malha, &topo, 0, |q| q.dot(d) - umin);
    escala_real(&malha, &topo);
}

#[test]
fn circulo_de_24_puxado_18_tampa_em_y_e_lateral_desenrolada_pela_volta() {
    let mut m = circulo_puxado(0.018);
    pintar_tudo(&mut m);
    let malha = malha_do_modelo(&m);
    let tampa = plano(&malha, 2, 18.0);
    assert!(!tampa.is_empty(), "a tampa está em z = 18 mm");
    let ymin_tampa = extremo(&malha, &tampa, 1, false);
    confere_eixo(&malha, &tampa, 0, |q| q.y - ymin_tampa);
    escala_real(&malha, &tampa);

    let lateral = lateral(&malha);
    // v de 0 a 18 mm
    assert!(
        extremo_uv(&malha, &lateral, 1, false).abs() < TOL,
        "v começa em 0"
    );
    assert!(
        (extremo_uv(&malha, &lateral, 1, true) - 18.0).abs() < TOL,
        "v vai até 18"
    );
    // u ao longo da volta: 24 lados de 600 · sen(180°/24) mm cada
    let lado = 600.0 * (std::f64::consts::PI / 24.0).sin();
    assert!(
        extremo_uv(&malha, &lateral, 0, false).abs() < TOL,
        "u começa em 0"
    );
    assert!(
        (extremo_uv(&malha, &lateral, 0, true) - 24.0 * lado).abs() < 0.1,
        "o maior u é 24 × o lado"
    );
    // em cada aresta comum, os dois lados dão o mesmo (u, v), menos a emenda (dois pontos)
    assert!(pontos_com_uv_diferente(&malha, &lateral) <= 2);
    escala_real(&malha, &lateral);
}

#[test]
fn circulo_de_24_puxado_700_lateral_tem_u_em_z() {
    let mut m = circulo_puxado(0.7);
    pintar_tudo(&mut m);
    let malha = malha_do_modelo(&m);
    let lateral = lateral(&malha);
    let zmin = extremo(&malha, &lateral, 2, false);
    confere_eixo(&malha, &lateral, 0, |q| q.z - zmin);
    let lado = 600.0 * (std::f64::consts::PI / 24.0).sin();
    assert!(
        (extremo_uv(&malha, &lateral, 1, true) - 24.0 * lado).abs() < 0.1,
        "v desenrola a volta inteira"
    );
    assert!(pontos_com_uv_diferente(&malha, &lateral) <= 2);
    escala_real(&malha, &lateral);
}

#[test]
fn circulo_de_24_puxado_100_lateral_baixa_tem_u_em_z() {
    // limite conhecido (ver o topo de `veio.rs`): raio 300, altura 100, 24 lados; a faceta tem 78 × 100 mm
    let mut m = circulo_puxado(0.1);
    pintar_tudo(&mut m);
    let malha = malha_do_modelo(&m);
    let lateral = lateral(&malha);
    let zmin = extremo(&malha, &lateral, 2, false);
    confere_eixo(&malha, &lateral, 0, |q| q.z - zmin);
    escala_real(&malha, &lateral);
}

#[test]
fn triangulo_retangulo_de_400_por_300_tem_u_no_cateto() {
    let mut m = ModeloLivre::novo();
    let a = p(0.0, 0.0, 0.0);
    let b = p(0.4, 0.0, 0.0);
    let c = p(0.0, 0.3, 0.0);
    for (de, ate) in [(a, b), (b, c), (c, a)] {
        desenho::desenhar_linha(&mut m, None, de, ate, None).expect("a linha entra");
    }
    let face = face_virada_para(&m, DVec3::Z);
    pintar_ids(&mut m, &[face]);
    let malha = malha_do_modelo(&m);
    let tudo = todos(&malha);
    let xmin = extremo(&malha, &tudo, 0, false);
    // o cateto de 400 em X: u corre em X, não na hipotenusa
    confere_eixo(&malha, &tudo, 0, |q| q.x - xmin);
    escala_real(&malha, &tudo);
}

#[test]
fn hexagono_regular_deitado_tem_u_em_y() {
    let mut m = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.0, 0.0, 0.0),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.3,
        6,
        None,
    )
    .expect("o hexágono entra");
    let face = face_virada_para(&m, DVec3::Z);
    pintar_ids(&mut m, &[face]);
    let malha = malha_do_modelo(&m);
    let tudo = todos(&malha);
    let ymin = extremo(&malha, &tudo, 1, false);
    confere_eixo(&malha, &tudo, 0, |q| q.y - ymin);
    escala_real(&malha, &tudo);
}

#[test]
fn duas_malhas_do_mesmo_modelo_sao_iguais() {
    let mut m = circulo_puxado(0.018);
    pintar_tudo(&mut m);
    assert_eq!(malha_do_modelo(&m), malha_do_modelo(&m));
    let mut caixa_pintada = caixa([600.0, 400.0, 300.0]);
    pintar_tudo(&mut caixa_pintada);
    assert_eq!(
        malha_do_modelo(&caixa_pintada),
        malha_do_modelo(&caixa_pintada)
    );
}

/// Um triângulo desenhado no chão (metros), com a face pintada.
fn triangulo_pintado(a: DVec3, b: DVec3, c: DVec3) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    for (de, ate) in [(a, b), (b, c), (c, a)] {
        desenho::desenhar_linha(&mut m, None, de, ate, None).expect("a linha entra");
    }
    let face = face_virada_para(&m, DVec3::Z);
    pintar_ids(&mut m, &[face]);
    m
}

/// Os alvos das faces do modelo, para mover a peça com `transformar`.
fn alvos_das_faces(m: &ModeloLivre) -> Vec<AlvoRef> {
    m.modelo()
        .faces
        .keys()
        .map(|id| AlvoRef::Face(*id))
        .collect()
}

/// Frontão isósceles: base 600 em X, altura 350. A base é o lado alinhado com o contorno: o veio vai nela, e não
/// na perna (460,9 mm), que é a de menor lado maior.
fn frontao() -> ModeloLivre {
    triangulo_pintado(p(0.0, 0.0, 0.0), p(0.6, 0.0, 0.0), p(0.3, 0.35, 0.0))
}

#[test]
fn frontao_de_base_600_tem_u_na_base() {
    let m = frontao();
    let malha = malha_do_modelo(&m);
    let tudo = todos(&malha);
    let xmin = extremo(&malha, &tudo, 0, false);
    confere_eixo(&malha, &tudo, 0, |q| q.x - xmin);
    escala_real(&malha, &tudo);
    assert!(
        (extremo_uv(&malha, &tudo, 0, true) - 600.0).abs() < TOL,
        "u vai de 0 a 600"
    );
}

#[test]
fn frontao_girado_30_graus_segue_a_base() {
    let mut m = frontao();
    let alvos = alvos_das_faces(&m);
    transformar(
        &mut m,
        &alvos,
        DMat4::from_rotation_z(30f64.to_radians()),
        None,
    )
    .expect("o frontão gira");
    let malha = malha_do_modelo(&m);
    let tudo = todos(&malha);
    let d = p(30f64.to_radians().cos(), 30f64.to_radians().sin(), 0.0);
    let m_malha = &malha;
    let umin = tudo
        .iter()
        .flat_map(|&i| (0..3).map(move |k| ponto_mm(m_malha, i, k)))
        .map(|q| q.dot(d))
        .fold(f64::MAX, f64::min);
    confere_eixo(&malha, &tudo, 0, |q| q.dot(d) - umin);
    escala_real(&malha, &tudo);
}

#[test]
fn frontao_movido_tem_os_mesmos_uvs() {
    let antes = malha_do_modelo(&frontao());
    let mut m = frontao();
    let alvos = alvos_das_faces(&m);
    transformar(
        &mut m,
        &alvos,
        DMat4::from_translation(p(0.1237, -0.0871, 0.0)),
        None,
    )
    .expect("o frontão anda");
    let depois = malha_do_modelo(&m);
    let tudo = todos(&depois);
    // a peça saiu do lugar: o X mínimo foi a 123,7 mm e o Y mínimo, a −87,1 mm
    assert!(
        (extremo(&depois, &tudo, 0, false) - 123.7).abs() < TOL,
        "X mínimo a 123,7 mm"
    );
    assert!(
        (extremo(&depois, &tudo, 1, false) + 87.1).abs() < TOL,
        "Y mínimo a −87,1 mm"
    );
    assert_eq!(antes.uvs.len(), depois.uvs.len());
    for i in todos(&antes) {
        for k in 0..3 {
            let (a, b) = (uv(&antes, i, k), uv(&depois, i, k));
            assert!(
                (a[0] - b[0]).abs() < TOL && (a[1] - b[1]).abs() < TOL,
                "triângulo {i}, canto {k}: {a:?} antes e {b:?} depois"
            );
        }
    }
}

#[test]
fn frontao_de_base_400_e_altura_600_tem_u_em_y() {
    // as pernas (632,5 mm) empatam no alinhamento: vale o menor lado maior, que é a base de 600 mm, em Y
    let m = triangulo_pintado(p(0.0, 0.0, 0.0), p(0.4, 0.0, 0.0), p(0.2, 0.6, 0.0));
    let malha = malha_do_modelo(&m);
    let tudo = todos(&malha);
    let ymin = extremo(&malha, &tudo, 1, false);
    confere_eixo(&malha, &tudo, 0, |q| q.y - ymin);
    escala_real(&malha, &tudo);
}

/// O cilindro de 24 lados, raio 300 mm, puxado 18 mm, com tudo pintado.
fn cilindro_pintado_18() -> ModeloLivre {
    let mut m = circulo_puxado(0.018);
    pintar_tudo(&mut m);
    m
}

#[test]
fn cilindro_movido_mantem_o_veio_da_lateral() {
    let antes = malha_do_modelo(&cilindro_pintado_18());
    let lateral_antes = lateral(&antes);
    let x_antes = extremo(&antes, &todos(&antes), 0, false);
    for (dx, dy) in [(0.1237, -0.0871), (1.7013, 0.3331), (-2.2029, 5.1177)] {
        let mut m = cilindro_pintado_18();
        let alvos = alvos_das_faces(&m);
        transformar(
            &mut m,
            &alvos,
            DMat4::from_translation(p(dx, dy, 0.0)),
            None,
        )
        .expect("o cilindro anda");
        let depois = malha_do_modelo(&m);
        // a peça saiu do lugar pelo deslocamento, e a lateral é a mesma
        assert!(
            (extremo(&depois, &todos(&depois), 0, false) - x_antes - dx * 1000.0).abs() < TOL,
            "ao mover por ({dx}; {dy}) m, o X mínimo anda {dx} m"
        );
        assert_eq!(
            lateral(&depois),
            lateral_antes,
            "mesmos triângulos de lateral"
        );
        for &i in &lateral_antes {
            for k in 0..3 {
                let (a, b) = (uv(&antes, i, k), uv(&depois, i, k));
                assert!(
                    (a[0] - b[0]).abs() < TOL && (a[1] - b[1]).abs() < TOL,
                    "ao mover por ({dx}; {dy}) m, triângulo {i}, canto {k}: {a:?} antes e {b:?} depois"
                );
            }
        }
    }
}

/// Casco convexo de 600 lados: 599 lados num arco de círculo (raio 300 mm) e um lado reto de 500 mm (a corda, em
/// X fixo). Com mais de 512 lados, a amostra de `retangulos` podia perder o lado reto; ele tem de ficar sempre,
/// porque é o lado mais comprido do casco. A corda tem de ficar com v constante (u corre ao longo dela).
#[test]
fn casco_de_600_lados_tem_u_no_lado_reto_de_500() {
    // Segmento maior que meio círculo: a corda fica em x = xc, e o arco passa pelo lado de x negativo. Assim o
    // ponto mais à esquerda do casco é do arco, e a corda não cai na ponta da lista (que a amostra sempre pega).
    let r = 0.3_f64;
    let xc = (r * r - 0.25 * 0.25).sqrt();
    let inicio = 0.25_f64.atan2(xc);
    let fim = std::f64::consts::TAU - inicio;
    let ultimo = 599;
    let pontos: Vec<DVec3> = (0..=ultimo)
        .map(|i| {
            let a = inicio + (fim - inicio) * i as f64 / ultimo as f64;
            p(r * a.cos(), r * a.sin(), 0.0)
        })
        .collect();
    assert_eq!(pontos.len(), 600);
    // Nos dois sentidos de traçado: o sentido muda a ordem do casco, e com ela a amostra de `retangulos`.
    for invertido in [false, true] {
        let mut ordem: Vec<DVec3> = pontos.clone();
        if invertido {
            ordem.reverse();
        }
        let mut m = ModeloLivre::novo();
        for k in 0..ordem.len() {
            let proximo = ordem[(k + 1) % ordem.len()];
            desenho::desenhar_linha(&mut m, None, ordem[k], proximo, None).expect("a linha entra");
        }
        let face = face_virada_para(&m, DVec3::Z);
        pintar_ids(&mut m, &[face]);
        conferir_corda_de_600(&m, xc, invertido);
    }
}

fn conferir_corda_de_600(m: &ModeloLivre, xc: f64, invertido: bool) {
    let malha = malha_do_modelo(m);
    let uv_do_canto = |alvo: DVec3| {
        (0..malha.triangulos.len())
            .flat_map(|i| (0..3).map(move |k| (i, k)))
            .find(|&(i, k)| (ponto_mm(&malha, i, k) - alvo * 1000.0).length() < 1e-3)
            .map(|(i, k)| uv(&malha, i, k))
            .expect("o canto está na malha")
    };
    let [ua, va] = uv_do_canto(p(xc, -0.25, 0.0));
    let [ub, vb] = uv_do_canto(p(xc, 0.25, 0.0));
    let angulo_max = 0.01_f64.to_radians().tan();
    assert!(
        (vb - va).abs() < 500.0 * angulo_max,
        "a corda não está alinhada com u (invertido {invertido}): v {va} e {vb}"
    );
    assert!(
        ((ub - ua).abs() - 500.0).abs() < TOL,
        "u ao longo da corda (invertido {invertido}): {ua} e {ub}"
    );
}
