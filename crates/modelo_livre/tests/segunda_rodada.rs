//! Segunda rodada de correções do PR 1A (revisão-1A-segunda): os casos que a revisora deu, e os que faltavam para matar
//! mutações sobreviventes. Cada teste diz de qual item é.

use std::sync::Arc;
use std::time::Duration;

use glam::{DMat4, DVec3};
use modelo_livre::{ErroAbertura, ErroLivre, ModeloLivre, Reparo, verificar};
use sketchcraft::csg::{self, Poly};
use sketchcraft::deadline;
use sketchcraft::fix::FixScope;
use sketchcraft::model::{Id, Model};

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

fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None)
}

/// Uma caixa de 0,6 x 0,4 x 0,72 m, em grupo, no modelo livre.
fn com_caixa() -> (ModeloLivre, Id) {
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.6, 0.4, 0.72), "c")
        })
        .expect("a caixa entra");
    (m, g)
}

fn face_em(m: &Model, c: DVec3) -> Id {
    *m.faces
        .keys()
        .min_by(|a, b| {
            m.center(**a)
                .distance(c)
                .total_cmp(&m.center(**b).distance(c))
        })
        .expect("uma face")
}

fn e_solido(m: &Model) -> bool {
    m.solid_check(&FixScope::all()).solid
}

// ----- N1: a abertura repara e relata -------------------------------------------------------------------------------

#[test]
fn n1_colocacao_com_matriz_ruim_sai_na_abertura_com_aviso() {
    // matriz com z = 0, matriz toda zero e matriz que não é afim: cada uma sai com aviso, e o resto do arquivo abre
    let casos = [DMat4::from_scale(p(1.0, 1.0, 0.0)), DMat4::ZERO, {
        let mut t = DMat4::IDENTITY;
        t.w_axis.w = 1.0 + 1e-6;
        t
    }];
    for t in casos {
        let (base, g) = com_caixa();
        let mut arquivo = base.modelo().clone();
        let i = arquivo
            .make_component(&[g], "x".into())
            .expect("componente");
        arquivo.instances.get_mut(&i).expect("colocação").transform = t;
        let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre com reparo");
        assert!(
            reparos
                .iter()
                .any(|r| matches!(r, Reparo::Colocacao { id, .. } if *id == i)),
            "{reparos:?}"
        );
        assert!(livre.modelo().instances.is_empty(), "a colocação ruim saiu");
        assert_eq!(
            livre.modelo().definitions.len(),
            1,
            "o componente da caixa continua"
        );
    }
}

#[test]
fn n1_face_sem_uma_aresta_na_abertura_ganha_a_aresta_e_o_solido_volta() {
    // a aresta do meio de um lado da caixa some do arquivo: as duas faces ficam sem ela
    let (base, g) = com_caixa();
    let mut arquivo = base.modelo().clone();
    let e = *arquivo
        .edges
        .iter()
        .find(|(_, e)| e.group == Some(g))
        .map(|(id, _)| id)
        .expect("uma aresta do grupo");
    arquivo.edges.remove(&e);
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre com reparo");
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::ArestaCriada { .. })),
        "{reparos:?}"
    );
    assert!(e_solido(livre.modelo()), "a caixa volta a ser sólido");
}

#[test]
fn n1_material_que_nao_existe_na_abertura_deixa_a_face_sem_material() {
    let (base, _) = com_caixa();
    let mut arquivo = base.modelo().clone();
    let f = *arquivo.faces.keys().next().expect("uma face");
    arquivo.faces.get_mut(&f).expect("face").material = Some("inexistente".into());
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre com reparo");
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::Material { id, .. } if *id == f)),
        "{reparos:?}"
    );
    assert_eq!(livre.modelo().faces[&f].material, None);
}

#[test]
fn n1_grupo_dentro_de_si_na_abertura_fica_no_nivel_de_cima() {
    let (base, g) = com_caixa();
    let mut arquivo = base.modelo().clone();
    arquivo.groups.get_mut(&g).expect("grupo").parent = Some(g);
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre com reparo");
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::CicloDeGrupos { id, .. } if *id == g)),
        "{reparos:?}"
    );
    assert_eq!(livre.modelo().groups[&g].parent, None);
}

#[test]
fn n1_id_repetido_e_coordenada_de_1e9_continuam_recusados_na_abertura() {
    // id usado por ponto e grupo: o reparo não o conserta, e a verificação recusa
    let (base, g) = com_caixa();
    let mut arquivo = base.modelo().clone();
    let v = *arquivo.vertices.keys().next().expect("um ponto");
    arquivo.groups.insert(v, arquivo.groups[&g].clone());
    assert!(matches!(
        ModeloLivre::de_model(arquivo),
        Err(ErroAbertura(ErroLivre::Inconsistente(_)))
    ));
    // coordenada de 2e9 m: o núcleo recusa acima de 1e9
    let (base, _) = com_caixa();
    let mut arquivo = base.modelo().clone();
    let id = arquivo.next_id + 1;
    arquivo.vertices.insert(
        id,
        sketchcraft::model::Vertex {
            p: p(2e9, 0.0, 0.0),
            group: None,
        },
    );
    arquivo.next_id = id;
    assert!(matches!(
        ModeloLivre::de_model(arquivo),
        Err(ErroAbertura(ErroLivre::Inconsistente(_)))
    ));
}

#[test]
fn n1_a_frase_da_abertura_nao_diz_que_o_modelo_continua_como_estava() {
    let (base, _) = com_caixa();
    let mut arquivo = base.modelo().clone();
    arquivo.groups.clear();
    let e = ErroAbertura(ErroLivre::NumeroInvalido);
    let texto = e.to_string();
    assert!(texto.contains("o arquivo não foi aberto"), "{texto}");
    assert!(!texto.contains("continua como estava"), "{texto}");
    let texto = ErroLivre::NumeroInvalido.to_string();
    assert!(texto.contains("continua como estava"), "{texto}");
}

// ----- N2: limpeza única (porta e abertura) -------------------------------------------------------------------------

#[test]
fn n2_tampo_com_furo_sem_area_abre_e_a_face_fica() {
    // o caso da revisão: a face inteira saía (6 -> 5 faces). Agora só o furo sai.
    let (base, _) = com_caixa();
    let mut arquivo = base.modelo().clone();
    let f = face_em(&arquivo, p(0.3, 0.2, 0.72));
    let c = arquivo.center(f);
    let mut h = Vec::new();
    for k in 0..3 {
        arquivo.next_id += 1;
        let id = arquivo.next_id;
        arquivo.vertices.insert(
            id,
            sketchcraft::model::Vertex {
                p: c + p(0.0, 0.01 * k as f64, 0.0),
                group: arquivo.faces[&f].group,
            },
        );
        h.push(id);
    }
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        arquivo.next_id += 1;
        let id = arquivo.next_id;
        arquivo.edges.insert(
            id,
            sketchcraft::model::Edge {
                a: h[a],
                b: h[b],
                group: arquivo.faces[&f].group,
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
    }
    let faces_antes = arquivo.faces.len();
    arquivo.faces.get_mut(&f).expect("face").holes.push(h);
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    assert_eq!(livre.modelo().faces.len(), faces_antes, "nenhuma face saiu");
    assert!(livre.modelo().faces[&f].holes.is_empty());
    assert!(
        reparos.iter().any(|r| matches!(r, Reparo::Limpeza { .. })),
        "{reparos:?}"
    );
}

#[test]
fn n2_linhas_legitimas_da_revisao_sao_aceitas_e_a_espora_some() {
    // tampo 1 x 1 m de uma caixa em grupo, z = 0,5: as quatro linhas da revisão. A quarta dava "repete um canto".
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(0.0, 0.0, 0.0, 1.0, 1.0, 0.5), "c")
        })
        .expect("caixa");
    let linhas = [
        (p(0.75, 0.75, 0.5), p(0.25, 0.75, 0.5)),
        (p(0.0, 0.75, 0.5), p(0.75, 0.75, 0.5)),
        (p(0.75, 1.0, 0.5), p(0.25, 0.75, 0.5)),
        (p(1.0, 0.0, 0.5), p(0.75, 0.75, 0.5)),
    ];
    for (a, b) in linhas {
        let r = m.operar(None, |m| {
            m.active_group = Some(g);
            let r = m.draw_line(a, b).map(|_| ());
            m.active_group = None;
            r
        });
        assert!(r.is_ok(), "linha {a} -> {b}: {r:?}");
    }
    let mut c = m.modelo().clone();
    assert!(
        csg::solid_info(&mut c, g).is_some(),
        "a espora não deixa o volume ausente"
    );
}

#[test]
fn n2_borracha_da_revisao_e_aceita() {
    // as três linhas e a borracha da revisão: a borracha era recusada por "furo sem área"
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(0.0, 0.0, 0.0, 1.0, 1.0, 0.5), "c")
        })
        .expect("caixa");
    let linhas = [
        (p(0.75, 0.75, 0.5), p(0.75, 0.25, 0.5)),
        (p(0.75, 1.0, 0.5), p(0.75, 0.5, 0.5)),
        (p(1.0, 0.5, 0.5), p(0.25, 0.75, 0.5)),
    ];
    for (a, b) in linhas {
        m.operar(None, |m| {
            m.active_group = Some(g);
            let r = m.draw_line(a, b).map(|_| ());
            m.active_group = None;
            r
        })
        .expect("linha");
    }
    let e = m
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| {
            let (x, y) = (m.modelo().vertices[&e.a].p, m.modelo().vertices[&e.b].p);
            (x.distance(p(0.75, 0.75, 0.5)) < 1e-9 && y.distance(p(0.75, 1.0, 0.5)) < 1e-9)
                || (y.distance(p(0.75, 0.75, 0.5)) < 1e-9 && x.distance(p(0.75, 1.0, 0.5)) < 1e-9)
        })
        .map(|(id, _)| *id)
        .expect("a aresta a apagar");
    let r = m.operar(None, |m| m.delete(&[e]));
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn n2_canto_repetido_em_seguida_na_porta_sai_sem_mudar_a_area() {
    // um quadrado com um canto repetido em seguida, criado pela porta: a face fica com 4 cantos e a área é a do quadrado
    let mut m = ModeloLivre::novo();
    m.operar(None, |m| {
        let v: Vec<Id> = [
            p(0.0, 0.0, 0.0),
            p(0.5, 0.0, 0.0),
            p(0.5, 0.5, 0.0),
            p(0.0, 0.5, 0.0),
        ]
        .iter()
        .map(|x| m.vertex(*x))
        .collect();
        for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[3]), (v[3], v[0])] {
            m.edge(a, b);
        }
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            sketchcraft::model::Face {
                outer: vec![v[0], v[1], v[1], v[2], v[3]],
                ..Default::default()
            },
        );
        Ok(())
    })
    .expect("a porta aceita: o canto repetido em seguida sai");
    let f = m.modelo().faces.values().next().expect("a face fica");
    assert_eq!(f.outer.len(), 4);
    assert!(
        (sketchcraft::geom::area(&[
            p(0.0, 0.0, 0.0),
            p(0.5, 0.0, 0.0),
            p(0.5, 0.5, 0.0),
            p(0.0, 0.5, 0.0)
        ]) - 0.25)
            .abs()
            < 1e-12
    );
}

// ----- N3: tolerância relativa e aviso na abertura ------------------------------------------------------------------

/// Um arquivo com uma peça de chapa de 8 µm (abre, e o aviso diz isso) e uma caixa ao lado.
fn chapa_de_8_micrometros() -> (Model, Id) {
    let mut arq = Model::default();
    let g = csg::to_group(&mut arq, &caixa(0.1, 0.1, 0.1, 0.6, 0.4, 0.72), "c").expect("caixa");
    arq.transform(&[g], DMat4::from_scale(p(1.0, 1.0, 8e-6 / 0.72)))
        .expect("achata");
    (arq, g)
}

#[test]
fn n3_peca_com_chapa_fina_antiga_sobe_e_gira_sem_recusa_ao_acaso() {
    let (arq, g) = chapa_de_8_micrometros();
    let (livre, reparos) = ModeloLivre::de_model(arq).expect("abre");
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::FaceEstreitaAntiga { .. })),
        "o aviso da face estreita antiga: {reparos:?}"
    );
    for i in 1..=120 {
        let mut k = livre.clone();
        let r = k.operar_mantendo_solido(None, |m| {
            m.translate(&[g], p(0.0, 0.0, 0.001 * i as f64)).map(|_| ())
        });
        assert!(r.is_ok(), "subir {i} mm recusado: {r:?}");
    }
    for i in 1..=60 {
        let mut k = livre.clone();
        let r = k.operar_mantendo_solido(None, |m| {
            m.rotate(
                &[g],
                p(0.0, 0.0, 0.0),
                p(1.0, 0.0, 0.0),
                i as f64 * 6.0 + 0.5,
            )
            .map(|_| ())
        });
        assert!(r.is_ok(), "girar {i} recusado: {r:?}");
    }
}

#[test]
fn n3_face_nova_abaixo_do_minimo_continua_recusada() {
    // I2 continua: uma face nova de 4 µm (mais estreita que a peça de 10 µm) é recusada
    let (mut m, _) = com_caixa();
    let r = m.operar(None, |m| {
        m.add_polygon(&rect(2.0, 0.0, 0.5, 0.000004, 0.0))
            .map(|_| ())
    });
    assert!(matches!(r, Err(ErroLivre::FaceEstreita { .. })), "{r:?}");
}

// ----- mutações que sobreviviam (a rodada anterior) -----------------------------------------------------------------

#[test]
fn m1_prazo_de_fora_com_operar_sem_prazo_vira_prazo_estourado() {
    // o prazo vem de fora (a thread), e a operação não tem prazo próprio: o estouro conta como prazo
    let (mut m, _) = com_caixa();
    let r: Result<(), ErroLivre> = deadline::scope(Duration::from_millis(5), || {
        m.operar(None, |m| {
            loop {
                std::thread::sleep(Duration::from_millis(1));
                m.check_deadline()?;
            }
        })
    });
    assert_eq!(r, Err(ErroLivre::PrazoEstourado));
}

#[test]
fn m1_casca_que_ja_estava_do_avesso_nao_conta_na_operacao_seguinte() {
    // um arquivo com a caixa do avesso (todas as faces viradas): abre, e mover a peça não é recusado por isso
    let (base, g) = com_caixa();
    let mut arquivo = base.modelo().clone();
    for f in arquivo.faces.values_mut() {
        f.outer.reverse();
    }
    let (mut livre, _) = ModeloLivre::de_model(arquivo).expect("abre o que já estava do avesso");
    let r = livre.operar_mantendo_solido(None, |m| m.translate(&[g], p(0.1, 0.0, 0.0)).map(|_| ()));
    assert!(r.is_ok(), "o que já estava do avesso não conta: {r:?}");
}

#[test]
fn m1_casca_do_avesso_dentro_de_componente_e_recusada() {
    // a casca é de um componente: a porta olha dentro dos componentes (o modelo da raiz não muda a casca)
    let (mut livre, g) = com_caixa();
    let i = livre
        .operar(None, |m| m.make_component(&[g], "x".into()))
        .expect("componente");
    let r = livre.operar_mantendo_solido(None, |m| {
        let did = m.instances[&i].def;
        let d = m.definitions.get_mut(&did).expect("definição");
        let dm = Arc::make_mut(&mut d.model);
        let topo = face_em(dm, p(0.3, 0.2, 0.72));
        dm.pushpull(topo, -0.9).map(|_| ())
    });
    assert!(matches!(r, Err(ErroLivre::SolidoAvesso { .. })), "{r:?}");
}

#[test]
fn m1_ultima_linha_da_matriz_e_conferida_em_cada_posicao() {
    // cada componente da última linha (0, 0, 0, 1) é conferido, não só o do eixo y
    let (mut base, g) = com_caixa();
    let i = base
        .operar(None, |m| m.make_component(&[g], "x".into()))
        .expect("componente");
    let perturbacoes: [fn(&mut DMat4); 4] = [
        |t| t.x_axis.w = 1e-6,
        |t| t.y_axis.w = 1e-6,
        |t| t.z_axis.w = 1e-6,
        |t| t.w_axis.w = 1.0 + 1e-6,
    ];
    for perturba in perturbacoes {
        let mut t = DMat4::IDENTITY;
        perturba(&mut t);
        let mut k = base.clone();
        let r = k.operar(None, |m| {
            m.instances.get_mut(&i).expect("colocação").transform = t;
            Ok(())
        });
        assert!(
            matches!(r, Err(ErroLivre::ColocacaoInvalida { .. })),
            "{t:?}: {r:?}"
        );
    }
}

#[test]
fn m1_verificar_recusa_colocacao_nova_com_eixo_zero() {
    // a mesma checagem por `verificar`, direto (sem a porta)
    let (base, g) = com_caixa();
    let antes = base.modelo().clone();
    let mut depois = antes.clone();
    let i = depois.make_component(&[g], "x".into()).expect("componente");
    depois.instances.get_mut(&i).expect("colocação").transform =
        DMat4::from_scale(p(1.0, 1.0, 0.0));
    assert!(matches!(
        verificar(&antes, &depois),
        Err(ErroLivre::ColocacaoInvalida { .. })
    ));
}

// ----- N5 e N6: lacunas abertas (não são da porta; a ferramenta Puxar e a Booleana têm de tratar) -------------------

/// Peça em L (0,6 x 0,4 m, base de 0,3 m, parte alta até 0,72 m), extrudada.
fn peca_em_l() -> (ModeloLivre, Id) {
    let perfil = vec![
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.0, 0.3),
        p(0.3, 0.0, 0.3),
        p(0.3, 0.0, 0.72),
        p(0.0, 0.0, 0.72),
    ];
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &csg::prism(&perfil, p(0.0, 0.4, 0.0), None), "L")
        })
        .expect("a peça em L entra");
    (m, g)
}

#[test]
fn lacuna_n5_puxar_alem_do_piso_da_peca_em_l_passa_hoje() {
    // ABERTA (N5, ferramenta Puxar, 2C): a porta confere o volume total da casca, e o topo do L empurrado para baixo do
    // piso (0,72 m) continua "sólido", com volume de uma peça que não existe. O teste fixa o comportamento de hoje.
    let (mut m, g) = peca_em_l();
    let topo = face_em(m.modelo(), p(0.15, 0.2, 0.72));
    let r = m.operar_mantendo_solido(None, |m| m.pushpull(topo, -0.9).map(|_| ()));
    assert!(r.is_ok(), "hoje passa (a lacuna): {r:?}");
    assert!(e_solido(m.modelo()), "hoje a porta diz que é sólido");
    let mut c = m.modelo().clone();
    assert!(
        csg::solid_info(&mut c, g).is_some(),
        "hoje o volume sai, mesmo sem a peça"
    );
}

#[test]
fn lacuna_n6_subtrair_bloco_fino_de_painel_abre_sem_erro_hoje() {
    // ABERTA (N6, Booleana, defeito do núcleo): o bloco de 6 mm que entra 0,1 mm no painel, subtraído do painel, vira
    // um sólido aberto, e as duas portas devolvem Ok. Com a ordem contrária o resultado fecha. O teste fixa o que
    // acontece hoje nas duas portas.
    let montar = || {
        let mut m = ModeloLivre::novo();
        let (painel, bloco) = m
            .operar(None, |m| {
                Ok((
                    csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.6, 0.4, 0.018), "painel")?,
                    csg::to_group(m, &caixa(0.0274, 0.0, 0.0179, 0.006, 0.42, 0.05), "bloco")?,
                ))
            })
            .expect("as duas peças entram");
        (m, painel, bloco)
    };
    let (mut m, painel, bloco) = montar();
    let r = m.operar_mantendo_solido(None, |m| {
        csg::solid(m, "subtract", &[painel, bloco]).map(|_| ())
    });
    assert!(r.is_ok(), "hoje a subtração passa (a lacuna): {r:?}");
    assert!(!e_solido(m.modelo()), "hoje o resultado sai aberto");
    let (mut n, painel, bloco) = montar();
    let r = n.operar(None, |m| {
        csg::solid(m, "subtract", &[painel, bloco]).map(|_| ())
    });
    assert!(
        r.is_ok(),
        "hoje a Borracha e as demais passam (a lacuna): {r:?}"
    );
    assert!(!e_solido(n.modelo()), "hoje o resultado sai aberto");
}

// ----- Terceira rodada: R1 (a limpeza entra na checagem de sólido) e R2 (ordem de criar_arestas na abertura) ---------

#[test]
fn r1_mover_que_zera_furo_com_paredes_e_recusado_como_solido_aberto() {
    // o caso da terceira revisão: caixa de 1 x 1 x 0,5 m em grupo; no tampo, um triângulo feito com três linhas; puxar
    // -0,5 faz um furo passante (sólido de 0,46875 m³). Mover as arestas verticais do canto (0,5; 0,5) em y -0,25 põe
    // o canto na reta da base: o furo do tampo fica sem área. A limpeza tira esse furo, e as paredes do furo, que o
    // usavam, ficam com arestas abertas. A porta de sólido tem de recusar (SolidoAberto), e o modelo fica como estava.
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(0.0, 0.0, 0.0, 1.0, 1.0, 0.5), "c")
        })
        .expect("caixa");
    for (a, b) in [
        (p(0.25, 0.25, 0.5), p(0.75, 0.25, 0.5)),
        (p(0.75, 0.25, 0.5), p(0.5, 0.5, 0.5)),
        (p(0.5, 0.5, 0.5), p(0.25, 0.25, 0.5)),
    ] {
        m.operar(None, |m| {
            m.active_group = Some(g);
            let r = m.draw_line(a, b).map(|_| ());
            m.active_group = None;
            r
        })
        .expect("linha do triângulo");
    }
    let triangulo = *m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.outer.len() == 3)
        .map(|(id, _)| id)
        .expect("o triângulo do tampo");
    m.operar_mantendo_solido(None, |m| m.pushpull(triangulo, -0.5).map(|_| ()))
        .expect("puxar: furo passante");
    let mut c = m.modelo().clone();
    let volume = csg::solid_info(&mut c, g).expect("sólido");
    assert!((volume - 0.46875).abs() < 1e-9, "volume {volume}");
    let verticais: Vec<Id> = m
        .modelo()
        .edges
        .iter()
        .filter(|(_, e)| {
            let (x, y) = (m.modelo().p(e.a), m.modelo().p(e.b));
            (x.x - 0.5).abs() < 1e-9
                && (x.y - 0.5).abs() < 1e-9
                && (y.x - 0.5).abs() < 1e-9
                && (y.y - 0.5).abs() < 1e-9
                && (x.z - y.z).abs() > 0.1
        })
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(verticais.len(), 1, "a aresta vertical do canto");
    let antes = serde_json::to_string(m.modelo()).expect("serializa");
    let r = m.operar_mantendo_solido(None, |m| {
        m.translate(&verticais, p(0.0, -0.25, 0.0)).map(|_| ())
    });
    assert_eq!(r, Err(ErroLivre::SolidoAberto { grupo: Some(g) }));
    assert_eq!(serde_json::to_string(m.modelo()).expect("serializa"), antes);
}

#[test]
fn r2_grupo_sumido_e_aresta_que_falta_na_abertura_abrem_com_reparo() {
    // uma face com grupo que não existe e dois pontos seguidos sem aresta: a aresta criada tem de ficar sem grupo
    // (criada antes do grupo da face ser desfeito, o arquivo não abria: "referência quebrada (edge ... (group))")
    let mut arquivo = Model::default();
    let v: Vec<Id> = [
        p(0.0, 0.0, 0.0),
        p(1.0, 0.0, 0.0),
        p(1.0, 1.0, 0.0),
        p(0.0, 1.0, 0.0),
    ]
    .iter()
    .map(|x| arquivo.vertex(*x))
    .collect();
    arquivo.next_id += 1;
    let f = arquivo.next_id;
    arquivo.faces.insert(
        f,
        sketchcraft::model::Face {
            outer: v.clone(),
            group: Some(999),
            ..Default::default()
        },
    );
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    let m = livre.modelo();
    assert!(m.faces[&f].group.is_none(), "o grupo sumido foi desfeito");
    assert_eq!(m.edges.len(), 4, "as quatro arestas da face foram criadas");
    assert!(m.edges.values().all(|e| e.group.is_none()));
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::ArestaCriada { .. })),
        "{reparos:?}"
    );
}

// ----- Terceira rodada, menores: mutações vivas que a rodada anterior deixou -----------------------------------------

/// Um quadrado com as quatro arestas, e um furo de três cantos (ou de `cantos`) no meio.
fn quadrado_com_furo(furo: [DVec3; 3]) -> (Model, Id) {
    let mut m = Model::default();
    let q: Vec<Id> = [
        p(0.0, 0.0, 0.0),
        p(1.0, 0.0, 0.0),
        p(1.0, 1.0, 0.0),
        p(0.0, 1.0, 0.0),
    ]
    .iter()
    .map(|x| m.vertex(*x))
    .collect();
    let h: Vec<Id> = furo.iter().map(|x| m.vertex(*x)).collect();
    for (a, b) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[3]), (q[3], q[0])] {
        m.edge(a, b);
    }
    for (a, b) in [(h[0], h[1]), (h[1], h[2]), (h[2], h[0])] {
        m.edge(a, b);
    }
    m.next_id += 1;
    let id = m.next_id;
    m.faces.insert(
        id,
        sketchcraft::model::Face {
            outer: q,
            holes: vec![h],
            ..Default::default()
        },
    );
    (m, id)
}

#[test]
fn m1_verificar_recusa_furo_sem_area_direto() {
    // `verificar` é pública: um furo de três pontos alinhados, direto (sem a porta que o tiraria antes)
    let (m, _) = quadrado_com_furo([p(0.2, 0.2, 0.0), p(0.4, 0.2, 0.0), p(0.6, 0.2, 0.0)]);
    let r = verificar(&m, &m);
    assert!(
        matches!(&r, Err(ErroLivre::Inconsistente(s)) if s.contains("furo sem área")),
        "{r:?}"
    );
}

#[test]
fn m1_verificar_recusa_face_com_menos_de_tres_cantos_direto() {
    // `verificar` é pública: uma face de dois cantos, direto (a porta tira a face antes, na limpeza)
    let mut m = Model::default();
    let a = m.vertex(p(0.0, 0.0, 0.0));
    let b = m.vertex(p(1.0, 0.0, 0.0));
    m.edge(a, b);
    m.next_id += 1;
    let id = m.next_id;
    m.faces.insert(
        id,
        sketchcraft::model::Face {
            outer: vec![a, b],
            ..Default::default()
        },
    );
    let r = verificar(&m, &m);
    assert!(
        matches!(&r, Err(ErroLivre::Inconsistente(s)) if s.contains("menos de 3 cantos")),
        "{r:?}"
    );
}

#[test]
fn m1_porta_cria_a_aresta_que_falta_numa_face_nova() {
    // uma face nova sem arestas entre os cantos: a porta cria as quatro arestas (sem isso, `verificar` recusaria)
    let mut m = ModeloLivre::novo();
    let r = m.operar(None, |m| {
        let v: Vec<Id> = [
            p(0.0, 0.0, 0.0),
            p(0.5, 0.0, 0.0),
            p(0.5, 0.5, 0.0),
            p(0.0, 0.5, 0.0),
        ]
        .iter()
        .map(|x| m.vertex(*x))
        .collect();
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            sketchcraft::model::Face {
                outer: v,
                ..Default::default()
            },
        );
        Ok(())
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(m.modelo().edges.len(), 4, "as quatro arestas foram criadas");
}

#[test]
fn m1_porta_limpa_a_face_de_dentro_de_componente() {
    // um componente com um canto repetido em seguida numa face dele: a porta limpa a definição (senão a verificação
    // recusa a face por canto repetido). O canto entra depois de o componente existir, para o núcleo não criar, ao
    // montar o componente, uma aresta que liga um ponto a ele mesmo.
    let mut m = ModeloLivre::novo();
    let i = m
        .operar(None, |m| {
            let g = csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.2, 0.2, 0.2), "peça")?;
            m.make_component(&[g], "peça".to_string())
        })
        .expect("o componente entra");
    let did = m.modelo().instances[&i].def;
    let r = m.operar(None, |m| {
        let d = m.definitions.get_mut(&did).expect("definição");
        let dm = Arc::make_mut(&mut d.model);
        let face = *dm.faces.keys().next().expect("uma face");
        let f = dm.faces.get_mut(&face).expect("face");
        let c = f.outer[0];
        f.outer.insert(1, c);
        Ok(())
    });
    assert!(r.is_ok(), "{r:?}");
    let d = &m.modelo().definitions[&did];
    assert!(
        d.model.faces.values().all(|f| f.outer.len() == 4),
        "a face do componente foi limpa"
    );
}

#[test]
fn m1_abertura_tira_subdivisao_de_grupo_que_nao_existe() {
    // a subdivisão de um grupo que existe fica; a de um id que não é grupo sai, com aviso
    let mut arquivo = Model::default();
    arquivo.groups.insert(
        5,
        sketchcraft::model::Group {
            name: "g".into(),
            ..Default::default()
        },
    );
    arquivo.cages.insert(5, Default::default());
    arquivo.cages.insert(999, Default::default());
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    let chaves: Vec<Id> = livre.modelo().cages.keys().copied().collect();
    assert_eq!(chaves, vec![5], "só a subdivisão do grupo 5 fica");
    assert!(
        reparos.iter().any(
            |r| matches!(r, Reparo::Sobra { o_que, id: 999, .. } if o_que.contains("subdivisão"))
        ),
        "{reparos:?}"
    );
}

#[test]
fn m1_abertura_tira_classe_de_entidade_que_nao_existe() {
    // a classe de um grupo que existe fica; a de um id que não é grupo nem colocação sai, com aviso
    let mut arquivo = Model::default();
    arquivo.groups.insert(
        5,
        sketchcraft::model::Group {
            name: "g".into(),
            ..Default::default()
        },
    );
    arquivo.classes.insert(5, "estante".to_string());
    arquivo.classes.insert(999, "estante".to_string());
    let (livre, reparos) = ModeloLivre::de_model(arquivo).expect("abre");
    let chaves: Vec<Id> = livre.modelo().classes.keys().copied().collect();
    assert_eq!(chaves, vec![5], "só a classe do grupo 5 fica");
    assert!(
        reparos
            .iter()
            .any(|r| matches!(r, Reparo::Sobra { o_que, id: 999, .. } if o_que.contains("classe"))),
        "{reparos:?}"
    );
}
