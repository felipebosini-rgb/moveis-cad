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
fn esc_sem_edicao_de_movel_aberta_so_limpa_a_selecao() {
    // Cenário 6, parcial: NÃO abre edição de móvel (não achei a API de abrir a sessão de móvel nos
    // testes); só prova que o Esc com a parede selecionada limpa e não quebra.
    let (mut b, _amb, _porta) = cena();
    let mut sel = Selecao::default();
    selecionar_parede(&mut b, &mut sel);
    esc(&mut b, &mut sel);
    assert_eq!(sel.len(), 0);
}
