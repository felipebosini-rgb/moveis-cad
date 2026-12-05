//! Móvel livre: aplicar_ferragem entre chapas em L.

mod comum;

use chapas::geometria::{Aabb, ChapaNoEspaco};
use chapas::motor::orientacoes as ori;
use chapas::regras::ErroRegra;
use chapas::{ErroAplicacao, IdsSequenciais, aplicar_ferragem, aplicar_ferragem_no_projeto};
use comum::*;
use modelo::*;

fn chapa_em(
    movel: u128,
    x: (f64, f64),
    y: (f64, f64),
    z: (f64, f64),
    o: chapas::geometria::Orientacao,
) -> Chapa {
    let geo = ChapaNoEspaco::em_caixa(
        &Aabb::de_faixas((mm(x.0), mm(x.1)), (mm(y.0), mm(y.1)), (mm(z.0), mm(z.1))),
        o,
    );
    Chapa {
        numero: 0,
        movel: id(movel),
        nome: None,
        origem: Origem::Manual,
        papel: Papel::Outro("peça".into()),
        comprimento: geo.dimensoes.comprimento,
        largura: geo.dimensoes.largura,
        espessura: geo.dimensoes.espessura,
        material: id(MDF18),
        veio: Veio::Indiferente,
        fitas: Fitas::default(),
        usinagens: Vec::new(),
        posicao: geo.transformacao(),
        etiquetas: Vec::new(),
    }
}

/// Lateral 18 × 400 × 600 em pé e base 500 × 400 × 18 encostada nela.
fn lateral() -> Chapa {
    chapa_em(
        MOVEL,
        (0.0, 18.0),
        (0.0, 400.0),
        (0.0, 600.0),
        ori::LATERAL_ESQUERDA,
    )
}
fn base() -> Chapa {
    chapa_em(
        MOVEL,
        (18.0, 518.0),
        (0.0, 400.0),
        (0.0, 18.0),
        ori::DEITADA,
    )
}

fn furo(face: Face, x: f64, y: f64, d: f64, p: f64, f: Id<FerragemAplicada>) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(x),
        y: mm(y),
        diametro: mm(d),
        profundidade: mm(p),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Ferragem(f),
    }
}

#[test]
fn minifix_em_l_acerta_a_ordem() {
    let (l, b) = (lateral(), base());
    let (il, ib) = (id::<Chapa>(100), id::<Chapa>(101));
    let fid = id::<FerragemAplicada>(200);
    let item = &itens()
        .into_iter()
        .find(|(i, _)| *i == id(MINIFIX))
        .unwrap()
        .1;
    // A base vem primeiro: a ordem é trocada pela geometria (a lateral recebe o furo de face).
    let ap = aplicar_ferragem(
        fid,
        &[(ib, &b), (il, &l)],
        id(MINIFIX),
        item,
        mm(50.0),
        None,
    )
    .expect("aplicar");
    assert_eq!(ap.ferragem.chapas, vec![il, ib]);
    assert_eq!(ap.ferragem.origem, Origem::Manual);
    assert_eq!(ap.ferragem.movel, id(MOVEL));
    assert_eq!(
        ap.usinagens,
        vec![
            (il, vec![furo(Face::Principal, 591.0, 50.0, 5.0, 11.0, fid)]),
            (
                ib,
                vec![
                    furo(Face::L1, 50.0, 9.0, 8.0, 34.0, fid),
                    furo(Face::Principal, 34.0, 50.0, 15.0, 13.5, fid),
                ]
            ),
        ]
    );
    // A mesma resposta na ordem certa.
    let ap2 = aplicar_ferragem(
        fid,
        &[(il, &l), (ib, &b)],
        id(MINIFIX),
        item,
        mm(50.0),
        None,
    )
    .unwrap();
    assert_eq!(ap2, ap);
}

#[test]
fn erros_claros() {
    let l = lateral();
    let longe = chapa_em(
        MOVEL,
        (30.0, 530.0),
        (0.0, 400.0),
        (0.0, 18.0),
        ori::DEITADA,
    );
    let outro_movel = chapa_em(41, (18.0, 518.0), (0.0, 400.0), (0.0, 18.0), ori::DEITADA);
    let item = &itens()
        .into_iter()
        .find(|(i, _)| *i == id(MINIFIX))
        .unwrap()
        .1;
    let ap =
        |c: &[(Id<Chapa>, &Chapa)]| aplicar_ferragem(id(200), c, id(MINIFIX), item, mm(50.0), None);
    let e = ap(&[(id(1), &l), (id(2), &longe)]).unwrap_err();
    assert_eq!(e, ErroAplicacao::Regra(ErroRegra::SemContato));
    assert!(!e.to_string().is_empty());
    assert_eq!(
        ap(&[(id(1), &l), (id(2), &outro_movel)]).unwrap_err(),
        ErroAplicacao::ChapasDeMoveisDiferentes
    );
    assert_eq!(ap(&[]).unwrap_err(), ErroAplicacao::SemChapas);
}

#[test]
fn transacional_grava_e_desfaz() {
    let mut p = projeto_com(None);
    p.transacao("chapas", |tx| {
        tx.inserir_com_id(id::<Chapa>(100), lateral())?;
        tx.inserir_com_id(id::<Chapa>(101), base())
    })
    .unwrap();
    let antes = p.clone();
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    let (ap, reg) = aplicar_ferragem_no_projeto(
        &mut p,
        &[id(101), id(100)],
        id(CAVILHA),
        mm(82.0),
        None,
        &mut ids,
    )
    .expect("aplicar");
    assert_eq!(p.obter(ap.id), Some(&ap.ferragem));
    assert_eq!(ap.ferragem.chapas, vec![id(100), id(101)]);
    assert_eq!(p.obter(id::<Chapa>(100)).unwrap().usinagens.len(), 1);
    assert_eq!(p.obter(id::<Chapa>(101)).unwrap().usinagens.len(), 1);
    let mut h = Historico::novo(10);
    h.registrar(reg);
    h.desfazer(&mut p).unwrap();
    assert_eq!(p, antes);
    // Sem contato: nada é gravado.
    let e = aplicar_ferragem_no_projeto(&mut p, &[id(100)], id(CAVILHA), mm(82.0), None, &mut ids);
    assert!(matches!(
        e,
        Err(ErroAplicacao::Regra(ErroRegra::QuantidadeDeChapas { .. }))
    ));
    assert_eq!(p, antes);
    assert!(matches!(
        aplicar_ferragem_no_projeto(
            &mut p,
            &[id(100), id(101)],
            id(999),
            mm(82.0),
            None,
            &mut ids
        ),
        Err(ErroAplicacao::ItemInexistente(_))
    ));
}
