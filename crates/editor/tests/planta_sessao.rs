//! Etapa 5C: a planta dentro da `Sessao`: os registros vão para a fila do arquivo, o projeto passa a
//! contar como alterado, o esquema de mouse da configuração vale na planta, e o desfazer da sessão
//! e o da planta são o mesmo histórico.

mod planta_comum;

use editor::mouse::{EsquemaMouse, Modificadores};
use editor::planta::{BotaoDoMouse, TeclaDeComando};
use editor::{Configuracao, Sessao};
use planta_comum::*;

fn digitar(s: &mut Sessao, linhas: &[&str]) {
    s.planta_com(|pl, m| {
        for l in linhas {
            pl.linha_enter(m, l);
        }
    });
}

#[test]
fn planta_na_sessao_entrega_registros_e_marca_alterado() {
    let mut s = Sessao::nova();
    s.marcar_como_salvo();
    assert!(!s.alterado());
    digitar(&mut s, &["L", "0,0", "100,0", ""]);
    assert!(s.alterado());
    let regs = s.tomar_registros();
    assert_eq!(regs.len(), 1, "um comando, um registro");
    assert!(
        s.planta()
            .linha_de_comando()
            .prompt()
            .starts_with("Comando")
    );
    // O desfazer da sessão desfaz o passo da planta, e o refazer da planta o refaz.
    assert!(s.pode_desfazer());
    assert_eq!(s.desfazer().as_deref(), Some("Linha"));
    assert!(
        s.projeto().desenhos().is_empty(),
        "desfazer também desfaz a criação do desenho"
    );
    s.planta_com(|pl, m| pl.refazer_do_projeto(m));
    assert_eq!(
        s.projeto()
            .desenhos()
            .iter()
            .next()
            .unwrap()
            .1
            .documento
            .modelo
            .len(),
        1
    );
    assert_eq!(
        s.tomar_registros().len(),
        2,
        "desfazer e refazer entram na fila"
    );
}

#[test]
fn projeto_somente_leitura_recusa_o_que_modifica() {
    let mut s = Sessao::nova();
    s.definir_somente_leitura(true);
    digitar(&mut s, &["L", "0,0", "100,0", ""]);
    assert!(s.projeto().desenhos().is_empty());
    assert!(
        s.planta()
            .linha_de_comando()
            .linhas()
            .iter()
            .any(|l| l.texto.contains("somente para leitura"))
    );
    assert!(!s.alterado());
    // Zoom e modos continuam valendo.
    digitar(&mut s, &["ORTHO"]);
}

#[test]
fn esquema_de_mouse_da_configuracao_vale_na_planta() {
    let mut s = Sessao::nova();
    s.definir_configuracao(Configuracao {
        esquema_mouse: Some(EsquemaMouse::AutoCad),
        ..Configuracao::default()
    });
    let antes = s.planta_com(|pl, _| pl.visao().centro);
    // Botão do meio arrastando desloca a vista (esquema AutoCAD); a roda aproxima no cursor.
    s.planta_com(|pl, m| {
        pl.botao_baixo(m, (500.0, 350.0), BotaoDoMouse::Meio, Modificadores::NENHUM);
        pl.mover_mouse(m, (400.0, 350.0), Modificadores::NENHUM);
        pl.botao_cima(m, (400.0, 350.0), BotaoDoMouse::Meio, Modificadores::NENHUM);
    });
    let depois = s.planta_com(|pl, _| pl.visao().centro);
    assert!(
        depois.x > antes.x,
        "o desenho acompanha o mouse: {antes:?} {depois:?}"
    );
    assert_eq!(s.planta().esquema_do_mouse(), EsquemaMouse::AutoCad);
    // Duplo clique no meio enquadra tudo (esquema AutoCAD).
    digitar(&mut s, &["L", "0,0", "5000,0", ""]);
    s.planta_com(|pl, m| pl.duplo_clique_do_meio(m));
    let (mn, mx) = s.planta_com(|pl, _| pl.visao().caixa_visivel());
    assert!(mn.x <= 0.0 && mx.x >= 5000.0);
}

#[test]
fn espaco_enter_botao_direito_e_historico() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "100,0"]);
    // Espaço termina como o Enter.
    b.tecla(TeclaDeComando::Espaco);
    assert_eq!(b.quantas(), 1);
    // Espaço sem comando repete o último.
    b.tecla(TeclaDeComando::Espaco);
    assert!(b.prompt().starts_with("Primeiro ponto"), "{}", b.prompt());
    b.digitar_tudo(&["0,10", "100,10"]);
    // O botão direito é Enter.
    b.com(|pl, m| {
        pl.botao_baixo(
            m,
            (10.0, 10.0),
            BotaoDoMouse::Direito,
            Modificadores::NENHUM,
        );
        pl.botao_cima(
            m,
            (10.0, 10.0),
            BotaoDoMouse::Direito,
            Modificadores::NENHUM,
        );
    });
    assert_eq!(b.quantas(), 2);
    // Setas: o histórico dos comandos digitados.
    assert_eq!(b.tecla(TeclaDeComando::SetaCima).as_deref(), Some("100,10"));
    assert_eq!(b.tecla(TeclaDeComando::SetaCima).as_deref(), Some("0,10"));
    assert_eq!(
        b.tecla(TeclaDeComando::SetaBaixo).as_deref(),
        Some("100,10")
    );
    assert!(
        b.planta
            .linha_de_comando()
            .historico()
            .contains(&"L".to_owned())
    );
}

#[test]
fn camada_existente_e_tipo_de_linha() {
    use modelo::{Camada, Desenho2D};
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "100,0", ""]);
    let id = b.projeto.desenhos().iter().next().unwrap().0;
    let (_, registro) = b
        .projeto
        .transacao("camada", |tx| {
            tx.alterar(id, |d: &mut Desenho2D| {
                d.documento.camadas.push(Camada::nova("PAREDES"))
            })
        })
        .unwrap();
    b.historico.registrar(registro);
    b.planta.modelo_mudou();
    b.digitar("SELECT ALL");
    b.digitar_tudo(&["LA", "paredes"]);
    assert_eq!(
        b.entidades()[0].comuns.camada,
        "PAREDES",
        "{}",
        b.mensagens()
    );
    b.digitar("SELECT ALL");
    b.digitar_tudo(&["LT", "porCamada"]);
    // L, a camada nova (do teste) e o `LA`; o `LT` porCamada não muda nada e não vira passo.
    assert_eq!(b.passos_de_desfazer(), 3, "{}", b.mensagens());
}
