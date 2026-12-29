//! Testes de aceitação do D5 (modelo): `Ponto`, `DetalheDaEsquadria`, validação,
//! remoção em cascata, desfazer/refazer e ida e volta em JSON.

use std::collections::HashSet;

use modelo::{
    Abertura, Ambiente, ApoioDoPonto, CaminhoDoCano, Comodo, DetalheDaEsquadria, Erro, Fase,
    LadoReferencia, Nivel, Parede, Ponto, PontoPlanta, Projeto, SentidoDoCano, TipoAbertura,
    TipoDeFolha, TipoDePonto, TrechoDoCano, motivo_de_cano_invalido,
};

fn projeto_base() -> (
    Projeto,
    modelo::Id<Nivel>,
    modelo::Id<Ambiente>,
    modelo::Id<Parede>,
    modelo::Id<Comodo>,
) {
    let mut p = Projeto::novo("Cozinha D5");
    let mut ids = None;
    p.transacao("d5", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".to_owned(),
            elevacao: 0.0,
            pe_direito: 2700.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Cozinha".to_owned(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: vec![],
            codigo: 1,
        });
        let parede = tx.inserir(Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(4000.0, 0.0),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Esquerdo,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Construir,
            etiquetas: vec![],
        });
        let comodo = tx.inserir(Comodo {
            nome: "Cozinha".to_owned(),
            nivel,
            ambiente: Some(amb),
            contorno: vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(4000.0, 0.0),
                PontoPlanta::novo(4000.0, 3000.0),
                PontoPlanta::novo(0.0, 3000.0),
            ],
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        ids = Some((nivel, amb, parede, comodo));
        Ok::<_, modelo::Erro>(())
    })
    .unwrap();
    let (nivel, amb, parede, comodo) = ids.unwrap();
    (p, nivel, amb, parede, comodo)
}

#[test]
fn validacao_ponto_em_parede_forro_e_piso() {
    let (mut p, _nivel, _amb, parede, comodo) = projeto_base();

    // Ponto válido na parede com altura None (A DEFINIR) e outro com altura definida.
    p.transacao("d5", |tx| {
        tx.inserir(Ponto {
            tipo: TipoDePonto::TomadaBaixa,
            apoio: ApoioDoPonto::Parede {
                parede,
                posicao: 1200.0,
                lado_referencia: true,
            },
            altura: Some(300.0),
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: Some("C1".to_owned()),
            observacao: "20A".to_owned(),
            fase: Fase::Construir,
            etiquetas: vec![],
        });
        tx.inserir(Ponto {
            tipo: TipoDePonto::AguaFria,
            apoio: ApoioDoPonto::Parede {
                parede,
                posicao: 2500.0,
                lado_referencia: true,
            },
            altura: None,
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        });
        tx.inserir(Ponto {
            tipo: TipoDePonto::LuzDeTeto,
            apoio: ApoioDoPonto::Forro {
                comodo,
                ponto: PontoPlanta::novo(2000.0, 1500.0),
            },
            altura: Some(2700.0),
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: Some("IL1".to_owned()),
            observacao: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        });
        tx.inserir(Ponto {
            tipo: TipoDePonto::Ralo,
            apoio: ApoioDoPonto::Piso {
                comodo,
                ponto: PontoPlanta::novo(500.0, 500.0),
            },
            altura: Some(0.0),
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        });
        Ok::<_, modelo::Erro>(())
    })
    .unwrap();
    assert_eq!(p.pontos().len(), 4);

    // Recusa posição fora da parede.
    assert!(
        p.transacao("d5", |tx| {
            tx.inserir(Ponto {
                tipo: TipoDePonto::TomadaMedia,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao: 4500.0,
                    lado_referencia: true,
                },
                altura: Some(1100.0),
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok::<_, modelo::Erro>(())
        })
        .is_err()
    );

    // Recusa ponto no forro fora do contorno do cômodo.
    assert!(
        p.transacao("d5", |tx| {
            tx.inserir(Ponto {
                tipo: TipoDePonto::LuzDeTeto,
                apoio: ApoioDoPonto::Forro {
                    comodo,
                    ponto: PontoPlanta::novo(4500.0, 1500.0),
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok::<_, modelo::Erro>(())
        })
        .is_err()
    );

    // Recusa altura acima do pé-direito.
    assert!(
        p.transacao("d5", |tx| {
            tx.inserir(Ponto {
                tipo: TipoDePonto::TomadaAlta,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao: 500.0,
                    lado_referencia: true,
                },
                altura: Some(2900.0),
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok::<_, modelo::Erro>(())
        })
        .is_err()
    );
}

#[test]
fn validacao_detalhe_da_esquadria() {
    let (mut p, _nivel, _amb, parede, _comodo) = projeto_base();

    // Válido com folhas=2 e codigo="J10".
    p.transacao("d5", |tx| {
        tx.inserir(Abertura {
            parede,
            tipo: TipoAbertura::Janela,
            posicao: 1000.0,
            largura: 1200.0,
            altura: 1000.0,
            peitoril: 1100.0,
            sentido: None,
            detalhe: Some(DetalheDaEsquadria {
                folha: TipoDeFolha::Correr,
                folhas: 2,
                material: None,
                acabamento: "Alumínio preto".to_owned(),
                codigo: Some("J10".to_owned()),
            }),
            fase: Fase::Construir,
            etiquetas: vec![],
        });
        Ok::<_, modelo::Erro>(())
    })
    .unwrap();

    // Recusa folhas = 0 e folhas = 9.
    for invalido in [0u8, 9u8] {
        assert!(
            p.transacao("d5", |tx| {
                tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Janela,
                    posicao: 500.0,
                    largura: 1000.0,
                    altura: 1000.0,
                    peitoril: 1100.0,
                    sentido: None,
                    detalhe: Some(DetalheDaEsquadria {
                        folha: TipoDeFolha::Giro,
                        folhas: invalido,
                        material: None,
                        acabamento: String::new(),
                        codigo: None,
                    }),
                    fase: Fase::Construir,
                    etiquetas: vec![],
                });
                Ok::<_, modelo::Erro>(())
            })
            .is_err()
        );
    }

    // Recusa código com mais de 10 caracteres.
    assert!(
        p.transacao("d5", |tx| {
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Porta,
                posicao: 100.0,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Giro,
                    folhas: 1,
                    material: None,
                    acabamento: String::new(),
                    codigo: Some("CODIGO12345".to_owned()),
                }),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok::<_, modelo::Erro>(())
        })
        .is_err()
    );
}

#[test]
fn remocao_em_cascata_e_desfazer_refazer_e_json() {
    let (mut p, _nivel, _amb, parede, comodo) = projeto_base();
    let reg_insercao = p
        .transacao("d5", |tx| {
            tx.inserir(Ponto {
                tipo: TipoDePonto::TomadaMedia,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao: 1000.0,
                    lado_referencia: true,
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: "Bancada".to_owned(),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            tx.inserir(Ponto {
                tipo: TipoDePonto::LuzDeTeto,
                apoio: ApoioDoPonto::Forro {
                    comodo,
                    ponto: PontoPlanta::novo(2000.0, 1500.0),
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok::<_, modelo::Erro>(())
        })
        .unwrap();

    // Ida e volta em JSON byte a byte.
    let json1 = serde_json::to_string_pretty(&p).unwrap();
    let p2: Projeto = serde_json::from_str(&json1).unwrap();
    let json2 = serde_json::to_string_pretty(&p2).unwrap();
    assert_eq!(json1, json2);
    assert_eq!(p, p2);

    // Remover parede em cascata apaga o ponto na parede.
    let reg_del_parede = p
        .transacao("d5", |tx| tx.remover_parede_em_cascata(parede))
        .unwrap();
    assert_eq!(p.paredes().len(), 0);
    assert_eq!(p.pontos().len(), 1);

    // Remover cômodo em cascata apaga o ponto no forro.
    let reg_del_comodo = p
        .transacao("d5", |tx| tx.remover_comodo_em_cascata(comodo))
        .unwrap();
    assert_eq!(p.comodos().len(), 0);
    assert_eq!(p.pontos().len(), 0);

    // Desfazer traz tudo de volta.
    p.aplicar(&reg_del_comodo.1.inverso()).unwrap();
    p.aplicar(&reg_del_parede.1.inverso()).unwrap();
    assert_eq!(p.pontos().len(), 2);

    // Desfazer inserção remove os pontos.
    p.aplicar(&reg_insercao.1.inverso()).unwrap();
    assert_eq!(p.pontos().len(), 0);

    // Refazer recoloca os pontos.
    p.aplicar(&reg_insercao.1).unwrap();
    assert_eq!(p.pontos().len(), 2);
}

// ---- Registros e caminho da tubulação (Q1a) ----

fn trecho(sentido: SentidoDoCano, comprimento: Option<f64>) -> TrechoDoCano {
    TrechoDoCano {
        sentido,
        comprimento,
    }
}

fn caminho(trechos: Vec<TrechoDoCano>) -> CaminhoDoCano {
    CaminhoDoCano { trechos }
}

/// Um caminho de dois trechos: `primeiro` com `medida` e, depois, `segundo` até a borda.
fn dois_trechos(primeiro: SentidoDoCano, medida: f64, segundo: SentidoDoCano) -> CaminhoDoCano {
    caminho(vec![trecho(primeiro, Some(medida)), trecho(segundo, None)])
}

fn ponto_de_parede(parede: modelo::Id<Parede>, cano: Vec<CaminhoDoCano>) -> Ponto {
    Ponto {
        tipo: TipoDePonto::TomadaBaixa,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao: 1200.0,
            lado_referencia: true,
        },
        altura: Some(300.0),
        cano,
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

#[test]
fn registros_tem_sigla_nome_e_siglas_todas_diferentes() {
    assert_eq!(TipoDePonto::RegistroDeAgua.sigla(), "RA");
    assert_eq!(TipoDePonto::RegistroDeGas.sigla(), "RG");
    assert_eq!(TipoDePonto::RegistroDeAgua.nome(), "Registro de água");
    assert_eq!(TipoDePonto::RegistroDeGas.nome(), "Registro de gás");

    let todos = [
        TipoDePonto::TomadaBaixa,
        TipoDePonto::TomadaMedia,
        TipoDePonto::TomadaAlta,
        TipoDePonto::TomadaDeUsoEspecifico,
        TipoDePonto::Interruptor,
        TipoDePonto::InterruptorParalelo,
        TipoDePonto::LuzDeTeto,
        TipoDePonto::LuzDeParede,
        TipoDePonto::Arandela,
        TipoDePonto::AguaFria,
        TipoDePonto::AguaQuente,
        TipoDePonto::Esgoto,
        TipoDePonto::Ralo,
        TipoDePonto::Gas,
        TipoDePonto::ArCondicionado,
        TipoDePonto::Dados,
        TipoDePonto::Tv,
        TipoDePonto::RegistroDeAgua,
        TipoDePonto::RegistroDeGas,
    ];
    assert_eq!(todos.len(), 19);
    let siglas: HashSet<&str> = todos.iter().map(|t| t.sigla()).collect();
    assert_eq!(siglas.len(), 19, "as 19 siglas têm de ser diferentes");
}

#[test]
fn sentido_em_pe_so_para_cima_e_baixo() {
    assert!(SentidoDoCano::Cima.em_pe());
    assert!(SentidoDoCano::Baixo.em_pe());
    assert!(!SentidoDoCano::Inicio.em_pe());
    assert!(!SentidoDoCano::Fim.em_pe());
}

#[test]
fn cano_exemplo_serializa_exatamente_e_le_igual() {
    let cano = vec![caminho(vec![
        trecho(SentidoDoCano::Cima, Some(500.0)),
        trecho(SentidoDoCano::Inicio, Some(800.0)),
        trecho(SentidoDoCano::Cima, None),
    ])];
    let (_, _, _, parede, _) = projeto_base();
    let ponto = ponto_de_parede(parede, cano);
    assert!(motivo_de_cano_invalido(&ponto.cano).is_none());

    let json = serde_json::to_string(&ponto).unwrap();
    assert!(
        json.contains(
            r#""cano":[{"trechos":[{"sentido":"cima","comprimento":500.0},{"sentido":"inicio","comprimento":800.0},{"sentido":"cima"}]}]"#
        ),
        "forma gravada: {json}"
    );
    let lido: Ponto = serde_json::from_str(&json).unwrap();
    assert_eq!(lido, ponto);
}

#[test]
fn ponto_sem_cano_nao_grava_a_chave_e_ponto_antigo_le_como_lista_vazia() {
    let (_, _, _, parede, _) = projeto_base();
    let ponto = ponto_de_parede(parede, Vec::new());
    let json = serde_json::to_string(&ponto).unwrap();
    assert!(!json.contains("\"cano\""), "sem cano, sem chave: {json}");

    // JSON de ponto anterior ao campo: lê como lista vazia.
    let antigo: Ponto = serde_json::from_str(&json).unwrap();
    assert!(antigo.cano.is_empty());
}

#[test]
fn cano_aceitos() {
    // Um caminho só, de um trecho.
    assert!(motivo_de_cano_invalido(&[caminho(vec![trecho(SentidoDoCano::Cima, None)])]).is_none());
    // Dois caminhos de lados diferentes.
    assert!(
        motivo_de_cano_invalido(&[
            caminho(vec![trecho(SentidoDoCano::Cima, None)]),
            caminho(vec![trecho(SentidoDoCano::Baixo, None)]),
        ])
        .is_none()
    );
    // Cinco trechos, quatro curvas.
    assert!(
        motivo_de_cano_invalido(&[caminho(vec![
            trecho(SentidoDoCano::Cima, Some(100.0)),
            trecho(SentidoDoCano::Inicio, Some(100.0)),
            trecho(SentidoDoCano::Baixo, Some(100.0)),
            trecho(SentidoDoCano::Fim, Some(100.0)),
            trecho(SentidoDoCano::Cima, None),
        ])])
        .is_none()
    );
    // Medidas nos limites: 1 mm e 100000 mm.
    assert!(
        motivo_de_cano_invalido(&[dois_trechos(
            SentidoDoCano::Cima,
            1.0,
            SentidoDoCano::Inicio
        )])
        .is_none()
    );
    assert!(
        motivo_de_cano_invalido(&[dois_trechos(
            SentidoDoCano::Cima,
            100_000.0,
            SentidoDoCano::Inicio
        )])
        .is_none()
    );
    // Trecho do meio sem medida (antes de uma curva).
    assert!(
        motivo_de_cano_invalido(&[caminho(vec![
            trecho(SentidoDoCano::Cima, Some(500.0)),
            trecho(SentidoDoCano::Inicio, None),
            trecho(SentidoDoCano::Baixo, Some(300.0)),
            trecho(SentidoDoCano::Fim, None),
        ])])
        .is_none()
    );
    // Lista vazia: nenhum caminho, nenhum motivo.
    assert!(motivo_de_cano_invalido(&[]).is_none());
}

#[test]
fn cano_recusados_com_o_motivo_exato() {
    let vazio = "o caminho da tubulação está vazio";
    let seis = "o caminho da tubulação aceita até 4 curvas";
    let curva = "a curva da tubulação só vira para o lado";
    let ultimo = "o último trecho da tubulação vai até a borda e não tem medida";
    let medida = "a medida da tubulação vai de 1 a 100000 mm";
    let lado = "só um caminho da tubulação sai de cada lado";

    assert_eq!(motivo_de_cano_invalido(&[caminho(vec![])]), Some(vazio));

    let seis_trechos = caminho(vec![
        trecho(SentidoDoCano::Cima, Some(100.0)),
        trecho(SentidoDoCano::Inicio, Some(100.0)),
        trecho(SentidoDoCano::Baixo, Some(100.0)),
        trecho(SentidoDoCano::Fim, Some(100.0)),
        trecho(SentidoDoCano::Cima, Some(100.0)),
        trecho(SentidoDoCano::Inicio, None),
    ]);
    assert_eq!(motivo_de_cano_invalido(&[seis_trechos]), Some(seis));

    assert_eq!(
        motivo_de_cano_invalido(&[dois_trechos(
            SentidoDoCano::Cima,
            500.0,
            SentidoDoCano::Cima
        )]),
        Some(curva)
    );
    assert_eq!(
        motivo_de_cano_invalido(&[dois_trechos(
            SentidoDoCano::Cima,
            500.0,
            SentidoDoCano::Baixo
        )]),
        Some(curva)
    );
    assert_eq!(
        motivo_de_cano_invalido(&[dois_trechos(
            SentidoDoCano::Inicio,
            500.0,
            SentidoDoCano::Fim
        )]),
        Some(curva)
    );

    assert_eq!(
        motivo_de_cano_invalido(&[caminho(vec![trecho(SentidoDoCano::Cima, Some(500.0))])]),
        Some(ultimo)
    );

    for ruim in [0.0, 0.5, -1.0, 100_000.5, f64::NAN, f64::INFINITY] {
        assert_eq!(
            motivo_de_cano_invalido(&[dois_trechos(
                SentidoDoCano::Cima,
                ruim,
                SentidoDoCano::Inicio
            )]),
            Some(medida),
            "medida {ruim} deve ser recusada"
        );
    }

    assert_eq!(
        motivo_de_cano_invalido(&[
            caminho(vec![trecho(SentidoDoCano::Cima, None)]),
            caminho(vec![trecho(SentidoDoCano::Cima, None)]),
        ]),
        Some(lado)
    );
}

#[test]
fn cano_em_forro_e_piso_e_recusado_e_cano_valido_em_parede_e_aceito() {
    let (mut p, _nivel, _amb, parede, comodo) = projeto_base();
    let com_cano = vec![dois_trechos(
        SentidoDoCano::Cima,
        500.0,
        SentidoDoCano::Inicio,
    )];

    // Forro: a tubulação só existe na parede.
    let forro = Ponto {
        tipo: TipoDePonto::LuzDeTeto,
        apoio: ApoioDoPonto::Forro {
            comodo,
            ponto: PontoPlanta::novo(2000.0, 1500.0),
        },
        altura: Some(2700.0),
        cano: com_cano.clone(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let erro = p
        .transacao("d5", |tx| {
            tx.inserir(forro);
            Ok::<_, Erro>(())
        })
        .unwrap_err();
    match erro {
        Erro::TextoInvalido { campo, motivo, .. } => {
            assert_eq!(campo, "cano");
            assert_eq!(motivo, "só ponto de parede tem caminho da tubulação");
        }
        outro => panic!("erro inesperado: {outro:?}"),
    }

    // Piso: a mesma recusa.
    let piso = Ponto {
        tipo: TipoDePonto::Ralo,
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta::novo(500.0, 500.0),
        },
        altura: Some(0.0),
        cano: com_cano,
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let erro = p
        .transacao("d5", |tx| {
            tx.inserir(piso);
            Ok::<_, Erro>(())
        })
        .unwrap_err();
    assert!(matches!(
        erro,
        Erro::TextoInvalido { ref campo, motivo, .. }
            if campo == "cano" && motivo == "só ponto de parede tem caminho da tubulação"
    ));

    // Parede: caminho que passa da parede (4000 mm) não é recusado.
    let longo = vec![dois_trechos(
        SentidoDoCano::Cima,
        99_000.0,
        SentidoDoCano::Inicio,
    )];
    p.transacao("d5", |tx| {
        tx.inserir(ponto_de_parede(parede, longo));
        Ok::<_, Erro>(())
    })
    .expect("caminho longo em parede é aceito");

    // Parede com caminho inválido: a validação devolve o motivo com o campo "cano".
    let ruim = vec![caminho(vec![trecho(SentidoDoCano::Cima, Some(500.0))])];
    let erro = p
        .transacao("d5", |tx| {
            tx.inserir(ponto_de_parede(parede, ruim));
            Ok::<_, Erro>(())
        })
        .unwrap_err();
    assert!(matches!(
        erro,
        Erro::TextoInvalido { ref campo, motivo, .. }
            if campo == "cano" && motivo == "o último trecho da tubulação vai até a borda e não tem medida"
    ));
}
