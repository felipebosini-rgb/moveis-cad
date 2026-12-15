//! Bancada de um móvel em L gerado pelo motor (`PontoDePartida::BalcaoEmL`) (R5 da revisão do PR 136).
//!
//! As placas da bancada de cada trecho não podem se sobrepor no canto (uma termina na face da outra), e
//! o avanço frontal de cada trecho vai para a frente dele.
#![allow(dead_code)]

use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};

use modelo::{
    Ambiente, ItemFerragem, Material, Medida, Papel, Projeto, RegraFuracao, TipoMaterial,
};
use vista3d::{CenaVista, CenasImportadas, ReferenciaObjeto};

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
fn bancada_do_l_gerado_pelo_motor_nao_sobrepoe_no_canto() {
    let mut p = Projeto::novo("bancada L");
    p.transacao("amb", |tx| {
        tx.inserir(Ambiente {
            codigo: 0,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        Ok(())
    })
    .unwrap();
    let mut s = Sessao::com_projeto(p);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &catalogo())
        .unwrap();
    let mut p = s.projeto().clone();
    let material = p.chapas_do_movel(m).next().unwrap().1.material;
    p.transacao("bancada", |tx| {
        tx.alterar(m, |mv| {
            mv.bancada = Some(modelo::BancadaVisual {
                material,
                espessura_mm: 40.0,
                avanco_frontal_mm: 20.0,
            });
        })
    })
    .unwrap();
    let movel = p.obter(m).unwrap().clone();
    eprintln!("posição do móvel: {:?}", movel.posicao);
    // Caixa (no sistema do móvel) das chapas de cada trecho e das frentes de cada trecho.
    let mut caixas: std::collections::BTreeMap<u8, ([f64; 3], [f64; 3])> = Default::default();
    let mut frentes: std::collections::BTreeMap<u8, ([f64; 3], [f64; 3])> = Default::default();
    for (_, c) in p.chapas_do_movel(m) {
        let Some(k) = c.chave() else { continue };
        let cx = chapas::geometria::caixa_envolvente(c).unwrap();
        let (mn, mx) = (
            [cx.min[0].mm(), cx.min[1].mm(), cx.min[2].mm()],
            [cx.max[0].mm(), cx.max[1].mm(), cx.max[2].mm()],
        );
        let alvo = if matches!(
            c.papel,
            Papel::Porta | Papel::FrenteGaveta | Papel::FrenteFixa
        ) {
            &mut frentes
        } else {
            &mut caixas
        };
        let e = alvo
            .entry(k.trecho)
            .or_insert(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]));
        for i in 0..3 {
            e.0[i] = e.0[i].min(mn[i]);
            e.1[i] = e.1[i].max(mx[i]);
        }
    }
    eprintln!("caixas dos trechos (sem frentes): {caixas:?}");
    eprintln!("frentes dos trechos: {frentes:?}");
    let cena = CenaVista::montar(&p, &CenasImportadas::new());
    let bancadas: Vec<_> = cena
        .objetos
        .iter()
        .filter(|o| o.referencia == ReferenciaObjeto::Bancada { movel: m })
        .collect();
    let inv = movel.posicao.inversa();
    let locais: Vec<([f64; 3], [f64; 3])> = bancadas
        .iter()
        .map(|b| {
            let mut mn = [f64::INFINITY; 3];
            let mut mx = [f64::NEG_INFINITY; 3];
            for q in &b.malha.posicoes {
                let l = inv.aplicar(*q);
                for i in 0..3 {
                    mn[i] = mn[i].min(l[i]);
                    mx[i] = mx[i].max(l[i]);
                }
            }
            (mn, mx)
        })
        .collect();
    eprintln!("placas da bancada (sistema do móvel): {locais:?}");
    assert_eq!(locais.len(), 2, "uma placa por trecho do L");
    let (a, b) = (locais[0], locais[1]);
    // As placas não se sobrepõem no canto: uma termina na face da outra (sem volume comum).
    let ox = (a.1[0].min(b.1[0]) - a.0[0].max(b.0[0])).max(0.0);
    let oy = (a.1[1].min(b.1[1]) - a.0[1].max(b.0[1])).max(0.0);
    assert!(
        ox * oy < 1e-6,
        "placas sobrepostas no canto: {ox:.1} x {oy:.1} mm"
    );
    // O avanço de cada trecho vai para a frente dele: o trecho 2 tem a frente em -x (922 mm, com
    // 20 mm de avanço, 902 mm), e nenhuma placa passa da ponta dele (y = -1050 mm).
    assert!(
        locais.iter().any(|p| (p.0[0] - 902.0).abs() < 1e-6),
        "o avanço do 2º trecho deve ir para a frente, em -x: {locais:?}"
    );
    assert!(
        locais.iter().all(|p| p.0[1] >= -1050.0 - 1e-6),
        "o avanço do 2º trecho não pode ir para a ponta dele: {locais:?}"
    );
}
