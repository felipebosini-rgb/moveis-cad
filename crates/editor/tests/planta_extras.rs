//! Etapa 5C: captura digitada, modos (polar, salto, entrada dinâmica, mira), ciclo de seleção,
//! arcos, polilinha com arco, retângulo por dimensões, esticar e referências.

mod planta_comum;

use editor::mouse::Modificadores;
use editor::planta::{ModoAlternavel, TeclaDeComando};
use modelo::Forma2D;
use planta_comum::*;

#[test]
fn passe_de_captura_digitado_vale_so_para_o_proximo_clique() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    // Sem captura permanente, o clique perto da ponta não vai até ela.
    b.tecla(TeclaDeComando::F3);
    assert!(!b.planta.modo_ligado(ModoAlternavel::Captura));
    b.digitar("L");
    b.clicar(p(1004.0, 6.0));
    b.clicar(p(2000.0, 500.0));
    b.digitar("");
    let l = b.linhas();
    assert!(!perto(l[1].0, p(1000.0, 0.0)), "{l:?}");
    // Digitando END, o próximo clique vai à ponta.
    b.digitar("L");
    b.digitar("END");
    assert!(b.mensagens().contains("Captura: END"), "{}", b.mensagens());
    b.clicar(p(996.0, -3.0));
    // O passe é de um clique só: o segundo ponto cai onde se clicou.
    b.clicar(p(3000.0, 6.0));
    b.digitar("");
    let l = b.linhas();
    assert!(perto(l[2].0, p(1000.0, 0.0)), "{l:?}");
    assert!(
        !perto(l[2].1, p(1000.0, 0.0)) && (l[2].1.x - 3000.0).abs() < 1.0,
        "{l:?}"
    );
    // Sigla que não existe: erro em português.
    b.digitar("L");
    b.digitar("XYZ");
    assert!(
        b.mensagens().contains("Captura desconhecida"),
        "{}",
        b.mensagens()
    );
    b.tecla(TeclaDeComando::Esc);
}

#[test]
fn salto_em_passos_polar_e_mira() {
    let mut b = Banca::nova();
    b.com(|pl, m| pl.enquadrar_tudo(m));
    // Salto: o passo padrão é 10.
    b.tecla(TeclaDeComando::F9);
    b.digitar("L");
    b.clicar(p(13.0, 27.0));
    b.clicar(p(103.0, 52.0));
    b.digitar("");
    let l = b.linhas();
    assert!(perto(l[0].0, p(10.0, 30.0)), "{l:?}");
    assert!(perto(l[0].1, p(100.0, 50.0)), "{l:?}");
    b.tecla(TeclaDeComando::F9);
    // Polar: perto de 90 graus vai a 90.
    b.tecla(TeclaDeComando::F10);
    b.digitar("L");
    b.digitar("0,0");
    b.clicar(p(10.0, 500.0));
    b.digitar("");
    let l = b.linhas();
    assert!(
        perto(l[1].1, p(0.0, 500.1)) || (l[1].1.x).abs() < 1e-6,
        "{l:?}"
    );
    // A mira vai de 0 a 50 e fica nos limites.
    b.planta.modos_mut().definir_mira(200);
    assert_eq!(b.planta.modos().mira(), 50);
    b.planta.modos_mut().definir_mira(0);
    assert_eq!(b.planta.modos().mira(), 0);
}

#[test]
fn entrada_dinamica_trava_o_comprimento_e_o_clique_da_a_direcao() {
    let mut b = Banca::nova();
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("L");
    b.clicar(p(0.0, 0.0));
    // A caixinha mostra comprimento e ângulo.
    let px = b.planta.visao().para_tela(p(300.0, 0.0));
    b.com(|pl, m| pl.mover_mouse(m, px, Modificadores::NENHUM));
    let q = b.com(|pl, m| pl.quadro(m));
    assert_eq!(q.campos.len(), 2);
    for c in "500".chars() {
        b.planta.digitar_na_dinamica(c);
    }
    b.tecla(TeclaDeComando::Enter); // trava o comprimento
    b.tecla(TeclaDeComando::Enter); // e marca o ponto na direção do cursor
    b.digitar("");
    let l = b.linhas();
    assert_eq!(l.len(), 1, "{}", b.mensagens());
    assert!(perto(l[0].1, p(500.0, 0.0)), "{l:?}");
}

#[test]
fn clique_repetido_percorre_os_objetos_sobrepostos() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    let (primeira, segunda) = (b.ids()[0], b.ids()[1]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(300.0, 0.0));
    assert_eq!(b.planta.selecao().ids(), &[segunda], "a de cima primeiro");
    b.clicar(p(300.0, 0.0));
    assert_eq!(
        b.planta.selecao().ids(),
        &[primeira],
        "o clique repetido troca pela de baixo"
    );
    // Ctrl+W liga a lista dos objetos sob a mira no quadro (a tela a mostra).
    b.tecla(TeclaDeComando::CtrlW);
    let px = b.planta.visao().para_tela(p(300.0, 0.0));
    b.com(|pl, m| pl.mover_mouse(m, px, Modificadores::NENHUM));
    let q = b.com(|pl, m| pl.quadro(m));
    assert_eq!(q.sob_a_mira.len(), 2, "{:?}", q.sob_a_mira);
    b.tecla(TeclaDeComando::CtrlW);
    let q = b.com(|pl, m| pl.quadro(m));
    assert!(q.sob_a_mira.is_empty());
}

#[test]
fn arcos_e_circulos_por_varios_pontos() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["A", "100,0", "0,100", "-100,0"]);
    assert!(
        b.entidades()
            .iter()
            .any(|e| matches!(e.forma, Forma2D::Arco(_))),
        "{}",
        b.mensagens()
    );
    b.digitar_tudo(&["C", "3P", "0,0", "100,0", "0,100"]);
    assert!(
        b.entidades()
            .iter()
            .any(|e| matches!(e.forma, Forma2D::Circulo(_))),
        "{}",
        b.mensagens()
    );
    b.digitar_tudo(&["C", "0,0", "D", "50"]);
    let raios: Vec<f64> = b
        .entidades()
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Circulo(c) => Some(c.raio),
            _ => None,
        })
        .collect();
    assert!(
        raios.iter().any(|r| (r - 25.0).abs() < 1e-9),
        "diâmetro 50 dá raio 25: {raios:?}"
    );
}

#[test]
fn polilinha_com_arco_e_retangulo_por_dimensoes() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["PL", "0,0", "100,0", "A", "100,100", ""]);
    match &b.entidades()[0].forma {
        Forma2D::Polilinha(pl) => {
            assert_eq!(pl.vertices.len(), 3, "{pl:?}");
            assert!(pl.vertices.iter().any(|v| v.bojo.abs() > 1e-9), "{pl:?}");
        }
        o => panic!("{o:?}"),
    }
    b.digitar_tudo(&["REC", "0,0", "D", "200", "100", ""]);
    let ultima = b.entidades().pop().unwrap();
    match ultima.forma {
        Forma2D::Polilinha(pl) => {
            let xs: Vec<f64> = pl.vertices.iter().map(|v| v.x).collect();
            let ys: Vec<f64> = pl.vertices.iter().map(|v| v.y).collect();
            let dx = xs.iter().cloned().fold(f64::MIN, f64::max)
                - xs.iter().cloned().fold(f64::MAX, f64::min);
            let dy = ys.iter().cloned().fold(f64::MIN, f64::max)
                - ys.iter().cloned().fold(f64::MAX, f64::min);
            assert!(
                (dx - 200.0).abs() < 1e-9 && (dy - 100.0).abs() < 1e-9,
                "{dx} {dy}"
            );
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn desfazer_dentro_da_linha_tira_o_ultimo_ponto() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "100,0", "100,100", "U", "50,50", ""]);
    let l = b.linhas();
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(perto(l[1].1, p(50.0, 50.0)));
    assert_eq!(b.passos_de_desfazer(), 1);
}

#[test]
fn esticar_com_janela_de_cruzamento() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("S");
    b.digitar("C");
    b.digitar_tudo(&["900,-100", "1100,100", ""]);
    b.digitar_tudo(&["0,0", "100,0"]);
    let l = b.linhas();
    assert!(
        perto(l[0].0, p(0.0, 0.0)) && perto(l[0].1, p(1100.0, 0.0)),
        "{l:?} {}",
        b.mensagens()
    );
}

#[test]
fn girar_e_escalar_por_referencia() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "100,0", ""]);
    b.digitar("SELECT ALL");
    b.digitar_tudo(&["RO", "0,0", "R", "0", "90"]);
    let l = b.linhas();
    assert!(perto(l[0].1, p(0.0, 100.0)), "{l:?} {}", b.mensagens());
    b.digitar("SELECT ALL");
    b.digitar_tudo(&["SC", "0,0", "R", "100", "250"]);
    let l = b.linhas();
    assert!(perto(l[0].1, p(0.0, 250.0)), "{l:?} {}", b.mensagens());
}

#[test]
fn selecao_prevista_nao_e_usada_quando_o_comando_pede_outra_coisa() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(500.0, 0.0));
    // O STRETCH pede a janela de cruzamento: não aceita a seleção prévia.
    b.digitar("S");
    assert!(
        b.prompt().contains("janela de cruzamento"),
        "{}",
        b.prompt()
    );
    b.tecla(TeclaDeComando::Esc);
}

#[test]
fn palavras_da_selecao_l_p_r_u_f() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.digitar_tudo(&["L", "0,500", "1000,500", ""]);
    // L: o último objeto criado.
    b.digitar("M");
    b.digitar("L");
    assert!(b.mensagens().contains("1 encontrado"), "{}", b.mensagens());
    // F ainda não existe: avisa.
    b.digitar("F");
    assert!(b.mensagens().contains("cerca"), "{}", b.mensagens());
    // ALL, depois R e ALL tira tudo; U desfaz.
    b.digitar_tudo(&["ALL", "R", "ALL"]);
    b.digitar("U");
    b.digitar("");
    b.digitar_tudo(&["0,0", "10,0"]);
    assert_eq!(b.quantas(), 2);
    // P: a seleção anterior.
    b.digitar("COPY");
    b.digitar("P");
    assert!(b.mensagens().contains("encontrado"), "{}", b.mensagens());
    b.tecla(TeclaDeComando::Esc);
}
