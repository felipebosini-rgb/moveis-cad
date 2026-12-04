//! Ida e volta em JSON (grava, abre, compara) para todo tipo gravado.

mod comum;

use std::fmt::Debug;

use comum::*;
use modelo::*;
use serde::Serialize;
use serde::de::DeserializeOwned;

fn ida_e_volta<T: Serialize + DeserializeOwned + PartialEq + Debug>(valor: &T) {
    let json = serde_json::to_string_pretty(valor).unwrap();
    let lido: T = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}\n{json}"));
    assert_eq!(&lido, valor, "{json}");
    // Estável: gravar de novo dá o mesmo texto.
    assert_eq!(serde_json::to_string_pretty(&lido).unwrap(), json);
}

#[test]
fn projeto_completo() {
    let p = exemplo();
    for (nome, n) in [
        ("ambientes", p.ambientes().len()),
        ("paredes", p.paredes().len()),
        ("aberturas", p.aberturas().len()),
        ("moveis", p.moveis().len()),
        ("chapas", p.chapas().len()),
        ("ferragens", p.ferragens().len()),
        ("malhas", p.malhas().len()),
        ("materiais", p.materiais().len()),
        ("itens_ferragem", p.itens_ferragem().len()),
        ("desenhos", p.desenhos().len()),
        ("cenas", p.cenas().len()),
        ("etiquetas", p.etiquetas().len()),
        ("recursos", p.recursos().len()),
        ("avisos_aceitos", p.avisos_aceitos().len()),
    ] {
        assert!(n > 0, "tabela {nome} vazia no exemplo");
    }
    ida_e_volta(&p);
}

#[test]
fn tipos_do_projeto() {
    let p = exemplo();
    ida_e_volta(p.meta());
    ida_e_volta(&ambiente());
    ida_e_volta(&parede());
    ida_e_volta(&janela());
    ida_e_volta(&movel());
    ida_e_volta(&lateral());
    ida_e_volta(&porta());
    ida_e_volta(&nicho());
    ida_e_volta(&dobradica_aplicada());
    ida_e_volta(&objeto_malha());
    ida_e_volta(&cena());
    ida_e_volta(&etiqueta());
    ida_e_volta(&aviso());
    ida_e_volta(&fita());
    ida_e_volta(p.chapas());
    for (_, m) in p.materiais().iter() {
        ida_e_volta(m);
    }
    for (_, i) in p.itens_ferragem().iter() {
        ida_e_volta(i);
    }
    for (_, d) in p.desenhos().iter() {
        ida_e_volta(d);
    }
    for (_, r) in p.recursos().iter() {
        ida_e_volta(r);
    }
}

#[test]
fn receita_e_partes() {
    let r = receita();
    ida_e_volta(&r);
    ida_e_volta(&r.caixa);
    ida_e_volta(&r.interior);
    ida_e_volta(&r.frentes);
    ida_e_volta(&r.padrao);
    ida_e_volta(&PadraoConstrutivo::default());
    for a in ajustes() {
        ida_e_volta(&a);
        ida_e_volta(&a.alvo);
        ida_e_volta(&a.mudanca);
    }
}

#[test]
fn variantes_de_enums() {
    for t in [
        Tampo::Inteiro,
        Tampo::Travessas { largura: mm(80.0) },
        Tampo::Nenhum,
    ] {
        ida_e_volta(&t);
    }
    for b in [
        Base::Pes { altura: mm(100.0) },
        Base::Rodape {
            altura: mm(100.0),
            recuo: mm(50.0),
        },
        Base::Chao,
        Base::Suspenso,
    ] {
        ida_e_volta(&b);
    }
    for t in [
        TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        },
        TipoFrente::Porta {
            lado: LadoPorta::Direita,
        },
        TipoFrente::ParDePortas,
        TipoFrente::Basculante,
        TipoFrente::Fixa,
        TipoFrente::Aberto,
    ] {
        ida_e_volta(&t);
    }
    for s in [
        Sobreposicao::Total,
        Sobreposicao::Meia,
        Sobreposicao::Embutida,
    ] {
        ida_e_volta(&s);
    }
    for s in [Sentido::Vertical, Sentido::Horizontal] {
        ida_e_volta(&s);
    }
    for v in [Veio::Comprimento, Veio::Largura, Veio::Indiferente] {
        ida_e_volta(&v);
    }
    for f in Face::TODAS {
        ida_e_volta(&f);
    }
    for b in Borda::TODAS {
        ida_e_volta(&b);
    }
    for o in [
        OrigemUsinagem::Ferragem(id(1)),
        OrigemUsinagem::Receita,
        OrigemUsinagem::Manual,
    ] {
        ida_e_volta(&o);
    }
    let papeis = [
        Papel::LateralEsquerda,
        Papel::LateralDireita,
        Papel::Base,
        Papel::Tampo,
        Papel::TravessaFrontal,
        Papel::TravessaTraseira,
        Papel::Fundo,
        Papel::Divisoria,
        Papel::PrateleiraFixa,
        Papel::PrateleiraRegulavel,
        Papel::Porta,
        Papel::FrenteGaveta,
        Papel::FrenteFixa,
        Papel::LateralGaveta,
        Papel::ContrafrenteGaveta,
        Papel::TraseiraGaveta,
        Papel::FundoGaveta,
        Papel::Rodape,
        Papel::Tamponamento,
        Papel::Fechamento,
        Papel::Outro("Nicho".into()),
    ];
    for p in papeis {
        ida_e_volta(&Chave::nova(7, p.clone(), 3));
        ida_e_volta(&Origem::Gerada {
            chave: Chave::nova(1, p, 0),
        });
    }
    ida_e_volta(&Origem::<Chave>::Manual);
    ida_e_volta(&Origem::<ChaveFerragem>::Manual);
    for tipo in [
        TipoFerragem::Minifix,
        TipoFerragem::Cavilha,
        TipoFerragem::Parafuso,
        TipoFerragem::Dobradica,
        TipoFerragem::Corredica,
        TipoFerragem::Suporte,
        TipoFerragem::Puxador,
    ] {
        let juncao = ChaveFerragem::juncao(
            tipo,
            Chave::nova(0, Papel::LateralDireita, 0),
            Chave::nova(3, Papel::Outro("Nicho".into()), 1),
            2,
        );
        ida_e_volta(&juncao);
        ida_e_volta(&Origem::Gerada { chave: juncao });
        ida_e_volta(&Alvo::Ferragem(ChaveFerragem::de_uma_chapa(
            tipo,
            Chave::nova(2, Papel::Porta, 1),
            0,
        )));
    }
    for f in [Fundo::Sobreposto, PadraoConstrutivo::default().fundo] {
        ida_e_volta(&f);
    }
    for j in [
        JuncaoCaixa::MinifixCavilha,
        JuncaoCaixa::Cavilha,
        JuncaoCaixa::Parafuso,
    ] {
        ida_e_volta(&j);
    }
    for b in [
        BordasComFita::Nenhuma,
        BordasComFita::SoFrente,
        BordasComFita::TodasMenosTraseira,
        BordasComFita::Todas,
    ] {
        ida_e_volta(&b);
    }
    for t in [Tamanho::Fixo(mm(1.5)), Tamanho::Proporcao(3)] {
        ida_e_volta(&t);
    }
    for v in [Valor::Somar(mm(-2.0)), Valor::Fixar(mm(500.0))] {
        ida_e_volta(&v);
    }
    for c in [Campo::Comprimento, Campo::Largura] {
        ida_e_volta(&c);
    }
    for t in [
        TipoMaterial::Outro,
        fita().tipo,
        material_chapa("x", "x", 15.0).tipo,
    ] {
        ida_e_volta(&t);
    }
    for r in [
        RefObjeto::Chapa(id(1)),
        RefObjeto::Ferragem(id(2)),
        RefObjeto::Movel(id(3)),
    ] {
        ida_e_volta(&r);
    }
    for d in [
        DonoDesenho::Projeto,
        DonoDesenho::Ambiente { ambiente: id(1) },
    ] {
        ida_e_volta(&d);
    }
    for p in [
        Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        Projecao::Ortogonal { altura: 3000.0 },
    ] {
        ida_e_volta(&p);
    }
    for t in [TipoAbertura::Porta, TipoAbertura::Janela, TipoAbertura::Vao] {
        ida_e_volta(&t);
    }
    for l in [
        LadoReferencia::Esquerdo,
        LadoReferencia::Centro,
        LadoReferencia::Direito,
    ] {
        ida_e_volta(&l);
    }
    for e in [Eixo::X, Eixo::Y, Eixo::Z] {
        ida_e_volta(&e);
    }
    ida_e_volta(&Transformacao::rotacao_z(33.0).com_translacao(1.5, -2.0, 3.25));
    ida_e_volta(&Ponto3::novo(mm(1.0), mm(2.5), mm(-3.0)));
    ida_e_volta(&Dimensoes {
        comprimento: mm(1.0),
        largura: mm(2.0),
        espessura: mm(3.0),
    });
    ida_e_volta(&IdQualquer::de(id::<Chapa>(9)));
}

#[test]
fn registro_e_alteracoes() {
    let mut p = Projeto::novo("x");
    let ((), r1) = p
        .transacao("criar", |tx| {
            tx.alterar_meta(|m| m.cliente = Some("Ana".into()));
            tx.inserir_com_id(id(1), etiqueta())?;
            tx.inserir_com_id(id(COZINHA), ambiente())?;
            Ok(())
        })
        .unwrap();
    ida_e_volta(&r1);
    let ((), r2) = p
        .transacao("apagar", |tx| {
            tx.remover(id::<Etiqueta>(1))?;
            Ok(())
        })
        .unwrap();
    ida_e_volta(&r2);
    ida_e_volta(&r2.inverso());
    for a in &r1.alteracoes {
        ida_e_volta(a);
    }
}

#[test]
fn formato_do_json_legivel() {
    let v: serde_json::Value = serde_json::to_value(lateral()).unwrap();
    assert_eq!(v["comprimento"], serde_json::json!(720.0));
    assert_eq!(v["origem"]["tipo"], "gerada");
    assert_eq!(v["origem"]["chave"]["papel"]["tipo"], "lateral_esquerda");
    assert_eq!(v["usinagens"][0]["tipo"], "furo");
    assert_eq!(v["usinagens"][0]["face"], "principal");
    assert_eq!(v["usinagens"][0]["origem"]["tipo"], "ferragem");
    assert_eq!(
        v["usinagens"][0]["origem"]["valor"],
        "00000000-0000-0000-0000-000000000032"
    );
    assert_eq!(v["fitas"]["c1"], serde_json::Value::Null);

    // A chave da ferragem é estrutura própria, legível, sem texto codificado.
    let v = serde_json::to_value(dobradica_aplicada()).unwrap();
    assert_eq!(
        v["origem"],
        serde_json::json!({
            "tipo": "gerada",
            "chave": {
                "tipo": "dobradica",
                "chapas": {
                    "primeira": {"no": 0, "papel": {"tipo": "lateral_esquerda"}, "indice": 0},
                    "segunda": {"no": 5, "papel": {"tipo": "porta"}, "indice": 0}
                },
                "indice": 0
            }
        })
    );
    assert_eq!(v["comprimento_nominal"], serde_json::Value::Null);
    let puxador = ChaveFerragem::de_uma_chapa(TipoFerragem::Puxador, chave_porta(), 0);
    let v = serde_json::to_value(Alvo::Ferragem(puxador)).unwrap();
    assert_eq!(v["tipo"], "ferragem");
    assert_eq!(v["valor"]["tipo"], "puxador");
    assert_eq!(v["valor"]["chapas"]["segunda"], serde_json::Value::Null);

    let v = serde_json::to_value(aviso()).unwrap();
    assert_eq!(v["impressao"], (u64::MAX - 5).to_string());

    let v = serde_json::to_value(RegraFuracao::minifix()).unwrap();
    assert_eq!(v["modelo"], "minifix");
    assert_eq!(v["diametro_tambor"], serde_json::json!(15.0));

    let v = serde_json::to_value(exemplo()).unwrap();
    assert!(v["chapas"]["00000000-0000-0000-0000-00000000002a"].is_object());
    assert_eq!(v["meta"]["versao_formato"], 1);
}
