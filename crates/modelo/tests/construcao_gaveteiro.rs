//! Medidas de construção do gaveteiro (`ConstrucaoDoGaveteiro`): serde, "vazia não grava",
//! valores efetivos (o que falta vem do padrão do móvel) e validação.

mod comum;

use comum::*;
use modelo::*;

const FALTA: u128 = 999;

/// O `construcao` do primeiro gaveteiro do vão (descendo pelas divisões).
fn construcao_do_gaveteiro(v: &mut Vao) -> Option<&mut ConstrucaoDoGaveteiro> {
    match &mut v.conteudo {
        Conteudo::Livre(itens) => itens.iter_mut().find_map(|i| match i {
            Item::Gaveteiro { construcao, .. } => Some(construcao),
            _ => None,
        }),
        Conteudo::Dividido { partes, .. } => partes
            .iter_mut()
            .find_map(|p| construcao_do_gaveteiro(&mut p.vao)),
    }
}

fn com_construcao(c: ConstrucaoDoGaveteiro) -> Result<Projeto, Erro> {
    let mut p = exemplo();
    p.transacao("construção do gaveteiro", |tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            let r = m.receita.as_mut().expect("o balcão tem receita");
            *construcao_do_gaveteiro(&mut r.trechos[0].interior).expect("o balcão tem gaveteiro") =
                c;
        })
    })
    .map(|_| p)
}

fn tudo_sobrescrito() -> ConstrucaoDoGaveteiro {
    ConstrucaoDoGaveteiro {
        material_caixa: Some(id(MDF18)),
        material_fundo: Some(id(MDF6)),
        recuo_baixo: Some(mm(25.0)),
        recuo_cima: Some(mm(30.0)),
        folga_vao: Some(mm(6.0)),
        altura_minima: Some(mm(70.0)),
        folga_entre_frentes: Some(mm(4.0)),
        recuo_frontal: Some(mm(10.0)),
    }
}

#[test]
fn vazia_nao_grava_nada_no_json_do_item() {
    let p = exemplo();
    let texto = json(&p);
    assert!(!texto.contains("construcao"), "{texto}");
    // Um gaveteiro sem o campo (arquivo antigo) lê como vazio.
    let item = serde_json::json!({
        "tipo": "gaveteiro",
        "no": 3,
        "frentes": [{"tipo": "proporcao", "valor": 1}],
        "corredica": id::<ItemFerragem>(CORREDICA),
        "puxador": null
    });
    let lido: Item = serde_json::from_value(item.clone()).unwrap();
    let Item::Gaveteiro { construcao, .. } = &lido else {
        panic!("era gaveteiro")
    };
    assert!(construcao.vazia());
    assert_eq!(*construcao, ConstrucaoDoGaveteiro::default());
    // E grava de volta igual, sem o campo.
    assert_eq!(serde_json::to_value(&lido).unwrap(), item);
}

#[test]
fn so_o_que_foi_sobrescrito_e_gravado() {
    let c = ConstrucaoDoGaveteiro {
        recuo_frontal: Some(mm(12.5)),
        material_fundo: Some(id(MDF6)),
        ..Default::default()
    };
    assert!(!c.vazia());
    let v = serde_json::to_value(c).unwrap();
    let objeto = v.as_object().unwrap();
    assert_eq!(objeto.len(), 2, "{v}");
    assert_eq!(v["recuo_frontal"], 12.5);
    assert_eq!(v["material_fundo"], id::<Material>(MDF6).to_string());
    assert_eq!(
        serde_json::from_value::<ConstrucaoDoGaveteiro>(v).unwrap(),
        c
    );
    // Um objeto vazio também lê (todos os campos têm padrão).
    let vazio: ConstrucaoDoGaveteiro = serde_json::from_str("{}").unwrap();
    assert!(vazio.vazia());
}

#[test]
fn ida_e_volta_com_todas_as_sobrescritas() {
    let c = tudo_sobrescrito();
    let p = com_construcao(c).expect("sobrescritas válidas");
    let texto = serde_json::to_string_pretty(&p).unwrap();
    assert!(texto.contains("\"construcao\""));
    let relido: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(relido, p);
    assert_eq!(serde_json::to_string_pretty(&relido).unwrap(), texto);
}

#[test]
fn efetiva_usa_o_padrao_do_movel_e_os_materiais_do_trecho() {
    let p = exemplo();
    let (_, m) = p.moveis().iter().find(|(i, _)| *i == id(BALCAO)).unwrap();
    let r = m.receita.clone().unwrap();
    let caixa = &r.trechos[0].caixa;
    let vazia = ConstrucaoDoGaveteiro::default().efetiva(&r.padrao, caixa);
    assert_eq!(vazia.material_caixa, caixa.material_caixa);
    assert_eq!(vazia.material_fundo, caixa.material_fundo);
    assert_eq!(vazia.recuo_baixo, r.padrao.gaveta.recuo_baixo);
    assert_eq!(vazia.recuo_cima, r.padrao.gaveta.recuo_cima);
    assert_eq!(vazia.folga_vao, r.padrao.gaveta.folga_vao);
    assert_eq!(vazia.altura_minima, r.padrao.gaveta.altura_minima);
    assert_eq!(vazia.folga_entre_frentes, r.padrao.folgas.entre_gavetas);
    assert_eq!(vazia.recuo_frontal, Medida::ZERO);

    // Cada campo sobrescrito vale; os outros seguem no padrão.
    let parcial = ConstrucaoDoGaveteiro {
        recuo_cima: Some(mm(40.0)),
        recuo_frontal: Some(mm(8.0)),
        ..Default::default()
    };
    let e = parcial.efetiva(&r.padrao, caixa);
    assert_eq!(e.recuo_cima, mm(40.0));
    assert_eq!(e.recuo_frontal, mm(8.0));
    assert_eq!(e.recuo_baixo, r.padrao.gaveta.recuo_baixo);
    let tudo = tudo_sobrescrito().efetiva(&r.padrao, caixa);
    assert_eq!(tudo.material_caixa, id(MDF18));
    assert_eq!(tudo.material_fundo, id(MDF6));
    assert_eq!(tudo.recuo_baixo, mm(25.0));
    assert_eq!(tudo.recuo_cima, mm(30.0));
    assert_eq!(tudo.folga_vao, mm(6.0));
    assert_eq!(tudo.altura_minima, mm(70.0));
    assert_eq!(tudo.folga_entre_frentes, mm(4.0));
    assert_eq!(tudo.recuo_frontal, mm(10.0));
    // O padrão do móvel não é tocado pela conta.
    assert_eq!(r.padrao, m.receita.as_ref().unwrap().padrao);
}

#[test]
fn validacao_aceita_sobrescritas_dentro_dos_limites() {
    com_construcao(tudo_sobrescrito()).expect("válidas");
    // Zero vale nas folgas e recuos (só a altura mínima precisa ser maior que zero).
    com_construcao(ConstrucaoDoGaveteiro {
        recuo_baixo: Some(Medida::ZERO),
        recuo_cima: Some(Medida::ZERO),
        folga_vao: Some(Medida::ZERO),
        folga_entre_frentes: Some(Medida::ZERO),
        recuo_frontal: Some(Medida::ZERO),
        ..Default::default()
    })
    .expect("zero é válido");
    // No limite.
    com_construcao(ConstrucaoDoGaveteiro {
        recuo_frontal: Some(MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO),
        ..Default::default()
    })
    .expect("o limite vale");
}

#[test]
fn validacao_recusa_medida_negativa_pelo_campo() {
    type Muda = fn(&mut ConstrucaoDoGaveteiro, Medida);
    let casos: [(&str, Muda); 6] = [
        ("recuo_baixo", |c, m| c.recuo_baixo = Some(m)),
        ("recuo_cima", |c, m| c.recuo_cima = Some(m)),
        ("folga_vao", |c, m| c.folga_vao = Some(m)),
        ("altura_minima", |c, m| c.altura_minima = Some(m)),
        ("folga_entre_frentes", |c, m| {
            c.folga_entre_frentes = Some(m)
        }),
        ("recuo_frontal", |c, m| c.recuo_frontal = Some(m)),
    ];
    for (campo, muda) in casos {
        let mut c = ConstrucaoDoGaveteiro::default();
        muda(&mut c, mm(-1.0));
        let e = com_construcao(c).expect_err(campo);
        assert!(
            matches!(&e, Erro::MedidaNegativa { campo: f, .. } if f.ends_with(&format!("construcao.{campo}"))),
            "{campo}: {e}"
        );
        assert!(
            e.to_string().contains(&format!("construcao.{campo}")),
            "{e}"
        );
    }
}

#[test]
fn validacao_recusa_medida_acima_do_limite_e_altura_minima_zero() {
    let acima = MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO + Medida::de_um(1);
    let e = com_construcao(ConstrucaoDoGaveteiro {
        recuo_cima: Some(acima),
        ..Default::default()
    })
    .unwrap_err();
    assert!(
        matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo.ends_with("construcao.recuo_cima")),
        "{e}"
    );
    let e = com_construcao(ConstrucaoDoGaveteiro {
        altura_minima: Some(Medida::ZERO),
        ..Default::default()
    })
    .unwrap_err();
    assert!(
        matches!(&e, Erro::MedidaNaoPositiva { campo, .. } if campo.ends_with("construcao.altura_minima")),
        "{e}"
    );
}

#[test]
fn validacao_recusa_material_inexistente_ou_que_nao_e_chapa() {
    let e = com_construcao(ConstrucaoDoGaveteiro {
        material_caixa: Some(id(FALTA)),
        ..Default::default()
    })
    .unwrap_err();
    assert!(
        matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo.ends_with("construcao.material_caixa")),
        "{e}"
    );
    // Fita no lugar de chapa.
    let e = com_construcao(ConstrucaoDoGaveteiro {
        material_fundo: Some(id(FITA)),
        ..Default::default()
    })
    .unwrap_err();
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Chapa, .. } if campo.ends_with("construcao.material_fundo")),
        "{e}"
    );
}

#[test]
fn material_so_da_gaveta_nao_pode_ser_removido_do_projeto() {
    const LATERAL_DA_GAVETA: u128 = 0x7777;
    let mut p = exemplo();
    p.transacao("material novo", |tx| {
        tx.inserir_com_id(
            id(LATERAL_DA_GAVETA),
            material_chapa("MDF 12 da gaveta", "MDF-12", 12.0),
        )
        .map(drop)
    })
    .unwrap();
    p.transacao("gaveteiro com o material", |tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            let r = m.receita.as_mut().unwrap();
            construcao_do_gaveteiro(&mut r.trechos[0].interior)
                .unwrap()
                .material_caixa = Some(id(LATERAL_DA_GAVETA));
        })
    })
    .unwrap();
    let antes = json(&p);
    let e = p
        .transacao("remover", |tx| {
            tx.remover(id::<Material>(LATERAL_DA_GAVETA)).map(drop)
        })
        .expect_err("o material está em uso pela gaveta");
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo.ends_with("construcao.material_caixa")),
        "{e}"
    );
    assert_eq!(json(&p), antes);
}
