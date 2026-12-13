//! Avisos do desenho 3D das ferragens na tela: filtragem por móvel e resumo não bloqueante
//! para a barra de status/mensagens.

use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Id, ItemFerragem, Material, Medida, Movel, OrigemUsinagem, Projeto, RegraFuracao, TipoMaterial,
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
        cor: Some([240, 240, 240]),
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

fn remover_furos_de_ferragens(projeto: &mut Projeto, movel: Id<Movel>) {
    let chapas: Vec<_> = projeto.chapas_do_movel(movel).map(|(id, _)| id).collect();
    projeto
        .transacao("remover furos de ferragens", |tx| {
            for chapa_id in chapas {
                tx.alterar(chapa_id, |c| {
                    c.usinagens
                        .retain(|u| !matches!(u.origem(), OrigemUsinagem::Ferragem(_)));
                })?;
            }
            Ok(())
        })
        .expect("transação de teste");
}

#[test]
fn movel_sadio_nao_gera_avisos_de_ferragens_3d_na_tela() {
    let cat = catalogo();
    let mut sessao = Sessao::com_projeto(Projeto::novo("Cozinha sadia"));
    let movel = sessao
        .inserir_movel_de_partida(&pedido_balcao("Balcão sadio"), &cat)
        .expect("insere balcão");

    let _ = sessao.cena_da_obra();

    assert!(
        sessao.avisos_das_ferragens_3d().is_empty(),
        "móvel sadio não deve gerar avisos: {:?}",
        sessao.avisos_das_ferragens_3d()
    );
    let tela = sessao.avisos_ferragens_3d_para_tela(Some(movel));
    assert_eq!(tela.total_na_cena, 0);
    assert!(tela.resumo_status.is_empty());
    assert!(tela.cabecalho_movel.is_empty());
    assert!(tela.avisos_do_movel.is_empty());
}

#[test]
fn movel_com_medida_absurda_mostra_aviso_de_caixa_metalica_e_movel_sadio_fica_vazio() {
    let cat = catalogo();
    let mut sessao_inicial = Sessao::com_projeto(Projeto::novo("Teste caixa metálica"));
    let movel_com_aviso = sessao_inicial
        .inserir_movel_de_partida(&pedido_balcao("Balcão puxador gigante"), &cat)
        .expect("insere primeiro balcão");

    // Altera a forma do puxador para medida absurda (1e6 mm), que cai na caixa metálica de reserva.
    let puxador_id = sessao_inicial
        .projeto()
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.codigo == "PUX-128")
        .map(|(id, _)| id)
        .expect("puxador no projeto");
    let mut valor = serde_json::to_value(sessao_inicial.projeto()).expect("serializa");
    valor["itens_ferragem"][puxador_id.to_string()]["forma"] =
        serde_json::json!({ "comprimento": 1e6 });
    let projeto: Projeto = serde_json::from_value(valor).expect("desserializa");

    // Cria um segundo móvel sadio (sem puxador) no mesmo projeto para validar a filtragem por móvel.
    let mut sessao = Sessao::com_projeto(projeto);
    let mut pedido_sadio = pedido_balcao("Balcão sem puxador");
    pedido_sadio.puxador = None;
    let movel_sadio = sessao
        .inserir_movel_de_partida(&pedido_sadio, &cat)
        .expect("insere balcão sadio");

    let _ = sessao.cena_da_obra();

    assert!(
        sessao
            .avisos_das_ferragens_3d()
            .iter()
            .any(|a| a.contains("caixa metálica de reserva")),
        "esperado aviso de caixa metálica: {:?}",
        sessao.avisos_das_ferragens_3d()
    );

    // Móvel com aviso: aparece no painel do móvel e no resumo da barra de status.
    let tela_com_aviso = sessao.avisos_ferragens_3d_para_tela(Some(movel_com_aviso));
    assert!(tela_com_aviso.total_na_cena >= 1);
    assert!(
        tela_com_aviso
            .avisos_do_movel
            .iter()
            .any(|a| a.contains("caixa metálica de reserva")),
        "avisos do móvel com problema: {:?}",
        tela_com_aviso.avisos_do_movel
    );
    assert!(
        tela_com_aviso.cabecalho_movel.contains("ferragens 3D")
            && tela_com_aviso
                .cabecalho_movel
                .contains("não afeta a fabricação"),
        "cabeçalho inesperado: {:?}",
        tela_com_aviso.cabecalho_movel
    );
    assert!(
        tela_com_aviso.resumo_status.contains("ferragens 3D"),
        "resumo inesperado: {:?}",
        tela_com_aviso.resumo_status
    );

    // Móvel sadio: lista de avisos do painel fica vazia, mas o resumo da cena segue visível.
    let tela_sadio = sessao.avisos_ferragens_3d_para_tela(Some(movel_sadio));
    assert!(
        tela_sadio.avisos_do_movel.is_empty(),
        "móvel sadio não deve receber avisos do outro móvel: {:?}",
        tela_sadio.avisos_do_movel
    );
    assert!(tela_sadio.cabecalho_movel.is_empty());
    assert_eq!(tela_sadio.resumo_status, tela_com_aviso.resumo_status);

    // Sem seleção: nenhum aviso de painel, mas resumo da cena continua na barra de status.
    let tela_sem_selecao = sessao.avisos_ferragens_3d_para_tela(None);
    assert!(tela_sem_selecao.avisos_do_movel.is_empty());
    assert!(tela_sem_selecao.cabecalho_movel.is_empty());
    assert_eq!(tela_sem_selecao.resumo_status, tela_com_aviso.resumo_status);
}

#[test]
fn ferragens_sem_furos_em_dois_moveis_mostram_contagem_de_moveis_no_resumo() {
    let cat = catalogo();
    let mut sessao_inicial = Sessao::com_projeto(Projeto::novo("Dois móveis sem furos"));
    let m1 = sessao_inicial
        .inserir_movel_de_partida(&pedido_balcao("Balcão A"), &cat)
        .expect("m1");
    let m2 = sessao_inicial
        .inserir_movel_de_partida(&pedido_balcao("Balcão B"), &cat)
        .expect("m2");

    let mut projeto = sessao_inicial.projeto().clone();
    remover_furos_de_ferragens(&mut projeto, m1);
    remover_furos_de_ferragens(&mut projeto, m2);

    let mut sessao = Sessao::com_projeto(projeto);
    let _ = sessao.cena_da_obra();

    let tela_m1 = sessao.avisos_ferragens_3d_para_tela(Some(m1));
    let tela_m2 = sessao.avisos_ferragens_3d_para_tela(Some(m2));
    assert!(!tela_m1.avisos_do_movel.is_empty());
    assert!(!tela_m2.avisos_do_movel.is_empty());
    assert!(
        tela_m1
            .avisos_do_movel
            .iter()
            .all(|a| a.contains("Balcão A")),
        "avisos de m1 não devem misturar m2: {:?}",
        tela_m1.avisos_do_movel
    );
    assert!(
        tela_m2
            .avisos_do_movel
            .iter()
            .all(|a| a.contains("Balcão B")),
        "avisos de m2 não devem misturar m1: {:?}",
        tela_m2.avisos_do_movel
    );
    assert!(
        tela_m1.resumo_status.contains("(2 móveis)"),
        "resumo deve indicar 2 móveis afetados: {:?}",
        tela_m1.resumo_status
    );
}
