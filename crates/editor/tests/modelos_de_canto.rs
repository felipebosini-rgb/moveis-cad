//! Os quatro modelos de canto da onda 2 (porta em L, ferragem de canto e dobradiça de ligação):
//! o Balcão de canto com porta em L, o Aéreo de canto com porta em L, o Balcão de canto com
//! carrossel e o Balcão cego com canto mágico. Cada um sai sem pendência e sem achado de erro,
//! com as folhas, ligações e ferragens que o briefing pede; o pedido sem a ferragem certa é
//! recusado antes de tocar no projeto; e as medidas digitadas valem.

use catalogo::CatalogoDaEmpresa;
use editor::{
    AlteracaoDeFrente, EdicaoDoMovel, ErroEdicao, PedidoDeInsercao, PontoDePartida, Sessao,
};
use modelo::{
    Chapa, Chave, Conteudo, FerragemAplicada, Id, Item, ItemFerragem, LadoPorta, Material, Medida,
    Movel, OrigemUsinagem, Papel, Receita, RegraFuracao, TipoDeCanto, TipoFrente, TipoMaterial,
    Usinagem,
};

/// Os quatro pontos novos, na ordem de `PontoDePartida::TODOS`.
const NOVOS: [PontoDePartida; 4] = [
    PontoDePartida::BalcaoDeCantoPortaEmL,
    PontoDePartida::AereoDeCantoPortaEmL,
    PontoDePartida::BalcaoDeCantoComCarrossel,
    PontoDePartida::BalcaoCegoComCantoMagico,
];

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
            item("PIS-80", RegraFuracao::pistao()),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
            item("LIG-45", RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", RegraFuracao::carrossel()),
            item("CANTO-MAGICO", RegraFuracao::canto_magico()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// O pedido de fábrica do ponto, com as larguras dadas (`[None; 3]` = as de fábrica). A ferragem
/// de canto é a do tipo do ponto (o carrossel ou o canto mágico), e a ligação vai sempre.
fn pedido_com(partida: PontoDePartida, larguras: [Option<Medida>; 3]) -> PedidoDeInsercao {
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
        roldanas: Some("ROLDANA".into()),
        ligacao: Some("LIG-45".into()),
        ferragem_de_canto: codigo_da_ferragem_de_canto(partida),
        larguras,
    }
}

/// O código da ferragem de canto que o ponto pede no catálogo de teste.
fn codigo_da_ferragem_de_canto(partida: PontoDePartida) -> Option<String> {
    use modelo::TipoFerragemDeCanto::*;
    match partida.ferragem_de_canto()? {
        Carrossel => Some("CARROSSEL".into()),
        CantoMagico => Some("CANTO-MAGICO".into()),
        MeiaLua => None,
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    pedido_com(partida, [None; 3])
}

/// Insere o ponto com as larguras dadas e devolve a sessão e o móvel.
fn inserido_com(partida: PontoDePartida, larguras: [Option<Medida>; 3]) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let (m, r) = s
        .inserir_movel_com_medidas(&pedido_com(partida, larguras), &catalogo(), [None; 2])
        .unwrap();
    assert!(
        r.pendencias().is_empty(),
        "{}: {:?}",
        partida.nome(),
        r.pendencias()
    );
    (s, m)
}

/// Insere o ponto de fábrica e devolve a sessão e o móvel.
fn inserido(partida: PontoDePartida) -> (Sessao, Id<Movel>) {
    inserido_com(partida, [None; 3])
}

/// Os achados da verificação de fabricação que citam o móvel.
fn achados_de(s: &Sessao, m: Id<Movel>) -> Vec<chapas::Achado> {
    chapas::verificar(s.projeto())
        .into_iter()
        .filter(|a| a.movel == Some(m))
        .collect()
}

fn receita_de(s: &Sessao, m: Id<Movel>) -> Receita {
    s.projeto().obter(m).unwrap().receita.clone().unwrap()
}

/// As chapas do móvel no trecho e com o papel dados.
fn chapas_do_trecho(s: &Sessao, m: Id<Movel>, trecho: u8, papel: Papel) -> Vec<(Id<Chapa>, Chave)> {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == papel && c.chave().is_some_and(|k| k.trecho == trecho))
        .map(|(id, c)| (id, c.chave().unwrap().clone()))
        .collect()
}

/// As ferragens do móvel com a regra dada (pela regra do item aplicado).
fn ferragens_com(s: &Sessao, m: Id<Movel>, serve: fn(&RegraFuracao) -> bool) -> usize {
    s.projeto()
        .ferragens_do_movel(m)
        .filter(|(_, f)| {
            s.projeto()
                .itens_ferragem()
                .iter()
                .any(|(id, i)| id == f.item && serve(&i.regra))
        })
        .count()
}

/// Os furos que as ferragens com a regra dada põem nas chapas do móvel (a origem do furo é a
/// própria ferragem aplicada).
fn furos_das_ferragens(s: &Sessao, m: Id<Movel>, serve: fn(&RegraFuracao) -> bool) -> usize {
    let ids: Vec<Id<FerragemAplicada>> = s
        .projeto()
        .ferragens_do_movel(m)
        .filter(|(_, f)| {
            s.projeto()
                .itens_ferragem()
                .iter()
                .any(|(id, i)| id == f.item && serve(&i.regra))
        })
        .map(|(id, _)| id)
        .collect();
    s.projeto()
        .chapas_do_movel(m)
        .map(|(_, c)| {
            c.usinagens
                .iter()
                .filter(|u| {
                    matches!(u, Usinagem::Furo { origem: OrigemUsinagem::Ferragem(f), .. } if ids.contains(f))
                })
                .count()
        })
        .sum()
}

/// Os furos das ferragens com a regra dada que caem nas chapas do móvel escolhidas por `onde`.
fn furos_das_ferragens_nas_chapas(
    s: &Sessao,
    m: Id<Movel>,
    serve: fn(&RegraFuracao) -> bool,
    onde: impl Fn(&Chapa) -> bool,
) -> usize {
    let ids: Vec<Id<FerragemAplicada>> = s
        .projeto()
        .ferragens_do_movel(m)
        .filter(|(_, f)| {
            s.projeto()
                .itens_ferragem()
                .iter()
                .any(|(id, i)| id == f.item && serve(&i.regra))
        })
        .map(|(id, _)| id)
        .collect();
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| onde(c))
        .map(|(_, c)| {
            c.usinagens
                .iter()
                .filter(|u| {
                    matches!(u, Usinagem::Furo { origem: OrigemUsinagem::Ferragem(f), .. } if ids.contains(f))
                })
                .count()
        })
        .sum()
}

/// Insere o pedido com as medidas dadas, que tem de ser recusado: devolve a mensagem do erro de
/// canto e confere que o projeto não mudou (móveis, itens e materiais).
fn recusado(
    partida: PontoDePartida,
    larguras: [Option<Medida>; 3],
    medidas: [Option<Medida>; 2],
) -> String {
    let c = catalogo();
    let mut s = Sessao::nova();
    let antes = (
        s.projeto().moveis().len(),
        s.projeto().itens_ferragem().len(),
        s.projeto().materiais().len(),
    );
    let e = match s.inserir_movel_com_medidas(&pedido_com(partida, larguras), &c, medidas) {
        Err(e) => e,
        Ok(_) => panic!("{}: o pedido devia ser recusado", partida.nome()),
    };
    let depois = (
        s.projeto().moveis().len(),
        s.projeto().itens_ferragem().len(),
        s.projeto().materiais().len(),
    );
    assert_eq!(
        antes,
        depois,
        "{}: o projeto não pode mudar",
        partida.nome()
    );
    match e {
        ErroEdicao::Canto(mensagem) => mensagem,
        outro => panic!("{}: erro de canto esperado, veio {outro:?}", partida.nome()),
    }
}

/// A inserção com o pedido de fábrica não deixa pendência nem achado de erro. Os avisos saem
/// listados no teste (ver abaixo).
#[test]
fn os_quatro_pontos_saem_sem_pendencia_e_sem_erro_de_verificacao() {
    for partida in NOVOS {
        let mut s = Sessao::nova();
        let (m, r) = s
            .inserir_movel_com_medidas(&pedido(partida), &catalogo(), [None; 2])
            .unwrap();
        assert!(
            r.pendencias().is_empty(),
            "{}: {:?}",
            partida.nome(),
            r.pendencias()
        );
        let achados = achados_de(&s, m);
        let erros: Vec<_> = achados
            .iter()
            .filter(|a| a.nivel == chapas::verificacao::Nivel::Erro)
            .collect();
        assert!(erros.is_empty(), "{}: {erros:?}", partida.nome());
        // Nenhum aviso nem informação: os quatro saem limpos da verificação (sem sobreposição,
        // atravessamento nem furo, e sem a porta larga que alguns pontos retos dão).
        assert!(achados.is_empty(), "{}: {achados:?}", partida.nome());
        assert_eq!(receita_de(&s, m).trechos.len(), 2, "{}", partida.nome());
    }
}

/// A porta em L: o A tem as duas folhas (índices 0 e 1), a folha 0 com as dobradiças de caneco na
/// lateral e a folha 1 presa por ligações (2 para o balcão de 720 de altura).
#[test]
fn balcao_de_canto_com_porta_em_l_tem_duas_folhas_e_ligacoes() {
    let (s, m) = inserido(PontoDePartida::BalcaoDeCantoPortaEmL);
    let folhas = chapas_do_trecho(&s, m, 0, Papel::Porta);
    let mut indices: Vec<u16> = folhas.iter().map(|(_, k)| k.indice).collect();
    indices.sort_unstable();
    assert_eq!(indices, vec![0, 1], "as duas folhas do A");
    assert_eq!(
        ferragens_com(&s, m, |r| matches!(r, RegraFuracao::DobradicaDeLigacao(_))),
        2,
        "duas dobradiças de ligação"
    );
    assert_eq!(
        ferragens_com(&s, m, |r| matches!(r, RegraFuracao::DobradicaCaneco(_))),
        2,
        "as duas dobradiças da folha 0 (a folha 1 não tem dobradiça própria)"
    );
    // Nenhuma chapa do B além das laterais, tampo, base e fundo: o B é vazio e sem frente.
    assert_eq!(
        chapas_do_trecho(&s, m, 1, Papel::Porta).len(),
        0,
        "B sem porta"
    );
    let r = receita_de(&s, m);
    assert_eq!(r.cantos.len(), 1);
    assert_eq!(r.cantos[0].tipo, TipoDeCanto::Aberto);
    assert_eq!(r.cantos[0].regua, Medida::ZERO, "régua 0 no canto aberto");
    assert!(
        matches!(r.trechos[0].frentes[0].tipo, TipoFrente::PortaDeCanto),
        "a frente do A é a porta de canto"
    );
    assert!(r.trechos[1].frentes.is_empty(), "o B não tem frente");
}

/// A folha 0 do balcão de canto vai da borda esquerda até X_c − 18 − folga, com X_c = 900 − 560 =
/// 340 (a profundidade de S, 560, é tirada da largura de P, 900); a folha 1 fica entre X_c e a
/// borda, em X de 322 a 340 (a espessura da porta, 18, antes de X_c), e em Y da largura de B (340)
/// menos a borda externa de cada lado: de −(340 − borda) a −borda.
#[test]
fn balcao_de_canto_porta_em_l_tem_folha_0_ate_o_canto() {
    let (s, m) = inserido(PontoDePartida::BalcaoDeCantoPortaEmL);
    let r = receita_de(&s, m);
    let folga = r.padrao.folgas.entre_portas.mm();
    let folhas = chapas_do_trecho(&s, m, 0, Papel::Porta);
    let folha0 = folhas.iter().find(|(_, k)| k.indice == 0).unwrap().0;
    let c = s.projeto().obter(folha0).unwrap();
    let caixa = chapas::geometria::caixa_envolvente(c).unwrap();
    let x_max = caixa.max[0].mm();
    assert!(
        (x_max - (340.0 - 18.0 - folga)).abs() < 0.2,
        "folha 0 até X = {x_max}; devia ser {}",
        340.0 - 18.0 - folga
    );
    assert!(
        (caixa.min[1].mm() - -18.0).abs() < 0.2,
        "folha 0 em Y −18..0"
    );
    // A folha 1 (a de S, presa pelas ligações): X de 322 a 340 e Y da largura de B (340) menos a
    // borda externa de cada lado.
    let borda = r.padrao.folgas.borda_externa.mm();
    let folha1 = folhas.iter().find(|(_, k)| k.indice == 1).unwrap().0;
    let c1 = s.projeto().obter(folha1).unwrap();
    let caixa1 = chapas::geometria::caixa_envolvente(c1).unwrap();
    assert!(
        (caixa1.min[0].mm() - 322.0).abs() < 0.2 && (caixa1.max[0].mm() - 340.0).abs() < 0.2,
        "folha 1 de X 322 a 340; saiu de {} a {}",
        caixa1.min[0].mm(),
        caixa1.max[0].mm()
    );
    assert!(
        (caixa1.min[1].mm() - (-(340.0 - borda))).abs() < 0.2
            && (caixa1.max[1].mm() - (-borda)).abs() < 0.2,
        "folha 1 de Y −(340 − {borda}) a −{borda}; saiu de {} a {}",
        caixa1.min[1].mm(),
        caixa1.max[1].mm()
    );
}

/// O aéreo de canto fica suspenso com a base a 1500 mm do piso, como o aéreo em L. Tem as duas
/// folhas da porta em L (0 e 1) e as duas ligações, com o caneco na folha 1 e os furos de base na
/// folha 0.
#[test]
fn aereo_de_canto_com_porta_em_l_fica_com_a_base_a_1500() {
    let (s, m) = inserido(PontoDePartida::AereoDeCantoPortaEmL);
    let z = s.projeto().obter(m).unwrap().posicao.translacao[2];
    assert!((z - 1500.0).abs() < 1e-6, "base a {z} mm do piso");
    assert!(PontoDePartida::AereoDeCantoPortaEmL.suspenso());
    assert_eq!(
        PontoDePartida::AereoDeCantoPortaEmL.altura_de_instalacao(700.0),
        1500.0
    );
    let folhas = chapas_do_trecho(&s, m, 0, Papel::Porta);
    let mut indices: Vec<u16> = folhas.iter().map(|(_, k)| k.indice).collect();
    indices.sort_unstable();
    assert_eq!(indices, vec![0, 1], "as duas folhas do A");
    assert_eq!(
        ferragens_com(&s, m, |r| matches!(r, RegraFuracao::DobradicaDeLigacao(_))),
        2,
        "duas ligações"
    );
    let caneco_na_folha_1 = furos_das_ferragens_nas_chapas(
        &s,
        m,
        |r| matches!(r, RegraFuracao::DobradicaDeLigacao(_)),
        |c| c.papel == Papel::Porta && c.chave().is_some_and(|k| k.indice == 1),
    );
    let base_na_folha_0 = furos_das_ferragens_nas_chapas(
        &s,
        m,
        |r| matches!(r, RegraFuracao::DobradicaDeLigacao(_)),
        |c| c.papel == Papel::Porta && c.chave().is_some_and(|k| k.indice == 0),
    );
    assert_eq!(caneco_na_folha_1, 2, "um caneco por ligação na folha 1");
    assert_eq!(
        base_na_folha_0, 4,
        "dois furos de base por ligação na folha 0"
    );
    // A em 2 prateleiras, sob a porta de canto.
    let r = receita_de(&s, m);
    let Conteudo::Livre(itens) = &r.trechos[0].interior.conteudo else {
        panic!("o A do aéreo de canto é um vão livre");
    };
    let prateleiras = itens.iter().find_map(|i| match i {
        Item::PrateleirasRegulaveis { quantidade, .. } => Some(*quantidade),
        _ => None,
    });
    assert_eq!(prateleiras, Some(2));
}

/// O carrossel: o A tem a ferragem de canto no lugar da prateleira, sem prateleira em A, e 3 furos
/// na base e 3 no tampo (6 furos de ferragem no total, separados pela chapa que recebe cada um).
#[test]
fn balcao_de_canto_com_carrossel_tem_a_ferragem_no_lugar_da_prateleira() {
    let (s, m) = inserido(PontoDePartida::BalcaoDeCantoComCarrossel);
    assert_eq!(
        ferragens_com(&s, m, |r| matches!(r, RegraFuracao::FerragemDeCanto(_))),
        1,
        "uma ferragem de canto"
    );
    let r = receita_de(&s, m);
    let Conteudo::Livre(itens) = &r.trechos[0].interior.conteudo else {
        panic!("o A é um vão livre");
    };
    assert_eq!(
        itens
            .iter()
            .filter(|i| matches!(i, Item::FerragemDeCanto { .. }))
            .count(),
        1
    );
    assert!(
        !itens
            .iter()
            .any(|i| matches!(i, Item::PrateleirasRegulaveis { .. })),
        "sem prateleira em A"
    );
    let carrossel = |r: &RegraFuracao| matches!(r, RegraFuracao::FerragemDeCanto(_));
    assert_eq!(
        furos_das_ferragens_nas_chapas(&s, m, carrossel, |c| c.papel == Papel::Base),
        3,
        "3 furos na base"
    );
    assert_eq!(
        furos_das_ferragens_nas_chapas(&s, m, carrossel, |c| c.papel == Papel::Tampo),
        3,
        "3 furos no tampo"
    );
    assert_eq!(
        furos_das_ferragens(&s, m, carrossel),
        6,
        "6 furos de ferragem no total"
    );
}

/// O canto mágico: o balcão cego com a ferragem de canto no A (4 furos na lateral, da face
/// interna), coberto só pela folha 0 da porta de canto, sem ligação e com o canto `Cego`.
#[test]
fn balcao_cego_com_canto_magico_tem_so_a_folha_0_e_quatro_furos() {
    let (s, m) = inserido(PontoDePartida::BalcaoCegoComCantoMagico);
    let r = receita_de(&s, m);
    assert_eq!(r.cantos[0].tipo, TipoDeCanto::Cego);
    assert_eq!(
        ferragens_com(&s, m, |r| matches!(r, RegraFuracao::FerragemDeCanto(_))),
        1
    );
    assert_eq!(
        ferragens_com(&s, m, |r| matches!(r, RegraFuracao::DobradicaDeLigacao(_))),
        0,
        "no cego não há ligação"
    );
    let folhas = chapas_do_trecho(&s, m, 0, Papel::Porta);
    assert_eq!(folhas.len(), 1, "só a folha 0 de A");
    assert_eq!(folhas[0].1.indice, 0);
    assert_eq!(
        furos_das_ferragens(&s, m, |r| matches!(r, RegraFuracao::FerragemDeCanto(_))),
        4,
        "4 furos do canto mágico"
    );
}

/// O pedido sem a dobradiça de ligação, sem a ferragem de canto, ou com ferragem de outro tipo é
/// recusado com erro de catálogo, e o projeto não muda.
#[test]
fn pedido_sem_a_ferragem_certa_e_recusado_e_o_projeto_nao_muda() {
    let c = catalogo();
    let mut s = Sessao::nova();
    s.inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoDeCantoPortaEmL), &c)
        .unwrap();
    let moveis = s.projeto().moveis().len();
    let itens = s.projeto().itens_ferragem().len();

    let mut sem_ligacao = pedido(PontoDePartida::AereoDeCantoPortaEmL);
    sem_ligacao.ligacao = None;
    let e = s.inserir_movel_de_partida(&sem_ligacao, &c).unwrap_err();
    assert!(
        matches!(&e, editor::ErroEdicao::Catalogo(m) if m.contains("dobradiça de ligação")),
        "{e:?}"
    );

    let mut sem_carrossel = pedido(PontoDePartida::BalcaoDeCantoComCarrossel);
    sem_carrossel.ferragem_de_canto = None;
    let e = s.inserir_movel_de_partida(&sem_carrossel, &c).unwrap_err();
    assert!(
        matches!(&e, editor::ErroEdicao::Catalogo(m) if m.contains("escolha o carrossel")),
        "{e:?}"
    );

    let mut outro_tipo = pedido(PontoDePartida::BalcaoDeCantoComCarrossel);
    outro_tipo.ferragem_de_canto = Some("CANTO-MAGICO".into());
    let e = s.inserir_movel_de_partida(&outro_tipo, &c).unwrap_err();
    assert!(
        matches!(&e, editor::ErroEdicao::Catalogo(m) if m.contains("outro tipo de ferragem de canto")),
        "{e:?}"
    );

    assert_eq!(s.projeto().moveis().len(), moveis, "nenhum móvel a mais");
    assert_eq!(
        s.projeto().itens_ferragem().len(),
        itens,
        "nenhum item a mais"
    );
}

/// Medidas digitadas: o balcão de canto com porta em L com A = 1000 e B = 400 sai sem pendência.
#[test]
fn medidas_digitadas_do_balcao_de_canto_com_porta_em_l_valem() {
    let (s, m) = inserido_com(
        PontoDePartida::BalcaoDeCantoPortaEmL,
        [Some(mm(1000.0)), Some(mm(400.0)), None],
    );
    let r = receita_de(&s, m);
    assert_eq!(r.trechos[0].caixa.largura, mm(1000.0));
    assert_eq!(r.trechos[1].caixa.largura, mm(400.0));
    let erros: Vec<_> = achados_de(&s, m)
        .into_iter()
        .filter(|a| a.nivel == chapas::verificacao::Nivel::Erro)
        .collect();
    assert!(erros.is_empty(), "{erros:?}");
}

/// Cada ponto novo cai na família "Cozinha em L".
#[test]
fn os_pontos_novos_estao_na_cozinha_em_l() {
    for partida in NOVOS {
        assert_eq!(
            partida.familia(),
            editor::FamiliaDePartida::CozinhaEmL,
            "{}",
            partida.nome()
        );
    }
}

/// Trocar a porta de canto (em L) para porta ou aberto passa sem erro e tira a dobradiça de
/// ligação, no mesmo passo (a ligação só é da porta de canto).
#[test]
fn trocar_a_porta_em_l_para_outro_tipo_tira_a_ligacao() {
    for novo in [
        TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        },
        TipoFrente::Aberto,
    ] {
        let (mut s, m) = inserido(PontoDePartida::BalcaoDeCantoPortaEmL);
        let no = receita_de(&s, m).trechos[0].frentes[0].no;
        assert!(
            receita_de(&s, m).trechos[0].frentes[0].ligacao.is_some(),
            "a porta em L começa com a ligação"
        );
        s.editar_movel(
            m,
            EdicaoDoMovel::Frente {
                no,
                alteracao: AlteracaoDeFrente::Tipo(novo),
            },
        )
        .unwrap_or_else(|e| panic!("{novo:?}: a troca não podia falhar: {e}"));
        let frente = &receita_de(&s, m).trechos[0].frentes[0];
        assert_eq!(frente.tipo, novo, "o tipo trocado");
        assert!(frente.ligacao.is_none(), "{novo:?}: a ligação some");
    }
}

/// O carrossel pede um vão de A de pelo menos 800 × 500 × 600. Com A = 800 o vão fica com 764 mm
/// de largura: a inserção é recusada antes de tocar no projeto, e a mensagem diz as medidas.
#[test]
fn carrossel_com_a_800_nao_cabe_e_o_projeto_nao_muda() {
    let msg = recusado(
        PontoDePartida::BalcaoDeCantoComCarrossel,
        [Some(mm(800.0)), None, None],
        [None; 2],
    );
    assert!(
        msg.starts_with(
            "o carrossel pede um vão de pelo menos 800 × 500 × 600 mm; com estas medidas o vão fica com 764 × "
        ),
        "{msg}"
    );
}

/// O carrossel com profundidade 500 (o vão fica com menos de 500 de profundidade) é recusado com o
/// projeto intacto.
#[test]
fn carrossel_com_profundidade_500_nao_cabe_e_o_projeto_nao_muda() {
    let msg = recusado(
        PontoDePartida::BalcaoDeCantoComCarrossel,
        [None; 3],
        [None, Some(mm(500.0))],
    );
    assert!(
        msg.starts_with(
            "o carrossel pede um vão de pelo menos 800 × 500 × 600 mm; com estas medidas o vão fica com 864 × 475,8 × "
        ),
        "{msg}"
    );
}

/// O canto mágico pede um vão de A de pelo menos 900 × 480 × 550. Com A = 900 o vão fica com 864 mm
/// e a inserção é recusada com o projeto intacto (a conferência de larguras de canto passava).
#[test]
fn canto_magico_com_a_900_nao_cabe_e_o_projeto_nao_muda() {
    let msg = recusado(
        PontoDePartida::BalcaoCegoComCantoMagico,
        [Some(mm(900.0)), None, None],
        [None; 2],
    );
    assert!(
        msg.starts_with(
            "o canto mágico pede um vão de pelo menos 900 × 480 × 550 mm; com estas medidas o vão fica com 864 × "
        ),
        "{msg}"
    );
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}
