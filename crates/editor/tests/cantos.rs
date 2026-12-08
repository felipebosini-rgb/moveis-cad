//! Cantos de um móvel em L e em U (F2b-1): a edição troca todos de uma vez, recusa com a frase
//! certa o que a regra do modelo não aceita, e desfaz num passo.

use catalogo::CatalogoDaEmpresa;
use editor::{EdicaoDoMovel, ErroEdicao, ModoSelecao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Canto, Id, ItemFerragem, Lado, Material, Medida, Movel, Passa, RegraFuracao, TipoDeCanto,
    TipoMaterial,
};

fn canto(virada: Lado, passa: Passa, regua_mm: f64) -> Canto {
    Canto {
        virada,
        passa,
        tipo: TipoDeCanto::Cego,
        regua: Medida::de_mm(regua_mm).unwrap(),
    }
}

fn cantos_de(s: &Sessao, m: Id<Movel>) -> Vec<Canto> {
    s.projeto()
        .obter(m)
        .unwrap()
        .receita
        .as_ref()
        .unwrap()
        .cantos
        .clone()
}

fn l_inserido() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    (s, m, c)
}

fn u_inserido() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmU), &c)
        .unwrap();
    (s, m, c)
}

fn recusa(erro: Result<impl Sized, ErroEdicao>) -> String {
    match erro {
        Err(ErroEdicao::Canto(m)) => m,
        Err(outro) => panic!("erro de outro tipo: {outro}"),
        Ok(_) => panic!("devia recusar"),
    }
}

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
        roldanas: Some("ROLDANA".into()),
    }
}

#[test]
fn troca_de_virada_do_l_e_um_passo_de_desfazer() {
    let (mut s, m, _c) = l_inserido();
    let antes = cantos_de(&s, m);
    assert_eq!(antes[0].virada, Lado::Direita);
    let novo = vec![canto(Lado::Esquerda, Passa::Primeiro, 50.0)];
    s.editar_movel(m, EdicaoDoMovel::Cantos(novo.clone()))
        .unwrap();
    assert_eq!(cantos_de(&s, m), novo);
    assert!(s.desfazer().is_some());
    assert_eq!(cantos_de(&s, m), antes, "desfazer volta o canto de uma vez");
    assert!(s.refazer().is_some());
    assert_eq!(cantos_de(&s, m), novo);
}

#[test]
fn troca_de_quem_passa_no_l_e_aceita() {
    let (mut s, m, _c) = l_inserido();
    let novo = vec![canto(Lado::Direita, Passa::Segundo, 50.0)];
    s.editar_movel(m, EdicaoDoMovel::Cantos(novo.clone()))
        .unwrap();
    assert_eq!(cantos_de(&s, m), novo);
}

#[test]
fn u_troca_as_duas_viradas_juntas() {
    let (mut s, m, _c) = u_inserido();
    let novo = vec![
        canto(Lado::Direita, Passa::Segundo, 50.0),
        canto(Lado::Esquerda, Passa::Primeiro, 50.0),
    ];
    s.editar_movel(m, EdicaoDoMovel::Cantos(novo.clone()))
        .unwrap();
    assert_eq!(cantos_de(&s, m), novo);
}

#[test]
fn um_trecho_so_recusa_o_canto_com_frase() {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let antes = cantos_de(&s, m);
    let msg = recusa(s.editar_movel(
        m,
        EdicaoDoMovel::Cantos(vec![canto(Lado::Direita, Passa::Primeiro, 50.0)]),
    ));
    assert!(msg.contains("trecho só"), "{msg}");
    assert_eq!(cantos_de(&s, m), antes, "a recusa não muda nada");
}

#[test]
fn quantidade_errada_de_cantos_e_recusada_sem_mudar_nada() {
    let (mut s, m, _c) = l_inserido();
    let antes = cantos_de(&s, m);
    let dois = vec![
        canto(Lado::Direita, Passa::Primeiro, 50.0),
        canto(Lado::Direita, Passa::Primeiro, 50.0),
    ];
    let msg = recusa(s.editar_movel(m, EdicaoDoMovel::Cantos(dois)));
    assert!(
        msg.contains("canto recusado") && msg.contains("cada par de trechos"),
        "{msg}"
    );
    assert_eq!(cantos_de(&s, m), antes);
}

#[test]
fn regua_fora_da_faixa_e_recusada_com_a_faixa() {
    let (mut s, m, _c) = l_inserido();
    let antes = cantos_de(&s, m);
    let msg = recusa(s.editar_movel(
        m,
        EdicaoDoMovel::Cantos(vec![canto(Lado::Direita, Passa::Primeiro, 400.0)]),
    ));
    assert!(msg.contains("entre 0 e 300 mm"), "{msg}");
    assert_eq!(cantos_de(&s, m), antes);
}

#[test]
fn u_com_as_duas_viradas_iguais_e_recusado() {
    let (mut s, m, _c) = u_inserido();
    let antes = cantos_de(&s, m);
    let msg = recusa(s.editar_movel(
        m,
        EdicaoDoMovel::Cantos(vec![
            canto(Lado::Direita, Passa::Segundo, 50.0),
            canto(Lado::Direita, Passa::Primeiro, 50.0),
        ]),
    ));
    assert!(msg.contains("lados diferentes"), "{msg}");
    assert_eq!(cantos_de(&s, m), antes);
}

/// Número de peças de régua do móvel (as chapas com papel `Regua`).
fn reguas_do_movel(s: &Sessao, m: Id<Movel>) -> Vec<modelo::Chapa> {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == modelo::Papel::Regua)
        .map(|(_, c)| c.clone())
        .collect()
}

#[test]
fn ponto_em_l_e_u_leva_a_regua_do_padrao_da_empresa_e_a_peca() {
    // A régua de canto que o ponto põe é a do padrão da empresa (50 mm de fábrica): é o valor
    // gravado em cada canto, e há uma peça de régua por canto (a do trecho que para).
    for partida in [PontoDePartida::BalcaoEmL, PontoDePartida::RoupeiroEmU] {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
        let cantos = cantos_de(&s, m);
        assert!(!cantos.is_empty(), "{partida:?}");
        for canto in &cantos {
            assert_eq!(canto.regua, Medida::de_mm(50.0).unwrap(), "{partida:?}");
        }
        let reguas = reguas_do_movel(&s, m);
        assert_eq!(
            reguas.len(),
            cantos.len(),
            "{partida:?}: uma peça por canto"
        );
        assert!(reguas.iter().all(|r| r.nome_exibido() == "Régua de ajuste"));
    }
}

#[test]
fn padrao_com_regua_zero_nao_gera_peca_de_regua() {
    let mut s = Sessao::nova();
    let c = catalogo();
    let mut padrao = s.padrao_da_empresa().clone();
    padrao.regua_de_canto = Medida::ZERO;
    s.definir_padrao_da_empresa(padrao);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    assert!(cantos_de(&s, m).iter().all(|c| c.regua == Medida::ZERO));
    assert!(reguas_do_movel(&s, m).is_empty());
}

#[test]
fn rotulo_do_trecho_so_aparece_com_mais_de_um_trecho() {
    use editor::movel::prefixo_do_trecho;
    assert_eq!(prefixo_do_trecho(1, 2), "B · ");
    assert_eq!(prefixo_do_trecho(0, 1), "");
    // Os vãos e as frentes do painel dizem o trecho: no L, os dois; no balcão, todos o trecho A.
    let (s, m, _c) = l_inserido();
    let p = s.parametros_do_movel(m).unwrap();
    assert!(p.vaos.iter().any(|v| v.trecho == 0) && p.vaos.iter().any(|v| v.trecho == 1));
    assert!(p.frentes.iter().any(|f| f.trecho == 1));
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let p = s.parametros_do_movel(m).unwrap();
    assert!(p.vaos.iter().all(|v| v.trecho == 0));
    assert!(p.frentes.iter().all(|f| f.trecho == 0));
}

#[test]
fn planta_do_l_e_do_u_tem_o_contorno_de_6_e_8_vertices_e_o_de_um_trecho_segue_igual() {
    use cad2d::vistas::{Escopo, ParametrosVista, camadas, gerar_planta};
    use modelo::Forma2D;
    for (partida, vertices) in [
        (PontoDePartida::Balcao, 4),
        (PontoDePartida::BalcaoEmL, 6),
        (PontoDePartida::RoupeiroEmU, 8),
    ] {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
        let amb = s.projeto().obter(m).unwrap().ambiente;
        let v = gerar_planta(
            s.projeto(),
            Escopo::Ambiente(amb),
            &ParametrosVista::default(),
        );
        let contornos: Vec<usize> = v
            .documento
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == camadas::MOVEL)
            .filter_map(|e| match &e.forma {
                Forma2D::Polilinha(pl) => Some(pl.vertices.len()),
                _ => None,
            })
            .collect();
        assert_eq!(contornos, vec![vertices], "{partida:?}");
    }
}

/// O contorno da planta do móvel (camada do móvel), como vértices (x, y) em mm, na ordem da
/// polilinha. Um só laço por móvel nestes pontos.
fn contorno_na_planta(partida: PontoDePartida) -> Vec<(f64, f64)> {
    use cad2d::vistas::{Escopo, ParametrosVista, camadas, gerar_planta};
    use modelo::Forma2D;
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
    let amb = s.projeto().obter(m).unwrap().ambiente;
    let v = gerar_planta(
        s.projeto(),
        Escopo::Ambiente(amb),
        &ParametrosVista::default(),
    );
    let mut laços: Vec<Vec<(f64, f64)>> = v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::MOVEL)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => Some(pl.vertices.iter().map(|p| (p.x, p.y)).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(laços.len(), 1, "{partida:?}: um laço só");
    laços.remove(0)
}

#[test]
fn planta_do_l_e_do_u_tem_os_vertices_do_contorno() {
    // L: A (1500) passa por cima e B (1000) para à direita dele, com a frente de cada um em
    // Y = −18 (a frente de A) e em X = 922 (a de B, que começa na régua).
    assert_eq!(
        contorno_na_planta(PontoDePartida::BalcaoEmL),
        vec![
            (0.0, -18.0),
            (922.0, -18.0),
            (922.0, -1050.0),
            (1500.0, -1050.0),
            (1500.0, 560.0),
            (0.0, 560.0),
        ]
    );
    // U: B (1800) passa; A e C (1000 cada) saem para −Y nas duas pontas, e o recorte entre eles
    // vai de X = 618 a X = 1182 (a frente de A em 618, a de C em 1182).
    assert_eq!(
        contorno_na_planta(PontoDePartida::RoupeiroEmU),
        vec![
            (0.0, -1050.0),
            (618.0, -1050.0),
            (618.0, -18.0),
            (1182.0, -18.0),
            (1182.0, -1050.0),
            (1800.0, -1050.0),
            (1800.0, 600.0),
            (0.0, 600.0),
        ]
    );
}

#[test]
fn desfazer_da_troca_de_canto_devolve_as_chapas_bit_a_bit_no_l_e_no_u() {
    // As chapas com o id de cada uma: o desfazer tem de devolver exatamente estas.
    fn chapas_com_id(s: &Sessao, m: Id<Movel>) -> Vec<(Id<modelo::Chapa>, modelo::Chapa)> {
        s.projeto()
            .chapas_do_movel(m)
            .map(|(id, c)| (id, c.clone()))
            .collect()
    }
    let casos = [
        (
            "L",
            l_inserido(),
            vec![canto(Lado::Esquerda, Passa::Primeiro, 50.0)],
        ),
        (
            "U",
            u_inserido(),
            vec![
                canto(Lado::Direita, Passa::Segundo, 50.0),
                canto(Lado::Esquerda, Passa::Primeiro, 50.0),
            ],
        ),
    ];
    for (nome, (mut s, m, _c), novo) in casos {
        let antes = chapas_com_id(&s, m);
        s.editar_movel(m, EdicaoDoMovel::Cantos(novo)).unwrap();
        assert_ne!(
            chapas_com_id(&s, m),
            antes,
            "{nome}: a troca mexe nas chapas"
        );
        assert!(s.desfazer().is_some());
        assert_eq!(
            chapas_com_id(&s, m),
            antes,
            "{nome}: o desfazer devolve as chapas"
        );
        assert!(s.refazer().is_some());
        assert!(s.desfazer().is_some());
        assert_eq!(
            chapas_com_id(&s, m),
            antes,
            "{nome}: e de novo, depois de refazer"
        );
    }
}

/// A prateleira regulável do trecho `trecho` (pela chave), com o id da chapa.
fn prateleira_do_trecho(s: &Sessao, m: Id<Movel>, trecho: u8) -> Id<modelo::Chapa> {
    s.projeto()
        .chapas_do_movel(m)
        .find(|(_, c)| {
            c.chave().is_some_and(|k| {
                k.trecho == trecho && k.papel == modelo::Papel::PrateleiraRegulavel
            })
        })
        .map(|(id, _)| id)
        .expect("a prateleira do trecho")
}

#[test]
fn ajuste_manual_na_peca_do_trecho_b_sobrevive_a_troca_de_virada_e_de_passa() {
    let (mut s, m, _c) = l_inserido();
    let id = prateleira_do_trecho(&s, m, 1);
    let madeirado = s
        .projeto()
        .materiais()
        .iter()
        .find(|(_, x)| x.nome == "MDF Madeirado 18")
        .map(|(mid, _)| mid)
        .unwrap();
    s.selecionar_chapas(m, &[id], ModoSelecao::Substituir);
    s.trocar_material_da_peca(madeirado).unwrap();
    let material_de = |s: &Sessao| {
        s.projeto()
            .obter(prateleira_do_trecho(s, m, 1))
            .unwrap()
            .material
    };
    assert_eq!(material_de(&s), madeirado);
    s.editar_movel(
        m,
        EdicaoDoMovel::Cantos(vec![canto(Lado::Esquerda, Passa::Primeiro, 50.0)]),
    )
    .unwrap();
    assert_eq!(
        material_de(&s),
        madeirado,
        "o ajuste segue depois da troca de virada"
    );
    s.editar_movel(
        m,
        EdicaoDoMovel::Cantos(vec![canto(Lado::Direita, Passa::Segundo, 50.0)]),
    )
    .unwrap();
    assert_eq!(
        material_de(&s),
        madeirado,
        "e depois da troca de quem passa"
    );
}
