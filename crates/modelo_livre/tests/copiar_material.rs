//! Copiar leva o material e vira a face copiada (contrato 2E, PR 1): uma face plana copiada mantém a cor dela, e a cópia
//! da base de uma caixa sai virada para o mesmo lado da base. Metros; tolerância 1e-9. Cada teste diz de qual prova (T1 a
//! T19, sem T11) do contrato é.

use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;
use std::time::Duration;

use glam::{DMat4, DVec3};
use modelo::{Id as IdDoProjeto, Material as MaterialDoProjeto, nome_do_material_do_projeto};
use modelo_livre::ModeloLivre;
use modelo_livre::agrupar::agrupar;
use modelo_livre::alvos::AlvoRef;
use modelo_livre::desenho;
use modelo_livre::geometria::{de_geometria, para_geometria};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::copiar;
use sketchcraft::fix::FixScope;
use sketchcraft::model::Id;

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn t(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(p(x, y, z))
}

/// Retângulo (metros) no plano z = `z`, anti-horário visto de cima.
fn rect(x: f64, y: f64, w: f64, d: f64, z: f64) -> [DVec3; 4] {
    [
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + d, z),
        p(x, y + d, z),
    ]
}

/// A face cujo centro está mais perto de `c`.
fn face_em(m: &ModeloLivre, c: DVec3) -> Id {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .min_by(|a, b| {
            md.center(*a)
                .distance(c)
                .total_cmp(&md.center(*b).distance(c))
        })
        .expect("uma face")
}

/// Caixa solta (grupo `None`) de `w` x `d` x `h` metros a partir de `o`: o piso desenhado e puxado para cima.
fn caixa_solta(m: &mut ModeloLivre, o: DVec3, w: f64, d: f64, h: f64) {
    let piso = desenho::desenhar_retangulo(m, None, rect(o.x, o.y, w, d, o.z), None)
        .expect("o piso da caixa")
        .faces[0];
    let s = m.modelo().normal(piso).z.signum();
    puxar(m, piso, h * s, None).expect("a caixa sobe");
}

/// Pinta as faces `ids` com a cor (0 a 1), como a tela faz.
fn pinta(m: &mut ModeloLivre, ids: &[Id], cor: [f32; 3]) {
    m.operar(None, |x| {
        x.paint(ids, cor)?;
        Ok(())
    })
    .expect("a pintura entra");
}

/// O material de uma face.
fn material_de(m: &ModeloLivre, f: Id) -> Option<String> {
    m.modelo().faces[&f].material.clone()
}

/// A normal unitária de uma face.
fn normal(m: &ModeloLivre, f: Id) -> DVec3 {
    m.modelo().normal(f).normalize()
}

/// Dois vetores iguais dentro de 1e-9.
fn perto(a: DVec3, b: DVec3) -> bool {
    (a - b).length() <= 1e-9
}

fn vermelho() -> Option<String> {
    Some("#ff0000".to_string())
}

fn verde() -> Option<String> {
    Some("#00ff00".to_string())
}

/// Os ids de todas as faces do modelo.
fn ids_das_faces(m: &ModeloLivre) -> BTreeSet<Id> {
    m.modelo().faces.keys().copied().collect()
}

/// Volume (m³) do modelo inteiro, pelos tetraedros das faces trianguladas. Negativo se alguma casca está do avesso.
fn volume(m: &ModeloLivre) -> f64 {
    let md = m.modelo();
    let mut soma = 0.0;
    for f in md.faces.values() {
        let ext = md.pts(&f.outer);
        let furos: Vec<Vec<DVec3>> = f.holes.iter().map(|h| md.pts(h)).collect();
        for tri in sketchcraft::geom::triangulate(&ext, &furos, sketchcraft::geom::newell(&ext)) {
            soma += tri[0].dot(tri[1].cross(tri[2])) / 6.0;
        }
    }
    soma
}

fn solido(m: &ModeloLivre) -> bool {
    m.modelo().solid_check(&FixScope::all()).solid
}

/// A caixa de 0,6 x 0,5 x 0,7 fechada: 6 faces, sólido e volume de 0,21 m³ (positivo: nenhuma casca do avesso).
fn confere_caixa_fechada(m: &ModeloLivre) {
    assert_eq!(m.modelo().faces.len(), 6);
    assert!(solido(m), "a caixa não fechou como sólido");
    assert!((volume(m) - 0.21).abs() <= 1e-9, "volume {}", volume(m));
}

/// As faces que olham para baixo (normal com z abaixo de −0,5): as da base de uma caixa.
fn faces_de_baixo(m: &ModeloLivre) -> Vec<Id> {
    m.modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| normal(m, *f).z < -0.5)
        .collect()
}

/// As faces cujo centro está no plano z = `z` (dentro de 1e-9).
fn faces_no_plano_z(m: &ModeloLivre, z: f64) -> Vec<Id> {
    m.modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| (m.modelo().center(*f).z - z).abs() <= 1e-9)
        .collect()
}

/// T1: um retângulo solto vermelho copiado por (1;0;0): as duas faces saem vermelhas, e a cópia é o único alvo.
#[test]
fn t1_retangulo_vermelho_copiado_sai_vermelho() {
    let mut m = ModeloLivre::novo();
    let f = desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 0.3, 0.2, 0.0), None)
        .expect("o retângulo")
        .faces[0];
    pinta(&mut m, &[f], [1.0, 0.0, 0.0]);
    let c = copiar(&mut m, &[AlvoRef::Face(f)], t(1.0, 0.0, 0.0), None).expect("a cópia");
    assert_eq!(m.modelo().faces.len(), 2);
    assert!(m.modelo().faces.values().all(|x| x.material == vermelho()));
    assert_eq!(c.alvos.len(), 1);
}

/// T2: cada uma das 6 faces de uma caixa, copiada sozinha por (3;2;1): a normal da cópia é a da original.
#[test]
fn t2_cada_face_da_caixa_copiada_sozinha_mantem_a_normal() {
    for k in 0..6 {
        let mut m = ModeloLivre::novo();
        caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
        let f = *m.modelo().faces.keys().nth(k).expect("seis faces");
        let centro = m.modelo().center(f);
        let n = normal(&m, f);
        copiar(&mut m, &[AlvoRef::Face(f)], t(3.0, 2.0, 1.0), None).expect("a cópia");
        let copia = face_em(&m, centro + p(3.0, 2.0, 1.0));
        assert!(
            perto(normal(&m, copia), n),
            "face {k}: a cópia tem normal {:?}, a original {:?}",
            normal(&m, copia),
            n
        );
    }
}

/// T3: base e lateral x = 0,6 copiadas com espelho em X e translação (−3;0;0): base (0;0;−1), lateral (−1;0;0).
#[test]
fn t3_espelho_mantem_o_lado_de_fora() {
    let espelho = t(-3.0, 0.0, 0.0) * DMat4::from_scale(p(-1.0, 1.0, 1.0));
    let casos = [
        (p(0.3, 0.25, 0.0), p(0.0, 0.0, -1.0)),
        (p(0.6, 0.25, 0.35), p(-1.0, 0.0, 0.0)),
    ];
    for (centro, esperada) in casos {
        let mut m = ModeloLivre::novo();
        caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
        let f = face_em(&m, centro);
        copiar(&mut m, &[AlvoRef::Face(f)], espelho, None).expect("a cópia");
        let copia = face_em(&m, espelho.transform_point3(centro));
        assert!(
            perto(normal(&m, copia), esperada),
            "a cópia tem normal {:?}, o esperado é {:?}",
            normal(&m, copia),
            esperada
        );
    }
}

/// T4: base copiada girada 90° em X e transladada (0;5;5): a normal da cópia é a matriz aplicada a (0;0;−1).
#[test]
fn t4_base_girada_e_transladada_segue_a_matriz() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    let base = face_em(&m, p(0.3, 0.25, 0.0));
    let centro = m.modelo().center(base);
    let matriz = t(0.0, 5.0, 5.0) * DMat4::from_rotation_x(FRAC_PI_2);
    copiar(&mut m, &[AlvoRef::Face(base)], matriz, None).expect("a cópia");
    let copia = face_em(&m, matriz.transform_point3(centro));
    let esperada = matriz.transform_vector3(p(0.0, 0.0, -1.0)).normalize();
    assert!(
        perto(normal(&m, copia), esperada),
        "a cópia tem normal {:?}, o esperado é {:?}",
        normal(&m, copia),
        esperada
    );
}

/// T5: caixa com um retângulo de 0,2 x 0,2 no meio do topo; copia só o anel, pintado de vermelho, por (2;0;0). A face da
/// cópia com furo é vermelha. Se nasce face dentro do furo, ela é sem material (o `eprintln` diz quantas nasceram).
#[test]
fn t5_anel_com_furo_copiado_sai_vermelho() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    desenho::desenhar_retangulo(&mut m, None, rect(0.2, 0.15, 0.2, 0.2, 0.7), None)
        .expect("o retângulo no topo");
    let anel = m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| !f.holes.is_empty())
        .map(|(id, _)| *id)
        .expect("o anel com furo");
    pinta(&mut m, &[anel], [1.0, 0.0, 0.0]);
    let antes = ids_das_faces(&m);
    copiar(&mut m, &[AlvoRef::Face(anel)], t(2.0, 0.0, 0.0), None).expect("a cópia");
    let novas: Vec<Id> = ids_das_faces(&m).difference(&antes).copied().collect();
    let com_furo = novas
        .iter()
        .copied()
        .find(|f| !m.modelo().faces[f].holes.is_empty())
        .expect("a cópia com furo");
    assert_eq!(material_de(&m, com_furo), vermelho());
    let dentro_do_furo: Vec<Id> = novas
        .iter()
        .copied()
        .filter(|f| {
            // o anel com furo também tem o centro ali (o centro é o do contorno de fora): fica de fora pelo furo
            let c = m.modelo().center(*f);
            m.modelo().faces[f].holes.is_empty()
                && (2.2..=2.4).contains(&c.x)
                && (0.15..=0.35).contains(&c.y)
        })
        .collect();
    eprintln!("T5: nasceram {} faces dentro do furo", dentro_do_furo.len());
    for f in dentro_do_furo {
        assert_eq!(material_de(&m, f), None, "face dentro do furo com material");
    }
}

/// T6: retângulo partido ao meio por uma linha, metade vermelha e metade verde; as duas copiadas por (2;0;0): uma cópia
/// vermelha e uma verde, no mesmo lado das originais.
#[test]
fn t6_cada_metade_copiada_leva_a_sua_cor() {
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 0.4, 0.2, 0.0), None)
        .expect("o retângulo");
    desenho::desenhar_linha(&mut m, None, p(0.2, 0.0, 0.0), p(0.2, 0.2, 0.0), None)
        .expect("a linha parte ao meio");
    let esq = face_em(&m, p(0.1, 0.1, 0.0));
    let dir = face_em(&m, p(0.3, 0.1, 0.0));
    let (n_esq, n_dir) = (normal(&m, esq), normal(&m, dir));
    pinta(&mut m, &[esq], [1.0, 0.0, 0.0]);
    pinta(&mut m, &[dir], [0.0, 1.0, 0.0]);
    copiar(
        &mut m,
        &[AlvoRef::Face(esq), AlvoRef::Face(dir)],
        t(2.0, 0.0, 0.0),
        None,
    )
    .expect("a cópia");
    let c_esq = face_em(&m, p(2.1, 0.1, 0.0));
    let c_dir = face_em(&m, p(2.3, 0.1, 0.0));
    assert_eq!(material_de(&m, c_esq), vermelho());
    assert_eq!(material_de(&m, c_dir), verde());
    assert!(
        perto(normal(&m, c_esq), n_esq),
        "metade vermelha do lado errado"
    );
    assert!(
        perto(normal(&m, c_dir), n_dir),
        "metade verde do lado errado"
    );
}

/// T7: base vermelha da caixa copiada por (0,3;0;0,7), por cima do topo sem pintura. A parte do topo coberta fica
/// vermelha e com normal para cima; o resto do topo fica sem material e com a mesma normal; a aba para fora da caixa
/// fica vermelha e com normal para baixo.
#[test]
fn t7_base_vermelha_copiada_por_cima_do_topo() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    let base = face_em(&m, p(0.3, 0.25, 0.0));
    pinta(&mut m, &[base], [1.0, 0.0, 0.0]);
    copiar(&mut m, &[AlvoRef::Face(base)], t(0.3, 0.0, 0.7), None).expect("a cópia");
    let coberta = face_em(&m, p(0.45, 0.25, 0.7));
    let resto = face_em(&m, p(0.15, 0.25, 0.7));
    let aba = face_em(&m, p(0.75, 0.25, 0.7));
    assert_eq!(material_de(&m, coberta), vermelho());
    assert!(perto(normal(&m, coberta), p(0.0, 0.0, 1.0)));
    assert_eq!(material_de(&m, resto), None);
    assert!(perto(normal(&m, resto), p(0.0, 0.0, 1.0)));
    assert_eq!(material_de(&m, aba), vermelho());
    assert!(perto(normal(&m, aba), p(0.0, 0.0, -1.0)));
}

/// T8: um retângulo sem material copiado por cima de parte de um vermelho: o vermelho continua na parte coberta.
#[test]
fn t8_copia_sem_material_nao_apaga_o_vermelho() {
    let mut m = ModeloLivre::novo();
    let vermelha = desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 0.4, 0.4, 0.0), None)
        .expect("o vermelho")
        .faces[0];
    pinta(&mut m, &[vermelha], [1.0, 0.0, 0.0]);
    let sem_material =
        desenho::desenhar_retangulo(&mut m, None, rect(1.0, 0.0, 0.2, 0.2, 0.0), None)
            .expect("o retângulo sem material")
            .faces[0];
    copiar(
        &mut m,
        &[AlvoRef::Face(sem_material)],
        t(-0.9, 0.0, 0.0),
        None,
    )
    .expect("a cópia");
    let coberta = face_em(&m, p(0.2, 0.1, 0.0));
    assert_eq!(material_de(&m, coberta), vermelho());
}

/// T9: caixa sem o topo, com a base copiada por (0;0;0,7), fecha a caixa; caixa sem a base, com o topo copiado por
/// (0;0;−0,7), fecha também. Nas duas: 6 faces, sólido e nenhuma casca do avesso.
#[test]
fn t9_copia_da_base_ou_do_topo_fecha_a_caixa() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    let topo = face_em(&m, p(0.3, 0.25, 0.7));
    desenho::apagar(&mut m, &[AlvoRef::Face(topo)], None).expect("apaga o topo");
    let base = face_em(&m, p(0.3, 0.25, 0.0));
    copiar(&mut m, &[AlvoRef::Face(base)], t(0.0, 0.0, 0.7), None).expect("a base sobe");
    confere_caixa_fechada(&m);

    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    let base = face_em(&m, p(0.3, 0.25, 0.0));
    desenho::apagar(&mut m, &[AlvoRef::Face(base)], None).expect("apaga a base");
    let topo = face_em(&m, p(0.3, 0.25, 0.7));
    copiar(&mut m, &[AlvoRef::Face(topo)], t(0.0, 0.0, -0.7), None).expect("o topo desce");
    confere_caixa_fechada(&m);
}

/// T10: um retângulo vermelho copiado exatamente sobre outro igual, sem material, por (1;0;0): o de lá fica vermelho, a
/// cópia muda o modelo, é um alvo só e a contagem de faces não muda.
#[test]
fn t10_copia_sobre_face_igual_pinta_a_de_la() {
    let mut m = ModeloLivre::novo();
    let vermelha = desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 0.3, 0.2, 0.0), None)
        .expect("o vermelho")
        .faces[0];
    pinta(&mut m, &[vermelha], [1.0, 0.0, 0.0]);
    desenho::desenhar_retangulo(&mut m, None, rect(1.0, 0.0, 0.3, 0.2, 0.0), None)
        .expect("o de lá, sem material");
    let faces_antes = m.modelo().faces.len();
    let c = copiar(&mut m, &[AlvoRef::Face(vermelha)], t(1.0, 0.0, 0.0), None).expect("a cópia");
    assert!(c.mudou);
    assert_eq!(c.alvos.len(), 1);
    assert_eq!(m.modelo().faces.len(), faces_antes);
    assert_eq!(material_de(&m, face_em(&m, p(1.15, 0.1, 0.0))), vermelho());
}

/// T12: caixa com um retângulo 0,2 x 0,2 no meio da base e o topo apagado; o anel e o miolo da base copiados juntos por
/// (0;0;0,7). As faces da cópia são o topo: 8 faces no modelo (4 paredes, 2 na base, 2 no topo), sólido e volume de 0,21.
#[test]
fn t12_anel_e_miolo_da_base_copiados_juntos_fecham_a_caixa() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    desenho::desenhar_retangulo(&mut m, None, rect(0.2, 0.15, 0.2, 0.2, 0.0), None)
        .expect("o retângulo na base");
    let topo = face_em(&m, p(0.3, 0.25, 0.7));
    desenho::apagar(&mut m, &[AlvoRef::Face(topo)], None).expect("apaga o topo");
    let base = faces_de_baixo(&m);
    let anel = base
        .iter()
        .copied()
        .find(|f| !m.modelo().faces[f].holes.is_empty())
        .expect("o anel");
    let miolo = base
        .iter()
        .copied()
        .find(|f| m.modelo().faces[f].holes.is_empty())
        .expect("o miolo");
    copiar(
        &mut m,
        &[AlvoRef::Face(anel), AlvoRef::Face(miolo)],
        t(0.0, 0.0, 0.7),
        None,
    )
    .expect("a cópia");
    assert_eq!(m.modelo().faces.len(), 8, "4 paredes, 2 na base, 2 no topo");
    assert!(solido(&m), "a caixa não fechou como sólido");
    assert!((volume(&m) - 0.21).abs() <= 1e-9, "volume {}", volume(&m));
}

/// T13: caixa com o retângulo na base e o topo mantido; só o anel copiado por (2;0;1). Nascem 2 faces (o anel e o
/// miolo da cópia), as duas com normal para baixo. Apagar uma aresta do quadrado de dentro da cópia deixa 1 face nela.
#[test]
fn t13_anel_copiado_sozinho_nasce_com_o_lado_da_base_e_apagar_uma_aresta_deixa_uma_face() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    desenho::desenhar_retangulo(&mut m, None, rect(0.2, 0.15, 0.2, 0.2, 0.0), None)
        .expect("o retângulo na base");
    let anel = faces_de_baixo(&m)
        .into_iter()
        .find(|f| !m.modelo().faces[f].holes.is_empty())
        .expect("o anel");
    copiar(&mut m, &[AlvoRef::Face(anel)], t(2.0, 0.0, 1.0), None).expect("a cópia");
    let nascidas = faces_no_plano_z(&m, 1.0);
    assert_eq!(nascidas.len(), 2, "a cópia tem o anel e o miolo");
    for f in &nascidas {
        assert!(
            perto(normal(&m, *f), p(0.0, 0.0, -1.0)),
            "face da cópia com normal {:?}",
            normal(&m, *f)
        );
    }
    let miolo = nascidas
        .iter()
        .copied()
        .find(|f| m.modelo().faces[f].holes.is_empty())
        .expect("o miolo da cópia");
    let v = m.modelo().faces[&miolo].outer.clone();
    let aresta = m
        .modelo()
        .find_edge(v[0], v[1])
        .expect("a aresta do quadrado de dentro");
    desenho::apagar(&mut m, &[AlvoRef::Aresta(aresta)], None).expect("apaga a aresta");
    assert_eq!(
        faces_no_plano_z(&m, 1.0).len(),
        1,
        "a cópia fica com 1 face"
    );
}

/// T14: anel e miolo da base (como na T13) copiados para o meio de um painel 1 x 1 em z = 1, por (0,2;0,25;1). As 3 faces
/// do painel (ele com furo, o anel e o miolo copiados) têm normal para cima.
#[test]
fn t14_anel_e_miolo_copiados_para_dentro_de_painel_seguem_a_normal_do_painel() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    desenho::desenhar_retangulo(&mut m, None, rect(0.2, 0.15, 0.2, 0.2, 0.0), None)
        .expect("o retângulo na base");
    desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 1.0, 1.0, 1.0), None)
        .expect("o painel");
    let base = faces_de_baixo(&m);
    let anel = base
        .iter()
        .copied()
        .find(|f| !m.modelo().faces[f].holes.is_empty())
        .expect("o anel");
    let miolo = base
        .iter()
        .copied()
        .find(|f| m.modelo().faces[f].holes.is_empty())
        .expect("o miolo");
    copiar(
        &mut m,
        &[AlvoRef::Face(anel), AlvoRef::Face(miolo)],
        t(0.2, 0.25, 1.0),
        None,
    )
    .expect("a cópia");
    let do_painel = faces_no_plano_z(&m, 1.0);
    assert_eq!(do_painel.len(), 3, "o painel, o anel e o miolo copiados");
    for f in do_painel {
        assert!(
            perto(normal(&m, f), p(0.0, 0.0, 1.0)),
            "face do painel com normal {:?}",
            normal(&m, f)
        );
    }
}

/// T15 (só em release): uma folha de 10 x 10 retângulos de 0,1, as 100 faces pintadas de vermelho, copiada por (3;0;0)
/// sobre um modelo com 100 caixas soltas longe. Guarda o prazo do programa de 5 s: a leitura do material não pode levar
/// a cópia além dele. Medido antes, com 1.000 caixas: 3,30 s sem nenhuma leitura de material e 3,40 s com ela (o tempo é
/// do redesenho das 100 faces, que já era assim). No fim, 200 faces vermelhas.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release"
)]
fn t15_folha_de_100_faces_copiada_dentro_do_prazo_de_5_s() {
    let mut m = ModeloLivre::novo();
    for i in 0..100i64 {
        let o = p(100.0 + (i % 35) as f64 * 0.6, (i / 35) as f64 * 0.6, 0.0);
        caixa_solta(&mut m, o, 0.3, 0.3, 0.3);
    }
    desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 1.0, 1.0, 0.0), None)
        .expect("a folha");
    for k in 1..10 {
        let x = k as f64 * 0.1;
        desenho::desenhar_linha(&mut m, None, p(x, 0.0, 0.0), p(x, 1.0, 0.0), None)
            .expect("linha vertical");
        desenho::desenhar_linha(&mut m, None, p(0.0, x, 0.0), p(1.0, x, 0.0), None)
            .expect("linha horizontal");
    }
    let folha: Vec<Id> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| m.modelo().center(*f).x < 2.0)
        .collect();
    assert_eq!(folha.len(), 100, "a folha tem 100 faces");
    pinta(&mut m, &folha, [1.0, 0.0, 0.0]);
    let alvos: Vec<AlvoRef> = folha.iter().map(|f| AlvoRef::Face(*f)).collect();
    let inicio = std::time::Instant::now();
    copiar(
        &mut m,
        &alvos,
        t(3.0, 0.0, 0.0),
        Some(Duration::from_secs(5)),
    )
    .expect("a cópia da folha");
    let gasto = inicio.elapsed();
    eprintln!("T15: copiar a folha levou {:.3} s", gasto.as_secs_f64());
    assert!(gasto.as_secs_f64() < 5.0, "copiar a folha levou {gasto:?}");
    let vermelhas = m
        .modelo()
        .faces
        .values()
        .filter(|f| f.material == vermelho())
        .count();
    assert_eq!(vermelhas, 200);
}

/// Um laço fechado de linhas soltas (grupo `None`): cada canto liga ao seguinte, e o último volta ao primeiro. A face
/// nasce quando o laço fecha.
fn laco(m: &mut ModeloLivre, pts: &[DVec3]) {
    for i in 0..pts.len() {
        desenho::desenhar_linha(m, None, pts[i], pts[(i + 1) % pts.len()], None).expect("lado");
    }
}

/// T16: a base copiada por (0;0;1) sobre uma prateleira que cruza duas divisórias soltas (x = 0,2 e x = 0,4) sai com a
/// normal da base, (0;0;−1). A divisória cruza o plano da cópia, mas não é da mesma direção: não pode votar a face.
#[test]
fn t16_prateleira_que_cruza_divisorias_segue_a_base() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    for x in [0.2, 0.4] {
        laco(
            &mut m,
            &[
                p(x, -0.1, 0.8),
                p(x, 0.6, 0.8),
                p(x, 0.6, 1.5),
                p(x, -0.1, 1.5),
            ],
        );
    }
    let base = faces_de_baixo(&m);
    assert_eq!(base.len(), 1, "a base da caixa");
    copiar(&mut m, &[AlvoRef::Face(base[0])], t(0.0, 0.0, 1.0), None).expect("a cópia da base");
    let prateleira = face_em(&m, p(0.3, 0.25, 1.0));
    assert!(
        perto(normal(&m, prateleira), p(0.0, 0.0, -1.0)),
        "a prateleira saiu com a normal {:?}",
        normal(&m, prateleira)
    );
}

/// T17: a T12 com um canto de cima das paredes em z = 0,7000005 (0,5 µm fora do plano): a caixa continua fechando, com
/// 8 faces, sólido e volume de 0,21 m³ (tolerância de 1e-6, por causa do canto torto).
#[test]
fn t17_t12_com_canto_de_cima_meio_micrometro_fora_do_plano_fecha_a_caixa() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    m.operar(None, |modelo| {
        let canto = modelo
            .vertices
            .iter()
            .find(|(_, v)| v.p.distance(p(0.6, 0.5, 0.7)) < 1e-9)
            .map(|(id, _)| *id)
            .expect("o canto de cima");
        modelo
            .vertices
            .get_mut(&canto)
            .expect("o canto de cima")
            .p
            .z += 5e-7;
        Ok(())
    })
    .expect("o canto sobe 0,5 µm");
    desenho::desenhar_retangulo(&mut m, None, rect(0.2, 0.15, 0.2, 0.2, 0.0), None)
        .expect("o retângulo na base");
    let topo = face_em(&m, p(0.3, 0.25, 0.7));
    desenho::apagar(&mut m, &[AlvoRef::Face(topo)], None).expect("apaga o topo");
    let base = faces_de_baixo(&m);
    let anel = base
        .iter()
        .copied()
        .find(|f| !m.modelo().faces[f].holes.is_empty())
        .expect("o anel");
    let miolo = base
        .iter()
        .copied()
        .find(|f| m.modelo().faces[f].holes.is_empty())
        .expect("o miolo");
    copiar(
        &mut m,
        &[AlvoRef::Face(anel), AlvoRef::Face(miolo)],
        t(0.0, 0.0, 0.7),
        None,
    )
    .expect("a cópia");
    assert_eq!(m.modelo().faces.len(), 8, "4 paredes, 2 na base, 2 no topo");
    assert!(solido(&m), "a caixa não fechou como sólido");
    assert!((volume(&m) - 0.21).abs() <= 1e-6, "volume {}", volume(&m));
}

/// T18: um pedaço de face do usuário não vira. Piso de 1 x 1 em z = 0 com três paredes de 0,5 em volta, e um retângulo
/// de 0,3 x 1 copiado por cima do piso (x de 0,7 a 1,0): o piso parte em dois pedaços (0,7 e 0,3), e os dois seguem a
/// normal do piso, (0;0;1).
#[test]
fn t18_pedaco_de_face_do_usuario_nao_vira() {
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 1.0, 1.0, 0.0), None).expect("o piso");
    laco(
        &mut m,
        &[
            p(0.0, 0.0, 0.0),
            p(1.0, 0.0, 0.0),
            p(1.0, 0.0, 0.5),
            p(0.0, 0.0, 0.5),
        ],
    );
    laco(
        &mut m,
        &[
            p(1.0, 0.0, 0.0),
            p(1.0, 1.0, 0.0),
            p(1.0, 1.0, 0.5),
            p(1.0, 0.0, 0.5),
        ],
    );
    laco(
        &mut m,
        &[
            p(1.0, 1.0, 0.0),
            p(0.0, 1.0, 0.0),
            p(0.0, 1.0, 0.5),
            p(1.0, 1.0, 0.5),
        ],
    );
    let retangulo = desenho::desenhar_retangulo(&mut m, None, rect(3.0, 0.0, 0.3, 1.0, 0.0), None)
        .expect("o retângulo solto")
        .faces[0];
    copiar(&mut m, &[AlvoRef::Face(retangulo)], t(-2.3, 0.0, 0.0), None)
        .expect("a cópia sobre o piso");
    let pisos: Vec<Id> = faces_no_plano_z(&m, 0.0)
        .into_iter()
        .filter(|f| m.modelo().center(*f).x < 1.0)
        .collect();
    assert_eq!(pisos.len(), 2, "o piso parte em 0,7 e 0,3");
    for f in pisos {
        assert!(
            perto(normal(&m, f), p(0.0, 0.0, 1.0)),
            "um pedaço do piso saiu com a normal {:?}",
            normal(&m, f)
        );
    }
}

/// T19: empate de votos segue a origem. Duas laterais iguais (normal (1;0;0)) em x = 0 e x = 0,6, cada uma com a aresta de
/// cima igual a uma aresta da base copiada: uma vizinha concorda e a outra discorda. A base da caixa de (3;0;0), copiada
/// por (−3;0;0,7), sai com a normal da origem, (0;0;−1).
#[test]
fn t19_empate_com_votos_segue_a_origem() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(3.0, 0.0, 0.0), 0.6, 0.5, 0.7);
    for x in [0.0, 0.6] {
        laco(
            &mut m,
            &[
                p(x, 0.0, 0.0),
                p(x, 0.5, 0.0),
                p(x, 0.5, 0.7),
                p(x, 0.0, 0.7),
            ],
        );
    }
    let base = faces_de_baixo(&m);
    assert_eq!(base.len(), 1, "a base da caixa");
    copiar(&mut m, &[AlvoRef::Face(base[0])], t(-3.0, 0.0, 0.7), None).expect("a cópia da base");
    let nova = face_em(&m, p(0.3, 0.25, 0.7));
    assert!(
        perto(normal(&m, nova), p(0.0, 0.0, -1.0)),
        "a base copiada saiu com a normal {:?}",
        normal(&m, nova)
    );
}

/// Correção do PR 7: copiar duas peças pintadas, A de X e B de Y (só B usa Y), por (0,5;0;0). A cópia de A cai sobre B
/// e a de B sobre o topo de uma caixa em grupo. A cópia é aceita, a cópia de B leva Y, a entrada Y segue com a cor de
/// antes e a geometria abre sem reparo.
#[test]
fn copia_de_pecas_pintadas_com_materiais_diferentes_e_aceita() {
    let mut m = ModeloLivre::novo();
    let fa = desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 0.3, 0.3, 0.0), None)
        .expect("o retângulo A")
        .faces[0];
    let fb = desenho::desenhar_retangulo(&mut m, None, rect(0.5, 0.0, 0.3, 0.3, 0.0), None)
        .expect("o retângulo B")
        .faces[0];
    let x: IdDoProjeto<MaterialDoProjeto> = IdDoProjeto::novo();
    let y: IdDoProjeto<MaterialDoProjeto> = IdDoProjeto::novo();
    pintar(
        &mut m,
        &[fa],
        Some(&Tinta::do_projeto(x, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta A de X");
    pintar(
        &mut m,
        &[fb],
        Some(&Tinta::do_projeto(y, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta B de Y");
    let nome_y = nome_do_material_do_projeto(y);
    let cor_y = m.modelo().materials[&nome_y].color;

    // a caixa de 0,6 x 0,5 x 0,3 com o topo em z = 0, dentro de um grupo do usuário
    caixa_solta(&mut m, p(0.9, -0.1, -0.3), 0.6, 0.5, 0.3);
    let topo = face_em(&m, p(1.2, 0.15, 0.0));
    agrupar(&mut m, &[AlvoRef::Face(topo)], None).expect("a caixa vira grupo");

    copiar(
        &mut m,
        &[AlvoRef::Face(fa), AlvoRef::Face(fb)],
        t(0.5, 0.0, 0.0),
        None,
    )
    .expect("a cópia de A e B é aceita");

    let copia_de_b = face_em(&m, p(1.15, 0.15, 0.0));
    assert_eq!(material_de(&m, copia_de_b), Some(nome_y.clone()));
    assert_eq!(m.modelo().materials[&nome_y].color, cor_y);
    let g = para_geometria(&m).expect("a geometria");
    let (_, reparos) = de_geometria(&g).expect("a geometria abre");
    assert!(reparos.is_empty(), "{reparos:?}");
}
