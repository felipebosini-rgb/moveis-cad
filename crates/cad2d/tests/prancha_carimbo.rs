//! A moldura e o carimbo da prancha: valores automáticos, campos livres, valor longo, carimbo de
//! bloco da empresa, área útil pequena.

mod comum_prancha;
mod comum_vistas;

use cad2d::exibicao::FormaPrimitiva;
use cad2d::prancha::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Bloco, DefinicaoAtributo, Desenho2D, DirecaoCardeal, Entidade2D, EscopoDaVista, Forma2D,
    FormatoDaPrancha, Id, LadoReferencia, Linha, ModeloDoCarimbo, Prancha, Projeto, Propriedades,
    Texto, TipoDaVista, Vetor3D,
};

fn projeto() -> (Projeto, Id<Prancha>, Id<Desenho2D>) {
    let mut p = Projeto::novo("Residência Tavares");
    p.transacao("meta", |tx| {
        tx.alterar_meta(|m| {
            m.cliente = Some("Maria Tavares".to_owned());
            m.endereco = Some("Rua das Palmeiras, 120".to_owned());
            m.responsavel = Some("Felipe Silva".to_owned());
        });
        Ok(())
    })
    .unwrap();
    let amb = ambiente(&mut p, "Sala", None);
    let a = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let elev = vista_nova(
        &mut p,
        "Elevação",
        25,
        TipoDaVista::Elevacao {
            parede: a,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    let (pr, d) = criar_prancha(&mut p, "Planta baixa e elevação", 2);
    // Uma segunda prancha, de número 1: esta é a "2 de 2".
    criar_prancha(&mut p, "Capa", 1);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1500.0),
        ),
    );
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            3,
            Some(elev),
            (290.0, 175.0),
            (240.0, 130.0),
            (2500.0, 1350.0),
        ),
    );
    (p, pr, d)
}

fn montar(p: &Projeto, pr: Id<Prancha>, hoje: &str) -> ExibicaoDaPrancha {
    let opcoes = OpcoesDaPrancha {
        hoje: hoje.to_owned(),
        ..OpcoesDaPrancha::default()
    };
    montar_prancha(p, pr, versao(1), &mut CacheDeVistas::novo(), &opcoes).unwrap()
}

#[test]
fn carimbo_padrao_traz_os_valores_automaticos_do_projeto() {
    let (p, pr, _) = projeto();
    let r = montar(&p, pr, "2026-12-07");
    let t = textos(&r.exibicao);
    for esperado in [
        "Residência Tavares",
        "Planta baixa e elevação",
        "Maria Tavares",
        "Rua das Palmeiras, 120",
        "Felipe Silva",
        "2026-12-07",
        "Indicadas", // duas escalas, 1:50 e 1:25
        "2 de 2",
        "R00",
    ] {
        assert!(
            t.iter().any(|x| x == esperado),
            "falta «{esperado}» em {t:?}"
        );
    }
    // As legendas dos 12 campos.
    for legenda in [
        "Projeto",
        "Título",
        "Cliente",
        "Endereço",
        "Responsável",
        "Data",
        "Escala",
        "Folha",
        "Revisão",
        "Desenhista",
        "Fase",
        "Observações",
    ] {
        assert!(t.iter().any(|x| x == legenda), "falta a legenda {legenda}");
    }
}

#[test]
fn carimbo_de_uma_escala_so_mostra_a_escala_e_a_data_do_carimbo_vale_mais_que_hoje() {
    let (mut p, pr, d) = projeto();
    // Tira a elevação (janela 3): só a planta 1:50.
    p.transacao("tirar a janela", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| {
            x.documento.folhas[0]
                .entidades
                .retain(|e| !matches!(&e.forma, Forma2D::Janela(j) if j.numero == 3))
        })
    })
    .unwrap();
    p.transacao("data e campos", |tx| {
        tx.alterar(pr, |x: &mut Prancha| {
            x.carimbo.data = Some("2026-01-31".to_owned());
            x.carimbo.revisao = "R03".to_owned();
            x.carimbo
                .campos
                .insert("DESENHISTA".to_owned(), "Ana".to_owned());
            x.carimbo
                .campos
                .insert("FASE".to_owned(), "Executivo".to_owned());
        })
    })
    .unwrap();
    let t = textos(&montar(&p, pr, "2026-12-07").exibicao);
    assert!(t.contains(&"1:50".to_owned()), "{t:?}");
    assert!(t.contains(&"2026-01-31".to_owned()));
    assert!(!t.contains(&"2026-12-07".to_owned()));
    assert!(t.contains(&"R03".to_owned()));
    assert!(t.contains(&"Ana".to_owned()) && t.contains(&"Executivo".to_owned()));
}

#[test]
fn moldura_e_carimbo_ficam_dentro_da_area_util() {
    let (p, pr, _) = projeto();
    let r = montar(&p, pr, "2026-12-07");
    let [x0, y0, x1, y1] = p.obter(pr).unwrap().area_util();
    let por_camada = |nome: &str| -> Vec<(f64, f64)> {
        r.exibicao
            .primitivas
            .iter()
            .filter(|q| &*q.camada == nome)
            .flat_map(pontos)
            .collect()
    };
    // A moldura é exatamente a área útil (A3 paisagem: 25, 7, 413, 290).
    let m = por_camada("AX-MOLDURA");
    assert_eq!(m.len(), 8, "4 segmentos");
    for (x, y) in &m {
        assert!([x0, x1].contains(x) && [y0, y1].contains(y), "{x},{y}");
    }
    // O carimbo (traços e textos) fica dentro da área útil, encostado no canto inferior direito,
    // com 175 x 52 mm.
    let c = por_camada("AX-CARIMBO");
    let (cx0, cy0, cx1, cy1) = c.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(a, b, c, d), (x, y)| (a.min(*x), b.min(*y), c.max(*x), d.max(*y)),
    );
    assert!((cx1 - x1).abs() < 1e-9 && (cy0 - y0).abs() < 1e-9);
    assert!((cx1 - cx0 - LARGURA_DO_CARIMBO).abs() < 1e-9);
    assert!((cy1 - cy0 - altura_do_carimbo()).abs() < 1e-9);
    assert!(altura_do_carimbo() == 52.0);
    for q in r
        .exibicao
        .primitivas
        .iter()
        .filter(|q| &*q.camada == "AX-CARIMBO-TEXTO")
    {
        let FormaPrimitiva::Texto(t) = &q.forma else {
            panic!()
        };
        for ponto in t.cantos() {
            assert!(
                ponto.x >= cx0 - 1e-9
                    && ponto.x <= cx1 + 1e-9
                    && ponto.y >= cy0 - 1e-9
                    && ponto.y <= cy1 + 1e-9,
                "o texto «{}» saiu do carimbo: {ponto:?}",
                t.texto
            );
        }
    }
}

#[test]
fn valor_comprido_diminui_e_depois_e_cortado_dentro_da_celula() {
    let (mut p, pr, _) = projeto();
    p.transacao("nome grande", |tx| {
        tx.alterar_meta(|m| m.nome = "Residência ".repeat(30));
        Ok(())
    })
    .unwrap();
    p.transacao("obs grande", |tx| {
        tx.alterar(pr, |x: &mut Prancha| {
            x.carimbo
                .campos
                .insert("OBSERVACOES".to_owned(), "x".repeat(2000));
        })
    })
    .unwrap();
    let r = montar(&p, pr, "2026-12-07");
    let [_, _, x1, _] = p.obter(pr).unwrap().area_util();
    let cx0 = x1 - LARGURA_DO_CARIMBO;
    for q in &r.exibicao.primitivas {
        if &*q.camada != "AX-CARIMBO-TEXTO" {
            continue;
        }
        let FormaPrimitiva::Texto(t) = &q.forma else {
            continue;
        };
        for c in t.cantos() {
            assert!(
                c.x >= cx0 - 1e-9 && c.x <= x1 + 1e-9,
                "«{}» passou da borda: {c:?}",
                t.texto
            );
        }
    }
    let t = textos(&r.exibicao);
    assert!(
        t.iter().any(|x| x.ends_with("...")),
        "ficou cortado com reticências"
    );
}

#[test]
fn carimbo_de_area_util_pequena_nao_e_desenhado_e_avisa() {
    let (mut p, pr, _) = projeto();
    p.transacao("papel pequeno", |tx| {
        tx.alterar(pr, |x: &mut Prancha| {
            x.formato = FormatoDaPrancha::Personalizado {
                largura: 100.0,
                altura: 80.0,
            };
            x.margens = modelo::MargensDaPrancha {
                esquerda: 10.0,
                direita: 10.0,
                superior: 10.0,
                inferior: 10.0,
            };
        })
    })
    .unwrap();
    let r = montar(&p, pr, "2026-12-07");
    assert!(
        r.avisos
            .iter()
            .any(|a| a.codigo == CodigoDoAvisoDaPrancha::CarimboNaoCabe),
        "{:?}",
        r.avisos
    );
    assert!(!textos(&r.exibicao).contains(&"Projeto".to_owned()));
    // A moldura sai mesmo assim.
    assert!(
        r.exibicao
            .primitivas
            .iter()
            .any(|q| &*q.camada == "AX-MOLDURA")
    );
}

/// Um bloco de carimbo da empresa: uma caixa de 100 x 30 com três atributos.
fn bloco_da_empresa() -> Bloco {
    let attdef = |etiqueta: &str, x: f64, y: f64, padrao: &str| Entidade2D {
        id: Id::novo(),
        comuns: Propriedades::default(),
        forma: Forma2D::DefinicaoAtributo(DefinicaoAtributo {
            texto: Texto {
                posicao: Vetor3D::novo(x, y, 0.0),
                altura: 4.0,
                valor: padrao.to_owned(),
                ..Texto::default()
            },
            etiqueta: etiqueta.to_owned(),
            opcoes: 0,
            pergunta: String::new(),
        }),
    };
    let linha = |a: (f64, f64), b: (f64, f64)| Entidade2D {
        id: Id::novo(),
        comuns: Propriedades::default(),
        forma: Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(a.0, a.1, 0.0),
            fim: Vetor3D::novo(b.0, b.1, 0.0),
        }),
    };
    let mut b = Bloco::novo("CARIMBO_EMPRESA");
    b.entidades = vec![
        linha((0.0, 0.0), (100.0, 0.0)),
        linha((100.0, 0.0), (100.0, 30.0)),
        linha((100.0, 30.0), (0.0, 30.0)),
        linha((0.0, 30.0), (0.0, 0.0)),
        attdef("PROJETO", 5.0, 20.0, "(projeto)"),
        attdef("FOLHA", 5.0, 10.0, "(folha)"),
        attdef("VISTO", 50.0, 10.0, "sem visto"),
    ];
    b
}

#[test]
fn carimbo_de_bloco_usa_os_atributos_e_encosta_no_canto_da_area_util() {
    let (mut p, pr, d) = projeto();
    p.transacao("bloco", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| {
            x.documento.blocos.push(bloco_da_empresa())
        })?;
        tx.alterar(pr, |x: &mut Prancha| {
            x.carimbo.modelo = ModeloDoCarimbo::Bloco {
                nome: "carimbo_empresa".to_owned(), // sem diferença de maiúsculas
            };
            x.carimbo
                .campos
                .insert("VISTO".to_owned(), "F.S.".to_owned());
        })
    })
    .unwrap();
    let r = montar(&p, pr, "2026-12-07");
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let t = textos(&r.exibicao);
    assert!(t.contains(&"Residência Tavares".to_owned()), "{t:?}");
    assert!(t.contains(&"2 de 2".to_owned()));
    assert!(t.contains(&"F.S.".to_owned()), "campo livre no atributo");
    assert!(!t.contains(&"(projeto)".to_owned()));
    // O padrão Axiordos não foi desenhado.
    assert!(!t.contains(&"Desenhista".to_owned()));
    // O bloco (100 x 30) encosta no canto inferior direito da área útil: 313..413 x 7..37.
    let caixa = r
        .exibicao
        .primitivas
        .iter()
        .filter(|q| &*q.camada == "AX-CARIMBO")
        .filter(|q| matches!(q.forma, FormaPrimitiva::Segmento { .. }))
        .flat_map(pontos)
        .fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |(a, b, c, d), (x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)),
        );
    assert_eq!(caixa, (313.0, 7.0, 413.0, 37.0));
}

#[test]
fn carimbo_de_bloco_que_nao_existe_avisa_e_nao_desenha() {
    let (mut p, pr, _) = projeto();
    p.transacao("bloco que não há", |tx| {
        tx.alterar(pr, |x: &mut Prancha| {
            x.carimbo.modelo = ModeloDoCarimbo::Bloco {
                nome: "NAO_EXISTE".to_owned(),
            };
        })
    })
    .unwrap();
    let r = montar(&p, pr, "2026-12-07");
    let a = r
        .avisos
        .iter()
        .find(|a| a.codigo == CodigoDoAvisoDaPrancha::CarimboSemBloco)
        .unwrap_or_else(|| panic!("{:?}", r.avisos));
    assert!(a.mensagem.contains("NAO_EXISTE"), "{}", a.mensagem);
    assert!(!textos(&r.exibicao).contains(&"Projeto".to_owned()));
    // Sem atributos: desenha o bloco como está, com aviso.
    let (mut p, pr, d) = projeto();
    let mut b = bloco_da_empresa();
    b.entidades
        .retain(|e| !matches!(e.forma, Forma2D::DefinicaoAtributo(_)));
    p.transacao("bloco sem atributo", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| x.documento.blocos.push(b))?;
        tx.alterar(pr, |x: &mut Prancha| {
            x.carimbo.modelo = ModeloDoCarimbo::Bloco {
                nome: "CARIMBO_EMPRESA".to_owned(),
            };
        })
    })
    .unwrap();
    let r = montar(&p, pr, "2026-12-07");
    assert!(
        r.avisos
            .iter()
            .any(|a| a.codigo == CodigoDoAvisoDaPrancha::CarimboSemBloco
                && a.mensagem.contains("atributos"))
    );
}
