//! Testes da malha do modelo livre (`malha_do_modelo`). Pela porta pública (`ModeloLivre`), com volumes
//! e áreas calculados à mão e escritos nos comentários. Medidas do núcleo em metros; a malha sai em mm.

use glam::{DMat4, DVec3};
use modelo_livre::casos::modelo_acima_do_teto_de_cantos;
use modelo_livre::malha::{MalhaLivre, malha_do_modelo, medidas_do_modelo_mm};
use modelo_livre::seguro::ModeloLivre;
use sketchcraft::csg::{self, Op, Poly};
use sketchcraft::model::{Material, Model};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Retângulo horizontal em z = `z` (metros), anti-horário visto de cima.
fn retangulo(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + h, z),
        p(x, y + h, z),
    ]
}

/// Caixa (metros) como sólidos do núcleo, com material opcional.
fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64, material: Option<&str>) -> Vec<Poly> {
    csg::prism(
        &retangulo(x, y, w, d, z),
        p(0.0, 0.0, h),
        material.map(str::to_string),
    )
}

/// Área de um triângulo em mm² (a malha já está em mm).
fn area_mm2(v: &[[f64; 3]; 3]) -> f64 {
    let a = DVec3::from(v[0]);
    let b = DVec3::from(v[1]);
    let c = DVec3::from(v[2]);
    0.5 * (b - a).cross(c - a).length()
}

/// Volume de uma malha fechada em mm³ (soma com sinal; positivo quando as normais saem).
fn volume_mm3(m: &MalhaLivre) -> f64 {
    m.triangulos
        .iter()
        .map(|t| {
            let a = DVec3::from(m.vertices[t.vertices[0] as usize]);
            let b = DVec3::from(m.vertices[t.vertices[1] as usize]);
            let c = DVec3::from(m.vertices[t.vertices[2] as usize]);
            a.dot(b.cross(c)) / 6.0
        })
        .sum()
}

fn pontos_dos_triangulos(m: &MalhaLivre) -> Vec<[f64; 3]> {
    m.triangulos
        .iter()
        .flat_map(|t| t.vertices.map(|i| m.vertices[i as usize]))
        .collect()
}

fn proximo(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// Põe a caixa no modelo como grupo e devolve o id dele.
fn por_grupo(m: &mut ModeloLivre, polys: &[Poly], nome: &str) -> u32 {
    m.operar(None, |modelo| csg::to_group(modelo, polys, nome))
        .expect("caixa de teste")
}

#[test]
fn modelo_vazio_da_malha_vazia_e_completa() {
    let m = ModeloLivre::novo();
    let malha = malha_do_modelo(&m);
    assert!(malha.vertices.is_empty());
    assert!(malha.triangulos.is_empty());
    assert!(malha.arestas.is_empty());
    assert!(malha.materiais.is_empty());
    assert!(!malha.incompleta);
}

#[test]
fn caixa_de_600_mm_tem_area_e_volume_certos_em_mm() {
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Caixa");
    let malha = malha_do_modelo(&m);
    assert_eq!(malha.vertices.len(), 8, "um vértice por canto");

    // Seis faces de 600 x 600 mm: 6 x 360000 mm² de área, e volume de 600³ = 216.000.000 mm³.
    let area: f64 = malha
        .triangulos
        .iter()
        .map(|t| area_mm2(&t.vertices.map(|i| malha.vertices[i as usize])))
        .sum();
    assert!(proximo(area, 6.0 * 600.0 * 600.0), "área {area} mm²");
    assert!(
        proximo(volume_mm3(&malha), 600.0_f64.powi(3)),
        "volume {}",
        volume_mm3(&malha)
    );

    // Em mm, no sistema local: a caixa vai de 0 a 600 em cada eixo.
    for eixo in 0..3 {
        let (lo, hi) = malha
            .vertices
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| {
                (lo.min(v[eixo]), hi.max(v[eixo]))
            });
        assert!(
            proximo(lo, 0.0) && proximo(hi, 600.0),
            "eixo {eixo}: {lo}..{hi}"
        );
    }
    assert!(!malha.incompleta);
    assert!(malha.materiais.is_empty(), "sem material, nenhuma entrada");
}

#[test]
fn furo_tira_a_area_do_furo_da_face() {
    // Chapa de 1000 x 1000 x 18 mm com furo passante de 200 x 200 mm no meio. A face de cima (z = 18 mm)
    // tem 1000 x 1000 - 200 x 200 = 960.000 mm².
    let chapa = caixa(0.0, 0.0, 0.0, 1.0, 1.0, 0.018, None);
    let furo = csg::prism(
        &retangulo(0.4, 0.4, 0.2, 0.2, -0.001),
        p(0.0, 0.0, 0.02),
        None,
    );
    let com_furo = csg::boolean(chapa, furo, Op::Subtract).expect("furo");
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &com_furo, "Chapa com furo");
    let malha = malha_do_modelo(&m);

    let area_de_cima: f64 = malha
        .triangulos
        .iter()
        .map(|t| t.vertices.map(|i| malha.vertices[i as usize]))
        .filter(|v| v.iter().all(|c| proximo(c[2], 18.0)))
        .map(|v| area_mm2(&v))
        .sum();
    assert!(
        proximo(area_de_cima, 960_000.0),
        "face de cima {area_de_cima} mm², esperado 960000"
    );
    assert!(proximo(
        volume_mm3(&malha),
        1000.0 * 1000.0 * 18.0 - 200.0 * 200.0 * 18.0
    ));
}

#[test]
fn entidade_grupo_e_etiqueta_ocultos_nao_saem() {
    let mut m = ModeloLivre::novo();
    por_grupo(
        &mut m,
        &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None),
        "Visivel",
    );
    let oculto = por_grupo(&mut m, &caixa(2.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Oculto");
    let etiquetado = por_grupo(
        &mut m,
        &caixa(4.0, 0.0, 0.0, 0.6, 0.6, 0.6, None),
        "Etiquetado",
    );
    m.operar(None, |modelo| {
        modelo.set_hidden(&[oculto], true)?;
        modelo.tags.insert("Sumida".to_string(), false);
        modelo.set_tag(&[etiquetado], Some("Sumida".to_string()))?;
        Ok(())
    })
    .expect("ocultar");
    let malha = malha_do_modelo(&m);
    // Só a caixa do primeiro grupo (x de 0 a 600 mm) tem triângulos.
    let maximo_x = pontos_dos_triangulos(&malha)
        .iter()
        .map(|v| v[0])
        .fold(f64::MIN, f64::max);
    assert!(proximo(maximo_x, 600.0), "x máximo {maximo_x}");
    assert!(!malha.triangulos.is_empty());
    assert!(malha.vertices.iter().all(|v| v[0] <= 600.0 + 1e-6));
}

#[test]
fn aresta_soft_e_hidden_nao_saem_e_aresta_solta_sai() {
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Caixa");
    let arestas_do_modelo = |m: &ModeloLivre| m.modelo().edges.len();
    let total = arestas_do_modelo(&m);
    assert!(
        total >= 12,
        "uma caixa tem ao menos 12 arestas, tem {total}"
    );
    let (soft, oculta) = m
        .operar(None, |modelo| {
            let ids: Vec<u32> = modelo.edges.keys().copied().collect();
            let soft = ids[0];
            let oculta = ids[1];
            modelo.soften(&[soft], true)?;
            modelo.edges.get_mut(&oculta).expect("aresta").hidden = true;
            // Aresta solta: sem face nenhuma.
            let a = modelo.vertex(p(2.0, 0.0, 0.0));
            let b = modelo.vertex(p(3.0, 0.0, 0.0));
            modelo.edge(a, b);
            Ok((soft, oculta))
        })
        .expect("arestas");
    assert_ne!(soft, oculta);
    let malha = malha_do_modelo(&m);
    // De `total + 1` arestas (com a solta), saem as que não são soft nem hidden. A solta sai; a soft e a
    // hidden não. Cada uma das duas que ficaram de fora é uma aresta da caixa.
    assert_eq!(malha.arestas.len(), total - 2 + 1);
    // A aresta solta (x de 2000 a 3000 mm) está na malha.
    assert!(malha.vertices.iter().any(|v| proximo(v[0], 3000.0)));
}

#[test]
fn componente_espelhado_mantem_a_normal_para_fora() {
    let mut m = ModeloLivre::novo();
    let gid = por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Caixa");
    // Vira componente e é colocado de novo, espelhado em X e deslocado 1 m: x de 400 a 1000 mm.
    m.operar(None, |modelo| {
        // Devolve o id da instância que ficou no lugar da geometria.
        let inst = modelo.make_component(&[gid], "Peça".to_string())?;
        modelo
            .instances
            .get_mut(&inst)
            .expect("instância")
            .transform =
            DMat4::from_translation(p(1.0, 0.0, 0.0)) * DMat4::from_scale(p(-1.0, 1.0, 1.0));
        Ok(())
    })
    .expect("componente");
    let malha = malha_do_modelo(&m);
    let (minimo, maximo) = malha
        .vertices
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| {
            (lo.min(v[0]), hi.max(v[0]))
        });
    assert!(
        proximo(minimo, 400.0) && proximo(maximo, 1000.0),
        "x de {minimo} a {maximo}"
    );
    // Volume positivo: as normais continuam para fora, mesmo com o espelho.
    assert!(
        proximo(volume_mm3(&malha), 216_000_000.0),
        "volume {}",
        volume_mm3(&malha)
    );
    // Um vértice por canto da caixa, mesmo com o -0.0 que o espelho põe em alguma coordenada.
    assert_eq!(malha.vertices.len(), 8);
}

#[test]
fn ponto_no_meio_de_aresta_nao_gera_triangulo_de_area_zero() {
    // Base de cinco pontos: o do meio de um lado está em linha com os vizinhos.
    let base = vec![
        p(0.0, 0.0, 0.0),
        p(0.3, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.6, 0.0),
        p(0.0, 0.6, 0.0),
    ];
    let polys = csg::prism(&base, p(0.0, 0.0, 0.6), None);
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &polys, "Cinco pontos");
    let malha = malha_do_modelo(&m);
    assert!(!malha.triangulos.is_empty());
    for t in &malha.triangulos {
        let v = t.vertices.map(|i| malha.vertices[i as usize]);
        assert!(area_mm2(&v) > 0.0, "triângulo de área zero: {v:?}");
    }
}

#[test]
fn material_leva_cor_e_acabamento_e_face_sem_material_fica_sem_indice() {
    let mut m = ModeloLivre::novo();
    m.operar(None, |modelo| {
        modelo.materials.insert(
            "Madeira".to_string(),
            Material {
                color: [0.5, 0.3, 0.1],
                roughness: Some(0.4),
                metalness: Some(0.0),
                emission: Some(2.0),
                glass: Some(true),
                opacity: 0.5,
                ..Material::default()
            },
        );
        Ok(())
    })
    .expect("material");
    por_grupo(
        &mut m,
        &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, Some("Madeira")),
        "Com material",
    );
    por_grupo(
        &mut m,
        &caixa(2.0, 0.0, 0.0, 0.6, 0.6, 0.6, None),
        "Sem material",
    );
    let malha = malha_do_modelo(&m);
    assert_eq!(malha.materiais.len(), 1);
    let mat = &malha.materiais[0];
    assert_eq!(mat.nome, "Madeira");
    assert_eq!(mat.cor, [0.5, 0.3, 0.1]);
    assert_eq!(mat.rugosidade, Some(0.4));
    assert_eq!(mat.metalico, Some(0.0));
    assert_eq!(mat.emissao, Some(2.0));
    assert!(mat.vidro);
    assert_eq!(mat.opacidade, 0.5);
    assert!(!mat.tem_textura);
    let com: usize = malha
        .triangulos
        .iter()
        .filter(|t| t.material == Some(0))
        .count();
    let sem: usize = malha
        .triangulos
        .iter()
        .filter(|t| t.material.is_none())
        .count();
    assert!(com > 0 && sem > 0, "com {com}, sem {sem}");
}

#[test]
fn material_que_nao_existe_nao_derruba_a_malha() {
    // A porta recusa uma face com material inexistente (`Inconsistente`); na abertura do arquivo o modelo é
    // reparado (a face fica sem material) e a malha sai com a face, sem material.
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Caixa");
    let face = *m.modelo().faces.keys().next().expect("face");
    let recusado = m.operar(None, |modelo| {
        modelo.faces.get_mut(&face).expect("face").material = Some("Nao existe".to_string());
        Ok(())
    });
    assert!(
        recusado.is_err(),
        "a porta não aceita referência a material inexistente"
    );
    let mut modelo = m.modelo().clone();
    modelo.faces.get_mut(&face).expect("face").material = Some("Nao existe".to_string());
    let (aberto, _) = ModeloLivre::de_model(modelo).expect("abre com reparo");
    let malha = malha_do_modelo(&aberto);
    assert!(malha.materiais.is_empty());
    assert_eq!(malha.triangulos.len(), malha_do_modelo(&m).triangulos.len());
    assert!(malha.triangulos.iter().all(|t| t.material.is_none()));
}

#[test]
fn mesma_entrada_da_sempre_a_mesma_malha() {
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "A");
    por_grupo(&mut m, &caixa(1.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "B");
    let primeira = malha_do_modelo(&m);
    let segunda = malha_do_modelo(&m.clone());
    assert_eq!(primeira, segunda);
    assert!(!primeira.vertices.is_empty());
}

#[test]
fn face_degenerada_no_modelo_nao_da_panico() {
    // Três pontos em linha reta formam uma face sem área. O modelo pode recusá-la ou repará-la na abertura;
    // o que importa aqui é que a malha sai sem pânico e sem triângulo de área zero.
    let mut modelo = Model::default();
    let a = modelo.vertex(p(0.0, 0.0, 0.0));
    let b = modelo.vertex(p(1.0, 0.0, 0.0));
    let c = modelo.vertex(p(2.0, 0.0, 0.0));
    modelo.edge(a, b);
    modelo.edge(b, c);
    modelo.edge(c, a);
    let id = modelo.next_id;
    modelo.next_id += 1;
    modelo.faces.insert(
        id,
        sketchcraft::model::Face {
            outer: vec![a, b, c],
            ..Default::default()
        },
    );
    let (livre, _) = ModeloLivre::de_model(modelo).expect("abre o modelo, reparando a face");
    let malha = malha_do_modelo(&livre);
    assert!(
        malha.triangulos.is_empty(),
        "face sem área não vira triângulo"
    );
}

#[test]
fn modelo_acima_do_teto_de_cantos_abre_e_sai_incompleto_e_vazio() {
    // O núcleo passa do teto de cantos (20 milhões) e a expansão (cópias) fica abaixo do teto de arquivo: o modelo
    // abre sem reparo, mas a malha não traz nada e sai marcada como incompleta, para o aviso chegar à pessoa.
    let livre = modelo_acima_do_teto_de_cantos();
    assert!(
        livre.modelo().over_corner_budget(),
        "o caso de teste passa do teto de cantos"
    );
    let malha = malha_do_modelo(&livre);
    assert!(malha.incompleta);
    assert!(malha.triangulos.is_empty() && malha.vertices.is_empty());
}

#[test]
fn negativo_zero_e_zero_viram_o_mesmo_vertice() {
    // Um triângulo num grupo à parte (o núcleo só solda vértices do mesmo grupo) tem a origem com -0.0 em X; o
    // quadrado do grupo padrão tem a mesma origem com 0.0. Os dois vão para a malha como um vértice só. (O
    // núcleo já entrega o ponto de mundo sem o sinal: a soma com +0.0 da transformação o zera. A normalização
    // em `Construtor::vertice` fica como defesa; a porta pública não a aciona, então este teste não a prova.)
    use sketchcraft::model::{Face, Group, Vertex};
    let mut m = Model::default();
    let quadrado = [
        m.vertex(p(0.0, 0.0, 0.0)),
        m.vertex(p(1.0, 0.0, 0.0)),
        m.vertex(p(1.0, 1.0, 0.0)),
        m.vertex(p(0.0, 1.0, 0.0)),
    ];
    for i in 0..4 {
        m.edge(quadrado[i], quadrado[(i + 1) % 4]);
    }
    m.next_id += 1;
    let grupo = m.next_id;
    m.groups.insert(
        grupo,
        Group {
            name: "Triângulo".into(),
            ..Default::default()
        },
    );
    let novo_vertice = |m: &mut Model, x: f64, y: f64, z: f64| {
        m.next_id += 1;
        let id = m.next_id;
        m.vertices.insert(
            id,
            Vertex {
                p: p(x, y, z),
                group: Some(grupo),
            },
        );
        id
    };
    let va = novo_vertice(&mut m, -0.0, 0.0, 0.0);
    let vb = novo_vertice(&mut m, 0.0, 0.5, 0.0);
    let vc = novo_vertice(&mut m, 0.0, 0.0, 0.5);
    m.next_id += 1;
    let f_quadrado = m.next_id;
    m.faces.insert(
        f_quadrado,
        Face {
            outer: quadrado.to_vec(),
            ..Default::default()
        },
    );
    m.next_id += 1;
    let f_triangulo = m.next_id;
    m.faces.insert(
        f_triangulo,
        Face {
            outer: vec![va, vb, vc],
            group: Some(grupo),
            ..Default::default()
        },
    );
    let (livre, _) = ModeloLivre::de_model(m).expect("abre");
    let malha = malha_do_modelo(&livre);
    let na_origem = malha
        .vertices
        .iter()
        .filter(|v| v[0] == 0.0 && v[1] == 0.0 && v[2] == 0.0)
        .count();
    assert_eq!(na_origem, 1, "{:?}", malha.vertices);
    // A malha não guarda dois vértices de mesma posição (o bit do sinal não separa nada).
    let mut bits: Vec<[u64; 3]> = malha
        .vertices
        .iter()
        .map(|v| v.map(|x| (x + 0.0).to_bits()))
        .collect();
    let total = bits.len();
    bits.sort();
    bits.dedup();
    assert_eq!(bits.len(), total);
}

#[test]
fn medidas_da_caixa_saem_do_modelo_e_valem_com_a_malha_incompleta() {
    // Caixa de 600 mm: as medidas são as da caixa.
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Caixa");
    let medidas = medidas_do_modelo_mm(&m).expect("medidas da caixa");
    assert!(
        proximo(medidas[0], 600.0) && proximo(medidas[1], 600.0) && proximo(medidas[2], 600.0),
        "{medidas:?}"
    );
    // Modelo acima do teto de cantos: a malha sai vazia, mas as medidas saem. O anel tem 1000 mm de diâmetro e as
    // colocações vão de 0 a 200 mm em X (uma por 10 mm): a caixa é 1200 × 1000 × 0.
    let livre = modelo_acima_do_teto_de_cantos();
    assert!(malha_do_modelo(&livre).incompleta);
    let medidas = medidas_do_modelo_mm(&livre).expect("medidas com a malha incompleta");
    assert!(
        proximo(medidas[0], 1200.0) && proximo(medidas[1], 1000.0) && medidas[2].abs() < 1e-6,
        "{medidas:?}"
    );
}

#[test]
fn medidas_de_modelo_vazio_sao_none() {
    assert!(medidas_do_modelo_mm(&ModeloLivre::novo()).is_none());
}

// --- Rodada 4, item 1: as arestas soltas vêm do núcleo, não dos triângulos ----------------------------------------

/// A caixa de 600 mm com o retângulo do topo (0,2 a 0,4) e uma linha de (`de`) a (`ate`), em metros no topo. Devolve o
/// modelo e o grupo da caixa.
fn caixa_com_retangulo_e_linha(de: (f64, f64), ate: (f64, f64)) -> (ModeloLivre, u32) {
    use modelo_livre::desenho;
    let mut m = ModeloLivre::novo();
    let g = por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Caixa");
    let topo = |(x, y): (f64, f64)| p(x, y, 0.6);
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            topo((0.2, 0.2)),
            topo((0.4, 0.2)),
            topo((0.4, 0.4)),
            topo((0.2, 0.4)),
        ],
        None,
    )
    .expect("retângulo no topo");
    desenho::desenhar_linha(&mut m, Some(g), topo(de), topo(ate), None).expect("linha");
    (m, g)
}

#[test]
fn soltas_sao_as_arestas_que_nenhuma_face_usa_nos_seis_casos_da_sonda() {
    // Os seis casos de `editor_sonda_rev.rs` (p8): a linha do canto do retângulo ao canto do topo, ao meio de uma
    // borda e a outro canto. A conta do núcleo (arestas sem face) é a verdade; a malha tem de dar a mesma.
    let casos = [
        ((0.2, 0.2), (0.0, 0.0)),
        ((0.4, 0.2), (0.6, 0.0)),
        ((0.4, 0.4), (0.6, 0.6)),
        ((0.2, 0.4), (0.0, 0.6)),
        ((0.2, 0.2), (0.2, 0.0)),
        ((0.2, 0.2), (0.6, 0.0)),
    ];
    for (de, ate) in casos {
        let (m, _) = caixa_com_retangulo_e_linha(de, ate);
        let md = m.modelo();
        let verdade = md
            .edges
            .values()
            .filter(|e| md.faces_using_edge(e.a, e.b).is_empty())
            .count();
        assert_eq!(verdade, 1, "{de:?} -> {ate:?}: uma linha solta no modelo");
        let malha = malha_do_modelo(&m);
        assert_eq!(
            malha.soltas.len(),
            verdade,
            "{de:?} -> {ate:?}: a malha leva a aresta solta"
        );
        // Os dois vértices da aresta solta são os da linha, em mm.
        let [i, j] = malha.soltas[0];
        let mut pontos = [malha.vertices[i as usize], malha.vertices[j as usize]];
        pontos.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        let mut esperados = [
            [de.0 * 1000.0, de.1 * 1000.0, 600.0],
            [ate.0 * 1000.0, ate.1 * 1000.0, 600.0],
        ];
        esperados.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        for (k, (got, want)) in pontos.iter().zip(esperados.iter()).enumerate() {
            for c in 0..3 {
                assert!(
                    (got[c] - want[c]).abs() < 1e-6,
                    "{de:?} -> {ate:?}: vértice {k} eixo {c}: {got:?} != {want:?}"
                );
            }
        }
    }
}

#[test]
fn caixa_sem_linha_solta_nao_tem_soltas() {
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Caixa");
    assert!(malha_do_modelo(&m).soltas.is_empty());
}

#[test]
fn soltas_tem_a_mesma_conta_do_nucleo_com_a_linha_de_borda_a_borda() {
    // Uma linha de borda a borda do topo divide a face: não sobra aresta sem face.
    let (m, _) = caixa_com_retangulo_e_linha((0.0, 0.3), (1.0, 0.6));
    let md = m.modelo();
    let verdade = md
        .edges
        .values()
        .filter(|e| md.faces_using_edge(e.a, e.b).is_empty())
        .count();
    assert_eq!(malha_do_modelo(&m).soltas.len(), verdade);
}

#[test]
fn borda_de_furo_vazado_nao_e_solta_e_a_linha_dentro_de_instancia_e() {
    use modelo_livre::AlvoRef;
    use modelo_livre::desenho;
    // Apagada a face do meio, as quatro arestas do furo só têm a face do topo: não são soltas. A linha é.
    let (mut m, _) = caixa_com_retangulo_e_linha((0.2, 0.2), (0.0, 0.0));
    let meio = *m
        .modelo()
        .faces
        .iter()
        .find(|(id, f)| {
            f.holes.is_empty() && f.outer.len() == 4 && m.modelo().face_area(**id) < 0.05
        })
        .expect("a face do meio")
        .0;
    desenho::apagar(&mut m, &[AlvoRef::Face(meio)], None).expect("apagar a face do meio");
    assert_eq!(malha_do_modelo(&m).soltas.len(), 1);

    // Uma caixa como componente, com uma linha solta dentro da definição, posta três vezes: reta, girada e espelhada.
    // Cada cópia leva a sua linha, e as arestas das faces continuam fora da lista.
    let mut m = ModeloLivre::novo();
    let g = por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6, None), "Caixa");
    m.operar(None, |modelo| {
        let primeira = modelo.make_component(&[g], "Peça".to_string())?;
        let base = modelo.instances[&primeira].clone();
        let definicao = modelo.definitions.get_mut(&base.def).expect("definição");
        let dentro = std::sync::Arc::make_mut(&mut definicao.model);
        let a = dentro.vertex(p(0.2, 0.2, 0.6));
        let b = dentro.vertex(p(0.0, 0.0, 0.6));
        dentro.edge(a, b);
        for (x, espelho) in [(1.7, 1.0), (3.4, -1.0)] {
            let mut copia = base.clone();
            copia.transform = DMat4::from_translation(p(x, 0.3, 0.1))
                * DMat4::from_rotation_z(0.37)
                * DMat4::from_rotation_x(0.21)
                * DMat4::from_scale(p(espelho, 1.0, 1.0));
            modelo.next_id += 1;
            let id = modelo.next_id;
            modelo.instances.insert(id, copia);
        }
        Ok(())
    })
    .expect("três cópias");
    let malha = malha_do_modelo(&m);
    assert_eq!(malha.arestas.len(), 3 * 13);
    assert_eq!(malha.soltas.len(), 3);
}
