//! Completar com o catálogo (`Sessao::completar_com_o_catalogo`): o móvel do iPad, com chapa
//! provisória e sem ferragem de montagem, recebe as escolhas do catálogo num passo só de desfazer.
//! Números escritos à mão.

mod comum;

use std::collections::BTreeMap;

use catalogo::CatalogoDaEmpresa;
use chapas::IdsAleatorios;
use comum::{Cena, cena, chapa, face_de, fita, item, perto, ret};
use croqui_movel::{Retangulo, TipoDeMovel, criar_movel};
use editor::{
    CampoDaPeca, CampoDeCompletar, ErroEdicao, PedidoDeCompletar, PedidoDeInsercao, PontoDePartida,
    Sessao, SituacaoDoCampo,
};
use fabricacao::{perfis_de_fabrica, verificar_exportacao};
use modelo::{
    Ajuste, Alvo, Arremate, BancadaVisual, CODIGO_A_DEFINIR, CODIGO_A_DEFINIR_FUNDO,
    ConstrucaoDoGaveteiro, Conteudo, FerragemAplicada, Id, Item, JuncaoCaixa, Material, Medida,
    Movel, Mudanca, Origem, OrigemUsinagem, Papel, Parede, Parte, Projeto, Receita, RegraFuracao,
    RegraMinifix, Sentido, Tamanho, Tamponamento, TipoMaterial, Transformacao, Vao,
};

use CampoDeCompletar::{Caixa, Cavilha, FitaCaixa, Frente, Fundo, Minifix, Parafuso, Suporte};

/// O catálogo da empresa dos testes: chapas B15, B06, B18 e M18, fita F1 e as ferragens.
fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("B15", "MDF Branco 15", 15, false),
            chapa("B06", "MDF Branco 6", 6, false),
            chapa("B18", "MDF Branco 18", 18, false),
            chapa("M18", "MDF Madeirado 18", 18, true),
            fita("F1"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("PARAFUSO", RegraFuracao::parafuso_montagem()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// Catálogo com a chapa da caixa de 1850 x 1000 mm (a torre de 2100 mm não cabe).
fn catalogo_de_chapa_pequena() -> CatalogoDaEmpresa {
    let mut cat = catalogo();
    cat.materiais[0] = Material {
        nome: "MDF Branco 15 pequena".into(),
        codigo: "B15".into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(150),
            comprimento: Medida::de_decimos(18500),
            largura: Medida::de_decimos(10000),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: None,
        textura: None,
        aparencia: None,
    };
    cat
}

fn escolhas(pares: &[(CampoDeCompletar, &str)]) -> BTreeMap<CampoDeCompletar, String> {
    pares.iter().map(|(c, v)| (*c, (*v).to_owned())).collect()
}

/// O pedido do balcão com as escolhas completas (caixa, fundo, frente, minifix e cavilha).
fn pedido_completo(movel: Id<Movel>, outros: bool) -> PedidoDeCompletar {
    PedidoDeCompletar {
        movel,
        escolhas: escolhas(&[
            (Caixa, "B15"),
            (Fundo, "B06"),
            (Frente, "M18"),
            (Minifix, "MINIFIX"),
            (CampoDeCompletar::Cavilha, "CAVILHA"),
        ]),
        outros,
    }
}

fn criar(c: &mut Cena, tipo: TipoDeMovel, r: Retangulo) -> Id<Movel> {
    let p = c.baixo;
    let f = face_de(c, p, 2000.0, -75.0);
    criar_movel(&mut c.projeto, &f, tipo, &r, &mut IdsAleatorios)
        .expect("criar")
        .0
        .movel
}

fn receita(p: &Projeto, movel: Id<Movel>) -> &Receita {
    p.obter(movel)
        .and_then(|m| m.receita.as_ref())
        .expect("receita")
}

fn provisorios(p: &Projeto) -> usize {
    p.materiais().iter().filter(|(_, m)| m.a_definir()).count()
}

fn comprimento_da_base(p: &Projeto, movel: Id<Movel>) -> f64 {
    p.chapas_do_movel(movel)
        .find(|(_, c)| c.papel == Papel::Base)
        .map(|(_, c)| c.comprimento.mm())
        .expect("base")
}

fn codigo_da_caixa(p: &Projeto, movel: Id<Movel>) -> String {
    p.obter(receita(p, movel).trechos[0].caixa.material_caixa)
        .expect("material da caixa")
        .codigo
        .clone()
}

/// O pedido de inserção de um balcão "do Windows" (materiais reais, ferragens e fita pedidas).
fn pedido_do_windows(
    minifix: Option<&str>,
    cavilha: Option<&str>,
    fita_caixa: Option<&str>,
    suporte: Option<&str>,
) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::Balcao,
        nome: None,
        ambiente: None,
        material_caixa: "B18".into(),
        material_fundo: "B06".into(),
        material_frente: "M18".into(),
        fita_caixa: fita_caixa.map(str::to_owned),
        fita_frente: fita_caixa.map(str::to_owned),
        minifix: minifix.map(str::to_owned),
        cavilha: cavilha.map(str::to_owned),
        parafuso: None,
        suporte_prateleira: suporte.map(str::to_owned),
        dobradica: None,
        puxador: None,
        pistao: None,
        corredica: None,
        trilho: None,
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: None,
        larguras: [None; 3],
    }
}

fn balcao_do_ipad() -> (Cena, Id<Movel>) {
    let mut c = cena(0.0);
    let movel = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    (c, movel)
}

#[test]
fn balcao_do_ipad_recebe_caixa_fundo_frente_e_ferragens() {
    let (c, movel) = balcao_do_ipad();
    let mut s = Sessao::com_projeto(c.projeto);
    assert_eq!(
        s.falta_no_movel(movel),
        vec![Caixa, Fundo, Frente, Minifix, Cavilha]
    );
    assert!(perto(comprimento_da_base(s.projeto(), movel), 764.0));
    let antes = receita(s.projeto(), movel).clone();
    let posicao_antes = s.projeto().obter(movel).expect("móvel").posicao;

    let r = s
        .completar_com_o_catalogo(&pedido_completo(movel, false), &catalogo())
        .expect("completar");

    assert_eq!(r.moveis, vec![movel]);
    assert!(perto(comprimento_da_base(s.projeto(), movel), 770.0));
    let depois = receita(s.projeto(), movel);
    assert_eq!(
        depois.trechos[0].caixa.largura,
        antes.trechos[0].caixa.largura
    );
    assert_eq!(
        depois.trechos[0].caixa.altura,
        antes.trechos[0].caixa.altura
    );
    assert_eq!(
        depois.trechos[0].caixa.profundidade,
        antes.trechos[0].caixa.profundidade
    );
    assert_eq!(
        s.projeto().obter(movel).expect("móvel").posicao,
        posicao_antes
    );
    assert!(depois.padrao.itens.minifix.is_some());
    assert!(depois.padrao.itens.cavilha.is_some());
    let codigos_das_ferragens: Vec<String> = s
        .projeto()
        .ferragens_do_movel(movel)
        .map(|(_, f)| s.projeto().obter(f.item).expect("item").codigo.clone())
        .collect();
    assert!(codigos_das_ferragens.iter().any(|c| c == "MINIFIX"));
    assert!(codigos_das_ferragens.iter().any(|c| c == "CAVILHA"));
    assert!(s.projeto().chapas_do_movel(movel).all(|(_, ch)| {
        !s.projeto()
            .obter(ch.material)
            .is_some_and(Material::a_definir)
    }));
    assert_eq!(provisorios(s.projeto()), 0);
    assert!(s.falta_no_movel(movel).is_empty());
}

#[test]
fn um_desfazer_volta_ao_projeto_de_antes_e_refazer_volta_ao_de_depois() {
    let (c, movel) = balcao_do_ipad();
    let mut s = Sessao::com_projeto(c.projeto);
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();

    s.completar_com_o_catalogo(&pedido_completo(movel, false), &catalogo())
        .expect("completar");
    let depois = s.projeto().clone();
    assert_eq!(s.historico().passos_desfazer(), passos + 1);

    assert!(s.desfazer().is_some());
    assert_eq!(*s.projeto(), antes);
    assert_eq!(s.historico().passos_desfazer(), passos);

    assert!(s.refazer().is_some());
    assert_eq!(*s.projeto(), depois);
}

#[test]
fn criar_depois_de_completar_nao_duplica_materiais_e_desfazer_nao_duplica_o_provisorio() {
    let (c, movel) = balcao_do_ipad();
    let amb = c.amb;
    let nivel = c.nivel;
    let (baixo, cima) = (c.baixo, c.cima);
    let mut s = Sessao::com_projeto(c.projeto);
    let antes_de_completar = s.projeto().clone();
    s.completar_com_o_catalogo(&pedido_completo(movel, false), &catalogo())
        .expect("completar");

    // Um balcão na mesma parede, como o iPad cria: os materiais não se repetem por código.
    let mut c2 = Cena {
        projeto: s.projeto().clone(),
        amb,
        nivel,
        baixo,
        cima,
    };
    // Na mesma sala, o móvel completado é a referência: o novo reaproveita as cópias dele.
    let novo = criar(&mut c2, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    assert_eq!(codigo_da_caixa(&c2.projeto, novo), "B15");
    let b15 = c2
        .projeto
        .materiais()
        .iter()
        .filter(|(_, m)| m.codigo == "B15")
        .count();
    assert_eq!(b15, 1);
    assert_eq!(provisorios(&c2.projeto), 0);

    // Desfeito o completar, o provisório volta, e criar outro móvel não duplica o que já existe.
    s.desfazer();
    assert_eq!(*s.projeto(), antes_de_completar);
    let mut c3 = Cena {
        projeto: s.projeto().clone(),
        amb,
        nivel,
        baixo,
        cima,
    };
    criar(&mut c3, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    let a_definir = c3
        .projeto
        .materiais()
        .iter()
        .filter(|(_, m)| m.codigo == CODIGO_A_DEFINIR)
        .count();
    assert_eq!(a_definir, 1);
    let fundo = c3
        .projeto
        .materiais()
        .iter()
        .filter(|(_, m)| m.codigo == CODIGO_A_DEFINIR_FUNDO)
        .count();
    assert_eq!(fundo, 1);
}

#[test]
fn so_o_que_falta_e_preenchido_e_a_chapa_ja_escolhida_ignora_a_escolha() {
    let mut s = Sessao::nova();
    let movel = s
        .inserir_movel_de_partida(
            &pedido_do_windows(None, None, None, Some("SUPORTE")),
            &catalogo(),
        )
        .expect("inserir");
    // Caixa, fundo e frente reais; sem minifix nem cavilha; sem fita.
    assert_eq!(
        s.falta_no_movel(movel),
        vec![Minifix, CampoDeCompletar::Cavilha]
    );
    assert!(matches!(
        s.campos_de_completar(movel)
            .into_iter()
            .find(|(c, _)| *c == FitaCaixa),
        Some((_, SituacaoDoCampo::Vazio { .. }))
    ));

    let r = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel,
                escolhas: escolhas(&[
                    (Caixa, "B15"),
                    (Minifix, "MINIFIX"),
                    (CampoDeCompletar::Cavilha, "CAVILHA"),
                ]),
                outros: false,
            },
            &catalogo(),
        )
        .expect("completar");

    assert_eq!(r.moveis, vec![movel]);
    // A escolha de outra chapa é ignorada: a caixa continua a que o móvel já usa.
    assert_eq!(codigo_da_caixa(s.projeto(), movel), "B18");
    // A fita vazia fica vazia (não veio escolha).
    assert!(
        receita(s.projeto(), movel).trechos[0]
            .caixa
            .material_fita_caixa
            .is_none()
    );
    // As ferragens entram.
    assert!(receita(s.projeto(), movel).padrao.itens.minifix.is_some());
    assert!(s.falta_no_movel(movel).is_empty());
}

#[test]
fn parafuso_vazio_so_falta_com_a_juncao_de_parafuso() {
    let mut s = Sessao::nova();
    let movel = s
        .inserir_movel_de_partida(
            &pedido_do_windows(Some("MINIFIX"), Some("CAVILHA"), None, Some("SUPORTE")),
            &catalogo(),
        )
        .expect("inserir");
    assert!(receita(s.projeto(), movel).padrao.itens.parafuso.is_none());
    assert!(s.falta_no_movel(movel).is_empty());

    // Com a junção trocada para parafuso, o parafuso passa a faltar.
    let mut p = s.projeto().clone();
    p.transacao("trocar junção", |tx| {
        tx.alterar(movel, |m| {
            if let Some(r) = m.receita.as_mut() {
                r.padrao.juncao = JuncaoCaixa::Parafuso;
                r.padrao.itens.minifix = None;
            }
        })
    })
    .expect("trocar");
    let s2 = Sessao::com_projeto(p);
    assert_eq!(s2.falta_no_movel(movel), vec![Parafuso]);
}

#[test]
fn suporte_so_falta_com_prateleira_regulavel_inclusive_em_vao_dividido() {
    let mut s = Sessao::nova();
    let movel = s
        .inserir_movel_de_partida(
            &pedido_do_windows(Some("MINIFIX"), Some("CAVILHA"), None, None),
            &catalogo(),
        )
        .expect("inserir");

    let com_prateleira = |conteudo: Conteudo| {
        let mut p = s.projeto().clone();
        p.transacao("prateleira", |tx| {
            tx.alterar(movel, |m| {
                if let Some(r) = m.receita.as_mut() {
                    r.proximo_no = r.proximo_no.max(1000);
                    r.trechos[0].interior.conteudo = conteudo.clone();
                }
            })
        })
        .expect("prateleira");
        Sessao::com_projeto(p)
    };
    let sem = com_prateleira(Conteudo::Livre(Vec::new()));
    assert!(!sem.falta_no_movel(movel).contains(&Suporte));
    let livre = com_prateleira(Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
        no: 900,
        quantidade: 2,
        recuo: Medida::ZERO,
    }]));
    assert!(livre.falta_no_movel(movel).contains(&Suporte));

    let dividido = com_prateleira(Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes: vec![
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 901,
                    conteudo: Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
                        no: 902,
                        quantidade: 2,
                        recuo: Medida::ZERO,
                    }]),
                },
            ),
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 903,
                    conteudo: Conteudo::Livre(Vec::new()),
                },
            ),
        ],
    });
    assert!(dividido.falta_no_movel(movel).contains(&Suporte));
}

#[test]
fn com_outros_os_dois_mudam_e_o_do_windows_fica_identico() {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let dois = criar(&mut c, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto);
    let windows = s
        .inserir_movel_de_partida(
            &pedido_do_windows(
                Some("MINIFIX"),
                Some("CAVILHA"),
                Some("F1"),
                Some("SUPORTE"),
            ),
            &catalogo(),
        )
        .expect("inserir");
    let antes = s.projeto().clone();

    let r = s
        .completar_com_o_catalogo(&pedido_completo(um, true), &catalogo())
        .expect("completar");

    assert_eq!(r.moveis, vec![um, dois]);
    assert!(!r.moveis.contains(&windows));
    assert_eq!(s.mensagem(), "Completar 2 móveis com o catálogo");
    assert_eq!(
        s.projeto().obter(windows),
        antes.obter(windows),
        "o móvel do Windows não muda"
    );
    assert!(s.falta_no_movel(dois).is_empty());

    assert!(s.desfazer().is_some());
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn sem_outros_so_um_muda_e_os_provisorios_ficam_para_o_outro() {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let dois = criar(&mut c, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto);

    let r = s
        .completar_com_o_catalogo(&pedido_completo(um, false), &catalogo())
        .expect("completar");

    assert_eq!(r.moveis, vec![um]);
    assert!(!s.falta_no_movel(dois).is_empty());
    assert!(provisorios(s.projeto()) > 0);
}

#[test]
fn outros_recebe_a_copia_que_o_pedido_ja_usa() {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let dois = criar(&mut c, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto);
    s.completar_com_o_catalogo(&pedido_completo(um, false), &catalogo())
        .expect("primeiro");

    // O pedido agora é o `um`, já completo (tudo travado): o `dois` recebe as cópias dele.
    let r = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel: um,
                escolhas: BTreeMap::new(),
                outros: true,
            },
            &catalogo(),
        )
        .expect("outros");

    assert_eq!(r.moveis, vec![dois]);
    assert_eq!(
        receita(s.projeto(), dois).trechos[0].caixa.material_caixa,
        receita(s.projeto(), um).trechos[0].caixa.material_caixa
    );
    assert!(s.falta_no_movel(dois).is_empty());
}

#[test]
fn tudo_ou_nada_com_uma_torre_que_nao_cabe_na_chapa() {
    let mut c = cena(0.0);
    let balcao = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    criar(&mut c, TipoDeMovel::Torre, ret(2300.0, 2900.0, 0.0, 2100.0));
    let mut s = Sessao::com_projeto(c.projeto);
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();

    let erro = s
        .completar_com_o_catalogo(&pedido_completo(balcao, true), &catalogo_de_chapa_pequena())
        .expect_err("a torre não cabe");

    let ErroEdicao::Completar(msg) = erro else {
        panic!("erro inesperado: {erro:?}");
    };
    assert!(msg.starts_with("Nada foi mudado."), "{msg}");
    assert_eq!(msg.matches('•').count(), 1, "{msg}");
    assert!(msg.contains("Torre"), "{msg}");
    assert_eq!(*s.projeto(), antes);
    assert_eq!(s.historico().passos_desfazer(), passos);
    assert_eq!(s.mensagem(), "Nada foi completado com o catálogo");
}

#[test]
fn tudo_ou_nada_com_dois_que_impedem_mostra_os_dois() {
    let mut c = cena(0.0);
    let balcao = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    criar(&mut c, TipoDeMovel::Torre, ret(2300.0, 2900.0, 0.0, 2100.0));
    criar(&mut c, TipoDeMovel::Torre, ret(1500.0, 2100.0, 0.0, 2100.0));
    let mut s = Sessao::com_projeto(c.projeto);

    let erro = s
        .completar_com_o_catalogo(&pedido_completo(balcao, true), &catalogo_de_chapa_pequena())
        .expect_err("as torres não cabem");

    let ErroEdicao::Completar(msg) = erro else {
        panic!("erro inesperado: {erro:?}");
    };
    assert_eq!(msg.matches('•').count(), 2, "{msg}");
}

#[test]
fn ajuste_manual_para_o_provisorio_fica_e_sai_o_aviso_de_uma_peca() {
    let mut c = cena(0.0);
    let movel = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let provisorio = c
        .projeto
        .materiais()
        .iter()
        .find(|(_, m)| m.codigo == CODIGO_A_DEFINIR)
        .map(|(id, _)| id)
        .expect("provisório");
    let chave = c
        .projeto
        .chapas_do_movel(movel)
        .find(|(_, ch)| ch.papel == Papel::LateralEsquerda)
        .and_then(|(_, ch)| ch.chave().cloned())
        .expect("chave da lateral");
    c.projeto
        .transacao("ajuste", |tx| {
            tx.alterar(movel, |m| {
                m.ajustes.push(Ajuste {
                    alvo: Alvo::Chapa(chave.clone()),
                    mudanca: Mudanca::Material(provisorio),
                });
            })
        })
        .expect("ajuste");
    let mut s = Sessao::com_projeto(c.projeto);

    let r = s
        .completar_com_o_catalogo(&pedido_completo(movel, false), &catalogo())
        .expect("completar não falha");

    assert_eq!(s.projeto().obter(movel).expect("móvel").ajustes.len(), 1);
    assert_eq!(provisorios(s.projeto()), 1);
    assert!(
        r.avisos
            .iter()
            .any(|a| a.contains("1 peça ainda está com o material a definir")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn recusas_nao_mudam_o_projeto() {
    let mut c = cena(0.0);
    let movel = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let amb = c.amb;
    let projeto = c.projeto.clone();
    let cat = catalogo();

    let recusa = |pares: &[(CampoDeCompletar, &str)]| {
        let mut s = Sessao::com_projeto(projeto.clone());
        let passos = s.historico().passos_desfazer();
        let e = s
            .completar_com_o_catalogo(
                &PedidoDeCompletar {
                    movel,
                    escolhas: escolhas(pares),
                    outros: false,
                },
                &cat,
            )
            .expect_err("deve recusar");
        assert_eq!(*s.projeto(), projeto, "o projeto não pode mudar");
        assert_eq!(s.historico().passos_desfazer(), passos);
        e.to_string()
    };

    // Chapa sem escolha.
    assert!(
        recusa(&[(Fundo, "B06"), (Frente, "M18"), (Minifix, "MINIFIX")])
            .contains("escolha a chapa da caixa")
    );
    // Código que não existe.
    assert!(recusa(&[(Caixa, "NAOEXISTE")]).contains("não está no catálogo"));
    // Fita no lugar de chapa.
    assert!(recusa(&[(Caixa, "F1")]).contains("não é uma chapa"));
    // Cavilha no lugar de minifix.
    assert!(
        recusa(&[
            (Caixa, "B15"),
            (Fundo, "B06"),
            (Frente, "M18"),
            (Minifix, "CAVILHA")
        ])
        .contains("tem regra de furação de outro modelo")
    );
    // Chapa no lugar de fita.
    assert!(
        recusa(&[
            (Caixa, "B15"),
            (Fundo, "B06"),
            (Frente, "M18"),
            (FitaCaixa, "B15")
        ])
        .contains("não é uma fita")
    );

    // Móvel livre.
    let mut livre = projeto.clone();
    let livre_id = livre
        .transacao("livre", |tx| {
            Ok(tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente: amb,
                nome: "Livre".into(),
                posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            }))
        })
        .expect("livre")
        .0;
    let mut s = Sessao::com_projeto(livre.clone());
    let passos_livre = s.historico().passos_desfazer();
    assert!(matches!(
        s.completar_com_o_catalogo(&pedido_completo(livre_id, false), &cat),
        Err(ErroEdicao::MovelLivre)
    ));
    assert_eq!(*s.projeto(), livre);
    assert_eq!(s.historico().passos_desfazer(), passos_livre);

    // Somente leitura.
    let mut s = Sessao::com_projeto(projeto.clone());
    let passos_ro = s.historico().passos_desfazer();
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.completar_com_o_catalogo(&pedido_completo(movel, false), &cat),
        Err(ErroEdicao::SomenteLeitura)
    ));
    assert_eq!(*s.projeto(), projeto);
    assert_eq!(s.historico().passos_desfazer(), passos_ro);
}

#[test]
fn escolha_vazia_em_movel_que_nao_muda_e_recusada() {
    let mut s = Sessao::nova();
    let movel = s
        .inserir_movel_de_partida(
            &pedido_do_windows(
                Some("MINIFIX"),
                Some("CAVILHA"),
                Some("F1"),
                Some("SUPORTE"),
            ),
            &catalogo(),
        )
        .expect("inserir");
    let antes = s.projeto().clone();
    let erro = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel,
                escolhas: BTreeMap::new(),
                outros: false,
            },
            &catalogo(),
        )
        .expect_err("nada a mudar");
    assert!(matches!(erro, ErroEdicao::Completar(ref m) if m.contains("não há o que completar")));
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn a_verificacao_de_exportacao_deixa_de_travar_o_fb026() {
    let (c, movel) = balcao_do_ipad();
    let perfil = perfis_de_fabrica().remove(0);
    assert!(
        verificar_exportacao(&c.projeto, &perfil)
            .iter()
            .any(|v| v.codigo == "FB026")
    );
    let mut s = Sessao::com_projeto(c.projeto);
    s.completar_com_o_catalogo(&pedido_completo(movel, false), &catalogo())
        .expect("completar");
    assert!(
        !verificar_exportacao(s.projeto(), &perfil)
            .iter()
            .any(|v| v.codigo == "FB026")
    );
}

/// O nome do móvel com o número, como a mensagem o cita ("Torre (A-02)").
fn rotulo(p: &Projeto, movel: Id<Movel>) -> String {
    let m = p.obter(movel).expect("móvel");
    let codigo = p.obter(m.ambiente).expect("ambiente").codigo;
    format!("{} ({})", m.nome, modelo::numero_do_movel(codigo, m.numero))
}

#[test]
fn dois_que_impedem_aparecem_com_identificacoes_diferentes() {
    let mut c = cena(0.0);
    let balcao = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let t1 = criar(&mut c, TipoDeMovel::Torre, ret(2300.0, 2900.0, 0.0, 2100.0));
    let t2 = criar(&mut c, TipoDeMovel::Torre, ret(1500.0, 2100.0, 0.0, 2100.0));
    let (r1, r2) = (rotulo(&c.projeto, t1), rotulo(&c.projeto, t2));
    assert_ne!(r1, r2);
    let mut s = Sessao::com_projeto(c.projeto);

    let erro = s
        .completar_com_o_catalogo(&pedido_completo(balcao, true), &catalogo_de_chapa_pequena())
        .expect_err("as torres não cabem");

    let ErroEdicao::Completar(msg) = erro else {
        panic!("erro inesperado: {erro:?}");
    };
    assert!(msg.contains(&format!("• {r1}: ")), "{msg}");
    assert!(msg.contains(&format!("• {r2}: ")), "{msg}");
}

#[test]
fn minifix_do_outro_so_entra_com_a_juncao_de_minifix() {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto);
    let mut pedido = pedido_do_windows(None, None, None, None);
    pedido.parafuso = Some("PARAFUSO".into());
    let windows = s
        .inserir_movel_de_partida(&pedido, &catalogo())
        .expect("inserir");
    // Junção de parafuso, sem minifix e sem cavilha, com prateleira regulável e sem suporte.
    let mut p = s.projeto().clone();
    p.transacao("junção de parafuso e prateleira", |tx| {
        tx.alterar(windows, |m| {
            if let Some(r) = m.receita.as_mut() {
                r.padrao.juncao = JuncaoCaixa::Parafuso;
                r.padrao.itens.minifix = None;
                r.padrao.itens.cavilha = None;
                r.proximo_no = r.proximo_no.max(1000);
                r.trechos[0].interior.conteudo =
                    Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
                        no: 900,
                        quantidade: 2,
                        recuo: Medida::ZERO,
                    }]);
            }
        })
    })
    .expect("junção");
    let mut s = Sessao::com_projeto(p);
    let parafuso_antes = receita(s.projeto(), windows).padrao.itens.parafuso;
    assert!(
        parafuso_antes.is_some(),
        "o parafuso do Windows veio na inserção"
    );
    assert!(s.outros_moveis_a_completar(um).contains(&windows));

    let r = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel: um,
                escolhas: escolhas(&[
                    (Caixa, "B15"),
                    (Fundo, "B06"),
                    (Frente, "M18"),
                    (Minifix, "MINIFIX"),
                    (CampoDeCompletar::Cavilha, "CAVILHA"),
                    (Suporte, "SUPORTE"),
                ]),
                outros: true,
            },
            &catalogo(),
        )
        .expect("completar");

    assert!(r.moveis.contains(&windows));
    let w = receita(s.projeto(), windows);
    assert!(
        w.padrao.itens.minifix.is_none(),
        "o minifix não entra na junção de parafuso"
    );
    assert!(w.padrao.itens.suporte_prateleira.is_some());
    assert_eq!(w.padrao.itens.parafuso, parafuso_antes);
}

/// As usinagens das laterais e da base de um móvel, por chapa (a chave em texto, em ordem).
fn usinagens_da_caixa(p: &Projeto, movel: Id<Movel>) -> Vec<(String, Vec<modelo::Usinagem>)> {
    let mut v: Vec<(String, Vec<modelo::Usinagem>)> = p
        .chapas_do_movel(movel)
        .filter(|(_, c)| {
            matches!(
                c.papel,
                Papel::LateralEsquerda | Papel::LateralDireita | Papel::Base
            )
        })
        .map(|(_, c)| (format!("{:?}", c.chave()), c.usinagens.clone()))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[test]
fn minifix_do_outro_nao_mexe_nas_usinagens_da_caixa_sem_prateleira() {
    // Caso sem prateleira regulável: o Windows (junção de parafuso) muda só pela frente provisória.
    // O minifix do pedido não pode entrar nele, então as laterais e a base ficam como estavam.
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto);
    let mut pedido = pedido_do_windows(None, None, None, None);
    pedido.parafuso = Some("PARAFUSO".into());
    let windows = s
        .inserir_movel_de_partida(&pedido, &catalogo())
        .expect("inserir");
    // Junção de parafuso, sem prateleira, com a frente provisória; recalculado para o móvel ficar
    // consistente com a receita antes do completar.
    let mut p = s.projeto().clone();
    p.transacao("frente provisória, junção de parafuso", |tx| {
        let provisorio = tx.inserir(chapa(CODIGO_A_DEFINIR, "A definir 18 mm", 18, false));
        tx.alterar(windows, |m: &mut Movel| {
            if let Some(r) = m.receita.as_mut() {
                r.padrao.juncao = JuncaoCaixa::Parafuso;
                r.padrao.itens.minifix = None;
                r.padrao.itens.cavilha = None;
                r.trechos[0].interior.conteudo = Conteudo::Livre(Vec::new());
                r.trechos[0].caixa.material_frente = provisorio;
            }
        })
    })
    .expect("junção de parafuso e frente provisória");
    chapas::recalcular_movel(&mut p, windows, &mut IdsAleatorios).expect("recalcular");
    let mut s = Sessao::com_projeto(p);
    assert!(s.falta_no_movel(windows).contains(&Frente));
    assert!(!s.falta_no_movel(windows).contains(&Suporte));
    let antes = usinagens_da_caixa(s.projeto(), windows);
    assert!(!antes.is_empty(), "o Windows tem usinagens na caixa");

    // O minifix deste catálogo tem a distância das extremas diferente da padrão.
    let mut cat = catalogo();
    for i in cat.itens.iter_mut().filter(|i| i.codigo == "MINIFIX") {
        i.regra = RegraFuracao::Minifix(RegraMinifix {
            distancia_extremas: Medida::de_mm(80.0).expect("medida válida"),
            ..Default::default()
        });
    }
    let r = s
        .completar_com_o_catalogo(&pedido_completo(um, true), &cat)
        .expect("completar");

    assert!(r.moveis.contains(&windows), "o Windows muda pela frente");
    assert_eq!(
        usinagens_da_caixa(s.projeto(), windows),
        antes,
        "as usinagens das laterais e da base não mudam"
    );
}

#[test]
fn pendencia_do_outro_sai_com_o_nome_na_frente() {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let dois = criar(&mut c, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto);
    let r = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel: um,
                escolhas: escolhas(&[
                    (Caixa, "B15"),
                    (Fundo, "B06"),
                    (Frente, "M18"),
                    (Minifix, "MINIFIX"),
                ]),
                outros: true,
            },
            &catalogo(),
        )
        .expect("completar");
    assert!(r.moveis.contains(&dois));
    let prefixo = format!("{}: ", rotulo(s.projeto(), dois));
    assert!(
        r.pendencias.iter().any(|p| p.starts_with(&prefixo)),
        "{:?}",
        r.pendencias
    );
}

/// Uma chapa de `comprimento_mm` x `largura_mm`, com a espessura em mm, para os testes de chapa
/// pequena e de provisório.
fn chapa_de_medida(
    codigo: &str,
    espessura_mm: i32,
    comprimento_mm: i32,
    largura_mm: i32,
) -> Material {
    Material {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(comprimento_mm * 10),
            largura: Medida::de_decimos(largura_mm * 10),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

/// O catálogo com o fundo B06 numa chapa de 1850 x 500 mm: a peça do fundo não sai dela.
fn catalogo_de_fundo_estreito() -> CatalogoDaEmpresa {
    let mut cat = catalogo();
    cat.materiais[1] = chapa_de_medida("B06", 6, 1850, 500);
    cat
}

/// O balcão do iPad com a caixa e a frente reais, a caixa numa chapa de 600 x 400 mm (menor que a
/// medida dele) e só o fundo provisório. Põe direto por transação.
fn balcao_com_caixa_que_nao_cabe(c: &mut Cena, movel: Id<Movel>) {
    c.projeto
        .transacao("caixa numa chapa que não cabe", |tx| {
            let pequena = tx.inserir(chapa_de_medida("PEQ600", 18, 600, 400));
            let frente = tx.inserir(chapa("B18", "MDF Branco 18", 18, false));
            tx.alterar(movel, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    for t in r.trechos.iter_mut() {
                        t.caixa.material_caixa = pequena;
                        t.caixa.material_frente = frente;
                    }
                }
            })
        })
        .expect("a caixa numa chapa pequena");
}

fn fita_da_caixa(p: &Projeto, movel: Id<Movel>) -> Option<Id<Material>> {
    receita(p, movel).trechos[0].caixa.material_fita_caixa
}

fn minifix_do_movel(p: &Projeto, movel: Id<Movel>) -> bool {
    receita(p, movel).padrao.itens.minifix.is_some()
}

#[test]
fn caixa_que_ja_nao_cabia_nao_impede_completar_o_fundo() {
    let (mut c, movel) = balcao_do_ipad();
    balcao_com_caixa_que_nao_cabe(&mut c, movel);
    let mut s = Sessao::com_projeto(c.projeto);
    assert_eq!(s.falta_no_movel(movel), vec![Fundo, Minifix, Cavilha]);

    let r = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel,
                escolhas: escolhas(&[(Fundo, "B06"), (Minifix, "MINIFIX"), (Cavilha, "CAVILHA")]),
                outros: false,
            },
            &catalogo(),
        )
        .expect("a caixa que já não cabia não impede o fundo");

    assert_eq!(r.moveis, vec![movel]);
    assert_eq!(codigo_da_caixa(s.projeto(), movel), "PEQ600");
    let fundo = s
        .projeto()
        .obter(receita(s.projeto(), movel).trechos[0].caixa.material_fundo)
        .expect("fundo");
    assert_eq!(fundo.codigo, "B06");
}

#[test]
fn peca_que_nao_sai_da_chapa_depois_do_recalculo_recusa_nomeia_o_fundo_e_nada_muda() {
    let (c, movel) = balcao_do_ipad();
    let mut s = Sessao::com_projeto(c.projeto);
    let chapa_do_balcao = s.projeto().chapas_do_movel(movel).next().expect("chapa").0;
    s.selecionar_chapa(movel, chapa_do_balcao);
    let projeto = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    let versao = s.versao_do_projeto();
    let fila = s.tem_registros_pendentes();
    let selecao: Vec<_> = s.selecao().itens().collect();
    let rotulo_do_balcao = rotulo(s.projeto(), movel);

    let erro = s
        .completar_com_o_catalogo(
            &pedido_completo(movel, false),
            &catalogo_de_fundo_estreito(),
        )
        .expect_err("o fundo de 1850 x 500 não tem onde pôr a peça");

    let ErroEdicao::Completar(msg) = erro else {
        panic!("erro inesperado: {erro:?}");
    };
    assert!(msg.contains(&format!("• {rotulo_do_balcao}: ")), "{msg}");
    assert!(msg.contains("Fundo"), "{msg}");
    assert_eq!(*s.projeto(), projeto);
    assert_eq!(s.historico().passos_desfazer(), passos);
    assert_eq!(s.versao_do_projeto(), versao);
    assert_eq!(s.tem_registros_pendentes(), fila);
    assert_eq!(s.selecao().itens().collect::<Vec<_>>(), selecao);
    assert_eq!(s.mensagem(), "Nada foi completado com o catálogo");
}

#[test]
fn balcao_em_l_com_o_trecho_b_provisorio_troca_so_o_b() {
    let mut s = Sessao::nova();
    let movel = s
        .inserir_movel_de_partida(
            &comum::pedido_de_partida(PontoDePartida::BalcaoEmL),
            &comum::catalogo(),
        )
        .expect("balcão em L");
    let mut p = s.projeto().clone();
    let provisorio = p
        .transacao("trecho B com caixa provisória", |tx| {
            let provisorio = tx.inserir(chapa_de_medida(CODIGO_A_DEFINIR, 18, 2750, 1850));
            tx.alterar(movel, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[1].caixa.material_caixa = provisorio;
                }
            })?;
            Ok(provisorio)
        })
        .expect("provisório no trecho B")
        .0;
    let mut s = Sessao::com_projeto(p);
    assert!(
        s.campos_de_completar(movel)
            .iter()
            .any(|(campo, situacao)| {
                *campo == Caixa && matches!(situacao, SituacaoDoCampo::Vazio { .. })
            })
    );
    let a_antes = receita(s.projeto(), movel).trechos[0].caixa.material_caixa;
    assert_eq!(receita(s.projeto(), movel).trechos.len(), 2);

    let r = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel,
                escolhas: escolhas(&[(Caixa, "B15")]),
                outros: false,
            },
            &catalogo(),
        )
        .expect("completar");

    assert_eq!(r.moveis, vec![movel]);
    let rec = receita(s.projeto(), movel);
    assert_eq!(
        rec.trechos[0].caixa.material_caixa, a_antes,
        "o trecho A não muda"
    );
    let b = s
        .projeto()
        .obter(rec.trechos[1].caixa.material_caixa)
        .expect("B");
    assert_eq!(b.codigo, "B15");
    assert!(!s.projeto().materiais().contem(provisorio));
}

#[test]
fn fita_entra_no_do_pedido_e_no_outro_so_onde_a_chapa_era_provisoria() {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let dois = criar(&mut c, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto);
    // Windows: caixa real, sem fita, faltando só o minifix.
    let windows = s
        .inserir_movel_de_partida(
            &pedido_do_windows(None, Some("CAVILHA"), None, Some("SUPORTE")),
            &catalogo(),
        )
        .expect("inserir");
    assert_eq!(s.falta_no_movel(windows), vec![Minifix]);

    let mut pedido = pedido_completo(um, true);
    pedido.escolhas.insert(FitaCaixa, "F1".into());
    let r = s
        .completar_com_o_catalogo(&pedido, &catalogo())
        .expect("completar");

    assert!(r.moveis.contains(&um) && r.moveis.contains(&dois));
    // (a) No móvel do pedido, a fita entra onde não há.
    assert!(fita_da_caixa(s.projeto(), um).is_some());
    // (b) No outro, com chapa provisória, a fita entra.
    assert!(fita_da_caixa(s.projeto(), dois).is_some());
    // (c) No outro com caixa real e sem fita, a fita continua sem; o minifix entra.
    assert!(r.moveis.contains(&windows));
    assert!(fita_da_caixa(s.projeto(), windows).is_none());
    assert!(minifix_do_movel(s.projeto(), windows));
}

/// Um balcão do iPad cujo provisório da caixa (o que o móvel usa) é citado, além disso, por um só
/// lugar: 0 bancada, 1 face de parede, 2 tamponamento, 3 arremate, 4 material do gaveteiro.
fn cita_o_provisorio(c: &mut Cena, movel: Id<Movel>, p: Id<Material>, lugar: usize) {
    let baixo = c.baixo;
    c.projeto
        .transacao("citar o provisório", |tx| {
            match lugar {
                0 => tx.alterar(movel, |m: &mut Movel| {
                    m.bancada = Some(BancadaVisual::com_material(p));
                })?,
                1 => tx.alterar(baixo, |par: &mut Parede| {
                    par.material_face_esquerda = Some(p);
                })?,
                _ => {
                    let corredica =
                        tx.inserir(item("COR-45", RegraFuracao::corredica_telescopica()));
                    tx.alterar(movel, |m: &mut Movel| {
                        if let Some(r) = m.receita.as_mut() {
                            r.proximo_no = r.proximo_no.max(1000);
                            let t = &mut r.trechos[0];
                            match lugar {
                                2 => {
                                    t.acabamentos.tamponamento[0] = Some(Tamponamento {
                                        material: Some(p),
                                        avanco_frontal: None,
                                    })
                                }
                                3 => {
                                    t.acabamentos.arremate[2] = Some(Arremate {
                                        folga: Medida::de_mm(10.0).expect("mm"),
                                        sobra: None,
                                        retorno: None,
                                        material: Some(p),
                                    })
                                }
                                _ => {
                                    t.interior.conteudo = Conteudo::Livre(vec![Item::Gaveteiro {
                                        no: 900,
                                        frentes: vec![Tamanho::Proporcao(1)],
                                        corredica,
                                        puxador: None,
                                        construcao: ConstrucaoDoGaveteiro {
                                            material_caixa: Some(p),
                                            ..Default::default()
                                        },
                                    }])
                                }
                            }
                        }
                    })?
                }
            }
            Ok(())
        })
        .expect("citar o provisório");
}

#[test]
fn provisorio_citado_por_um_so_lugar_fica_no_projeto_depois_de_completar() {
    for lugar in 0..5 {
        let (mut c, movel) = balcao_do_ipad();
        let p = receita(&c.projeto, movel).trechos[0].caixa.material_caixa;
        cita_o_provisorio(&mut c, movel, p, lugar);
        assert!(
            c.projeto.vista().materiais_referenciados().contains(&p),
            "lugar {lugar}: a citação não entrou"
        );
        let mut s = Sessao::com_projeto(c.projeto);
        s.completar_com_o_catalogo(&pedido_completo(movel, false), &catalogo())
            .expect("completar");
        assert!(
            s.projeto().materiais().contem(p),
            "lugar {lugar}: o provisório citado saiu do projeto"
        );
        assert!(s.projeto().vista().materiais_referenciados().contains(&p));
    }
}

#[test]
fn caixa_e_frente_com_o_mesmo_codigo_dividem_uma_so_copia() {
    let (c, movel) = balcao_do_ipad();
    let mut s = Sessao::com_projeto(c.projeto);
    let mut pedido = pedido_completo(movel, false);
    pedido.escolhas.insert(Frente, "B15".into());
    s.completar_com_o_catalogo(&pedido, &catalogo())
        .expect("completar");

    let caixa = &receita(s.projeto(), movel).trechos[0].caixa;
    assert_eq!(caixa.material_caixa, caixa.material_frente);
    let b15 = s
        .projeto()
        .materiais()
        .iter()
        .filter(|(_, m)| m.codigo == "B15")
        .count();
    assert_eq!(b15, 1);
}

#[test]
fn so_materiais_e_itens_mudam_o_resto_da_receita_e_do_movel_fica_igual() {
    let (c, movel) = balcao_do_ipad();
    let antes = receita(&c.projeto, movel).clone();
    let movel_antes = c.projeto.obter(movel).expect("móvel").clone();
    let mut s = Sessao::com_projeto(c.projeto);
    s.completar_com_o_catalogo(&pedido_completo(movel, false), &catalogo())
        .expect("completar");

    let movel_depois = s.projeto().obter(movel).expect("móvel");
    assert_eq!(movel_depois.nome, movel_antes.nome);
    assert_eq!(movel_depois.posicao, movel_antes.posicao);
    assert_eq!(movel_depois.encostado_em, movel_antes.encostado_em);
    assert_eq!(movel_depois.ajustes, movel_antes.ajustes);

    // Copia para a receita de antes só os materiais e os itens: o resto tem de bater.
    let mut depois = receita(s.projeto(), movel).clone();
    let (a, d) = (&antes.trechos[0].caixa, &mut depois.trechos[0].caixa);
    d.material_caixa = a.material_caixa;
    d.material_fundo = a.material_fundo;
    d.material_frente = a.material_frente;
    d.material_fita_caixa = a.material_fita_caixa;
    d.material_fita_frente = a.material_fita_frente;
    depois.padrao.itens = antes.padrao.itens;
    assert_eq!(depois, antes);
}

#[test]
fn completar_sem_cavilha_deixa_pendencia_e_a_mensagem_diz_do_motor() {
    let (c, movel) = balcao_do_ipad();
    let mut s = Sessao::com_projeto(c.projeto);
    let mut pedido = pedido_completo(movel, false);
    pedido.escolhas.remove(&Cavilha);

    let r = s
        .completar_com_o_catalogo(&pedido, &catalogo())
        .expect("completar");

    assert!(
        !r.pendencias.is_empty(),
        "sem cavilha o motor aponta pendência"
    );
    assert!(
        s.mensagem().ends_with("do motor, veja no painel"),
        "{}",
        s.mensagem()
    );
}

#[test]
fn pendencia_que_ja_estava_no_outro_nao_aparece_de_novo() {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let w = criar(&mut c, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    // O `w` já tem a caixa numa chapa que não cabe: a pendência de antes continua igual.
    balcao_com_caixa_que_nao_cabe(&mut c, w);
    let mut s = Sessao::com_projeto(c.projeto);

    let r = s
        .completar_com_o_catalogo(&pedido_completo(um, true), &catalogo())
        .expect("completar");

    assert!(r.moveis.contains(&w), "o outro muda (o fundo)");
    let prefixo = format!("{}: ", rotulo(s.projeto(), w));
    assert!(
        !r.pendencias.iter().any(|p| p.starts_with(&prefixo)),
        "{:?}",
        r.pendencias
    );
}

/// O catálogo com a chapa do fundo provisório (6 mm, "A definir") para inserir o balcão do Windows.
fn catalogo_com_fundo_provisorio() -> CatalogoDaEmpresa {
    let mut cat = catalogo();
    cat.materiais
        .push(chapa(CODIGO_A_DEFINIR_FUNDO, "A definir 6 mm", 6, false));
    cat
}

#[test]
fn balcao_do_windows_com_fundo_provisorio_e_prateleira_ajustada_recusa_o_fundo_de_15_e_passa_o_de_6()
 {
    // Caixa e frente reais, fundo provisório, prateleira regulável com profundidade ajustada a 52 mm.
    let mut pedido = pedido_do_windows(Some("MINIFIX"), Some("CAVILHA"), None, Some("SUPORTE"));
    pedido.material_fundo = CODIGO_A_DEFINIR_FUNDO.into();
    let mut s = Sessao::nova();
    let movel = s
        .inserir_movel_de_partida(&pedido, &catalogo_com_fundo_provisorio())
        .expect("inserir");
    assert_eq!(s.falta_no_movel(movel), vec![Fundo]);

    let prateleira = s
        .projeto()
        .chapas_do_movel(movel)
        .find(|(_, c)| {
            c.chave().is_some_and(|k| {
                k.trecho == 0 && k.papel == Papel::PrateleiraRegulavel && k.indice == 0
            })
        })
        .map(|(id, _)| id)
        .expect("prateleira regulável 0");
    s.selecionar_chapa(movel, prateleira);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "52")
        .expect("profundidade de 52 mm");
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    let versao = s.versao_do_projeto();

    // Com B15 (15 mm), a peça perde 9 mm e fica com 43, abaixo dos 50 mm: recusa, nada muda.
    let erro = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel,
                escolhas: escolhas(&[(Fundo, "B15")]),
                outros: false,
            },
            &catalogo(),
        )
        .expect_err("o fundo de 15 mm não cabe com o ajuste");
    let ErroEdicao::Completar(msg) = erro else {
        panic!("erro inesperado: {erro:?}");
    };
    assert!(msg.contains("não cabe na medida nova"), "{msg}");
    assert_eq!(*s.projeto(), antes, "o projeto não muda");
    assert_eq!(s.historico().passos_desfazer(), passos);
    assert_eq!(s.versao_do_projeto(), versao);

    // Com B06 (6 mm), a peça não perde nada que importe e o fundo entra.
    let r = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel,
                escolhas: escolhas(&[(Fundo, "B06")]),
                outros: false,
            },
            &catalogo(),
        )
        .expect("com B06 dá certo");
    assert_eq!(r.moveis, vec![movel]);
    assert!(s.falta_no_movel(movel).is_empty());
    assert_eq!(codigo_do_fundo(s.projeto(), movel), "B06");
}

fn codigo_do_fundo(p: &Projeto, movel: Id<Movel>) -> String {
    p.obter(receita(p, movel).trechos[0].caixa.material_fundo)
        .expect("material do fundo")
        .codigo
        .clone()
}

#[test]
fn frente_de_correr_com_chapa_de_25_recusa_e_a_de_18_passa() {
    let mut cat = catalogo();
    cat.materiais
        .push(chapa(CODIGO_A_DEFINIR, "A definir 18 mm", 18, false));
    cat.materiais.push(chapa("M25", "MDF Branco 25", 25, false));
    cat.itens.push(item("TRILHO-2", RegraFuracao::trilho()));
    cat.itens
        .push(item("ROLDANA", RegraFuracao::sem_usinagem()));
    // Roupeiro de correr com a frente provisória de 18 mm (as duas folhas, trilho e roldanas).
    let pedido = PedidoDeInsercao {
        partida: PontoDePartida::RoupeiroDeCorrer,
        material_frente: CODIGO_A_DEFINIR.into(),
        trilho: Some("TRILHO-2".into()),
        roldanas: Some("ROLDANA".into()),
        ..pedido_do_windows(Some("MINIFIX"), Some("CAVILHA"), None, Some("SUPORTE"))
    };
    let mut s = Sessao::nova();
    let movel = s.inserir_movel_de_partida(&pedido, &cat).expect("roupeiro");
    assert!(s.falta_no_movel(movel).contains(&Frente));
    let antes = s.projeto().clone();

    let erro = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel,
                escolhas: escolhas(&[(Frente, "M25")]),
                outros: false,
            },
            &cat,
        )
        .expect_err("a chapa de 25 mm não deixa as portas sair");
    let ErroEdicao::Completar(msg) = erro else {
        panic!("erro inesperado: {erro:?}");
    };
    assert!(msg.contains("portas de correr sem sair direito"), "{msg}");
    assert_eq!(*s.projeto(), antes, "o projeto não muda");

    s.completar_com_o_catalogo(
        &PedidoDeCompletar {
            movel,
            escolhas: escolhas(&[(Frente, "M18")]),
            outros: false,
        },
        &cat,
    )
    .expect("a chapa de 18 mm passa");
    assert!(s.falta_no_movel(movel).is_empty());
}

/// Um balcão em L sem fita, com o trecho A real e o trecho B com a caixa provisória (o que o iPad
/// manda). Põe o móvel em `s` e devolve o id.
fn balcao_em_l_com_b_provisorio(s: &mut Sessao) -> Id<Movel> {
    let pedido = PedidoDeInsercao {
        partida: PontoDePartida::BalcaoEmL,
        ..pedido_do_windows(Some("MINIFIX"), Some("CAVILHA"), None, Some("SUPORTE"))
    };
    let movel = s.inserir_movel_de_partida(&pedido, &catalogo()).expect("L");
    let mut p = s.projeto().clone();
    p.transacao("trecho B com caixa provisória", |tx| {
        let provisorio = tx.inserir(chapa(CODIGO_A_DEFINIR, "A definir 18 mm", 18, false));
        tx.alterar(movel, |m: &mut Movel| {
            if let Some(r) = m.receita.as_mut() {
                r.trechos[1].caixa.material_caixa = provisorio;
            }
        })
    })
    .expect("provisório no trecho B");
    *s = Sessao::com_projeto(p);
    movel
}

#[test]
fn fita_no_l_misto_sendo_o_do_pedido_leva_os_dois_trechos() {
    let mut s = Sessao::nova();
    let l = balcao_em_l_com_b_provisorio(&mut s);
    assert!(
        receita(s.projeto(), l).trechos[0]
            .caixa
            .material_fita_caixa
            .is_none()
    );

    s.completar_com_o_catalogo(
        &PedidoDeCompletar {
            movel: l,
            escolhas: escolhas(&[(Caixa, "B15"), (FitaCaixa, "F1")]),
            outros: false,
        },
        &catalogo(),
    )
    .expect("completar");

    let rec = receita(s.projeto(), l);
    assert_eq!(rec.trechos.len(), 2);
    for (i, t) in rec.trechos.iter().enumerate() {
        assert!(
            t.caixa.material_fita_caixa.is_some(),
            "trecho {i}: o móvel do pedido leva a fita em todo trecho sem fita"
        );
    }
}

#[test]
fn fita_no_l_misto_sendo_outro_movel_so_o_trecho_provisorio_ganha() {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto);
    let l = balcao_em_l_com_b_provisorio(&mut s);

    let mut pedido = pedido_completo(um, true);
    pedido.escolhas.insert(FitaCaixa, "F1".into());
    let r = s
        .completar_com_o_catalogo(&pedido, &catalogo())
        .expect("completar");

    assert!(r.moveis.contains(&l), "o L é o outro móvel que muda");
    let rec = receita(s.projeto(), l);
    assert!(
        rec.trechos[0].caixa.material_fita_caixa.is_none(),
        "o trecho A, que era real, não ganha fita de outro móvel"
    );
    assert!(
        rec.trechos[1].caixa.material_fita_caixa.is_some(),
        "o trecho B, que era provisório, ganha a fita"
    );
}

#[test]
fn sem_opcao_no_catalogo_completa_as_chapas_e_depois_da_a_frase_exata_sem_mudar_o_projeto() {
    let (c, movel) = balcao_do_ipad();
    let mut s = Sessao::com_projeto(c.projeto);
    // Um catálogo só com chapas: nenhum minifix, cavilha ou suporte.
    let sem_itens = CatalogoDaEmpresa {
        itens: Vec::new(),
        ..catalogo()
    };

    s.completar_com_o_catalogo(
        &PedidoDeCompletar {
            movel,
            escolhas: escolhas(&[(Caixa, "B15"), (Fundo, "B06"), (Frente, "M18")]),
            outros: false,
        },
        &sem_itens,
    )
    .expect("as chapas completam");
    assert!(s.falta_no_movel(movel).contains(&Minifix));
    assert!(s.falta_no_movel(movel).contains(&Cavilha));
    let antes = s.projeto().clone();

    let erro = s
        .completar_com_o_catalogo(
            &PedidoDeCompletar {
                movel,
                escolhas: BTreeMap::new(),
                outros: false,
            },
            &sem_itens,
        )
        .expect_err("sem ferragem no catálogo, não há o que completar");
    let ErroEdicao::Completar(msg) = erro else {
        panic!("erro inesperado: {erro:?}");
    };
    let esperada = if s.falta_no_movel(movel).contains(&Suporte) {
        "O catálogo não tem minifix nem cavilha nem suporte de prateleira. Cadastre em Móveis > Catálogo da empresa ou mude a junção da caixa no painel."
    } else {
        "O catálogo não tem minifix nem cavilha. Cadastre em Móveis > Catálogo da empresa ou mude a junção da caixa no painel."
    };
    assert_eq!(msg, esperada);
    assert_eq!(*s.projeto(), antes, "o projeto não muda");
}

/// O catálogo com uma chapa de 12 mm, que a regra do minifix não serve.
fn catalogo_com_chapa_de_12() -> CatalogoDaEmpresa {
    let mut cat = catalogo();
    cat.materiais.push(chapa("B12", "MDF Branco 12", 12, false));
    cat
}

/// O pedido de completar com a caixa de 12 mm, com os outros móveis.
fn pedido_de_12(movel: Id<Movel>) -> PedidoDeCompletar {
    PedidoDeCompletar {
        movel,
        escolhas: escolhas(&[
            (Caixa, "B12"),
            (Fundo, "B06"),
            (Frente, "M18"),
            (Minifix, "MINIFIX"),
            (CampoDeCompletar::Cavilha, "CAVILHA"),
        ]),
        outros: true,
    }
}

/// Se alguma chapa do móvel tem usinagem que veio da ferragem `f`.
fn tem_furo_da_ferragem(p: &Projeto, movel: Id<Movel>, f: Id<FerragemAplicada>) -> bool {
    p.chapas_do_movel(movel).any(|(_, c)| {
        c.usinagens
            .iter()
            .any(|u| matches!(u.origem(), OrigemUsinagem::Ferragem(o) if o == f))
    })
}

/// Dois balcões do iPad, com a caixa provisória. No `dois`, um minifix posto à mão, com a
/// geometria que o motor daria a ele. Com `com_furo`, a ferragem é recalculada e fica com furo nas
/// chapas; sem, entra sem recalcular e sem furo.
fn sessao_com_minifix_posto_a_mao(
    com_furo: bool,
) -> (Sessao, Id<Movel>, Id<Movel>, Id<FerragemAplicada>) {
    let mut c = cena(0.0);
    let um = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let dois = criar(&mut c, TipoDeMovel::Base, ret(1400.0, 2200.0, 40.0, 870.0));
    let mut p = c.projeto;
    let (minifix, _) = p
        .transacao("item do minifix", |tx| {
            Ok(tx.inserir(item("MINIFIX", RegraFuracao::minifix())))
        })
        .expect("o item do minifix");
    // A geometria que o motor daria ao minifix do `dois`: numa cópia, com o minifix na receita.
    let mut copia = p.clone();
    copia
        .transacao("minifix na receita do outro", |tx| {
            tx.alterar(dois, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.padrao.itens.minifix = Some(minifix);
                }
            })
        })
        .expect("minifix na receita");
    chapas::recalcular_movel(&mut copia, dois, &mut IdsAleatorios).expect("recalcula a cópia");
    let gerada = copia
        .ferragens_do_movel(dois)
        .find(|(_, f)| f.item == minifix)
        .map(|(_, f)| f.clone())
        .expect("o minifix gerado");
    let manual = FerragemAplicada {
        origem: Origem::Manual,
        ..gerada
    };
    let (fid, _) = p
        .transacao("minifix posto à mão no outro", |tx| Ok(tx.inserir(manual)))
        .expect("a ferragem à mão");
    if com_furo {
        chapas::recalcular_movel(&mut p, dois, &mut IdsAleatorios)
            .expect("recalcula com a ferragem à mão");
    }
    (Sessao::com_projeto(p), um, dois, fid)
}

#[test]
fn ferragem_posta_a_mao_que_perde_o_furo_no_outro_ganha_uma_linha() {
    let (mut s, um, dois, fid) = sessao_com_minifix_posto_a_mao(true);
    assert!(
        tem_furo_da_ferragem(s.projeto(), dois, fid),
        "a ferragem à mão tem furo antes"
    );

    let r = s
        .completar_com_o_catalogo(&pedido_de_12(um), &catalogo_com_chapa_de_12())
        .expect("completar");

    assert!(r.moveis.contains(&dois));
    assert!(
        !tem_furo_da_ferragem(s.projeto(), dois, fid),
        "a troca tirou o furo"
    );
    let prefixo = format!("{}: ", rotulo(s.projeto(), dois));
    let linhas: Vec<&String> = r
        .pendencias
        .iter()
        .filter(|p| {
            p.starts_with(&prefixo) && p.contains("uma ferragem posta à mão ficou sem furo")
        })
        .collect();
    assert_eq!(linhas.len(), 1, "{:?}", r.pendencias);
    assert_eq!(
        linhas[0],
        &format!("{prefixo}uma ferragem posta à mão ficou sem furo")
    );
}

#[test]
fn ferragem_posta_a_mao_que_ja_estava_sem_furo_nao_ganha_linha() {
    let (mut s, um, dois, fid) = sessao_com_minifix_posto_a_mao(false);
    assert!(
        !tem_furo_da_ferragem(s.projeto(), dois, fid),
        "a ferragem entrou sem furo"
    );

    let r = s
        .completar_com_o_catalogo(&pedido_de_12(um), &catalogo_com_chapa_de_12())
        .expect("completar");

    assert!(r.moveis.contains(&dois));
    let prefixo = format!("{}: ", rotulo(s.projeto(), dois));
    assert!(
        !r.pendencias
            .iter()
            .any(|p| p.starts_with(&prefixo) && p.contains("ficou sem furo")),
        "{:?}",
        r.pendencias
    );
}
