//! Testes do eletroduto e dos campos do formato 30 (modelo): o que não aparece no JSON quando vazio,
//! o JSON exato do ponto com potência e letras e do eletroduto, transação com desfazer, a opção do
//! caderno, e a família e os conteúdos da planta.

use modelo::{
    Ambiente, ApoioDoPonto, Comodo, ConteudoDaPlanta, Eletroduto, EstadoDoEletroduto,
    FamiliaDoPonto, Fase, Id, LadoReferencia, Nivel, Parede, PercursoDoEletroduto, Ponto,
    PontoPlanta, Projeto, TipoDePonto, Uuid, VERSAO_FORMATO,
};

/// Todos os tipos de ponto, na ordem do enum (20). Lista escrita à mão.
const TODOS: [TipoDePonto; 20] = [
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
    TipoDePonto::Quadro,
];

fn projeto_base() -> (Projeto, Id<Parede>, Id<Comodo>) {
    let mut p = Projeto::novo("Eletroduto");
    let mut ids = None;
    p.transacao("base", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".to_owned(),
            elevacao: 0.0,
            pe_direito: 2700.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Sala".to_owned(),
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
            nome: "Sala".to_owned(),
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
        ids = Some((parede, comodo));
        Ok::<_, modelo::Erro>(())
    })
    .unwrap();
    let (parede, comodo) = ids.unwrap();
    (p, parede, comodo)
}

fn ponto_na_parede(tipo: TipoDePonto, parede: Id<Parede>, posicao: f64) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia: true,
        },
        altura: Some(300.0),
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

#[test]
fn versao_do_formato_e_30() {
    assert_eq!(VERSAO_FORMATO, 31);
}

#[test]
fn projeto_novo_nao_grava_os_campos_novos() {
    let p = Projeto::novo("Vazio");
    let json = serde_json::to_string(&p).unwrap();
    assert!(!json.contains("\"eletrodutos\""), "{json}");
    assert!(!json.contains("dados_e_tv_em_folha_propria"), "{json}");
    assert!(json.contains("\"versao_formato\":31"), "{json}");
}

#[test]
fn projeto_com_ponto_comum_nao_grava_as_chaves_novas() {
    let (mut p, parede, _) = projeto_base();
    p.transacao("ponto", |tx| {
        tx.inserir(ponto_na_parede(TipoDePonto::TomadaBaixa, parede, 1200.0));
        Ok::<_, modelo::Erro>(())
    })
    .unwrap();
    let json = serde_json::to_string(&p).unwrap();
    assert!(!json.contains("potencia_w"), "{json}");
    assert!(!json.contains("\"comandos\""), "{json}");
    assert!(!json.contains("\"eletrodutos\""), "{json}");
    assert!(!json.contains("dados_e_tv_em_folha_propria"), "{json}");
}

#[test]
fn ponto_com_600_w_e_duas_letras_tem_json_exato_e_volta_igual() {
    let parede = Id::<Parede>::de_uuid(Uuid::from_u128(1));
    let mut ponto = ponto_na_parede(TipoDePonto::TomadaBaixa, parede, 1200.0);
    ponto.potencia_w = Some(600);
    ponto.comandos = vec!["a".to_owned(), "b".to_owned()];
    let json = serde_json::to_string(&ponto).unwrap();
    assert_eq!(
        json,
        r#"{"tipo":"tomada_baixa","apoio":{"tipo":"parede","parede":"00000000-0000-0000-0000-000000000001","posicao":1200.0,"lado_referencia":true},"altura":300.0,"potencia_w":600,"comandos":["a","b"],"observacao":"","fase":"construir","etiquetas":[]}"#
    );
    let lido: Ponto = serde_json::from_str(&json).unwrap();
    assert_eq!(lido, ponto);
    assert_eq!(serde_json::to_string(&lido).unwrap(), json);
}

#[test]
fn eletroduto_de_cada_percurso_e_estado_tem_json_exato_e_volta_igual() {
    let a = Id::<Ponto>::de_uuid(Uuid::from_u128(10));
    let b = Id::<Ponto>::de_uuid(Uuid::from_u128(11));
    let percursos = [
        (PercursoDoEletroduto::Teto, "teto"),
        (PercursoDoEletroduto::Piso, "piso"),
        (PercursoDoEletroduto::Parede, "parede"),
    ];
    let estados = [
        (EstadoDoEletroduto::Sugerido, "sugerido"),
        (EstadoDoEletroduto::Manual, "manual"),
        (EstadoDoEletroduto::Recusado, "recusado"),
    ];
    for (percurso, nome_percurso) in percursos {
        for (estado, nome_estado) in estados {
            let eletroduto = Eletroduto {
                a,
                b,
                percurso,
                flecha: 300.0,
                estado,
            };
            let json = serde_json::to_string(&eletroduto).unwrap();
            assert_eq!(
                json,
                format!(
                    r#"{{"a":"00000000-0000-0000-0000-00000000000a","b":"00000000-0000-0000-0000-00000000000b","percurso":"{nome_percurso}","flecha":300.0,"estado":"{nome_estado}"}}"#
                ),
            );
            let lido: Eletroduto = serde_json::from_str(&json).unwrap();
            assert_eq!(lido, eletroduto);
        }
    }
}

#[test]
fn eletroduto_inserir_alterar_e_remover_com_desfazer_volta_ao_projeto_igual() {
    let (mut p, parede, _) = projeto_base();
    let ((a, b), _) = p
        .transacao("pontos", |tx| {
            let a = tx.inserir(ponto_na_parede(TipoDePonto::TomadaBaixa, parede, 1000.0));
            let b = tx.inserir(ponto_na_parede(TipoDePonto::Interruptor, parede, 2000.0));
            Ok::<_, modelo::Erro>((a, b))
        })
        .unwrap();
    let antes_do_eletroduto = p.clone();

    let (id_eletroduto, reg_insercao) = p
        .transacao("inserir eletroduto", |tx| {
            Ok::<_, modelo::Erro>(tx.inserir(Eletroduto {
                a,
                b,
                percurso: PercursoDoEletroduto::Teto,
                flecha: 300.0,
                estado: EstadoDoEletroduto::Sugerido,
            }))
        })
        .unwrap();
    assert_eq!(p.eletrodutos().len(), 1);

    let ((), reg_alteracao) = p
        .transacao("alterar eletroduto", |tx| {
            tx.alterar(id_eletroduto, |e| {
                e.estado = EstadoDoEletroduto::Manual;
                e.flecha = -150.0;
            })
        })
        .unwrap();
    let alterado = p.eletrodutos().obter(id_eletroduto).unwrap().clone();
    assert_eq!(alterado.estado, EstadoDoEletroduto::Manual);
    assert_eq!(alterado.flecha, -150.0);

    let antes_da_remocao = p.clone();
    let (_, reg_remocao) = p
        .transacao("remover eletroduto", |tx| {
            tx.remover(id_eletroduto).map(|_| ())
        })
        .unwrap();
    assert!(p.eletrodutos().is_empty());

    // Desfazer, do último para o primeiro, volta a cada estado anterior.
    p.aplicar(&reg_remocao.inverso()).unwrap();
    assert_eq!(p, antes_da_remocao);
    assert_eq!(p.eletrodutos().obter(id_eletroduto), Some(&alterado));
    p.aplicar(&reg_alteracao.inverso()).unwrap();
    assert_eq!(
        p.eletrodutos().obter(id_eletroduto).unwrap().estado,
        EstadoDoEletroduto::Sugerido
    );
    p.aplicar(&reg_insercao.inverso()).unwrap();
    assert_eq!(p, antes_do_eletroduto);
}

#[test]
fn opcao_do_caderno_ida_e_volta_e_aparece_so_quando_ligada() {
    let (mut p, _, _) = projeto_base();
    p.transacao("opcao", |tx| {
        tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = true);
        Ok::<_, modelo::Erro>(())
    })
    .unwrap();
    assert!(p.meta().dados_e_tv_em_folha_propria);
    let json = serde_json::to_string(&p).unwrap();
    assert!(
        json.contains("\"dados_e_tv_em_folha_propria\":true"),
        "{json}"
    );
    let lido: Projeto = serde_json::from_str(&json).unwrap();
    assert!(lido.meta().dados_e_tv_em_folha_propria);
    assert_eq!(serde_json::to_string(&lido).unwrap(), json);
}

#[test]
fn familia_dos_20_tipos() {
    let esperado = [
        (TipoDePonto::LuzDeTeto, "LT", FamiliaDoPonto::Luz),
        (TipoDePonto::LuzDeParede, "LP", FamiliaDoPonto::Luz),
        (TipoDePonto::Arandela, "AR", FamiliaDoPonto::Luz),
        (TipoDePonto::Interruptor, "S", FamiliaDoPonto::Luz),
        (TipoDePonto::InterruptorParalelo, "S3", FamiliaDoPonto::Luz),
        (TipoDePonto::TomadaBaixa, "TB", FamiliaDoPonto::Forca),
        (TipoDePonto::TomadaMedia, "TM", FamiliaDoPonto::Forca),
        (TipoDePonto::TomadaAlta, "TA", FamiliaDoPonto::Forca),
        (
            TipoDePonto::TomadaDeUsoEspecifico,
            "TUE",
            FamiliaDoPonto::Forca,
        ),
        (TipoDePonto::ArCondicionado, "AC", FamiliaDoPonto::Forca),
        (TipoDePonto::Dados, "DD", FamiliaDoPonto::Dados),
        (TipoDePonto::Tv, "TV", FamiliaDoPonto::Dados),
        (TipoDePonto::AguaFria, "AF", FamiliaDoPonto::Hidraulica),
        (TipoDePonto::AguaQuente, "AQ", FamiliaDoPonto::Hidraulica),
        (TipoDePonto::Esgoto, "ESG", FamiliaDoPonto::Hidraulica),
        (TipoDePonto::Ralo, "RL", FamiliaDoPonto::Hidraulica),
        (TipoDePonto::Gas, "GAS", FamiliaDoPonto::Hidraulica),
        (
            TipoDePonto::RegistroDeAgua,
            "RA",
            FamiliaDoPonto::Hidraulica,
        ),
        (TipoDePonto::RegistroDeGas, "RG", FamiliaDoPonto::Hidraulica),
        (TipoDePonto::Quadro, "QD", FamiliaDoPonto::Quadro),
    ];
    assert_eq!(esperado.len(), TODOS.len());
    for (tipo, sigla, familia) in esperado {
        assert_eq!(tipo.sigla(), sigla);
        assert_eq!(tipo.familia(), familia, "família de {sigla}");
    }
    assert_eq!(
        serde_json::to_string(&TipoDePonto::Quadro).unwrap(),
        "\"quadro\""
    );
    assert_eq!(TipoDePonto::Quadro.nome(), "Quadro de distribuição");
}

#[test]
fn mostra_ponto_por_conteudo_e_opcao() {
    let siglas = |conteudo: ConteudoDaPlanta, folha_propria: bool| -> Vec<&'static str> {
        let mut s: Vec<&'static str> = TODOS
            .iter()
            .filter(|t| conteudo.mostra_ponto(**t, folha_propria))
            .map(|t| t.sigla())
            .collect();
        s.sort_unstable();
        s
    };
    let ordenado = |v: &[&'static str]| {
        let mut v = v.to_vec();
        v.sort_unstable();
        v
    };
    let todas: Vec<&str> = TODOS.iter().map(|t| t.sigla()).collect();
    for conteudo in [
        ConteudoDaPlanta::SemMoveis,
        ConteudoDaPlanta::DemolirEConstruir,
        ConteudoDaPlanta::Pontos,
    ] {
        assert_eq!(siglas(conteudo, false), ordenado(&todas), "{conteudo:?}");
        assert_eq!(siglas(conteudo, true), ordenado(&todas), "{conteudo:?}");
    }
    assert_eq!(
        siglas(ConteudoDaPlanta::Luz, false),
        ordenado(&["LT", "LP", "AR", "S", "S3", "QD"])
    );
    assert_eq!(
        siglas(ConteudoDaPlanta::Luz, true),
        ordenado(&["LT", "LP", "AR", "S", "S3", "QD"])
    );
    assert_eq!(
        siglas(ConteudoDaPlanta::Forca, false),
        ordenado(&["TB", "TM", "TA", "TUE", "AC", "DD", "TV", "QD"])
    );
    assert_eq!(
        siglas(ConteudoDaPlanta::Forca, true),
        ordenado(&["TB", "TM", "TA", "TUE", "AC", "QD"])
    );
    assert_eq!(
        siglas(ConteudoDaPlanta::DadosETv, false),
        ordenado(&["DD", "TV", "QD"])
    );
    assert_eq!(
        siglas(ConteudoDaPlanta::DadosETv, true),
        ordenado(&["DD", "TV", "QD"])
    );
    assert_eq!(
        siglas(ConteudoDaPlanta::Hidraulica, false),
        ordenado(&["AF", "AQ", "ESG", "RL", "GAS", "RA", "RG"])
    );
    assert_eq!(
        siglas(ConteudoDaPlanta::Hidraulica, true),
        ordenado(&["AF", "AQ", "ESG", "RL", "GAS", "RA", "RG"])
    );
}

#[test]
fn conteudos_gravam_com_o_nome_combinado() {
    assert_eq!(
        serde_json::to_string(&ConteudoDaPlanta::Luz).unwrap(),
        "\"luz\""
    );
    assert_eq!(
        serde_json::to_string(&ConteudoDaPlanta::Forca).unwrap(),
        "\"forca\""
    );
    assert_eq!(
        serde_json::to_string(&ConteudoDaPlanta::DadosETv).unwrap(),
        "\"dados_e_tv\""
    );
    assert_eq!(
        serde_json::to_string(&ConteudoDaPlanta::Hidraulica).unwrap(),
        "\"hidraulica\""
    );
}
