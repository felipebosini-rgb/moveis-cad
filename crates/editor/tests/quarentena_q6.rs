//! Testes de aceite do Q6 no `editor`:
//! - Caixa laranja tracejada entra em `Sessao::anotacoes()` e é selecionável via `clicar_em`
//!   (seleciona `Item::Decoracao`), com tooltip/rodapé `"Bloco isolado: <o_que_e>"`.
//! - Painel "Blocos com problema" lista blocos em quarentena, partes em quarentena e
//!   `laudos_pendentes()` com os 3 textos por achado.
//! - Ações transacionais: Corrigir (com aviso quando sobra Bloqueante), Liberar mesmo assim
//!   (desfazer/refazer), Trocar mantendo posição/nome/ambiente (desfazer/refazer), Excluir
//!   (desfazer/refazer).
//! - Lista de peças (`chapas_do_selecionado`) não inclui blocos em quarentena.
//! - Botão "Pôr luminária aqui" (B14): cria luminária nossa na posição em mm do laudo (com
//!   transformação do bloco), potência padrão 800 lm se ausente, seleciona a luminária nova e
//!   entra no desfazer/refazer.

use editor::{
    Item, Modificadores, POTENCIA_LUMINARIA_PADRAO_LM, ResultadoCorrecaoBloco, Sessao,
    TEXTO_CONFIRMACAO_LIBERAR, bandejas,
};
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Formato, Malha, Material as MaterialImportado, No};
use inspecao::{Achado, Codigo, Correcao, Gravidade, Laudo, ResumoDoLaudo};
use modelo::{
    Ambiente, ChaveDoLaudo, Id, ObjetoMalha, Projeto, Quarentena, Recurso, Transformacao,
};
use vista3d::realista::luzes::Fluxo;
use vista3d::{COR_CAIXA_QUARENTENA, ChaveCena};

fn identidade_4x4() -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn cena_simples() -> Cena {
    Cena {
        formato: Formato::Gltf,
        nos: vec![No {
            indice_origem: 0,
            nome: Some("Corpo".into()),
            pai: None,
            filhos: vec![],
            matriz_local: identidade_4x4(),
            matriz_global: identidade_4x4(),
            malha: Some(0),
            corpos: vec![],
            candidata: None,
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("M0".into()),
            triangulos: vec![Triangulo {
                posicoes: [[0.0, 0.0, 0.0], [300.0, 0.0, 0.0], [0.0, 300.0, 0.0]],
                material: Some(0),
                uvs: None,
                uv_para_veio: true,
            }],
            extras: None,
        }],
        materiais: vec![MaterialImportado {
            nome: Some("Base".into()),
            cor_base: [0.8, 0.8, 0.8, 1.0],
            opacidade: 1.0,
            vidro: false,
            textura_cor_base: None,
            extras: None,
        }],
        texturas: vec![],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        gerador: None,
        avisos: vec![],
        ocorrencias: vec![],
        medicao_incompleta: None,
        extras: None,
    }
}

fn cena_vazia_bloqueante() -> Cena {
    let mut c = cena_simples();
    c.malhas.clear();
    c.nos[0].malha = None;
    c
}

fn sessao_com_bloco(
    nome: &str,
    pos: Transformacao,
    quarentena: Option<Quarentena>,
    cena: Cena,
    laudo: Option<Laudo>,
) -> (Sessao, Id<ObjetoMalha>, Id<Recurso>, Id<Ambiente>) {
    let mut p = Projeto::novo("Projeto Q6");
    let hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let chave_laudo = laudo.as_ref().map(|l| ChaveDoLaudo {
        hash_recurso: hash.into(),
        mm_por_unidade: 1.0,
        versao_regras: l.versao_das_regras,
    });
    let (amb, rec, id_malha) = p
        .transacao("criar bloco", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                nivel: None,
                ordem: 0,
                etiquetas: vec![],
                codigo: 1,
            });
            let rec = tx.inserir(Recurso {
                hash: hash.into(),
                extensao: "glb".into(),
                nome_original: format!("{nome}.glb"),
            });
            let id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: nome.into(),
                posicao: pos,
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: chave_laudo.clone(),
            });
            Ok((amb, rec, id))
        })
        .unwrap()
        .0;

    let mut sessao = Sessao::com_projeto(p);
    sessao.registrar_cena_importada(ChaveCena::nova(rec, None), cena);
    if let (Some(chave), Some(l)) = (chave_laudo, laudo) {
        sessao.registrar_laudo(&chave, &l).unwrap();
    }
    (sessao, id_malha, rec, amb)
}

#[test]
fn caixa_laranja_de_bloco_y_para_cima_fica_de_pe_na_vista() {
    // glTF (Y para cima): o laudo guarda a P99 no arquivo, com a altura no eixo Y. A caixa da vista
    // tem de ficar de pé: 2000 mm em Z, 500 mm em X e em Y.
    let mut cena = cena_simples();
    cena.eixo_para_cima = Eixo::Y;
    let laudo = Laudo {
        versao_das_regras: inspecao::VERSAO_REGRAS_PADRAO,
        mm_por_unidade: 1.0,
        achados: vec![Achado {
            codigo: Codigo::B01,
            gravidade: Gravidade::Bloqueante,
            parte: None,
            quantidade: 1,
            medida: None,
            correcao: Correcao::Automatica,
            dados_extras: None,
        }],
        resumo: ResumoDoLaudo {
            bloqueante: 1,
            caixa_p99_mm: Some([-250.0, 0.0, -250.0, 250.0, 2000.0, 250.0]),
            ..Default::default()
        },
    };
    let (s, _, _, _) = sessao_com_bloco(
        "Abajur Y",
        Transformacao::identidade(),
        Some(Quarentena {
            codigos: vec!["B01".into()],
        }),
        cena,
        Some(laudo),
    );
    let caixas = s.caixas_de_quarentena();
    assert_eq!(caixas.len(), 1);
    let c = caixas[0].caixa;
    assert!(c.min[2].abs() < 1e-9, "{c:?}");
    assert!((c.max[2] - 2000.0).abs() < 1e-9, "{c:?}");
    assert!(((c.max[0] - c.min[0]) - 500.0).abs() < 1e-9, "{c:?}");
    assert!(((c.max[1] - c.min[1]) - 500.0).abs() < 1e-9, "{c:?}");
}

#[test]
fn planta_recebe_a_mesma_caixa_laranja_da_vista() {
    // Mesmo bloco de Y para cima do teste da vista: o contorno da planta tem de ser a caixa da
    // vista 3D (não a das impressões nem o cubo padrão).
    let mut cena = cena_simples();
    cena.eixo_para_cima = Eixo::Y;
    let laudo = Laudo {
        versao_das_regras: inspecao::VERSAO_REGRAS_PADRAO,
        mm_por_unidade: 1.0,
        achados: vec![Achado {
            codigo: Codigo::B01,
            gravidade: Gravidade::Bloqueante,
            parte: None,
            quantidade: 1,
            medida: None,
            correcao: Correcao::Automatica,
            dados_extras: None,
        }],
        resumo: ResumoDoLaudo {
            bloqueante: 1,
            caixa_p99_mm: Some([-250.0, 0.0, -250.0, 250.0, 2000.0, 250.0]),
            ..Default::default()
        },
    };
    let (s, id, _, _) = sessao_com_bloco(
        "Abajur Planta",
        Transformacao::identidade(),
        Some(Quarentena {
            codigos: vec!["B01".into()],
        }),
        cena,
        Some(laudo),
    );
    let caixa_da_vista = s.caixas_de_quarentena()[0].caixa;
    let caixa_da_planta = s.caixas_p99_da_planta()[&id];
    let esperada = [
        caixa_da_vista.min[0],
        caixa_da_vista.min[1],
        caixa_da_vista.min[2],
        caixa_da_vista.max[0],
        caixa_da_vista.max[1],
        caixa_da_vista.max[2],
    ];
    for (i, (a, b)) in caixa_da_planta.iter().zip(esperada).enumerate() {
        assert!((a - b).abs() < 1e-9, "eixo {i}: planta {a} vista {b}");
    }
}

#[test]
fn bloco_isolado_selecionado_tem_caixa_em_outra_cor() {
    // M9: sem objeto na cena, a caixa é o único destaque do bloco isolado selecionado.
    let (mut s, id, _, _) = sessao_com_bloco(
        "Bloco Destaque",
        Transformacao::identidade(),
        Some(Quarentena {
            codigos: vec!["B01".into()],
        }),
        cena_simples(),
        None,
    );
    let normal = vista3d::COR_CAIXA_QUARENTENA;
    let sem_selecao = s.anotacoes();
    assert!(
        !sem_selecao.is_empty(),
        "a caixa laranja aparece sem seleção"
    );
    assert!(sem_selecao.iter().all(|l| l.cor == normal));

    s.selecionar_blocos(&[id]);
    let com_selecao = s.anotacoes();
    assert!(!com_selecao.is_empty());
    assert!(
        com_selecao.iter().all(|l| l.cor != normal),
        "a caixa do bloco selecionado tem de mudar de cor"
    );
}

#[test]
fn caixa_laranja_em_anotacoes_selecionavel_e_rodape_com_achado_mais_grave() {
    let laudo = Laudo {
        versao_das_regras: inspecao::VERSAO_REGRAS_PADRAO,
        mm_por_unidade: 1.0,
        achados: vec![
            Achado {
                codigo: Codigo::B13,
                gravidade: Gravidade::Informacao,
                parte: None,
                quantidade: 1,
                medida: None,
                correcao: Correcao::Automatica,
                dados_extras: None,
            },
            Achado {
                codigo: Codigo::B01,
                gravidade: Gravidade::Bloqueante,
                parte: None,
                quantidade: 3,
                medida: None,
                correcao: Correcao::Automatica,
                dados_extras: None,
            },
        ],
        resumo: ResumoDoLaudo {
            bloqueante: 1,
            informacao: 1,
            caixa_p99_mm: Some([-200.0, -200.0, 0.0, 200.0, 200.0, 400.0]),
            ..Default::default()
        },
    };
    let (mut s, id_malha, _, _) = sessao_com_bloco(
        "Abajur Isolado",
        Transformacao::identidade(),
        Some(Quarentena {
            codigos: vec!["B01".into()],
        }),
        cena_simples(),
        Some(laudo),
    );

    // 1. Caixa laranja tracejada aparece nas anotações da sessão.
    let anot = s.anotacoes();
    assert!(
        anot.iter().any(|l| l.cor == COR_CAIXA_QUARENTENA),
        "anotações devem incluir a caixa laranja tracejada"
    );

    // 2. Clicar no centro da tela (onde a câmera isométrica enquadra a origem) com id == 0
    //    seleciona o bloco via interseção de raio na caixa de quarentena.
    s.definir_viewport(800.0, 600.0);
    let cam = s.camera_vista();
    let (px, py, _) = cam
        .projetar([0.0, 0.0, 200.0], 800.0, 600.0)
        .expect("centro da caixa visível");
    s.clicar_em(0, px, py, Modificadores::default());
    assert!(
        s.selecao().contem(Item::Decoracao(id_malha)),
        "clique na caixa laranja deve selecionar ReferenciaObjeto::Decoracao"
    );

    // 3. Tooltip/rodapé usa a frase `o_que_e` do achado mais grave (B01 Bloqueante, não B13 Info).
    let esperado_b01 = inspecao::textos(&Achado {
        codigo: Codigo::B01,
        gravidade: Gravidade::Bloqueante,
        parte: None,
        quantidade: 3,
        medida: None,
        correcao: Correcao::Automatica,
        dados_extras: None,
    })
    .o_que_e;
    let rodape = s
        .texto_rodape_selecao_isolada()
        .expect("rodapé de bloco isolado");
    assert_eq!(rodape, format!("Bloco isolado: {esperado_b01}"));
    assert_eq!(s.mensagem(), rodape);

    // 4. Lista de peças do selecionado não inclui o bloco em quarentena.
    assert!(bandejas::chapas_do_selecionado(s.projeto(), s.selecao()).is_empty());
}

#[test]
fn painel_blocos_com_problema_acoes_transacionais_liberar_trocar_excluir_corrigir() {
    assert_eq!(
        TEXTO_CONFIRMACAO_LIBERAR,
        "O bloco vai aparecer e entrar no render. Se der problema, ele volta para cá."
    );

    let pos_original = Transformacao::translacao(1200.0, 800.0, 0.0);
    let (mut s, id_malha, _rec1, amb) = sessao_com_bloco(
        "Poltrona Problema",
        pos_original,
        Some(Quarentena {
            codigos: vec!["B16".into()],
        }),
        cena_vazia_bloqueante(),
        None,
    );

    assert_eq!(s.contagem_blocos_isolados(), 1);
    let lista = s.blocos_com_problema();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].objeto, id_malha);
    assert!(lista[0].bloco_inteiro_isolado);
    assert!(!lista[0].achados.is_empty());

    // 1. Corrigir quando sobra Bloqueante (B16: sem triângulos): avisa que não deu e não altera.
    let res_corr = s.corrigir_bloco(id_malha).unwrap();
    assert!(matches!(
        res_corr,
        ResultadoCorrecaoBloco::SobrouBloqueante { .. }
    ));
    assert!(s.projeto().obter(id_malha).unwrap().em_quarentena());

    // 2. Liberar mesmo assim -> desfazer -> refazer.
    s.liberar(id_malha).unwrap();
    let m_lib = s.projeto().obter(id_malha).unwrap();
    assert!(!m_lib.em_quarentena());
    assert!(m_lib.liberado_pela_pessoa);
    assert_eq!(s.contagem_blocos_isolados(), 0);

    s.desfazer().expect("desfazer liberar");
    assert!(s.projeto().obter(id_malha).unwrap().em_quarentena());
    assert!(!s.projeto().obter(id_malha).unwrap().liberado_pela_pessoa);

    s.refazer().expect("refazer liberar");
    assert!(!s.projeto().obter(id_malha).unwrap().em_quarentena());
    assert!(s.projeto().obter(id_malha).unwrap().liberado_pela_pessoa);

    // 3. Trocar por outro arquivo (`trocar_recurso`): mantém posição, nome e ambiente.
    let rec2 = s
        .projeto()
        .clone()
        .transacao("só para gerar id", |_| Ok(()))
        .is_ok();
    assert!(rec2);
    // Insere um segundo recurso no projeto e troca o bloco para ele.
    let mut p2 = s.projeto().clone();
    let id_rec2 = p2
        .transacao("novo recurso", |tx| {
            Ok(tx.inserir(Recurso {
                hash: "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd".into(),
                extensao: "glb".into(),
                nome_original: "poltrona_limpa.glb".into(),
            }))
        })
        .unwrap()
        .0;
    let mut s_troca = Sessao::com_projeto(p2);
    s_troca.registrar_cena_importada(ChaveCena::nova(id_rec2, None), cena_simples());
    s_troca.trocar_recurso(id_malha, id_rec2, None).unwrap();
    let m_trocado = s_troca.projeto().obter(id_malha).unwrap();
    assert_eq!(m_trocado.recurso, id_rec2);
    assert_eq!(m_trocado.nome, "Poltrona Problema");
    assert_eq!(m_trocado.posicao, pos_original);
    assert_eq!(m_trocado.ambiente, amb);

    // 4. Excluir -> desfazer -> refazer.
    s_troca.excluir_bloco(id_malha).unwrap();
    assert!(s_troca.projeto().obter(id_malha).is_none());
    s_troca.desfazer().expect("desfazer excluir");
    assert!(s_troca.projeto().obter(id_malha).is_some());
    s_troca.refazer().expect("refazer excluir");
    assert!(s_troca.projeto().obter(id_malha).is_none());
}

/// Potência (lm) da luminária criada a partir de um B14 com `dados` (o que o importador grava).
fn fluxo_da_luminaria_b14(dados: serde_json::Value) -> Fluxo {
    let laudo = Laudo {
        versao_das_regras: inspecao::VERSAO_REGRAS_PADRAO,
        mm_por_unidade: 1.0,
        achados: vec![Achado {
            codigo: Codigo::B14,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: 1,
            medida: None,
            correcao: Correcao::Automatica,
            dados_extras: Some(dados),
        }],
        resumo: ResumoDoLaudo {
            atencao: 1,
            ..Default::default()
        },
    };
    let (mut s, id_malha, _, _) = sessao_com_bloco(
        "Luz do arquivo",
        Transformacao::identidade(),
        None,
        cena_simples(),
        Some(laudo),
    );
    s.por_luminaria_do_bloco(id_malha)
        .expect("cria luminária")
        .luz
        .fluxo
}

#[test]
fn luminaria_do_arquivo_converte_candela_e_nunca_vira_1_lumen() {
    let pi = std::f64::consts::PI;
    // Luz pontual: 50 cd em todas as direções = 50 × 4π lm.
    let pontual = fluxo_da_luminaria_b14(serde_json::json!({
        "posicao_mm": [0.0, 0.0, 1000.0], "tipo": "point", "intensidade": 50.0,
    }));
    assert_eq!(pontual, Fluxo::Lumens(50.0 * 4.0 * pi));
    // Spot: 50 cd dentro de um cone de 45° = 50 × 2π(1 − cos 45°) lm.
    let spot = fluxo_da_luminaria_b14(serde_json::json!({
        "posicao_mm": [0.0, 0.0, 1000.0], "tipo": "spot", "intensidade": 50.0,
        "angulo_externo_rad": pi / 4.0,
    }));
    let esperado_spot = 50.0 * 2.0 * pi * (1.0 - (pi / 4.0).cos());
    match spot {
        Fluxo::Lumens(v) => assert!((v - esperado_spot).abs() < 1e-6, "{v}"),
        outro => panic!("spot devia ser em lúmens: {outro:?}"),
    }
    // Sem intensidade no arquivo: o padrão de 800 lm.
    let sem = fluxo_da_luminaria_b14(serde_json::json!({
        "posicao_mm": [0.0, 0.0, 1000.0], "tipo": "point",
    }));
    assert_eq!(sem, Fluxo::Lumens(POTENCIA_LUMINARIA_PADRAO_LM));
    // Luz direcional (lux, sem conversão): também o padrão, nunca o número cru.
    let direcional = fluxo_da_luminaria_b14(serde_json::json!({
        "posicao_mm": [0.0, 0.0, 1000.0], "tipo": "directional", "intensidade": 1.0,
    }));
    assert_eq!(direcional, Fluxo::Lumens(POTENCIA_LUMINARIA_PADRAO_LM));
}

#[test]
fn por_luminaria_aqui_b14_cria_luz_na_posicao_em_mm_do_laudo_e_desfaz_refaz() {
    let laudo_b14 = Laudo {
        versao_das_regras: inspecao::VERSAO_REGRAS_PADRAO,
        mm_por_unidade: 1.0,
        achados: vec![Achado {
            codigo: Codigo::B14,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: 1,
            medida: None,
            correcao: Correcao::Automatica,
            dados_extras: Some(serde_json::json!({
                "posicao_mm": [120.0, 340.0, 1850.0],
                "eixos": "z_para_cima",
                "tipo": "point",
            })),
        }],
        resumo: ResumoDoLaudo {
            atencao: 1,
            ..Default::default()
        },
    };
    let (mut s, id_malha, _, _) = sessao_com_bloco(
        "Pendente Sala",
        Transformacao::translacao(1000.0, 500.0, 100.0),
        None,
        cena_simples(),
        Some(laudo_b14),
    );

    assert!(s.bloco_tem_luminaria_b14(id_malha));
    assert!(s.luminarias().is_empty());

    let lum = s.por_luminaria_do_bloco(id_malha).expect("cria luminária");
    // Posição no mundo = (1000, 500, 100) + (120, 340, 1850) = (1120, 840, 1950) mm.
    assert!((lum.luz.posicao[0] - 1120.0).abs() < 1e-6);
    assert!((lum.luz.posicao[1] - 840.0).abs() < 1e-6);
    assert!((lum.luz.posicao[2] - 1950.0).abs() < 1e-6);
    // Sem potência informada -> padrão 800 lm.
    assert_eq!(lum.luz.fluxo, Fluxo::Lumens(POTENCIA_LUMINARIA_PADRAO_LM));
    // Luminária nova fica selecionada e entra nas luzes do Realista.
    assert!(s.selecao().contem(Item::Luminaria(lum.id)));
    assert_eq!(s.luzes_realista().len(), 1);

    // Desfazer remove a luminária e tira da seleção.
    assert!(s.pode_desfazer());
    s.desfazer().expect("desfazer luminária");
    assert!(s.luminarias().is_empty());
    assert!(s.luzes_realista().is_empty());
    assert!(!s.selecao().contem(Item::Luminaria(lum.id)));

    // Refazer restaura a luminária e volta a selecioná-la.
    assert!(s.pode_refazer());
    s.refazer().expect("refazer luminária");
    assert_eq!(s.luminarias().len(), 1);
    assert!(s.selecao().contem(Item::Luminaria(lum.id)));
}
