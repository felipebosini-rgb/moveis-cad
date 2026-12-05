//! Etapa 5C, grupo 1: vista, modos, seleção, linha de comando (analisador, repetir, cancelar) e
//! L, C, PL, REC, M, CO, E dirigidos por eventos.

mod planta_comum;

use editor::planta::TeclaDeComando;
use planta_comum::*;

#[test]
fn linha_com_coordenadas_digitadas_cria_uma_linha() {
    let mut b = Banca::nova();
    b.digitar("L");
    assert!(b.prompt().starts_with("Primeiro ponto"), "{}", b.prompt());
    b.digitar("0,0");
    assert!(b.prompt().contains("Próximo ponto"), "{}", b.prompt());
    b.digitar("100,0");
    b.digitar("@0,50");
    // Nada gravado até o Enter: um comando, um passo.
    assert_eq!(b.quantas(), 0);
    b.digitar("");
    assert_eq!(b.quantas(), 2);
    let l = b.linhas();
    assert!(perto(l[0].0, p(0.0, 0.0)) && perto(l[0].1, p(100.0, 0.0)));
    assert!(perto(l[1].0, p(100.0, 0.0)) && perto(l[1].1, p(100.0, 50.0)));
    assert_eq!(b.passos_de_desfazer(), 1);
    assert_eq!(b.prompt(), "Comando:");
}

#[test]
fn enter_repete_o_ultimo_comando_e_esc_cancela_sem_alterar() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "10,0", ""]);
    assert_eq!(b.quantas(), 1);
    // Enter sem comando repete o LINE.
    b.digitar("");
    assert!(b.prompt().starts_with("Primeiro ponto"), "{}", b.prompt());
    b.digitar_tudo(&["0,5", "10,5"]);
    b.tecla(TeclaDeComando::Esc);
    assert_eq!(b.quantas(), 1, "Esc descarta o que não foi gravado");
    assert_eq!(b.prompt(), "Comando:");
    assert!(b.mensagens().contains("*Cancelar*"));
    assert_eq!(b.passos_de_desfazer(), 1);
}

#[test]
fn entradas_hostis_nao_quebram() {
    let mut b = Banca::nova();
    b.digitar("");
    b.digitar("   ");
    b.digitar("XYZZY");
    assert!(b.mensagens().contains("Comando desconhecido"));
    b.digitar("L");
    b.digitar("🙂🙂 ação");
    b.digitar("99999999999999999999999999");
    b.digitar("1e309,5");
    b.digitar(&"9".repeat(5000));
    b.digitar("\u{0}\u{7}x");
    b.tecla(TeclaDeComando::Esc);
    assert_eq!(b.quantas(), 0);
    assert_eq!(b.prompt(), "Comando:");
}

use editor::mouse::Modificadores;
use editor::planta::{ModoAlternavel, QueMostrar};
use modelo::Forma2D;

fn desenhar_duas_linhas(b: &mut Banca) {
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.digitar_tudo(&["L", "0,500", "1000,500", ""]);
    assert_eq!(b.quantas(), 2);
}

#[test]
fn circulo_pelo_centro_e_raio() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["C", "100,100", "50"]);
    let e = b.entidades();
    assert_eq!(e.len(), 1);
    match &e[0].forma {
        Forma2D::Circulo(c) => {
            assert!((c.raio - 50.0).abs() < 1e-9);
            assert!((c.centro.x - 100.0).abs() < 1e-9);
        }
        outra => panic!("esperava círculo, veio {outra:?}"),
    }
    assert_eq!(b.prompt(), "Comando:");
}

#[test]
fn polilinha_fecha_com_c_e_vira_um_passo() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["PL", "0,0", "100,0", "100,100", "C"]);
    let e = b.entidades();
    assert_eq!(e.len(), 1);
    match &e[0].forma {
        Forma2D::Polilinha(pl) => {
            assert!(pl.fechada);
            assert_eq!(pl.vertices.len(), 3);
        }
        outra => panic!("esperava polilinha, veio {outra:?}"),
    }
    assert_eq!(b.passos_de_desfazer(), 1);
}

#[test]
fn retangulo_por_dois_cantos() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["REC", "0,0", "200,100"]);
    let e = b.entidades();
    assert_eq!(e.len(), 1);
    match &e[0].forma {
        Forma2D::Polilinha(pl) => {
            assert!(pl.fechada);
            assert_eq!(pl.vertices.len(), 4);
        }
        outra => panic!("esperava polilinha, veio {outra:?}"),
    }
}

#[test]
fn selecao_por_clique_shift_janela_e_cruzamento() {
    let mut b = Banca::nova();
    desenhar_duas_linhas(&mut b);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    // Clique soma; Shift tira; clique no vazio limpa.
    b.clicar(p(500.0, 0.0));
    assert_eq!(b.planta.selecao().quantidade(), 1);
    b.clicar(p(500.0, 500.0));
    assert_eq!(b.planta.selecao().quantidade(), 2);
    b.clicar_com_shift(p(500.0, 500.0));
    assert_eq!(b.planta.selecao().quantidade(), 1);
    b.clicar(p(500.0, 250.0));
    assert_eq!(b.planta.selecao().quantidade(), 0);
    // Janela (para a direita): só o que está inteiro dentro.
    b.arrastar(p(-100.0, -100.0), p(1100.0, 100.0));
    assert_eq!(b.planta.selecao().quantidade(), 1);
    b.tecla(TeclaDeComando::Esc);
    assert_eq!(b.planta.selecao().quantidade(), 0);
    // Janela que corta as linhas não pega nada; o cruzamento (para a esquerda) pega as duas.
    b.arrastar(p(200.0, 600.0), p(800.0, -100.0));
    assert_eq!(b.planta.selecao().quantidade(), 0, "janela que só corta");
    b.arrastar(p(800.0, 600.0), p(200.0, -100.0));
    assert_eq!(b.planta.selecao().quantidade(), 2, "cruzamento");
}

#[test]
fn mover_usa_a_selecao_previa_e_um_passo() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(500.0, 0.0));
    b.digitar("M");
    assert!(b.prompt().starts_with("Ponto base"), "{}", b.prompt());
    b.digitar_tudo(&["0,0", "0,200"]);
    let l = b.linhas();
    assert!(
        perto(l[0].0, p(0.0, 200.0)) && perto(l[0].1, p(1000.0, 200.0)),
        "{l:?}"
    );
    assert_eq!(b.planta.selecao().quantidade(), 0);
    assert_eq!(b.passos_de_desfazer(), 2);
}

#[test]
fn mover_sem_selecao_pede_os_objetos_e_aceita_a_janela_w() {
    let mut b = Banca::nova();
    desenhar_duas_linhas(&mut b);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("M");
    assert!(
        b.prompt().starts_with("Selecione objetos"),
        "{}",
        b.prompt()
    );
    b.digitar("ALL");
    b.digitar("");
    b.digitar_tudo(&["0,0", "@0,100"]);
    let l = b.linhas();
    assert!(perto(l[0].0, p(0.0, 100.0)));
    assert!(perto(l[1].0, p(0.0, 600.0)));
}

#[test]
fn copiar_varias_vezes_e_enter_para_sair() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "100,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(50.0, 0.0));
    b.digitar_tudo(&["CO", "0,0", "0,10", "0,20", ""]);
    assert_eq!(b.quantas(), 3);
    assert_eq!(b.passos_de_desfazer(), 2, "a cópia múltipla é um passo só");
}

#[test]
fn apagar_pela_selecao_previa_pelo_delete_e_pelo_pedido() {
    let mut b = Banca::nova();
    desenhar_duas_linhas(&mut b);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(500.0, 0.0));
    b.digitar("E");
    assert_eq!(b.quantas(), 1);
    b.clicar(p(500.0, 500.0));
    b.tecla(TeclaDeComando::Delete);
    assert_eq!(b.quantas(), 0);
    // Ctrl+Z desfaz um passo por vez; Ctrl+Y refaz.
    b.tecla(TeclaDeComando::CtrlZ);
    assert_eq!(b.quantas(), 1);
    b.tecla(TeclaDeComando::CtrlZ);
    assert_eq!(b.quantas(), 2);
    b.tecla(TeclaDeComando::CtrlY);
    assert_eq!(b.quantas(), 1);
}

#[test]
fn modos_pelas_teclas_e_pela_linha() {
    let mut b = Banca::nova();
    assert!(!b.planta.modo_ligado(ModoAlternavel::Ortogonal));
    b.tecla(TeclaDeComando::F8);
    assert!(b.planta.modo_ligado(ModoAlternavel::Ortogonal));
    b.tecla(TeclaDeComando::F10);
    assert!(b.planta.modo_ligado(ModoAlternavel::Polar));
    assert!(
        !b.planta.modo_ligado(ModoAlternavel::Ortogonal),
        "polar desliga o ortogonal"
    );
    b.digitar("ORTHO ON");
    assert!(b.planta.modo_ligado(ModoAlternavel::Ortogonal));
    b.tecla(TeclaDeComando::F7);
    assert!(b.planta.modo_ligado(ModoAlternavel::Grade));
    b.tecla(TeclaDeComando::F9);
    assert!(b.planta.modo_ligado(ModoAlternavel::Salto));
    b.tecla(TeclaDeComando::F3);
    assert!(!b.planta.modo_ligado(ModoAlternavel::Captura));
    b.tecla(TeclaDeComando::F12);
    assert!(!b.planta.modo_ligado(ModoAlternavel::EntradaDinamica));
}

#[test]
fn ortogonal_trava_o_clique_na_horizontal() {
    let mut b = Banca::nova();
    b.tecla(TeclaDeComando::F8);
    b.digitar("L");
    b.clicar(p(0.0, 0.0));
    b.clicar(p(300.0, 40.0));
    b.digitar("");
    let l = b.linhas();
    assert_eq!(l.len(), 1);
    assert!(perto(l[0].1, p(300.0, 0.0)), "{l:?}");
}

#[test]
fn visao_enquadrar_e_zoom_e_pan() {
    let mut b = Banca::nova();
    desenhar_duas_linhas(&mut b);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    let (mn, mx) = b.planta.visao().caixa_visivel();
    assert!(mn.x <= 0.0 && mx.x >= 1000.0 && mn.y <= 0.0 && mx.y >= 500.0);
    let antes = b.planta.visao().escala();
    b.com(|pl, m| pl.roda(m, 3.0, (500.0, 350.0)));
    assert!(
        b.planta.visao().escala() < antes,
        "a roda para a frente aproxima"
    );
    // Z E reenquadra; Z P volta.
    let aproximada = b.planta.visao().escala();
    b.digitar("Z E");
    assert!((b.planta.visao().escala() - antes).abs() < 1e-9);
    b.digitar("Z P");
    assert!((b.planta.visao().escala() - aproximada).abs() < 1e-9);
    // Z 2 aproxima duas vezes.
    b.digitar("Z 2");
    assert!((b.planta.visao().escala() - aproximada / 2.0).abs() < 1e-9);
    // Pan com os dois pontos.
    let c0 = b.planta.visao().centro;
    b.digitar_tudo(&["P", "0,0", "100,50"]);
    let c1 = b.planta.visao().centro;
    assert!((c1.x - (c0.x - 100.0)).abs() < 1e-9 && (c1.y - (c0.y - 50.0)).abs() < 1e-9);
}

#[test]
fn seletor_mostra_o_desenho_livre_por_padrao() {
    let b = Banca::nova();
    assert_eq!(b.planta.que_mostrar(), QueMostrar::Desenho);
    let _ = Modificadores::NENHUM;
}
