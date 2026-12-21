//! Testes das correções do PR 1A (revisão): B1 (sólido e a Borracha), B2 (contador de ids), I1 a I7 (degeneração,
//! espessura, componentes, prazo, reparo na abertura, Puxar além da face oposta) e os de integridade (Menor 3).
//!
//! Os volumes esperados saem de conta feita à mão e estão no comentário de cada teste.

use glam::{DMat4, DVec3};
use modelo_livre::{
    ErroAbertura, ErroLivre, LARGURA_MINIMA_M, LIMITE_COORDENADA_M, ModeloLivre, Reparo, verificar,
};
use sketchcraft::clock::Instant;
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::{Definition, Edge, Face, Group, Id, Instance, Model, Vertex};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant as Relogio};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn rect(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + h, z),
        p(x, y + h, z),
    ]
}

/// Caixa (metros) como poliedro fechado do núcleo.
fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None)
}

fn serializado(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("o modelo se serializa")
}

fn volume(m: &ModeloLivre, gid: Id) -> Option<f64> {
    let mut c = m.modelo().clone();
    csg::solid_info(&mut c, gid)
}

/// Caixa 0,60 x 0,40 x 0,72 m como grupo, no modelo livre (volume 0,1728 m³).
fn com_caixa() -> (ModeloLivre, Id) {
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.60, 0.40, 0.72), "carcaça")
        })
        .expect("a caixa entra");
    (m, g)
}

/// Ponto de vértice pela posição (tolerância de 1 µm).
fn ponto_de(m: &Model, q: DVec3) -> Option<Id> {
    m.vertices
        .iter()
        .find(|(_, v)| v.p.distance(q) < 1e-9)
        .map(|(id, _)| *id)
}

/// Aresta entre duas posições.
fn aresta_entre(m: &Model, a: DVec3, b: DVec3) -> Option<Id> {
    let (va, vb) = (ponto_de(m, a)?, ponto_de(m, b)?);
    m.edges
        .iter()
        .find(|(_, e)| (e.a == va && e.b == vb) || (e.a == vb && e.b == va))
        .map(|(id, _)| *id)
}

/// Face de um grupo cujos cantos estão todos na altura `z` (a de cima, com o normal para cima).
fn face_na_altura(m: &Model, gid: Id, z: f64) -> Option<Id> {
    m.faces
        .iter()
        .filter(|(_, f)| f.group == Some(gid))
        .find(|(_, f)| f.outer.iter().all(|v| (m.vertices[v].p.z - z).abs() < 1e-9))
        .map(|(id, _)| *id)
}

/// Um componente com uma caixa de 0,2 m, colocado no modelo livre. Devolve (modelo, id da colocação).
fn com_componente() -> (ModeloLivre, Id) {
    let mut m = ModeloLivre::novo();
    let colocacao = m
        .operar(None, |m| {
            let g = csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.2, 0.2, 0.2), "peça")?;
            m.make_component(&[g], "peça".to_string())
        })
        .expect("componente");
    (m, colocacao)
}

// ---------------------------------------------------------------------------
// B1: a Borracha e o sólido (operar) e o Puxar, Mover, Girar, Escala (operar_mantendo_solido)
// ---------------------------------------------------------------------------

#[test]
fn borracha_apaga_aresta_de_caixa_agrupada_e_e_aceita() {
    let (mut m, g) = com_caixa();
    let aresta = aresta_entre(m.modelo(), p(0.0, 0.0, 0.72), p(0.6, 0.0, 0.72)).expect("aresta");
    let r = m.operar(None, |m| m.delete(&[aresta]));
    assert!(r.is_ok(), "a Borracha em peça agrupada foi recusada: {r:?}");
    assert!(m.modelo().groups.contains_key(&g), "o grupo sumiu");
}

#[test]
fn borracha_apaga_face_de_caixa_agrupada_e_e_aceita() {
    let (mut m, _) = com_caixa();
    let topo = face_na_altura(
        m.modelo(),
        m.modelo()
            .faces
            .values()
            .next()
            .and_then(|f| f.group)
            .expect("grupo"),
        0.72,
    )
    .expect("tampo");
    let r = m.operar(None, |m| m.delete(&[topo]));
    assert!(
        r.is_ok(),
        "apagar uma face de peça agrupada foi recusado: {r:?}"
    );
}

#[test]
fn abertura_por_offset_e_apagar_face_interna_e_aceita() {
    // tampo 0,60 x 0,40; offset de 0,1 m (face interna de 0,40 x 0,20), e apagar essa face: abre um furo no tampo
    let (mut m, g) = com_caixa();
    let topo = face_na_altura(m.modelo(), g, 0.72).expect("tampo");
    let r = m.operar(None, |m| {
        let interna = m.offset(topo, 0.1)?;
        m.delete(&[interna])
    });
    assert!(r.is_ok(), "fazer abertura no tampo foi recusado: {r:?}");
}

#[test]
fn agrupar_face_do_solido_em_outro_grupo_e_aceito() {
    let (mut m, g) = com_caixa();
    let topo = face_na_altura(m.modelo(), g, 0.72).expect("tampo");
    let r = m.operar(None, |m| m.group(&[topo], "outro".to_string()));
    assert!(r.is_ok(), "agrupar uma face foi recusado: {r:?}");
}

#[test]
fn caixa_sem_grupo_apagar_aresta_e_aceita() {
    // a mesma caixa, solta: desfaz o grupo (ungroup) e apaga uma aresta
    let (mut m, g) = com_caixa();
    m.operar(None, |m| m.ungroup(g)).expect("desagrupar");
    let aresta = aresta_entre(m.modelo(), p(0.0, 0.0, 0.72), p(0.6, 0.0, 0.72)).expect("aresta");
    let r = m.operar(None, |m| m.delete(&[aresta]));
    assert!(r.is_ok(), "a Borracha na caixa solta foi recusada: {r:?}");
}

#[test]
fn puxar_dois_quadrantes_opostos_do_tampo_e_aceito_e_o_espelho_tambem() {
    // Puxar mantém o sólido: dois quadrantes opostos do tampo, puxados, deixam uma aresta com 4 faces (o núcleo
    // aceita; a porta também). Tampo 0,60 x 0,40: as duas linhas em x=0,30 e y=0,20 dividem em quatro faces.
    let (mut m, g) = com_caixa();
    let r = m.operar(None, |m| {
        // dentro do grupo (a edição de um grupo): senão a linha não corta o tampo agrupado
        m.active_group = Some(g);
        m.draw_line(p(0.3, 0.0, 0.72), p(0.3, 0.4, 0.72))?;
        m.draw_line(p(0.0, 0.2, 0.72), p(0.6, 0.2, 0.72))?;
        m.active_group = None;
        Ok(())
    });
    assert!(r.is_ok(), "as linhas do tampo: {r:?}");
    let quadrantes: Vec<Id> = m
        .modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group == Some(g))
        .filter(|(id, _)| {
            let c = m.modelo().center(**id);
            (c.z - 0.72).abs() < 1e-9 && c.x < 0.3 && c.y < 0.2
                || (c.z - 0.72).abs() < 1e-9 && c.x > 0.3 && c.y > 0.2
        })
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(
        quadrantes.len(),
        2,
        "os dois quadrantes opostos: {quadrantes:?}"
    );
    let r = m.operar_mantendo_solido(None, |m| {
        for f in &quadrantes {
            m.pushpull(*f, 0.05)?;
        }
        Ok(())
    });
    assert!(
        r.is_ok(),
        "puxar dois quadrantes opostos foi recusado: {r:?}"
    );
    let r = m.operar_mantendo_solido(None, |m| m.flip(&[g], 0).map(|_| ()));
    assert!(r.is_ok(), "o espelho foi recusado: {r:?}");
}

#[test]
fn apagar_face_em_mantendo_solido_e_recusado_como_solido_aberto() {
    // a mesma operação que a Borracha aceita: quem mantém o sólido não pode abri-lo
    let (mut m, g) = com_caixa();
    let topo = face_na_altura(m.modelo(), g, 0.72).expect("tampo");
    let antes = serializado(&m);
    let r = m.operar_mantendo_solido(None, |m| m.delete(&[topo]));
    assert_eq!(r, Err(ErroLivre::SolidoAberto { grupo: Some(g) }));
    assert_eq!(serializado(&m), antes);
}

#[test]
fn puxar_alem_da_face_oposta_e_recusado_por_sólido_do_avesso() {
    // caixa de 0,72 m; o tampo empurrado 0,9 m para baixo passa do piso: a casca vira do avesso (I7)
    let (mut m, g) = com_caixa();
    let topo = face_na_altura(m.modelo(), g, 0.72).expect("tampo");
    let antes = serializado(&m);
    let r = m.operar_mantendo_solido(None, |m| m.pushpull(topo, -0.9).map(|_| ()));
    assert!(matches!(r, Err(ErroLivre::SolidoAvesso { .. })), "{r:?}");
    assert_eq!(serializado(&m), antes);
    // e o que para antes do piso (0,5 m de 0,72 m) continua aceito; até o piso exato acha as faces laterais sem área
    let ok = m.operar_mantendo_solido(None, |m| m.pushpull(topo, -0.5).map(|_| ()));
    assert!(ok.is_ok(), "puxar 0,5 m foi recusado: {ok:?}");
}

#[test]
fn borracha_com_mantendo_e_sem_mantendo_so_difere_no_sólido() {
    // o núcleo aceita a mesma operação nas duas portas; só `operar_mantendo_solido` recusa (SolidoAberto)
    let (mut m1, g1) = com_caixa();
    let (mut m2, _) = com_caixa();
    let topo1 = face_na_altura(m1.modelo(), g1, 0.72).expect("tampo");
    let r1 = m1.operar(None, |m| m.delete(&[topo1]));
    assert!(r1.is_ok());
    let topo2 = face_na_altura(m2.modelo(), g1, 0.72).expect("tampo");
    let r2 = m2.operar_mantendo_solido(None, |m| m.delete(&[topo2]));
    assert!(matches!(r2, Err(ErroLivre::SolidoAberto { .. })), "{r2:?}");
}

// ---------------------------------------------------------------------------
// B2: contador de ids
// ---------------------------------------------------------------------------

#[test]
fn contador_de_ids_baixo_e_recusado_pela_porta() {
    let (mut m, _) = com_caixa();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        m.next_id = 0;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::Inconsistente(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn contador_de_ids_baixo_num_componente_e_recusado_pela_verificacao() {
    // o contador do componente (não o da raiz) está baixo: a verificação confere em todos os níveis
    let (m, _) = com_componente();
    let antes = m.modelo().clone();
    let mut depois = antes.clone();
    let did = *depois.definitions.keys().next().expect("definição");
    Arc::make_mut(&mut depois.definitions.get_mut(&did).expect("def").model).next_id = 0;
    assert!(matches!(
        verificar(&antes, &depois),
        Err(ErroLivre::Inconsistente(_))
    ));
}

#[test]
fn contador_baixo_no_arquivo_e_reparado_e_a_peca_nova_nao_sobrescreve() {
    // o caso do revisor: um arquivo com next_id = 0 e uma caixa. Abre com reparo; a caixa nova não toma os ids da antiga
    let (m, g) = com_caixa();
    let mut arquivo = m.modelo().clone();
    arquivo.next_id = 0;
    let (mut livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre com reparo");
    assert!(reparos.contains(&Reparo::Ids), "{reparos:?}");
    let v_antes = volume(&livre, g).expect("volume da caixa antiga");
    assert!(
        (v_antes - 0.1728).abs() < 1e-9,
        "volume da caixa antiga: {v_antes}"
    );
    livre
        .operar(None, |m| {
            csg::to_group(m, &caixa(2.0, 0.0, 0.0, 0.6, 0.4, 0.72), "nova").map(|_| ())
        })
        .expect("a caixa nova entra");
    // 8 pontos da antiga + 8 da nova
    assert_eq!(livre.modelo().vertices.len(), 16);
    assert_eq!(livre.modelo().faces.len(), 12);
    let v_depois = volume(&livre, g).expect("volume da antiga depois");
    assert!(
        (v_depois - 0.1728).abs() < 1e-9,
        "a caixa antiga foi sobrescrita: {v_depois}"
    );
}

// ---------------------------------------------------------------------------
// I1: degeneração e colocação
// ---------------------------------------------------------------------------

#[test]
fn face_solta_achatada_e_recusada() {
    // face solta de 0,5 x 0,5 m com fator y = 0: singular, recusada pelo núcleo (patch 18)
    let mut m = ModeloLivre::novo();
    let face = m
        .operar(None, |m| {
            m.add_polygon(&rect(0.0, 0.0, 0.5, 0.5, 0.0).to_vec())
        })
        .expect("face solta");
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        m.transform(&[face], DMat4::from_scale(p(1.0, 0.0, 1.0)))
            .map(|_| ())
    });
    assert!(matches!(r, Err(ErroLivre::Operacao(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn colocacao_com_eixo_zero_singular_ou_nao_afim_e_recusada() {
    let (mut m, colocacao) = com_componente();
    let antes = serializado(&m);
    let casos = [
        ("escala zero em z", DMat4::from_scale(p(1.0, 1.0, 0.0))),
        ("matriz toda zero", DMat4::from_cols_array(&[0.0; 16])),
        // o determinante aqui é 1e-10 (acima do relativo ao cubo), então só o teste do eixo desprezível recusa
        (
            "eixo z a 1e-10 das outras escalas",
            DMat4::from_scale(p(1.0, 1.0, 1e-10)),
        ),
        (
            "última linha diferente de (0,0,0,1)",
            DMat4::from_cols_array(&[
                1.0, 0.0, 0.0, 0.5, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ]),
        ),
    ];
    for (nome, t) in casos {
        let r = m.operar(None, |m| {
            m.instances
                .get_mut(&colocacao)
                .expect("colocação")
                .transform = t;
            Ok(())
        });
        assert!(
            matches!(r, Err(ErroLivre::ColocacaoInvalida { .. })),
            "{nome}: {r:?}"
        );
        assert_eq!(serializado(&m), antes, "{nome} mexeu no modelo");
    }
    // uma colocação boa (com escala 2 em x) passa
    let ok = m.operar(None, |m| {
        m.instances
            .get_mut(&colocacao)
            .expect("colocação")
            .transform = DMat4::from_scale(p(2.0, 1.0, 1.0));
        Ok(())
    });
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn colocacao_com_numero_nao_finito_e_numero_invalido() {
    let (mut m, colocacao) = com_componente();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        m.instances
            .get_mut(&colocacao)
            .expect("colocação")
            .transform = DMat4::from_translation(p(f64::NAN, 0.0, 0.0));
        Ok(())
    });
    assert_eq!(r, Err(ErroLivre::NumeroInvalido));
    assert_eq!(serializado(&m), antes);
}

#[test]
fn colocacao_que_nao_e_nova_nao_e_reconferida_na_matriz() {
    // uma colocação antiga (já aceita) não é recusada por uma operação que não a mexe
    let (mut m, _) = com_componente();
    let r = m.operar(None, |m| {
        m.vertex(p(0.9, 0.9, 0.9));
        Ok(())
    });
    assert!(r.is_ok(), "{r:?}");
}

// ---------------------------------------------------------------------------
// I2: largura mínima das faces
// ---------------------------------------------------------------------------

#[test]
fn escala_que_deixa_faces_abaixo_de_10_micrometros_e_recusada() {
    // caixa de 0,72 m achatada para 4 µm, 0,4 µm e 0,72 nm: as faces laterais ficam mais estreitas que o mínimo
    let (mut m, g) = com_caixa();
    let antes = serializado(&m);
    for fator_z in [4e-6 / 0.72, 0.4e-6 / 0.72, 0.72e-9 / 0.72] {
        let r = m.operar_mantendo_solido(None, |m| {
            m.transform(&[g], DMat4::from_scale(p(1.0, 1.0, fator_z)))
                .map(|_| ())
        });
        assert!(
            matches!(r, Err(ErroLivre::FaceEstreita { .. })),
            "fator {fator_z}: {r:?}"
        );
        assert_eq!(serializado(&m), antes);
    }
}

#[test]
fn escala_que_deixa_20_micrometros_e_aceita_com_volume_certo() {
    // 20 µm de espessura: acima do mínimo de 10 µm. Volume = 0,60 x 0,40 x 20e-6 = 4,8e-6 m³
    let (mut m, g) = com_caixa();
    m.operar_mantendo_solido(None, |m| {
        m.transform(&[g], DMat4::from_scale(p(1.0, 1.0, 20e-6 / 0.72)))
            .map(|_| ())
    })
    .expect("20 µm passa");
    let v = volume(&m, g).expect("volume");
    assert!((v - 4.8e-6).abs() < 1e-12, "volume {v}, esperado 4,8e-6 m³");
}

#[test]
fn puxar_que_deixa_meio_micrometro_no_tampo_e_recusado() {
    // empurrar o tampo -0,7199995 m deixa 0,5 µm de caixa
    let (mut m, g) = com_caixa();
    let topo = face_na_altura(m.modelo(), g, 0.72).expect("tampo");
    let r = m.operar_mantendo_solido(None, |m| m.pushpull(topo, -0.7199995).map(|_| ()));
    assert!(matches!(r, Err(ErroLivre::FaceEstreita { .. })), "{r:?}");
}

#[test]
fn face_solta_com_fator_1e9_e_recusada() {
    // face solta de 0,5 x 0,5 m com fator 1e-9 em y: área de 2,5e-10 m², com largura de nanômetros
    let mut m = ModeloLivre::novo();
    let face = m
        .operar(None, |m| {
            m.add_polygon(&rect(0.0, 0.0, 0.5, 0.5, 0.0).to_vec())
        })
        .expect("face solta");
    let r = m.operar(None, |m| {
        m.transform(&[face], DMat4::from_scale(p(1.0, 1e-9, 1.0)))
            .map(|_| ())
    });
    assert!(matches!(r, Err(ErroLivre::FaceEstreita { .. })), "{r:?}");
}

#[test]
fn face_estreita_que_ja_estava_no_modelo_nao_trava_a_operacao_que_nao_a_piora() {
    // face de 1 µm que já estava no modelo (antes) e continua igual (depois): a operação não a cria
    let mut antes = Model::default();
    let vs: Vec<Id> = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 1e-6, 0.0),
        p(0.0, 1e-6, 0.0),
    ]
    .iter()
    .enumerate()
    .map(|(k, q)| {
        antes
            .vertices
            .insert(k as Id + 1, Vertex { p: *q, group: None });
        k as Id + 1
    })
    .collect();
    for k in 0..4 {
        let (a, b) = (vs[k], vs[(k + 1) % 4]);
        antes.edges.insert(
            10 + k as Id,
            Edge {
                a,
                b,
                group: None,
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
    }
    antes.faces.insert(
        20,
        Face {
            outer: vs.clone(),
            ..Default::default()
        },
    );
    antes.next_id = 20;
    let mut depois = antes.clone();
    depois.vertices.insert(
        30,
        Vertex {
            p: p(2.0, 2.0, 0.0),
            group: None,
        },
    );
    depois.next_id = 30;
    assert!(
        verificar(&antes, &depois).is_ok(),
        "a face que já era estreita travou a operação"
    );
}

// ---------------------------------------------------------------------------
// I3 e I4: componentes (expansão, cópias, resolução, ciclo e aninhamento)
// ---------------------------------------------------------------------------

/// Um componente que contém duas colocações de `filho` (ou de nada, se `filho` é None).
fn nivel(filho: Option<Id>) -> Model {
    let mut m = Model::default();
    if let Some(d) = filho {
        m.instances.insert(
            1,
            Instance {
                def: d,
                name: "a".into(),
                transform: DMat4::IDENTITY,
                tag: None,
                hidden: false,
                attrs: BTreeMap::new(),
                parent: None,
            },
        );
        m.instances.insert(
            2,
            Instance {
                def: d,
                name: "b".into(),
                transform: DMat4::from_translation(p(0.001, 0.0, 0.0)),
                tag: None,
                hidden: false,
                attrs: BTreeMap::new(),
                parent: None,
            },
        );
    }
    m.next_id = 2;
    m
}

/// Raiz com `niveis` níveis de componentes, cada um com duas colocações do anterior (2^niveis cópias).
/// Um componente que contém uma colocação de `filho` (x1).
fn nivel_um(filho: Id) -> Model {
    let mut m = nivel(None);
    m.instances.insert(
        1,
        Instance {
            def: filho,
            name: "a".into(),
            transform: DMat4::IDENTITY,
            tag: None,
            hidden: false,
            attrs: BTreeMap::new(),
            parent: None,
        },
    );
    m.next_id = 1;
    m
}

/// Raiz com uma cadeia de `niveis` componentes, cada um colocado uma vez dentro do anterior (x1).
fn cadeia(niveis: usize) -> Model {
    let mut raiz = Model::default();
    for k in 1..=niveis as Id {
        let model = if k == 1 { nivel(None) } else { nivel_um(k - 1) };
        raiz.definitions.insert(
            k,
            Definition {
                name: format!("c{k}"),
                model: Arc::new(model),
                ..Default::default()
            },
        );
    }
    raiz.instances.insert(
        500,
        Instance {
            def: niveis as Id,
            name: "t".into(),
            transform: DMat4::IDENTITY,
            tag: None,
            hidden: false,
            attrs: BTreeMap::new(),
            parent: None,
        },
    );
    raiz.next_id = 500;
    raiz
}

fn aninhado(niveis: usize) -> Model {
    let mut raiz = Model::default();
    raiz.definitions.insert(
        1,
        Definition {
            name: "nível 1".into(),
            model: Arc::new(nivel(None)),
            ..Default::default()
        },
    );
    for k in 2..=niveis as Id {
        raiz.definitions.insert(
            k,
            Definition {
                name: format!("nível {k}"),
                model: Arc::new(nivel(Some(k - 1))),
                ..Default::default()
            },
        );
    }
    raiz.instances.insert(
        1000,
        Instance {
            def: niveis as Id,
            name: "topo".into(),
            transform: DMat4::IDENTITY,
            tag: None,
            hidden: false,
            attrs: BTreeMap::new(),
            parent: None,
        },
    );
    raiz.next_id = 1000;
    raiz
}

#[test]
fn componente_muito_expandido_e_recusado_e_depressa() {
    // 22 níveis, duas colocações cada: 2^22 cópias (passa de 2 milhões). O teto corta sem caixa envolvente.
    let grande = aninhado(22);
    let t0 = Relogio::now();
    let r = ModeloLivre::de_model(grande.clone());
    let dt = t0.elapsed();
    assert!(
        matches!(r, Err(ErroAbertura(ErroLivre::ExpansaoGrande { .. }))),
        "{:?}",
        r.err()
    );
    assert!(dt < Duration::from_secs(2), "recusa lenta: {dt:?}");
    // e pela porta: um modelo pequeno que passa a ter a expansão grande é recusado
    let pequeno = aninhado(2);
    let (mut m, _) = ModeloLivre::de_model(pequeno).expect("dois níveis abrem");
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        m.definitions = grande.definitions.clone();
        m.instances = grande.instances.clone();
        m.next_id = grande.next_id;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::ExpansaoGrande { .. })), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn componente_com_65_mil_copias_abaixo_do_teto_passa() {
    // 16 níveis: 2^16 = 65 536 cópias, abaixo de 2 milhões: abre
    let r = ModeloLivre::de_model(aninhado(16));
    assert!(r.is_ok(), "{:?}", r.err());
}

#[test]
fn cadeia_de_40_niveis_passa_e_65_niveis_e_recusada_com_a_mensagem_de_aninhamento() {
    // o núcleo aceita até 64 níveis (MAX_NEST): 40 passam; 65 são recusados com a mensagem de aninhamento
    assert!(ModeloLivre::de_model(cadeia(40)).is_ok());
    match ModeloLivre::de_model(cadeia(65)) {
        Err(ErroAbertura(e @ ErroLivre::AninhamentoDemais { .. })) => {
            assert!(e.to_string().contains("níveis"), "{e}")
        }
        outro => panic!("esperado AninhamentoDemais, veio {outro:?}"),
    }
}

#[test]
fn componente_que_contem_a_si_mesmo_sem_estar_colocado_e_recusado() {
    // A (id 2) contém B (id 3) e B contém A; nenhum está colocado no modelo. O núcleo não vê o ciclo (expansão 0)
    let mut raiz = Model::default();
    raiz.definitions.insert(
        2,
        Definition {
            name: "A".into(),
            model: Arc::new(nivel(Some(3))),
            ..Default::default()
        },
    );
    raiz.definitions.insert(
        3,
        Definition {
            name: "B".into(),
            model: Arc::new(nivel(Some(2))),
            ..Default::default()
        },
    );
    raiz.next_id = 3;
    match ModeloLivre::de_model(raiz) {
        Err(ErroAbertura(ErroLivre::PecaDentroDeSi { nome })) => {
            assert!(nome == "A" || nome == "B", "{nome}")
        }
        outro => panic!("esperado PecaDentroDeSi, veio {outro:?}"),
    }
}

#[test]
fn resolucao_de_componente_segue_a_tabela_da_raiz_como_o_nucleo() {
    // a definição 7 existe na raiz e também dentro da 8 (a do pai). O núcleo desenha a da RAIZ: a porta confere essa.
    let triangulo_em = |x: f64| {
        let mut m = Model::default();
        let vs: Vec<Id> = [p(x, 0.0, 0.0), p(x + 0.1, 0.0, 0.0), p(x + 0.1, 0.1, 0.0)]
            .iter()
            .enumerate()
            .map(|(k, q)| {
                m.vertices
                    .insert(k as Id + 1, Vertex { p: *q, group: None });
                k as Id + 1
            })
            .collect();
        m.next_id = 3;
        m.edge(vs[0], vs[1]);
        m.edge(vs[1], vs[2]);
        m.edge(vs[2], vs[0]);
        m.faces.insert(
            9,
            Face {
                outer: vs,
                ..Default::default()
            },
        );
        m.next_id = 9;
        m
    };
    // caso 1: a da raiz está a 5001 m; a de dentro, perto. O núcleo desenha a longe: tem de ser recusado
    let mut longe_na_raiz = ModeloLivre::novo();
    let r = longe_na_raiz.operar(None, |m| {
        m.definitions.insert(
            7,
            Definition {
                name: "longe".into(),
                model: Arc::new(triangulo_em(5001.0)),
                ..Default::default()
            },
        );
        let mut pai = nivel(Some(7));
        pai.next_id = 7;
        pai.definitions.insert(
            7,
            Definition {
                name: "perto".into(),
                model: Arc::new(triangulo_em(0.0)),
                ..Default::default()
            },
        );
        m.definitions.insert(
            8,
            Definition {
                name: "pai".into(),
                model: Arc::new(pai),
                ..Default::default()
            },
        );
        m.instances.insert(
            9,
            Instance {
                def: 8,
                name: "x".into(),
                transform: DMat4::IDENTITY,
                tag: None,
                hidden: false,
                attrs: BTreeMap::new(),
                parent: None,
            },
        );
        m.next_id = 9;
        Ok(())
    });
    assert!(
        matches!(r, Err(ErroLivre::ForaDoLimite { .. })),
        "a geometria de 5001 m passou: {r:?}"
    );
    // caso 2: a da raiz está perto; a de dentro, longe. O núcleo desenha a perto: tem de passar
    let mut perto_na_raiz = ModeloLivre::novo();
    let r2 = perto_na_raiz.operar(None, |m| {
        m.definitions.insert(
            7,
            Definition {
                name: "perto".into(),
                model: Arc::new(triangulo_em(0.0)),
                ..Default::default()
            },
        );
        let mut pai = nivel(Some(7));
        pai.next_id = 7;
        pai.definitions.insert(
            7,
            Definition {
                name: "longe".into(),
                model: Arc::new(triangulo_em(5001.0)),
                ..Default::default()
            },
        );
        m.definitions.insert(
            8,
            Definition {
                name: "pai".into(),
                model: Arc::new(pai),
                ..Default::default()
            },
        );
        m.instances.insert(
            9,
            Instance {
                def: 8,
                name: "x".into(),
                transform: DMat4::IDENTITY,
                tag: None,
                hidden: false,
                attrs: BTreeMap::new(),
                parent: None,
            },
        );
        m.next_id = 9;
        Ok(())
    });
    assert!(
        r2.is_ok(),
        "a porta recusou o que o núcleo não desenha: {r2:?}"
    );
}

#[test]
fn copias_dinamicas_que_saem_do_limite_sao_recusadas() {
    // uma colocação com copies=1000 e spacing=50 m: desenha até 50 000 m. A porta confere as cópias.
    let (mut m, colocacao) = com_componente();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let inst = m.instances.get_mut(&colocacao).expect("colocação");
        inst.attrs.insert("copies".into(), "1000".into());
        inst.attrs.insert("spacing".into(), "50".into());
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::ForaDoLimite { .. })), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

// ---------------------------------------------------------------------------
// I5 e I6: abertura com reparo, prazo que sobra e coordenadas
// ---------------------------------------------------------------------------

#[test]
fn modelo_son_abre_sem_reparo_e_volta_identico() {
    let (m, _) = com_caixa();
    let antes = serializado(&m);
    let (livre, reparos) = ModeloLivre::de_model(m.modelo().clone()).expect("abre");
    assert!(reparos.is_empty(), "{reparos:?}");
    assert_eq!(serializado(&livre), antes);
}

#[test]
fn prazo_gravado_no_arquivo_e_tirado_e_a_operacao_seguinte_funciona() {
    let (m, g) = com_caixa();
    let mut arquivo = m.modelo().clone();
    arquivo.deadline = Some(Instant::now());
    let (mut livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    assert!(reparos.contains(&Reparo::PrazoSobrando));
    assert!(livre.modelo().deadline.is_none());
    let r = livre.operar(None, |m| {
        m.scale(&[g], DVec3::ZERO, DVec3::splat(2.0)).map(|_| ())
    });
    assert!(
        r.is_ok(),
        "a operação seguinte com prazo sobrando falhou: {r:?}"
    );
}

#[test]
fn prazo_gravado_num_componente_e_tirado_na_abertura() {
    let (m, _) = com_componente();
    let mut arquivo = m.modelo().clone();
    let did = *arquivo.definitions.keys().next().expect("def");
    Arc::make_mut(&mut arquivo.definitions.get_mut(&did).expect("def").model).deadline =
        Some(Instant::now());
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    assert!(reparos.contains(&Reparo::PrazoSobrando));
    assert!(
        livre
            .modelo()
            .definitions
            .values()
            .all(|d| d.model.deadline.is_none())
    );
}

#[test]
fn prazo_enorme_nao_vira_erro_interno() {
    // Duration::MAX não estoura o relógio: a porta limita o prazo a um dia
    let (mut m, g) = com_caixa();
    let r = m.operar(Some(Duration::MAX), |m| {
        m.scale(&[g], DVec3::ZERO, DVec3::splat(2.0)).map(|_| ())
    });
    assert!(r.is_ok(), "prazo de Duration::MAX virou erro: {r:?}");
}

#[test]
fn grupo_em_edicao_que_nao_existe_volta_para_nenhum() {
    let (m, _) = com_caixa();
    let mut arquivo = m.modelo().clone();
    arquivo.active_group = Some(999_999);
    let (mut livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    assert!(
        reparos.contains(&Reparo::GrupoAtivo { id: 999_999 }),
        "{reparos:?}"
    );
    assert_eq!(livre.modelo().active_group, None);
    livre
        .operar(None, |m| {
            m.vertex(p(0.9, 0.9, 0.9));
            Ok(())
        })
        .expect("desenhar depois do reparo");
}

#[test]
fn aresta_que_liga_um_ponto_a_ele_mesmo_e_face_sem_area_saem_na_abertura_e_a_peca_se_move() {
    // um arquivo com aresta a == b e uma face sem área (três pontos alinhados): abre, relata, e o resto funciona
    let (m, g) = com_caixa();
    let mut arquivo = m.modelo().clone();
    let v = *arquivo.vertices.keys().next().expect("ponto");
    arquivo.edges.insert(
        900,
        Edge {
            a: v,
            b: v,
            group: None,
            soft: false,
            curve: None,
            hidden: false,
            seam: false,
        },
    );
    let (q1, q2, q3) = (
        arquivo.next_id + 1,
        arquivo.next_id + 2,
        arquivo.next_id + 3,
    );
    for (id, q) in [
        (q1, p(1500.0, 0.0, 0.0)),
        (q2, p(1500.1, 0.0, 0.0)),
        (q3, p(1500.2, 0.0, 0.0)),
    ] {
        arquivo.vertices.insert(id, Vertex { p: q, group: None });
    }
    arquivo.faces.insert(
        q3 + 1,
        Face {
            outer: vec![q1, q2, q3],
            ..Default::default()
        },
    );
    arquivo.next_id = q3 + 1;
    let (mut livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre com reparo");
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::Aresta { id: 900, .. })),
        "{reparos:?}"
    );
    assert!(
        reparos.iter().any(|r| matches!(r, Reparo::Face { .. })),
        "{reparos:?}"
    );
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::CoordenadaAcima { .. })),
        "{reparos:?}"
    );
    // mover a peça (a coordenada de 1500 m, que já estava, não piora) funciona: a face sem área já saiu
    let r = livre.operar_mantendo_solido(None, |m| m.translate(&[g], p(0.1, 0.0, 0.0)).map(|_| ()));
    assert!(r.is_ok(), "mover a peça depois do reparo falhou: {r:?}");
}

#[test]
fn coordenada_fora_do_limite_na_abertura_e_so_aviso_e_nao_piora_nao_trava() {
    // um ponto a 1500 m: abre com aviso e nada movido. Operações que não levam nada para mais longe passam.
    let (m, g) = com_caixa();
    let mut arquivo = m.modelo().clone();
    let id = arquivo.next_id + 1;
    arquivo.vertices.insert(
        id,
        Vertex {
            p: p(1500.0, 0.0, 0.0),
            group: None,
        },
    );
    arquivo.next_id = id;
    let (mut livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre com aviso");
    assert!(
        reparos.iter().any(
            |r| matches!(r, Reparo::CoordenadaAcima { metros } if *metros > LIMITE_COORDENADA_M)
        ),
        "{reparos:?}"
    );
    // desenhar perto da origem: a coordenada máxima não sobe, passa
    livre
        .operar(None, |m| {
            m.vertex(p(0.1, 0.1, 0.1));
            Ok(())
        })
        .expect("desenhar perto da origem");
    // mexer no ponto de 1500 m para 1400 m: não piora, passa
    let ponto = ponto_de(livre.modelo(), p(1500.0, 0.0, 0.0)).expect("ponto");
    livre
        .operar(None, |m| {
            m.vertices.get_mut(&ponto).expect("ponto").p = p(1400.0, 0.0, 0.0);
            Ok(())
        })
        .expect("levar o ponto de 1500 m para 1400 m não piora");
    // levar para 1600 m: piora, recusa
    let antes = serializado(&livre);
    let r = livre.operar(None, |m| {
        m.vertices.get_mut(&ponto).expect("ponto").p = p(1600.0, 0.0, 0.0);
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::ForaDoLimite { .. })), "{r:?}");
    assert_eq!(serializado(&livre), antes);
    assert!(volume(&livre, g).is_some());
}

// ---------------------------------------------------------------------------
// Menor 3: integridade
// ---------------------------------------------------------------------------

#[test]
fn espora_a_b_a_sai_na_porta_e_a_face_some_sem_recusa() {
    // [a, b, a, c]: a espora (a, b, a) vira a, e sobram dois cantos: a face sai. Nenhuma área muda (era zero), então
    // a operação é aceita (antes era recusada como canto repetido)
    let mut m = ModeloLivre::novo();
    let r = m.operar(None, |m| {
        let a = m.vertex(p(0.0, 0.0, 0.0));
        let b = m.vertex(p(0.5, 0.0, 0.0));
        let c = m.vertex(p(0.5, 0.5, 0.0));
        m.edge(a, b);
        m.edge(a, c);
        m.edge(b, c);
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            Face {
                outer: vec![a, b, a, c],
                ..Default::default()
            },
        );
        Ok(())
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(m.modelo().faces.is_empty());
}

#[test]
fn canto_repetido_fora_de_seguida_e_recusado() {
    // [a, b, c, a, d, e]: o canto a volta longe de si mesmo, sem ser espora nem repetição em seguida. A limpeza não
    // tem o que tirar, e a verificação recusa como canto repetido
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let v: Vec<Id> = [
            p(0.0, 0.0, 0.0),
            p(1.0, 0.0, 0.0),
            p(1.0, 1.0, 0.0),
            p(0.5, 0.5, 0.0),
            p(0.0, 1.0, 0.0),
            p(-0.5, 0.5, 0.0),
        ]
        .iter()
        .map(|x| m.vertex(*x))
        .collect();
        let laco = vec![v[0], v[1], v[2], v[0], v[3], v[4]];
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            Face {
                outer: laco,
                ..Default::default()
            },
        );
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::Inconsistente(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn furo_sem_area_sai_na_porta_e_a_face_fica() {
    // um quadrado com um furo cujos três pontos estão alinhados: o furo não tem área. A limpeza tira o furo (a área
    // do quadrado não muda), e a face fica com os quatro cantos
    let mut m = ModeloLivre::novo();
    let r = m.operar(None, |m| {
        let q: Vec<Id> = [
            p(0.0, 0.0, 0.0),
            p(1.0, 0.0, 0.0),
            p(1.0, 1.0, 0.0),
            p(0.0, 1.0, 0.0),
        ]
        .iter()
        .map(|x| m.vertex(*x))
        .collect();
        let h: Vec<Id> = [p(0.2, 0.2, 0.0), p(0.4, 0.2, 0.0), p(0.6, 0.2, 0.0)]
            .iter()
            .map(|x| m.vertex(*x))
            .collect();
        for (a, b) in [
            (q[0], q[1]),
            (q[1], q[2]),
            (q[2], q[3]),
            (q[3], q[0]),
            (h[0], h[1]),
            (h[1], h[2]),
            (h[2], h[0]),
        ] {
            m.edge(a, b);
        }
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            Face {
                outer: q,
                holes: vec![h],
                ..Default::default()
            },
        );
        Ok(())
    });
    assert!(r.is_ok(), "{r:?}");
    let f = m.modelo().faces.values().next().expect("a face fica");
    assert_eq!(f.outer.len(), 4);
    assert!(f.holes.is_empty(), "o furo sem área saiu");
}

#[test]
fn id_usado_por_ponto_e_grupo_e_recusado() {
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let v = m.vertex(p(0.1, 0.1, 0.1));
        m.groups.insert(
            v,
            Group {
                name: "x".into(),
                ..Default::default()
            },
        );
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::Inconsistente(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn ponto_com_grupo_que_nao_existe_e_recusado_e_na_abertura_fica_solto() {
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let id = m.next_id + 1;
        m.vertices.insert(
            id,
            Vertex {
                p: p(0.1, 0.1, 0.1),
                group: Some(777),
            },
        );
        m.next_id = id;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::Inconsistente(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
    let mut arquivo = Model::default();
    arquivo.vertices.insert(
        1,
        Vertex {
            p: p(0.1, 0.1, 0.1),
            group: Some(777),
        },
    );
    arquivo.next_id = 1;
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::Ligacao { id: 1, .. })),
        "{reparos:?}"
    );
    assert_eq!(livre.modelo().vertices[&1].group, None);
}

#[test]
fn reparo_tem_frase_em_portugues() {
    let r = Reparo::Ids;
    assert!(r.to_string().contains("contador de ids"));
    let r = Reparo::CoordenadaAcima { metros: 1500.0 };
    assert!(r.to_string().contains("nada foi movido"));
    assert!(
        (LARGURA_MINIMA_M - 1e-5).abs() < 1e-15,
        "10 µm: {LARGURA_MINIMA_M}"
    );
    let e = ErroLivre::FaceEstreita {
        face: 3,
        metros: 4e-6,
    };
    assert!(e.to_string().contains("µm"), "{e}");
}

#[test]
fn grupo_com_pai_que_nao_existe_e_recusado_e_na_abertura_fica_solto() {
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let id = m.next_id + 1;
        m.groups.insert(
            id,
            Group {
                name: "órfão".into(),
                parent: Some(777),
                ..Default::default()
            },
        );
        m.next_id = id;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::Inconsistente(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
    let mut arquivo = Model::default();
    arquivo.groups.insert(
        1,
        Group {
            name: "órfão".into(),
            parent: Some(777),
            ..Default::default()
        },
    );
    arquivo.next_id = 1;
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::Ligacao { id: 1, .. })),
        "{reparos:?}"
    );
    assert_eq!(livre.modelo().groups[&1].parent, None);
}

#[test]
fn face_sem_area_dentro_de_componente_e_recusada() {
    // a checagem de área desce nas definições colocadas: um componente colocado com face alinhada é recusado
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let mut dentro = Model::default();
        let vs: Vec<Id> = [p(0.0, 0.0, 0.0), p(0.5, 0.0, 0.0), p(1.0, 0.0, 0.0)]
            .iter()
            .enumerate()
            .map(|(k, q)| {
                dentro
                    .vertices
                    .insert(k as Id + 1, Vertex { p: *q, group: None });
                k as Id + 1
            })
            .collect();
        dentro.next_id = 3;
        dentro.edge(vs[0], vs[1]);
        dentro.edge(vs[1], vs[2]);
        dentro.edge(vs[2], vs[0]);
        dentro.faces.insert(
            9,
            Face {
                outer: vs,
                ..Default::default()
            },
        );
        dentro.next_id = 9;
        m.definitions.insert(
            5,
            Definition {
                name: "linha".into(),
                model: Arc::new(dentro),
                ..Default::default()
            },
        );
        // colocada: a largura é conferida na peça que o usuário vê (uma definição solta não é desenhada)
        m.instances.insert(
            6,
            Instance {
                def: 5,
                name: "x".into(),
                transform: DMat4::IDENTITY,
                tag: None,
                hidden: false,
                attrs: BTreeMap::new(),
                parent: None,
            },
        );
        m.next_id = 6;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::FaceDegenerada { .. })), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn entidades_dentro_de_componente_contam_no_limite() {
    // o limite de entidades conta o que está nas definições: um componente com 200 001 pontos é recusado
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let mut dentro = Model::default();
        for k in 0..(modelo_livre::LIMITE_ENTIDADES + 1) as Id {
            dentro.vertices.insert(
                k + 1,
                Vertex {
                    p: p((k % 1000) as f64 * 1e-3, (k / 1000) as f64 * 1e-3, 0.0),
                    group: None,
                },
            );
        }
        dentro.next_id = (modelo_livre::LIMITE_ENTIDADES + 1) as Id;
        m.definitions.insert(
            7,
            Definition {
                name: "grande".into(),
                model: Arc::new(dentro),
                ..Default::default()
            },
        );
        m.next_id = 7;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::GrandeDemais { .. })), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn cadeia_nao_colocada_de_65_niveis_e_recusada() {
    // sem colocação na raiz, o núcleo não vê a cadeia (expansão 0): a checagem do nosso lado tem de pegar o aninhamento.
    // 66 definições em cadeia são 65 níveis de componentes dentro de componentes (acima de MAX_NEST = 64)
    let mut raiz = Model::default();
    for k in 1..=66 as Id {
        let model = if k == 1 { nivel(None) } else { nivel_um(k - 1) };
        raiz.definitions.insert(
            k,
            Definition {
                name: format!("c{k}"),
                model: Arc::new(model),
                ..Default::default()
            },
        );
    }
    raiz.next_id = 66;
    assert!(matches!(
        ModeloLivre::de_model(raiz),
        Err(ErroAbertura(ErroLivre::AninhamentoDemais { .. }))
    ));
}

/// Uma faixa de 0,6 m de comprimento e `esp` de espessura, a partir de `y0`, com os quatro pontos, as quatro arestas e a face.
fn faixa(m: &mut Model, y0: f64, esp: f64, id0: Id) {
    let cantos = [
        p(0.0, y0, 0.0),
        p(0.6, y0, 0.0),
        p(0.6, y0 + esp, 0.0),
        p(0.0, y0 + esp, 0.0),
    ];
    let vs: Vec<Id> = cantos
        .iter()
        .enumerate()
        .map(|(k, q)| {
            m.vertices
                .insert(id0 + k as Id, Vertex { p: *q, group: None });
            id0 + k as Id
        })
        .collect();
    for k in 0..4 {
        m.edges.insert(
            id0 + 4 + k as Id,
            Edge {
                a: vs[k],
                b: vs[(k + 1) % 4],
                group: None,
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
    }
    m.faces.insert(
        id0 + 8,
        Face {
            outer: vs,
            ..Default::default()
        },
    );
    m.next_id = m.next_id.max(id0 + 8);
}

#[test]
fn face_estreita_que_piora_e_recusada_mesmo_com_outra_ja_estreita() {
    // antes: uma faixa de 5 µm (já estreita). depois: outra de 7 µm. Nenhuma é mais estreita que a menor de antes,
    // mas a contagem de faixas ruins sobe: a operação cria uma face abaixo do mínimo e tem de ser recusada
    let mut antes = Model::default();
    faixa(&mut antes, 0.0, 5e-6, 1);
    assert!(
        verificar(&antes, &antes).is_ok(),
        "a faixa que já era estreita não trava quem não a mexe"
    );
    let mut depois = antes.clone();
    faixa(&mut depois, 0.1, 7e-6, 20);
    assert!(
        matches!(
            verificar(&antes, &depois),
            Err(ErroLivre::FaceEstreita { .. })
        ),
        "uma segunda faixa estreita passou"
    );
    // e a mesma faixa, afinada de 5 para 4 µm, também é recusada (ficou mais estreita)
    let mut afinada = Model::default();
    faixa(&mut afinada, 0.0, 4e-6, 1);
    assert!(
        matches!(
            verificar(&antes, &afinada),
            Err(ErroLivre::FaceEstreita { .. })
        ),
        "a faixa afinada passou"
    );
}
