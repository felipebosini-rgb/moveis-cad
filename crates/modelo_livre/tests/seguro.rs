//! Testes da porta `ModeloLivre::operar` e das checagens de `verificar` (`src/seguro.rs`).
//!
//! Cada checagem tem um teste que a exercita pela porta, e a mutação feita à mão (tirar a checagem e rodar de novo)
//! está registrada no relatório da etapa 1A.

use glam::{DMat4, DVec3};
use modelo_livre::{ErroAbertura, ErroLivre, LIMITE_COORDENADA_M, LIMITE_ENTIDADES, ModeloLivre};
use sketchcraft::csg::{self, Poly};
use sketchcraft::deadline;
use sketchcraft::model::{Edge, Face, Id, Model, Vertex};
use std::time::Duration;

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

/// Caixa 0,60 x 0,40 x 0,72 m como grupo, no modelo livre.
fn com_caixa() -> (ModeloLivre, Id) {
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.60, 0.40, 0.72), "carcaça")
        })
        .expect("a caixa entra");
    (m, g)
}

// ---------------------------------------------------------------------------
// A porta: atomicidade, pânico e prazo
// ---------------------------------------------------------------------------

#[test]
fn operacao_que_falha_deixa_o_modelo_identico_inclusive_next_id() {
    let (mut m, _) = com_caixa();
    let antes = serializado(&m);
    let next_antes = m.modelo().next_id;
    let r: Result<(), ErroLivre> = m.operar(None, |m| {
        m.vertex(p(0.1, 0.1, 0.1));
        m.pushpull(9_999_999, 0.1)?;
        Ok(())
    });
    assert!(
        matches!(r, Err(ErroLivre::Operacao(_))),
        "esperado erro do núcleo: {r:?}"
    );
    assert_eq!(serializado(&m), antes, "o modelo mudou depois de um erro");
    assert_eq!(m.modelo().next_id, next_antes, "o contador de ids andou");
}

#[test]
fn operacao_que_da_certo_troca_o_modelo() {
    let (mut m, g) = com_caixa();
    let antes = serializado(&m);
    m.operar(None, |m| m.scale(&[g], DVec3::ZERO, DVec3::splat(2.0)))
        .expect("escala 2");
    assert_ne!(serializado(&m), antes, "o modelo não mudou");
    let v = volume(&m, g).expect("volume");
    assert!(
        (v - 1.3824).abs() < 1e-9,
        "volume {v}, esperado 0,1728 x 8 = 1,3824 m³"
    );
}

#[test]
fn panico_dentro_de_f_deixa_o_modelo_intacto_e_a_operacao_seguinte_funciona() {
    let (mut m, g) = com_caixa();
    let antes = serializado(&m);
    let r: Result<(), ErroLivre> = m.operar(None, |m| {
        m.vertex(p(0.2, 0.2, 0.2));
        panic!("de propósito para o teste");
    });
    match r {
        Err(ErroLivre::Interno(detalhe)) => {
            assert!(detalhe.contains("de propósito"), "detalhe: {detalhe}")
        }
        outro => panic!("esperado Interno, veio {outro:?}"),
    }
    assert_eq!(serializado(&m), antes, "o pânico deixou o modelo mexido");
    let v = m.operar(None, |m| m.scale(&[g], DVec3::ZERO, DVec3::splat(2.0)));
    assert!(v.is_ok(), "a operação seguinte não funcionou: {v:?}");
}

#[test]
fn prazo_do_modelo_corta_pelo_mecanismo_do_modelo() {
    // o laço só olha o `check_deadline` do modelo; o prazo da thread não é usado aqui
    let (mut m, _) = com_caixa();
    let antes = serializado(&m);
    let r: Result<(), ErroLivre> = m.operar(Some(Duration::from_millis(20)), |m| {
        // sem o prazo no modelo, `check_deadline` não cortaria: o erro seria Interno, não PrazoEstourado
        assert!(m.deadline.is_some(), "o prazo do modelo não chegou a `f`");
        loop {
            m.check_deadline()?;
        }
    });
    assert_eq!(r, Err(ErroLivre::PrazoEstourado));
    assert_eq!(serializado(&m), antes);
    assert!(m.modelo().deadline.is_none(), "o prazo ficou no modelo");
    assert!(deadline::current().is_none(), "o prazo ficou na thread");
}

#[test]
fn prazo_da_thread_corta_pelo_mecanismo_da_thread() {
    // o laço só olha `deadline::poll` (o prazo da thread); o modelo não tem prazo nenhum aqui
    let (mut m, _) = com_caixa();
    let antes = serializado(&m);
    let r: Result<(), ErroLivre> = m.operar(Some(Duration::from_millis(20)), |_m| {
        assert!(
            deadline::current().is_some(),
            "o prazo da thread não chegou a `f`"
        );
        loop {
            deadline::poll();
        }
    });
    assert_eq!(r, Err(ErroLivre::PrazoEstourado));
    assert_eq!(serializado(&m), antes);
    assert!(deadline::current().is_none(), "o prazo ficou na thread");
    let depois = m.operar(None, |m| {
        m.vertex(p(0.3, 0.3, 0.3));
        Ok(())
    });
    assert!(
        depois.is_ok(),
        "a operação seguinte não funcionou: {depois:?}"
    );
}

#[test]
fn prazo_zero_corta_uniao_pesada_e_sem_prazo_ela_termina() {
    let mut m = ModeloLivre::novo();
    let mut gids = Vec::new();
    for i in 0..12 {
        let polys = caixa(i as f64 * 0.04, 0.0, 0.0, 0.10, 0.40, 0.72);
        gids.push(
            m.operar(None, |m| csg::to_group(m, &polys, "caixa"))
                .expect("caixa"),
        );
    }
    let antes = serializado(&m);
    let parado = m.operar(Some(Duration::ZERO), |m| csg::solid(m, "union", &gids));
    assert_eq!(parado, Err(ErroLivre::PrazoEstourado));
    assert_eq!(serializado(&m), antes, "o prazo deixou o modelo mexido");
    let pronto = m.operar(None, |m| csg::solid(m, "union", &gids));
    assert!(
        pronto.as_ref().is_ok_and(|v| !v.is_empty()),
        "sem prazo a união tem de terminar: {pronto:?}"
    );
}

#[test]
fn prazo_nao_sobra_no_modelo_depois_de_uma_operacao_que_da_certo() {
    let (mut m, g) = com_caixa();
    m.operar(Some(Duration::from_secs(5)), |m| {
        m.scale(&[g], DVec3::ZERO, DVec3::splat(2.0))
    })
    .expect("escala com prazo");
    assert!(
        m.modelo().deadline.is_none(),
        "o prazo ficou no modelo trocado"
    );
    // um componente que guarda um clone do modelo (com o prazo) também sai sem prazo
    m.operar(Some(Duration::from_secs(5)), |m| {
        let clone = m.clone();
        m.definitions.insert(
            m.next_id + 1,
            sketchcraft::model::Definition {
                name: "clone".into(),
                model: std::sync::Arc::new(clone),
                ..Default::default()
            },
        );
        m.next_id += 1;
        Ok(())
    })
    .expect("componente com clone do modelo");
    let def = m.modelo().definitions.values().next().expect("definição");
    assert!(
        def.model.deadline.is_none(),
        "a definição ficou com o prazo do modelo trocado"
    );
    assert!(deadline::current().is_none(), "o prazo ficou na thread");
}

#[test]
fn de_model_recusa_numero_que_nao_e_finito_e_aceita_o_modelo_bom() {
    let mut modelo = Model::default();
    modelo.vertices.insert(
        1,
        Vertex {
            p: p(f64::NAN, 0.0, 0.0),
            group: None,
        },
    );
    assert!(matches!(
        ModeloLivre::de_model(modelo),
        Err(ErroAbertura(ErroLivre::NumeroInvalido))
    ));
    let mut bom = Model::default();
    bom.vertices.insert(
        1,
        Vertex {
            p: p(0.5, 0.5, 0.5),
            group: None,
        },
    );
    assert!(ModeloLivre::de_model(bom).is_ok());
}

// ---------------------------------------------------------------------------
// Checagens, uma a uma (cada uma pela porta)
// ---------------------------------------------------------------------------

#[test]
fn numero_nao_finito_e_recusado() {
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        m.vertices.insert(
            m.next_id + 1,
            Vertex {
                p: p(f64::INFINITY, 0.0, 0.0),
                group: None,
            },
        );
        m.next_id += 1;
        Ok(())
    });
    assert_eq!(r, Err(ErroLivre::NumeroInvalido));
    assert_eq!(serializado(&m), antes);
}

#[test]
fn coordenada_acima_de_mil_metros_e_recusada() {
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        m.add_polygon(&rect(1500.0, 0.0, 0.5, 0.5, 0.0)).map(|_| ())
    });
    match r {
        Err(ErroLivre::ForaDoLimite { metros }) => {
            assert!(metros > LIMITE_COORDENADA_M, "{metros}")
        }
        outro => panic!("esperado ForaDoLimite, veio {outro:?}"),
    }
    assert_eq!(serializado(&m), antes);
    // no limite exato (1000 m), passa; um pouco além, não
    let ok = m.operar(None, |m| {
        m.vertex(p(LIMITE_COORDENADA_M, 0.0, 0.0));
        Ok(())
    });
    assert!(ok.is_ok(), "{ok:?}");
    let alem = m.operar(None, |m| {
        // 1 mm além: menos que isso o núcleo solda ao ponto de 1000 m (a soldagem é de 1 µm)
        m.vertex(p(LIMITE_COORDENADA_M + 1e-3, 0.0, 0.0));
        Ok(())
    });
    assert!(
        matches!(alem, Err(ErroLivre::ForaDoLimite { .. })),
        "{alem:?}"
    );
}

#[test]
fn peca_colocada_que_sai_do_limite_e_recusada_pela_geometria_transformada() {
    // a definição fica dentro de ±1000 m; o que sai do limite é a geometria colocada (com a matriz da colocação)
    let mut m = ModeloLivre::novo();
    let def = m
        .operar(None, |m| {
            let g = csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.2, 0.2, 0.2), "peça")?;
            // `make_component` devolve a colocação que criou; a definição é a dela
            let colocacao = m.make_component(&[g], "peça".to_string())?;
            Ok(m.instances[&colocacao].def)
        })
        .expect("definição");
    let antes = serializado(&m);
    let r = m.operar(None, |m| m.place(def, p(999.9, 0.0, 0.0), 0.0, None));
    assert!(
        matches!(r, Err(ErroLivre::ForaDoLimite { .. })),
        "esperado ForaDoLimite: {r:?}"
    );
    assert_eq!(serializado(&m), antes);
    let ok = m.operar(None, |m| m.place(def, p(900.0, 0.0, 0.0), 0.0, None));
    assert!(
        ok.is_ok(),
        "a colocação dentro do limite tem de passar: {ok:?}"
    );
}

#[test]
fn numero_nao_finito_em_definicao_que_nao_esta_colocada_da_numero_invalido() {
    // a definição não aparece em lugar nenhum, então a geometria colocada não a enxerga: quem pega é a checagem
    // de números (sem ela, o núcleo recusaria com a mensagem genérica de Inconsistente)
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let mut dentro = Model::default();
    dentro.vertices.insert(
        1,
        Vertex {
            p: p(f64::NAN, 0.0, 0.0),
            group: None,
        },
    );
    let r = m.operar(None, |m| {
        let id = m.next_id + 1;
        m.definitions.insert(
            id,
            sketchcraft::model::Definition {
                name: "solta".into(),
                model: std::sync::Arc::new(dentro),
                ..Default::default()
            },
        );
        m.next_id += 1;
        Ok(())
    });
    assert_eq!(r, Err(ErroLivre::NumeroInvalido));
    assert_eq!(serializado(&m), antes);
}

#[test]
fn aresta_que_cita_ponto_inexistente_e_recusada() {
    let (mut m, _) = com_caixa();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let id = m.next_id + 1;
        m.edges.insert(
            id,
            Edge {
                a: 1,
                b: 999_999,
                group: None,
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
        m.next_id += 1;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::Inconsistente(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn face_com_menos_de_tres_cantos_sai_na_porta_e_a_operacao_e_aceita() {
    let mut m = ModeloLivre::novo();
    let r = m.operar(None, |m| {
        let a = m.vertex(p(0.0, 0.0, 0.0));
        let b = m.vertex(p(0.5, 0.0, 0.0));
        let id = m.next_id + 1;
        m.faces.insert(
            id,
            Face {
                outer: vec![a, b],
                ..Default::default()
            },
        );
        m.next_id += 1;
        Ok(())
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(m.modelo().faces.is_empty(), "a face de dois cantos saiu");
}

#[test]
fn ids_perto_do_fim_da_faixa_sao_recusados_pela_checagem_do_nucleo() {
    // a checagem do núcleo (`check_sane`) é a que pega isto: nada das nossas checagens cobre contador de ids
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        m.next_id = sketchcraft::model::ID_LIMIT + 1;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::Inconsistente(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn grupo_de_ponto_inexistente_e_recusado() {
    let mut m = ModeloLivre::novo();
    let r = m.operar(None, |m| {
        m.vertices.insert(
            m.next_id + 1,
            Vertex {
                p: p(0.1, 0.1, 0.1),
                group: Some(777),
            },
        );
        m.next_id += 1;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::Inconsistente(_))), "{r:?}");
}

#[test]
fn face_sem_area_criada_pela_operacao_e_recusada() {
    // três pontos alinhados: a normal (newell) é nula
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let r = m.operar(None, |m| {
        let a = m.vertex(p(0.0, 0.0, 0.0));
        let b = m.vertex(p(0.5, 0.0, 0.0));
        let c = m.vertex(p(1.0, 0.0, 0.0));
        // as arestas existem (senão a checagem de referências pegaria a face antes da de área)
        m.edge(a, b);
        m.edge(b, c);
        m.edge(c, a);
        let id = m.next_id + 1;
        m.faces.insert(
            id,
            Face {
                outer: vec![a, b, c],
                ..Default::default()
            },
        );
        m.next_id += 1;
        Ok(())
    });
    assert!(matches!(r, Err(ErroLivre::FaceDegenerada { .. })), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn escala_que_achata_e_recusada_e_o_modelo_fica_como_estava() {
    // a escala com fator zero no eixo z passa direto pelo `transform` (a do núcleo, `scale`, recusa fator zero).
    // O núcleo apagaria as faces colapsadas e deixaria só as tampas, sem volume; a checagem recusa.
    let (mut m, g) = com_caixa();
    let antes = serializado(&m);
    // fator zero: matriz singular, recusada pelo núcleo (patch 18 em transform.rs)
    let r = m.operar(None, |m| {
        m.transform(&[g], DMat4::from_scale(DVec3::new(1.0, 1.0, 0.0)))
    });
    assert!(matches!(r, Err(ErroLivre::Operacao(_))), "{r:?}");
    assert_eq!(serializado(&m), antes);
    assert!((volume(&m, g).unwrap() - 0.1728).abs() < 1e-9);
    // fator 1e-9: não é singular, mas as faces laterais ficam com nanômetros de largura
    let r = m.operar_mantendo_solido(None, |m| {
        m.transform(&[g], DMat4::from_scale(DVec3::new(1.0, 1.0, 1e-9)))
    });
    assert!(matches!(r, Err(ErroLivre::FaceEstreita { .. })), "{r:?}");
    assert_eq!(serializado(&m), antes);
}

#[test]
fn modelo_acima_do_limite_so_pode_diminuir() {
    // um arquivo com mais entidades que o limite abre; apagar é aceito, acrescentar é recusado
    let mut grande = Model::default();
    // com folga de 5: apagar um ponto deixa o modelo ainda acima do limite (e a regra tem de deixar passar)
    let n = LIMITE_ENTIDADES + 5;
    for k in 0..n {
        let id = k as Id + 1;
        grande.vertices.insert(
            id,
            Vertex {
                p: p((k % 1000) as f64 * 1e-3, (k / 1000) as f64 * 1e-3, 0.0),
                group: None,
            },
        );
    }
    grande.next_id = n as Id + 2;
    let (mut m, _) = ModeloLivre::de_model(grande).expect("o arquivo acima do limite abre");
    let apagar = m.operar(None, |m| {
        m.vertices.remove(&1);
        Ok(())
    });
    assert!(
        apagar.is_ok(),
        "apagar acima do limite tem de ser aceito: {apagar:?}"
    );
    let antes = serializado(&m);
    let crescer = m.operar(None, |m| {
        m.vertex(p(0.9999, 0.9999, 0.9999));
        Ok(())
    });
    assert!(
        matches!(crescer, Err(ErroLivre::GrandeDemais { .. })),
        "acrescentar acima do limite tem de ser recusado: {crescer:?}"
    );
    assert_eq!(serializado(&m), antes);
}

#[test]
fn modelo_que_passa_do_limite_de_entidades_e_recusado() {
    let mut m = ModeloLivre::novo();
    let antes = serializado(&m);
    let n = LIMITE_ENTIDADES + 1;
    let r = m.operar(None, |m| {
        for k in 0..n {
            m.vertices.insert(
                k as Id + 1,
                Vertex {
                    p: p((k % 1000) as f64 * 1e-3, (k / 1000) as f64 * 1e-3, 0.0),
                    group: None,
                },
            );
        }
        m.next_id = n as Id + 2;
        Ok(())
    });
    match r {
        Err(ErroLivre::GrandeDemais { entidades, limite }) => {
            assert_eq!(entidades, n);
            assert_eq!(limite, LIMITE_ENTIDADES);
        }
        outro => panic!("esperado GrandeDemais, veio {outro:?}"),
    }
    assert_eq!(serializado(&m), antes);
}

#[test]
fn erro_tem_texto_em_portugues_e_implementa_error() {
    let e: Box<dyn std::error::Error> = Box::new(ErroLivre::PrazoEstourado);
    assert!(e.to_string().contains("prazo"));
    assert!(
        ErroLivre::NumeroInvalido
            .to_string()
            .contains("não é finito")
    );
    assert!(
        ErroLivre::ForaDoLimite { metros: 1500.0 }
            .to_string()
            .contains("limite")
    );
}
