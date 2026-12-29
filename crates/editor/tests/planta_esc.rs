//! O Esc na aba Planta: com uma parede (ou outro objeto) selecionada e nenhum comando nem gesto em
//! andamento, tira a seleção do modelo. Com comando ou gesto, só cancela; na vista de escala e na
//! entidade 2D, como antes.

mod planta_comum;

use cad2d::vistas::Escopo;
use editor::mouse::Modificadores;
use editor::planta::vista::QueMostrar;
use editor::planta::{AlvoDaEdicao, BotaoDoMouse, Mundo, Planta, TeclaDeComando};
use editor::selecao::Selecao;
use modelo::{
    Abertura, Ambiente, DefinicaoDeVista, EscalaDaVista, EscopoDaVista, Fase, Id, LadoReferencia,
    Parede, PontoPlanta, TipoAbertura, TipoDaVista,
};
use planta_comum::*;

/// Roda `f` com a seleção do modelo da sessão `sel`, como a janela faz.
fn com_sel<R>(
    b: &mut Banca,
    sel: &mut Selecao,
    f: impl FnOnce(&mut Planta, &mut Mundo<'_>) -> R,
) -> R {
    let mut m = Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(sel);
    f(&mut b.planta, &mut m)
}

/// Clica na parede W1 (de (0,0) a (5000,0)) num ponto longe da porta: seleciona a parede.
fn selecionar_parede(b: &mut Banca, sel: &mut Selecao) {
    com_sel(b, sel, |pl, m| {
        pl.clicar_em(m, p(4000.0, 0.0), Modificadores::NENHUM)
    });
    assert_eq!(sel.len(), 1, "a parede ficou selecionada");
}

fn esc(b: &mut Banca, sel: &mut Selecao) {
    com_sel(b, sel, |pl, m| pl.tecla(m, TeclaDeComando::Esc));
}

fn cena() -> (Banca, Id<Ambiente>, Id<Abertura>) {
    let mut b = Banca::nova();
    let amb = b
        .projeto
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "A".into(),
                pe_direito: 2800.0,
                nivel: None,
                ordem: 0,
                etiquetas: vec![],
                codigo: 1,
            }))
        })
        .expect("ambiente")
        .0;
    let parede = |de: (f64, f64), ate: (f64, f64)| Parede {
        ambiente: amb,
        nivel: None,
        inicio: PontoPlanta::novo(de.0, de.1),
        fim: PontoPlanta::novo(ate.0, ate.1),
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: LadoReferencia::Centro,
        fase: Fase::Existente,
        etiquetas: vec![],
        material_face_esquerda: None,
        material_face_direita: None,
    };
    let w1 = b
        .projeto
        .transacao("w1", |tx| Ok(tx.inserir(parede((0.0, 0.0), (5000.0, 0.0)))))
        .expect("w1")
        .0;
    b.projeto
        .transacao("w2", |tx| Ok(tx.inserir(parede((0.0, 0.0), (0.0, 3000.0)))))
        .expect("w2");
    let porta = b
        .projeto
        .transacao("porta", |tx| {
            Ok(tx.inserir(Abertura {
                parede: w1,
                tipo: TipoAbertura::Porta,
                posicao: 2000.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: None,
            }))
        })
        .expect("porta")
        .0;
    b.com(|pl, m| {
        pl.mostrar(QueMostrar::Planta(Escopo::Ambiente(amb)));
        pl.enquadrar_tudo(m);
    });
    (b, amb, porta)
}

#[test]
fn esc_tira_a_selecao_da_parede_e_nao_gera_passo_de_desfazer() {
    // Cenário 1 do contrato.
    let (mut b, _amb, _porta) = cena();
    let mut sel = Selecao::default();
    selecionar_parede(&mut b, &mut sel);
    let passos = b.passos_de_desfazer();
    esc(&mut b, &mut sel);
    assert_eq!(sel.len(), 0);
    assert_eq!(b.passos_de_desfazer(), passos);
}

#[test]
fn esc_com_linha_em_andamento_so_cancela_e_o_segundo_limpa() {
    // Cenário 2: o primeiro Esc cancela o comando e mantém a seleção; o segundo limpa.
    let (mut b, _amb, _porta) = cena();
    let mut sel = Selecao::default();
    selecionar_parede(&mut b, &mut sel);
    com_sel(&mut b, &mut sel, |pl, m| pl.linha_enter(m, "L"));
    esc(&mut b, &mut sel);
    assert_eq!(sel.len(), 1, "o primeiro Esc não limpa");
    esc(&mut b, &mut sel);
    assert_eq!(sel.len(), 0, "o segundo Esc limpa");
}

#[test]
fn esc_com_gesto_de_janela_em_andamento_so_cancela_e_o_segundo_limpa() {
    // Cenário 3: um botão apertado (gesto) sem soltar. O primeiro Esc só cancela o gesto.
    let (mut b, _amb, _porta) = cena();
    let mut sel = Selecao::default();
    selecionar_parede(&mut b, &mut sel);
    com_sel(&mut b, &mut sel, |pl, m| {
        pl.botao_baixo(
            m,
            (500.0, 350.0),
            BotaoDoMouse::Esquerdo,
            Modificadores::NENHUM,
        )
    });
    esc(&mut b, &mut sel);
    assert_eq!(sel.len(), 1, "o primeiro Esc não limpa");
    esc(&mut b, &mut sel);
    assert_eq!(sel.len(), 0, "o segundo Esc limpa");
}

#[test]
fn esc_na_vista_de_escala_nao_tira_a_selecao_do_modelo() {
    // Cenário 4: alvo Vista (a vista de escala): a seleção do modelo fica.
    let (mut b, amb, _porta) = cena();
    let mut sel = Selecao::default();
    selecionar_parede(&mut b, &mut sel);
    let vista = b
        .projeto
        .transacao("vista", |tx| {
            Ok(tx.inserir(DefinicaoDeVista::nova(
                "Planta",
                EscalaDaVista::nova(50).expect("escala"),
                TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                },
            )))
        })
        .expect("vista")
        .0;
    b.com(|pl, m| {
        pl.definir_alvo(AlvoDaEdicao::Vista {
            vista,
            denominador: 50,
        });
        pl.mostrar(QueMostrar::Planta(Escopo::Ambiente(amb)));
        pl.enquadrar_tudo(m);
    });
    esc(&mut b, &mut sel);
    assert_eq!(sel.len(), 1, "a seleção do modelo fica na vista de escala");
}

#[test]
fn esc_tira_a_entidade_2d_selecionada() {
    // Cenário 5: a entidade 2D do desenho livre continua sendo tirada pelo Esc.
    let (mut b, _amb, _porta) = cena();
    b.digitar_tudo(&["L", "100,500", "900,500", ""]);
    b.clicar(p(500.0, 500.0));
    assert_eq!(b.com(|pl, m| pl.quadro(m).selecionadas.len()), 1);
    b.tecla(TeclaDeComando::Esc);
    assert_eq!(b.com(|pl, m| pl.quadro(m).selecionadas.len()), 0);
}

#[test]
fn esc_com_a_porta_selecionada_tira_a_selecao() {
    // Caso da porta: clicando na porta (2000 a 2900 em W1), ela entra na seleção do modelo; o Esc a tira.
    let (mut b, _amb, porta) = cena();
    let mut sel = Selecao::default();
    com_sel(&mut b, &mut sel, |pl, m| {
        pl.clicar_em(m, p(2450.0, 0.0), Modificadores::NENHUM)
    });
    assert!(
        sel.contem(editor::selecao::Item::Abertura(porta)),
        "a porta fica selecionada"
    );
    esc(&mut b, &mut sel);
    assert_eq!(sel.len(), 0);
}

/// O arrasto de um ponto técnico (copiado de `planta_mover_ponto.rs`): o Esc no meio cancela só o arrasto.
mod ponto_tecnico {
    use cad2d::exibicao::FormaPrimitiva;
    use cad2d::vistas::Escopo;
    use editor::planta::{BotaoDoMouse, OpcaoDeVista, QueMostrar, TeclaDeComando};
    use editor::{Item, Modificadores, Sessao};
    use modelo::{
        Ambiente, ApoioDoPonto, Comodo, Fase, Id, LadoReferencia, Nivel, Parede, Ponto, Ponto2D,
        PontoPlanta, Projeto,
    };

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta { x, y }
    }

    fn sessao_com_parede() -> (Sessao, Id<Nivel>, Id<Parede>) {
        let mut projeto = Projeto::novo("teste");
        let ((nivel, parede), _) = projeto
            .transacao("cena", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 1,
                });
                let parede = tx.inserir(Parede {
                    ambiente,
                    nivel: Some(nivel),
                    inicio: pt(0.0, 0.0),
                    fim: pt(4000.0, 0.0),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
                tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: vec![
                        pt(0.0, 0.0),
                        pt(4000.0, 0.0),
                        pt(4000.0, 3000.0),
                        pt(0.0, 3000.0),
                    ],
                    pe_direito: None,
                    etiquetas: Vec::new(),
                    medidas_travadas: Vec::new(),
                });
                Ok((nivel, parede))
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
        s.planta_com(|p, m| {
            p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
            p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
        });
        (s, nivel, parede)
    }

    fn linhas(s: &mut Sessao, textos: &[&str]) {
        s.planta_com(|p, m| {
            for t in textos {
                p.linha_enter(m, t);
            }
        });
    }

    fn clicar(s: &mut Sessao, x: f64, y: f64) {
        s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Modificadores::NENHUM));
    }

    /// O vértice do símbolo dos pontos (camada `AX-PONTOS`) mais perto de (x, y): onde o mouse pega o
    /// símbolo. O clique na face da parede cai na parede, não no símbolo (o símbolo fica afastado dela).
    fn pegada_do_simbolo(s: &mut Sessao, x: f64, y: f64) -> (f64, f64) {
        s.planta_com(|p, m| {
            let q = p.quadro(m);
            let exib = q.fundo.as_deref().expect("a planta gerada");
            let mut melhor: Option<(f64, (f64, f64))> = None;
            for prim in &exib.primitivas {
                if prim.camada.as_ref() != "AX-PONTOS" {
                    continue;
                }
                let vertices: Vec<Ponto2D> = match &prim.forma {
                    FormaPrimitiva::Segmento { a, b } => vec![*a, *b],
                    FormaPrimitiva::Poligono { pontos, .. } => pontos.clone(),
                    _ => Vec::new(),
                };
                for v in vertices {
                    let d = (v.x - x).hypot(v.y - y);
                    if melhor.is_none_or(|(m0, _)| d < m0) {
                        melhor = Some((d, (v.x, v.y)));
                    }
                }
            }
            melhor.expect("o símbolo do ponto aparece na planta").1
        })
    }

    fn pontos(s: &Sessao) -> Vec<(Id<Ponto>, Ponto)> {
        s.projeto()
            .pontos()
            .iter()
            .map(|(id, p)| (id, p.clone()))
            .collect()
    }

    fn ids_dos_pontos(s: &Sessao) -> Vec<Id<Ponto>> {
        pontos(s).into_iter().map(|(id, _)| id).collect()
    }

    /// Cria um interruptor na face de cima da parede, em x = 1000, e sai do comando. O ponto fica
    /// selecionado sozinho.
    fn ponto_de_parede(s: &mut Sessao) -> Id<Ponto> {
        let antes = ids_dos_pontos(s);
        linhas(s, &["PTO", "T", "S"]);
        clicar(s, 1000.0, 75.0);
        esc(s);
        pontos(s)
            .into_iter()
            .map(|(id, _)| id)
            .find(|id| !antes.contains(id))
            .expect("o ponto de parede foi criado")
    }

    fn apoio_de(s: &Sessao, id: Id<Ponto>) -> ApoioDoPonto {
        s.projeto()
            .pontos()
            .obter(id)
            .expect("o ponto existe")
            .apoio
            .clone()
    }

    fn posicao_de(s: &Sessao, id: Id<Ponto>) -> f64 {
        match apoio_de(s, id) {
            ApoioDoPonto::Parede { posicao, .. } => posicao,
            outro => panic!("devia ser parede, veio {outro:?}"),
        }
    }

    fn esc(s: &mut Sessao) {
        s.planta_com(|p, m| {
            p.tecla(m, TeclaDeComando::Esc);
        });
    }

    /// C2c, item 1: Esc no meio do arrasto do ponto só cancela o arrasto; a seleção do ponto fica; o
    /// segundo Esc (sem arrasto) limpa.
    #[test]
    fn esc_no_meio_do_arrasto_do_ponto_so_cancela_e_o_segundo_limpa() {
        let (mut s, _, _) = sessao_com_parede();
        let id = ponto_de_parede(&mut s);
        assert!(
            s.selecao().contem(Item::Ponto(id)),
            "o ponto criado fica selecionado"
        );
        let (x, y) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
        let pa = s.planta_com(|p, _| p.visao().para_tela(Ponto2D::novo(x, y)));
        let pm = (pa.0 + 40.0, pa.1);
        s.planta_com(|p, m| {
            p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
            p.mover_mouse(m, pm, Modificadores::NENHUM);
            p.tecla(m, TeclaDeComando::Esc);
        });
        assert!(
            s.selecao().contem(Item::Ponto(id)),
            "o primeiro Esc não tira o ponto da seleção"
        );
        s.planta_com(|p, m| {
            p.botao_cima(m, pm, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        });
        assert_eq!(posicao_de(&s, id), 1000.0, "a posição não muda");
        esc(&mut s);
        assert!(s.selecao().e_vazia(), "o segundo Esc limpa a seleção");
    }
}
