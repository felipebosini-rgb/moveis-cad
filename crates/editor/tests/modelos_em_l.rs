//! Os seis pontos de partida da onda 1 dos modelos em L (Aéreo em L, Balcão em L canto aberto,
//! Closet em L sem portas, Estante em L, Bancada de banheiro em L, Roupeiro em L de correr): cada
//! um sai sem pendência e sem achado da verificação, com o que a sua família pede (base, portas,
//! gavetas, fundo, canto), e as medidas digitadas valem. E o seletor por família: cada ponto tem
//! uma família só, e nenhuma família passa de 12 pontos.

use std::collections::BTreeSet;

use catalogo::CatalogoDaEmpresa;
use editor::{FamiliaDePartida, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Fundo, Id, ItemFerragem, Material, Medida, Movel, Papel, Receita, RegraFuracao, TipoDeCanto,
    TipoMaterial,
};

/// Os seis pontos da onda 1, na ordem de `PontoDePartida::TODOS`.
const NOVOS: [PontoDePartida; 6] = [
    PontoDePartida::AereoEmL,
    PontoDePartida::BalcaoEmLAberto,
    PontoDePartida::ClosetEmL,
    PontoDePartida::EstanteEmL,
    PontoDePartida::BancadaBanheiroEmL,
    PontoDePartida::RoupeiroEmLDeCorrer,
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
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// O pedido de fábrica do ponto, com as larguras dadas (`[None; 3]` = as de fábrica).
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
        larguras,
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    pedido_com(partida, [None; 3])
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

/// As chapas do móvel com o papel dado.
fn chapas_com(s: &Sessao, m: Id<Movel>, papel: Papel) -> usize {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == papel)
        .count()
}

/// Insere o ponto de fábrica e devolve a sessão e o móvel.
fn inserido(partida: PontoDePartida) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let (m, _) = s
        .inserir_movel_com_medidas(&pedido(partida), &catalogo(), [None; 2])
        .unwrap();
    (s, m)
}

#[test]
fn os_seis_pontos_novos_saem_sem_pendencia_e_sem_achado() {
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
        assert!(
            achados_de(&s, m).is_empty(),
            "{}: {:?}",
            partida.nome(),
            achados_de(&s, m)
        );
        assert_eq!(receita_de(&s, m).trechos.len(), 2, "{}", partida.nome());
    }
}

#[test]
fn aereo_em_l_fica_com_a_base_a_1500_do_piso() {
    let (s, m) = inserido(PontoDePartida::AereoEmL);
    let z = s.projeto().obter(m).unwrap().posicao.translacao[2];
    assert!((z - 1500.0).abs() < 1e-6, "base a {z} mm do piso");
    assert!(PontoDePartida::AereoEmL.suspenso());
    assert_eq!(PontoDePartida::AereoEmL.altura_de_instalacao(700.0), 1500.0);
}

#[test]
fn closet_e_estante_nao_tem_nenhuma_porta() {
    for partida in [PontoDePartida::ClosetEmL, PontoDePartida::EstanteEmL] {
        let (s, m) = inserido(partida);
        assert_eq!(chapas_com(&s, m, Papel::Porta), 0, "{}", partida.nome());
        assert_eq!(
            chapas_com(&s, m, Papel::PortaCorrer),
            0,
            "{}",
            partida.nome()
        );
        let r = receita_de(&s, m);
        assert!(
            r.trechos.iter().all(|t| t.frentes.is_empty()),
            "{}",
            partida.nome()
        );
    }
}

#[test]
fn closet_tem_tres_frentes_de_gaveta() {
    let (s, m) = inserido(PontoDePartida::ClosetEmL);
    assert_eq!(chapas_com(&s, m, Papel::FrenteGaveta), 3);
    assert!(PontoDePartida::ClosetEmL.usa_corredica());
}

#[test]
fn bancada_de_banheiro_nao_tem_fundo() {
    let (s, m) = inserido(PontoDePartida::BancadaBanheiroEmL);
    let r = receita_de(&s, m);
    assert_eq!(r.padrao.fundo, Fundo::SemFundo);
    assert_eq!(chapas_com(&s, m, Papel::Fundo), 0);
}

#[test]
fn roupeiro_em_l_de_correr_tem_portas_de_correr_nos_dois_trechos() {
    let (s, m) = inserido(PontoDePartida::RoupeiroEmLDeCorrer);
    assert_eq!(chapas_com(&s, m, Papel::Porta), 0);
    let trechos: BTreeSet<u8> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == Papel::PortaCorrer)
        .filter_map(|(_, c)| c.chave().map(|k| k.trecho))
        .collect();
    assert_eq!(trechos, BTreeSet::from([0, 1]));
}

#[test]
fn balcao_em_l_canto_aberto_tem_o_canto_aberto() {
    let (s, m) = inserido(PontoDePartida::BalcaoEmLAberto);
    let r = receita_de(&s, m);
    assert_eq!(r.cantos.len(), 1);
    assert_eq!(r.cantos[0].tipo, TipoDeCanto::Aberto);
}

#[test]
fn larguras_digitadas_valem_no_aereo_em_l_e_no_roupeiro_de_correr() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido_com(
        PontoDePartida::AereoEmL,
        [
            Some(Medida::de_mm(1000.0).unwrap()),
            Some(Medida::de_mm(600.0).unwrap()),
            None,
        ],
    );
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let r = receita_de(&s, m);
    assert_eq!(r.trechos[0].caixa.largura, Medida::de_mm(1000.0).unwrap());
    assert_eq!(r.trechos[1].caixa.largura, Medida::de_mm(600.0).unwrap());

    p = pedido_com(
        PontoDePartida::RoupeiroEmLDeCorrer,
        [
            Some(Medida::de_mm(1500.0).unwrap()),
            Some(Medida::de_mm(900.0).unwrap()),
            None,
        ],
    );
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let r = receita_de(&s, m);
    assert_eq!(r.trechos[0].caixa.largura, Medida::de_mm(1500.0).unwrap());
    assert_eq!(r.trechos[1].caixa.largura, Medida::de_mm(900.0).unwrap());
}

#[test]
fn cada_ponto_tem_uma_familia_e_nenhuma_passa_de_doze() {
    let mut todos = Vec::new();
    for familia in FamiliaDePartida::TODAS {
        let pontos: Vec<PontoDePartida> = PontoDePartida::TODOS
            .into_iter()
            .filter(|p| p.familia() == familia)
            .collect();
        assert!(
            pontos.len() <= 12,
            "{}: {} pontos",
            familia.nome(),
            pontos.len()
        );
        todos.extend(pontos);
    }
    // Cada ponto de TODOS aparece numa família e só numa.
    assert_eq!(todos.len(), PontoDePartida::TODOS.len());
    for p in PontoDePartida::TODOS {
        assert_eq!(todos.iter().filter(|q| **q == p).count(), 1, "{}", p.nome());
    }
    let contagem: Vec<usize> = FamiliaDePartida::TODAS
        .iter()
        .map(|f| {
            PontoDePartida::TODOS
                .iter()
                .filter(|p| p.familia() == *f)
                .count()
        })
        .collect();
    assert_eq!(contagem, vec![10, 5, 2, 1]);
}

#[test]
fn nomes_das_familias() {
    let nomes: Vec<&str> = FamiliaDePartida::TODAS.iter().map(|f| f.nome()).collect();
    assert_eq!(
        nomes,
        ["Cozinha", "Dormitório", "Sala e escritório", "Banheiro"]
    );
}
