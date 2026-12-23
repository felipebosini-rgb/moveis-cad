//! Testes de aceitação do D5 (modelo): `Ponto`, `DetalheDaEsquadria`, validação,
//! remoção em cascata, desfazer/refazer e ida e volta em JSON.

use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, DetalheDaEsquadria, Fase, LadoReferencia, Nivel,
    Parede, Ponto, PontoPlanta, Projeto, TipoAbertura, TipoDeFolha, TipoDePonto,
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
