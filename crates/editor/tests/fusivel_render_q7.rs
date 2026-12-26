//! Testes de aceite do fusível do render (Q7) no `editor` e `inspecao`:
//!
//! 1. Objeto decorativo com >= 64 inválidas/brilho anômalo vira suspeito em 2 leituras seguidas
//!    (a regra de 1% das tocadas está desligada até a calibração); nenhuma chapa ou ferragem vira
//!    suspeita (apenas log de diagnóstico).
//! 2. Blocos `liberado_pela_pessoa` também podem virar suspeitos, com mensagem específica.
//! 3. "Isolar" grava quarentena com código `B19` e entra no desfazer/refazer; "Ignorar" volta a
//!    renderizar com ele e não sugere de novo na sessão.
//! 4. Exportação com suspeito não resolvido sai sem ele e devolve o aviso antes de salvar.
//! 5. `Codigo::B19` tem os 3 textos em português e não é emitido no exame estático.

use inspecao::{Achado, Codigo, Correcao, Gravidade};
use modelo::{Ambiente, Id, ObjetoMalha, Projeto, Recurso, Transformacao};
use vista3d::realista::indireta::ContadoresObjetoGpu;
use vista3d::{CenaVista, MalhaMundo, ReferenciaObjeto};

use editor::Sessao;

fn malha_triangulo_teste(x0: f64, cor: [u8; 4]) -> MalhaMundo {
    MalhaMundo {
        posicoes: vec![[x0, 0.0, 0.0], [x0 + 300.0, 0.0, 0.0], [x0, 300.0, 0.0]],
        triangulos: vec![[0, 1, 2]],
        cores: vec![cor],
        ..MalhaMundo::default()
    }
}

fn sessao_com_bloco(nome: &str, liberado: bool) -> (Sessao, Id<ObjetoMalha>, CenaVista, u32, u32) {
    let mut projeto = Projeto::novo("Projeto Q7");
    let (id_bloco, _) = projeto
        .transacao("Adicionar bloco", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                nivel: None,
                ordem: 0,
                etiquetas: vec![],
                codigo: 1,
            });
            let rec = tx.inserir(Recurso {
                hash: format!("hash-{nome}"),
                extensao: "glb".into(),
                nome_original: format!("{nome}.glb"),
            });
            let id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: nome.into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: liberado,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(id)
        })
        .expect("tx");

    let mut cena = CenaVista::vazia();
    let id_chapa = cena.adicionar(
        ReferenciaObjeto::Chapa {
            chapa: Id::novo(),
            movel: Id::novo(),
        },
        "Lateral esquerda".into(),
        malha_triangulo_teste(0.0, [220, 220, 220, 255]),
    );
    let id_decoracao = cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: id_bloco },
        nome.into(),
        malha_triangulo_teste(400.0, [200, 180, 120, 255]),
    );
    (
        Sessao::com_projeto(projeto),
        id_bloco,
        cena,
        id_chapa,
        id_decoracao,
    )
}

/// Leitura acumulada da GPU depois de `vezes` janelas iguais a `base` (a conta só cresce).
fn acumulado(base: &[ContadoresObjetoGpu], vezes: u32) -> Vec<ContadoresObjetoGpu> {
    base.iter()
        .map(|c| ContadoresObjetoGpu {
            invalidas: c.invalidas * vezes,
            brilho_anomalo: c.brilho_anomalo * vezes,
            tocadas: c.tocadas * vezes,
        })
        .collect()
}

#[test]
fn pico_isolado_nao_vira_suspeito_nas_leituras_seguintes() {
    // M4: a conta da GPU é acumulada. Um pico na 1ª janela fica nela; as janelas seguintes, sem
    // novas ocorrências, não podem tornar o bloco suspeito.
    let (mut sessao, _id_bloco, cena, _id_chapa, id_decor) = sessao_com_bloco("Pico", false);
    let mut contadores = vec![ContadoresObjetoGpu::default(); (id_decor as usize) + 1];
    contadores[id_decor as usize] = ContadoresObjetoGpu {
        invalidas: 70,
        brilho_anomalo: 0,
        tocadas: 10_000,
    };
    sessao.registrar_leitura_fusivel(&cena, &contadores);
    for _ in 0..3 {
        assert!(
            sessao
                .registrar_leitura_fusivel(&cena, &contadores)
                .is_empty()
        );
    }
    assert!(sessao.suspeitos_do_render().is_empty());
}

#[test]
fn decoracao_vira_suspeita_em_duas_leituras_seguidas_e_chapa_nunca_vira() {
    let (mut sessao, id_bloco, cena, id_chapa, id_decor) = sessao_com_bloco("Abajur", false);

    let mut contadores = vec![ContadoresObjetoGpu::default(); (id_decor as usize) + 1];
    // Chapa com 500 inválidas: NUNCA vira suspeita!
    contadores[id_chapa as usize] = ContadoresObjetoGpu {
        invalidas: 500,
        brilho_anomalo: 0,
        tocadas: 1000,
    };
    // Decoração com 80 inválidas (>= 64).
    contadores[id_decor as usize] = ContadoresObjetoGpu {
        invalidas: 80,
        brilho_anomalo: 0,
        tocadas: 10_000,
    };

    // 1ª leitura: ainda não vira suspeito.
    let novos1 = sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 1));
    assert!(novos1.is_empty());
    assert!(sessao.suspeitos_do_render().is_empty());
    assert!(
        !sessao.diagnostico_fusivel_render().is_empty(),
        "chapa com erro deve registrar log de diagnóstico"
    );

    // 2ª leitura seguida (a conta cresceu outra janela): vira suspeito; chapa continua fora.
    let novos2 = sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 2));
    assert_eq!(novos2.len(), 1);
    assert_eq!(novos2[0].objeto, id_bloco);
    assert!(!novos2[0].ja_tinha_sido_liberado);
    assert_eq!(
        novos2[0].mensagem_barra_status(),
        "O bloco Abajur causou erro de luz: saiu da luz indireta da vista e fica de fora da imagem exportada."
    );
    assert_eq!(sessao.suspeitos_do_render().len(), 1);
    assert_eq!(
        sessao.ids_vista_excluidos_pelo_fusivel(&cena),
        std::collections::BTreeSet::from([id_decor])
    );
}

#[test]
fn objeto_pequeno_com_razao_alta_e_menos_de_64_anomalias_nao_vira_suspeito() {
    // S2: a regra de 1 % está desligada até a calibração na bancada b3-desempenho2. Só o limite
    // absoluto de 64 vale: 10 anomalias em 100 amostras tocadas (10 %) em duas leituras não bastam.
    let (mut sessao, _id_bloco, cena, _id_chapa, id_decor) = sessao_com_bloco("Miniatura", false);

    let mut contadores = vec![ContadoresObjetoGpu::default(); (id_decor as usize) + 1];
    contadores[id_decor as usize] = ContadoresObjetoGpu {
        invalidas: 6,
        brilho_anomalo: 4,
        tocadas: 100,
    };

    for vezes in 1..=3 {
        assert!(
            sessao
                .registrar_leitura_fusivel(&cena, &acumulado(&contadores, vezes))
                .is_empty(),
            "leitura {vezes}: razão alta com menos de 64 anomalias não pode virar suspeito"
        );
    }
    assert!(sessao.suspeitos_do_render().is_empty());
}

#[test]
fn bloco_ja_liberado_pela_pessoa_tambem_vira_suspeito() {
    let (mut sessao, id_bloco, cena, _id_chapa, id_decor) = sessao_com_bloco("Luminária", true);

    let mut contadores = vec![ContadoresObjetoGpu::default(); (id_decor as usize) + 1];
    // 64 ocorrências de brilho anômalo por janela: o limite absoluto dispara nas duas leituras.
    contadores[id_decor as usize] = ContadoresObjetoGpu {
        invalidas: 0,
        brilho_anomalo: 64,
        tocadas: 100,
    };

    assert!(
        sessao
            .registrar_leitura_fusivel(&cena, &acumulado(&contadores, 1))
            .is_empty()
    );
    let novos = sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 2));
    assert_eq!(novos.len(), 1);
    assert_eq!(novos[0].objeto, id_bloco);
    assert!(novos[0].ja_tinha_sido_liberado);
    assert!(
        novos[0]
            .mensagem_barra_status()
            .contains("já tinha sido liberado"),
        "mensagem deve avisar que o bloco já havia sido liberado: {}",
        novos[0].mensagem_barra_status()
    );
}

#[test]
fn isolar_grava_quarentena_b19_com_desfazer_e_ignorar_nao_sugere_de_novo() {
    // Parte A: Isolar grava B19 e entra no desfazer/refazer.
    let (mut sessao, id_bloco, cena, _id_chapa, id_decor) = sessao_com_bloco("Vaso", false);
    let mut contadores = vec![ContadoresObjetoGpu::default(); (id_decor as usize) + 1];
    contadores[id_decor as usize] = ContadoresObjetoGpu {
        invalidas: 100,
        brilho_anomalo: 0,
        tocadas: 500,
    };
    sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 1));
    sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 2));
    assert_eq!(sessao.suspeitos_do_render().len(), 1);

    // Antes de isolar, o projeto NÃO foi alterado!
    assert!(
        sessao
            .projeto()
            .obter(id_bloco)
            .unwrap()
            .quarentena
            .is_none()
    );

    sessao
        .isolar_suspeito_do_render(id_bloco)
        .expect("isolar B19");
    assert!(sessao.suspeitos_do_render().is_empty());
    let q = sessao
        .projeto()
        .obter(id_bloco)
        .unwrap()
        .quarentena
        .as_ref()
        .expect("deve estar em quarentena");
    assert_eq!(q.codigos, vec!["B19".to_owned()]);

    // Desfazer reverte a quarentena; refazer reaplica.
    assert!(sessao.desfazer().is_some());
    assert!(
        sessao
            .projeto()
            .obter(id_bloco)
            .unwrap()
            .quarentena
            .is_none()
    );
    assert!(sessao.refazer().is_some());
    assert_eq!(
        sessao
            .projeto()
            .obter(id_bloco)
            .unwrap()
            .quarentena
            .as_ref()
            .unwrap()
            .codigos,
        vec!["B19".to_owned()]
    );

    // Parte B: Ignorar remove da lista de suspeitos e não sugere de novo nesta sessão.
    let (mut sessao2, id_bloco2, cena2, _id_chapa2, id_decor2) =
        sessao_com_bloco("Escultura", false);
    let mut cont2 = vec![ContadoresObjetoGpu::default(); (id_decor2 as usize) + 1];
    cont2[id_decor2 as usize] = ContadoresObjetoGpu {
        invalidas: 100,
        brilho_anomalo: 0,
        tocadas: 500,
    };
    sessao2.registrar_leitura_fusivel(&cena2, &acumulado(&cont2, 1));
    sessao2.registrar_leitura_fusivel(&cena2, &acumulado(&cont2, 2));
    assert_eq!(sessao2.suspeitos_do_render().len(), 1);

    assert!(sessao2.ignorar_suspeito_do_render(id_bloco2));
    assert!(sessao2.suspeitos_do_render().is_empty());
    assert!(sessao2.objetos_excluidos_pelo_fusivel().is_empty());

    // Mesmo com mais 3 leituras ruins, não sugere de novo nesta sessão.
    for k in 3..6 {
        assert!(
            sessao2
                .registrar_leitura_fusivel(&cena2, &acumulado(&cont2, k))
                .is_empty()
        );
    }
    assert!(sessao2.suspeitos_do_render().is_empty());
}

#[test]
fn exportacao_com_suspeito_nao_resolvido_sai_sem_ele_e_avisa() {
    let (mut sessao, id_bloco, cena, id_chapa, id_decor) = sessao_com_bloco("Lustre", false);
    let mut contadores = vec![ContadoresObjetoGpu::default(); (id_decor as usize) + 1];
    contadores[id_decor as usize] = ContadoresObjetoGpu {
        invalidas: 128,
        brilho_anomalo: 0,
        tocadas: 200,
    };
    sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 1));
    sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 2));

    let (cena_exportacao, aviso) = sessao.preparar_cena_para_exportacao(&cena);
    let aviso = aviso.expect("deve avisar antes de salvar quando há suspeito não resolvido");
    assert!(aviso.contains("Lustre"), "aviso: {aviso}");
    assert!(
        cena_exportacao.objeto_por_id(id_chapa).is_some(),
        "chapa continua na exportação"
    );
    assert!(
        cena_exportacao.objeto_por_id(id_decor).is_none(),
        "bloco suspeito deve ficar fora da cena exportada"
    );

    // Após ignorar, a cena exportada volta a incluir o bloco e não há aviso.
    sessao.ignorar_suspeito_do_render(id_bloco);
    let (cena_depois, aviso_depois) = sessao.preparar_cena_para_exportacao(&cena);
    assert!(aviso_depois.is_none());
    assert!(cena_depois.objeto_por_id(id_decor).is_some());
}

#[test]
fn exportacao_sem_suspeito_e_sem_ponto_tecnico_tira_os_dois_mesmo_com_ids_renumerados() {
    // Os pontos técnicos saem pelo id da cena atual; o suspeito, pela referência. Se o suspeito saísse
    // primeiro (e os ids renumerassem), o ponto de id 3 ficaria e o suspeito, de id 2, já não batia.
    let (mut sessao, _, cena, id_chapa, id_decor) = sessao_com_bloco("Lustre", false);
    let mut contadores = vec![ContadoresObjetoGpu::default(); (id_decor as usize) + 1];
    contadores[id_decor as usize] = ContadoresObjetoGpu {
        invalidas: 128,
        brilho_anomalo: 0,
        tocadas: 200,
    };
    sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 1));
    sessao.registrar_leitura_fusivel(&cena, &acumulado(&contadores, 2));

    let mut com_ponto = cena.clone();
    let id_ponto = com_ponto.adicionar(
        vista3d::ReferenciaObjeto::Ponto {
            ponto: modelo::Id::de_uuid(modelo::Uuid::from_u128(77)),
        },
        "Ponto técnico".into(),
        vista3d::MalhaMundo::caixa_orientada(
            &modelo::Transformacao::identidade(),
            10.0,
            10.0,
            10.0,
            [1, 2, 3, 255],
        ),
    );
    let (cena_exportacao, _) = sessao.preparar_cena_para_exportacao(&com_ponto);
    assert!(cena_exportacao.objeto_por_id(id_decor).is_none());
    assert!(
        cena_exportacao
            .objetos
            .iter()
            .all(|o| !matches!(o.referencia, vista3d::ReferenciaObjeto::Ponto { .. }))
    );
    assert_eq!(cena_exportacao.objetos.len(), 1, "só a chapa fica");
    assert!(cena_exportacao.objeto_por_id(id_chapa).is_some());
    assert!(id_ponto > id_decor);
}

#[test]
fn codigo_b19_tem_textos_em_portugues() {
    assert_eq!(Codigo::B19.rotulo(), "B19");
    assert!(Codigo::TODOS.contains(&Codigo::B19));
    let achado = Achado {
        codigo: Codigo::B19,
        gravidade: Gravidade::Grave,
        parte: None,
        quantidade: 1,
        medida: None,
        correcao: Correcao::Nenhuma,
        dados_extras: None,
    };
    let t = inspecao::textos(&achado);
    assert!(!t.o_que_e.is_empty());
    assert!(!t.o_que_acontece.is_empty());
    assert!(!t.o_que_fazer.is_empty());
}
