//! O exemplo completo do formato: o [`exemplo`](super::exemplo) mais objetos que fazem
//! aparecer no JSON **toda variante gravável de todo enum** (conferido pelo teste
//! `formato_v3::exemplo_v3_tem_todas_as_variantes`). É o que fica gravado em
//! `tests/dados/projeto-v3.json`.

use modelo::*;

use super::*;

pub const PAREDE_CENTRO: u128 = 100;
pub const PAREDE_DIREITA: u128 = 101;
pub const PORTA_DA_COZINHA: u128 = 102;
pub const VAO_DA_COZINHA: u128 = 103;
pub const MALHA_X: u128 = 104;
pub const MALHA_Y: u128 = 105;
pub const CENA_ORTOGONAL: u128 = 106;
pub const AEREO: u128 = 110;
pub const TORRE: u128 = 120;
pub const PIA: u128 = 125;
pub const LIVRE: u128 = 130;
pub const CHAPA_LIVRE: u128 = 131;
pub const CORREDICA_MANUAL: u128 = 132;
pub const AVISO_DO_AEREO: u128 = 140;
pub const NIVEL_SUBSOLO: u128 = 160;
pub const COMODO_ADEGA: u128 = 161;
pub const PISO_DA_ADEGA: u128 = 162;
pub const PISO_DEMOLIR: u128 = 163;
pub const FORRO_DA_ADEGA: u128 = 164;
pub const FORRO_REGIAO: u128 = 165;

fn papel_nota(no: u32, papel: Papel) -> Ajuste {
    Ajuste {
        alvo: Alvo::Chapa(Chave::nova(no, papel, 0)),
        mudanca: Mudanca::Nota("conferir na obra".into()),
    }
}

fn ferragem_nota(tipo: TipoFerragem) -> Ajuste {
    Ajuste {
        alvo: Alvo::Ferragem(ChaveFerragem::juncao(
            tipo,
            Chave::nova(0, Papel::LateralDireita, 0),
            Chave::nova(0, Papel::Base, 0),
            1,
        )),
        mudanca: Mudanca::Nota("trocar se faltar no estoque".into()),
    }
}

fn fita_em(borda: Borda, fita: Option<Id<Material>>) -> Ajuste {
    Ajuste {
        alvo: Alvo::Chapa(Chave::nova(1, Papel::Divisoria, 0)),
        mudanca: Mudanca::Fita { borda, fita },
    }
}

/// Aéreo: suspenso, tampo inteiro, fundo sobreposto, junção por cavilha, cinco vãos empilhados
/// com cinco tipos de frente.
pub fn aereo() -> Movel {
    let mut padrao = PadraoConstrutivo {
        juncao: JuncaoCaixa::Cavilha,
        fundo: Fundo::Sobreposto,
        base: Base::Rodape {
            altura: mm(80.0),
            recuo: mm(40.0),
        },
        folga_de_encaixe: mm(8.0),
        ..PadraoConstrutivo::default()
    };
    padrao.fita.caixa = BordasComFita::Nenhuma;
    padrao.fita.rodape = BordasDePainel::Nenhuma;
    padrao.fita.pecas_gaveta = BordasDePainel::Todas;
    padrao.fita.desconta_a_partir_de = None;
    padrao.puxador.altura_maxima_porta = None;
    padrao.limites.medida_minima_peca = Some(mm(50.0));
    let vao = |no| {
        Parte::nova(
            Tamanho::Proporcao(1),
            Vao {
                no,
                conteudo: Conteudo::Livre(vec![]),
            },
        )
    };
    let frente = |no, cobre, tipo, sobreposicao| Frente {
        ligacao: None,
        no,
        cobre: vec![cobre],
        tipo,
        sobreposicao,
        dobradica: Some(id(DOBRADICA)),
        puxador: None,
        pistao: None,
        correr: None,
    };
    // A frente basculante leva o pistão (articulador); as outras não.
    let com_pistao = |mut f: Frente| {
        f.pistao = Some(id(PISTAO));
        f
    };
    let receita = Receita {
        cantos: Vec::new(),
        motor: 1,
        trechos: vec![Trecho {
            acabamentos: Default::default(),
            caixa: Caixa {
                largura: mm(800.0),
                altura: mm(700.0),
                profundidade: mm(350.0),
                material_caixa: id(MDF15),
                material_fundo: id(MDF6),
                material_frente: id(MDF18),
                material_fita_caixa: None,
                material_fita_frente: Some(id(FITA)),
                tampo: Tampo::Inteiro,
                base: Base::Suspenso,
                lateral_a_vista: [true, false],
            },
            interior: Vao {
                no: 0,
                conteudo: Conteudo::Dividido {
                    sentido: Sentido::Horizontal,
                    partes: (1..=5).map(vao).collect(),
                },
            },
            frentes: vec![
                frente(
                    6,
                    1,
                    TipoFrente::Porta {
                        lado: LadoPorta::Esquerda,
                    },
                    Sobreposicao::Meia,
                ),
                frente(
                    7,
                    2,
                    TipoFrente::Porta {
                        lado: LadoPorta::Direita,
                    },
                    Sobreposicao::Embutida,
                ),
                com_pistao(frente(8, 3, TipoFrente::Basculante, Sobreposicao::Total)),
                frente(9, 4, TipoFrente::Fixa, Sobreposicao::Total),
                frente(10, 5, TipoFrente::Aberto, Sobreposicao::Total),
            ],
        }],
        padrao,
        proximo_no: 11,
    };
    let mut ajustes: Vec<Ajuste> = [
        Papel::LateralDireita,
        Papel::Base,
        Papel::Tampo,
        Papel::TravessaFrontal,
        Papel::TravessaTraseira,
        Papel::Fundo,
        Papel::Divisoria,
        Papel::PrateleiraFixa,
        Papel::FrenteGaveta,
        Papel::FrenteFixa,
        Papel::LateralGaveta,
        Papel::ContrafrenteGaveta,
        Papel::TraseiraGaveta,
        Papel::FundoGaveta,
        Papel::Rodape,
        Papel::Tamponamento,
        Papel::Fechamento,
    ]
    .into_iter()
    .map(|p| papel_nota(0, p))
    .collect();
    ajustes.extend(
        [
            TipoFerragem::Minifix,
            TipoFerragem::Cavilha,
            TipoFerragem::Parafuso,
            TipoFerragem::Corredica,
            TipoFerragem::Suporte,
            TipoFerragem::Puxador,
            TipoFerragem::Pistao,
        ]
        .into_iter()
        .map(ferragem_nota),
    );
    ajustes.extend([
        fita_em(Borda::C2, Some(id(FITA))),
        fita_em(Borda::L1, None),
        fita_em(Borda::L2, Some(id(FITA))),
    ]);
    Movel {
        proximo_numero_peca: 1,
        ambiente: id(COZINHA),
        nome: "Aéreo".into(),
        posicao: Transformacao::translacao(0.0, 0.0, 1500.0),
        receita: Some(receita),
        ajustes,
        encostado_em: Some(id(PAREDE_CENTRO)),
        etiquetas: vec![],
        numero: 1,
        bancada: None,
    }
}

/// Torre: no chão, sem tampo, junção por parafuso, uma prateleira fixa proporcional.
pub fn torre() -> Movel {
    let padrao = PadraoConstrutivo {
        juncao: JuncaoCaixa::Parafuso,
        ..PadraoConstrutivo::default()
    };
    Movel {
        proximo_numero_peca: 1,
        ambiente: id(COZINHA),
        nome: "Torre".into(),
        posicao: Transformacao::rotacao_z(180.0).com_translacao(3000.0, 600.0, 0.0),
        receita: Some(Receita {
            cantos: Vec::new(),
            motor: 1,
            trechos: vec![Trecho {
                acabamentos: Default::default(),
                caixa: Caixa {
                    largura: mm(600.0),
                    altura: mm(2100.0),
                    profundidade: mm(580.0),
                    material_caixa: id(MDF15),
                    material_fundo: id(MDF6),
                    material_frente: id(MDF18),
                    material_fita_caixa: Some(id(FITA)),
                    material_fita_frente: None,
                    tampo: Tampo::Nenhum,
                    base: Base::Chao,
                    lateral_a_vista: [false, false],
                },
                interior: Vao {
                    no: 0,
                    conteudo: Conteudo::Livre(vec![Item::PrateleiraFixa {
                        no: 1,
                        altura: Tamanho::Proporcao(2),
                    }]),
                },
                frentes: vec![],
            }],
            padrao,
            proximo_no: 2,
        }),
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![id(ETIQUETA)],
        numero: 2,
        bancada: None,
    }
}

/// Balcão de pia: sem fundo (decisão F4, formato v5), sem tampo inteiro (travessas), pés.
pub fn balcao_de_pia() -> Movel {
    let padrao = PadraoConstrutivo {
        fundo: Fundo::SemFundo,
        ..PadraoConstrutivo::default()
    };
    Movel {
        proximo_numero_peca: 1,
        ambiente: id(COZINHA),
        nome: "Balcão da pia".into(),
        posicao: Transformacao::identidade().com_translacao(1200.0, 0.0, 0.0),
        receita: Some(Receita {
            cantos: Vec::new(),
            motor: 1,
            trechos: vec![Trecho {
                acabamentos: Default::default(),
                caixa: Caixa {
                    largura: mm(800.0),
                    altura: mm(720.0),
                    profundidade: mm(560.0),
                    material_caixa: id(MDF15),
                    material_fundo: id(MDF6),
                    material_frente: id(MDF18),
                    material_fita_caixa: Some(id(FITA)),
                    material_fita_frente: None,
                    tampo: Tampo::Travessas { largura: mm(80.0) },
                    base: Base::Chao,
                    lateral_a_vista: [false, false],
                },
                interior: Vao {
                    no: 0,
                    conteudo: Conteudo::Livre(vec![]),
                },
                frentes: vec![],
            }],
            padrao,
            proximo_no: 1,
        }),
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![],
        numero: 4,
        bancada: None,
    }
}

/// Móvel livre (sem receita) com uma chapa manual usinada nas outras faces e uma corrediça
/// manual.
pub fn movel_livre() -> Movel {
    Movel {
        proximo_numero_peca: 1,
        ambiente: id(COZINHA),
        nome: "Painel livre".into(),
        posicao: Transformacao::identidade(),
        receita: None,
        ajustes: vec![],
        encostado_em: Some(id(PAREDE_DIREITA)),
        etiquetas: vec![],
        numero: 3,
        bancada: None,
    }
}

pub fn chapa_livre() -> Chapa {
    Chapa {
        numero: 0,
        movel: id(LIVRE),
        nome: Some("Painel ripado".into()),
        origem: Origem::Manual,
        papel: Papel::Outro("Painel".into()),
        comprimento: mm(1200.0),
        largura: mm(400.0),
        espessura: mm(18.0),
        material: id(MDF18),
        veio: Veio::Comprimento,
        fitas: Fitas {
            c1: Some(id(FITA)),
            c2: None,
            l1: None,
            l2: Some(id(FITA)),
        },
        usinagens: vec![
            Usinagem::Furo {
                face: Face::C1,
                x: mm(100.0),
                y: mm(9.0),
                diametro: mm(7.0),
                profundidade: mm(30.0),
                passante: false,
                escareado: true,
                origem: OrigemUsinagem::Manual,
            },
            Usinagem::Rasgo {
                face: Face::C2,
                de: Ponto2::novo(mm(0.0), mm(9.0)),
                ate: Ponto2::novo(mm(1200.0), mm(9.0)),
                largura: mm(4.0),
                profundidade: mm(5.0),
                origem: OrigemUsinagem::Manual,
            },
            Usinagem::Rebaixo {
                face: Face::L2,
                contorno: vec![
                    Ponto2::novo(mm(10.0), mm(2.0)),
                    Ponto2::novo(mm(50.0), mm(2.0)),
                    Ponto2::novo(mm(50.0), mm(16.0)),
                ],
                profundidade: mm(2.0),
                origem: OrigemUsinagem::Receita,
            },
            Usinagem::Furo {
                face: Face::Verso,
                x: mm(300.0),
                y: mm(37.0),
                diametro: mm(5.0),
                profundidade: mm(12.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Ferragem(id(CORREDICA_MANUAL)),
            },
        ],
        posicao: Transformacao::rotacao_z(90.0).com_translacao(0.0, 0.0, 900.0),
        etiquetas: vec![],
    }
}

pub fn corredica_manual() -> FerragemAplicada {
    FerragemAplicada {
        movel: id(LIVRE),
        item: id(CORREDICA),
        origem: Origem::Manual,
        chapas: vec![id(CHAPA_LIVRE)],
        posicao: mm(300.0),
        afastamento: None,
        comprimento_nominal: Some(mm(450.0)),
        etiquetas: vec![id(ETIQUETA)],
    }
}

/// O projeto de exemplo completo do formato, montado por transações.
pub fn exemplo_completo() -> Projeto {
    let mut p = exemplo();
    p.transacao("completar exemplo", |tx| {
        tx.alterar_meta(|m| {
            m.codigos_externos.insert("erp".into(), "OBRA-77".into());
            // Três móveis numerados (1, 2, 3); o balcão do exemplo base ficou sem número.
            m.proximo_numero_movel = 5;
        });
        // Corrediça vendida em par (duas por unidade) e com a regra conferida.
        tx.alterar(id::<ItemFerragem>(CORREDICA), |i| {
            i.pecas_por_unidade = 2;
            i.conferido_em = Some(Conferencia {
                data: "2026-12-04".into(),
                por: "Maria".into(),
            });
        })?;
        let parede_com = |lado, fase, inicio: (f64, f64), fim: (f64, f64)| Parede {
            ambiente: id(COZINHA),
            nivel: None,
            inicio: PontoPlanta::novo(inicio.0, inicio.1),
            fim: PontoPlanta::novo(fim.0, fim.1),
            espessura: 120.0,
            altura: 2600.0,
            lado_referencia: lado,
            fase,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        };
        tx.inserir_com_id(
            id(PAREDE_CENTRO),
            parede_com(
                LadoReferencia::Centro,
                Fase::Demolir,
                (3200.5, 0.0),
                (3200.5, 2800.0),
            ),
        )?;
        tx.inserir_com_id(
            id(PAREDE_DIREITA),
            parede_com(
                LadoReferencia::Direito,
                Fase::Construir,
                (0.0, 0.0),
                (0.0, 2800.0),
            ),
        )?;
        tx.inserir_com_id(
            id(PORTA_DA_COZINHA),
            Abertura {
                parede: id(PAREDE_CENTRO),
                tipo: TipoAbertura::Porta,
                posicao: 900.0,
                largura: 820.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: Some(SentidoAbertura {
                    dobradica: LadoPorta::Esquerda,
                    abre_para_referencia: false,
                }),
                detalhe: None,
                fase: Fase::Construir,
                etiquetas: vec![id(ETIQUETA)],
            },
        )?;
        tx.inserir_com_id(
            id(VAO_DA_COZINHA),
            Abertura {
                parede: id(PAREDE_DIREITA),
                tipo: TipoAbertura::Vao,
                posicao: 200.0,
                largura: 1500.0,
                altura: 2400.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Demolir,
                etiquetas: vec![],
            },
        )?;
        tx.inserir_com_id(
            id(NIVEL_SUBSOLO),
            Nivel {
                nome: "Subsolo".into(),
                elevacao: -2800.0,
                pe_direito: 2500.0,
                ordem: 1,
                etiquetas: vec![],
            },
        )?;
        // Retângulo no sentido horário, sem ambiente da marcenaria e com pé-direito próprio.
        tx.inserir_com_id(
            id(COMODO_ADEGA),
            Comodo {
                nome: "Adega".into(),
                nivel: id(NIVEL_SUBSOLO),
                ambiente: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(0.0, 3000.0),
                    PontoPlanta::novo(4000.0, 3000.0),
                    PontoPlanta::novo(4000.0, 0.0),
                ],
                pe_direito: Some(2400.0),
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            },
        )?;
        tx.inserir_com_id(
            id(PISO_DA_ADEGA),
            Piso {
                comodo: id(COMODO_ADEGA),
                acabamento: "Cimento queimado".into(),
                material: Some(id(MDF15)),
                espessura: 0.0,
                contorno: Some(vec![
                    PontoPlanta::novo(500.0, 500.0),
                    PontoPlanta::novo(3500.0, 500.0),
                    PontoPlanta::novo(3500.0, 2500.0),
                    PontoPlanta::novo(500.0, 2500.0),
                ]),
                fase: Fase::Existente,
                etiquetas: vec![id(ETIQUETA)],
            },
        )?;
        tx.inserir_com_id(
            id(PISO_DEMOLIR),
            Piso {
                comodo: id(COMODO),
                acabamento: "Piso antigo".into(),
                material: None,
                espessura: 8.0,
                contorno: None,
                fase: Fase::Demolir,
                etiquetas: vec![],
            },
        )?;
        tx.inserir_com_id(
            id(FORRO_DA_ADEGA),
            Forro {
                comodo: id(COMODO_ADEGA),
                acabamento: "Laje aparente".into(),
                material: None,
                altura: 2400.0,
                espessura: 0.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            },
        )?;
        tx.inserir_com_id(
            id(FORRO_REGIAO),
            Forro {
                comodo: id(COMODO),
                acabamento: "Sanca de gesso".into(),
                material: Some(id(MDF6)),
                altura: 2500.0,
                espessura: 15.0,
                contorno: Some(vec![
                    PontoPlanta::novo(100.0, 100.0),
                    PontoPlanta::novo(900.0, 100.0),
                    PontoPlanta::novo(900.0, 1900.0),
                    PontoPlanta::novo(100.0, 1900.0),
                ]),
                fase: Fase::Construir,
                etiquetas: vec![],
            },
        )?;
        let mut malha_x = objeto_malha();
        malha_x.nome = "Coifa".into();
        malha_x.dicas = Some(DicasChapa {
            comprimento: 900.0,
            largura: 500.0,
            espessura: 0.0,
            material: None,
            eixo_espessura: Eixo::X,
        });
        tx.inserir_com_id(id(MALHA_X), malha_x)?;
        let mut malha_y = objeto_malha();
        malha_y.nome = "Mesa".into();
        malha_y.posicao = Transformacao::rotacao_z(33.0);
        malha_y.etiquetas.clear();
        malha_y.dicas = Some(DicasChapa {
            comprimento: 1600.0,
            largura: 900.0,
            espessura: 25.0,
            material: Some("Tampo de vidro".into()),
            eixo_espessura: Eixo::Y,
        });
        tx.inserir_com_id(id(MALHA_Y), malha_y)?;
        tx.inserir_com_id(
            id(CENA_ORTOGONAL),
            Cena {
                nome: "Planta".into(),
                camera: Camera {
                    posicao: [1600.0, 1400.0, 5000.0],
                    alvo: [1600.0, 1400.0, 0.0],
                    cima: [0.0, 1.0, 0.0],
                    projecao: Projecao::Ortogonal { altura: 4000.0 },
                },
                ambiente: None,
                etiquetas_visiveis: vec![],
            },
        )?;
        tx.inserir_com_id(id(AEREO), aereo())?;
        tx.inserir_com_id(id(TORRE), torre())?;
        tx.inserir_com_id(id(PIA), balcao_de_pia())?;
        tx.inserir_com_id(id(LIVRE), movel_livre())?;
        tx.inserir_com_id(id(CHAPA_LIVRE), chapa_livre())?;
        tx.inserir_com_id(id(CORREDICA_MANUAL), corredica_manual())?;
        tx.inserir_com_id(
            id(AVISO_DO_AEREO),
            AvisoAceito {
                codigo: "PORTA_LARGA".into(),
                objetos: vec![RefObjeto::Movel(id(AEREO))],
                impressao: 7,
            },
        )?;
        Ok(())
    })
    .expect("o exemplo completo é válido");
    p
}

/// Um registro de exemplo do formato: altera os dados gerais e um objeto de cada tabela,
/// insere e remove objetos (o que vai em `tests/dados/registro-v3.json`).
///
/// O desenho 2D alterado está na **forma antiga** (o desenho inteiro antes e depois), que é a
/// do arquivo gravado antes da etapa 4A e continua sendo lida e aplicada; a forma nova (por
/// diferença) é `registro_completo_com_diferenca`.
pub fn registro_completo() -> Registro {
    let (p, mut r) = registro_completo_e_projeto();
    for a in &mut r.alteracoes {
        if let Alteracao::DiferencaDesenho(d) = a {
            let depois = p.obter(d.id).expect("o desenho existe").clone();
            let mut antes = depois.clone();
            d.aplicar(&mut antes, false);
            *a = Alteracao::Desenhos(Box::new(Entrada {
                id: d.id,
                antes: Some(antes),
                depois: Some(depois),
            }));
        }
    }
    r
}

/// O mesmo registro como as transações de hoje o produzem: o desenho 2D alterado por diferença
/// (`tests/dados/registro-v3-desenho-por-diferenca.json`).
pub fn registro_completo_com_diferenca() -> Registro {
    registro_completo_e_projeto().1
}

fn registro_completo_e_projeto() -> (Projeto, Registro) {
    let mut p = exemplo_completo();
    let ((), r) = p
        .transacao("editar um pouco de tudo", |tx| {
            tx.alterar_meta(|m| m.cliente = None);
            tx.alterar(id::<Nivel>(NIVEL), |n| n.pe_direito = 2800.0)?;
            tx.alterar(id::<Ambiente>(COZINHA), |a| a.ordem = 2)?;
            tx.alterar(id::<Parede>(PAREDE), |p| p.altura = 2700.0)?;
            tx.alterar(id::<Comodo>(COMODO), |c| {
                c.nome = "Cozinha integrada".into()
            })?;
            tx.alterar(id::<Piso>(PISO), |p| p.fase = Fase::Existente)?;
            tx.alterar(id::<Forro>(FORRO), |f| f.altura = 2500.0)?;
            tx.remover(id::<Abertura>(VAO_DA_COZINHA))?;
            tx.alterar(id::<Movel>(TORRE), |m| m.nome = "Torre quente".into())?;
            tx.alterar(id::<Chapa>(NICHO), |c| c.veio = Veio::Comprimento)?;
            tx.alterar(id::<FerragemAplicada>(CORREDICA_MANUAL), |f| {
                f.posicao = mm(320.0)
            })?;
            tx.alterar(id::<ObjetoMalha>(MALHA_Y), |m| {
                m.nome = "Mesa redonda".into()
            })?;
            tx.alterar(id::<Material>(COLA), |m| m.revisao = 2)?;
            tx.alterar(id::<ItemFerragem>(PUXADOR), |i| i.unidade = "par".into())?;
            tx.alterar(id::<Desenho2D>(FOLHA), |d| d.nome = "Folha A2".into())?;
            tx.alterar(id::<Cena>(CENA_ORTOGONAL), |c| {
                c.nome = "Planta baixa".into()
            })?;
            tx.inserir_com_id(
                id(150),
                Etiqueta {
                    nome: "Elétrica".into(),
                    cor: [255, 200, 0],
                    visivel: false,
                },
            )?;
            tx.inserir_com_id(
                id(151),
                Recurso {
                    hash: "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae".into(),
                    extensao: "jpg".into(),
                    nome_original: "granito.jpg".into(),
                },
            )?;
            tx.alterar(id::<AvisoAceito>(AVISO_DO_AEREO), |a| a.impressao = 8)?;
            Ok(())
        })
        .expect("o registro de exemplo é válido");
    (p, r)
}
