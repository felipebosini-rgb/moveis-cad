//! Os seis pontos de partida da onda 1 dos modelos em L (Aéreo em L, Balcão em L canto aberto,
//! Closet em L sem portas, Estante em L, Bancada de banheiro em L, Roupeiro em L de correr): cada
//! um sai sem pendência e sem achado da verificação, com o que a sua família pede (base, portas,
//! gavetas, fundo, canto), e as medidas digitadas valem. E o seletor por família: cada ponto tem
//! uma família só, e nenhuma família passa de 12 pontos.

use std::collections::BTreeSet;

use catalogo::CatalogoDaEmpresa;
use editor::{FamiliaDePartida, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Chapa, Conteudo, Fundo, Id, Item, ItemFerragem, Material, Medida, Movel, Papel, Receita,
    RegraFuracao, Sentido, Tamanho, Tampo, TipoDeCanto, TipoMaterial, Trecho, Usinagem, Vao,
};
use vista3d::ReferenciaObjeto;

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
        ligacao: None,
        ferragem_de_canto: None,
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

/// As chapas do móvel no trecho dado com o papel dado.
fn chapas_do_trecho(s: &Sessao, m: Id<Movel>, trecho: u8, papel: Papel) -> usize {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == papel && c.chave().is_some_and(|k| k.trecho == trecho))
        .count()
}

/// As prateleiras (regulável ou fixa) que o canto aberto virou de prateleira de canto em L: as
/// que têm recorte (seção 3.3 do motor, como em `cantos.rs`).
fn prateleiras_de_canto(s: &Sessao, m: Id<Movel>) -> Vec<Id<Chapa>> {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| {
            matches!(c.papel, Papel::PrateleiraRegulavel | Papel::PrateleiraFixa)
                && c.usinagens
                    .iter()
                    .any(|u| matches!(u, Usinagem::Recorte { .. }))
        })
        .map(|(id, _)| id)
        .collect()
}

/// O vão do meio do trecho: a parte `Proporcao` da raiz do interior; sem partes, a própria raiz.
fn meio_do_trecho(t: &Trecho) -> &Vao {
    match &t.interior.conteudo {
        Conteudo::Dividido { partes, .. } => {
            &partes
                .iter()
                .find(|p| matches!(p.tamanho, Tamanho::Proporcao(_)))
                .expect("o trecho tem meio")
                .vao
        }
        Conteudo::Livre(_) => &t.interior,
    }
}

/// Se o meio do trecho foi dividido em colunas. Com parte cega (`Fixo` na raiz), o meio é a parte
/// `Proporcao`; sem ela, o meio é a própria raiz (o trecho que para, depois da divisão).
fn meio_dividido(t: &Trecho) -> bool {
    let com_parte_fixa = matches!(&t.interior.conteudo,
        Conteudo::Dividido { partes, .. } if partes.iter().any(|p| matches!(p.tamanho, Tamanho::Fixo(_))));
    let meio = if com_parte_fixa {
        meio_do_trecho(t)
    } else {
        &t.interior
    };
    matches!(meio.conteudo, Conteudo::Dividido { .. })
}

/// Insere o ponto com as larguras dadas e devolve a sessão e o móvel (sem conferir nada).
fn inserido_com(partida: PontoDePartida, larguras: [Option<Medida>; 3]) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido_com(partida, larguras), &catalogo())
        .unwrap();
    (s, m)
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
fn balcao_em_l_canto_aberto_fecha_o_canto_com_o_tampo_inteiro_do_b() {
    let (s, m) = inserido(PontoDePartida::BalcaoEmLAberto);
    let r = receita_de(&s, m);
    assert_eq!(r.cantos[0].tipo, TipoDeCanto::Aberto);
    assert_eq!(r.trechos[1].caixa.tampo, Tampo::Inteiro);
    // O canto fica fechado pelo B: o reforço de canto entra no B, e a lateral do B do lado do
    // canto (a que encosta no A) não entra.
    assert_eq!(chapas_do_trecho(&s, m, 1, Papel::ReforcoDeCanto), 1);
    assert_eq!(chapas_do_trecho(&s, m, 1, Papel::LateralEsquerda), 0);
    assert_eq!(chapas_do_trecho(&s, m, 1, Papel::LateralDireita), 1);
}

#[test]
fn closet_tem_5_prateleiras_de_canto_em_l() {
    let (s, m) = inserido(PontoDePartida::ClosetEmL);
    assert_eq!(prateleiras_de_canto(&s, m).len(), 5);
}

#[test]
fn estante_gera_4_prateleiras_de_canto_em_l() {
    let (s, m) = inserido(PontoDePartida::EstanteEmL);
    assert_eq!(prateleiras_de_canto(&s, m).len(), 4);
}

#[test]
fn altura_da_caixa_e_a_total_menos_os_pes() {
    // A total pedida (2400, 1800, 800, 720 + 100 de pés, 2400) menos os 100 mm dos pés.
    let casos = [
        (PontoDePartida::ClosetEmL, 2300.0),
        (PontoDePartida::EstanteEmL, 1700.0),
        (PontoDePartida::BancadaBanheiroEmL, 700.0),
        (PontoDePartida::BalcaoEmLAberto, 720.0),
        (PontoDePartida::RoupeiroEmLDeCorrer, 2300.0),
    ];
    for (partida, altura) in casos {
        assert!(partida.tem_pes(), "{}", partida.nome());
        let (s, m) = inserido(partida);
        for t in receita_de(&s, m).trechos {
            assert_eq!(
                t.caixa.altura,
                Medida::de_mm(altura).unwrap(),
                "{}",
                partida.nome()
            );
        }
    }
    assert!(!PontoDePartida::AereoEmL.tem_pes());
}

#[test]
fn gaveteiro_do_closet_fica_embaixo_da_coluna_2_do_a() {
    let (s, m) = inserido(PontoDePartida::ClosetEmL);
    let r = receita_de(&s, m);
    let Conteudo::Dividido { partes, .. } = &meio_do_trecho(&r.trechos[0]).conteudo else {
        panic!("o meio do A é dividido em colunas");
    };
    // A coluna 1 é a de cabideiro (sem gaveteiro); a coluna 2 é a de gavetas: maleiro em cima,
    // prateleiras no meio e o gaveteiro na última parte, a de baixo.
    let Conteudo::Dividido {
        partes: coluna_2, ..
    } = &partes[1].vao.conteudo
    else {
        panic!("a coluna 2 do A é dividida");
    };
    assert_eq!(coluna_2.len(), 3);
    let tem_gaveteiro = |v: &Vao| {
        matches!(&v.conteudo, Conteudo::Livre(itens)
            if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })))
    };
    assert!(!tem_gaveteiro(&coluna_2[0].vao));
    assert!(!tem_gaveteiro(&coluna_2[1].vao));
    assert!(tem_gaveteiro(&coluna_2[2].vao));
    assert!(!tem_gaveteiro(&partes[0].vao));
}

#[test]
fn closet_b_tem_uma_coluna_so_de_cabideiro() {
    let (s, m) = inserido(PontoDePartida::ClosetEmL);
    let r = receita_de(&s, m);
    let meio = meio_do_trecho(&r.trechos[1]);
    let Conteudo::Dividido { sentido, partes } = &meio.conteudo else {
        panic!("o meio do B tem o maleiro e o resto");
    };
    assert_eq!(*sentido, Sentido::Horizontal);
    assert_eq!(partes.len(), 2);
    assert!(matches!(partes[0].tamanho, Tamanho::Fixo(_)));
    assert!(matches!(partes[1].tamanho, Tamanho::Proporcao(_)));
}

#[test]
fn roupeiro_em_l_de_correr_divide_o_meio_pelo_vao_livre() {
    // Vão livre do meio do A = largura − 2·18 − (600 da parte cega + 18 da divisória) = largura −
    // 654: divide acima de 1000 mm livres, ou seja, a partir de 1655 mm. B (sem parte cega) divide
    // acima de 1036 mm.
    for (a, dividido) in [
        (1600.0, false),
        (1654.0, false),
        (1655.0, true),
        (1800.0, true),
    ] {
        let (s, m) = inserido_com(
            PontoDePartida::RoupeiroEmLDeCorrer,
            [Some(mm(a)), None, None],
        );
        let r = receita_de(&s, m);
        assert_eq!(meio_dividido(&r.trechos[0]), dividido, "A de {a} mm");
    }
    for (b, dividido) in [(1000.0, false), (1200.0, true)] {
        let (s, m) = inserido_com(
            PontoDePartida::RoupeiroEmLDeCorrer,
            [None, Some(mm(b)), None],
        );
        let r = receita_de(&s, m);
        assert_eq!(meio_dividido(&r.trechos[1]), dividido, "B de {b} mm");
    }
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
    // Onda 3: o balcão e o aéreo de canto diagonal vão para Cozinha em L, e o roupeiro, para
    // Dormitório (25 pontos).
    assert_eq!(contagem, vec![7, 9, 6, 2, 1]);
}

#[test]
fn nomes_das_familias() {
    let nomes: Vec<&str> = FamiliaDePartida::TODAS.iter().map(|f| f.nome()).collect();
    assert_eq!(
        nomes,
        [
            "Cozinha",
            "Cozinha em L",
            "Dormitório",
            "Sala e escritório",
            "Banheiro"
        ]
    );
}

/// Achado 4 (d): as larguras digitadas saem sem pendência e sem achado, e aparecem nas chapas: a
/// base ou o tampo de cada trecho tem a largura digitada menos as duas laterais (36 mm).
#[test]
fn larguras_digitadas_saem_sem_pendencia_e_com_as_chapas_medidas() {
    let casos = [
        (PontoDePartida::AereoEmL, [1000.0, 600.0]),
        (PontoDePartida::RoupeiroEmLDeCorrer, [1500.0, 900.0]),
        (PontoDePartida::RoupeiroEmLDeCorrer, [1000.0, 700.0]),
    ];
    let c = catalogo();
    for (partida, [a, b]) in casos {
        let mut s = Sessao::nova();
        let (m, r) = s
            .inserir_movel_com_medidas(
                &pedido_com(partida, [Some(mm(a)), Some(mm(b)), None]),
                &c,
                [None; 2],
            )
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
        for (i, largura) in [a, b].into_iter().enumerate() {
            let medida_base = mm(largura - 36.0);
            let medidas: Vec<(Medida, Medida)> = s
                .projeto()
                .chapas_do_movel(m)
                .filter(|(_, ch)| {
                    matches!(ch.papel, Papel::Base | Papel::Tampo)
                        && ch.chave().is_some_and(|k| k.trecho == i as u8)
                })
                .map(|(_, ch)| (ch.comprimento, ch.largura))
                .collect();
            assert!(
                medidas
                    .iter()
                    .any(|(x, y)| *x == medida_base || *y == medida_base),
                "{} trecho {i}: {medidas:?} sem {medida_base:?}",
                partida.nome()
            );
        }
    }
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

/// As ferragens desenhadas em 3D dos móveis em L (trecho girado) saem da obra sem pânico e com a
/// geometria finita: dobradiça, corrediça e puxador no canto.
#[test]
fn ferragens_3d_dos_moveis_em_l_saem_finitas_sem_panico() {
    let em_l = [
        PontoDePartida::AereoEmL,
        PontoDePartida::BalcaoEmLAberto,
        PontoDePartida::ClosetEmL,
        PontoDePartida::RoupeiroEmLDeCorrer,
    ];
    for (i, partida) in em_l.into_iter().enumerate() {
        let (mut s, m) = inserido(partida);
        let cena = s.cena_da_obra();
        let desenhadas: Vec<_> = cena
            .objetos
            .iter()
            .filter(|o| {
                matches!(o.referencia, ReferenciaObjeto::FerragemDesenhada { movel, .. } if movel == m)
            })
            .collect();
        assert!(
            !desenhadas.is_empty(),
            "ponto {i}: o móvel em L tem ferragem desenhada"
        );
        for o in desenhadas {
            let finito = o
                .caixa
                .min
                .iter()
                .chain(o.caixa.max.iter())
                .all(|v| v.is_finite());
            assert!(finito, "ponto {i}: a caixa da ferragem é finita");
        }
    }
}
