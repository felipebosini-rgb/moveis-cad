//! Os códigos em outros sistemas no projeto aberto: contar, atualizar (com desfazer e refazer), o que
//! não muda, e a inserção de móvel que reaproveita a cópia mesmo depois de o código mudar.

use std::collections::BTreeMap;

use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{Chapa, Id, ItemFerragem, Material, Medida, Projeto, RegraFuracao, TipoMaterial};

fn codigos(pares: &[(&str, &str)]) -> BTreeMap<String, String> {
    pares
        .iter()
        .map(|(s, c)| ((*s).to_owned(), (*c).to_owned()))
        .collect()
}

fn chapa(codigo: &str, espessura_mm: i32, mapa: BTreeMap<String, String>) -> Material {
    Material {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: mapa,
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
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
        cor: Some([240, 240, 240]),
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao, mapa: BTreeMap<String, String>) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: mapa,
        regra,
        conferido_em: None,
    }
}

/// O catálogo de partida: sem nenhum código em outro sistema.
fn catalogo_sem_codigos() -> CatalogoDaEmpresa {
    catalogo_com(
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    )
}

/// O catálogo com os mapas dados para MDF-B18, MDF-M18 (chapa de 18 mm), DOB-35 e FITA-B.
fn catalogo_com(
    b18: BTreeMap<String, String>,
    m18: BTreeMap<String, String>,
    dob: BTreeMap<String, String>,
    fita_: BTreeMap<String, String>,
) -> CatalogoDaEmpresa {
    let mut fita_c = fita("FITA-B");
    fita_c.codigos_externos = fita_;
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", 18, b18),
            chapa("MDF-B06", 6, BTreeMap::new()),
            chapa("MDF-M18", 18, m18),
            fita_c,
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix(), BTreeMap::new()),
            item("CAVILHA", RegraFuracao::cavilha(), BTreeMap::new()),
            item(
                "SUPORTE",
                RegraFuracao::suporte_prateleira(),
                BTreeMap::new(),
            ),
            item("DOB-35", RegraFuracao::dobradica_caneco(), dob),
            item("PUX-128", RegraFuracao::puxador(), BTreeMap::new()),
            item(
                "COR-45",
                RegraFuracao::corredica_telescopica(),
                BTreeMap::new(),
            ),
            item("PIS-80", RegraFuracao::pistao(), BTreeMap::new()),
            item("TRILHO-2", RegraFuracao::trilho(), BTreeMap::new()),
            item("ROLDANA", RegraFuracao::sem_usinagem(), BTreeMap::new()),
            item(
                "LIGACAO",
                RegraFuracao::dobradica_de_ligacao(),
                BTreeMap::new(),
            ),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido_balcao(nome: &str) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::BalcaoDePia,
        nome: Some(nome.into()),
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
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

/// Um projeto com um balcão inserido pelo catálogo `inicial`.
fn com_balcao(inicial: &CatalogoDaEmpresa) -> Sessao {
    let mut sessao = Sessao::com_projeto(Projeto::novo("Cozinha"));
    sessao
        .inserir_movel_de_partida(&pedido_balcao("Balcão"), inicial)
        .expect("insere o balcão");
    sessao
}

/// O item de ferragem de código dado no catálogo de teste (para mudar uma medida dele).
fn item_mut<'c>(catalogo: &'c mut CatalogoDaEmpresa, codigo: &str) -> &'c mut ItemFerragem {
    catalogo
        .itens
        .iter_mut()
        .find(|i| i.codigo == codigo)
        .expect("o item está no catálogo de teste")
}

fn materiais_com_codigo(projeto: &Projeto, codigo: &str) -> usize {
    projeto
        .materiais()
        .iter()
        .filter(|(_, m)| m.codigo == codigo)
        .count()
}

fn itens_com_codigo(projeto: &Projeto, codigo: &str) -> usize {
    projeto
        .itens_ferragem()
        .iter()
        .filter(|(_, i)| i.codigo == codigo)
        .count()
}

fn chapas_do_projeto(projeto: &Projeto) -> Vec<(Id<Chapa>, Chapa)> {
    projeto
        .chapas()
        .iter()
        .map(|(id, c)| (id, c.clone()))
        .collect()
}

fn mapa_do_projeto(projeto: &Projeto, codigo: &str) -> BTreeMap<String, String> {
    projeto
        .materiais()
        .iter()
        .find(|(_, m)| m.codigo == codigo)
        .map(|(_, m)| m.codigos_externos.clone())
        .or_else(|| {
            projeto
                .itens_ferragem()
                .iter()
                .find(|(_, i)| i.codigo == codigo)
                .map(|(_, i)| i.codigos_externos.clone())
        })
        .expect("o item está no projeto")
}

#[test]
fn contar_separa_o_que_muda_o_que_perde_e_o_que_tem_outra_medida() {
    let inicial = catalogo_sem_codigos();
    let sessao = com_balcao(&inicial);
    // O catálogo novo: MDF-B18 e DOB-35 ganham código (a mesma medida); MDF-M18 virou chapa de 15 mm.
    let novo = catalogo_com(
        codigos(&[("Leo (SP)", "L-1")]),
        BTreeMap::new(),
        codigos(&[("Leo (SP)", "D-7")]),
        BTreeMap::new(),
    );
    let mut novo = novo;
    novo.materiais[2] = chapa("MDF-M18", 15, codigos(&[("Leo (SP)", "M-3")]));
    let resumo = sessao.codigos_desatualizados(&novo);
    assert_eq!(resumo.mudam, 2);
    assert_eq!(resumo.perdem_codigo, 0);
    assert_eq!(resumo.com_outra_medida, 1);
    // A chapa de outra medida conta só como chapa: a ferragem não entra nessa conta.
    assert_eq!(resumo.ferragens_com_outra_medida, 0);
    // Nada muda ao contar.
    assert!(mapa_do_projeto(sessao.projeto(), "MDF-B18").is_empty());
    assert!(mapa_do_projeto(sessao.projeto(), "DOB-35").is_empty());
}

#[test]
fn perder_codigo_conta_o_sistema_que_some_ou_fica_em_branco() {
    let com_dois = catalogo_com(
        codigos(&[("Leo", "L-1"), ("Acme", "A-1")]),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    let mut sessao = com_balcao(&com_dois);
    // O catálogo novo tira o Leo do MDF-B18.
    let sem_leo = catalogo_com(
        codigos(&[("Acme", "A-1")]),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    // O item já tem o Acme e o Leo; o catálogo novo só tem o Acme: um sistema some.
    let resumo = sessao.codigos_desatualizados(&sem_leo);
    assert_eq!(resumo.mudam, 1);
    assert_eq!(resumo.perdem_codigo, 1);

    // O catálogo novo deixa o Leo em branco: também perde.
    let em_branco = catalogo_com(
        codigos(&[("Leo", "  "), ("Acme", "A-1")]),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    let resumo = sessao.codigos_desatualizados(&em_branco);
    assert_eq!(resumo.perdem_codigo, 1);

    // Atualizar: o código apagado some do projeto, e a conta de desfazer volta com ele.
    let antes = mapa_do_projeto(sessao.projeto(), "MDF-B18");
    assert!(antes.contains_key("Leo"));
    sessao
        .atualizar_codigos_externos(&sem_leo)
        .expect("atualiza");
    assert!(!mapa_do_projeto(sessao.projeto(), "MDF-B18").contains_key("Leo"));
    sessao.desfazer().expect("desfaz");
    assert!(mapa_do_projeto(sessao.projeto(), "MDF-B18").contains_key("Leo"));
}

/// O item de ferragem do projeto, sem o mapa de códigos: para comparar o resto do item.
fn item_sem_codigos(projeto: &Projeto, codigo: &str) -> ItemFerragem {
    let mut item = projeto
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.codigo == codigo)
        .map(|(_, i)| i.clone())
        .expect("o item está no projeto");
    item.codigos_externos.clear();
    item
}

fn revisao_do_projeto(projeto: &Projeto, codigo: &str) -> u32 {
    projeto
        .materiais()
        .iter()
        .find(|(_, m)| m.codigo == codigo)
        .map(|(_, m)| m.revisao)
        .or_else(|| {
            projeto
                .itens_ferragem()
                .iter()
                .find(|(_, i)| i.codigo == codigo)
                .map(|(_, i)| i.revisao)
        })
        .expect("o item está no projeto")
}

fn conferida() -> Option<modelo::Conferencia> {
    Some(modelo::Conferencia {
        data: "2026-12-05".into(),
        por: "Felipe".into(),
    })
}

#[test]
fn atualizar_leva_so_os_codigos_e_desfaz_e_refaz() {
    // A dobradiça está conferida: o item inteiro, menos o mapa de códigos, tem de ficar igual
    // antes, depois, desfeito e refeito.
    let mut inicial = catalogo_sem_codigos();
    item_mut(&mut inicial, "DOB-35").conferido_em = conferida();
    let mut sessao = com_balcao(&inicial);
    let chapas_antes = chapas_do_projeto(sessao.projeto());
    let dob_antes = item_sem_codigos(sessao.projeto(), "DOB-35");
    assert!(dob_antes.conferido_em.is_some(), "a cópia vem conferida");
    let novo = catalogo_com(
        codigos(&[("Leo (SP)", "L-1")]),
        BTreeMap::new(),
        codigos(&[("Leo (SP)", "D-7")]),
        BTreeMap::new(),
    );
    let revisao_antes = revisao_do_projeto(sessao.projeto(), "MDF-B18");

    let resumo = sessao.atualizar_codigos_externos(&novo).expect("atualiza");
    assert_eq!(resumo.mudam, 2);
    assert_eq!(
        mapa_do_projeto(sessao.projeto(), "MDF-B18")["Leo (SP)"],
        "L-1"
    );
    assert_eq!(
        mapa_do_projeto(sessao.projeto(), "DOB-35")["Leo (SP)"],
        "D-7"
    );
    // Só o código: nem revisão, nem chapas (que ficam idênticas), nem conferência mudam.
    assert_eq!(
        revisao_do_projeto(sessao.projeto(), "MDF-B18"),
        revisao_antes
    );
    assert_eq!(chapas_do_projeto(sessao.projeto()), chapas_antes);
    assert_eq!(item_sem_codigos(sessao.projeto(), "DOB-35"), dob_antes);

    sessao.desfazer().expect("desfaz");
    assert!(mapa_do_projeto(sessao.projeto(), "MDF-B18").is_empty());
    assert!(mapa_do_projeto(sessao.projeto(), "DOB-35").is_empty());
    assert_eq!(item_sem_codigos(sessao.projeto(), "DOB-35"), dob_antes);
    sessao.refazer().expect("refaz");
    assert_eq!(
        mapa_do_projeto(sessao.projeto(), "DOB-35")["Leo (SP)"],
        "D-7"
    );
    assert_eq!(item_sem_codigos(sessao.projeto(), "DOB-35"), dob_antes);
}

#[test]
fn chapa_de_outra_espessura_nao_recebe_e_a_igual_recebe() {
    let mut sessao = com_balcao(&catalogo_sem_codigos());
    let mut novo = catalogo_com(
        codigos(&[("Leo (SP)", "L-1")]),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    // A MDF-M18 virou chapa de 15 mm: a do projeto (18 mm) não recebe o código dela.
    novo.materiais[2] = chapa("MDF-M18", 15, codigos(&[("Leo (SP)", "M-3")]));
    let resumo = sessao.atualizar_codigos_externos(&novo).expect("atualiza");
    assert_eq!(resumo.mudam, 1);
    assert_eq!(resumo.com_outra_medida, 1);
    assert_eq!(
        mapa_do_projeto(sessao.projeto(), "MDF-B18")["Leo (SP)"],
        "L-1"
    );
    assert!(mapa_do_projeto(sessao.projeto(), "MDF-M18").is_empty());
}

#[test]
fn chapa_que_so_difere_no_veio_ou_no_tamanho_nao_recebe() {
    let mut sessao = com_balcao(&catalogo_sem_codigos());
    let mut novo = catalogo_com(
        codigos(&[("Leo (SP)", "L-1")]),
        codigos(&[("Leo (SP)", "M-3")]),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    // A MDF-B18 só tem veio; a MDF-M18 só tem outra largura.
    if let TipoMaterial::Chapa { tem_veio, .. } = &mut novo.materiais[0].tipo {
        *tem_veio = true;
    }
    if let TipoMaterial::Chapa { largura, .. } = &mut novo.materiais[2].tipo {
        *largura = Medida::de_decimos(19000);
    }
    let resumo = sessao.atualizar_codigos_externos(&novo).expect("atualiza");
    assert_eq!(resumo.mudam, 0);
    assert_eq!(resumo.com_outra_medida, 2);
    assert!(mapa_do_projeto(sessao.projeto(), "MDF-B18").is_empty());
    assert!(mapa_do_projeto(sessao.projeto(), "MDF-M18").is_empty());
}

#[test]
fn fita_com_outra_largura_ou_espessura_nao_recebe() {
    for (nova, quer) in [
        (
            TipoMaterial::Fita {
                largura: Medida::de_decimos(160),
                espessura: Medida::de_um(450),
                combina_com: None,
            },
            "largura",
        ),
        (
            TipoMaterial::Fita {
                largura: Medida::de_decimos(220),
                espessura: Medida::de_um(600),
                combina_com: None,
            },
            "espessura",
        ),
    ] {
        let mut sessao = com_balcao(&catalogo_sem_codigos());
        let mut novo = catalogo_com(
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            codigos(&[("Leo (SP)", "F-1")]),
        );
        novo.materiais[3].tipo = nova;
        let resumo = sessao.atualizar_codigos_externos(&novo).expect("atualiza");
        assert_eq!(resumo.mudam, 0, "fita com outra {quer}");
        assert_eq!(resumo.com_outra_medida, 1, "fita com outra {quer}");
        assert!(
            mapa_do_projeto(sessao.projeto(), "FITA-B").is_empty(),
            "fita com outra {quer}"
        );
    }
}

/// Atualiza com a dobradiça do catálogo mudada por `mudar`. Devolve (mudam, com outra medida, o mapa
/// de códigos da dobradiça no projeto).
fn dob_mudada_no_catalogo(
    mudar: impl FnOnce(&mut ItemFerragem),
) -> (usize, usize, BTreeMap<String, String>) {
    let mut sessao = com_balcao(&catalogo_sem_codigos());
    let mut novo = catalogo_com(
        BTreeMap::new(),
        BTreeMap::new(),
        codigos(&[("Leo (SP)", "D-7")]),
        BTreeMap::new(),
    );
    mudar(item_mut(&mut novo, "DOB-35"));
    let resumo = sessao.atualizar_codigos_externos(&novo).expect("atualiza");
    (
        resumo.mudam,
        resumo.com_outra_medida,
        mapa_do_projeto(sessao.projeto(), "DOB-35"),
    )
}

#[test]
fn ferragem_com_outra_regra_unidade_ou_pecas_nao_recebe() {
    // Controle: a mesma ferragem recebe.
    let (mudam, outra, mapa) = dob_mudada_no_catalogo(|_| {});
    assert_eq!((mudam, outra), (1, 0));
    assert_eq!(mapa["Leo (SP)"], "D-7");

    let (mudam, outra, mapa) = dob_mudada_no_catalogo(|i| i.regra = RegraFuracao::pistao());
    assert_eq!((mudam, outra), (0, 1), "outra regra");
    assert!(mapa.is_empty(), "outra regra");

    let (mudam, outra, mapa) = dob_mudada_no_catalogo(|i| i.unidade = "par".into());
    assert_eq!((mudam, outra), (0, 1), "outra unidade");
    assert!(mapa.is_empty(), "outra unidade");

    let (mudam, outra, mapa) = dob_mudada_no_catalogo(|i| i.pecas_por_unidade = 2);
    assert_eq!((mudam, outra), (0, 1), "outras peças por unidade");
    assert!(mapa.is_empty(), "outras peças por unidade");
}

#[test]
fn revisao_diferente_com_medida_igual_recebe_e_a_revisao_do_projeto_fica() {
    let mut sessao = com_balcao(&catalogo_sem_codigos());
    let mut novo = catalogo_com(
        codigos(&[("Leo (SP)", "L-1")]),
        BTreeMap::new(),
        codigos(&[("Leo (SP)", "D-7")]),
        BTreeMap::new(),
    );
    novo.materiais[0].revisao = 5;
    item_mut(&mut novo, "DOB-35").revisao = 4;
    let resumo = sessao.atualizar_codigos_externos(&novo).expect("atualiza");
    assert_eq!(resumo.mudam, 2);
    assert_eq!(resumo.com_outra_medida, 0);
    assert_eq!(
        mapa_do_projeto(sessao.projeto(), "MDF-B18")["Leo (SP)"],
        "L-1"
    );
    assert_eq!(
        mapa_do_projeto(sessao.projeto(), "DOB-35")["Leo (SP)"],
        "D-7"
    );
    assert_eq!(revisao_do_projeto(sessao.projeto(), "MDF-B18"), 1);
    assert_eq!(revisao_do_projeto(sessao.projeto(), "DOB-35"), 1);
}

#[test]
fn codigo_corrigido_no_catalogo_e_copia_reaproveitada_continua_contada() {
    // O catálogo tinha o código da dobradiça errado ("D-70"); a pessoa corrige para "D-7" e insere
    // outro balcão. A ferragem é reaproveitada: a cópia ainda tem o código errado, e a conta diz isso.
    let errado = catalogo_com(
        BTreeMap::new(),
        BTreeMap::new(),
        codigos(&[("Leo (SP)", "D-70")]),
        BTreeMap::new(),
    );
    let mut sessao = com_balcao(&errado);
    let corrigido = catalogo_com(
        BTreeMap::new(),
        BTreeMap::new(),
        codigos(&[("Leo (SP)", "D-7")]),
        BTreeMap::new(),
    );
    sessao
        .inserir_movel_de_partida(&pedido_balcao("Balcão 2"), &corrigido)
        .expect("insere outro balcão");
    assert_eq!(itens_com_codigo(sessao.projeto(), "DOB-35"), 1);
    assert_eq!(
        mapa_do_projeto(sessao.projeto(), "DOB-35")["Leo (SP)"],
        "D-70"
    );
    let resumo = sessao.codigos_desatualizados(&corrigido);
    assert_eq!(resumo.mudam, 1, "a cópia reaproveitada continua acusada");
}

#[test]
fn zero_mudancas_nao_faz_passo() {
    let inicial = catalogo_sem_codigos();
    let mut sessao = com_balcao(&inicial);
    let resumo = sessao
        .atualizar_codigos_externos(&inicial)
        .expect("atualiza sem nada");
    assert_eq!(resumo.mudam, 0);
    // O único passo de desfazer é o da inserção do balcão: desfazer o tira, e não há outro a desfazer.
    let depois_de_desfazer = sessao.desfazer();
    assert!(depois_de_desfazer.is_some(), "a inserção é um passo");
    assert!(sessao.desfazer().is_none(), "não houve passo de códigos");
}

#[test]
fn item_fora_do_catalogo_nao_muda() {
    let com_acme = catalogo_com(
        codigos(&[("Acme", "A-1")]),
        codigos(&[("Acme", "M-9")]),
        codigos(&[("Acme", "D-9")]),
        BTreeMap::new(),
    );
    let mut sessao = com_balcao(&com_acme);
    // O catálogo novo não tem o MDF-M18 (saiu) e tem o MDF-B18 com outro código.
    let mut sem_m18 = catalogo_com(
        codigos(&[("Acme", "A-2")]),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    sem_m18.materiais.retain(|m| m.codigo != "MDF-M18");
    sessao
        .atualizar_codigos_externos(&sem_m18)
        .expect("atualiza");
    assert_eq!(mapa_do_projeto(sessao.projeto(), "MDF-M18")["Acme"], "M-9");
    assert_eq!(mapa_do_projeto(sessao.projeto(), "MDF-B18")["Acme"], "A-2");
}

#[test]
fn inserir_movel_depois_de_mudar_so_o_codigo_nao_duplica() {
    // O catálogo ganha o código, e o projeto ainda não foi atualizado: a cópia do projeto (sem código)
    // é a mesma que a do catálogo novo, então o móvel novo reaproveita material e ferragem.
    let inicial = catalogo_sem_codigos();
    let mut sessao = com_balcao(&inicial);
    let novo = catalogo_com(
        codigos(&[("Leo (SP)", "L-1")]),
        BTreeMap::new(),
        codigos(&[("Leo (SP)", "D-7")]),
        BTreeMap::new(),
    );
    sessao
        .inserir_movel_de_partida(&pedido_balcao("Balcão 2"), &novo)
        .expect("insere outro balcão");
    assert_eq!(materiais_com_codigo(sessao.projeto(), "MDF-B18"), 1);
    assert_eq!(itens_com_codigo(sessao.projeto(), "DOB-35"), 1);
    let id_antes = sessao
        .projeto()
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.codigo == "DOB-35")
        .map(|(id, _)| id)
        .unwrap();
    let id_depois = sessao
        .trazer_item_do_catalogo(&novo, "DOB-35")
        .expect("traz");
    assert_eq!(id_depois, id_antes);
    assert_eq!(itens_com_codigo(sessao.projeto(), "DOB-35"), 1);
}

#[test]
fn codigo_e_conferencia_diferentes_ao_mesmo_tempo_nao_duplicam() {
    // No catálogo a dobradiça ganhou o código e a marca de conferida; a cópia do projeto não tem
    // nenhum dos dois. Continua sendo a mesma ferragem, e reaproveitar não muda a cópia.
    let mut sessao = com_balcao(&catalogo_sem_codigos());
    let mut novo = catalogo_com(
        BTreeMap::new(),
        BTreeMap::new(),
        codigos(&[("Leo (SP)", "D-7")]),
        BTreeMap::new(),
    );
    item_mut(&mut novo, "DOB-35").conferido_em = conferida();
    sessao
        .inserir_movel_de_partida(&pedido_balcao("Balcão 2"), &novo)
        .expect("insere outro balcão");
    sessao
        .trazer_item_do_catalogo(&novo, "DOB-35")
        .expect("traz");
    assert_eq!(itens_com_codigo(sessao.projeto(), "DOB-35"), 1);
    assert!(mapa_do_projeto(sessao.projeto(), "DOB-35").is_empty());
    let copia = item_sem_codigos(sessao.projeto(), "DOB-35");
    assert!(copia.conferido_em.is_none(), "a marca não vem de carona");
}

#[test]
fn somente_leitura_recusa_sem_mudar_nada() {
    let inicial = catalogo_sem_codigos();
    let mut sessao = com_balcao(&inicial);
    sessao.definir_somente_leitura(true);
    let novo = catalogo_com(
        codigos(&[("Leo (SP)", "L-1")]),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    assert!(sessao.atualizar_codigos_externos(&novo).is_err());
    assert!(mapa_do_projeto(sessao.projeto(), "MDF-B18").is_empty());
}
