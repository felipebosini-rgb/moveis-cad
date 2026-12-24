//! Etapa 6C (parte 1): os comandos da etapa 5 na folha da prancha e dentro de uma vista, com a
//! religação das cotas da vista no **mesmo passo** do desfazer (pendência da revisão do 6A).

use cad2d::GanchosCotas;
use cad2d::comandos::Contexto;
use cad2d::comandos::desenho::{PontoDaCota, cota_linear};
use editor::Sessao;
use editor::mouse::Modificadores;
use editor::planta::{BotaoDoMouse, TeclaDeComando};
use editor::prancha::operacoes::{self, janelas_da_prancha};
use modelo::{
    Ambiente, Desenho2D, EscopoDaVista, Fase, Forma2D, FormatoDaPrancha, Id, IdQualquer,
    LadoReferencia, LigacaoObjeto, Objeto, Parede, Ponto2D, PontoPlanta, Prancha, Projeto,
    ReferenciaObjeto, TipoDaVista,
};

fn inserir<T: Objeto>(projeto: &mut Projeto, v: T) -> Id<T> {
    projeto
        .transacao("inserir", |tx| Ok(tx.inserir(v)))
        .expect("inserir")
        .0
}

fn p(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

struct Cena {
    s: Sessao,
    parede: Id<Parede>,
    prancha: Id<Prancha>,
    janela: Id<modelo::Entidade2D>,
    vista: Id<modelo::DefinicaoDeVista>,
}

/// A cota à mão de 0 a 5000 ligada às duas pontas da parede.
fn cota_ligada(parede: Id<Parede>, denominador: u32) -> modelo::Documento2D {
    let ganchos = GanchosCotas::novo();
    let ctx = Contexto::novo(&ganchos).na_escala_da_vista(denominador);
    let mut doc = modelo::Documento2D::novo();
    let r = cota_linear(
        &mut doc,
        PontoDaCota::solto(p(0.0, 0.0)),
        PontoDaCota::solto(p(5000.0, 0.0)),
        p(0.0, -600.0),
        0.0,
        "Standard",
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    for e in &mut doc.modelo {
        if let Forma2D::Cota(c) = &mut e.forma {
            for (k, fim) in [(0usize, false), (1, true)] {
                c.ligacoes[k].objeto = Some(LigacaoObjeto {
                    objeto: IdQualquer::de(parede),
                    referencia: ReferenciaObjeto::Parede {
                        fim,
                        face: 2,
                        topo: false,
                    },
                    vista: 0,
                });
            }
        }
    }
    doc
}

fn cena() -> Cena {
    let mut projeto = Projeto::novo("Casa");
    let amb = inserir(
        &mut projeto,
        Ambiente {
            nome: "Sala".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 0,
        },
    );
    let parede = inserir(
        &mut projeto,
        Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(5000.0, 0.0),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        },
    );
    let mut s = Sessao::com_projeto(projeto);
    s.prancha_com(|e, _| {
        e.definir_hoje("2026-12-07");
        e.definir_tamanho(1200.0, 800.0);
    });
    let (prancha, vista, janela) = s.prancha_com(|e, m| {
        let prancha = e
            .criar_prancha(m, "Planta", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap();
        let vista = operacoes::criar_vista(
            m,
            "Planta baixa",
            50,
            TipoDaVista::Planta {
                escopo: EscopoDaVista::Nivel { nivel: None },
            },
        )
        .unwrap();
        // O desenho livre da vista já traz uma cota ligada à parede.
        let doc = cota_ligada(parede, 50);
        m.transacao("desenho da vista", |tx| {
            let d = tx.garantir_desenho_da_vista(vista)?;
            tx.alterar(d, |x: &mut Desenho2D| x.documento = doc)
        })
        .unwrap();
        let janela = e.colocar_vista(m, vista, Some(p(210.0, 150.0))).unwrap();
        e.enquadrar_folha(m);
        (prancha, vista, janela)
    });
    Cena {
        s,
        parede,
        prancha,
        janela,
        vista,
    }
}

fn ponto14_x(c: &Cena) -> f64 {
    let (_, d) =
        c.s.projeto()
            .vista()
            .desenho_da_vista(c.vista)
            .expect("desenho da vista");
    d.documento
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c.ponto14.x),
            _ => None,
        })
        .expect("cota")
}

fn linhas_no_desenho_da_vista(c: &Cena) -> usize {
    c.s.projeto()
        .vista()
        .desenho_da_vista(c.vista)
        .map_or(0, |(_, d)| {
            d.documento
                .modelo
                .iter()
                .filter(|e| matches!(e.forma, Forma2D::Linha(_)))
                .count()
        })
}

#[test]
fn comando_dentro_da_vista_religa_a_cota_e_um_desfazer_desfaz_os_dois() {
    let mut c = cena();
    assert!((ponto14_x(&c) - 5000.0).abs() < 1.0);
    // A parede cresce 1000 mm (um passo próprio).
    let parede = c.parede;
    c.s.prancha_com(|_, m| {
        m.transacao("esticar parede", |tx| {
            tx.alterar(parede, |p: &mut Parede| {
                p.fim = PontoPlanta::novo(6000.0, 0.0)
            })
        })
    })
    .unwrap();
    let janela = c.janela;
    c.s.prancha_com(|e, m| e.entrar_na_vista(m, janela))
        .unwrap();
    c.s.prancha_com(|e, m| {
        for l in ["L", "0,500", "1000,500", ""] {
            e.linha_enter(m, l);
        }
    });
    assert_eq!(linhas_no_desenho_da_vista(&c), 1);
    assert!(
        (ponto14_x(&c) - 6000.0).abs() < 1.0,
        "a cota acompanhou a parede: {}",
        ponto14_x(&c)
    );
    // Um passo: some a linha e a cota volta ao que era.
    assert!(c.s.desfazer().is_some());
    assert_eq!(linhas_no_desenho_da_vista(&c), 0);
    assert!((ponto14_x(&c) - 5000.0).abs() < 1.0, "{}", ponto14_x(&c));
    // O passo de antes é o de esticar a parede (nada ficou perdido no meio).
    assert_eq!(c.s.desfazer().as_deref(), Some("esticar parede"));
}

#[test]
fn comando_no_papel_grava_no_desenho_da_prancha_em_mm_de_papel() {
    let mut c = cena();
    c.s.prancha_com(|e, m| {
        for l in ["L", "10,10", "60,10", ""] {
            e.linha_enter(m, l);
        }
    });
    let (_, d) = c.s.projeto().vista().desenho_da_prancha(c.prancha).unwrap();
    let folha = d.documento.folha_ativa.unwrap_or(0);
    let linhas: Vec<_> = d.documento.folhas[folha]
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(l.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        linhas.len(),
        1,
        "a linha foi para a folha, não para o modelo"
    );
    assert!((linhas[0].fim.x - 60.0).abs() < 1e-9);
    assert!(d.documento.modelo.is_empty());
    // As janelas continuam todas lá (o comando não mexe nelas) e um desfazer tira só a linha.
    assert_eq!(janelas_da_prancha(c.s.projeto(), c.prancha).len(), 1);
    assert!(c.s.desfazer().is_some());
    assert_eq!(janelas_da_prancha(c.s.projeto(), c.prancha).len(), 1);
}

#[test]
fn parede_e_abertura_nao_se_desenham_no_papel_nem_na_vista() {
    let mut c = cena();
    let antes = c.s.projeto().paredes().iter().count();
    c.s.prancha_com(|e, m| {
        for l in ["PAREDE", "0,0", "100,0", ""] {
            e.linha_enter(m, l);
        }
    });
    assert_eq!(c.s.projeto().paredes().iter().count(), antes);
    let janela = c.janela;
    c.s.prancha_com(|e, m| e.entrar_na_vista(m, janela))
        .unwrap();
    c.s.prancha_com(|e, m| {
        for l in ["PAREDE", "0,0", "100,0", ""] {
            e.linha_enter(m, l);
        }
    });
    assert_eq!(c.s.projeto().paredes().iter().count(), antes);
}

#[test]
fn esc_cancela_o_comando_antes_de_sair_da_vista_e_o_clique_na_janela_travada_nao_move() {
    let mut c = cena();
    let janela = c.janela;
    c.s.prancha_com(|e, m| e.entrar_na_vista(m, janela))
        .unwrap();
    c.s.prancha_com(|e, m| {
        e.linha_enter(m, "L");
        e.linha_enter(m, "0,0");
    });
    // Esc 1: cancela o comando (continua dentro). Esc 2: sai.
    c.s.prancha_com(|e, m| e.tecla(m, TeclaDeComando::Esc));
    assert!(c.s.prancha().dentro().is_some());
    c.s.prancha_com(|e, m| e.tecla(m, TeclaDeComando::Esc));
    assert!(c.s.prancha().dentro().is_none());
    // Travada, o arrasto do mouse não move e o clique só seleciona.
    let prancha = c.prancha;
    c.s.prancha_com(|_, m| operacoes::travar_janela(m, prancha, janela, true))
        .unwrap();
    let antes = janelas_da_prancha(c.s.projeto(), prancha);
    let centro = antes[0].retangulo.centro();
    let de = c.s.prancha().papel_para_tela(centro);
    let para = c.s.prancha().papel_para_tela(p(centro.x + 40.0, centro.y));
    c.s.prancha_com(|e, m| {
        e.botao_baixo(m, de, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        e.mover_mouse(m, para, Modificadores::NENHUM);
        e.botao_cima(m, para, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(janelas_da_prancha(c.s.projeto(), prancha), antes);
    // Delete tampouco apaga a janela travada.
    c.s.prancha_com(|e, m| e.tecla(m, TeclaDeComando::Delete));
    assert_eq!(janelas_da_prancha(c.s.projeto(), prancha).len(), 1);
}

/// D8 (M1a): o nome e a escala padrão de cada conteúdo de marcenaria. Com um trecho só o corte e a
/// interna não levam o trecho no nome; com dois levam, e a letra começa em A. Móvel ou chapa que sumiu
/// sai com o `rotulo()` do tipo.
#[test]
fn vista_de_marcenaria_tem_nome_e_escala_padrao_de_cada_conteudo() {
    use modelo::{ConteudoDaMarcenaria as C, Movel};
    let mut p = editor::exemplo::projeto_de_exemplo();
    let balcao: Id<Movel> = p
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == "Balcão")
        .map(|(id, _)| id)
        .expect("o exemplo tem o Balcão");
    let chapa = p
        .chapas_do_movel(balcao)
        .next()
        .map(|(id, _)| id)
        .expect("o Balcão tem chapas");
    let tipo = |c: C| TipoDaVista::DetalheDeMarcenaria {
        movel: balcao,
        conteudo: c,
    };
    let nome = |p: &Projeto, c: C| operacoes::nome_padrao_da_vista(p, &tipo(c));
    let escala = |c: C| operacoes::escala_padrao_da_vista(&tipo(c)).denominador();

    // Um trecho só (o Balcão do exemplo).
    assert_eq!(nome(&p, C::Externa), "Externa de Balcão");
    assert_eq!(nome(&p, C::Interna { trecho: 0 }), "Interna de Balcão");
    assert_eq!(
        nome(
            &p,
            C::Corte {
                trecho: 0,
                posicao: None
            }
        ),
        "Corte de Balcão"
    );
    assert_eq!(nome(&p, C::QuadroDePecas { pagina: 0 }), "Peças de Balcão");
    assert_eq!(
        nome(&p, C::QuadroDePecas { pagina: 1 }),
        "Peças de Balcão, folha 2"
    );
    assert_eq!(
        nome(&p, C::QuadroDeFerragens { pagina: 0 }),
        "Ferragens de Balcão"
    );
    assert_eq!(
        nome(&p, C::QuadroDeFerragens { pagina: 2 }),
        "Ferragens de Balcão, folha 3"
    );
    let nome_da_chapa = p
        .chapas()
        .obter(chapa)
        .expect("a chapa existe")
        .nome_exibido()
        .to_owned();
    assert_eq!(
        nome(&p, C::FichaDePeca { chapa }),
        format!("Ficha de {nome_da_chapa}")
    );

    // Escala padrão: externa, interna e corte 1:10; ficha 1:5; quadros 1:1.
    assert_eq!(escala(C::Externa), 10);
    assert_eq!(escala(C::Interna { trecho: 0 }), 10);
    assert_eq!(
        escala(C::Corte {
            trecho: 0,
            posicao: None
        }),
        10
    );
    assert_eq!(escala(C::FichaDePeca { chapa }), 5);
    assert_eq!(escala(C::QuadroDePecas { pagina: 0 }), 1);
    assert_eq!(escala(C::QuadroDeFerragens { pagina: 0 }), 1);

    // Com dois trechos, o corte e a interna levam ", trecho A" e ", trecho B".
    p.transacao("dois trechos no Balcão", |tx| {
        tx.alterar(balcao, |m: &mut Movel| {
            if let Some(r) = m.receita.as_mut() {
                // Um trecho vazio (sem frentes e com um vão só, de nó novo) para não repetir nós.
                let mut t = r.trechos[0].clone();
                t.frentes.clear();
                t.interior = modelo::Vao {
                    no: r.proximo_no,
                    conteudo: modelo::Conteudo::Livre(Vec::new()),
                };
                r.proximo_no += 1;
                r.trechos.push(t);
                r.cantos.push(modelo::Canto {
                    virada: modelo::Lado::Esquerda,
                    passa: modelo::Passa::Primeiro,
                    tipo: modelo::TipoDeCanto::Cego,
                    regua: modelo::Medida::ZERO,
                });
            }
        })
    })
    .expect("acrescentar trecho");
    assert_eq!(
        nome(&p, C::Interna { trecho: 0 }),
        "Interna de Balcão, trecho A"
    );
    assert_eq!(
        nome(
            &p,
            C::Corte {
                trecho: 1,
                posicao: None
            }
        ),
        "Corte de Balcão, trecho B"
    );
    assert_eq!(nome(&p, C::Externa), "Externa de Balcão");

    // Móvel e chapa que sumiram: o rotulo() do tipo.
    p.transacao("remover o Balcão", |tx| {
        tx.remover_movel_em_cascata(balcao)
    })
    .expect("remover móvel");
    assert_eq!(nome(&p, C::Externa), "Externa do móvel");
    assert_eq!(
        nome(
            &p,
            C::Corte {
                trecho: 0,
                posicao: None
            }
        ),
        "Corte do móvel"
    );
    assert_eq!(nome(&p, C::FichaDePeca { chapa }), "Ficha de peça");
}
