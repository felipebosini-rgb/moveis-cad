//! Cantos de um móvel em L e em U (F2b-1): a edição troca todos de uma vez, recusa com a frase
//! certa o que a regra do modelo não aceita, e desfaz num passo.

use catalogo::CatalogoDaEmpresa;
use editor::{EdicaoDoMovel, ErroEdicao, ModoSelecao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Base, Canto, Id, Item, ItemFerragem, Lado, Material, Medida, Movel, Parte, Passa, Projeto,
    Receita, RegraFuracao, Sentido, Tamanho, Tampo, TipoDeCanto, TipoMaterial, Trecho, Vao,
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
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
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
    // gravado em cada canto e vira a peça de régua do trecho que para (no aberto, a coluna de
    // canto, F2c-1 com motor 8). O balcão em L é cego e o roupeiro em U é aberto (F2c-1, seção 6).
    for (partida, tipo) in [
        (PontoDePartida::BalcaoEmL, TipoDeCanto::Cego),
        (PontoDePartida::RoupeiroEmU, TipoDeCanto::Aberto),
    ] {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
        let cantos = cantos_de(&s, m);
        assert!(!cantos.is_empty(), "{partida:?}");
        for canto in &cantos {
            assert_eq!(canto.tipo, tipo, "{partida:?}");
            assert_eq!(canto.regua, Medida::de_mm(50.0).unwrap(), "{partida:?}");
        }
        // Uma peça de régua por canto, nos dois tipos.
        let reguas = reguas_do_movel(&s, m);
        assert_eq!(reguas.len(), cantos.len(), "{partida:?}: peças de régua");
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
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
    contorno_do_movel(&s, m)
}

/// O contorno da planta de um móvel já inserido na sessão (ver `contorno_na_planta`).
fn contorno_do_movel(s: &Sessao, m: Id<Movel>) -> Vec<(f64, f64)> {
    use cad2d::vistas::{Escopo, ParametrosVista, camadas, gerar_planta};
    use modelo::Forma2D;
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
    assert_eq!(laços.len(), 1, "{m:?}: um laço só");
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
    // U aberto com a coluna de canto (régua 50 de fábrica, como no cego): B (1800) passa; A e C
    // (1000 cada) saem para −Y nas duas pontas, a 1050 mm da frente de B, e o recorte entre eles
    // vai de X = 618 a X = 1182 (a frente de A em 618, a de C em 1182).
    let aberto = contorno_na_planta(PontoDePartida::RoupeiroEmU);
    assert_eq!(
        aberto,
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
    // Seção 5 do F2c-1: com régua 0 o aberto tem o mesmo contorno que o cego (o recorte vai até
    // −1000, sem a coluna de canto).
    let sem_regua = vec![
        (0.0, -1000.0),
        (618.0, -1000.0),
        (618.0, -18.0),
        (1182.0, -18.0),
        (1182.0, -1000.0),
        (1800.0, -1000.0),
        (1800.0, 600.0),
        (0.0, 600.0),
    ];
    let mut s = Sessao::nova();
    let c = catalogo();
    let mut padrao = s.padrao_da_empresa().clone();
    padrao.regua_de_canto = Medida::ZERO;
    s.definir_padrao_da_empresa(padrao);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmU), &c)
        .unwrap();
    assert_eq!(contorno_do_movel(&s, m), sem_regua, "aberto com régua 0");
    let cego: Vec<Canto> = cantos_de(&s, m)
        .into_iter()
        .map(|c| Canto {
            tipo: TipoDeCanto::Cego,
            ..c
        })
        .collect();
    s.editar_movel(m, EdicaoDoMovel::Cantos(cego)).unwrap();
    assert_eq!(contorno_do_movel(&s, m), sem_regua, "cego com régua 0");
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

// ------------------------------------------------------------------ espelho e larguras (F2b-2)

/// A receita do móvel (cópia), para comparar antes e depois.
fn receita_de(s: &Sessao, m: Id<Movel>) -> modelo::Receita {
    s.projeto().obter(m).unwrap().receita.clone().unwrap()
}

/// As chapas do móvel com o id, para comparar bit a bit.
fn chapas_de(s: &Sessao, m: Id<Movel>) -> Vec<(Id<modelo::Chapa>, modelo::Chapa)> {
    s.projeto()
        .chapas_do_movel(m)
        .map(|(id, c)| (id, c.clone()))
        .collect()
}

/// Os achados da verificação de fabricação que citam o móvel.
fn achados_de(s: &Sessao, m: Id<Movel>) -> Vec<chapas::Achado> {
    chapas::verificar(s.projeto())
        .into_iter()
        .filter(|a| a.movel == Some(m))
        .collect()
}

/// As partes da divisão vertical da raiz do interior do trecho (a ordem que o espelho mexe).
fn partes_do_interior(r: &modelo::Receita, trecho: usize) -> Vec<u32> {
    match &r.trechos[trecho].interior.conteudo {
        modelo::Conteudo::Dividido { partes, .. } => partes.iter().map(|p| p.vao.no).collect(),
        modelo::Conteudo::Livre(_) => Vec::new(),
    }
}

/// Os cantos da receita com a virada trocada (e o resto igual).
fn com_viradas_trocadas(cantos: &[Canto]) -> Vec<Canto> {
    cantos
        .iter()
        .map(|c| Canto {
            virada: match c.virada {
                Lado::Esquerda => Lado::Direita,
                Lado::Direita => Lado::Esquerda,
            },
            ..*c
        })
        .collect()
}

#[test]
fn trocar_a_virada_do_l_espelha_o_interior_do_trecho_que_passa() {
    let (mut s, m, _c) = l_inserido();
    let original = receita_de(&s, m);
    let chapas_antes = chapas_de(&s, m);
    let ordem_antes = partes_do_interior(&original, 0);
    assert!(
        ordem_antes.len() >= 2,
        "o A tem a parte cega e o meio: {ordem_antes:?}"
    );

    let troca = com_viradas_trocadas(&cantos_de(&s, m));
    let r = s
        .editar_movel(m, EdicaoDoMovel::Cantos(troca.clone()))
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
    // A ordem das partes do A saiu invertida; nada se criou nem se perdeu.
    let depois = partes_do_interior(&receita_de(&s, m), 0);
    let mut invertida = ordem_antes.clone();
    invertida.reverse();
    assert_eq!(depois, invertida);

    // Trocar de volta: a receita volta a ser a original.
    let volta = com_viradas_trocadas(&cantos_de(&s, m));
    s.editar_movel(m, EdicaoDoMovel::Cantos(volta)).unwrap();
    assert_eq!(receita_de(&s, m), original);

    // Desfazer (a troca de volta e a de ida): as chapas voltam bit a bit.
    s.desfazer();
    s.desfazer();
    assert_eq!(chapas_de(&s, m), chapas_antes);
}

#[test]
fn trocar_o_u_inverter_lados_espelha_o_trecho_do_meio_uma_vez_so() {
    let (mut s, m, _c) = u_inserido();
    let original = receita_de(&s, m);
    let ordem_antes = partes_do_interior(&original, 1);
    let troca = com_viradas_trocadas(&cantos_de(&s, m));
    let r = s.editar_movel(m, EdicaoDoMovel::Cantos(troca)).unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
    let mut invertida = ordem_antes.clone();
    invertida.reverse();
    assert_eq!(
        partes_do_interior(&receita_de(&s, m), 1),
        invertida,
        "espelhado uma vez só"
    );
    // Inverter de novo devolve a receita original (o meio volta a ser espelhado só uma vez).
    let volta = com_viradas_trocadas(&cantos_de(&s, m));
    s.editar_movel(m, EdicaoDoMovel::Cantos(volta)).unwrap();
    assert_eq!(receita_de(&s, m), original);
}

#[test]
fn trocar_so_quem_passa_nao_mexe_no_interior() {
    let (mut s, m, _c) = l_inserido();
    let antes = receita_de(&s, m);
    let mudado: Vec<Canto> = cantos_de(&s, m)
        .into_iter()
        .map(|c| Canto {
            passa: Passa::Segundo,
            ..c
        })
        .collect();
    s.editar_movel(m, EdicaoDoMovel::Cantos(mudado)).unwrap();
    let depois = receita_de(&s, m);
    assert_eq!(depois.trechos, antes.trechos, "o interior fica como estava");
    assert_eq!(depois.cantos[0].passa, Passa::Segundo);
}

#[test]
fn balcao_em_l_com_a_de_1194_tem_par_de_portas_sem_porta_larga() {
    // A de 1194 com a parte cega de 560 e a divisória de 18: o vão real do meio é 580 mm, mas a
    // porta única que o motor gera tem 604 (as sobreposições somam uns 24 mm). Decide a porta que
    // sai, não o vão: passa de 600, então sai par de portas (M3 da revisão do F2b-2).
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::BalcaoEmL);
    p.larguras = [Some(Medida::de_mm(1194.0).unwrap()), None, None];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let frentes_a: Vec<_> = s
        .parametros_do_movel(m)
        .unwrap()
        .frentes
        .into_iter()
        .filter(|f| f.trecho == 0)
        .collect();
    assert_eq!(frentes_a.len(), 1, "{frentes_a:?}");
    assert_eq!(frentes_a[0].tipo, modelo::TipoFrente::ParDePortas);
    // Sem `PortaLarga`: nenhuma porta do móvel passa do limite de 600 mm.
    let achados = achados_de(&s, m);
    assert!(
        !achados
            .iter()
            .any(|a| a.codigo == chapas::verificacao::Codigo::PortaLarga),
        "{achados:?}"
    );
}

#[test]
fn balcao_em_l_com_a_de_1180_segue_porta_unica_que_cabe() {
    // Com 1180, a porta única sai com 590: cabe, e a porta continua única.
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::BalcaoEmL);
    p.larguras = [Some(Medida::de_mm(1180.0).unwrap()), None, None];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let tipo = s
        .parametros_do_movel(m)
        .unwrap()
        .frentes
        .into_iter()
        .find(|f| f.trecho == 0)
        .unwrap()
        .tipo;
    assert!(matches!(tipo, modelo::TipoFrente::Porta { .. }), "{tipo:?}");
}

#[test]
fn balcao_em_l_com_larguras_digitadas_sai_sem_pendencia_e_sem_achado() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::BalcaoEmL);
    p.larguras = [
        Some(Medida::de_mm(1800.0).unwrap()),
        Some(Medida::de_mm(1200.0).unwrap()),
        None,
    ];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let r = s.parametros_do_movel(m).unwrap();
    assert_eq!(r.trechos, 2);
    let pendencias = pendencias_do_motor(&mut s, m);
    assert!(pendencias.is_empty(), "{pendencias:?}");
    // Sem erro e sem colisão. Sobram só os avisos de vão e de porta que as larguras pedem (o vão
    // da prateleira do meio do A é 1184 mm, acima de 1000; a porta do par passa de 600 mm): a
    // verificação os mostra e não os esconde. Qualquer outro código seria regressão.
    let achados = achados_de(&s, m);
    assert!(
        achados
            .iter()
            .all(|a| a.nivel == chapas::verificacao::Nivel::Aviso),
        "{achados:?}"
    );
    assert!(
        achados.iter().all(|a| matches!(
            a.codigo,
            chapas::verificacao::Codigo::PrateleiraComVaoGrande
                | chapas::verificacao::Codigo::PortaLarga
        )),
        "{achados:?}"
    );
    // As larguras digitadas entram na receita: A 1800 e B 1200.
    let rec = receita_de(&s, m);
    assert_eq!(rec.trechos[0].caixa.largura, Medida::de_mm(1800.0).unwrap());
    assert_eq!(rec.trechos[1].caixa.largura, Medida::de_mm(1200.0).unwrap());
}

#[test]
fn roupeiro_em_u_com_larguras_digitadas_sai_sem_pendencia_e_sem_achado() {
    // Larguras que não são as de fábrica (1000/1800/1000): 900, 1600 e 800.
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::RoupeiroEmU);
    p.larguras = [
        Some(Medida::de_mm(900.0).unwrap()),
        Some(Medida::de_mm(1600.0).unwrap()),
        Some(Medida::de_mm(800.0).unwrap()),
    ];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let rec = receita_de(&s, m);
    assert_eq!(rec.trechos[0].caixa.largura, Medida::de_mm(900.0).unwrap());
    assert_eq!(rec.trechos[1].caixa.largura, Medida::de_mm(1600.0).unwrap());
    assert_eq!(rec.trechos[2].caixa.largura, Medida::de_mm(800.0).unwrap());
    let pendencias = pendencias_do_motor(&mut s, m);
    assert!(pendencias.is_empty(), "{pendencias:?}");
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
}

#[test]
fn roupeiro_em_l_com_larguras_digitadas_sai_sem_pendencia_e_sem_achado() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::RoupeiroEmL);
    p.larguras = [
        Some(Medida::de_mm(1400.0).unwrap()),
        Some(Medida::de_mm(900.0).unwrap()),
        None,
    ];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let rec = receita_de(&s, m);
    assert_eq!(rec.trechos[0].caixa.largura, Medida::de_mm(1400.0).unwrap());
    assert_eq!(rec.trechos[1].caixa.largura, Medida::de_mm(900.0).unwrap());
    let pendencias = pendencias_do_motor(&mut s, m);
    assert!(pendencias.is_empty(), "{pendencias:?}");
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
}

#[test]
fn trocar_a_virada_do_roupeiro_em_l_espelha_o_trecho_que_passa_e_volta() {
    // Roupeiro em L 1400 + 900: a troca de virada não deixa pendência nem achado (a mesma regra
    // do Balcão em L), e trocar de volta devolve a receita original.
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::RoupeiroEmL);
    p.larguras = [
        Some(Medida::de_mm(1400.0).unwrap()),
        Some(Medida::de_mm(900.0).unwrap()),
        None,
    ];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let original = receita_de(&s, m);
    assert_eq!(cantos_de(&s, m)[0].passa, Passa::Primeiro);
    let ordem_antes = partes_do_interior(&original, 0);
    let troca = com_viradas_trocadas(&cantos_de(&s, m));
    let r = s.editar_movel(m, EdicaoDoMovel::Cantos(troca)).unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
    let mut invertida = ordem_antes.clone();
    invertida.reverse();
    assert_eq!(partes_do_interior(&receita_de(&s, m), 0), invertida);
    let volta = com_viradas_trocadas(&cantos_de(&s, m));
    s.editar_movel(m, EdicaoDoMovel::Cantos(volta)).unwrap();
    assert_eq!(receita_de(&s, m), original);
}

/// Pendências do motor (recalculando o móvel), como os outros testes deste arquivo.
fn pendencias_do_motor(s: &mut Sessao, m: Id<Movel>) -> Vec<String> {
    s.editar_movel(m, EdicaoDoMovel::Recalcular)
        .unwrap()
        .pendencias()
        .iter()
        .map(ToString::to_string)
        .collect()
}

// ---------- canto aberto (F2c-1, seções 4 e 5): planta e faixa de trecho sem as prateleiras ----------

fn mm_medida(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn livre(no: u32, itens: Vec<Item>) -> Vao {
    Vao {
        no,
        conteudo: modelo::Conteudo::Livre(itens),
    }
}

fn dividido(no: u32, partes: Vec<(Tamanho, Vao)>) -> Vao {
    Vao {
        no,
        conteudo: modelo::Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes: partes
                .into_iter()
                .map(|(tamanho, vao)| Parte::nova(tamanho, vao))
                .collect(),
        },
    }
}

fn prateleiras(no: u32, quantidade: u8) -> Item {
    Item::PrateleirasRegulaveis {
        no,
        quantidade,
        recuo: mm_medida(20.0),
    }
}

/// Um trecho do exemplo: a caixa e a raiz de vãos, sobre o trecho do balcão em L da partida (o
/// padrão e as peças dele), sem frentes.
fn trecho_do_exemplo(
    molde: &Trecho,
    largura: f64,
    altura: f64,
    profundidade: f64,
    raiz: Vao,
) -> Trecho {
    let mut t = molde.clone();
    t.caixa.largura = mm_medida(largura);
    t.caixa.altura = mm_medida(altura);
    t.caixa.profundidade = mm_medida(profundidade);
    t.caixa.base = Base::Chao;
    t.caixa.tampo = Tampo::Inteiro;
    t.interior = raiz;
    t.frentes = Vec::new();
    t
}

fn canto_aberto(virada: Lado, passa: Passa) -> Canto {
    Canto {
        virada,
        passa,
        tipo: TipoDeCanto::Aberto,
        regua: Medida::ZERO,
    }
}

fn canto_cego_sem_regua(virada: Lado, passa: Passa) -> Canto {
    Canto {
        tipo: TipoDeCanto::Cego,
        ..canto_aberto(virada, passa)
    }
}

/// O L do exemplo 3.4 (A passa com 600 livres e 4 prateleiras; B para com 400 livres no canto e 4
/// prateleiras na outra parte), com o canto dado.
fn l_do_exemplo(molde: &Receita, canto: Canto) -> Receita {
    let t = &molde.trechos[0];
    let a = trecho_do_exemplo(
        t,
        1600.0,
        2200.0,
        600.0,
        dividido(
            10,
            vec![
                (Tamanho::Proporcao(1), livre(11, vec![])),
                (
                    Tamanho::Fixo(mm_medida(600.0)),
                    livre(12, vec![prateleiras(13, 4)]),
                ),
            ],
        ),
    );
    let b = trecho_do_exemplo(
        t,
        1000.0,
        2200.0,
        600.0,
        dividido(
            20,
            vec![
                (Tamanho::Fixo(mm_medida(400.0)), livre(21, vec![])),
                (Tamanho::Proporcao(1), livre(22, vec![prateleiras(23, 4)])),
            ],
        ),
    );
    Receita {
        trechos: vec![a, b],
        cantos: vec![canto],
        proximo_no: 1000,
        ..molde.clone()
    }
}

/// O U do exemplo 3.5 (B passa com as prateleiras nas duas pontas e o vão do meio livre; A e C
/// param), com os dois cantos dados.
fn u_do_exemplo(molde: &Receita, c0: Canto, c1: Canto) -> Receita {
    let t = &molde.trechos[0];
    let a = trecho_do_exemplo(
        t,
        1000.0,
        2200.0,
        600.0,
        dividido(
            30,
            vec![
                (Tamanho::Proporcao(1), livre(31, vec![])),
                (Tamanho::Fixo(mm_medida(400.0)), livre(32, vec![])),
            ],
        ),
    );
    let b = trecho_do_exemplo(
        t,
        1800.0,
        2200.0,
        600.0,
        dividido(
            40,
            vec![
                (
                    Tamanho::Fixo(mm_medida(600.0)),
                    livre(41, vec![prateleiras(42, 4)]),
                ),
                (Tamanho::Proporcao(1), livre(43, vec![])),
                (
                    Tamanho::Fixo(mm_medida(600.0)),
                    livre(44, vec![prateleiras(45, 4)]),
                ),
            ],
        ),
    );
    let c = trecho_do_exemplo(
        t,
        1000.0,
        2200.0,
        600.0,
        dividido(
            50,
            vec![
                (Tamanho::Fixo(mm_medida(400.0)), livre(51, vec![])),
                (Tamanho::Proporcao(1), livre(52, vec![])),
            ],
        ),
    );
    Receita {
        trechos: vec![a, b, c],
        cantos: vec![c0, c1],
        proximo_no: 1000,
        ..molde.clone()
    }
}

/// O projeto com um móvel de receita dada (a receita monta-se sobre o balcão em L da partida),
/// com as chapas geradas pelo motor. Devolve o projeto e o móvel.
fn projeto_com_receita(monta: impl FnOnce(&Receita) -> Receita) -> (Projeto, Id<Movel>) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    let molde = receita_de(&s, m);
    let nova = monta(&molde);
    let mut p: Projeto = s.projeto().clone();
    p.transacao("receita do exemplo", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.receita = Some(nova.clone()))
            .map(drop)
    })
    .unwrap();
    let mut ids = chapas::IdsSequenciais::novo(0x7000_0000);
    chapas::recalcular_movel(&mut p, m, &mut ids).unwrap();
    (p, m)
}

/// O contorno da planta do móvel (camada do móvel), em micrômetros inteiros, na ordem da polilinha.
/// Um só laço por móvel.
fn contorno_do_projeto(p: &Projeto, m: Id<Movel>) -> Vec<(i64, i64)> {
    use cad2d::vistas::{Escopo, ParametrosVista, camadas, gerar_planta};
    use modelo::Forma2D;
    let amb = p.obter(m).unwrap().ambiente;
    let v = gerar_planta(p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let mut laços: Vec<Vec<(i64, i64)>> = v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::MOVEL)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => Some(
                pl.vertices
                    .iter()
                    .map(|q| ((q.x * 1000.0).round() as i64, (q.y * 1000.0).round() as i64))
                    .collect(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(laços.len(), 1, "um laço só");
    laços.remove(0)
}

#[test]
fn planta_do_l_aberto_tem_seis_vertices_e_o_do_l_cego_com_regua_zero_segue_igual() {
    let (aberto, m) =
        projeto_com_receita(|r| l_do_exemplo(r, canto_aberto(Lado::Direita, Passa::Primeiro)));
    let (cego, m_cego) = projeto_com_receita(|r| {
        l_do_exemplo(r, canto_cego_sem_regua(Lado::Direita, Passa::Primeiro))
    });
    let contorno = contorno_do_projeto(&aberto, m);
    assert_eq!(contorno.len(), 6, "{contorno:?}");
    assert_eq!(contorno, contorno_do_projeto(&cego, m_cego));
}

#[test]
fn planta_do_u_aberto_tem_oito_vertices_e_o_do_u_cego_com_regua_zero_segue_igual() {
    let (aberto, m) = projeto_com_receita(|r| {
        u_do_exemplo(
            r,
            canto_aberto(Lado::Esquerda, Passa::Segundo),
            canto_aberto(Lado::Direita, Passa::Primeiro),
        )
    });
    let (cego, m_cego) = projeto_com_receita(|r| {
        u_do_exemplo(
            r,
            canto_cego_sem_regua(Lado::Esquerda, Passa::Segundo),
            canto_cego_sem_regua(Lado::Direita, Passa::Primeiro),
        )
    });
    let contorno = contorno_do_projeto(&aberto, m);
    assert_eq!(contorno.len(), 8, "{contorno:?}");
    assert_eq!(contorno, contorno_do_projeto(&cego, m_cego));
}

#[test]
fn faixa_do_trecho_que_passa_no_l_aberto_e_a_mesma_do_l_cego() {
    // A prateleira de canto (peça de A) entra no vão de B e sai da faixa de A: a faixa de A no
    // encaixe é a do cego, sem o avanço de 417 mm para a frente.
    let faixas = |canto: Canto| {
        let (p, m) = projeto_com_receita(|r| l_do_exemplo(r, canto));
        let s = Sessao::com_projeto(p);
        let caixa = s.caixa_do_encaixe(m).expect("caixa do encaixe");
        let trecho = |letra: &str| {
            let t = caixa
                .trechos
                .iter()
                .find(|t| t.letra == letra)
                .unwrap_or_else(|| panic!("sem o trecho {letra}"));
            (t.x, t.y)
        };
        (trecho("A"), trecho("B"))
    };
    let aberto = faixas(canto_aberto(Lado::Direita, Passa::Primeiro));
    let cego = faixas(canto_cego_sem_regua(Lado::Direita, Passa::Primeiro));
    assert_eq!(aberto.0, cego.0, "faixa de A (o que passa)");
    assert_eq!(aberto.1, cego.1, "faixa de B (o que para)");
    // E A tem o tamanho dela: 1600 × 600, sem a prateleira de canto.
    assert_eq!(aberto.0.0, (0.0, 1600.0));
    assert_eq!(aberto.0.1, (0.0, 600.0));
}

// ------------------------------------------ canto aberto nos pontos e na sessão (F2c-1, seção 6)

/// Os cantos da receita com o tipo dado (o resto igual).
fn com_tipo(cantos: &[Canto], tipo: TipoDeCanto) -> Vec<Canto> {
    cantos.iter().map(|c| Canto { tipo, ..*c }).collect()
}

/// Põe o tipo de todos os cantos do móvel, como uma edição só (um passo de desfazer).
fn pousar_canto(s: &mut Sessao, m: Id<Movel>, tipo: TipoDeCanto) {
    let novos = com_tipo(&cantos_de(s, m), tipo);
    s.editar_movel(m, EdicaoDoMovel::Cantos(novos)).unwrap();
}

fn roupeiro_em_l_inserido() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmL), &c)
        .unwrap();
    (s, m, c)
}

/// As prateleiras (regulável ou fixa) do trecho com recorte: as que o canto aberto virou de
/// prateleira de canto (seção 3.3 do motor).
fn prateleiras_com_recorte(s: &Sessao, m: Id<Movel>, trecho: u8) -> Vec<Id<modelo::Chapa>> {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| {
            c.chave().is_some_and(|k| k.trecho == trecho)
                && matches!(
                    c.papel,
                    modelo::Papel::PrateleiraRegulavel | modelo::Papel::PrateleiraFixa
                )
                && c.usinagens
                    .iter()
                    .any(|u| matches!(u, modelo::Usinagem::Recorte { .. }))
        })
        .map(|(id, _)| id)
        .collect()
}

/// Os trechos que têm reforço de canto (a peça do trecho que para).
fn trechos_com_reforco(s: &Sessao, m: Id<Movel>) -> Vec<u8> {
    let mut v: Vec<u8> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == modelo::Papel::ReforcoDeCanto)
        .filter_map(|(_, c)| c.chave().map(|k| k.trecho))
        .collect();
    v.sort_unstable();
    v
}

/// Tira os `Id(...)` de um texto de depuração: a geração dá id novo às ferragens aplicadas e às
/// chapas que voltam, e isso não é conteúdo.
fn sem_ids(texto: &str) -> String {
    let mut out = String::new();
    let mut resto = texto;
    while let Some(i) = resto.find("Id(") {
        out.push_str(&resto[..i]);
        resto = match resto[i..].find(')') {
            Some(f) => &resto[i + f + 1..],
            None => "",
        };
        out.push_str("Id");
    }
    out.push_str(resto);
    out
}

/// As chapas do móvel por chave, com o conteúdo sem id e sem número. O número da peça não é
/// reaproveitado (ver `Chapa::numero`): a lateral que o canto aberto tira e o cego devolve sai com
/// número novo, e isso é a regra, não um efeito do canto.
fn chapas_por_chave(s: &Sessao, m: Id<Movel>) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = s
        .projeto()
        .chapas_do_movel(m)
        .map(|(_, c)| {
            let c = modelo::Chapa {
                numero: 0,
                ..c.clone()
            };
            (format!("{:?}", c.chave()), sem_ids(&format!("{c:?}")))
        })
        .collect();
    v.sort();
    v
}

#[test]
fn cego_aberto_cego_no_l_e_no_u_e_o_desfazer_volta_as_chapas_bit_a_bit() {
    for (nome, (mut s, m, _c)) in [("L", roupeiro_em_l_inserido()), ("U", u_inserido())] {
        // Os roupeiros nascem abertos: a foto de fábrica é a de antes do primeiro passo.
        let fabrica = chapas_de(&s, m);
        pousar_canto(&mut s, m, TipoDeCanto::Cego);
        let cego = chapas_de(&s, m);
        let cego_por_chave = chapas_por_chave(&s, m);
        pousar_canto(&mut s, m, TipoDeCanto::Aberto);
        let aberto = chapas_de(&s, m);
        assert_ne!(aberto, cego, "{nome}: o aberto muda as chapas");
        pousar_canto(&mut s, m, TipoDeCanto::Cego);
        assert_eq!(
            chapas_por_chave(&s, m),
            cego_por_chave,
            "{nome}: cego → aberto → cego"
        );
        // Desfazer, três passos: volta ao aberto, depois ao cego, depois à fábrica. Aqui vale o
        // bit a bit, com ids e números.
        assert!(s.desfazer().is_some());
        assert_eq!(chapas_de(&s, m), aberto, "{nome}: desfazer 1");
        assert!(s.desfazer().is_some());
        assert_eq!(chapas_de(&s, m), cego, "{nome}: desfazer 2");
        assert!(s.desfazer().is_some());
        assert_eq!(chapas_de(&s, m), fabrica, "{nome}: desfazer 3");
    }
}

#[test]
fn balcao_em_l_cego_para_aberto_sai_fechado_com_pendencia_e_sem_erro() {
    // O balcão continua cego de fábrica, mas o painel pode pôr o canto aberto. O tampo dele são
    // travessas, e com elas o canto aberto não vale (a travessa de trás ficaria solta no canto):
    // o motor pede o canto fechado, com a pendência, e a verificação não acusa erro (antes, dava
    // CH020 e travava a exportação; F2c-1, revisão D1).
    let (mut s, m, _c) = l_inserido();
    pousar_canto(&mut s, m, TipoDeCanto::Aberto);
    let pendencias = pendencias_do_motor(&mut s, m);
    assert!(
        pendencias
            .iter()
            .any(|p| p
                .contains("canto aberto entre A e B: o trecho B tem travessas no lugar do tampo")),
        "{pendencias:?}"
    );
    let erros: Vec<_> = achados_de(&s, m)
        .into_iter()
        .filter(|a| a.nivel == chapas::verificacao::Nivel::Erro)
        .collect();
    assert!(erros.is_empty(), "{erros:#?}");
    // Cego de volta: sem pendência do canto.
    pousar_canto(&mut s, m, TipoDeCanto::Cego);
    let pendencias = pendencias_do_motor(&mut s, m);
    assert!(pendencias.is_empty(), "{pendencias:?}");
}

#[test]
fn ajuste_manual_na_prateleira_de_canto_do_trecho_que_passa_sobrevive_a_troca() {
    let (mut s, m, _c) = roupeiro_em_l_inserido();
    // A prateleira de canto de A (o que passa): a chave dela é a que o ajuste segue.
    let id = prateleiras_com_recorte(&s, m, 0)[0];
    let chave = s.projeto().obter(id).unwrap().chave().cloned().unwrap();
    let madeirado = s
        .projeto()
        .materiais()
        .iter()
        .find(|(_, x)| x.nome == "MDF Madeirado 18")
        .map(|(mid, _)| mid)
        .unwrap();
    s.selecionar_chapas(m, &[id], ModoSelecao::Substituir);
    s.trocar_material_da_peca(madeirado).unwrap();
    let material_da_chave = |s: &Sessao| {
        s.projeto()
            .chapas_do_movel(m)
            .find(|(_, c)| c.chave() == Some(&chave))
            .map(|(_, c)| c.material)
    };
    assert_eq!(material_da_chave(&s), Some(madeirado));
    pousar_canto(&mut s, m, TipoDeCanto::Cego);
    assert_eq!(material_da_chave(&s), Some(madeirado), "no cego");
    pousar_canto(&mut s, m, TipoDeCanto::Aberto);
    assert_eq!(material_da_chave(&s), Some(madeirado), "de volta ao aberto");
    // A parte cega de A tem 2 prateleiras no canto aberto (ponto de partida do roupeiro em L).
    assert_eq!(prateleiras_com_recorte(&s, m, 0).len(), 2);
}

#[test]
fn roupeiros_em_l_e_em_u_de_fabrica_nao_tem_pendencia_nem_achado() {
    for (nome, (mut s, m, _c)) in [("L", roupeiro_em_l_inserido()), ("U", u_inserido())] {
        let pendencias = pendencias_do_motor(&mut s, m);
        assert!(pendencias.is_empty(), "{nome}: {pendencias:?}");
        // A verificação inteira (o projeto só tem este móvel).
        let achados: Vec<String> = chapas::verificar(s.projeto())
            .iter()
            .map(|a| format!("{:?} {:?}: {}", a.nivel, a.codigo, a.mensagem))
            .collect();
        assert!(achados.is_empty(), "{nome}: {achados:?}");
    }
}

/// As medidas dos exemplos 1 e 2 da seção 3.4 e 3.5 do F2c-1 com a coluna de canto de 50 mm (o
/// motor sai com elas): a prateleira de canto (comprimento, largura, posição), os recortes no
/// sistema local e o reforço.
#[test]
fn prateleira_de_canto_e_reforco_saem_com_as_medidas_dos_exemplos_1_e_2() {
    // Exemplo 1 (L, A 1600 passa, B 1000 para): a prateleira de canto de A em X 983, com 598 de
    // comprimento. O vão do canto de B no ponto de partida é 473 (o vão de canto cresce até o vão
    // do resto, 1.1), e não mais 400. Com a coluna de 50 mm o braço de B anda 50 mm para a frente:
    // largura = yf de A (575,8) + 473 + 17 + 50 = 1115,8; Y = −(473 + 17 + 50) = −540.
    let (s, m, _c) = roupeiro_em_l_inserido();
    for id in prateleiras_com_recorte(&s, m, 0) {
        let c = s.projeto().obter(id).unwrap();
        assert_mm(c.comprimento.mm(), 598.0, "L: comprimento");
        assert_mm(c.largura.mm(), 1115.8, "L: largura");
        assert_mm(c.posicao.translacao[0], 983.0, "L: X");
        assert_mm(c.posicao.translacao[1], -540.0, "L: Y");
        let recortes = recortes_locais(c);
        assert_eq!(recortes.len(), 2, "L: dois recortes");
        // A altura do recorte (Y) vai de 0 até a frente da prateleira (20 mm de recuo), que está
        // 123 mm mais atrás que no ponto sem régua (560 em vez de 437): o vão de canto de B é 473
        // e a coluna de 50 mm empurra B e a aba para a frente.
        assert_eq!(
            recortes[0],
            [(0.0, 0.0), (118.0, 0.0), (118.0, 560.0), (0.0, 560.0)]
        );
        assert_eq!(
            recortes[1],
            [(592.8, 0.0), (598.0, 0.0), (598.0, 560.0), (592.8, 560.0)]
        );
    }
    let reforco = s
        .projeto()
        .chapas_do_movel(m)
        .find(|(_, c)| c.papel == modelo::Papel::ReforcoDeCanto)
        .map(|(_, c)| c.posicao.translacao)
        .unwrap();
    assert_mm(reforco[0], 1000.0, "L: reforço, X");
    // Exemplo 2 (U, B 1800 passa; A 1000 para à esquerda): a prateleira de canto em X 19, com os
    // recortes x ∈ [0, 5,2] e x ∈ [480, 598] (y de 0 a 560: o vão do canto de A é 473 no ponto de
    // partida, e a prateleira desce até Y = −540 com a coluna de 50 mm).
    let (s, m, _c) = u_inserido();
    let prateleira = prateleiras_com_recorte(&s, m, 1)
        .into_iter()
        .find(|id| {
            s.projeto()
                .obter(*id)
                .is_some_and(|c| (c.posicao.translacao[0] - 19.0).abs() < 0.05)
        })
        .expect("a prateleira de canto de B na ponta esquerda");
    let c = s.projeto().obter(prateleira).unwrap();
    assert_mm(c.comprimento.mm(), 598.0, "U: comprimento");
    assert_mm(c.posicao.translacao[1], -540.0, "U: Y");
    let recortes = recortes_locais(c);
    assert_eq!(recortes.len(), 2, "U: dois recortes");
    assert_eq!(
        recortes[0],
        [(0.0, 0.0), (5.2, 0.0), (5.2, 560.0), (0.0, 560.0)]
    );
    assert_eq!(
        recortes[1],
        [(480.0, 0.0), (598.0, 0.0), (598.0, 560.0), (480.0, 560.0)]
    );
}

/// Os contornos dos recortes da chapa, no sistema local (x, y) em mm, na ordem do contorno.
fn recortes_locais(c: &modelo::Chapa) -> Vec<[(f64, f64); 4]> {
    c.usinagens
        .iter()
        .filter_map(|u| match u {
            modelo::Usinagem::Recorte { contorno, .. } => {
                let v: Vec<(f64, f64)> = contorno.iter().map(|p| (p.x.mm(), p.y.mm())).collect();
                <[(f64, f64); 4]>::try_from(v).ok()
            }
            _ => None,
        })
        .collect()
}

fn assert_mm(obtido: f64, esperado: f64, qual: &str) {
    assert!(
        (obtido - esperado).abs() < 0.05,
        "{qual}: obtido {obtido} mm, esperado {esperado} mm"
    );
}

#[test]
fn prateleiras_de_canto_saem_com_recorte_e_o_que_para_tem_o_reforco() {
    // L: A (o que passa) tem as 4 prateleiras do canto com recorte; B (o que para) tem o reforço.
    let (s, m, _c) = roupeiro_em_l_inserido();
    assert_eq!(prateleiras_com_recorte(&s, m, 0).len(), 2);
    assert_eq!(prateleiras_com_recorte(&s, m, 1).len(), 0);
    assert_eq!(trechos_com_reforco(&s, m), vec![1]);
    // U: B (o que passa) tem as prateleiras das duas partes de canto com recorte (2 em cada, no
    // canto aberto); A e C, o reforço.
    let (s, m, _c) = u_inserido();
    assert_eq!(prateleiras_com_recorte(&s, m, 1).len(), 4);
    assert_eq!(trechos_com_reforco(&s, m), vec![0, 2]);
}

// ------------------------------------------------- vão de canto e portas do meio (ponto de partida)

/// As partes da divisão vertical do vão raiz do trecho, na ordem do móvel (vazio se não divide).
fn partes_de(t: &Trecho) -> &[Parte] {
    match &t.interior.conteudo {
        modelo::Conteudo::Dividido { partes, .. } => partes.as_slice(),
        modelo::Conteudo::Livre(_) => &[],
    }
}

/// As quantidades de prateleiras reguláveis dos itens de um vão livre, na ordem.
fn prateleiras_do_vao(v: &Vao) -> Vec<u8> {
    match &v.conteudo {
        modelo::Conteudo::Livre(itens) => itens
            .iter()
            .filter_map(|i| match i {
                Item::PrateleirasRegulaveis { quantidade, .. } => Some(*quantidade),
                _ => None,
            })
            .collect(),
        modelo::Conteudo::Dividido { .. } => Vec::new(),
    }
}

/// Se o vão é livre e vazio (a parte de canto).
fn vazio(v: &Vao) -> bool {
    matches!(&v.conteudo, modelo::Conteudo::Livre(itens) if itens.is_empty())
}

#[test]
fn roupeiro_em_l_de_fabrica_divide_o_meio_de_a_e_o_vao_de_canto_de_b_fica_igual_ao_do_resto() {
    let (s, m, _c) = roupeiro_em_l_inserido();
    let r = receita_de(&s, m);
    // B (o que para): vão de canto de 473 (metade de 1000 − 3·18, igual ao vão do resto) e um só
    // vão no resto, com 4 prateleiras e a frente.
    let b = partes_de(&r.trechos[1]);
    assert_eq!(b.len(), 2, "{b:?}");
    assert_eq!(b[0].tamanho, Tamanho::Fixo(Medida::de_decimos(4730)));
    assert!(vazio(&b[0].vao), "{:?}", b[0].vao);
    assert_eq!(b[1].tamanho, Tamanho::Proporcao(1));
    assert_eq!(prateleiras_do_vao(&b[1].vao), vec![4]);
    // A (o que passa): dois vãos no meio, cada um com porta única (esquerda, direita), nenhum par;
    // a parte cega do canto tem 2 prateleiras.
    let a = partes_de(&r.trechos[0]);
    assert_eq!(a.len(), 3, "{a:?}");
    assert_eq!(a[0].tamanho, Tamanho::Proporcao(1));
    assert_eq!(a[1].tamanho, Tamanho::Proporcao(1));
    assert_eq!(a[2].tamanho, Tamanho::Fixo(Medida::de_mm(600.0).unwrap()));
    assert_eq!(prateleiras_do_vao(&a[0].vao), vec![4]);
    assert_eq!(prateleiras_do_vao(&a[1].vao), vec![4]);
    assert_eq!(prateleiras_do_vao(&a[2].vao), vec![2]);
    let tipos: Vec<_> = r.trechos[0].frentes.iter().map(|f| f.tipo).collect();
    assert_eq!(
        tipos,
        vec![
            modelo::TipoFrente::Porta {
                lado: modelo::LadoPorta::Esquerda
            },
            modelo::TipoFrente::Porta {
                lado: modelo::LadoPorta::Direita
            },
        ]
    );
}

#[test]
fn roupeiro_em_u_de_fabrica_tem_vao_de_canto_473_em_a_e_c_e_cegas_de_b_com_2_prateleiras() {
    let (s, m, _c) = u_inserido();
    let r = receita_de(&s, m);
    // A (para na ponta esquerda de B): o meio e a parte de canto na ponta direita (a última).
    let a = partes_de(&r.trechos[0]);
    assert_eq!(a.len(), 2, "{a:?}");
    assert_eq!(a[0].tamanho, Tamanho::Proporcao(1));
    assert_eq!(a[1].tamanho, Tamanho::Fixo(Medida::de_decimos(4730)));
    assert!(vazio(&a[1].vao));
    // C (para na ponta direita de B): a parte de canto na ponta esquerda (a primeira).
    let c = partes_de(&r.trechos[2]);
    assert_eq!(c.len(), 2, "{c:?}");
    assert_eq!(c[0].tamanho, Tamanho::Fixo(Medida::de_decimos(4730)));
    assert!(vazio(&c[0].vao));
    assert_eq!(c[1].tamanho, Tamanho::Proporcao(1));
    // B (passa nos dois cantos): as cegas das pontas com 2 prateleiras e um só vão no meio.
    let b = partes_de(&r.trechos[1]);
    assert_eq!(b.len(), 3, "{b:?}");
    assert_eq!(b[0].tamanho, Tamanho::Fixo(Medida::de_mm(600.0).unwrap()));
    assert_eq!(prateleiras_do_vao(&b[0].vao), vec![2]);
    assert_eq!(b[1].tamanho, Tamanho::Proporcao(1));
    assert_eq!(prateleiras_do_vao(&b[1].vao), vec![4]);
    assert_eq!(b[2].tamanho, Tamanho::Fixo(Medida::de_mm(600.0).unwrap()));
    assert_eq!(prateleiras_do_vao(&b[2].vao), vec![2]);
}

#[test]
fn balcao_em_l_de_fabrica_segue_com_meio_unico_e_cega_com_uma_prateleira() {
    let (s, m, _c) = l_inserido();
    let r = receita_de(&s, m);
    // A: o meio único (sem divisão de portas, o balcão não divide) e a cega com 1 prateleira.
    let a = partes_de(&r.trechos[0]);
    assert_eq!(a.len(), 2, "{a:?}");
    assert_eq!(a[0].tamanho, Tamanho::Proporcao(1));
    assert_eq!(prateleiras_do_vao(&a[0].vao), vec![1]);
    // A cega tem a profundidade do balcão (560) e 1 prateleira.
    assert_eq!(a[1].tamanho, Tamanho::Fixo(Medida::de_mm(560.0).unwrap()));
    assert_eq!(prateleiras_do_vao(&a[1].vao), vec![1]);
    // B: um vão só, com a prateleira do balcão.
    assert!(partes_de(&r.trechos[1]).is_empty());
    assert_eq!(prateleiras_do_vao(&r.trechos[1].interior), vec![1]);
}

#[test]
fn roupeiro_em_l_com_b_de_600_deixa_o_vao_de_canto_no_minimo_de_400() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::RoupeiroEmL);
    p.larguras = [None, Some(Medida::de_mm(600.0).unwrap()), None];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let r = receita_de(&s, m);
    // Metade de (600 − 3·18) é 273: o mínimo de 400 vale.
    let b = partes_de(&r.trechos[1]);
    assert_eq!(b[0].tamanho, Tamanho::Fixo(Medida::de_decimos(4000)));
    assert!(vazio(&b[0].vao));
}

#[test]
fn portas_do_roupeiro_em_l_de_fabrica_diferem_no_maximo_40_mm_e_saem_sem_pendencia_nem_aviso() {
    let (mut s, m, _c) = roupeiro_em_l_inserido();
    // A porta é mais alta que larga: a menor dimensão da chapa é a largura da porta.
    let larguras: Vec<f64> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == modelo::Papel::Porta)
        .map(|(_, c)| c.comprimento.mm().min(c.largura.mm()))
        .collect();
    // Duas portas no A, a do meio do B e a porta própria da parte de canto do B.
    assert_eq!(larguras.len(), 4, "{larguras:?}");
    let maior = larguras.iter().copied().fold(f64::MIN, f64::max);
    let menor = larguras.iter().copied().fold(f64::MAX, f64::min);
    assert!(maior - menor <= 40.0, "portas de {menor} a {maior} mm");
    assert!(pendencias_do_motor(&mut s, m).is_empty());
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
}

/// As frentes de porta das partes proporcionais (o meio) do trecho, da esquerda para a direita.
fn lados_do_meio(r: &modelo::Receita, trecho: usize) -> Vec<modelo::LadoPorta> {
    let t = &r.trechos[trecho];
    partes_de(t)
        .iter()
        .filter(|p| p.tamanho == Tamanho::Proporcao(1))
        .map(|p| {
            let frente = t
                .frentes
                .iter()
                .find(|f| f.cobre.contains(&p.vao.no))
                .expect("a parte do meio tem frente");
            match frente.tipo {
                modelo::TipoFrente::Porta { lado } => lado,
                outro => panic!("parte do meio com {outro:?}"),
            }
        })
        .collect()
}

/// Os tipos das frentes do trecho.
fn tipos_das_frentes(r: &modelo::Receita, trecho: usize) -> Vec<modelo::TipoFrente> {
    r.trechos[trecho].frentes.iter().map(|f| f.tipo).collect()
}

#[test]
fn roupeiro_em_l_de_fabrica_virado_a_esquerda_tem_as_portas_do_meio_com_dobradica_nas_pontas() {
    use modelo::LadoPorta::{Direita, Esquerda};
    let (mut s, m, _c) = roupeiro_em_l_inserido();
    let original = receita_de(&s, m);
    assert_eq!(lados_do_meio(&original, 0), vec![Esquerda, Direita]);
    // Virado à esquerda: a parte cega vai para a esquerda e as duas portas do meio de A
    // continuam com as dobradiças nas pontas do vão (E à esquerda, D à direita).
    let r = s
        .editar_movel(
            m,
            EdicaoDoMovel::Cantos(com_viradas_trocadas(&cantos_de(&s, m))),
        )
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
    assert_eq!(
        lados_do_meio(&receita_de(&s, m), 0),
        vec![Esquerda, Direita]
    );
    // Ida e volta: a receita de fábrica volta igual.
    s.editar_movel(
        m,
        EdicaoDoMovel::Cantos(com_viradas_trocadas(&cantos_de(&s, m))),
    )
    .unwrap();
    assert_eq!(receita_de(&s, m), original);
}

#[test]
fn roupeiro_em_l_com_b_de_1300_virado_a_esquerda_espelha_as_portas_do_meio_de_b() {
    use modelo::LadoPorta::{Direita, Esquerda};
    // B para no canto aberto e tem o vão de canto e duas portas no resto (k = 3 portas, a última
    // do lado oposto ao canto): com a regra nova as duas do resto são D. Virar a virada espelha
    // o trecho (as partes se invertem e toda porta troca de lado): as duas do resto ficam E.
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::RoupeiroEmL);
    p.larguras = [None, Some(Medida::de_mm(1300.0).unwrap()), None];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let original = receita_de(&s, m);
    assert_eq!(lados_do_meio(&original, 1), vec![Direita, Direita]);
    let r = s
        .editar_movel(
            m,
            EdicaoDoMovel::Cantos(com_viradas_trocadas(&cantos_de(&s, m))),
        )
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(
        lados_do_meio(&receita_de(&s, m), 1),
        vec![Esquerda, Esquerda]
    );
    s.editar_movel(
        m,
        EdicaoDoMovel::Cantos(com_viradas_trocadas(&cantos_de(&s, m))),
    )
    .unwrap();
    assert_eq!(receita_de(&s, m), original);
}

#[test]
fn roupeiro_em_l_com_a_de_1850_tem_3_portas_no_meio_e_nenhum_par() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::RoupeiroEmL);
    p.larguras = [Some(Medida::de_mm(1850.0).unwrap()), None, None];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let r = receita_de(&s, m);
    assert_eq!(
        lados_do_meio(&r, 0).len(),
        3,
        "{:?}",
        tipos_das_frentes(&r, 0)
    );
    assert!(
        !tipos_das_frentes(&r, 0).contains(&modelo::TipoFrente::ParDePortas),
        "{:?}",
        tipos_das_frentes(&r, 0)
    );
    assert!(pendencias_do_motor(&mut s, m).is_empty());
}

#[test]
fn roupeiro_em_l_com_b_de_1300_tem_vao_de_canto_de_409_3_e_duas_portas_sem_par() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::RoupeiroEmL);
    p.larguras = [None, Some(Medida::de_mm(1300.0).unwrap()), None];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let r = receita_de(&s, m);
    // Três partes iguais (k = 3): o vão de canto e duas portas, de (1300 − 2·18 − 2·18)/3 mm.
    let b = partes_de(&r.trechos[1]);
    assert_eq!(b.len(), 3, "{b:?}");
    assert_eq!(b[0].tamanho, Tamanho::Fixo(Medida::de_decimos(4093)));
    assert!(vazio(&b[0].vao));
    assert_eq!(b[1].tamanho, Tamanho::Proporcao(1));
    assert_eq!(b[2].tamanho, Tamanho::Proporcao(1));
    assert!(
        !tipos_das_frentes(&r, 1).contains(&modelo::TipoFrente::ParDePortas),
        "{:?}",
        tipos_das_frentes(&r, 1)
    );
    assert!(pendencias_do_motor(&mut s, m).is_empty());
}

#[test]
fn roupeiro_em_u_com_a_e_c_de_1300_nao_tem_par_de_portas_em_nenhum_dos_dois() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::RoupeiroEmU);
    p.larguras = [
        Some(Medida::de_mm(1300.0).unwrap()),
        None,
        Some(Medida::de_mm(1300.0).unwrap()),
    ];
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    let r = receita_de(&s, m);
    for t in [0, 2] {
        assert!(
            !tipos_das_frentes(&r, t).contains(&modelo::TipoFrente::ParDePortas),
            "trecho {t}: {:?}",
            tipos_das_frentes(&r, t)
        );
    }
    assert!(pendencias_do_motor(&mut s, m).is_empty());
}

#[test]
fn b_do_roupeiro_em_l_de_494_1_a_1850_nunca_vira_par_de_portas() {
    // Varredura de B: de 494,1 mm (o menor aceito, 4941 décimos) até 1850 mm, de 25 em 25 mm.
    let c = catalogo();
    let mut larguras: Vec<i32> = (4941..=18500).step_by(250).collect();
    larguras.push(18500);
    for decimos in larguras {
        let mut s = Sessao::nova();
        let mut p = pedido(PontoDePartida::RoupeiroEmL);
        p.larguras = [None, Some(Medida::de_decimos(decimos)), None];
        let m = s.inserir_movel_de_partida(&p, &c).unwrap();
        let r = receita_de(&s, m);
        assert!(
            !tipos_das_frentes(&r, 1).contains(&modelo::TipoFrente::ParDePortas),
            "B de {decimos} décimos: {:?}",
            tipos_das_frentes(&r, 1)
        );
        let pendencias = pendencias_do_motor(&mut s, m);
        assert!(
            pendencias.is_empty(),
            "B de {decimos} décimos: {pendencias:?}"
        );
    }
}

#[test]
fn roupeiro_em_l_recusa_b_de_494_e_aceita_494_1_sem_pendencia() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let mut p = pedido(PontoDePartida::RoupeiroEmL);
    p.larguras = [None, Some(Medida::de_decimos(4940)), None];
    match s.inserir_movel_de_partida(&p, &c) {
        Err(ErroEdicao::Canto(frase)) => assert_eq!(
            frase,
            "a largura B precisa passar de 494 mm para caber o canto aberto"
        ),
        outro => panic!("devia recusar: {outro:?}"),
    }
    assert_eq!(*s.projeto(), antes);
    p.larguras[1] = Some(Medida::de_decimos(4941));
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    assert!(pendencias_do_motor(&mut s, m).is_empty());
}

// ---------- coluna de canto (F2c-1 com motor 8): casos 4 a 10 da seção 9 ----------

/// Faixas (X, Y, Z) no móvel de uma chapa, em mm.
fn faixas_no_movel(c: &modelo::Chapa) -> [(f64, f64); 3] {
    let caixa = chapas::geometria::caixa_envolvente(c).expect("geometria");
    [
        chapas::geometria::Eixo::X,
        chapas::geometria::Eixo::Y,
        chapas::geometria::Eixo::Z,
    ]
    .map(|e| {
        let (a, b) = caixa.faixa(e);
        (a.mm(), b.mm())
    })
}

/// As faixas no móvel das chapas de um papel do trecho `trecho`.
fn faixas_do_papel(
    s: &Sessao,
    m: Id<Movel>,
    trecho: u8,
    papel: modelo::Papel,
) -> Vec<[(f64, f64); 3]> {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| {
            c.chave()
                .is_some_and(|k| k.trecho == trecho && k.papel == papel)
        })
        .map(|(_, c)| faixas_no_movel(c))
        .collect()
}

/// A única chapa de um papel no trecho, com as faixas no móvel.
fn faixas_unica(s: &Sessao, m: Id<Movel>, trecho: u8, papel: modelo::Papel) -> [(f64, f64); 3] {
    let v = faixas_do_papel(s, m, trecho, papel.clone());
    assert_eq!(v.len(), 1, "{papel:?} do trecho {trecho}: {v:?}");
    v[0]
}

/// Confere um intervalo em mm (tolerância de 0,05 mm).
fn assert_par(obtido: (f64, f64), esperado: (f64, f64), qual: &str) {
    assert!(
        (obtido.0 - esperado.0).abs() < 0.05 && (obtido.1 - esperado.1).abs() < 0.05,
        "{qual}: obtido {obtido:?}, esperado {esperado:?}"
    );
}

/// Confere X e Y de uma chapa (a Z fica de fora).
fn assert_xy(obtido: [(f64, f64); 3], x: (f64, f64), y: (f64, f64), qual: &str) {
    assert_par(obtido[0], x, &format!("{qual} em X"));
    assert_par(obtido[1], y, &format!("{qual} em Y"));
}

/// O lado da dobradiça da porta do vão de canto do trecho (a porta de `Fixo`, na ponta do canto).
fn lado_do_vao_de_canto(r: &modelo::Receita, trecho: usize) -> modelo::LadoPorta {
    let t = &r.trechos[trecho];
    let no = partes_de(t)
        .iter()
        .find(|p| matches!(p.tamanho, Tamanho::Fixo(_)))
        .expect("vão de canto")
        .vao
        .no;
    let frente = t
        .frentes
        .iter()
        .find(|f| f.cobre.contains(&no))
        .expect("frente do vão de canto");
    match frente.tipo {
        modelo::TipoFrente::Porta { lado } => lado,
        ref outro => panic!("vão de canto com {outro:?}"),
    }
}

/// O roupeiro em L de fábrica com a régua de canto `regua` no padrão da empresa.
fn roupeiro_em_l_com_regua_da_empresa(regua: f64) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let mut padrao = s.padrao_da_empresa().clone();
    padrao.regua_de_canto = mm_medida(regua);
    s.definir_padrao_da_empresa(padrao);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmL), &c)
        .unwrap();
    (s, m)
}

/// Os cantos do móvel com a régua `regua` (a edição do painel).
fn com_regua_nos_cantos(s: &Sessao, m: Id<Movel>, regua: f64) -> Vec<Canto> {
    cantos_de(s, m)
        .into_iter()
        .map(|c| Canto {
            regua: mm_medida(regua),
            ..c
        })
        .collect()
}

#[test]
fn roupeiro_em_l_de_fabrica_com_coluna_de_50_tem_as_medidas_do_caso_4() {
    use modelo::LadoPorta::{Direita, Esquerda};
    // Caso 4: régua 50 (padrão), vão de canto de B com 473 mm.
    let (mut s, m, _c) = roupeiro_em_l_inserido();
    assert_xy(
        faixas_unica(&s, m, 1, modelo::Papel::Regua),
        (982.0, 1000.0),
        (-50.0, 0.0),
        "régua de B",
    );
    assert_par(
        faixas_unica(&s, m, 1, modelo::Papel::Regua)[2],
        (100.0, 2300.0),
        "régua de B em Z",
    );
    assert_xy(
        faixas_unica(&s, m, 1, modelo::Papel::ReforcoDeCanto),
        (1000.0, 1100.0),
        (-68.0, -50.0),
        "reforço de B",
    );
    assert!(faixas_do_papel(&s, m, 1, modelo::Papel::LateralEsquerda).is_empty());
    assert_par(
        faixas_unica(&s, m, 1, modelo::Papel::LateralDireita)[1],
        (-1050.0, -1032.0),
        "lateral da ponta de B, em Y",
    );
    // As duas portas de B: a do canto Y [−548,5, −51,5] e a do meio Y [−1048,5, −551,5].
    let mut portas: Vec<(f64, f64)> = faixas_do_papel(&s, m, 1, modelo::Papel::Porta)
        .iter()
        .map(|f| f[1])
        .collect();
    portas.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(portas.len(), 2, "{portas:?}");
    assert_par(portas[0], (-1048.5, -551.5), "porta do meio de B");
    assert_par(portas[1], (-548.5, -51.5), "porta do canto de B");
    // Prateleira de canto de A: X [983, 1581], Y [−540, 575,8].
    for id in prateleiras_com_recorte(&s, m, 0) {
        let c = s.projeto().obter(id).unwrap();
        assert_xy(
            faixas_no_movel(c),
            (983.0, 1581.0),
            (-540.0, 575.8),
            "prateleira de canto",
        );
    }
    let r = receita_de(&s, m);
    assert_eq!(lado_do_vao_de_canto(&r, 1), Esquerda, "canto de B");
    assert_eq!(lados_do_meio(&r, 1), vec![Direita], "meio de B");
    assert!(pendencias_do_motor(&mut s, m).is_empty());
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
}

#[test]
fn roupeiro_em_l_virado_a_esquerda_com_coluna_tem_as_medidas_do_caso_5() {
    use modelo::LadoPorta::{Direita, Esquerda};
    let (mut s, m, _c) = roupeiro_em_l_inserido();
    let original = receita_de(&s, m);
    let r = s
        .editar_movel(
            m,
            EdicaoDoMovel::Cantos(com_viradas_trocadas(&cantos_de(&s, m))),
        )
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_xy(
        faixas_unica(&s, m, 1, modelo::Papel::Regua),
        (600.0, 618.0),
        (-50.0, 0.0),
        "régua de B",
    );
    assert_xy(
        faixas_unica(&s, m, 1, modelo::Papel::ReforcoDeCanto),
        (500.0, 600.0),
        (-68.0, -50.0),
        "reforço de B",
    );
    for id in prateleiras_com_recorte(&s, m, 0) {
        let c = s.projeto().obter(id).unwrap();
        assert_xy(
            faixas_no_movel(c),
            (19.0, 617.0),
            (-540.0, 575.8),
            "prateleira de canto",
        );
        let recortes = recortes_locais(c);
        assert_eq!(recortes.len(), 2, "dois recortes");
        assert_eq!(
            recortes[0],
            [(0.0, 0.0), (5.2, 0.0), (5.2, 560.0), (0.0, 560.0)]
        );
        assert_eq!(
            recortes[1],
            [(480.0, 0.0), (598.0, 0.0), (598.0, 560.0), (480.0, 560.0)]
        );
    }
    // B tem as partes [meio, canto]: o meio à esquerda, o vão de canto à direita.
    let rv = receita_de(&s, m);
    assert_eq!(lados_do_meio(&rv, 1), vec![Esquerda], "meio de B");
    assert_eq!(lado_do_vao_de_canto(&rv, 1), Direita, "canto de B");
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
    // Virar de novo: a receita é a de fábrica.
    s.editar_movel(
        m,
        EdicaoDoMovel::Cantos(com_viradas_trocadas(&cantos_de(&s, m))),
    )
    .unwrap();
    assert_eq!(receita_de(&s, m), original);
}

#[test]
fn roupeiro_em_u_de_fabrica_com_coluna_nos_dois_cantos_tem_as_medidas_do_caso_6() {
    use modelo::LadoPorta::{Direita, Esquerda};
    let (mut s, m, _c) = u_inserido();
    assert_xy(
        faixas_unica(&s, m, 0, modelo::Papel::Regua),
        (600.0, 618.0),
        (-50.0, 0.0),
        "régua de A",
    );
    assert_xy(
        faixas_unica(&s, m, 2, modelo::Papel::Regua),
        (1182.0, 1200.0),
        (-50.0, 0.0),
        "régua de C",
    );
    assert_xy(
        faixas_unica(&s, m, 0, modelo::Papel::ReforcoDeCanto),
        (500.0, 600.0),
        (-68.0, -50.0),
        "reforço de A",
    );
    assert_xy(
        faixas_unica(&s, m, 2, modelo::Papel::ReforcoDeCanto),
        (1200.0, 1300.0),
        (-68.0, -50.0),
        "reforço de C",
    );
    // Prateleiras de canto de B: duas em cada ponta, X [19, 617] e X [1183, 1781].
    let mut xs = Vec::new();
    for id in prateleiras_com_recorte(&s, m, 1) {
        let c = s.projeto().obter(id).unwrap();
        let [x, y, _] = faixas_no_movel(c);
        assert_par(y, (-540.0, 575.8), "prateleira de canto de B, em Y");
        xs.push(x.0.round() as i64);
    }
    xs.sort_unstable();
    assert_eq!(xs, vec![19, 19, 1183, 1183], "{xs:?}");
    let r = receita_de(&s, m);
    // A [meio E, canto D]; C [canto E, meio D].
    assert_eq!(lados_do_meio(&r, 0), vec![Esquerda], "meio de A");
    assert_eq!(lado_do_vao_de_canto(&r, 0), Direita, "canto de A");
    assert_eq!(lado_do_vao_de_canto(&r, 2), Esquerda, "canto de C");
    assert_eq!(lados_do_meio(&r, 2), vec![Direita], "meio de C");
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
    let pendencias = pendencias_do_motor(&mut s, m);
    assert!(pendencias.is_empty(), "{pendencias:?}");
}

#[test]
fn regua_zero_pelo_painel_no_roupeiro_em_l_tira_a_coluna_caso_7() {
    use modelo::LadoPorta::Esquerda;
    let (mut s, m, _c) = roupeiro_em_l_inserido();
    let r = s
        .editar_movel(m, EdicaoDoMovel::Cantos(com_regua_nos_cantos(&s, m, 0.0)))
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert!(reguas_do_movel(&s, m).is_empty());
    assert_xy(
        faixas_unica(&s, m, 1, modelo::Papel::ReforcoDeCanto),
        (1000.0, 1100.0),
        (-18.0, 0.0),
        "reforço sem folga",
    );
    let mut portas: Vec<(f64, f64)> = faixas_do_papel(&s, m, 1, modelo::Papel::Porta)
        .iter()
        .map(|f| f[1])
        .collect();
    portas.sort_by(|a, b| b.1.total_cmp(&a.1));
    assert_par(portas[0], (-498.5, -1.5), "porta do canto de B");
    // A prateleira de canto desce até −490 e os recortes vão até y = 510.
    for id in prateleiras_com_recorte(&s, m, 0) {
        let c = s.projeto().obter(id).unwrap();
        assert_par(
            faixas_no_movel(c)[1],
            (-490.0, 575.8),
            "prateleira de canto, em Y",
        );
        let recortes = recortes_locais(c);
        assert_eq!(recortes[0][2].1, 510.0, "recorte até y = 510");
    }
    // Os lados das portas não mudam com a edição.
    assert_eq!(lado_do_vao_de_canto(&receita_de(&s, m), 1), Esquerda);
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
}

#[test]
fn regua_300_no_roupeiro_em_l_tem_as_medidas_do_caso_8_e_301_e_recusada() {
    let (mut s, m, _c) = roupeiro_em_l_inserido();
    s.editar_movel(m, EdicaoDoMovel::Cantos(com_regua_nos_cantos(&s, m, 300.0)))
        .unwrap();
    assert_xy(
        faixas_unica(&s, m, 1, modelo::Papel::Regua),
        (982.0, 1000.0),
        (-300.0, 0.0),
        "régua de 300",
    );
    assert_xy(
        faixas_unica(&s, m, 1, modelo::Papel::ReforcoDeCanto),
        (1000.0, 1100.0),
        (-318.0, -300.0),
        "reforço com régua de 300",
    );
    let mut portas: Vec<(f64, f64)> = faixas_do_papel(&s, m, 1, modelo::Papel::Porta)
        .iter()
        .map(|f| f[1])
        .collect();
    portas.sort_by(|a, b| b.1.total_cmp(&a.1));
    assert_par(
        portas[0],
        (-798.5, -301.5),
        "porta do canto com régua de 300",
    );
    for id in prateleiras_com_recorte(&s, m, 0) {
        let c = s.projeto().obter(id).unwrap();
        assert_par(
            faixas_no_movel(c)[1],
            (-790.0, 575.8),
            "prateleira de canto, em Y",
        );
        assert_eq!(recortes_locais(c)[0][2].1, 810.0, "recorte até y = 810");
    }
    assert!(pendencias_do_motor(&mut s, m).is_empty());
    assert!(achados_de(&s, m).is_empty(), "{:?}", achados_de(&s, m));
    // 301 mm: recusado com a frase da faixa.
    let msg = recusa(s.editar_movel(m, EdicaoDoMovel::Cantos(com_regua_nos_cantos(&s, m, 301.0))));
    assert!(msg.contains("entre 0 e 300 mm"), "{msg}");
}

#[test]
fn regra_de_fabrica_so_muda_os_lados_com_coluna_de_23_mm_caso_10() {
    use modelo::LadoPorta::{Direita, Esquerda};
    // Régua 0 e 20 (menor que espessura da frente + 5 = 23): os lados de hoje, sem coluna de 23.
    for regua in [0.0, 20.0] {
        let (mut s, m) = roupeiro_em_l_com_regua_da_empresa(regua);
        let r = receita_de(&s, m);
        assert_eq!(
            lado_do_vao_de_canto(&r, 1),
            Direita,
            "canto de B, régua {regua}"
        );
        assert_eq!(
            lados_do_meio(&r, 1),
            vec![Esquerda],
            "meio de B, régua {regua}"
        );
        assert!(pendencias_do_motor(&mut s, m).is_empty(), "régua {regua}");
    }
    let (s, m) = roupeiro_em_l_com_regua_da_empresa(0.0);
    assert!(reguas_do_movel(&s, m).is_empty(), "régua 0 não gera peça");
    // Régua 23: os lados novos.
    let (s, m) = roupeiro_em_l_com_regua_da_empresa(23.0);
    let r = receita_de(&s, m);
    assert_eq!(
        lado_do_vao_de_canto(&r, 1),
        Esquerda,
        "canto de B, régua 23"
    );
    assert_eq!(lados_do_meio(&r, 1), vec![Direita], "meio de B, régua 23");
}

/// Um retângulo no plano do móvel (X e Y), em mm.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Retangulo {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}

/// Se dois retângulos se cruzam (encostar não conta; tolerância de 0,05 mm).
fn sobrepoe(a: Retangulo, b: Retangulo) -> bool {
    const FOLGA: f64 = 0.05;
    a.x0 < b.x1 - FOLGA && b.x0 < a.x1 - FOLGA && a.y0 < b.y1 - FOLGA && b.y0 < a.y1 - FOLGA
}

/// As portas e a régua fechadas do móvel, no plano (X, Y).
fn fechadas_do_movel(s: &Sessao, m: Id<Movel>) -> Vec<Retangulo> {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| matches!(c.papel, modelo::Papel::Porta | modelo::Papel::Regua))
        .map(|(_, c)| {
            let f = faixas_no_movel(c);
            Retangulo {
                x0: f[0].0,
                x1: f[0].1,
                y0: f[1].0,
                y1: f[1].1,
            }
        })
        .collect()
}

/// A única porta fechada com `x0` e `y0` dados.
fn porta_em(fechadas: &[Retangulo], x0: f64, y0: f64) -> Retangulo {
    let achadas: Vec<Retangulo> = fechadas
        .iter()
        .copied()
        .filter(|r| (r.x0 - x0).abs() < 0.05 && (r.y0 - y0).abs() < 0.05)
        .collect();
    assert_eq!(achadas.len(), 1, "porta em ({x0}, {y0}): {achadas:?}");
    achadas[0]
}

/// Espessura da frente (mm) da seção 5.
const ESPESSURA_DA_FRENTE: f64 = 18.0;

/// A porta de P (passa) aberta a 90°, com a dobradiça na borda `x1` (lado `Direita`) ou `x0`
/// (lado `Esquerda`) e a folga de 3 mm: ela desce em Y a partir da face da frente de P.
fn aberta_de_p(p: Retangulo, dobradica_em_x1: bool) -> Retangulo {
    let comprimento = p.x1 - p.x0;
    let (x0, x1) = if dobradica_em_x1 {
        (p.x1 - ESPESSURA_DA_FRENTE - 3.0, p.x1 + 3.0)
    } else {
        (p.x0 - 3.0, p.x0 + ESPESSURA_DA_FRENTE + 3.0)
    };
    Retangulo {
        x0,
        x1,
        y0: p.y0 - comprimento,
        y1: p.y0,
    }
}

/// A porta do canto de S aberta a 90°: a dobradiça na ponta da frente de P (Y = `y1`), e a porta
/// sai para o lado oposto ao corpo de S (`corpo_a_direita`: o corpo está em X maior).
fn aberta_de_s(s: Retangulo, corpo_a_direita: bool) -> Retangulo {
    let comprimento = s.y1 - s.y0;
    let (x0, x1) = if corpo_a_direita {
        (s.x0 - comprimento, s.x0)
    } else {
        (s.x1, s.x1 + comprimento)
    };
    Retangulo {
        x0,
        x1,
        y0: s.y1 - ESPESSURA_DA_FRENTE - 3.0,
        y1: s.y1 + 3.0,
    }
}

#[test]
fn portas_do_canto_abrem_sem_bater_no_l_e_no_u_caso_9() {
    use modelo::LadoPorta::{Direita, Esquerda};
    // L: a porta de A junto do canto (X ∈ [492,5, 971,5], dobradiça em 971,5) e a do canto de B
    // (Y ∈ [−548,5, −51,5]).
    let (s, m, _c) = roupeiro_em_l_inserido();
    let r = receita_de(&s, m);
    assert_eq!(
        lados_do_meio(&r, 0).last(),
        Some(&Direita),
        "dobradiça de A junto do canto"
    );
    let fechadas = fechadas_do_movel(&s, m);
    let p = porta_em(&fechadas, 492.5, -18.0);
    let sp = porta_em(&fechadas, 982.0, -548.5);
    let ap = aberta_de_p(p, true);
    let asp = aberta_de_s(sp, true);
    assert_par((ap.x0, ap.x1), (950.5, 974.5), "porta de A aberta, em X");
    assert_par((ap.y0, ap.y1), (-497.0, -18.0), "porta de A aberta, em Y");
    assert_par(
        (asp.x0, asp.x1),
        (485.0, 982.0),
        "porta do canto de B aberta, em X",
    );
    assert_par(
        (asp.y0, asp.y1),
        (-72.5, -48.5),
        "porta do canto de B aberta, em Y",
    );
    assert_mm(p.y0 - asp.y1, 30.5, "folga em Y entre as portas");
    assert_mm(sp.x0 - ap.x1, 7.5, "folga em X até a coluna");
    for c in fechadas.iter().filter(|c| **c != p) {
        assert!(!sobrepoe(ap, *c), "porta de A aberta cruza {c:?}");
    }
    for c in fechadas.iter().filter(|c| **c != sp) {
        assert!(!sobrepoe(asp, *c), "porta do canto de B aberta cruza {c:?}");
    }

    // U: a porta de B (dobradiça à esquerda, X ∈ [628,5; 1171,5]) e as portas dos cantos de A
    // (X ∈ [600, 618]) e de C (X ∈ [1182, 1200]), com Y ∈ [−548,5; −51,5].
    let (s, m, _c) = u_inserido();
    let r = receita_de(&s, m);
    assert_eq!(
        lados_do_meio(&r, 1),
        vec![Esquerda],
        "dobradiça de B junto do canto 0"
    );
    let fechadas = fechadas_do_movel(&s, m);
    let pb = porta_em(&fechadas, 628.5, -18.0);
    let sa = porta_em(&fechadas, 600.0, -548.5);
    let sc = porta_em(&fechadas, 1182.0, -548.5);
    let ab = aberta_de_p(pb, false);
    let asa = aberta_de_s(sa, false);
    let asc = aberta_de_s(sc, true);
    // Canto 0: a porta de B abre para a frente e fica 7,5 mm da coluna de A (X ≤ 618).
    let coluna_a = fechadas
        .iter()
        .copied()
        .find(|r| (r.x0 - 600.0).abs() < 0.05 && (r.y0 + 50.0).abs() < 0.05)
        .expect("coluna de A");
    assert_mm(ab.x0 - coluna_a.x1, 7.5, "folga em X até a coluna de A");
    assert_par((ab.x0, ab.x1), (625.5, 649.5), "porta de B aberta, em X");
    assert_par((ab.y0, ab.y1), (-561.0, -18.0), "porta de B aberta, em Y");
    assert_par(
        (asa.x0, asa.x1),
        (618.0, 1115.0),
        "porta do canto de A aberta, em X",
    );
    assert_par(
        (asa.y0, asa.y1),
        (-72.5, -48.5),
        "porta do canto de A aberta, em Y",
    );
    assert_par(
        (asc.x0, asc.x1),
        (685.0, 1182.0),
        "porta do canto de C aberta, em X",
    );
    assert_mm(
        pb.y0 - asa.y1,
        30.5,
        "folga em Y entre a porta de A e a de B",
    );
    assert_mm(
        pb.y0 - asc.y1,
        30.5,
        "folga em Y entre a porta de C e a de B",
    );
    for c in fechadas.iter().filter(|c| **c != pb) {
        assert!(!sobrepoe(ab, *c), "porta de B aberta cruza {c:?}");
    }
    for c in fechadas.iter().filter(|c| **c != sa) {
        assert!(!sobrepoe(asa, *c), "porta do canto de A aberta cruza {c:?}");
    }
    for c in fechadas.iter().filter(|c| **c != sc) {
        assert!(!sobrepoe(asc, *c), "porta do canto de C aberta cruza {c:?}");
    }
}
