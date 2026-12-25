//! Testes dos alvos do modelo livre (`AlvosLivres`), pela porta pública. Áreas e volumes calculados à mão; os
//! pontos são comparados bit a bit com os do núcleo (é o que a captura de ponta depende).

use glam::{DMat4, DVec3};
use modelo_livre::AlvoRef;
use modelo_livre::alvos::{AlvoAresta, AlvoFace, AlvosLivres};
use modelo_livre::seguro::ModeloLivre;
use sketchcraft::csg::{self, Op, Poly};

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

/// Caixa (metros) como sólidos do núcleo.
fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&retangulo(x, y, w, d, z), p(0.0, 0.0, h), None)
}

/// Põe a caixa como grupo e devolve o id dele.
fn por_grupo(m: &mut ModeloLivre, polys: &[Poly], nome: &str) -> u32 {
    m.operar(None, |modelo| csg::to_group(modelo, polys, nome))
        .expect("caixa de teste")
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

fn caixa_600() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6), "Caixa");
    m
}

#[test]
fn caixa_tem_seis_faces_de_036_m2_doze_arestas_e_oito_vertices() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    assert_eq!(a.faces.len(), 6, "faces");
    for f in &a.faces {
        assert!(perto(f.area_m2, 0.36), "área {} m²", f.area_m2);
        assert!(f.grupo.is_some(), "face da caixa está no grupo");
    }
    assert_eq!(a.arestas.len(), 12, "arestas");
    assert!(a.arestas.iter().all(|e| !e.soft));
    assert_eq!(a.vertices.len(), 8, "vértices");
    assert!(a.instancias.is_empty());
    // Pontos em metros (não mm): cada coordenada é 0 ou 0,6.
    for v in &a.vertices {
        for c in v.ponto.to_array() {
            assert!(
                c == 0.0 || perto(c, 0.6),
                "coordenada {c} não é 0 nem 0,6 (metros)"
            );
        }
    }
}

#[test]
fn pontos_sao_os_do_nucleo_bit_a_bit() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    let nucleo = m.modelo();
    for v in &a.vertices {
        let p = nucleo.vertices[&v.id].p;
        for (x, y) in v.ponto.to_array().iter().zip(p.to_array()) {
            assert_eq!(
                x.to_bits(),
                y.to_bits(),
                "vértice {} difere do núcleo",
                v.id
            );
        }
    }
    for e in &a.arestas {
        let pa = nucleo.vertices[&e.vertices[0]].p;
        let pb = nucleo.vertices[&e.vertices[1]].p;
        assert_eq!(
            e.a.to_array().map(f64::to_bits),
            pa.to_array().map(f64::to_bits)
        );
        assert_eq!(
            e.b.to_array().map(f64::to_bits),
            pb.to_array().map(f64::to_bits)
        );
    }
}

#[test]
fn area_dos_triangulos_bate_com_a_area_da_face() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    for f in &a.faces {
        let soma: f64 = f
            .triangulos
            .iter()
            .map(|[a, b, c]| 0.5 * (*b - *a).cross(*c - *a).length())
            .sum();
        assert!(
            perto(soma, f.area_m2),
            "triângulos {soma} m² e face {} m²",
            f.area_m2
        );
        // A normal é unitária e aponta para fora da caixa (o centro da caixa está do lado oposto).
        assert!(perto(f.normal.length(), 1.0));
    }
}

#[test]
fn furo_tira_a_area_do_furo_e_os_triangulos_batem() {
    // Chapa de 1000 x 1000 x 18 mm com furo passante de 200 x 200 mm: a face de cima tem 0,96 m².
    let chapa = caixa(0.0, 0.0, 0.0, 1.0, 1.0, 0.018);
    let furo = csg::prism(
        &retangulo(0.4, 0.4, 0.2, 0.2, -0.001),
        p(0.0, 0.0, 0.02),
        None,
    );
    let com_furo = csg::boolean(chapa, furo, Op::Subtract).expect("furo");
    let mut m = ModeloLivre::novo();
    por_grupo(&mut m, &com_furo, "Chapa com furo");
    let a = AlvosLivres::de_modelo(&m);
    let de_cima: Vec<_> = a
        .faces
        .iter()
        .filter(|f| f.triangulos.iter().flatten().all(|q| perto(q.z, 0.018)))
        .collect();
    assert_eq!(de_cima.len(), 1, "uma face de cima");
    assert!(
        perto(de_cima[0].area_m2, 0.96),
        "área {}",
        de_cima[0].area_m2
    );
    let soma: f64 = de_cima[0]
        .triangulos
        .iter()
        .map(|[a, b, c]| 0.5 * (*b - *a).cross(*c - *a).length())
        .sum();
    assert!(
        perto(soma, 0.96),
        "triângulos da face de cima somam {soma}, esperado 0,96 (o furo sai)"
    );
}

#[test]
fn grupo_oculto_e_aresta_oculta_nao_sao_alvo() {
    let mut m = ModeloLivre::novo();
    let visivel = por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6), "Visível");
    let oculto = por_grupo(&mut m, &caixa(2.0, 0.0, 0.0, 0.6, 0.6, 0.6), "Oculto");
    m.operar(None, |modelo| modelo.set_hidden(&[oculto], true))
        .expect("ocultar");
    let a = AlvosLivres::de_modelo(&m);
    assert_eq!(a.faces.len(), 6, "só as faces do grupo visível");
    assert!(a.faces.iter().all(|f| f.grupo == Some(visivel)));
    assert_eq!(a.vertices.len(), 8, "só os cantos do grupo visível");
    assert!(a.vertices.iter().all(|v| v.ponto.x < 1.0));

    // Aresta oculta sai da lista (as faces continuam, pelo que ainda mostra).
    let mut m2 = caixa_600();
    let aresta = AlvosLivres::de_modelo(&m2).arestas[0].id;
    m2.operar(None, |modelo| {
        modelo.edges.get_mut(&aresta).expect("aresta").hidden = true;
        Ok(())
    })
    .expect("aresta oculta");
    let b = AlvosLivres::de_modelo(&m2);
    assert_eq!(b.arestas.len(), 11, "a aresta oculta não entra");
    assert!(b.aresta(aresta).is_none());
}

#[test]
fn aresta_soft_fica_marcada_e_nao_entra_em_escolheveis() {
    let mut m = caixa_600();
    let aresta = AlvosLivres::de_modelo(&m).arestas[0].id;
    m.operar(None, |modelo| {
        modelo.edges.get_mut(&aresta).expect("aresta").soft = true;
        Ok(())
    })
    .expect("soft");
    let a = AlvosLivres::de_modelo(&m);
    assert_eq!(a.arestas.len(), 12, "a soft continua na lista, com a marca");
    assert!(a.aresta(aresta).is_some_and(|e| e.soft));
    assert_eq!(
        a.arestas_escolheveis().count(),
        11,
        "e fica de fora do que se escolhe"
    );
    // Face com aresta soft: a soft não é ligada à face (não se atrai por ela).
    let face = a
        .faces
        .iter()
        .find(|f| f.contorno.len() == 4)
        .expect("face");
    let ligados = a
        .ligados(&m, AlvoRef::Face(face.id), false)
        .expect("ligados");
    assert!(!ligados.arestas.contains(&aresta));
}

#[test]
fn componente_vira_um_alvo_so_a_instancia() {
    let mut m = ModeloLivre::novo();
    let gid = por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6), "Caixa");
    let inst = m
        .operar(None, |modelo| {
            modelo.make_component(&[gid], "Peça".to_string())
        })
        .expect("componente");
    let a = AlvosLivres::de_modelo(&m);
    assert!(a.faces.is_empty(), "nenhuma face de dentro de instância");
    assert!(
        a.arestas.is_empty(),
        "nenhuma aresta de dentro de instância"
    );
    assert!(
        a.vertices.is_empty(),
        "nenhum vértice de dentro de instância"
    );
    assert_eq!(a.instancias.len(), 1);
    let i = &a.instancias[0];
    assert_eq!(i.id, inst);
    let soma: f64 = i
        .triangulos
        .iter()
        .map(|[a, b, c]| 0.5 * (*b - *a).cross(*c - *a).length())
        .sum();
    assert!(perto(soma, 6.0 * 0.36), "área da instância {soma}");
    assert!(perto(i.caixa.1.x, 0.6) && perto(i.caixa.0.x, 0.0));
    assert!(a.instancia(inst).is_some());
}

#[test]
fn instancia_espelhada_tem_area_certa() {
    let mut m = ModeloLivre::novo();
    let gid = por_grupo(&mut m, &caixa(0.0, 0.0, 0.0, 0.6, 0.6, 0.6), "Caixa");
    m.operar(None, |modelo| {
        let inst = modelo.make_component(&[gid], "Peça".to_string())?;
        modelo
            .instances
            .get_mut(&inst)
            .expect("instância")
            .transform =
            DMat4::from_translation(p(1.0, 0.0, 0.0)) * DMat4::from_scale(p(-1.0, 1.0, 1.0));
        Ok(())
    })
    .expect("espelho");
    let a = AlvosLivres::de_modelo(&m);
    assert_eq!(a.instancias.len(), 1);
    let i = &a.instancias[0];
    // Espelhada em X e deslocada: x de 0,4 a 1,0 m.
    assert!(
        perto(i.caixa.0.x, 0.4) && perto(i.caixa.1.x, 1.0),
        "caixa {:?}",
        i.caixa
    );
    let soma: f64 = i
        .triangulos
        .iter()
        .map(|[a, b, c]| 0.5 * (*b - *a).cross(*c - *a).length())
        .sum();
    assert!(perto(soma, 2.16));
}

#[test]
fn face_de_grupo_e_alvo_direto() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    assert!(a.faces.iter().all(|f| f.grupo.is_some()));
}

#[test]
fn ligados_de_face_sao_as_arestas_dela() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    let f = a.faces[0].id;
    let l = a.ligados(&m, AlvoRef::Face(f), false).expect("face");
    assert_eq!(l.arestas.len(), 4, "a face tem quatro arestas");
    assert!(
        l.faces.is_empty(),
        "com `tudo` falso, uma face não puxa faces"
    );
    // As arestas são de fato da face (cada uma tem um canto no contorno).
    for id in &l.arestas {
        let e = a.aresta(*id).expect("aresta alvo");
        assert!(
            e.vertices
                .iter()
                .all(|v| a.face(f).unwrap().contorno.contains(v))
        );
    }
}

#[test]
fn ligados_de_aresta_sao_as_duas_faces() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    let e = a.arestas[0].id;
    let l = a.ligados(&m, AlvoRef::Aresta(e), false).expect("aresta");
    assert_eq!(l.faces.len(), 2, "uma aresta de caixa é de duas faces");
    assert!(l.arestas.is_empty());
}

#[test]
fn ligados_tudo_da_caixa_inteira() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    let f = a.faces[0].id;
    let l = a.ligados(&m, AlvoRef::Face(f), true).expect("tudo");
    assert_eq!(
        l.faces.len(),
        5,
        "as outras cinco faces (a própria não conta)"
    );
    assert_eq!(l.arestas.len(), 12, "as doze arestas da caixa");
}

#[test]
fn alvo_que_nao_existe_da_none_e_vertice_nao_liga() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    assert!(a.ligados(&m, AlvoRef::Face(999_999), false).is_none());
    assert!(a.ligados(&m, AlvoRef::Aresta(999_999), true).is_none());
    let v = a.vertices[0].id;
    assert_eq!(
        a.ligados(&m, AlvoRef::Vertice(v), true),
        Some(Default::default())
    );
}

#[test]
fn modelo_vazio_nao_da_panico_e_da_listas_vazias() {
    let m = ModeloLivre::novo();
    let a = AlvosLivres::de_modelo(&m);
    assert_eq!(a, AlvosLivres::default());
    assert!(a.ligados(&m, AlvoRef::Face(0), false).is_none());
}

#[test]
fn mesma_entrada_mesma_lista() {
    let m = caixa_600();
    assert_eq!(AlvosLivres::de_modelo(&m), AlvosLivres::de_modelo(&m));
}

#[test]
fn pontos_nao_redondos_voltam_bit_a_bit_do_nucleo() {
    // Coordenadas que não são múltiplos de milímetro: arredondar a 1 mm (ou a 1e-3 m) muda os bits.
    let mut m = ModeloLivre::novo();
    let polys = caixa(
        0.123_456_789_123,
        0.987_654_321_987,
        0.555_555_555_555,
        0.6,
        0.6,
        0.6,
    );
    por_grupo(&mut m, &polys, "Caixa solta");
    let a = AlvosLivres::de_modelo(&m);
    assert_eq!(a.vertices.len(), 8);
    let nucleo = m.modelo();
    let mut conferidos = 0;
    for v in &a.vertices {
        let p = nucleo.vertices[&v.id].p;
        assert_eq!(
            v.ponto.to_array().map(f64::to_bits),
            p.to_array().map(f64::to_bits)
        );
        if v.ponto
            .to_array()
            .iter()
            .any(|c| (c * 1000.0).fract().abs() > 1e-6)
        {
            conferidos += 1;
        }
    }
    assert!(
        conferidos > 0,
        "o teste precisa de pontos com decimais que o arredondamento mudaria"
    );
}

/// Desenha um círculo de `lados` lados (raio 0,05 m, normal para cima) com centro em `centro`, no `grupo`, e puxa 0,1 m.
/// A face nova é a que não existia antes do desenho.
fn cilindro(m: &mut ModeloLivre, grupo: Option<u32>, centro: DVec3, lados: usize) {
    let antes: std::collections::BTreeSet<u32> = AlvosLivres::de_modelo(m)
        .faces
        .iter()
        .map(|f| f.id)
        .collect();
    modelo_livre::desenho::desenhar_circulo(
        m,
        grupo,
        centro,
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 0.0),
        0.05,
        lados,
        None,
    )
    .expect("o círculo entra");
    let nova = AlvosLivres::de_modelo(m)
        .faces
        .iter()
        .map(|f| f.id)
        .find(|id| !antes.contains(id))
        .expect("a face do círculo");
    modelo_livre::puxar::puxar(m, nova, 0.1, None).expect("o puxar cabe");
}

/// Uma faixa (normal horizontal) e uma tampa (normal vertical) de um cilindro sem outros objetos.
fn faixa_e_tampa(a: &AlvosLivres) -> (u32, u32) {
    let faixa = a
        .faces
        .iter()
        .find(|f| f.normal.z.abs() < 1e-9)
        .expect("uma faixa")
        .id;
    let tampa = a
        .faces
        .iter()
        .find(|f| f.normal.z.abs() > 0.99)
        .expect("uma tampa")
        .id;
    (faixa, tampa)
}

#[test]
fn cilindro_de_24_lados_a_faixa_da_24_faces_e_a_tampa_da_1() {
    let mut m = ModeloLivre::novo();
    cilindro(&mut m, None, p(0.0, 0.0, 0.0), 24);
    let a = AlvosLivres::de_modelo(&m);
    assert_eq!(a.faces.len(), 26, "faces do cilindro");
    let (faixa, tampa) = faixa_e_tampa(&a);
    let sf = a.superficie(faixa);
    assert_eq!(sf.len(), 24, "superfície da faixa");
    assert!(sf.contains(&faixa), "a superfície tem a própria face");
    assert_eq!(a.superficie(tampa), vec![tampa], "superfície da tampa");
}

#[test]
fn circulo_de_360_lados_puxado_da_360_faces_na_superficie() {
    let mut m = ModeloLivre::novo();
    cilindro(&mut m, None, p(0.0, 0.0, 0.0), 360);
    let a = AlvosLivres::de_modelo(&m);
    let (faixa, _) = faixa_e_tampa(&a);
    assert_eq!(a.superficie(faixa).len(), 360);
}

#[test]
fn caixa_cada_face_da_so_ela() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    assert_eq!(a.faces.len(), 6);
    for f in &a.faces {
        assert_eq!(a.superficie(f.id), vec![f.id], "face {}", f.id);
    }
}

#[test]
fn caixa_com_canto_do_topo_dobrado_o_topo_da_2_e_as_outras_1() {
    let mut m = caixa_600();
    let v = AlvosLivres::de_modelo(&m)
        .vertices
        .iter()
        .find(|v| (v.ponto - p(0.6, 0.6, 0.6)).length() < 1e-9)
        .expect("o canto do topo")
        .id;
    modelo_livre::transformar::transformar(
        &mut m,
        &[AlvoRef::Vertice(v)],
        DMat4::from_translation(p(0.0, 0.0, 0.1)),
        None,
    )
    .expect("o canto anda");
    let a = AlvosLivres::de_modelo(&m);
    let topo: Vec<u32> = a
        .faces
        .iter()
        .filter(|f| f.normal.z > 0.5)
        .map(|f| f.id)
        .collect();
    assert_eq!(topo.len(), 2, "triângulos do topo");
    assert_eq!(a.superficie(topo[0]), topo, "o topo inteiro");
    for f in a.faces.iter().filter(|f| !topo.contains(&f.id)) {
        assert_eq!(a.superficie(f.id).len(), 1, "face {}", f.id);
    }
}

#[test]
fn dois_cilindros_em_grupos_diferentes_nao_se_misturam() {
    let mut m = ModeloLivre::novo();
    let g1 = por_grupo(&mut m, &caixa(2.0, 0.0, 0.0, 0.1, 0.1, 0.1), "Caixa 1");
    let g2 = por_grupo(&mut m, &caixa(4.0, 0.0, 0.0, 0.1, 0.1, 0.1), "Caixa 2");
    cilindro(&mut m, Some(g1), p(0.0, 0.0, 0.0), 24);
    cilindro(&mut m, Some(g2), p(1.0, 0.0, 0.0), 24);
    let a = AlvosLivres::de_modelo(&m);
    for g in [g1, g2] {
        // As faixas do cilindro são as faces de superfície maior que 1 (a caixa e as tampas dão 1).
        let faixas: Vec<u32> = a
            .faces
            .iter()
            .filter(|f| f.grupo == Some(g) && a.superficie(f.id).len() > 1)
            .map(|f| f.id)
            .collect();
        assert_eq!(faixas.len(), 24, "faixas do grupo {g}");
        for f in faixas {
            for id in a.superficie(f) {
                assert_eq!(
                    a.face(id).and_then(|x| x.grupo),
                    Some(g),
                    "face {id} misturada"
                );
            }
        }
    }
}

#[test]
fn id_que_nao_e_face_da_superficie_vazia() {
    let m = caixa_600();
    let a = AlvosLivres::de_modelo(&m);
    assert!(a.superficie(999_999).is_empty());
}

/// Duas duplas de faces com as mesmas pontas 100 e 101 na aresta que dividem: a do grupo 10 é macia, a do grupo 20
/// não. Sem o grupo na chave, a macia do grupo 10 ligaria as faces 3 e 4 também.
#[test]
fn mesmas_pontas_em_grupos_diferentes_so_ligam_pela_macia_do_proprio_grupo() {
    let face = |id: u32, grupo: u32, contorno: [u32; 4]| AlvoFace {
        id,
        grupo: Some(grupo),
        normal: p(0.0, 0.0, 1.0),
        area_m2: 0.01,
        triangulos: Vec::new(),
        contorno: contorno.to_vec(),
        vertices: contorno.to_vec(),
    };
    let aresta = |id: u32, grupo: u32, soft: bool| AlvoAresta {
        id,
        vertices: [100, 101],
        a: p(0.0, 0.0, 0.0),
        b: p(0.1, 0.0, 0.0),
        soft,
        grupo: Some(grupo),
        curva: None,
    };
    let faces = vec![
        face(1, 10, [100, 101, 102, 103]),
        face(2, 10, [101, 100, 104, 105]),
        face(3, 20, [100, 101, 106, 107]),
        face(4, 20, [101, 100, 108, 109]),
    ];
    let arestas = vec![aresta(1, 10, true), aresta(2, 20, false)];
    let a = AlvosLivres::montar(faces, arestas, Vec::new(), Vec::new());
    assert_eq!(a.superficie(1), vec![1, 2], "a dupla macia do grupo 10");
    assert_eq!(
        a.superficie(2),
        vec![1, 2],
        "a dupla macia, pela outra face"
    );
    assert_eq!(
        a.superficie(3),
        vec![3],
        "a dupla do grupo 20 tem a aresta dura"
    );
    assert_eq!(
        a.superficie(4),
        vec![4],
        "a dupla do grupo 20, pela outra face"
    );
}

/// Uma aresta macia que só está no furo de uma face (fora do contorno) não une as duas faces: a superfície é o que se
/// alcança pelo contorno de fora. A contraprova une duas faces que dividem a aresta macia no contorno.
#[test]
fn aresta_macia_so_no_furo_nao_une_as_faces() {
    let face = |id: u32, contorno: [u32; 4], vertices: Vec<u32>| AlvoFace {
        id,
        grupo: Some(10),
        normal: p(0.0, 0.0, 1.0),
        area_m2: 0.01,
        triangulos: Vec::new(),
        contorno: contorno.to_vec(),
        vertices,
    };
    let macia = |id: u32, vertices: [u32; 2]| AlvoAresta {
        id,
        vertices,
        a: p(0.0, 0.0, 0.0),
        b: p(0.1, 0.0, 0.0),
        soft: true,
        grupo: Some(10),
        curva: None,
    };
    let faces = vec![
        // A face 1 tem a aresta 200-201 só no furo (o contorno é 100-101-102-103).
        face(
            1,
            [100, 101, 102, 103],
            vec![100, 101, 102, 103, 200, 201, 202],
        ),
        // A face 2 tem a mesma aresta no contorno dela.
        face(2, [200, 201, 204, 205], vec![200, 201, 204, 205]),
        // A contraprova: as faces 3 e 4 dividem a aresta 300-301 no contorno.
        face(3, [300, 301, 302, 303], vec![300, 301, 302, 303]),
        face(4, [301, 300, 304, 305], vec![301, 300, 304, 305]),
    ];
    let arestas = vec![macia(1, [200, 201]), macia(2, [300, 301])];
    let a = AlvosLivres::montar(faces, arestas, Vec::new(), Vec::new());
    assert_eq!(a.superficie(1), vec![1], "o furo não liga a face 1");
    assert_eq!(
        a.superficie(2),
        vec![2],
        "pela face 2, o furo também não liga"
    );
    assert_eq!(
        a.superficie(3),
        vec![3, 4],
        "contraprova: a aresta do contorno liga"
    );
}
