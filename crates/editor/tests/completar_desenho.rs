//! Completar com o catálogo não apaga o provisório do desenho livre que ainda é usado. O passo que tira os provisórios
//! órfãos só leva os que nenhum móvel, nem objeto livre, cita. Medidas inventadas, em milímetros.

use std::collections::BTreeMap;

use catalogo::CatalogoDaEmpresa;
use chapas::IdsAleatorios;
use editor::{CampoDeCompletar, PedidoDeCompletar, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    CODIGO_A_DEFINIR, CODIGO_A_DEFINIR_DESENHO, Chapa, Fitas, ItemFerragem, Material, Medida,
    Movel, ObjetoLivre, Origem, Papel, RegraFuracao, TipoMaterial, Transformacao, Veio,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{caixa_em_mm, de_geometria, para_geometria};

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

fn pedido_de_balcao() -> PedidoDeInsercao {
    let partida = PontoDePartida::Balcao;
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

/// Um material do desenho livre sem par no catálogo: chapa de 18 mm com a marca do desenho.
fn material_do_desenho(nome: &str) -> Material {
    chapa(CODIGO_A_DEFINIR_DESENHO, nome, 18, false)
}

#[test]
fn completar_so_tira_o_provisorio_do_desenho_que_nenhum_objeto_cita() {
    // Balcão com a caixa provisória "A definir": é o móvel de receita que o completar vai preencher.
    let mut s = Sessao::nova();
    let c = catalogo();
    let balcao = s
        .inserir_movel_de_partida(&pedido_de_balcao(), &c)
        .expect("inserir o balcão");
    let mut p = s.projeto().clone();
    p.transacao("caixa provisória", |tx| {
        let provisorio = tx.inserir(chapa(CODIGO_A_DEFINIR, "A definir 18 mm", 18, false));
        tx.alterar(balcao, |m: &mut Movel| {
            if let Some(r) = m.receita.as_mut() {
                r.trechos[0].caixa.material_caixa = provisorio;
            }
        })
    })
    .expect("caixa provisória");
    chapas::recalcular_movel(&mut p, balcao, &mut IdsAleatorios).expect("recalcular");

    // Três materiais do desenho com a mesma marca: M1 vai na chapa de um móvel livre, M2 na pintura de um objeto
    // livre, e M3 não é citado por ninguém.
    let ambiente = p.obter(balcao).expect("balcão").ambiente;
    let ((m1, m2, m3, chapa_manual), _) = p
        .transacao("desenho livre", |tx| {
            let m1 = tx.inserir(material_do_desenho("Desenho 1"));
            let m2 = tx.inserir(material_do_desenho("Desenho 2"));
            let m3 = tx.inserir(material_do_desenho("Desenho 3"));
            let livre = tx.inserir(Movel {
                ambiente,
                nome: "Móvel livre".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 0,
                bancada: None,
            });
            let chapa_manual = tx.inserir(Chapa {
                movel: livre,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento: Medida::de_mm(800.0).expect("medida"),
                largura: Medida::de_mm(500.0).expect("medida"),
                espessura: Medida::de_mm(18.0).expect("medida"),
                material: m1,
                veio: Veio::Indiferente,
                fitas: Fitas::todas(None),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
                numero: 0,
            });
            Ok((m1, m2, m3, chapa_manual))
        })
        .expect("materiais e móvel livre");

    let mut m = de_geometria(&caixa_em_mm([800.0, 500.0, 18.0]).expect("caixa"))
        .expect("abre a caixa")
        .0;
    let faces: Vec<u32> = m.modelo().faces.keys().copied().collect();
    pintar(
        &mut m,
        &faces,
        Some(&Tinta::do_projeto(m2, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta o objeto livre");
    let geometria = para_geometria(&m).expect("geometria");
    p.transacao("objeto livre pintado", |tx| {
        tx.inserir(ObjetoLivre {
            ambiente,
            nome: "Caixa".into(),
            posicao: Transformacao::identidade(),
            geometria: geometria.clone(),
            etiquetas: Vec::new(),
        });
        Ok(())
    })
    .expect("objeto livre");

    // Completar o balcão com a caixa do catálogo: o provisório da caixa sai, o do desenho não.
    let mut s = Sessao::com_projeto(p);
    let pedido = PedidoDeCompletar {
        movel: balcao,
        escolhas: BTreeMap::from([(CampoDeCompletar::Caixa, "MDF-B18".to_string())]),
        outros: false,
    };
    s.completar_com_o_catalogo(&pedido, &c).expect("completar");

    let p = s.projeto();
    assert!(
        p.materiais().obter(m1).is_some(),
        "M1 continua: a chapa do móvel livre o usa"
    );
    assert!(
        p.materiais().obter(m2).is_some(),
        "M2 continua: a pintura do objeto livre o cita"
    );
    assert!(p.materiais().obter(m3).is_none(), "M3 ninguém cita: sai");
    assert_eq!(
        p.obter(chapa_manual).expect("chapa manual").material,
        m1,
        "a chapa manual continua com o mesmo material"
    );
}
