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
        forma: Default::default(),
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
            item("PIS-80", RegraFuracao::pistao()),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
            item("LIGACAO", RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", RegraFuracao::carrossel()),
            item("CANTO-MAGICO", RegraFuracao::canto_magico()),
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
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: Some("LIGACAO".into()),
        ferragem_de_canto: match partida.ferragem_de_canto() {
            Some(modelo::TipoFerragemDeCanto::CantoMagico) => Some("CANTO-MAGICO".into()),
            Some(_) => Some("CARROSSEL".into()),
            None => None,
        },
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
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

/// A inserção com as três medidas de antes: a largura do trecho A vai no pedido (o caminho único
/// da largura), a altura e a profundidade nas medidas.
fn inserir_com_tres(
    s: &mut Sessao,
    pedido: &PedidoDeInsercao,
    c: &CatalogoDaEmpresa,
    [largura, altura, profundidade]: [Option<Medida>; 3],
) -> Result<(Id<Movel>, editor::ResultadoDaEdicao), ErroEdicao> {
    let mut com_largura = pedido.clone();
    com_largura.larguras[0] = largura;
    s.inserir_movel_com_medidas(&com_largura, c, [altura, profundidade])
}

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
                // O mínimo de 50 mm (F8) passa, mas a caixa não comporta as peças.
                largura: Some(Medida::de_decimos(500)),
                altura: Some(Medida::de_decimos(500)),
                profundidade: Some(Medida::de_decimos(500)),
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
    let mdf = s
        .trazer_material_do_catalogo(&c, "MDF-M18", None)
        .unwrap()
        .0;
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
        let pendencias = pendencias_do_motor(&mut s, m);
        if partida.diagonal() {
            // O canto diagonal (onda 3) sai com a dobradiça de ângulo e com a união de B com A
            // na ponta de canto, que o motor dá em todo diagonal (ver `modelos_diagonais.rs`).
            assert!(
                pendencias.iter().any(|p| p.contains("dobradiça de ângulo")),
                "{partida:?} sem a dobradiça de ângulo: {pendencias:?}"
            );
            assert!(
                pendencias.iter().all(|p| {
                    p.contains("dobradiça de ângulo") || p.contains("não têm ligação com os de")
                }),
                "{partida:?}: {pendencias:?}"
            );
        } else {
            assert!(pendencias.is_empty(), "{partida:?} nasceu com pendência");
        }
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
    // O painel mostra de volta o número digitado (o vão livre embaixo), e não a face de cima.
    assert_eq!(itens[0].1, "Prateleira fixa, vão livre de 5000 mm embaixo");
    assert_eq!(itens[1].1, "Prateleira fixa, vão livre de 300 mm embaixo");
}

/// O vão livre embaixo da prateleira fixa `no` no móvel, medido nas chapas geradas: da face de
/// cima da base (o piso do vão) até a face de baixo da prateleira.
fn vao_livre_medido(s: &Sessao, m: Id<Movel>) -> f64 {
    let z = |papel: Papel| {
        let (_, chapa) = s
            .projeto()
            .chapas_do_movel(m)
            .find(|(_, c)| c.papel == papel)
            .unwrap_or_else(|| panic!("o móvel não tem chapa {papel:?}"));
        caixa_envolvente(chapa).unwrap()
    };
    let base = z(Papel::Base);
    let prateleira = z(Papel::PrateleiraFixa);
    (prateleira.min[2] - base.max[2]).mm()
}

#[test]
fn prateleira_fixa_a_300_deixa_300_livres_com_qualquer_espessura() {
    for espessura in [15, 18, 25] {
        let mut c = catalogo();
        c.materiais.push(chapa(
            "MDF-X",
            &format!("MDF {espessura}"),
            espessura,
            false,
        ));
        let mut p = pedido(PontoDePartida::Balcao);
        p.material_caixa = "MDF-X".into();
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&p, &c).unwrap();
        s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
            .unwrap();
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
        assert_eq!(
            vao_livre_medido(&s, m),
            300.0,
            "com chapa de {espessura} mm"
        );
        // A receita guarda a face de cima (o que o motor entende), o painel devolve os 300.
        let ConteudoDoVao::Livre(itens) = &s.parametros_do_movel(m).unwrap().vaos[0].conteudo
        else {
            panic!()
        };
        assert_eq!(itens[0].1, "Prateleira fixa, vão livre de 300 mm embaixo");
        let guardada = movel_receita(&s, m);
        let modelo::Conteudo::Livre(itens) = &guardada.trechos[0].interior.conteudo else {
            panic!()
        };
        assert_eq!(
            itens[0],
            modelo::Item::PrateleiraFixa {
                no: itens[0].no(),
                altura: Tamanho::Fixo(Medida::de_decimos(3000 + espessura * 10)),
            }
        );
        s.projeto().validar().unwrap();
        assert!(achados_do_movel(&s, m).is_empty());
    }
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
        s.trazer_material_do_catalogo(&c, "MDF-M18", None)?;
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
    let (m, r) = inserir_com_tres(
        &mut s,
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

/// O topo do móvel, em mm do piso: a posição do móvel mais a altura máxima das chapas dele.
fn topo_do_movel(s: &Sessao, m: Id<Movel>) -> f64 {
    let base = altura_da_base(s, m);
    let max = s
        .projeto()
        .chapas_do_movel(m)
        .map(|(_, c)| caixa_envolvente(c).unwrap().max[2].mm())
        .fold(f64::MIN, f64::max);
    base + max
}

#[test]
fn altura_digitada_ao_inserir_e_a_total_com_os_pes() {
    let c = catalogo();
    // Balcão (pés de 100 mm): 870 total → caixa de 770 e o topo a 870 do piso.
    let mut s = Sessao::nova();
    let (m, r) = inserir_com_tres(
        &mut s,
        &pedido(PontoDePartida::Balcao),
        &c,
        [None, Some(Medida::de_decimos(8700)), None],
    )
    .unwrap();
    assert!(r.pendencias().is_empty());
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!(p.altura, Medida::de_decimos(7700), "a caixa");
    assert_eq!(
        p.altura_total,
        Medida::de_decimos(8700),
        "o painel devolve a digitada"
    );
    assert_eq!(topo_do_movel(&s, m), 870.0);
    assert_eq!(altura_da_base(&s, m), 0.0, "apoiado no piso");

    // O móvel de fábrica tem a caixa de 720 e a altura total de 820.
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!((p.altura.mm(), p.altura_total.mm()), (720.0, 820.0));
    assert_eq!(topo_do_movel(&s, m), 820.0);

    // Sem pés (aéreo, nicho, basculante) a caixa fica com a altura inteira, e a base segue
    // a altura de instalação.
    for (partida, base) in [
        (PontoDePartida::Aereo, 1500.0),
        (PontoDePartida::Nicho, 1500.0),
        (PontoDePartida::AereoBasculante, 1800.0),
    ] {
        let mut s = Sessao::nova();
        let (m, _) = inserir_com_tres(
            &mut s,
            &pedido(partida),
            &c,
            [None, Some(Medida::de_decimos(4000)), None],
        )
        .unwrap();
        let p = s.parametros_do_movel(m).unwrap();
        assert_eq!(
            (p.altura.mm(), p.altura_total.mm()),
            (400.0, 400.0),
            "{partida:?}"
        );
        assert_eq!(altura_da_base(&s, m), base, "{partida:?}");
    }
    // O topo do basculante continua a 2200 com qualquer altura digitada.
    let mut s = Sessao::nova();
    let (m, _) = inserir_com_tres(
        &mut s,
        &pedido(PontoDePartida::AereoBasculante),
        &c,
        [None, Some(Medida::de_decimos(4000)), None],
    )
    .unwrap();
    assert_eq!(topo_do_movel(&s, m), 2200.0);

    // A torre (pés): 2000 total → caixa de 1900.
    let mut s = Sessao::nova();
    let (m, _) = inserir_com_tres(
        &mut s,
        &pedido(PontoDePartida::Torre),
        &c,
        [None, Some(Medida::de_decimos(20000)), None],
    )
    .unwrap();
    assert_eq!(s.parametros_do_movel(m).unwrap().altura.mm(), 1900.0);

    // Altura total que não passa dos pés não deixa caixa: recusada sem mudar nada.
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    for total in [1000, 500] {
        let erro = inserir_com_tres(
            &mut s,
            &pedido(PontoDePartida::Balcao),
            &c,
            [None, Some(Medida::de_decimos(total)), None],
        )
        .unwrap_err();
        assert!(matches!(erro, ErroEdicao::MedidaInvalida(_)), "{erro:?}");
    }
    assert_eq!(*s.projeto(), antes);
}

// ------------------------------------------------------------------ limites das medidas (F8)

/// O catálogo de teste com uma chapa de fundo menor que a da caixa (2440 × 1220).
fn catalogo_com_fundo_pequeno() -> CatalogoDaEmpresa {
    let mut c = catalogo();
    let mut fundo = chapa("MDF-F", "Fundo 2440", 6, false);
    if let TipoMaterial::Chapa {
        comprimento,
        largura,
        ..
    } = &mut fundo.tipo
    {
        *comprimento = Medida::de_decimos(24400);
        *largura = Medida::de_decimos(12200);
    }
    c.materiais.push(fundo);
    c
}

#[test]
fn inserir_recusa_medida_abaixo_de_50_mm_ou_maior_que_a_chapa_sem_mudar_nada() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let tentar = |s: &mut Sessao, medidas: [Option<Medida>; 3]| {
        inserir_com_tres(s, &pedido(PontoDePartida::Balcao), &c, medidas).unwrap_err()
    };
    let mm = |v: i32| Some(Medida::de_decimos(v * 10));

    let e = tentar(&mut s, [mm(3000), None, None]);
    assert_eq!(
        e,
        ErroEdicao::ForaDosLimites(
            "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm).".into()
        )
    );
    assert!(e.to_string().contains("A largura de 3000 mm"));
    assert!(
        s.mensagem().contains("passa do tamanho da chapa"),
        "{}",
        s.mensagem()
    );
    // A profundidade tem o mesmo teto, e a altura vale pela caixa (a total menos os pés).
    let e = tentar(&mut s, [None, None, mm(2800)]).to_string();
    assert!(e.starts_with("A profundidade de 2800 mm"), "{e}");
    let e = tentar(&mut s, [None, mm(2900), None]).to_string();
    assert!(
        e.starts_with("A altura total de 2900 mm, que deixa a caixa com 2800 mm"),
        "{e}"
    );
    // O mínimo.
    for (medidas, nome) in [
        ([mm(20), None, None], "A largura de 20 mm"),
        ([None, None, mm(49)], "A profundidade de 49 mm"),
    ] {
        let e = tentar(&mut s, medidas).to_string();
        assert!(
            e.starts_with(nome) && e.contains("a medida mínima é 50 mm"),
            "{e}"
        );
    }
    // 0,1 mm: positivo, mas abaixo do mínimo.
    let e = tentar(&mut s, [Some(Medida::de_decimos(1)), None, None]).to_string();
    assert!(e.contains("a medida mínima é 50 mm"), "{e}");
    // A altura total 120 com pés de 100 deixa 20 mm de caixa.
    let e = tentar(&mut s, [None, mm(120), None]).to_string();
    assert!(e.contains("caixa com 20 mm"), "{e}");
    assert_eq!(*s.projeto(), antes, "nenhuma recusa muda o projeto");

    // Os limites em si passam: 50 mm e o maior lado da chapa.
    let (m, _) = inserir_com_tres(
        &mut s,
        &pedido(PontoDePartida::Balcao),
        &c,
        [mm(2750), mm(150), mm(50)],
    )
    .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!(
        (p.largura.mm(), p.altura.mm(), p.profundidade.mm()),
        (2750.0, 50.0, 50.0)
    );
}

#[test]
fn a_chapa_do_fundo_limita_a_largura_e_a_altura_so_quando_ha_fundo() {
    let c = catalogo_com_fundo_pequeno();
    let mut com_fundo = pedido(PontoDePartida::Balcao);
    com_fundo.material_fundo = "MDF-F".into();
    let mm = |v: i32| Some(Medida::de_decimos(v * 10));
    let mut s = Sessao::nova();
    let e = inserir_com_tres(&mut s, &com_fundo, &c, [mm(2500), None, None]).unwrap_err();
    assert_eq!(
        e,
        ErroEdicao::ForaDosLimites(
            "A largura de 2500 mm passa do tamanho da chapa do fundo (2440 × 1220 mm).".into()
        )
    );
    // A profundidade não é lado do fundo.
    inserir_com_tres(&mut s, &com_fundo, &c, [None, None, mm(2500)]).unwrap();
    // O balcão de pia não tem fundo: só a chapa da caixa limita.
    let mut pia = pedido(PontoDePartida::BalcaoDePia);
    pia.material_fundo = "MDF-F".into();
    let (m, _) = inserir_com_tres(&mut s, &pia, &c, [mm(2500), None, None]).unwrap();
    assert_eq!(s.parametros_do_movel(m).unwrap().largura.mm(), 2500.0);
}

#[test]
fn painel_recusa_medida_fora_dos_limites_e_nao_muda_o_movel() {
    let (mut s, m, _) = com_balcao();
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    let dimensoes = |l, a, p| EdicaoDoMovel::Dimensoes {
        trecho: 0,
        largura: l,
        altura: a,
        profundidade: p,
    };
    let mm = |v: i32| Some(Medida::de_decimos(v * 10));
    for (edicao, parte) in [
        (
            dimensoes(mm(3000), None, None),
            "A largura de 3000 mm passa",
        ),
        (dimensoes(None, mm(2751), None), "A altura de 2751 mm passa"),
        (
            dimensoes(None, None, mm(30)),
            "A profundidade de 30 mm é pequena demais",
        ),
        (
            EdicaoDoMovel::AlturaTotal {
                trecho: 0,
                altura: Medida::de_decimos(29000),
            },
            "A altura total de 2900 mm, que deixa a caixa com 2800 mm (fora os 100 mm dos pés)",
        ),
        (
            EdicaoDoMovel::AlturaTotal {
                trecho: 0,
                altura: Medida::de_decimos(1200),
            },
            "caixa com 20 mm",
        ),
    ] {
        let e = s.editar_movel(m, edicao).unwrap_err();
        assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
        assert!(e.to_string().contains(parte), "{e}");
    }
    assert_eq!(*s.projeto(), antes);
    assert_eq!(s.historico().passos_desfazer(), passos);

    // No limite passa: 2750 de caixa (2850 total) e 50 de largura.
    s.editar_movel(
        m,
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: Medida::de_decimos(28500),
        },
    )
    .unwrap();
    s.editar_movel(m, dimensoes(mm(50), None, None)).unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!((p.largura.mm(), p.altura.mm()), (50.0, 2750.0));

    // Só o que a edição muda é conferido: um móvel que já passa do limite (chapa trocada por
    // uma menor depois) ainda pode mudar a largura para um valor que cabe.
    let (mut s, m, c) = com_balcao();
    let mut pequena = chapa("MDF-P", "MDF pequeno", 18, false);
    if let TipoMaterial::Chapa { comprimento, .. } = &mut pequena.tipo {
        *comprimento = Medida::de_decimos(6000);
    }
    let mut c = c;
    c.materiais.push(pequena);
    let id = s.trazer_material_do_catalogo(&c, "MDF-P", None).unwrap().0;
    s.editar_movel(
        m,
        EdicaoDoMovel::Material {
            trecho: 0,
            papel: PapelDoMaterial::Caixa,
            material: id,
        },
    )
    .unwrap();
    // A chapa de 600 × 1850: a altura de 720 já passa de 600... mas o maior lado é 1850.
    let e = s
        .editar_movel(m, dimensoes(mm(1900), None, None))
        .unwrap_err();
    assert!(
        e.to_string().contains("(600 × 1850 mm)"),
        "o limite é o da chapa de agora: {e}"
    );
    s.editar_movel(m, dimensoes(mm(1800), None, None)).unwrap();
}

#[test]
fn altura_total_no_painel_desconta_os_pes_e_muda_com_a_base() {
    let (mut s, m, _) = com_balcao();
    let passos = s.historico().passos_desfazer();
    s.editar_movel(
        m,
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: Medida::de_decimos(9000),
        },
    )
    .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!((p.altura.mm(), p.altura_total.mm()), (800.0, 900.0));
    assert_eq!(topo_do_movel(&s, m), 900.0);
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    s.desfazer().unwrap();
    assert_eq!(s.parametros_do_movel(m).unwrap().altura_total.mm(), 820.0);

    // Trocar a base muda a total (a caixa é a mesma): rodapé de 150 → 720 + 150.
    s.editar_movel(
        m,
        EdicaoDoMovel::Base {
            trecho: 0,
            base: Base::Rodape {
                altura: Medida::de_decimos(1500),
                recuo: Medida::de_decimos(500),
            },
        },
    )
    .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert_eq!((p.altura.mm(), p.altura_total.mm()), (720.0, 870.0));
    // Sem pés (no chão) a total é a da caixa.
    s.editar_movel(
        m,
        EdicaoDoMovel::Base {
            trecho: 0,
            base: Base::Chao,
        },
    )
    .unwrap();
    assert_eq!(s.parametros_do_movel(m).unwrap().altura_total.mm(), 720.0);
    // Altura total que não passa da altura dos pés é recusada.
    s.editar_movel(
        m,
        EdicaoDoMovel::Base {
            trecho: 0,
            base: Base::Pes {
                altura: Medida::de_decimos(1000),
                recuo_rodape: Medida::de_decimos(500),
            },
        },
    )
    .unwrap();
    let antes = s.projeto().clone();
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::AlturaTotal {
                trecho: 0,
                altura: Medida::de_decimos(1000),
            },
        )
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::MedidaInvalida(_)), "{erro:?}");
    assert_eq!(*s.projeto(), antes);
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
            let erro =
                inserir_com_tres(&mut s, &pedido(PontoDePartida::Balcao), &c, medidas).unwrap_err();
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
    let (m, r) = inserir_com_tres(
        &mut s,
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

/// Quantos itens de corrediça telescópica o projeto tem copiados.
fn corredicas_no_projeto(s: &Sessao) -> usize {
    s.projeto()
        .itens_ferragem()
        .iter()
        .filter(|(_, i)| matches!(i.regra, RegraFuracao::CorredicaTelescopica(_)))
        .count()
}

#[test]
fn a_insercao_usa_a_corredica_escolhida_no_pedido() {
    let mut c = catalogo();
    c.itens
        .insert(0, item("COR-BARATA", RegraFuracao::corredica_telescopica()));

    // A escolhida vale, seja a primeira do catálogo ou não, nos dois módulos com gavetas.
    for partida in [PontoDePartida::Gaveteiro, PontoDePartida::BalcaoMisto] {
        for codigo in ["COR-BARATA", "COR-45"] {
            let mut s = Sessao::nova();
            let mut p = pedido(partida);
            p.corredica = Some(codigo.into());
            let m = s.inserir_movel_de_partida(&p, &c).unwrap();
            assert_eq!(corredica_do_movel(&s, m), codigo, "{partida:?}");
            assert_eq!(corredicas_no_projeto(&s), 1);
            s.projeto().validar().unwrap();
        }
    }
}

#[test]
fn a_corredica_do_projeto_e_a_que_o_dialogo_oferece_e_nao_se_duplica() {
    let mut c = catalogo();
    c.itens
        .insert(0, item("COR-BARATA", RegraFuracao::corredica_telescopica()));

    // Projeto sem corrediça: nada a oferecer.
    let mut s = Sessao::nova();
    assert!(s.corredica_do_projeto().is_none());

    // Projeto que já usa a COR-45 (copiada antes, por exemplo, por outro gaveteiro).
    s.trazer_item_do_catalogo(&c, "COR-45").unwrap();
    assert_eq!(s.corredica_do_projeto().unwrap().codigo, "COR-45");
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoMisto), &c)
        .unwrap();
    assert_eq!(corredica_do_movel(&s, m), "COR-45");
    assert_eq!(
        corredicas_no_projeto(&s),
        1,
        "reaproveita a cópia, não duplica"
    );
    // E um segundo móvel com a mesma corrediça também não copia de novo.
    s.inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &c)
        .unwrap();
    assert_eq!(corredicas_no_projeto(&s), 1);

    // Outra corrediça escolhida (COR-BARATA) entra como cópia nova e vale só para o móvel dele.
    let mut p = pedido(PontoDePartida::Gaveteiro);
    p.corredica = Some("COR-BARATA".into());
    let outro = s.inserir_movel_de_partida(&p, &c).unwrap();
    assert_eq!(corredica_do_movel(&s, outro), "COR-BARATA");
    assert_eq!(corredica_do_movel(&s, m), "COR-45");
    assert_eq!(corredicas_no_projeto(&s), 2);
}

#[test]
fn corredica_do_projeto_com_outra_revisao_no_catalogo_e_reaproveitada() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let antiga = s.trazer_item_do_catalogo(&c, "COR-45").unwrap();
    // O catálogo revisou a corrediça (medidas novas): a cópia do projeto já não é igual a ela.
    let mut revisado = c.clone();
    let cor = revisado
        .itens
        .iter_mut()
        .find(|i| i.codigo == "COR-45")
        .unwrap();
    cor.revisao = 2;
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &revisado)
        .unwrap();
    assert_eq!(corredicas_no_projeto(&s), 1, "não faz segunda cópia");
    assert_eq!(corredica_do_movel(&s, m), "COR-45");
    assert_eq!(s.corredica_do_projeto().unwrap().revisao, 1);
    assert!(s.projeto().obter(antiga).is_some());
    s.projeto().validar().unwrap();
}

#[test]
fn corredica_do_projeto_que_saiu_do_catalogo_ainda_serve_na_insercao() {
    let c = catalogo();
    let mut s = Sessao::nova();
    s.trazer_item_do_catalogo(&c, "COR-45").unwrap();
    // O catálogo de hoje não tem mais nenhuma corrediça.
    let mut sem = c.clone();
    sem.itens
        .retain(|i| !matches!(i.regra, RegraFuracao::CorredicaTelescopica(_)));
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoMisto), &sem)
        .unwrap();
    assert_eq!(corredica_do_movel(&s, m), "COR-45");
    assert_eq!(corredicas_no_projeto(&s), 1);
    // Mas uma corrediça que não está nem no projeto nem no catálogo continua recusada.
    let mut p = pedido(PontoDePartida::Gaveteiro);
    p.corredica = Some("COR-X".into());
    let antes = s.projeto().clone();
    assert!(matches!(
        s.inserir_movel_de_partida(&p, &sem),
        Err(ErroEdicao::Catalogo(_))
    ));
    assert_eq!(s.projeto(), &antes);
}

#[test]
fn a_insercao_com_corredica_e_um_passo_so_e_desfaz_a_copia_junto() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let passos = s.historico().passos_desfazer();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &c)
        .unwrap();
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    assert_eq!(corredicas_no_projeto(&s), 1);
    s.desfazer().unwrap();
    assert!(s.projeto().obter(m).is_none());
    assert_eq!(
        corredicas_no_projeto(&s),
        0,
        "a cópia da corrediça sai junto"
    );
    s.refazer().unwrap();
    assert_eq!(corredica_do_movel(&s, m), "COR-45");
}

#[test]
fn modulo_com_gavetas_exige_a_corredica_no_pedido_e_nao_muda_nada() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    for partida in [PontoDePartida::Gaveteiro, PontoDePartida::BalcaoMisto] {
        assert!(partida.usa_corredica());
        // Sem corrediça no pedido: recusa, mesmo com corrediça no catálogo e no projeto.
        let mut p = pedido(partida);
        p.corredica = None;
        let erro = s.inserir_movel_de_partida(&p, &c).unwrap_err();
        assert!(matches!(erro, ErroEdicao::Catalogo(_)), "{erro:?}");
        assert!(erro.to_string().contains("escolha uma corrediça"), "{erro}");
        // Código que não está no catálogo.
        p.corredica = Some("NAO-EXISTE".into());
        let erro = s.inserir_movel_de_partida(&p, &c).unwrap_err();
        assert!(erro.to_string().contains("não está no catálogo"), "{erro}");
        // Item de outro modelo de regra (uma dobradiça não é corrediça).
        p.corredica = Some("DOB-35".into());
        let erro = s.inserir_movel_de_partida(&p, &c).unwrap_err();
        assert!(
            erro.to_string()
                .contains("regra de furação de outro modelo"),
            "{erro}"
        );
    }
    assert_eq!(*s.projeto(), antes);

    // Os módulos sem gavetas seguem entrando sem corrediça, e se o pedido traz uma ela é
    // ignorada: não copia item sem uso para o projeto.
    for partida in [PontoDePartida::Balcao, PontoDePartida::Nicho] {
        let mut p = pedido(partida);
        p.corredica = None;
        s.inserir_movel_de_partida(&p, &c).unwrap();
    }
    s.inserir_movel_de_partida(&pedido(PontoDePartida::Aereo), &c)
        .unwrap();
    assert_eq!(corredicas_no_projeto(&s), 0);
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
            r.cantos.push(modelo::Canto {
                virada: modelo::Lado::Direita,
                passa: modelo::Passa::Primeiro,
                tipo: modelo::TipoDeCanto::Cego,
                regua: modelo::Medida::ZERO,
            });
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
    r.cantos.push(modelo::Canto {
        virada: modelo::Lado::Direita,
        passa: modelo::Passa::Primeiro,
        tipo: modelo::TipoDeCanto::Cego,
        regua: modelo::Medida::ZERO,
    });
    let antes = r.clone();
    let erro = editor::movel::aplicar(
        &mut r,
        &EdicaoDoMovel::AdicionarFrente {
            cobre: vec![vao_a, vao_b],
            tipo: TipoFrente::Fixa,
            dobradica: None,
            puxador: None,
        },
        Medida::de_decimos(180),
    )
    .unwrap_err();
    assert_eq!(erro, ErroEdicao::FrenteDeVariosTrechos);
    assert_eq!(r, antes, "a receita não mudou");
}

// ------------------------------------------------------------------ pistão e altura de instalação

/// A altura (z) da base do móvel no espaço da obra.
fn altura_da_base(s: &Sessao, m: Id<Movel>) -> f64 {
    s.projeto()
        .obter(m)
        .unwrap()
        .posicao
        .aplicar([0.0, 0.0, 0.0])[2]
}

#[test]
fn altura_de_instalacao_do_aereo_e_do_nicho_e_1500() {
    let c = catalogo();
    for partida in [PontoDePartida::Aereo, PontoDePartida::Nicho] {
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
        assert_eq!(altura_da_base(&s, m), 1500.0, "{partida:?}");
        s.projeto().validar().unwrap();
    }
    // O balcão e os outros ficam no piso.
    for partida in [
        PontoDePartida::Balcao,
        PontoDePartida::Torre,
        PontoDePartida::BalcaoDePia,
    ] {
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
        assert_eq!(altura_da_base(&s, m), 0.0, "{partida:?}");
    }
}

#[test]
fn nicho_nasce_suspenso() {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Nicho), &catalogo())
        .unwrap();
    let r = s.projeto().obter(m).unwrap().receita.clone().unwrap();
    assert_eq!(r.trechos[0].caixa.base, modelo::Base::Suspenso);
    assert!(PontoDePartida::Nicho.suspenso());
}

#[test]
fn basculante_entra_com_o_topo_a_2200_com_a_altura_de_fabrica_e_com_a_digitada() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::AereoBasculante), &c)
        .unwrap();
    let altura = s.parametros_do_movel(m).unwrap().altura.mm();
    assert_eq!(altura, 350.0);
    assert_eq!(altura_da_base(&s, m), 1850.0);
    assert_eq!(altura_da_base(&s, m) + altura, 2200.0);

    // Com a altura digitada na inserção, o topo continua a 2200.
    let mut s = Sessao::nova();
    let (m, _) = inserir_com_tres(
        &mut s,
        &pedido(PontoDePartida::AereoBasculante),
        &c,
        [None, Some(Medida::de_decimos(4000)), None],
    )
    .unwrap();
    assert_eq!(s.parametros_do_movel(m).unwrap().altura.mm(), 400.0);
    assert_eq!(altura_da_base(&s, m), 1800.0);

    // O aéreo comum com a altura digitada mantém a base a 1500 (muda o topo).
    let (m, _) = inserir_com_tres(
        &mut s,
        &pedido(PontoDePartida::Aereo),
        &c,
        [None, Some(Medida::de_decimos(9000)), None],
    )
    .unwrap();
    assert_eq!(altura_da_base(&s, m), 1500.0);
}

#[test]
fn mudar_a_altura_do_aereo_basculante_mantem_o_topo_e_desce_a_base() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::AereoBasculante), &c)
        .unwrap();
    assert_eq!(altura_da_base(&s, m), 1850.0);
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();

    // 350 -> 400: o topo continua a 2200, a base desce para 1800.
    s.editar_movel(
        m,
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: Medida::de_decimos(4000),
        },
    )
    .unwrap();
    assert_eq!(s.parametros_do_movel(m).unwrap().altura.mm(), 400.0);
    assert_eq!(altura_da_base(&s, m), 1800.0);
    assert_eq!(altura_da_base(&s, m) + 400.0, 2200.0);
    // Um passo só: a altura e a posição voltam juntas.
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    s.projeto().validar().unwrap();

    // Mais baixo: a base sobe, o topo segue a 2200. Pelo `Dimensoes` também.
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: None,
            altura: Some(Medida::de_decimos(3000)),
            profundidade: None,
        },
    )
    .unwrap();
    assert_eq!(altura_da_base(&s, m), 1900.0);
    // Mudar só a largura não mexe na altura da base.
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(Medida::de_decimos(9000)),
            altura: None,
            profundidade: None,
        },
    )
    .unwrap();
    assert_eq!(altura_da_base(&s, m), 1900.0);
    // Mais alto que o topo: apoiado no piso, sem afundar.
    s.editar_movel(
        m,
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: Medida::de_decimos(25000),
        },
    )
    .unwrap();
    assert_eq!(altura_da_base(&s, m), 0.0);

    for _ in 0..3 {
        s.desfazer().unwrap();
    }
    s.desfazer().unwrap();
    assert_eq!(s.projeto(), &antes);
    assert_eq!(altura_da_base(&s, m), 1850.0);
}

#[test]
fn mudar_a_altura_do_aereo_comum_e_do_balcao_nao_muda_a_base() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let aereo = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Aereo), &c)
        .unwrap();
    let nicho = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Nicho), &c)
        .unwrap();
    let balcao = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    for (m, base) in [(aereo, 1500.0), (nicho, 1500.0), (balcao, 0.0)] {
        s.editar_movel(
            m,
            EdicaoDoMovel::AlturaTotal {
                trecho: 0,
                altura: Medida::de_decimos(9000),
            },
        )
        .unwrap();
        assert_eq!(altura_da_base(&s, m), base);
    }
}

#[test]
fn altura_de_instalacao_do_basculante_nunca_fica_abaixo_do_piso() {
    assert_eq!(
        PontoDePartida::AereoBasculante.altura_de_instalacao(350.0),
        1850.0
    );
    assert_eq!(
        PontoDePartida::AereoBasculante.altura_de_instalacao(2200.0),
        0.0
    );
    assert_eq!(
        PontoDePartida::AereoBasculante.altura_de_instalacao(2500.0),
        0.0
    );
    assert_eq!(PontoDePartida::Aereo.altura_de_instalacao(2500.0), 1500.0);
    assert_eq!(PontoDePartida::Nicho.altura_de_instalacao(100.0), 1500.0);
    assert_eq!(PontoDePartida::Balcao.altura_de_instalacao(720.0), 0.0);
}

#[test]
fn aereo_basculante_inserido_tem_pistao_sem_pendencia_nem_achado() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::AereoBasculante), &c)
        .unwrap();
    let p = s.projeto();
    p.validar().unwrap();
    // Dois pistões (um por lateral) e a cópia do item no projeto.
    let pistoes = p
        .ferragens_do_movel(m)
        .filter(|(_, f)| {
            f.chave()
                .is_some_and(|k| k.tipo == modelo::TipoFerragem::Pistao)
        })
        .count();
    assert_eq!(pistoes, 2);
    assert_eq!(p.itens_ferragem().len(), 6);
    let achados = chapas::verificar(p);
    assert!(achados.is_empty(), "{achados:#?}");
    let parametros = s.parametros_do_movel(m).unwrap();
    assert!(parametros.frentes[0].pistao.is_some());
}

#[test]
fn pistao_do_pedido_so_e_copiado_para_o_movel_que_o_usa() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Aereo), &c)
        .unwrap();
    assert_eq!(s.projeto().itens_ferragem().len(), 5);
    assert!(
        s.parametros_do_movel(m)
            .unwrap()
            .frentes
            .iter()
            .all(|f| f.pistao.is_none())
    );
    // Sem item de pistão no pedido, o basculante entra sem pistão e sem pendência.
    let mut sem = pedido(PontoDePartida::AereoBasculante);
    sem.pistao = None;
    let mut s = Sessao::nova();
    let m = s.inserir_movel_de_partida(&sem, &c).unwrap();
    assert_eq!(s.projeto().itens_ferragem().len(), 5);
    assert!(
        s.parametros_do_movel(m).unwrap().frentes[0]
            .pistao
            .is_none()
    );
    assert!(chapas::verificar(s.projeto()).is_empty());
}

#[test]
fn pistao_com_regra_de_outro_modelo_no_pedido_e_recusado() {
    let mut p = pedido(PontoDePartida::AereoBasculante);
    p.pistao = Some("PUX-128".into());
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let e = s.inserir_movel_de_partida(&p, &catalogo()).unwrap_err();
    assert!(matches!(e, ErroEdicao::Catalogo(_)), "{e:?}");
    assert_eq!(s.projeto(), &antes);
}

#[test]
fn pistao_na_frente_basculante_pela_edicao_do_movel() {
    let c = catalogo();
    let mut sem = pedido(PontoDePartida::AereoBasculante);
    sem.pistao = None;
    let mut s = Sessao::nova();
    let m = s.inserir_movel_de_partida(&sem, &c).unwrap();
    let no = s.parametros_do_movel(m).unwrap().frentes[0].no;
    let id_item = s.trazer_item_do_catalogo(&c, "PIS-80").unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no,
            alteracao: AlteracaoDeFrente::Pistao(Some(id_item)),
        },
    )
    .unwrap();
    assert_eq!(
        s.parametros_do_movel(m).unwrap().frentes[0].pistao,
        Some(id_item)
    );
    let pistoes = s
        .projeto()
        .ferragens_do_movel(m)
        .filter(|(_, f)| {
            f.chave()
                .is_some_and(|k| k.tipo == modelo::TipoFerragem::Pistao)
        })
        .count();
    assert_eq!(pistoes, 2);
}

#[test]
fn trocar_a_frente_basculante_por_outro_tipo_tira_o_pistao_no_mesmo_passo() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::AereoBasculante), &c)
        .unwrap();
    let (no, item) = {
        let f = &s.parametros_do_movel(m).unwrap().frentes[0];
        (f.no, f.pistao.expect("o aéreo basculante vem com pistão"))
    };
    let pistoes = |s: &Sessao| {
        s.projeto()
            .ferragens_do_movel(m)
            .filter(|(_, f)| f.item == item)
            .count()
    };
    assert_eq!(pistoes(&s), 2);
    let passos = s.historico().passos_desfazer();
    let antes = s.projeto().clone();

    // Basculante para basculante não mexe no pistão.
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no,
            alteracao: AlteracaoDeFrente::Tipo(TipoFrente::Basculante),
        },
    )
    .unwrap();
    assert_eq!(
        s.parametros_do_movel(m).unwrap().frentes[0].pistao,
        Some(item)
    );

    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no,
            alteracao: AlteracaoDeFrente::Tipo(TipoFrente::Porta {
                lado: modelo::LadoPorta::Esquerda,
            }),
        },
    )
    .unwrap();
    // O item deixa de ser usado pela frente e pelas ferragens aplicadas do móvel.
    assert!(
        s.parametros_do_movel(m).unwrap().frentes[0]
            .pistao
            .is_none()
    );
    assert_eq!(pistoes(&s), 0);
    let receita = s.projeto().obter(m).unwrap().receita.as_ref().unwrap();
    assert!(
        receita.trechos[0]
            .frentes
            .iter()
            .all(|f| f.pistao != Some(item))
    );
    // (A porta de 800 mm de largura gera o aviso de porta larga, e nenhum achado de pistão.)
    assert!(
        chapas::verificar(s.projeto())
            .iter()
            .all(|a| !a.mensagem.contains("pistão"))
    );
    s.projeto().validar().unwrap();

    // Um passo só de desfazer (a troca de tipo e o pistão saem juntos; a volta ao mesmo tipo
    // não mudou nada e não abriu passo), e o pistão volta com ele.
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    s.desfazer().unwrap();
    assert_eq!(s.projeto(), &antes);
    assert_eq!(
        s.parametros_do_movel(m).unwrap().frentes[0].pistao,
        Some(item)
    );
    assert_eq!(pistoes(&s), 2);
}

// ------------------------------------------------------------------ régua e parte cega (M1)

/// Ajusta a régua de canto do padrão da empresa (a que os pontos em L e U põem nos cantos).
fn com_regua(s: &mut Sessao, mm: f64) {
    let padrao = modelo::PadraoConstrutivo {
        regua_de_canto: modelo::Medida::de_mm(mm).unwrap(),
        ..modelo::PadraoConstrutivo::default()
    };
    s.definir_padrao_da_empresa(padrao);
}

/// Faixa em X (mm, no espaço do móvel) de cada chapa do móvel com o papel e o trecho dados.
fn faixas_em_x(s: &Sessao, m: Id<Movel>, papel: Papel, trecho: u8) -> Vec<(f64, f64)> {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == papel && c.chave().is_some_and(|k| k.trecho == trecho))
        .map(|(_, c)| {
            let b = caixa_envolvente(c).unwrap();
            (b.min[0].mm(), b.max[0].mm())
        })
        .collect()
}

/// A única faixa em X de um papel num trecho.
fn faixa_unica(s: &Sessao, m: Id<Movel>, papel: Papel, trecho: u8) -> (f64, f64) {
    let v = faixas_em_x(s, m, papel.clone(), trecho);
    assert_eq!(v.len(), 1, "{papel:?} do trecho {trecho}: {v:?}");
    v[0]
}

fn assert_mm(obtido: f64, esperado: f64, qual: &str) {
    assert!(
        (obtido - esperado).abs() < 0.05,
        "{qual}: obtido {obtido} mm, esperado {esperado} mm"
    );
}

#[test]
fn balcao_em_l_divisoria_fica_rente_a_regua_e_a_porta_do_a_nao_passa_dela() {
    let c = catalogo();
    let mut s = Sessao::nova();
    com_regua(&mut s, 50.0);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    // A divisória do A (X 904 a 922) encosta na régua do B (X 922 a 940): não há vão de 18 mm.
    let (div_min, div_max) = faixa_unica(&s, m, Papel::Divisoria, 0);
    let (regua_min, _) = faixa_unica(&s, m, Papel::Regua, 1);
    assert_mm(div_min, 904.0, "divisória do A, início");
    assert_mm(div_max, 922.0, "divisória do A, fim");
    assert_mm(regua_min, 922.0, "régua do B, início");
    // A porta do A entra na metade da divisória e para antes da régua.
    let porta_max = faixas_em_x(&s, m, Papel::Porta, 0)
        .iter()
        .map(|f| f.1)
        .fold(f64::MIN, f64::max);
    assert!(porta_max <= regua_min + 0.05, "porta do A até {porta_max}");
    assert!(
        porta_max > div_min,
        "porta do A até {porta_max}, antes da divisória"
    );
    assert!(
        achados_do_movel(&s, m)
            .iter()
            .all(|a| a.codigo != chapas::verificacao::Codigo::ChapasSeAtravessam),
        "{:?}",
        achados_do_movel(&s, m)
    );
}

#[test]
fn roupeiro_em_u_divisorias_do_b_ficam_rente_as_reguas_de_a_e_c() {
    let c = catalogo();
    let mut s = Sessao::nova();
    com_regua(&mut s, 50.0);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmU), &c)
        .unwrap();
    // O roupeiro em U nasce aberto (F2c-1), e aberto não tem régua. Este teste é do canto cego
    // com régua 50: troca os cantos para cego antes de conferir.
    let cego: Vec<modelo::Canto> = s
        .projeto()
        .obter(m)
        .unwrap()
        .receita
        .as_ref()
        .unwrap()
        .cantos
        .iter()
        .map(|c| modelo::Canto {
            tipo: modelo::TipoDeCanto::Cego,
            ..*c
        })
        .collect();
    s.editar_movel(m, editor::EdicaoDoMovel::Cantos(cego))
        .unwrap();
    // Divisórias do B nas duas pontas, cada uma rente à régua do trecho de fora (A à esquerda,
    // C à direita): nenhuma fresta de 18 mm entre elas.
    let mut divisorias = faixas_em_x(&s, m, Papel::Divisoria, 1);
    divisorias.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(divisorias.len(), 2, "{divisorias:?}");
    let (regua_a_min, regua_a_max) = faixa_unica(&s, m, Papel::Regua, 0);
    let (regua_c_min, regua_c_max) = faixa_unica(&s, m, Papel::Regua, 2);
    assert_mm(
        divisorias[0].0,
        regua_a_max,
        "divisória esquerda do B, rente à régua do A",
    );
    assert_mm(
        divisorias[1].1,
        regua_c_min,
        "divisória direita do B, rente à régua do C",
    );
    assert_mm(regua_a_min, 600.0, "régua do A, início");
    assert_mm(regua_c_max, 1200.0, "régua do C, fim");
    // As portas do B não passam das réguas.
    for (min, max) in faixas_em_x(&s, m, Papel::Porta, 1) {
        assert!(min >= regua_a_max - 0.05, "porta do B começa em {min}");
        assert!(max <= regua_c_min + 0.05, "porta do B acaba em {max}");
    }
    assert!(
        achados_do_movel(&s, m)
            .iter()
            .all(|a| a.codigo != chapas::verificacao::Codigo::ChapasSeAtravessam),
        "{:?}",
        achados_do_movel(&s, m)
    );
}

#[test]
fn balcao_em_l_com_regua_zero_divisoria_do_a_fica_como_com_regua_e_sem_peca_nem_achado() {
    let c = catalogo();
    let mut s = Sessao::nova();
    com_regua(&mut s, 0.0);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    // A parte cega do A tem a mesma conta de com régua (d_S + e_fr - e_caixa): a divisória fica
    // em X 904 a 922, como no teste com régua 50.
    let (div_min, div_max) = faixa_unica(&s, m, Papel::Divisoria, 0);
    assert_mm(div_min, 904.0, "divisória do A, início");
    assert_mm(div_max, 922.0, "divisória do A, fim");
    // Sem régua de canto: nenhuma peça de régua, nenhuma pendência do motor e nenhum achado.
    assert_eq!(chapas_do_papel(&s, m, Papel::Regua), 0);
    let pendencias = pendencias_do_motor(&mut s, m);
    assert!(pendencias.is_empty(), "{pendencias:?}");
    let achados = achados_do_movel(&s, m);
    assert!(achados.is_empty(), "{achados:?}");
}

#[test]
fn roupeiro_em_u_com_regua_zero_divisorias_do_b_ficam_como_com_regua_e_sem_peca_nem_achado() {
    let c = catalogo();
    let mut s = Sessao::nova();
    com_regua(&mut s, 0.0);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmU), &c)
        .unwrap();
    let mut divisorias = faixas_em_x(&s, m, Papel::Divisoria, 1);
    divisorias.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(divisorias.len(), 2, "{divisorias:?}");
    // As mesmas posições de com régua 50: a régua de A ocupa X 600 a 618 e a divisória do B
    // começa em 618; a de C ocupa X 1182 a 1200 e a divisória do B acaba em 1182.
    assert_mm(divisorias[0].0, 618.0, "divisória esquerda do B, início");
    assert_mm(divisorias[0].1, 636.0, "divisória esquerda do B, fim");
    assert_mm(divisorias[1].0, 1164.0, "divisória direita do B, início");
    assert_mm(divisorias[1].1, 1182.0, "divisória direita do B, fim");
    // Sem régua de canto: nenhuma peça de régua, nenhuma pendência do motor e nenhum achado.
    assert_eq!(chapas_do_papel(&s, m, Papel::Regua), 0);
    let pendencias = pendencias_do_motor(&mut s, m);
    assert!(pendencias.is_empty(), "{pendencias:?}");
    let achados = achados_do_movel(&s, m);
    assert!(achados.is_empty(), "{achados:?}");
}
