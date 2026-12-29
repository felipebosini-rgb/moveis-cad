//! O Esc da planta com a edição do móvel aberta (C2b): a edição continua aberta, sem pânico, e a
//! seleção do modelo é limpa. A montagem é a de `edicao_movel.rs`.

use catalogo::CatalogoDaEmpresa;
use editor::{Modificadores, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{Id, ItemFerragem, Material, Medida, Movel, RegraFuracao, TipoMaterial};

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
            item("PIS-80", RegraFuracao::pistao()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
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
        trilho: None,
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: None,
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

#[test]
fn esc_na_planta_com_a_edicao_do_movel_aberta_limpa_a_selecao_e_nao_fecha_a_edicao() {
    let (mut s, _m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    assert!(s.edicao_do_movel().is_some());
    let f = s.frontal_de_edicao().unwrap();
    s.clicar_na_elevacao(centro(&f.pecas[0]), 1.0, Modificadores::default());
    assert!(!s.selecao().e_vazia(), "antes do Esc há chapa selecionada");
    s.planta_com(|pl, mu| pl.tecla(mu, editor::planta::TeclaDeComando::Esc));
    // O Esc da planta limpa a seleção do modelo; a edição continua aberta.
    assert!(
        s.selecao().e_vazia(),
        "o Esc da planta limpa a seleção do modelo"
    );
    assert!(s.edicao_do_movel().is_some(), "a edição continua aberta");
}

fn centro(p: &cad2d::vistas::PecaNaFrontal) -> (f64, f64) {
    ((p.min.0 + p.max.0) / 2.0, (p.min.1 + p.max.1) / 2.0)
}
