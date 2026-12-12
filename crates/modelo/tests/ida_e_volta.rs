//! Ida e volta em JSON (grava, abre, compara) para todo tipo gravado.

mod comum;

use std::fmt::Debug;

use comum::completo::exemplo_completo;
use comum::*;
use modelo::*;
use proptest::prelude::*;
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
    ida_e_volta(&exemplo_completo());
    let p = exemplo();
    for (nome, n) in [
        ("niveis", p.niveis().len()),
        ("ambientes", p.ambientes().len()),
        ("paredes", p.paredes().len()),
        ("aberturas", p.aberturas().len()),
        ("comodos", p.comodos().len()),
        ("pisos", p.pisos().len()),
        ("forros", p.forros().len()),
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
    ida_e_volta(&nivel());
    ida_e_volta(&ambiente());
    ida_e_volta(&comodo());
    ida_e_volta(&piso());
    ida_e_volta(&forro());
    ida_e_volta(&parede());
    ida_e_volta(&janela());
    ida_e_volta(&movel());
    ida_e_volta(&lateral());
    ida_e_volta(&porta());
    ida_e_volta(&nicho());
    ida_e_volta(&dobradica_aplicada());
    ida_e_volta(&objeto_malha());
    ida_e_volta(&objeto_malha_importado());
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
fn objetos_de_construcao_no_json() {
    for fase in [Fase::Existente, Fase::Demolir, Fase::Construir] {
        ida_e_volta(&fase);
    }
    assert_eq!(serde_json::to_value(Fase::Existente).unwrap(), "existente");
    assert_eq!(serde_json::to_value(Fase::Demolir).unwrap(), "demolir");
    assert_eq!(serde_json::to_value(Fase::Construir).unwrap(), "construir");

    // Contorno próprio de piso e forro, e pé-direito próprio do cômodo.
    let mut p = piso();
    p.contorno = Some(comodo().contorno);
    ida_e_volta(&p);
    let mut c = comodo();
    c.pe_direito = Some(2450.5);
    c.ambiente = None;
    ida_e_volta(&c);

    // Nada de área nem perímetro gravados: saem do contorno.
    let v = serde_json::to_value(comodo()).unwrap();
    let mut campos: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    campos.sort_unstable();
    assert_eq!(
        campos,
        [
            "ambiente",
            "contorno",
            "etiquetas",
            "nivel",
            "nome",
            "pe_direito"
        ]
    );
    assert_eq!(v["contorno"][1], serde_json::json!({"x": 3200.5, "y": 0.0}));
    assert_eq!(v["pe_direito"], serde_json::Value::Null);

    let v = serde_json::to_value(parede()).unwrap();
    assert_eq!(v["fase"], "existente");
    let v = serde_json::to_value(ambiente()).unwrap();
    assert_eq!(v["nivel"], "00000000-0000-0000-0000-000000000021");
    let v = serde_json::to_value(piso()).unwrap();
    assert_eq!(v["fase"], "construir");
    assert_eq!(v["contorno"], serde_json::Value::Null);
}

#[test]
fn receita_e_partes() {
    let r = receita();
    ida_e_volta(&r);
    ida_e_volta(&r.trechos);
    ida_e_volta(&r.trechos[0].caixa);
    ida_e_volta(&r.trechos[0].interior);
    ida_e_volta(&r.trechos[0].frentes);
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
        Base::Pes {
            altura: mm(100.0),
            recuo_rodape: mm(50.0),
        },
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
    for f in [
        Fundo::Sobreposto,
        Fundo::SemFundo,
        PadraoConstrutivo::default().fundo,
    ] {
        ida_e_volta(&f);
    }
    // A variante "sem fundo" (decisão F4) grava só a etiqueta, no estilo das outras.
    assert_eq!(
        serde_json::to_value(Fundo::SemFundo).unwrap(),
        serde_json::json!({"tipo": "sem_fundo"})
    );
    assert_eq!(
        serde_json::from_str::<Fundo>(r#"{"tipo":"sem_fundo"}"#).unwrap(),
        Fundo::SemFundo
    );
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
            tx.inserir_com_id(id(ETIQUETA), etiqueta())?;
            tx.inserir_com_id(id(500), etiqueta())?;
            tx.inserir_com_id(id(NIVEL), nivel())?;
            tx.inserir_com_id(id(COZINHA), ambiente())?;
            Ok(())
        })
        .unwrap();
    ida_e_volta(&r1);
    let ((), r2) = p
        .transacao("apagar", |tx| {
            tx.remover(id::<Etiqueta>(500))?;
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
    assert_eq!(v["meta"]["versao_formato"], modelo::VERSAO_FORMATO);
    assert_eq!(
        v["meta"]["codigos_externos"],
        serde_json::json!({"marcenaria_app": "PRJ-0001"})
    );

    // Parte do vão dividido: objeto com nome, não par.
    let v = serde_json::to_value(receita()).unwrap();
    let parte = &v["trechos"][0]["interior"]["conteudo"]["valor"]["partes"][0];
    assert_eq!(
        parte["tamanho"],
        serde_json::json!({"tipo": "fixo", "valor": 400.0})
    );
    assert_eq!(parte["vao"]["no"], 1);
    assert!(v["caixa"].is_null());
}

#[test]
fn chave_do_trecho_a_nao_grava_trecho_e_a_dos_outros_grava() {
    let a = Chave::nova(3, Papel::Porta, 1);
    let v = serde_json::to_value(&a).unwrap();
    assert!(v.get("trecho").is_none());
    assert_eq!(serde_json::from_value::<Chave>(v).unwrap(), a);
    // Chave de arquivo antigo (sem `trecho`) abre no trecho A.
    let antiga: Chave =
        serde_json::from_str(r#"{"no": 3, "papel": {"tipo": "porta"}, "indice": 1}"#).unwrap();
    assert_eq!(antiga, a);

    let b = Chave::no_trecho(1, 3, Papel::Porta, 1);
    let v = serde_json::to_value(&b).unwrap();
    assert_eq!(v["trecho"], 1);
    assert_eq!(serde_json::from_value::<Chave>(v).unwrap(), b);
    assert!(a < b);
    assert!(Chave::no_trecho(1, 0, Papel::Porta, 0) > Chave::no_trecho(0, 9, Papel::Porta, 0));
    assert_eq!(a.to_string(), "nó 3 / porta / 1");
    assert_eq!(b.to_string(), "trecho B / nó 3 / porta / 1");
}

#[test]
fn nomes_dos_trechos() {
    assert_eq!(nome_do_trecho(0), "A");
    assert_eq!(nome_do_trecho(1), "B");
    assert_eq!(nome_do_trecho(2), "C");
}

#[test]
fn escareado_ausente_vale_falso() {
    let json = r#"{"tipo": "furo", "face": "principal", "x": 1.0, "y": 2.0, "diametro": 5.0,
        "profundidade": 10.0, "passante": true, "origem": {"tipo": "manual"}}"#;
    let u: Usinagem = serde_json::from_str(json).unwrap();
    assert!(matches!(
        u,
        Usinagem::Furo {
            escareado: false,
            passante: true,
            ..
        }
    ));
}

#[test]
fn documento_2d_ida_e_volta_e_json_legivel() {
    let doc = documento_2d();
    ida_e_volta(&doc);
    let v = serde_json::to_value(&doc).unwrap();
    // A forma vai no mesmo objeto da entidade, com a etiqueta em `forma`.
    let linha = &v["modelo"][0];
    assert_eq!(linha["forma"], "linha");
    assert_eq!(linha["comuns"]["camada"], "Paredes");
    assert_eq!(linha["fim"]["x"], 1000.5);
    // `{}` é um documento novo; o texto legado só aparece quando existe.
    let vazio: Documento2D = serde_json::from_str("{}").unwrap();
    assert_eq!(vazio, Documento2D::novo());
    assert!(v.get("legado_texto").is_none());
    let mut com_legado = Documento2D::novo();
    com_legado.legado_texto = Some("{\"reservado\":true}".into());
    assert_eq!(
        serde_json::to_value(&com_legado).unwrap()["legado_texto"],
        "{\"reservado\":true}"
    );
    ida_e_volta(&com_legado);
}

/// Número `f64` finito qualquer (inclusive subnormais, extremos e −0).
fn f64_finito() -> impl Strategy<Value = f64> {
    any::<f64>().prop_filter("finito", |v| v.is_finite())
}

fn bits3(v: [f64; 3]) -> [u64; 3] {
    v.map(f64::to_bits)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Com `float_roundtrip`, todo `f64` finito volta do JSON bit a bit (a transformação, a
    /// parede, a câmera, a abertura, o ambiente e as dicas de malha).
    #[test]
    fn f64_arbitrario_volta_igual(
        t in prop::array::uniform3(f64_finito()),
        r in prop::array::uniform3(prop::array::uniform3(f64_finito())),
        p in prop::array::uniform4(f64_finito()),
        c in prop::array::uniform3(f64_finito()),
        x in f64_finito(),
        q in prop::array::uniform4(f64_finito()),
    ) {
        let tr = Transformacao { translacao: t, rotacao: r };
        let lida: Transformacao = serde_json::from_str(&serde_json::to_string(&tr).unwrap()).unwrap();
        prop_assert_eq!(bits3(lida.translacao), bits3(t));
        for (linha_lida, linha) in lida.rotacao.iter().zip(r) {
            prop_assert_eq!(bits3(*linha_lida), bits3(linha));
        }

        let mut parede = parede();
        parede.inicio = PontoPlanta::novo(p[0], p[1]);
        parede.fim = PontoPlanta::novo(p[2], p[3]);
        parede.espessura = x;
        parede.altura = c[0];
        let lida: Parede = serde_json::from_str(&serde_json::to_string(&parede).unwrap()).unwrap();
        prop_assert_eq!(
            [lida.inicio.x, lida.inicio.y, lida.fim.x, lida.fim.y, lida.espessura, lida.altura]
                .map(f64::to_bits),
            [p[0], p[1], p[2], p[3], x, c[0]].map(f64::to_bits)
        );

        let camera = Camera {
            posicao: c,
            alvo: t,
            cima: r[0],
            projecao: Projecao::Ortogonal { altura: x },
        };
        let lida: Camera = serde_json::from_str(&serde_json::to_string(&camera).unwrap()).unwrap();
        prop_assert_eq!(bits3(lida.posicao), bits3(c));
        prop_assert_eq!(bits3(lida.alvo), bits3(t));
        prop_assert_eq!(bits3(lida.cima), bits3(r[0]));
        let Projecao::Ortogonal { altura } = lida.projecao else {
            return Err(TestCaseError::fail("projeção trocada"));
        };
        prop_assert_eq!(altura.to_bits(), x.to_bits());

        let mut abertura = janela();
        abertura.posicao = p[0];
        abertura.largura = p[1];
        abertura.altura = p[2];
        abertura.peitoril = p[3];
        let lida: Abertura = serde_json::from_str(&serde_json::to_string(&abertura).unwrap()).unwrap();
        prop_assert_eq!(
            [lida.posicao, lida.largura, lida.altura, lida.peitoril].map(f64::to_bits),
            p.map(f64::to_bits)
        );

        // As entidades do desenho 2D (a forma vai achatada no objeto da entidade).
        let mut doc = Documento2D::novo();
        let v = Vetor3D::novo;
        doc.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
            inicio: v(c[0], c[1], c[2]),
            fim: v(t[0], t[1], t[2]),
        })));
        doc.modelo.push(Entidade2D::nova(Forma2D::Arco(Arco {
            centro: v(r[0][0], r[0][1], r[0][2]),
            raio: x,
            angulo_inicio: p[0],
            angulo_fim: p[1],
        })));
        let lido: Documento2D = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        let (Forma2D::Linha(linha), Forma2D::Arco(arco)) = (&lido.modelo[0].forma, &lido.modelo[1].forma) else {
            return Err(TestCaseError::fail("forma trocada"));
        };
        prop_assert_eq!(
            [linha.inicio.x, linha.inicio.y, linha.inicio.z, linha.fim.x, linha.fim.y, linha.fim.z]
                .map(f64::to_bits),
            [c[0], c[1], c[2], t[0], t[1], t[2]].map(f64::to_bits)
        );
        prop_assert_eq!(
            [arco.centro.x, arco.centro.y, arco.centro.z, arco.raio, arco.angulo_inicio, arco.angulo_fim]
                .map(f64::to_bits),
            [r[0][0], r[0][1], r[0][2], x, p[0], p[1]].map(f64::to_bits)
        );

        let mut amb = ambiente();
        amb.pe_direito = x;
        let lido: Ambiente = serde_json::from_str(&serde_json::to_string(&amb).unwrap()).unwrap();
        prop_assert_eq!(lido.pe_direito.to_bits(), x.to_bits());

        // Os objetos de construção: nível, cômodo (contorno qualquer; ler não valida o
        // polígono aqui, só a ida e volta do número), piso e forro.
        let mut niv = nivel();
        niv.elevacao = p[0];
        niv.pe_direito = x;
        let lido: Nivel = serde_json::from_str(&serde_json::to_string(&niv).unwrap()).unwrap();
        prop_assert_eq!([lido.elevacao, lido.pe_direito].map(f64::to_bits), [p[0], x].map(f64::to_bits));

        let pontos = vec![
            PontoPlanta::novo(p[0], p[1]),
            PontoPlanta::novo(p[2], p[3]),
            PontoPlanta::novo(q[0], q[1]),
        ];
        let mut com = comodo();
        com.contorno = pontos.clone();
        com.pe_direito = Some(q[2]);
        let lido: Comodo = serde_json::from_str(&serde_json::to_string(&com).unwrap()).unwrap();
        prop_assert_eq!(
            lido.contorno.iter().flat_map(|p| [p.x.to_bits(), p.y.to_bits()]).collect::<Vec<_>>(),
            [p[0], p[1], p[2], p[3], q[0], q[1]].map(f64::to_bits).to_vec()
        );
        prop_assert_eq!(lido.pe_direito.map(f64::to_bits), Some(q[2].to_bits()));

        let mut pis = piso();
        pis.espessura = q[3];
        pis.contorno = Some(pontos.clone());
        let lido: Piso = serde_json::from_str(&serde_json::to_string(&pis).unwrap()).unwrap();
        prop_assert_eq!(lido.espessura.to_bits(), q[3].to_bits());
        prop_assert_eq!(lido.contorno, Some(pontos));

        let mut for_ = forro();
        for_.altura = x;
        for_.espessura = c[1];
        let lido: Forro = serde_json::from_str(&serde_json::to_string(&for_).unwrap()).unwrap();
        prop_assert_eq!([lido.altura, lido.espessura].map(f64::to_bits), [x, c[1]].map(f64::to_bits));

        let dicas = DicasChapa {
            comprimento: c[0],
            largura: c[1],
            espessura: c[2],
            material: None,
            eixo_espessura: Eixo::Z,
        };
        let lidas: DicasChapa = serde_json::from_str(&serde_json::to_string(&dicas).unwrap()).unwrap();
        prop_assert_eq!(
            [lidas.comprimento, lidas.largura, lidas.espessura].map(f64::to_bits),
            c.map(f64::to_bits)
        );
    }

    /// Projeto inteiro com posições decimais arbitrárias (rotações válidas): gravar, abrir e
    /// gravar de novo dá o mesmo projeto e o mesmo texto.
    #[test]
    fn projeto_com_decimais_arbitrarios_volta_igual(
        t in prop::array::uniform3(-1.0e7f64..1.0e7),
        graus in -720.0f64..720.0,
        pe in 0.0f64..1.0e5,
    ) {
        let mut p = exemplo();
        p.transacao("mexer", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| {
                m.posicao = Transformacao::rotacao_z(graus).com_translacao(t[0], t[1], t[2]);
            })?;
            tx.alterar(id::<Ambiente>(COZINHA), |a| a.pe_direito = pe)
        })
        .unwrap();
        let texto = serde_json::to_string(&p).unwrap();
        let lido: Projeto = serde_json::from_str(&texto).unwrap();
        prop_assert_eq!(&lido, &p);
        prop_assert_eq!(serde_json::to_string(&lido).unwrap(), texto);
    }
}

/// O objeto de malha com as partes ocultas e a unidade escolhida na importação.
fn objeto_malha_importado() -> ObjetoMalha {
    let mut m = objeto_malha();
    m.partes_ocultas = vec![
        ParteDaMalha { no: 3, corpo: None },
        ParteDaMalha {
            no: 5,
            corpo: Some(2),
        },
    ];
    m.mm_por_unidade = Some(25.4);
    m.impressoes_das_partes = vec![
        ImpressaoDaParte {
            parte: ParteDaMalha { no: 3, corpo: None },
            triangulos: 12,
            caixa: Some([0, 0, 0, 6000, 4000, 180]),
        },
        ImpressaoDaParte {
            parte: ParteDaMalha {
                no: 5,
                corpo: Some(2),
            },
            triangulos: 36,
            caixa: None,
        },
    ];
    m
}

#[test]
fn partes_ocultas_e_unidade_do_objeto_de_malha() {
    let m = objeto_malha_importado();
    let json = serde_json::to_value(&m).unwrap();
    assert_eq!(json["mm_por_unidade"], 25.4);
    assert_eq!(json["partes_ocultas"][1]["corpo"], 2);
    assert!(json["partes_ocultas"][0]["corpo"].is_null());
    assert_eq!(json["impressoes_das_partes"][0]["triangulos"], 12);
    assert_eq!(json["impressoes_das_partes"][0]["caixa"][3], 6000);
    assert!(json["impressoes_das_partes"][1].get("caixa").is_none());
    let volta: ObjetoMalha = serde_json::from_value(json).unwrap();
    assert_eq!(volta, m);

    // Sem partes ocultas nem unidade, o JSON fica como era antes dos campos existirem, e um
    // JSON sem eles abre com os valores vazios.
    let simples = serde_json::to_value(objeto_malha()).unwrap();
    assert!(simples.get("partes_ocultas").is_none());
    assert!(simples.get("mm_por_unidade").is_none());
    assert!(simples.get("impressoes_das_partes").is_none());
    let lido: ObjetoMalha = serde_json::from_value(simples).unwrap();
    assert!(lido.partes_ocultas.is_empty());
    assert_eq!(lido.mm_por_unidade, None);
    assert!(lido.impressoes_das_partes.is_empty());
}

#[test]
fn frente_com_e_sem_pistao_ida_e_volta() {
    let mut r = receita();
    let frente = r.trechos[0].frentes[0].clone();
    // Sem pistão: o campo nem aparece no JSON (o arquivo é o mesmo de antes do pistão).
    assert_eq!(frente.pistao, None);
    let sem = serde_json::to_value(&frente).unwrap();
    assert!(sem.get("pistao").is_none(), "{sem}");
    ida_e_volta(&frente);
    // Com pistão: grava o código do item e volta igual.
    r.trechos[0].frentes[0].pistao = Some(id(PISTAO));
    let com = serde_json::to_value(&r.trechos[0].frentes[0]).unwrap();
    assert_eq!(
        com["pistao"],
        serde_json::to_value(id::<ItemFerragem>(PISTAO)).unwrap()
    );
    ida_e_volta(&r.trechos[0].frentes[0]);
    ida_e_volta(&r);
    // Um arquivo de antes do pistão (sem o campo) abre com `None`.
    let lido: Frente = serde_json::from_value(sem).unwrap();
    assert_eq!(lido.pistao, None);
}

#[test]
fn regra_e_ferragem_do_pistao_ida_e_volta() {
    ida_e_volta(&RegraFuracao::pistao());
    ida_e_volta(&TipoFerragem::Pistao);
    let json = serde_json::to_value(RegraFuracao::pistao()).unwrap();
    assert_eq!(json["modelo"], "pistao");
    assert_eq!(
        serde_json::to_value(TipoFerragem::Pistao).unwrap(),
        serde_json::json!("pistao")
    );
    let RegraFuracao::Pistao(p) = RegraFuracao::pistao() else {
        unreachable!()
    };
    // As medidas propostas (a conferir com a ficha técnica).
    assert_eq!(p.diametro_furo, Medida::de_decimos(30));
    assert_eq!(p.profundidade_furo_lateral, Medida::de_decimos(100));
    assert_eq!(p.profundidade_furo_frente, Medida::de_decimos(80));
    assert_eq!(p.distancia_entre_furos, Medida::de_decimos(320));
    assert_eq!(p.distancia_lateral_frente, Medida::de_decimos(1000));
    assert_eq!(p.distancia_frente_borda, Medida::de_decimos(500));
    assert_eq!(p.distancia_topo_lateral, Medida::de_decimos(1000));
    assert_eq!(p.distancia_topo_frente, Medida::de_decimos(1000));
}
