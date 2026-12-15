//! Testes dos objetos de obra A (D4): Laje, Cobertura, Escada/Rampa, `nivel_de_cima`,
//! validações, cálculos puros, ida e volta de JSON e desfazer/refazer.

use modelo::{
    Agua, AvisoEscada, CaminhoDaEscada, Cobertura, Erro, Escada, Fase, Historico, Id, Laje, Nivel,
    PontoPlanta, Projeto, TipoDeEscada, calcular_escada,
};

fn retangulo(largura: f64, profundidade: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(largura, 0.0),
        PontoPlanta::novo(largura, profundidade),
        PontoPlanta::novo(0.0, profundidade),
    ]
}

fn projeto_dois_niveis() -> (Projeto, Id<Nivel>, Id<Nivel>) {
    let mut p = Projeto::novo("Casa D4");
    let (terreo, superior) = p
        .transacao("criar níveis", |tx| {
            let t = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2880.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let s = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 2880.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            Ok((t, s))
        })
        .unwrap()
        .0;
    (p, terreo, superior)
}

#[test]
fn nivel_de_cima_ordena_por_elevacao() {
    let mut p = Projeto::novo("Prédio");
    let (sub, terreo, sup) = p
        .transacao("níveis", |tx| {
            let sup = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 3000.0,
                pe_direito: 2800.0,
                ordem: 2,
                etiquetas: vec![],
            });
            let sub = tx.inserir(Nivel {
                nome: "Subsolo".into(),
                elevacao: -2800.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 1,
                etiquetas: vec![],
            });
            Ok((sub, terreo, sup))
        })
        .unwrap()
        .0;

    assert_eq!(p.nivel_de_cima(sub), Some(terreo));
    assert_eq!(p.nivel_de_cima(terreo), Some(sup));
    assert_eq!(p.nivel_de_cima(sup), None);
}

#[test]
fn validacao_laje_limites_exatos() {
    let (mut p, terreo, _) = projeto_dois_niveis();

    // A9 (PR 4): a faixa de 80 a 400 mm vale na criação (`inserir_laje`), com os limites exatos.
    for (esp, aceita) in [(79.9, false), (80.0, true), (400.0, true), (400.1, false)] {
        let resultado = p.transacao("laje na faixa", |tx| {
            tx.inserir_laje(Laje {
                nome: String::new(),
                nivel: terreo,
                ambiente: None,
                material: None,
                contorno: retangulo(5000.0, 4000.0),
                aberturas: vec![],
                elevacao_topo: 0.0,
                espessura: esp,
                fase: Fase::Existente,
                etiquetas: vec![],
            })
        });
        assert_eq!(resultado.is_ok(), aceita, "espessura {esp}");
    }

    // Espessura não positiva (zero ou negativa)
    for esp in [0.0, -10.0] {
        let erro = p
            .transacao("laje inválida", |tx| {
                tx.inserir(Laje {
                    nome: String::new(),
                    nivel: terreo,
                    ambiente: None,
                    material: None,
                    contorno: retangulo(5000.0, 4000.0),
                    aberturas: vec![],
                    elevacao_topo: 0.0,
                    espessura: esp,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
                Ok(())
            })
            .unwrap_err();
        assert!(matches!(erro, Erro::NumeroNaoPositivo { ref campo, .. } if campo == "espessura"));
    }

    // Elevação do topo não finita
    let erro = p
        .transacao("topo NaN", |tx| {
            tx.inserir(Laje {
                nome: String::new(),
                nivel: terreo,
                ambiente: None,
                material: None,
                contorno: retangulo(5000.0, 4000.0),
                aberturas: vec![],
                elevacao_topo: f64::NAN,
                espessura: 120.0,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::NumeroInvalido { ref campo, .. } if campo == "elevacao_topo"));
}

#[test]
fn validacao_cobertura_e_calculo_aguas() {
    let (mut p, _, superior) = projeto_dois_niveis();

    let id = p
        .transacao("cobertura 2 águas", |tx| {
            Ok(tx.inserir(Cobertura {
                nivel: superior,
                contorno: retangulo(10_000.0, 6_000.0),
                aguas: vec![
                    Agua {
                        aresta_baixa: (0, 1),
                        caimento: Some(30.0),
                    },
                    Agua {
                        aresta_baixa: (2, 3),
                        caimento: None,
                    },
                ],
                beiral: 600.0,
                platibanda: Some(1000.0),
                material: None,
                acabamento: "Telha cerâmica".into(),
                fase: Fase::Construir,
                etiquetas: vec![],
            }))
        })
        .unwrap()
        .0;

    let cob = p.obter(id).unwrap();
    // Duas arestas opostas num retângulo de 6000 mm -> cumeeira a 3000 mm -> 30% = 900 mm.
    assert!((cob.altura_da_agua(0).unwrap() - 900.0).abs() < 1e-6);
    assert_eq!(cob.altura_da_agua(1), None);
    assert_eq!(cob.aguas_a_definir(), vec![1]);

    // Beiral fora da faixa (> 2000)
    let erro = p
        .transacao("beiral inválido", |tx| {
            tx.alterar(id, |c| c.beiral = 2001.0)
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::ForaDaFaixa { ref campo, .. } if campo == "beiral"));

    // Platibanda fora da faixa (< 100 e > 3000)
    for plat in [99.0, 3001.0] {
        let erro = p
            .transacao("platibanda inválida", |tx| {
                tx.alterar(id, |c| c.platibanda = Some(plat))
            })
            .unwrap_err();
        assert!(matches!(erro, Erro::ForaDaFaixa { ref campo, .. } if campo == "platibanda"));
    }

    // Aresta não consecutiva
    let erro = p
        .transacao("aresta não consecutiva", |tx| {
            tx.alterar(id, |c| c.aguas[0].aresta_baixa = (0, 2))
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::ArestaDeAguaInvalida { .. }));

    // Caimento fora da faixa (< 5 e > 100)
    for caim in [4.9, 100.1] {
        let erro = p
            .transacao("caimento inválido", |tx| {
                tx.alterar(id, |c| c.aguas[0].caimento = Some(caim))
            })
            .unwrap_err();
        assert!(
            matches!(erro, Erro::ForaDaFaixa { ref campo, .. } if campo == "aguas[0].caimento")
        );
    }
}

#[test]
fn validacao_escada_e_avisos_nos_limites_exatos() {
    let (mut p, terreo, superior) = projeto_dois_niveis();

    // Níveis iguais
    let erro = p
        .transacao("níveis iguais", |tx| {
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: terreo,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(4200.0, 0.0),
                },
                largura: 1000.0,
                degraus: 16,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::NiveisDaEscadaInvalidos { .. }));

    // Chegada abaixo da saída
    let erro = p
        .transacao("invertida", |tx| {
            tx.inserir(Escada {
                nivel_saida: superior,
                nivel_chegada: terreo,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(4200.0, 0.0),
                },
                largura: 1000.0,
                degraus: 16,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::NiveisDaEscadaInvalidos { .. }));

    // Largura e degraus fora da faixa
    for (larg, deg, campo_esp) in [
        (599.0, 16, "largura"),
        (5001.0, 16, "largura"),
        (1000.0, 1, "degraus"),
        (1000.0, 61, "degraus"),
    ] {
        let erro = p
            .transacao("escada inválida", |tx| {
                tx.inserir(Escada {
                    nivel_saida: terreo,
                    nivel_chegada: superior,
                    caminho: CaminhoDaEscada::Reta {
                        inicio: PontoPlanta::novo(0.0, 0.0),
                        fim: PontoPlanta::novo(4200.0, 0.0),
                    },
                    largura: larg,
                    degraus: deg,
                    tipo: TipoDeEscada::Escada,
                    fase: Fase::Construir,
                    etiquetas: vec![],
                });
                Ok(())
            })
            .unwrap_err();
        assert!(matches!(erro, Erro::ForaDaFaixa { ref campo, .. } if campo == campo_esp));
    }

    // Patamar fora da faixa em EmL
    let erro = p
        .transacao("patamar inválido", |tx| {
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::EmL {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    canto: PontoPlanta::novo(3000.0, 0.0),
                    fim: PontoPlanta::novo(3000.0, 3000.0),
                    patamar: 500.0,
                },
                largura: 1000.0,
                degraus: 16,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::ForaDaFaixa { ref campo, .. } if campo == "caminho.patamar"));

    // --- Limites exatos dos avisos de cálculo ---
    let base_escada = |comprimento: f64, degraus: u32, tipo: TipoDeEscada| Escada {
        nivel_saida: terreo,
        nivel_chegada: superior,
        caminho: CaminhoDaEscada::Reta {
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(comprimento, 0.0),
        },
        largura: 1000.0,
        degraus,
        tipo,
        fase: Fase::Construir,
        etiquetas: vec![],
    };

    // Espelho = 180.0 mm exato (2880/16), piso = 280.0 mm exato (4200/15) -> Blondel = 640.0 mm -> 0 avisos
    let c_ok = calcular_escada(&base_escada(4200.0, 16, TipoDeEscada::Escada), 0.0, 2880.0);
    assert!(
        c_ok.avisos.is_empty(),
        "esperava sem avisos: {:?}",
        c_ok.avisos
    );

    // Blondel exatamente 630.0 (espelho=175, piso=280 -> 2*175+280=630) -> sem aviso
    let c_630 = calcular_escada(&base_escada(4200.0, 16, TipoDeEscada::Escada), 0.0, 2800.0);
    assert!(c_630.avisos.is_empty());

    // Blondel exatamente 650.0 (espelho=175, piso=300 -> 2*175+300=650) -> sem aviso
    let c_650 = calcular_escada(&base_escada(4500.0, 16, TipoDeEscada::Escada), 0.0, 2800.0);
    assert!(c_650.avisos.is_empty());

    // Blondel abaixo de 630 (espelho=170, piso=280 -> 620) -> BlondelForaDaFaixa
    let c_baixo = calcular_escada(&base_escada(4200.0, 16, TipoDeEscada::Escada), 0.0, 2720.0);
    assert!(
        c_baixo
            .avisos
            .iter()
            .any(|a| matches!(a, AvisoEscada::BlondelForaDaFaixa { .. }))
    );

    // Blondel acima de 650 (espelho=180, piso=300 -> 660) -> BlondelForaDaFaixa
    let c_alto = calcular_escada(&base_escada(4500.0, 16, TipoDeEscada::Escada), 0.0, 2880.0);
    assert!(
        c_alto
            .avisos
            .iter()
            .any(|a| matches!(a, AvisoEscada::BlondelForaDaFaixa { .. }))
    );

    // Espelho acima de 180 mm (181 mm)
    let c_esp = calcular_escada(&base_escada(4200.0, 16, TipoDeEscada::Escada), 0.0, 2896.0);
    assert!(
        c_esp
            .avisos
            .iter()
            .any(|a| matches!(a, AvisoEscada::EspelhoAlto { .. }))
    );

    // Piso abaixo de 280 mm (279 mm)
    let c_piso = calcular_escada(&base_escada(4185.0, 16, TipoDeEscada::Escada), 0.0, 2880.0);
    assert!(
        c_piso
            .avisos
            .iter()
            .any(|a| matches!(a, AvisoEscada::PisoCurto { .. }))
    );

    // Rampa exatamente 8,33% (desnível 833 mm em 10000 mm) -> sem aviso; 8,34% -> RampaIngreme
    let r_ok = calcular_escada(&base_escada(10_000.0, 2, TipoDeEscada::Rampa), 0.0, 833.0);
    assert!(r_ok.avisos.is_empty());
    assert_eq!(r_ok.espelho, None);
    assert_eq!(r_ok.piso, None);

    let r_ingreme = calcular_escada(&base_escada(10_000.0, 2, TipoDeEscada::Rampa), 0.0, 834.0);
    assert!(
        r_ingreme
            .avisos
            .iter()
            .any(|a| matches!(a, AvisoEscada::RampaIngreme { .. }))
    );
}

#[test]
fn desfazer_refazer_e_ida_e_volta_json_byte_a_byte() {
    let (mut p, terreo, superior) = projeto_dois_niveis();
    let mut hist = Historico::novo(modelo::LIMITE_PADRAO);

    // Inserir os três tipos
    let ((id_laje, id_cob, id_esc), reg_ins) = p
        .transacao("inserir objetos de obra", |tx| {
            let l = tx.inserir(Laje {
                nome: String::new(),
                nivel: terreo,
                ambiente: None,
                material: None,
                contorno: retangulo(8000.0, 6000.0),
                aberturas: vec![],
                elevacao_topo: 2880.0,
                espessura: 150.0,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            let c = tx.inserir(Cobertura {
                nivel: superior,
                contorno: retangulo(8000.0, 6000.0),
                aguas: vec![
                    Agua {
                        aresta_baixa: (0, 1),
                        caimento: Some(30.0),
                    },
                    Agua {
                        aresta_baixa: (2, 3),
                        caimento: Some(30.0),
                    },
                ],
                beiral: 500.0,
                platibanda: None,
                material: None,
                acabamento: "Telha metálica".into(),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            let e = tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(1000.0, 1000.0),
                    fim: PontoPlanta::novo(5200.0, 1000.0),
                },
                largura: 1000.0,
                degraus: 16,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok((l, c, e))
        })
        .unwrap();
    hist.registrar(reg_ins);

    // Ida e volta do JSON igual byte a byte
    let json1 = serde_json::to_string(&p).unwrap();
    let p_lido: Projeto = serde_json::from_str(&json1).unwrap();
    let json2 = serde_json::to_string(&p_lido).unwrap();
    assert_eq!(json1, json2);

    // Alterar os três
    let ((), reg_alt) = p
        .transacao("alterar objetos de obra", |tx| {
            tx.alterar(id_laje, |l| l.espessura = 200.0)?;
            tx.alterar(id_cob, |c| c.beiral = 800.0)?;
            tx.alterar(id_esc, |e| e.largura = 1200.0)?;
            Ok(())
        })
        .unwrap();
    hist.registrar(reg_alt);

    // Apagar os três
    let ((), reg_rem) = p
        .transacao("apagar objetos de obra", |tx| {
            tx.remover(id_laje)?;
            tx.remover(id_cob)?;
            tx.remover(id_esc)?;
            Ok(())
        })
        .unwrap();
    hist.registrar(reg_rem);
    assert!(p.lajes().is_empty());
    assert!(p.coberturas().is_empty());
    assert!(p.escadas().is_empty());

    // Desfazer apagar -> volta com valores alterados
    hist.desfazer(&mut p).unwrap();
    assert_eq!(p.obter(id_laje).unwrap().espessura, 200.0);
    assert_eq!(p.obter(id_cob).unwrap().beiral, 800.0);
    assert_eq!(p.obter(id_esc).unwrap().largura, 1200.0);

    // Desfazer alterar -> volta com valores originais
    hist.desfazer(&mut p).unwrap();
    assert_eq!(p.obter(id_laje).unwrap().espessura, 150.0);
    assert_eq!(p.obter(id_cob).unwrap().beiral, 500.0);
    assert_eq!(p.obter(id_esc).unwrap().largura, 1000.0);

    // Desfazer inserir -> tabelas vazias
    hist.desfazer(&mut p).unwrap();
    assert!(p.lajes().is_empty());

    // Refazer inserir + alterar
    hist.refazer(&mut p).unwrap();
    hist.refazer(&mut p).unwrap();
    assert_eq!(p.obter(id_laje).unwrap().espessura, 200.0);
    assert_eq!(p.obter(id_cob).unwrap().beiral, 800.0);
    assert_eq!(p.obter(id_esc).unwrap().largura, 1200.0);
}
