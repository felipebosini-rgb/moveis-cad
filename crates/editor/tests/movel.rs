//! Editar e inserir móveis paramétricos pela sessão: um passo de desfazer por edição.

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use editor::exemplo::projeto_de_exemplo;
use editor::movel::{ConteudoDoVao, MAXIMO_DE_PARTES};
use editor::{
    AlteracaoDeFrente, EdicaoDoMovel, ErroEdicao, PapelDoMaterial, PedidoDeInsercao,
    PontoDePartida, Sessao,
};
use modelo::{
    Base, Fundo, Id, ItemFerragem, JuncaoCaixa, Material, Medida, Movel, Papel, Projeto,
    RegraFuracao, Sentido, Sobreposicao, Tamanho, TipoFrente, TipoMaterial,
};

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
    }
}

/// Uma sessão vazia com um balcão inserido.
fn com_balcao() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    (s, m, c)
}

fn movel_receita(s: &Sessao, m: Id<Movel>) -> modelo::Receita {
    s.projeto().obter(m).unwrap().receita.clone().unwrap()
}

// ------------------------------------------------------------------ inserir

#[test]
fn inserir_o_balcao_gera_chapas_ferragens_e_e_um_passo_so() {
    let (mut s, m, _) = com_balcao();
    let p = s.projeto();
    p.validar().unwrap();
    assert_eq!(p.moveis().len(), 1);
    assert_eq!(p.obter(m).unwrap().nome, "Balcão");
    assert_eq!(p.obter(m).unwrap().numero, 1);
    assert!(p.chapas_do_movel(m).count() >= 8, "{}", p.chapas().len());
    assert!(
        p.ferragens_do_movel(m).count() > 0,
        "minifix, dobradiça, puxador"
    );
    assert_eq!(p.materiais().len(), 4);
    assert_eq!(p.itens_ferragem().len(), 5);
    assert_eq!(p.ambientes().len(), 1);
    assert_eq!(s.historico().passos_desfazer(), 1);
    assert_eq!(s.selecao().itens().count(), 1);

    // Desfazer tira tudo: o móvel, as chapas, as ferragens e as cópias do catálogo.
    s.desfazer().unwrap();
    let p = s.projeto();
    assert_eq!(p.moveis().len(), 0);
    assert_eq!(p.chapas().len(), 0);
    assert_eq!(p.ferragens().len(), 0);
    assert_eq!(p.materiais().len(), 0);
    assert_eq!(p.itens_ferragem().len(), 0);
    s.refazer().unwrap();
    assert_eq!(s.projeto().moveis().len(), 1);
    assert!(s.projeto().chapas().len() >= 8);
    s.projeto().validar().unwrap();
}

#[test]
fn inserir_de_novo_reaproveita_as_copias_do_catalogo_e_fica_ao_lado() {
    let (mut s, primeiro, c) = com_balcao();
    let segundo = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Torre), &c)
        .unwrap();
    let p = s.projeto();
    assert_eq!(
        p.materiais().len(),
        4,
        "as cópias iguais são reaproveitadas"
    );
    assert_eq!(p.itens_ferragem().len(), 5);
    assert_eq!(p.obter(segundo).unwrap().numero, 2);
    let x = |m: Id<Movel>| p.obter(m).unwrap().posicao.aplicar([0.0, 0.0, 0.0])[0];
    assert!(
        x(segundo) >= x(primeiro) + 800.0,
        "{} {}",
        x(primeiro),
        x(segundo)
    );
}

#[test]
fn o_aereo_entra_suspenso() {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Aereo), &catalogo())
        .unwrap();
    let z = s
        .projeto()
        .obter(m)
        .unwrap()
        .posicao
        .aplicar([0.0, 0.0, 0.0])[2];
    assert_eq!(z, 1500.0);
}

#[test]
fn pedido_que_nao_bate_com_o_catalogo_nao_muda_nada() {
    let mut s = Sessao::nova();
    let c = catalogo();
    let antes = s.projeto().clone();
    let casos: Vec<(&str, PedidoDeInsercao)> = vec![
        ("código inexistente", {
            let mut p = pedido(PontoDePartida::Balcao);
            p.material_caixa = "NAO-EXISTE".into();
            p
        }),
        ("fita no lugar de chapa", {
            let mut p = pedido(PontoDePartida::Balcao);
            p.material_fundo = "FITA-B".into();
            p
        }),
        ("chapa no lugar de fita", {
            let mut p = pedido(PontoDePartida::Balcao);
            p.fita_caixa = Some("MDF-B18".into());
            p
        }),
        ("regra de outro modelo", {
            let mut p = pedido(PontoDePartida::Balcao);
            p.dobradica = Some("MINIFIX".into());
            p
        }),
    ];
    for (nome, p) in casos {
        let e = s.inserir_movel_de_partida(&p, &c).unwrap_err();
        assert!(matches!(e, ErroEdicao::Catalogo(_)), "{nome}: {e:?}");
        assert_eq!(s.projeto(), &antes, "{nome}");
        assert!(!s.pode_desfazer(), "{nome}");
        assert!(!s.alterado(), "{nome}");
    }
}

#[test]
fn somente_leitura_recusa() {
    let mut s = Sessao::nova();
    s.definir_somente_leitura(true);
    assert_eq!(
        s.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo()),
        Err(ErroEdicao::SomenteLeitura)
    );
}

// ------------------------------------------------------------------ editar

#[test]
fn mudar_a_largura_regera_as_chapas_num_passo_so_e_desfaz() {
    let (mut s, m, _) = com_balcao();
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    let largura_base = |s: &Sessao| {
        s.projeto()
            .chapas_do_movel(m)
            .filter(|(_, c)| c.papel == modelo::Papel::Base)
            .map(|(_, c)| c.comprimento)
            .next()
            .unwrap()
    };
    let b0 = largura_base(&s);
    let r = s
        .editar_movel(
            m,
            EdicaoDoMovel::Dimensoes {
                trecho: 0,
                largura: Some(Medida::de_decimos(10000)),
                altura: None,
                profundidade: None,
            },
        )
        .unwrap();
    assert!(!r.resumo.chapas_alteradas.is_empty());
    assert_eq!(largura_base(&s), b0 + Medida::de_decimos(2000));
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    assert_eq!(s.mensagem(), "Mudar medidas de Balcão");
    s.projeto().validar().unwrap();
    assert_eq!(
        s.parametros_do_movel(m).unwrap().largura,
        Medida::de_decimos(10000)
    );

    s.desfazer().unwrap();
    assert_eq!(s.projeto(), &antes);
    assert_eq!(largura_base(&s), b0);
}

#[test]
fn medida_invalida_e_recusada_sem_mudar_nada() {
    let (mut s, m, _) = com_balcao();
    let antes = s.projeto().clone();
    for edicao in [
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(Medida::ZERO),
            altura: None,
            profundidade: None,
        },
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: None,
            altura: Some(Medida::de_decimos(-5)),
            profundidade: None,
        },
        EdicaoDoMovel::Nome("   ".into()),
    ] {
        assert!(
            matches!(
                s.editar_movel(m, edicao.clone()),
                Err(ErroEdicao::MedidaInvalida(_))
            ),
            "{edicao:?}"
        );
    }
    assert_eq!(s.projeto(), &antes);
    assert!(s.mensagem().starts_with("Não foi possível mudar o móvel"));
}

#[test]
fn medida_impossivel_vira_pendencia_e_o_projeto_continua_valido() {
    let (mut s, m, _) = com_balcao();
    let r = s
        .editar_movel(
            m,
            EdicaoDoMovel::Dimensoes {
                trecho: 0,
                largura: Some(Medida::de_decimos(100)),
                altura: Some(Medida::de_decimos(100)),
                profundidade: Some(Medida::de_decimos(100)),
            },
        )
        .unwrap();
    // O motor não consegue gerar tudo e diz o que faltou, sem estragar o móvel.
    s.projeto().validar().unwrap();
    assert!(
        !r.pendencias().is_empty(),
        "o motor tem que relatar o que não coube"
    );
    assert!(s.mensagem().contains("pendência"));
    s.desfazer().unwrap();
    s.projeto().validar().unwrap();
}

#[test]
fn trocar_o_material_da_frente_troca_o_material_das_portas() {
    let (mut s, m, _) = com_balcao();
    let outro = s
        .projeto()
        .materiais()
        .iter()
        .find(|(_, x)| x.codigo == "MDF-B18")
        .map(|(id, _)| id)
        .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::Material {
            trecho: 0,
            papel: PapelDoMaterial::Frente,
            material: outro,
        },
    )
    .unwrap();
    for (_, c) in s.projeto().chapas_do_movel(m) {
        if c.papel == modelo::Papel::Porta || matches!(c.papel, modelo::Papel::Porta) {
            assert_eq!(c.material, outro);
        }
    }
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!(p.material_frente.unwrap().nome, "MDF Branco 18");
}

#[test]
fn juncao_fundo_base_e_lateral_a_vista_ficam_na_receita() {
    let (mut s, m, _) = com_balcao();
    s.editar_movel(m, EdicaoDoMovel::Juncao(JuncaoCaixa::Cavilha))
        .unwrap();
    s.editar_movel(m, EdicaoDoMovel::Fundo(Fundo::Sobreposto))
        .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::Base {
            trecho: 0,
            base: Base::Chao,
        },
    )
    .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::LateralAVista {
            trecho: 0,
            esquerda: true,
            direita: false,
        },
    )
    .unwrap();
    let r = movel_receita(&s, m);
    assert_eq!(r.padrao.juncao, JuncaoCaixa::Cavilha);
    assert_eq!(r.padrao.fundo, Fundo::Sobreposto);
    assert_eq!(r.trechos[0].caixa.base, Base::Chao);
    assert_eq!(r.trechos[0].caixa.lateral_a_vista, [true, false]);
    s.projeto().validar().unwrap();
    // Quatro passos, desfeitos na ordem.
    assert_eq!(s.historico().passos_desfazer(), 5);
}

#[test]
fn trazer_do_catalogo_reaproveita_e_nao_entra_no_desfazer() {
    let (mut s, _, c) = com_balcao();
    let passos = s.historico().passos_desfazer();
    let n = s.projeto().itens_ferragem().len();
    let dobradica = s.trazer_item_do_catalogo(&c, "DOB-35").unwrap();
    assert_eq!(
        s.projeto().itens_ferragem().len(),
        n,
        "já tinha a mesma cópia"
    );
    assert_eq!(s.projeto().obter(dobradica).unwrap().codigo, "DOB-35");
    let corredica = s.trazer_item_do_catalogo(&c, "COR-45").unwrap();
    assert_eq!(s.projeto().itens_ferragem().len(), n + 1);
    assert_eq!(
        s.historico().passos_desfazer(),
        passos,
        "não é um passo de desfazer"
    );
    assert!(s.tem_registros_pendentes());
    assert_eq!(s.trazer_item_do_catalogo(&c, "COR-45"), Ok(corredica));
    assert!(matches!(
        s.trazer_item_do_catalogo(&c, "NADA"),
        Err(ErroEdicao::Catalogo(_))
    ));
    let mdf = s.trazer_material_do_catalogo(&c, "MDF-M18").unwrap();
    assert_eq!(s.projeto().obter(mdf).unwrap().nome, "MDF Madeirado 18");
    s.projeto().validar().unwrap();
}

#[test]
fn dividir_juntar_prateleiras_gaveteiro_e_frentes() {
    let (mut s, m, c) = com_balcao();
    let chapas_antes = s.projeto().chapas_do_movel(m).count();
    let raiz = movel_receita(&s, m).trechos[0].interior.no;
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: raiz,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!(p.vaos.len(), 3, "{:?}", p.vaos);
    assert!(matches!(
        p.vaos[0].conteudo,
        ConteudoDoVao::Dividido { partes: 2, .. }
    ));
    assert_eq!(p.vaos[1].nivel, 1);
    assert_eq!(p.vaos[1].tamanho, Some(Tamanho::Proporcao(1)));
    assert!(
        s.projeto().chapas_do_movel(m).count() > chapas_antes,
        "a divisória é uma chapa nova"
    );
    // As prateleiras que estavam no vão ficaram na primeira parte.
    let ConteudoDoVao::Livre(itens) = &p.vaos[1].conteudo else {
        panic!()
    };
    assert_eq!(itens.len(), 1);
    assert!(itens[0].1.contains("prateleira"));
    // Dividir um vão que já está dividido: recusa.
    assert_eq!(
        s.editar_movel(
            m,
            EdicaoDoMovel::DividirVao {
                no: raiz,
                sentido: Sentido::Horizontal,
                partes: 2
            }
        )
        .unwrap_err(),
        ErroEdicao::VaoDividido(raiz)
    );

    // A segunda parte ganha um gaveteiro de 3 gavetas.
    let (primeira, segunda) = (p.vaos[1].no, p.vaos[2].no);
    let corredica = s.trazer_item_do_catalogo(&c, "COR-45").unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::AdicionarGaveteiro {
            no: segunda,
            gavetas: 3,
            corredica,
            puxador: None,
        },
    )
    .unwrap();
    s.projeto().validar().unwrap();
    // Prateleiras no vão com gaveteiro: recusa. Gaveteiro no vão com prateleiras: recusa.
    assert!(matches!(
        s.editar_movel(
            m,
            EdicaoDoMovel::Prateleiras {
                no: segunda,
                quantidade: 2
            }
        ),
        Err(ErroEdicao::VaoOcupado { .. })
    ));
    assert!(matches!(
        s.editar_movel(
            m,
            EdicaoDoMovel::AdicionarGaveteiro {
                no: primeira,
                gavetas: 2,
                corredica,
                puxador: None
            }
        ),
        Err(ErroEdicao::VaoOcupado { .. })
    ));

    // Duas prateleiras na primeira parte, depois nenhuma.
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: primeira,
            quantidade: 2,
        },
    )
    .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    let ConteudoDoVao::Livre(itens) = &p.vaos[1].conteudo else {
        panic!()
    };
    assert_eq!(
        itens.len(),
        1,
        "muda a quantidade do mesmo item, não põe outro"
    );
    assert!(itens[0].1.starts_with("2 "), "{itens:?}");
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: primeira,
            quantidade: 0,
        },
    )
    .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!(p.vaos[1].conteudo, ConteudoDoVao::Livre(vec![]));

    // A frente que cobre o vão da caixa continua cobrindo as duas partes; troca o tipo.
    let frente = p.frentes[0].no;
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no: frente,
            alteracao: AlteracaoDeFrente::Tipo(TipoFrente::Porta {
                lado: modelo::LadoPorta::Direita,
            }),
        },
    )
    .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no: frente,
            alteracao: AlteracaoDeFrente::Sobreposicao(Sobreposicao::Meia),
        },
    )
    .unwrap();
    s.projeto().validar().unwrap();

    // Juntar o vão: as partes e o gaveteiro saem; a frente continua cobrindo o vão.
    s.editar_movel(m, EdicaoDoMovel::JuntarVao { no: raiz })
        .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!(p.vaos.len(), 1);
    assert_eq!(p.frentes[0].cobre, vec![raiz]);
    assert_eq!(
        s.editar_movel(m, EdicaoDoMovel::JuntarVao { no: raiz })
            .unwrap_err(),
        ErroEdicao::VaoNaoDividido(raiz)
    );
    s.projeto().validar().unwrap();
}

#[test]
fn desfazer_tudo_volta_ao_projeto_de_antes_de_cada_edicao() {
    let (mut s, m, _) = com_balcao();
    let raiz = movel_receita(&s, m).trechos[0].interior.no;
    let mut fotos = vec![s.projeto().clone()];
    let edicoes = vec![
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(Medida::de_decimos(9000)),
            altura: Some(Medida::de_decimos(7000)),
            profundidade: None,
        },
        EdicaoDoMovel::DividirVao {
            no: raiz,
            sentido: Sentido::Horizontal,
            partes: 3,
        },
        EdicaoDoMovel::Tampo {
            trecho: 0,
            tampo: modelo::Tampo::Inteiro,
        },
        EdicaoDoMovel::Nome("Balcão da pia".into()),
        EdicaoDoMovel::Fundo(Fundo::Sobreposto),
    ];
    for e in edicoes.clone() {
        s.editar_movel(m, e).unwrap();
        s.projeto().validar().unwrap();
        fotos.push(s.projeto().clone());
    }
    for foto in fotos.iter().rev().skip(1) {
        s.desfazer().unwrap();
        assert_eq!(s.projeto(), foto);
    }
    // Refazer leva ao mesmo estado de cada passo.
    for foto in fotos.iter().skip(1) {
        s.refazer().unwrap();
        assert_eq!(s.projeto(), foto);
    }
    // O arquivo recebe uma transação por edição (mais a inserção do móvel).
    assert_eq!(s.tomar_registros().len(), 1 + 5 + 5 + 5);
}

#[test]
fn partes_invalidas_e_limite_de_niveis() {
    let (mut s, m, _) = com_balcao();
    let raiz = movel_receita(&s, m).trechos[0].interior.no;
    for n in [0, 1, MAXIMO_DE_PARTES + 1] {
        assert_eq!(
            s.editar_movel(
                m,
                EdicaoDoMovel::DividirVao {
                    no: raiz,
                    sentido: Sentido::Vertical,
                    partes: n
                }
            )
            .unwrap_err(),
            ErroEdicao::PartesInvalidas(n)
        );
    }
    assert_eq!(
        s.editar_movel(
            m,
            EdicaoDoMovel::DividirVao {
                no: 9999,
                sentido: Sentido::Vertical,
                partes: 2
            }
        )
        .unwrap_err(),
        ErroEdicao::VaoInexistente(9999)
    );
    // Divide sempre a última parte até o limite de níveis.
    let mut alvo = raiz;
    let mut dividiu = 0;
    loop {
        let r = s.editar_movel(
            m,
            EdicaoDoMovel::DividirVao {
                no: alvo,
                sentido: Sentido::Vertical,
                partes: 2,
            },
        );
        match r {
            Ok(_) => {
                dividiu += 1;
                let vaos = s.parametros_do_movel(m).unwrap().vaos;
                alvo = vaos.last().unwrap().no;
            }
            Err(ErroEdicao::ProfundidadeMaxima) => break,
            Err(e) => panic!("{e}"),
        }
    }
    assert_eq!(dividiu, modelo::PROFUNDIDADE_MAXIMA_VAOS - 1);
    s.projeto().validar().unwrap();
}

#[test]
fn movel_livre_so_aceita_nome_e_movel_que_nao_existe_e_recusado() {
    let mut s = Sessao::com_projeto(projeto_de_exemplo());
    let (livre, _) = {
        let mut p: Projeto = s.projeto().clone();
        let base = p.moveis().iter().next().map(|(id, _)| id).unwrap();
        let mut copia = p.obter(base).unwrap().clone();
        copia.receita = None;
        copia.nome = "Livre".into();
        copia.numero = 0;
        let (id, _) = p
            .transacao("livre", |tx| Ok(tx.inserir_movel(copia)))
            .unwrap();
        s = Sessao::com_projeto(p);
        (id, ())
    };
    assert_eq!(
        s.editar_movel(
            livre,
            EdicaoDoMovel::Tampo {
                trecho: 0,
                tampo: modelo::Tampo::Nenhum
            }
        )
        .unwrap_err(),
        ErroEdicao::MovelLivre
    );
    assert!(s.parametros_do_movel(livre).is_none());
    s.editar_movel(livre, EdicaoDoMovel::Nome("Livre 2".into()))
        .unwrap();
    assert_eq!(s.projeto().obter(livre).unwrap().nome, "Livre 2");
    let ninguem: Id<Movel> = Id::novo();
    assert_eq!(
        s.editar_movel(ninguem, EdicaoDoMovel::Nome("x".into()))
            .unwrap_err(),
        ErroEdicao::MovelInexistente
    );
}

#[test]
fn recalcular_poe_o_movel_de_motor_antigo_na_versao_de_agora_num_passo_so() {
    let (s, m, _) = com_balcao();
    // Um projeto aberto de um arquivo gravado por um motor mais antigo.
    let mut projeto = s.projeto().clone();
    let mut antigo = projeto.obter(m).unwrap().clone();
    antigo.receita.as_mut().unwrap().motor = 0;
    let (_, _) = projeto
        .transacao("simular motor antigo", |tx| {
            tx.substituir(m, antigo)?;
            Ok(())
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    assert!(s.parametros_do_movel(m).unwrap().motor_defasado);
    let passos = s.historico().passos_desfazer();
    let antes = s.projeto().clone();

    s.editar_movel(m, EdicaoDoMovel::Recalcular).unwrap();
    assert!(!s.parametros_do_movel(m).unwrap().motor_defasado);
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    assert_eq!(s.mensagem(), "Recalcular Balcão");
    s.projeto().validar().unwrap();

    s.desfazer().unwrap();
    assert_eq!(s.projeto(), &antes);
    assert!(s.parametros_do_movel(m).unwrap().motor_defasado);
}

#[test]
fn juntar_vao_com_uma_porta_em_cada_parte_nao_deixa_duas_frentes_no_mesmo_vao() {
    let (mut s, m, c) = com_balcao();
    // Tira o par de portas de partida e divide o vão em duas partes com uma porta em cada.
    let no_par = s.parametros_do_movel(m).unwrap().frentes[0].no;
    s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no: no_par })
        .unwrap();
    let raiz = s.parametros_do_movel(m).unwrap().vaos[0].no;
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: raiz,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    let vaos = s.parametros_do_movel(m).unwrap().vaos;
    let dobradica = s.trazer_item_do_catalogo(&c, "DOB-35").unwrap();
    for parte in [vaos[1].no, vaos[2].no] {
        s.editar_movel(
            m,
            EdicaoDoMovel::AdicionarFrente {
                cobre: vec![parte],
                tipo: TipoFrente::Porta {
                    lado: modelo::LadoPorta::Esquerda,
                },
                dobradica: Some(dobradica),
                puxador: None,
            },
        )
        .unwrap();
    }
    assert_eq!(s.parametros_do_movel(m).unwrap().frentes.len(), 2);

    let r = s
        .editar_movel(m, EdicaoDoMovel::JuntarVao { no: raiz })
        .unwrap();
    // Ficou uma frente só sobre o vão inteiro, e o motor não reclama de frente repetida.
    let frentes = s.parametros_do_movel(m).unwrap().frentes;
    assert_eq!(frentes.len(), 1, "{frentes:?}");
    assert_eq!(frentes[0].cobre, vec![raiz]);
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    s.projeto().validar().unwrap();

    // Desfazer devolve as duas portas.
    s.desfazer().unwrap();
    assert_eq!(s.parametros_do_movel(m).unwrap().frentes.len(), 2);
}

// ------------------------------------------------------------------ módulos novos

/// As pendências do motor para o móvel agora (recalcula num passo, sem mudar nada).
fn pendencias_do_motor(s: &mut Sessao, m: Id<Movel>) -> Vec<String> {
    s.editar_movel(m, EdicaoDoMovel::Recalcular)
        .unwrap()
        .pendencias()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Os achados da verificação de fabricação que citam o móvel.
fn achados_do_movel(s: &Sessao, m: Id<Movel>) -> Vec<chapas::Achado> {
    chapas::verificar(s.projeto())
        .into_iter()
        .filter(|a| a.movel == Some(m))
        .collect()
}

fn chapas_do_papel(s: &Sessao, m: Id<Movel>, papel: Papel) -> usize {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == papel)
        .count()
}

fn com_gaveteiro() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &c)
        .unwrap();
    (s, m, c)
}

#[test]
fn todos_os_pontos_de_partida_saem_sem_pendencia_e_sem_erro_de_fabricacao() {
    let c = catalogo();
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
        assert!(
            pendencias_do_motor(&mut s, m).is_empty(),
            "{partida:?} nasceu com pendência"
        );
        let achados = achados_do_movel(&s, m);
        let erros: Vec<_> = achados
            .iter()
            .filter(|a| a.nivel == chapas::verificacao::Nivel::Erro)
            .collect();
        assert!(erros.is_empty(), "{partida:?}: {erros:?}");
        // O único aviso conhecido de fábrica é o da porta larga do basculante (decisão de
        // produto em aberto, F2 da revisão do PR 40).
        if partida != PontoDePartida::AereoBasculante {
            assert!(achados.is_empty(), "{partida:?}: {achados:?}");
        }
    }
}

#[test]
fn balcao_misto_tem_porta_e_gavetas_lado_a_lado_sem_sobreposicao() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoMisto), &c)
        .unwrap();
    assert_eq!(chapas_do_papel(&s, m, Papel::Porta), 1);
    assert_eq!(chapas_do_papel(&s, m, Papel::FrenteGaveta), 3);
    assert_eq!(chapas_do_papel(&s, m, Papel::Divisoria), 1);
    let x = |papel: Papel| -> Vec<(Medida, Medida)> {
        s.projeto()
            .chapas_do_movel(m)
            .filter(|(_, ch)| ch.papel == papel)
            .map(|(_, ch)| {
                let b = caixa_envolvente(ch).unwrap();
                (b.min[0], b.max[0])
            })
            .collect()
    };
    let porta = x(Papel::Porta)[0];
    for gaveta in x(Papel::FrenteGaveta) {
        assert!(porta.1 <= gaveta.0, "{porta:?} encosta em {gaveta:?}");
    }
}

// ------------------------------------------------------------------ prateleira fixa

#[test]
fn prateleira_fixa_gera_a_peca_e_desfaz_e_refaz_num_passo_so() {
    let (mut s, m, _c) = com_balcao();
    s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    assert_eq!(chapas_do_papel(&s, m, Papel::PrateleiraFixa), 0);
    let antes = movel_receita(&s, m);
    let passos = s.historico().passos_desfazer();

    let r = s
        .editar_movel(
            m,
            EdicaoDoMovel::PrateleiraFixa {
                no: 0,
                altura: Medida::de_decimos(3000),
            },
        )
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    assert_eq!(chapas_do_papel(&s, m, Papel::PrateleiraFixa), 1);
    assert!(achados_do_movel(&s, m).is_empty());
    let depois = movel_receita(&s, m);
    s.projeto().validar().unwrap();

    s.desfazer().unwrap();
    assert_eq!(movel_receita(&s, m), antes);
    assert_eq!(chapas_do_papel(&s, m, Papel::PrateleiraFixa), 0);
    s.refazer().unwrap();
    assert_eq!(movel_receita(&s, m), depois);
    assert_eq!(chapas_do_papel(&s, m, Papel::PrateleiraFixa), 1);

    // Duas prateleiras fixas no mesmo vão são aceitas.
    s.editar_movel(
        m,
        EdicaoDoMovel::PrateleiraFixa {
            no: 0,
            altura: Medida::de_decimos(5000),
        },
    )
    .unwrap();
    assert_eq!(chapas_do_papel(&s, m, Papel::PrateleiraFixa), 2);
    assert!(achados_do_movel(&s, m).is_empty());
}

#[test]
fn prateleira_fixa_num_vao_com_regulaveis_e_recusada_sem_deixar_erro_no_vao() {
    // O balcão de fábrica já nasce com 1 prateleira regulável no vão 0.
    let (mut s, m, _c) = com_balcao();
    let antes = s.projeto().clone();
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::PrateleiraFixa {
                no: 0,
                altura: Medida::de_decimos(3000),
            },
        )
        .unwrap_err();
    assert!(
        matches!(erro, ErroEdicao::VaoOcupado { no: 0, .. }),
        "{erro:?}"
    );
    assert!(erro.to_string().contains("reguláveis"), "{erro}");
    assert!(
        s.mensagem().contains("Não foi possível"),
        "{}",
        s.mensagem()
    );
    assert_eq!(*s.projeto(), antes, "a recusa não muda o projeto");
    assert!(achados_do_movel(&s, m).is_empty());

    // A ordem inversa: com a fixa no vão, as reguláveis são recusadas.
    s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::PrateleiraFixa {
            no: 0,
            altura: Medida::de_decimos(3000),
        },
    )
    .unwrap();
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::Prateleiras {
                no: 0,
                quantidade: 2,
            },
        )
        .unwrap_err();
    assert!(
        matches!(erro, ErroEdicao::VaoOcupado { no: 0, .. }),
        "{erro:?}"
    );
    assert!(erro.to_string().contains("fixa"), "{erro}");
    // Tirar (0) continua valendo.
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: 0,
            quantidade: 0,
        },
    )
    .unwrap();
    assert!(achados_do_movel(&s, m).is_empty());
}

#[test]
fn prateleira_fixa_outras_recusas() {
    let (mut s, m, _c) = com_balcao();
    s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    let antes = s.projeto().clone();
    for altura in [Medida::ZERO, Medida::de_decimos(-100)] {
        assert!(matches!(
            s.editar_movel(m, EdicaoDoMovel::PrateleiraFixa { no: 0, altura })
                .unwrap_err(),
            ErroEdicao::MedidaInvalida(_)
        ));
    }
    assert_eq!(
        s.editar_movel(
            m,
            EdicaoDoMovel::PrateleiraFixa {
                no: 99,
                altura: Medida::de_decimos(3000)
            }
        )
        .unwrap_err(),
        ErroEdicao::VaoInexistente(99)
    );
    assert_eq!(*s.projeto(), antes);
    // Com gaveteiro no vão.
    let (mut g, mg, _) = com_gaveteiro();
    assert!(matches!(
        g.editar_movel(
            mg,
            EdicaoDoMovel::PrateleiraFixa {
                no: 0,
                altura: Medida::de_decimos(3000)
            }
        )
        .unwrap_err(),
        ErroEdicao::VaoOcupado { no: 0, .. }
    ));
    // Vão dividido.
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    assert_eq!(
        s.editar_movel(
            m,
            EdicaoDoMovel::PrateleiraFixa {
                no: 0,
                altura: Medida::de_decimos(3000)
            }
        )
        .unwrap_err(),
        ErroEdicao::VaoDividido(0)
    );
    // Uma das partes aceita.
    let parte = s.parametros_do_movel(m).unwrap().vaos[1].no;
    s.editar_movel(
        m,
        EdicaoDoMovel::PrateleiraFixa {
            no: parte,
            altura: Medida::de_decimos(3000),
        },
    )
    .unwrap();
    assert_eq!(chapas_do_papel(&s, m, Papel::PrateleiraFixa), 1);
}

#[test]
fn prateleira_fixa_acima_do_vao_vira_pendencia_e_o_painel_mostra_a_altura() {
    let (mut s, m, _c) = com_balcao();
    s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    let r = s
        .editar_movel(
            m,
            EdicaoDoMovel::PrateleiraFixa {
                no: 0,
                altura: Medida::de_decimos(50000),
            },
        )
        .unwrap();
    assert_eq!(r.pendencias().len(), 1, "{:?}", r.pendencias());
    assert_eq!(chapas_do_papel(&s, m, Papel::PrateleiraFixa), 0);
    s.projeto().validar().unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::PrateleiraFixa {
            no: 0,
            altura: Medida::de_decimos(3000),
        },
    )
    .unwrap();
    let vaos = s.parametros_do_movel(m).unwrap().vaos;
    let ConteudoDoVao::Livre(itens) = &vaos[0].conteudo else {
        panic!()
    };
    assert_eq!(itens[0].1, "Prateleira fixa a 5000 mm");
    assert_eq!(itens[1].1, "Prateleira fixa a 300 mm");
}

// ------------------------------------------------------------------ gavetas

/// A altura (em Z) de cada chapa do papel, em ordem de índice de chave.
fn alturas_do_papel(s: &Sessao, m: Id<Movel>, papel: Papel) -> Vec<Medida> {
    let mut v: Vec<(u16, Medida)> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == papel)
        .map(|(_, c)| {
            let caixa = caixa_envolvente(c).unwrap();
            (c.chave().unwrap().indice, caixa.max[2] - caixa.min[2])
        })
        .collect();
    v.sort_by_key(|(i, _)| *i);
    v.into_iter().map(|(_, h)| h).collect()
}

fn fixa(mm: i32) -> Tamanho {
    Tamanho::Fixo(Medida::de_decimos(mm * 10))
}

fn altura_da_gaveta(indice: usize, altura: Tamanho) -> EdicaoDoMovel {
    EdicaoDoMovel::AlturaFrenteGaveta {
        vao: 0,
        item: 1,
        indice,
        altura,
    }
}

#[test]
fn altura_da_frente_de_gaveta_aplica_preserva_as_outras_e_desfaz_e_refaz() {
    let (mut s, m, _c) = com_gaveteiro();
    let antes = movel_receita(&s, m);
    let passos = s.historico().passos_desfazer();
    let r = s.editar_movel(m, altura_da_gaveta(0, fixa(160))).unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    let (item, frentes) = s.parametros_do_movel(m).unwrap().vaos[0]
        .frentes_do_gaveteiro
        .clone()
        .unwrap();
    assert_eq!(item, 1);
    assert_eq!(
        frentes,
        vec![fixa(160), Tamanho::Proporcao(1), Tamanho::Proporcao(2)]
    );
    // O que está no campo é o que foi gerado.
    assert_eq!(
        alturas_do_papel(&s, m, Papel::FrenteGaveta)[0],
        Medida::de_decimos(1600)
    );
    let depois = movel_receita(&s, m);
    s.projeto().validar().unwrap();

    s.desfazer().unwrap();
    assert_eq!(movel_receita(&s, m), antes);
    s.refazer().unwrap();
    assert_eq!(movel_receita(&s, m), depois);
    assert_eq!(
        alturas_do_papel(&s, m, Papel::FrenteGaveta)[0],
        Medida::de_decimos(1600)
    );

    // Proporção nova também.
    s.editar_movel(m, altura_da_gaveta(1, Tamanho::Proporcao(3)))
        .unwrap();
    assert_eq!(
        s.parametros_do_movel(m).unwrap().vaos[0]
            .frentes_do_gaveteiro
            .clone()
            .unwrap()
            .1[1],
        Tamanho::Proporcao(3)
    );
}

#[test]
fn altura_da_frente_de_gaveta_recusas_simples() {
    let (mut s, m, _c) = com_gaveteiro();
    let antes = s.projeto().clone();
    assert!(matches!(
        s.editar_movel(m, altura_da_gaveta(0, Tamanho::Proporcao(0)))
            .unwrap_err(),
        ErroEdicao::MedidaInvalida(_)
    ));
    for h in [Medida::ZERO, Medida::de_decimos(-10)] {
        assert!(matches!(
            s.editar_movel(m, altura_da_gaveta(0, Tamanho::Fixo(h)))
                .unwrap_err(),
            ErroEdicao::MedidaInvalida(_)
        ));
    }
    let erro = s
        .editar_movel(m, altura_da_gaveta(3, fixa(100)))
        .unwrap_err();
    assert_eq!(erro, ErroEdicao::GavetaInexistente(3));
    assert_eq!(erro.to_string(), "o gaveteiro não tem a gaveta 4");
    assert_eq!(
        s.editar_movel(
            m,
            EdicaoDoMovel::AlturaFrenteGaveta {
                vao: 0,
                item: 77,
                indice: 0,
                altura: fixa(100)
            }
        )
        .unwrap_err(),
        ErroEdicao::ItemInexistente(77)
    );
    assert_eq!(
        s.editar_movel(
            m,
            EdicaoDoMovel::AlturaFrenteGaveta {
                vao: 55,
                item: 1,
                indice: 0,
                altura: fixa(100)
            }
        )
        .unwrap_err(),
        ErroEdicao::VaoInexistente(55)
    );
    assert_eq!(*s.projeto(), antes);

    // Vão dividido: o gaveteiro é do vão de dentro.
    let (mut b, mb, _) = com_balcao();
    b.editar_movel(
        mb,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    assert_eq!(
        b.editar_movel(mb, altura_da_gaveta(0, fixa(100)))
            .unwrap_err(),
        ErroEdicao::VaoDividido(0)
    );
}

#[test]
fn alturas_de_gaveta_que_nao_cabem_sao_recusadas_com_a_conta_do_motor() {
    let (mut s, m, _c) = com_gaveteiro();
    // A primeira de 300 mm cabe (sobram 405 para as outras duas)...
    s.editar_movel(m, altura_da_gaveta(0, fixa(300))).unwrap();
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    // ...a segunda de 400 mm deixaria a terceira (proporcional) sem espaço.
    let erro = s
        .editar_movel(m, altura_da_gaveta(1, fixa(400)))
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::GaveteiroNaoCabe(_)), "{erro:?}");
    assert!(erro.to_string().contains("não cabe"), "{erro}");
    assert!(
        s.mensagem().contains("Não foi possível"),
        "{}",
        s.mensagem()
    );
    assert_eq!(*s.projeto(), antes, "a recusa não muda o projeto");
    assert_eq!(s.historico().passos_desfazer(), passos);
    // As frentes continuam todas geradas, com as caixas das gavetas.
    assert_eq!(chapas_do_papel(&s, m, Papel::FrenteGaveta), 3);
    assert!(pendencias_do_motor(&mut s, m).is_empty());

    // Uma frente baixa demais para a caixa da gaveta (mínimo do padrão: 60 mm).
    let erro = s
        .editar_movel(m, altura_da_gaveta(1, fixa(30)))
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::GaveteiroNaoCabe(_)), "{erro:?}");
    assert_eq!(chapas_do_papel(&s, m, Papel::FrenteGaveta), 3);
}

#[test]
fn altura_fixa_que_o_motor_nao_respeitaria_e_recusada_para_o_campo_nao_mentir() {
    let (mut s, m, _c) = com_gaveteiro();
    s.editar_movel(m, altura_da_gaveta(0, fixa(150))).unwrap();
    s.editar_movel(m, altura_da_gaveta(1, fixa(150))).unwrap();
    let antes = s.projeto().clone();
    // As três em 150: a última sairia com a sobra (411 mm), não com 150.
    let erro = s
        .editar_movel(m, altura_da_gaveta(2, fixa(150)))
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::GaveteiroNaoCabe(_)), "{erro:?}");
    let frase = erro.to_string();
    assert!(frase.contains("gaveta 3"), "{frase}");
    assert!(frase.contains("proporcional"), "{frase}");
    assert_eq!(*s.projeto(), antes);

    // Toda fixa mas somando o espaço exato: o campo e a peça concordam, e é aceito.
    let ultima = alturas_do_papel(&s, m, Papel::FrenteGaveta)[2];
    s.editar_movel(m, altura_da_gaveta(2, Tamanho::Fixo(ultima)))
        .unwrap();
    assert_eq!(alturas_do_papel(&s, m, Papel::FrenteGaveta)[2], ultima);
    s.projeto().validar().unwrap();
}

#[test]
fn a_recusa_de_gaveta_que_nao_cabe_diz_qual_gaveta_ficou_baixa() {
    let (mut s, m, _c) = com_gaveteiro();
    let antes = s.projeto().clone();
    // A primeira de 400 mm deixa as outras duas com 150 mm de frente e 60 mm de caixa: quem
    // fica baixa demais é a gaveta 2 (a primeira a sofrer), não a que a pessoa editou.
    let erro = s
        .editar_movel(m, altura_da_gaveta(0, fixa(400)))
        .unwrap_err();
    let ErroEdicao::GaveteiroNaoCabe(frase) = &erro else {
        panic!("{erro:?}")
    };
    assert!(frase.starts_with("a gaveta 2 não cabe no vão: "), "{frase}");
    assert!(frase.contains("baixa demais"), "{frase}");
    assert_eq!(*s.projeto(), antes);

    // Editando a própria gaveta que fica baixa, a frase cita essa gaveta.
    let erro = s
        .editar_movel(m, altura_da_gaveta(1, fixa(30)))
        .unwrap_err();
    assert!(
        erro.to_string().starts_with("a gaveta 2 não cabe"),
        "{erro}"
    );
}

#[test]
fn a_recusa_cita_a_gaveta_que_passou_a_falhar_e_nao_uma_que_ja_estava_baixa() {
    let (mut s, m, _c) = com_gaveteiro();
    s.editar_movel(m, altura_da_gaveta(0, Tamanho::Proporcao(1)))
        .unwrap();
    s.editar_movel(m, altura_da_gaveta(1, Tamanho::Proporcao(3)))
        .unwrap();
    s.editar_movel(m, altura_da_gaveta(2, fixa(250))).unwrap();
    // O móvel baixa: a gaveta 1 (proporcional) já fica sem caber, antes de qualquer edição.
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: None,
            altura: Some(Medida::de_decimos(4600)),
            profundidade: None,
        },
    )
    .unwrap();
    let antes = s.projeto().clone();
    let erro = s
        .editar_movel(m, altura_da_gaveta(2, fixa(350)))
        .unwrap_err();
    let ErroEdicao::GaveteiroNaoCabe(frase) = &erro else {
        panic!("{erro:?}")
    };
    assert!(frase.starts_with("a gaveta 2 não cabe no vão: "), "{frase}");
    assert_eq!(*s.projeto(), antes);
}

/// Põe um ajuste manual de +2 mm de comprimento na frente de gaveta `indice` do gaveteiro.
fn com_ajuste_na_frente(s: Sessao, m: Id<Movel>, indice: u16) -> Sessao {
    use modelo::{Ajuste, Alvo, Campo, Chave, Mudanca, Valor};
    let mut projeto = s.projeto().clone();
    let mut movel = projeto.obter(m).unwrap().clone();
    movel.ajustes.push(Ajuste {
        alvo: Alvo::Chapa(Chave::nova(1, Papel::FrenteGaveta, indice)),
        mudanca: Mudanca::Medida {
            campo: Campo::Comprimento,
            valor: Valor::Somar(Medida::de_decimos(20)),
        },
    });
    projeto
        .transacao("ajuste", |tx| {
            tx.substituir(m, movel)?;
            Ok(())
        })
        .unwrap();
    Sessao::com_projeto(projeto)
}

#[test]
fn ajuste_manual_na_frente_nao_trava_a_edicao_das_gavetas() {
    let (mut s, m, _c) = com_gaveteiro();
    s.editar_movel(m, altura_da_gaveta(0, fixa(150))).unwrap();
    let mut s = com_ajuste_na_frente(s, m, 0);
    s.editar_movel(m, EdicaoDoMovel::Recalcular).unwrap();
    // A frente sai com 152 mm por causa do ajuste, e as outras gavetas são proporcionais.
    assert_eq!(
        alturas_do_papel(&s, m, Papel::FrenteGaveta)[0],
        Medida::de_decimos(1520)
    );
    s.editar_movel(m, altura_da_gaveta(1, Tamanho::Proporcao(2)))
        .unwrap();
    s.editar_movel(m, altura_da_gaveta(2, Tamanho::Proporcao(1)))
        .unwrap();
    // Mudar a própria gaveta ajustada também passa.
    s.editar_movel(m, altura_da_gaveta(0, fixa(160))).unwrap();
}

#[test]
fn com_todas_as_alturas_fixas_o_ajuste_manual_nao_vira_a_frase_da_sobra() {
    // Todas fixas e somando o espaço exato: aceito, com ou sem ajuste.
    let (mut s, m, _c) = com_gaveteiro();
    s.editar_movel(m, altura_da_gaveta(0, fixa(150))).unwrap();
    s.editar_movel(m, altura_da_gaveta(1, fixa(150))).unwrap();
    let ultima = alturas_do_papel(&s, m, Papel::FrenteGaveta)[2];
    s.editar_movel(m, altura_da_gaveta(2, Tamanho::Fixo(ultima)))
        .unwrap();
    let mut s = com_ajuste_na_frente(s, m, 0);
    s.editar_movel(m, altura_da_gaveta(1, fixa(150))).unwrap();
    // E a conferência da sobra continua valendo: 150 + 150 + 150 não soma o espaço.
    let erro = s
        .editar_movel(m, altura_da_gaveta(2, fixa(150)))
        .unwrap_err();
    assert!(erro.to_string().contains("gaveta 3"), "{erro}");
    assert!(erro.to_string().contains("proporcional"), "{erro}");
}

#[test]
fn copias_do_catalogo_de_uma_acao_recusada_saem_e_as_de_uma_aceita_ficam() {
    let (mut s, _m, c) = com_balcao();
    s.tomar_registros();
    let antes = s.projeto().clone();
    let (alterado, passos) = (s.alterado(), s.historico().passos_desfazer());

    // Falhou depois de trazer a corrediça: ela sai, sem rastro na fila nem no histórico.
    let r: Result<(), ErroEdicao> = s.desfazendo_copias_se_falhar(|s| {
        s.trazer_item_do_catalogo(&c, "COR-45")?;
        s.trazer_material_do_catalogo(&c, "MDF-M18")?;
        Err(ErroEdicao::GavetasInvalidas(13))
    });
    assert_eq!(r, Err(ErroEdicao::GavetasInvalidas(13)));
    assert_eq!(*s.projeto(), antes);
    assert!(!s.tem_registros_pendentes());
    assert_eq!(s.alterado(), alterado);
    assert_eq!(s.historico().passos_desfazer(), passos);

    // Deu certo: as cópias ficam e vão para o arquivo.
    let cor = s
        .desfazendo_copias_se_falhar(|s| s.trazer_item_do_catalogo(&c, "COR-45"))
        .unwrap();
    assert!(s.projeto().itens_ferragem().contem(cor));
    assert!(s.tem_registros_pendentes());
    assert!(s.alterado());

    // O que o projeto já tinha não é tirado por uma falha: só a cópia nova.
    s.tomar_registros();
    let com_corredica = s.projeto().clone();
    let r: Result<(), ErroEdicao> = s.desfazendo_copias_se_falhar(|s| {
        assert_eq!(s.trazer_item_do_catalogo(&c, "COR-45")?, cor);
        Err(ErroEdicao::MovelInexistente)
    });
    assert!(r.is_err());
    assert_eq!(*s.projeto(), com_corredica);
    s.projeto().validar().unwrap();
}

#[test]
fn recusa_depois_de_edicao_aceita_nao_reverte_nada_e_o_desfazer_continua_valendo() {
    let (mut s, m, c) = com_gaveteiro();
    s.tomar_registros();
    // Uma edição aceita seguida de um erro dentro de `f`, e uma cópia do catálogo no meio.
    let r: Result<(), ErroEdicao> = s.desfazendo_copias_se_falhar(|s| {
        s.trazer_item_do_catalogo(&c, "COR-45")?;
        s.editar_movel(m, altura_da_gaveta(0, fixa(150)))?;
        Err(ErroEdicao::MovelInexistente)
    });
    assert_eq!(r, Err(ErroEdicao::MovelInexistente));
    // A edição aceita segue no projeto e no histórico, e a cópia que ela pode usar também.
    assert_eq!(s.historico().passos_desfazer(), 2);
    assert_eq!(
        pedidas_e_geradas(&s, m).0[0],
        fixa(150),
        "a edição aceita fica"
    );
    assert!(s.tem_registros_pendentes());
    s.projeto().validar().unwrap();

    // Desfazer funciona (antes ficava travado em "o registro não confere") e refazer volta.
    assert!(s.desfazer().is_some(), "{}", s.mensagem());
    assert_ne!(pedidas_e_geradas(&s, m).0[0], fixa(150));
    assert!(s.refazer().is_some(), "{}", s.mensagem());
    assert_eq!(pedidas_e_geradas(&s, m).0[0], fixa(150));
    assert!(s.desfazer().is_some(), "{}", s.mensagem());
    s.projeto().validar().unwrap();
}

/// As alturas das frentes de gaveta que o painel recebe (a pedida e a da peça gerada).
fn pedidas_e_geradas(s: &Sessao, m: Id<Movel>) -> (Vec<Tamanho>, Vec<Option<Medida>>) {
    let v = &s.parametros_do_movel(m).unwrap().vaos[0];
    (
        v.frentes_do_gaveteiro.clone().unwrap().1,
        v.alturas_geradas.clone(),
    )
}

#[test]
fn o_painel_recebe_a_altura_gerada_da_gaveta_mesmo_quando_ela_difere_da_pedida() {
    let (mut s, m, _c) = com_gaveteiro();
    s.editar_movel(m, altura_da_gaveta(0, fixa(150))).unwrap();
    s.editar_movel(m, altura_da_gaveta(1, fixa(150))).unwrap();
    let ultima = alturas_do_papel(&s, m, Papel::FrenteGaveta)[2];
    s.editar_movel(m, altura_da_gaveta(2, Tamanho::Fixo(ultima)))
        .unwrap();
    // Aceito: o campo e a peça concordam.
    let (pedidas, geradas) = pedidas_e_geradas(&s, m);
    assert_eq!(pedidas[2], Tamanho::Fixo(ultima));
    assert_eq!(
        geradas,
        vec![
            Some(Medida::de_decimos(1500)),
            Some(Medida::de_decimos(1500)),
            Some(ultima)
        ]
    );

    // A altura do móvel sobe: a gaveta 3 continua pedida em `ultima`, mas a peça fica maior.
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: None,
            altura: Some(Medida::de_decimos(8000)),
            profundidade: None,
        },
    )
    .unwrap();
    let (pedidas, geradas) = pedidas_e_geradas(&s, m);
    assert_eq!(
        pedidas[2],
        Tamanho::Fixo(ultima),
        "o pedido não muda sozinho"
    );
    let gerada = geradas[2].unwrap();
    assert!(gerada > ultima, "{gerada} deveria passar de {ultima}");
    assert_eq!(alturas_do_papel(&s, m, Papel::FrenteGaveta)[2], gerada);
    assert_eq!(geradas[0], Some(Medida::de_decimos(1500)));

    // Sem gaveteiro, a lista vem vazia.
    let (mut b, mb, _) = com_balcao();
    b.editar_movel(mb, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    assert!(
        b.parametros_do_movel(mb).unwrap().vaos[0]
            .alturas_geradas
            .is_empty()
    );
}

#[test]
fn numero_de_gavetas_alem_do_que_cabe_e_recusado_dizendo_quantas_cabem() {
    let (mut s, m, c) = com_balcao();
    s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no: 2 })
        .unwrap();
    let cor = s.trazer_item_do_catalogo(&c, "COR-45").unwrap();
    let pedir = |n: u8| EdicaoDoMovel::AdicionarGaveteiro {
        no: 0,
        gavetas: n,
        corredica: cor,
        puxador: None,
    };
    let antes = s.projeto().clone();
    let erro = s.editar_movel(m, pedir(12)).unwrap_err();
    let ErroEdicao::GaveteiroNaoCabe(frase) = &erro else {
        panic!("{erro:?}")
    };
    assert!(frase.contains("12 gavetas não cabem"), "{frase}");
    assert!(frase.contains("no máximo"), "{frase}");
    assert_eq!(*s.projeto(), antes, "a recusa não muda o projeto");
    assert_eq!(chapas_do_papel(&s, m, Papel::FrenteGaveta), 0);

    // O máximo que a frase diz é o que cabe, e uma a mais não cabe.
    let max: u8 = frase
        .split("no máximo ")
        .nth(1)
        .and_then(|r| r.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{frase}"));
    assert!((3..12).contains(&max), "{max}");
    assert!(s.editar_movel(m, pedir(max + 1)).is_err());
    let r = s.editar_movel(m, pedir(max)).unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(
        chapas_do_papel(&s, m, Papel::FrenteGaveta),
        usize::from(max)
    );
    assert_eq!(
        chapas_do_papel(&s, m, Papel::LateralGaveta),
        2 * usize::from(max)
    );
    assert!(
        achados_do_movel(&s, m)
            .iter()
            .all(|a| a.nivel != chapas::verificacao::Nivel::Erro)
    );
    // Fora de 1 a 12 segue sendo a recusa de sempre.
    s.desfazer().unwrap();
    assert_eq!(
        s.editar_movel(m, pedir(13)).unwrap_err(),
        ErroEdicao::GavetasInvalidas(13)
    );
}

// ------------------------------------------------------------------ inserir com medidas

#[test]
fn inserir_com_medidas_usa_as_medidas_num_passo_so() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let passos = s.historico().passos_desfazer();
    let (m, r) = s
        .inserir_movel_com_medidas(
            &pedido(PontoDePartida::Balcao),
            &c,
            [
                Some(Medida::de_decimos(12000)),
                None,
                Some(Medida::de_decimos(6000)),
            ],
        )
        .unwrap();
    assert!(r.pendencias().is_empty());
    assert_eq!(s.mensagem(), "Inserido: Balcão");
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!(p.largura, Medida::de_decimos(12000));
    assert_eq!(p.altura, Medida::de_decimos(7200), "a de fábrica");
    assert_eq!(p.profundidade, Medida::de_decimos(6000));
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    s.desfazer().unwrap();
    assert!(s.projeto().moveis().is_empty());
}

#[test]
fn inserir_com_medidas_recusa_medida_zero_ou_negativa_sem_mudar_nada() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    for ruim in [Medida::ZERO, Medida::de_decimos(-10)] {
        for i in 0..3 {
            let mut medidas = [None; 3];
            medidas[i] = Some(ruim);
            let erro = s
                .inserir_movel_com_medidas(&pedido(PontoDePartida::Balcao), &c, medidas)
                .unwrap_err();
            assert!(matches!(erro, ErroEdicao::MedidaInvalida(_)), "{erro:?}");
        }
    }
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn inserir_com_medidas_que_geram_pendencia_mostra_as_pendencias() {
    let c = catalogo();
    let mut s = Sessao::nova();
    // O gaveteiro com 150 mm de altura: as frentes saem baixas demais para a caixa da gaveta.
    let (m, r) = s
        .inserir_movel_com_medidas(
            &pedido(PontoDePartida::Gaveteiro),
            &c,
            [None, Some(Medida::de_decimos(1500)), None],
        )
        .unwrap();
    assert!(!r.pendencias().is_empty());
    let n = r.pendencias().len();
    assert_eq!(
        s.mensagem(),
        format!(
            "Inserido: Balcão gaveteiro: {n} {} do motor, veja no painel",
            if n == 1 { "pendência" } else { "pendências" }
        )
    );
    // São as mesmas que um recálculo mostra.
    assert_eq!(pendencias_do_motor(&mut s, m).len(), n);
    s.projeto().validar().unwrap();

    // `inserir_movel_de_partida` (medidas de fábrica) devolve só o id, sem aviso.
    let mut limpo = Sessao::nova();
    limpo
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &c)
        .unwrap();
    assert_eq!(limpo.mensagem(), "Inserido: Balcão gaveteiro");
}

// ------------------------------------------------------------------ corrediça

/// O código da corrediça do primeiro gaveteiro da receita (em qualquer vão).
fn corredica_do_movel(s: &Sessao, m: Id<Movel>) -> String {
    fn procurar(v: &modelo::Vao) -> Option<Id<ItemFerragem>> {
        match &v.conteudo {
            modelo::Conteudo::Livre(itens) => itens.iter().find_map(|i| match i {
                modelo::Item::Gaveteiro { corredica, .. } => Some(*corredica),
                _ => None,
            }),
            modelo::Conteudo::Dividido { partes, .. } => {
                partes.iter().find_map(|p| procurar(&p.vao))
            }
        }
    }
    let id = procurar(&movel_receita(s, m).trechos[0].interior).expect("sem gaveteiro");
    s.projeto().obter(id).unwrap().codigo.clone()
}

#[test]
fn a_insercao_usa_a_corredica_que_o_projeto_ja_tem_senao_a_primeira_do_catalogo() {
    let mut c = catalogo();
    c.itens
        .insert(0, item("COR-BARATA", RegraFuracao::corredica_telescopica()));

    // Projeto sem corrediça: a primeira do catálogo.
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &c)
        .unwrap();
    assert_eq!(corredica_do_movel(&s, m), "COR-BARATA");

    // Projeto que já usa a COR-45 (por exemplo, posta pelo botão "Gaveteiro"): a mesma regra
    // do botão, a do projeto, sem copiar outra corrediça.
    let mut s = Sessao::nova();
    s.trazer_item_do_catalogo(&c, "COR-45").unwrap();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoMisto), &c)
        .unwrap();
    assert_eq!(corredica_do_movel(&s, m), "COR-45");
    let corredicas = s
        .projeto()
        .itens_ferragem()
        .iter()
        .filter(|(_, i)| matches!(i.regra, RegraFuracao::CorredicaTelescopica(_)))
        .count();
    assert_eq!(corredicas, 1);
}

#[test]
fn catalogo_sem_corredica_recusa_o_modulo_com_gavetas_e_nao_muda_nada() {
    let mut c = catalogo();
    c.itens
        .retain(|i| !matches!(i.regra, RegraFuracao::CorredicaTelescopica(_)));
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    for partida in [PontoDePartida::Gaveteiro, PontoDePartida::BalcaoMisto] {
        let erro = s
            .inserir_movel_de_partida(&pedido(partida), &c)
            .unwrap_err();
        assert!(matches!(erro, ErroEdicao::Catalogo(_)), "{erro:?}");
        assert!(erro.to_string().contains("corrediça"), "{erro}");
    }
    assert_eq!(*s.projeto(), antes);
    // Os que não têm gavetas seguem entrando.
    s.inserir_movel_de_partida(&pedido(PontoDePartida::Nicho), &c)
        .unwrap();
}

// ------------------------------------------------------------------ trechos

/// A sessão com um balcão de 2 trechos (A de 800 e B de 600 de largura), pelo caminho do
/// modelo: segundo trecho copiado do primeiro, com nós novos, e chapas recalculadas.
fn com_balcao_de_dois_trechos() -> (Sessao, Id<Movel>) {
    let (s, m, _) = com_balcao();
    let mut p = s.projeto().clone();
    p.transacao("segundo trecho", |tx| {
        tx.alterar(m, |mv| {
            let r = mv.receita.as_mut().unwrap();
            let base = r.proximo_no;
            let mut t = r.trechos[0].clone();
            t.caixa.largura = Medida::de_decimos(6000);
            t.interior.no = base;
            match &mut t.interior.conteudo {
                modelo::Conteudo::Livre(itens) => match &mut itens[0] {
                    modelo::Item::PrateleirasRegulaveis { no, .. } => *no = base + 1,
                    outro => panic!("item inesperado {outro:?}"),
                },
                outro => panic!("conteúdo inesperado {outro:?}"),
            }
            t.frentes[0].no = base + 2;
            t.frentes[0].cobre = vec![base];
            r.trechos.push(t);
            r.proximo_no = base + 3;
        })
    })
    .unwrap();
    chapas::recalcular_movel(&mut p, m, &mut chapas::IdsAleatorios).unwrap();
    p.validar().unwrap();
    (Sessao::com_projeto(p), m)
}

fn trecho_da_chapa(c: &modelo::Chapa) -> usize {
    c.chave().map_or(0, |k| usize::from(k.trecho))
}

/// As chapas do trecho `t`: id, chave e a caixa envolvente.
fn chapas_do_trecho(p: &Projeto, m: Id<Movel>, t: usize) -> Vec<(Id<modelo::Chapa>, [Medida; 6])> {
    let mut v: Vec<_> = p
        .chapas_do_movel(m)
        .filter(|(_, c)| trecho_da_chapa(c) == t)
        .map(|(id, c)| {
            let cx = caixa_envolvente(c).unwrap();
            (
                id,
                [
                    cx.min[0], cx.min[1], cx.min[2], cx.max[0], cx.max[1], cx.max[2],
                ],
            )
        })
        .collect();
    v.sort_by_key(|(id, _)| *id);
    v
}

#[test]
fn elevacao_de_dois_trechos_tem_as_abas_a_e_b_e_valida_o_indice() {
    let (s, m) = com_balcao_de_dois_trechos();
    let mut e = editor::edicao_movel::EdicaoDaElevacao::nova(m);
    assert_eq!(e.trechos(s.projeto()), vec!["A".to_owned(), "B".to_owned()]);
    assert!(e.escolher_trecho(s.projeto(), 1));
    assert_eq!(e.trecho(), 1);
    assert!(!e.escolher_trecho(s.projeto(), 2));
    assert_eq!(e.trecho(), 1);
    assert!(e.escolher_trecho(s.projeto(), 0));
}

#[test]
fn a_frontal_mostra_so_as_pecas_do_trecho_escolhido() {
    let (s, m) = com_balcao_de_dois_trechos();
    let p = s.projeto();
    let par = cad2d::vistas::ParametrosVista::default();
    let mut e = editor::edicao_movel::EdicaoDaElevacao::nova(m);
    for t in [0, 1] {
        assert!(e.escolher_trecho(p, t));
        let f = e.frontal(p, &par);
        let esperadas: Vec<_> = chapas_do_trecho(p, m, t)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert!(!esperadas.is_empty());
        let mut vistas: Vec<_> = f.pecas.iter().map(|x| x.chapa).collect();
        vistas.sort();
        assert_eq!(vistas, esperadas, "trecho {t}");
        // O desenho começa no canto do trecho: nenhuma peça fora do retângulo da caixa dele.
        assert!(f.pecas.iter().all(|x| x.min.0 >= -1e-6 && x.min.1 >= -1e-6));
    }
    // Tudo junto são as chapas do móvel.
    assert_eq!(
        chapas_do_trecho(p, m, 0).len() + chapas_do_trecho(p, m, 1).len(),
        p.chapas_do_movel(m).count()
    );
}

#[test]
fn a_frontal_do_trecho_a_tem_as_pecas_manuais() {
    let (s, m) = com_balcao_de_dois_trechos();
    let mut p = s.projeto().clone();
    let (id, _) = chapas_do_trecho(&p, m, 0)[0];
    p.transacao("manual", |tx| {
        tx.alterar(id, |c| c.origem = modelo::Origem::Manual)
    })
    .unwrap();
    let par = cad2d::vistas::ParametrosVista::default();
    let mut e = editor::edicao_movel::EdicaoDaElevacao::nova(m);
    assert!(e.frontal(&p, &par).pecas.iter().any(|x| x.chapa == id));
    assert!(e.escolher_trecho(&p, 1));
    assert!(!e.frontal(&p, &par).pecas.iter().any(|x| x.chapa == id));
}

#[test]
fn operacao_de_caixa_no_trecho_b_nao_mexe_no_a_e_e_um_passo_so() {
    let (mut s, m) = com_balcao_de_dois_trechos();
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    let a_antes = chapas_do_trecho(&antes, m, 0);
    let b_antes = chapas_do_trecho(&antes, m, 1);
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 1,
            largura: Some(Medida::de_decimos(5000)),
            altura: None,
            profundidade: None,
        },
    )
    .unwrap();
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    let r = movel_receita(&s, m);
    assert_eq!(r.trechos[0].caixa.largura, Medida::de_decimos(8000));
    assert_eq!(r.trechos[1].caixa.largura, Medida::de_decimos(5000));
    assert_eq!(chapas_do_trecho(s.projeto(), m, 0), a_antes);
    assert_ne!(chapas_do_trecho(s.projeto(), m, 1), b_antes);
    // Tampo, base e laterais à vista também são por trecho.
    s.editar_movel(
        m,
        EdicaoDoMovel::Base {
            trecho: 1,
            base: Base::Chao,
        },
    )
    .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::LateralAVista {
            trecho: 1,
            esquerda: true,
            direita: false,
        },
    )
    .unwrap();
    let r = movel_receita(&s, m);
    assert_eq!(r.trechos[1].caixa.base, Base::Chao);
    assert_ne!(r.trechos[0].caixa.base, Base::Chao);
    assert_eq!(r.trechos[1].caixa.lateral_a_vista, [true, false]);
    assert_ne!(r.trechos[0].caixa.lateral_a_vista, [true, false]);
    // Desfazer volta um passo por vez, até o projeto de antes.
    for _ in 0..3 {
        s.desfazer().unwrap();
    }
    assert_eq!(s.historico().passos_desfazer(), passos);
    assert_eq!(
        movel_receita(&s, m),
        antes.obter(m).unwrap().receita.clone().unwrap()
    );
    assert_eq!(chapas_do_trecho(s.projeto(), m, 1), b_antes);
}

#[test]
fn trecho_que_nao_existe_e_erro_e_nao_muda_nada() {
    let (mut s, m) = com_balcao_de_dois_trechos();
    let passos = s.historico().passos_desfazer();
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::Tampo {
                trecho: 2,
                tampo: modelo::Tampo::Inteiro,
            },
        )
        .unwrap_err();
    assert_eq!(erro, ErroEdicao::TrechoInexistente(2));
    assert_eq!(s.historico().passos_desfazer(), passos);
}

#[test]
fn operacao_por_no_acha_o_trecho_pelo_no() {
    let (mut s, m) = com_balcao_de_dois_trechos();
    let r = movel_receita(&s, m);
    let raiz_b = r.trechos[1].interior.no;
    let a_antes = chapas_do_trecho(s.projeto(), m, 0);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: raiz_b,
            sentido: Sentido::Horizontal,
            partes: 2,
        },
    )
    .unwrap();
    let r = movel_receita(&s, m);
    assert!(matches!(
        r.trechos[1].interior.conteudo,
        modelo::Conteudo::Dividido { .. }
    ));
    assert!(matches!(
        r.trechos[0].interior.conteudo,
        modelo::Conteudo::Livre(_)
    ));
    assert_eq!(chapas_do_trecho(s.projeto(), m, 0), a_antes);
    // O painel lista os vãos dos dois trechos, com a caixa do trecho pedido.
    let pb = editor::movel::parametros_do_trecho(s.projeto(), m, 1).unwrap();
    assert_eq!((pb.trecho, pb.trechos), (1, 2));
    assert_eq!(pb.largura, Medida::de_decimos(6000));
    assert!(pb.vaos.iter().any(|v| v.no == r.trechos[0].interior.no));
    assert!(pb.vaos.iter().any(|v| v.no == raiz_b));
    assert_eq!(pb.frentes.len(), 2);
    let pa = s.parametros_do_movel(m).unwrap();
    assert_eq!((pa.trecho, pa.largura), (0, Medida::de_decimos(8000)));
    assert!(editor::movel::parametros_do_trecho(s.projeto(), m, 2).is_none());
}

#[test]
fn com_a_elevacao_no_b_o_painel_mostra_e_edita_o_b_e_o_a_fica_igual() {
    let (mut s, m) = com_balcao_de_dois_trechos();
    let chapa_b = chapas_do_trecho(s.projeto(), m, 1)[0].0;
    s.selecionar_chapa(m, chapa_b);
    assert!(s.entrar_na_edicao_do_movel());
    assert!(s.escolher_trecho_da_elevacao(1));
    // O que o painel mostra é o B, e o `p.trecho` que ele manda nas ações é o mesmo.
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!((p.trecho, p.largura), (1, Medida::de_decimos(6000)));
    let a_antes = movel_receita(&s, m).trechos[0].clone();
    let chapas_a_antes = chapas_do_trecho(s.projeto(), m, 0);

    // Largura nova.
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: p.trecho,
            largura: Some(Medida::de_decimos(5000)),
            altura: None,
            profundidade: None,
        },
    )
    .unwrap();
    let r = movel_receita(&s, m);
    assert_eq!(r.trechos[1].caixa.largura, Medida::de_decimos(5000));
    assert_eq!(r.trechos[0], a_antes);
    assert_eq!(chapas_do_trecho(s.projeto(), m, 0), chapas_a_antes);

    // Lateral à vista: o par é montado com os valores do B e grava no B.
    let [esq, dir] = p.lateral_a_vista;
    s.editar_movel(
        m,
        EdicaoDoMovel::LateralAVista {
            trecho: p.trecho,
            esquerda: !esq,
            direita: dir,
        },
    )
    .unwrap();
    let r = movel_receita(&s, m);
    assert_eq!(r.trechos[0], a_antes);
    assert_eq!(
        s.parametros_do_movel(m).unwrap().lateral_a_vista,
        [!esq, dir]
    );
    // Na elevação do A, o painel volta a mostrar o A (800), sem a lateral mudada.
    assert!(s.escolher_trecho_da_elevacao(0));
    let pa = s.parametros_do_movel(m).unwrap();
    assert_eq!((pa.trecho, pa.largura), (0, Medida::de_decimos(8000)));
}

#[test]
fn frente_que_pede_vaos_de_dois_trechos_e_recusada() {
    let (s, m, _) = com_balcao();
    let mut r = movel_receita(&s, m);
    let vao_a = r.trechos[0].interior.no;
    let mut b = r.trechos[0].clone();
    b.interior = modelo::Vao {
        no: r.proximo_no,
        conteudo: modelo::Conteudo::Livre(Vec::new()),
    };
    b.frentes.clear();
    let vao_b = b.interior.no;
    r.proximo_no += 1;
    r.trechos.push(b);
    let antes = r.clone();
    let erro = editor::movel::aplicar(
        &mut r,
        &EdicaoDoMovel::AdicionarFrente {
            cobre: vec![vao_a, vao_b],
            tipo: TipoFrente::Fixa,
            dobradica: None,
            puxador: None,
        },
    )
    .unwrap_err();
    assert_eq!(erro, ErroEdicao::FrenteDeVariosTrechos);
    assert_eq!(r, antes, "a receita não mudou");
}
