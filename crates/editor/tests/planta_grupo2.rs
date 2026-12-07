//! Etapa 5C, grupo 2: RO, SC, MI, O, TR, EX, F, CHA, J, BR, X, ARRAY, ordem, camada, cor, tipo de
//! linha, e os casos da especificação (E2, E3, E4, E11, E14, E15, E16) dirigidos pela linha de
//! comando e pelo mouse.

mod planta_comum;

use modelo::{Camada, Desenho2D, Forma2D};
use planta_comum::*;

fn tudo_selecionado(b: &mut Banca) {
    b.digitar("SELECT ALL");
}

fn linha_horizontal(b: &mut Banca, x0: f64, x1: f64, y: f64) {
    b.digitar_tudo(&["L", &format!("{x0},{y}"), &format!("{x1},{y}"), ""]);
}

fn linha(b: &mut Banca, x0: f64, y0: f64, x1: f64, y1: f64) {
    b.digitar_tudo(&["L", &format!("{x0},{y0}"), &format!("{x1},{y1}"), ""]);
}

#[test]
fn girar_pela_linha_de_comando() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 100.0, 0.0);
    tudo_selecionado(&mut b);
    b.digitar_tudo(&["RO", "0,0", "90"]);
    let l = b.linhas();
    assert_eq!(l.len(), 1);
    assert!(perto(l[0].1, p(0.0, 100.0)), "{l:?}");
}

#[test]
fn girar_com_copia_deixa_o_original() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 100.0, 0.0);
    tudo_selecionado(&mut b);
    b.digitar_tudo(&["RO", "0,0", "C", "90"]);
    assert_eq!(b.quantas(), 2);
}

#[test]
fn escalar_pelo_fator() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 10.0, 20.0, 0.0);
    tudo_selecionado(&mut b);
    b.digitar_tudo(&["SC", "0,0", "2"]);
    let l = b.linhas();
    assert!(
        perto(l[0].0, p(20.0, 0.0)) && perto(l[0].1, p(40.0, 0.0)),
        "{l:?}"
    );
}

#[test]
fn caso_e14_espelhar_texto_e_linha() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["T", "10,10", "2,5", "0", "ABC"]);
    linha_horizontal(&mut b, 10.0, 20.0, 0.0);
    assert_eq!(b.quantas(), 2);
    tudo_selecionado(&mut b);
    b.digitar_tudo(&["MI", "0,0", "0,10", ""]);
    // Mantém a origem: 4 entidades; a linha espelhada vai para x negativo.
    assert_eq!(b.quantas(), 4);
    let l = b.linhas();
    assert!(
        l.iter()
            .any(|(a, c)| perto(*a, p(-10.0, 0.0)) && perto(*c, p(-20.0, 0.0))),
        "{l:?}"
    );
    // Com "S" apaga a origem.
    tudo_selecionado(&mut b);
    b.digitar_tudo(&["MI", "0,0", "0,10", "S"]);
    assert_eq!(b.quantas(), 4);
}

#[test]
fn caso_e3_deslocar_18_para_cima_clicando() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 1000.0, 0.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar_tudo(&["O", "18"]);
    assert!(
        b.prompt().starts_with("Selecione o objeto a deslocar"),
        "{}",
        b.prompt()
    );
    b.clicar(p(500.0, 0.0));
    b.clicar(p(500.0, 400.0));
    let l = b.linhas();
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(
        l.iter()
            .any(|(a, c)| perto(*a, p(0.0, 18.0)) && perto(*c, p(1000.0, 18.0))),
        "{l:?}"
    );
    // Cada deslocamento é um passo; Enter sai.
    b.digitar("");
    assert_eq!(b.prompt(), "Comando:");
    assert_eq!(b.passos_de_desfazer(), 2);
    // Enter repete o comando e a distância fica lembrada <18>.
    b.digitar("O");
    assert!(b.prompt().contains("<18>"), "{}", b.prompt());
    b.tecla(editor::planta::TeclaDeComando::Esc);
}

#[test]
fn caso_e11_aparar_rapido_clicando() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 1000.0, 0.0);
    linha(&mut b, 500.0, -200.0, 500.0, 200.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("TR");
    assert!(
        b.prompt().starts_with("Selecione as arestas"),
        "{}",
        b.prompt()
    );
    b.digitar("");
    assert!(
        b.prompt().starts_with("Selecione o objeto a aparar"),
        "{}",
        b.prompt()
    );
    b.clicar(p(750.0, 0.0));
    let l = b.linhas();
    assert!(
        l.iter()
            .any(|(a, c)| perto(*a, p(0.0, 0.0)) && perto(*c, p(500.0, 0.0))),
        "{l:?}"
    );
    b.tecla(editor::planta::TeclaDeComando::Esc);
    assert_eq!(b.passos_de_desfazer(), 3);
}

#[test]
fn estender_ate_a_aresta_limite() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 800.0, 0.0);
    linha(&mut b, 1500.0, -500.0, 1500.0, 500.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar_tudo(&["EX", ""]);
    b.clicar(p(790.0, 0.0));
    let l = b.linhas();
    assert!(
        l.iter()
            .any(|(a, c)| perto(*a, p(0.0, 0.0)) && perto(*c, p(1500.0, 0.0))),
        "{l:?}"
    );
}

#[test]
fn caso_e2_concordar_com_raio_zero_encontra_as_pontas() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 800.0, 0.0);
    linha(&mut b, 1000.0, 200.0, 1000.0, 1000.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("F");
    b.clicar(p(400.0, 0.0));
    b.clicar(p(1000.0, 600.0));
    let l = b.linhas();
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(
        l.iter()
            .any(|(a, c)| perto(*a, p(0.0, 0.0)) && perto(*c, p(1000.0, 0.0))),
        "{l:?}"
    );
    assert!(
        l.iter()
            .any(|(a, c)| perto(*a, p(1000.0, 0.0)) && perto(*c, p(1000.0, 1000.0))),
        "{l:?}"
    );
}

#[test]
fn concordar_com_raio_cria_um_arco() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 1000.0, 0.0);
    linha(&mut b, 1000.0, 0.0, 1000.0, 1000.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar_tudo(&["F", "R", "100"]);
    assert!(
        b.prompt().starts_with("Selecione o primeiro objeto"),
        "{}",
        b.prompt()
    );
    assert_eq!(b.planta.memoria().raio_concordancia, 100.0);
    b.clicar(p(500.0, 0.0));
    b.clicar(p(1000.0, 500.0));
    assert!(
        b.entidades()
            .iter()
            .any(|e| matches!(e.forma, Forma2D::Arco(_)))
    );
}

#[test]
fn chanfrar_com_distancias() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 1000.0, 0.0);
    linha(&mut b, 1000.0, 0.0, 1000.0, 1000.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar_tudo(&["CHA", "D", "100", "100"]);
    b.clicar(p(500.0, 0.0));
    b.clicar(p(1000.0, 500.0));
    assert_eq!(b.quantas(), 3, "duas linhas aparadas e a do chanfro");
}

#[test]
fn caso_e4_unir_duas_linhas_que_se_tocam() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 50.0, 0.0);
    linha_horizontal(&mut b, 50.0, 100.0, 0.0);
    tudo_selecionado(&mut b);
    b.digitar("J");
    let l = b.linhas();
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(perto(l[0].0, p(0.0, 0.0)) && perto(l[0].1, p(100.0, 0.0)));
}

#[test]
fn quebrar_no_ponto_e_entre_dois_pontos() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 1000.0, 0.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("BR");
    b.clicar(p(300.0, 0.0));
    b.digitar_tudo(&["600,0"]);
    assert_eq!(b.linhas().len(), 2, "{:?}", b.linhas());
    // Quebra no ponto com `@`.
    let mut c = Banca::nova();
    linha_horizontal(&mut c, 0.0, 1000.0, 0.0);
    c.com(|pl, m| pl.enquadrar_tudo(m));
    c.digitar("BR");
    c.clicar(p(500.0, 0.0));
    c.digitar("@");
    assert_eq!(c.linhas().len(), 2);
}

#[test]
fn alongar_por_delta() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 1000.0, 0.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar_tudo(&["LEN", "DE", "200"]);
    b.clicar(p(990.0, 0.0));
    let l = b.linhas();
    assert!(perto(l[0].1, p(1200.0, 0.0)), "{l:?}");
}

#[test]
fn caso_e15_explodir_retangulo() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["REC", "0,0", "100,50"]);
    assert_eq!(b.quantas(), 1);
    tudo_selecionado(&mut b);
    b.digitar("X");
    assert_eq!(b.linhas().len(), 4);
    assert_eq!(b.quantas(), 4);
}

#[test]
fn caso_e16_camada_travada_nao_muda() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 100.0, 0.0);
    let id = b.projeto.desenhos().iter().next().unwrap().0;
    b.projeto
        .transacao("travar", |tx| {
            tx.alterar(id, |d: &mut Desenho2D| {
                d.documento.camadas.push(Camada::nova("TRAVADA"));
                d.documento.camada_mut("TRAVADA").unwrap().travada = true;
                d.documento.modelo[0].comuns.camada = "TRAVADA".into();
            })
        })
        .unwrap();
    b.planta.modelo_mudou();
    let antes = b.entidades();
    tudo_selecionado(&mut b);
    // A camada travada não entra na seleção: nada a mover.
    b.digitar("M");
    assert!(
        b.prompt().starts_with("Selecione objetos"),
        "{}",
        b.prompt()
    );
    b.digitar("ALL");
    b.digitar("");
    assert!(
        b.mensagens().contains("Nada selecionado"),
        "{}",
        b.mensagens()
    );
    assert_eq!(b.entidades(), antes);
    b.tecla(editor::planta::TeclaDeComando::Esc);
}

#[test]
fn arranjo_retangular_e_polar() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 10.0, 0.0);
    tudo_selecionado(&mut b);
    b.digitar_tudo(&["AR", "R", "2", "3", "100", "200"]);
    assert_eq!(b.quantas(), 6);
    let mut c = Banca::nova();
    linha_horizontal(&mut c, 100.0, 110.0, 0.0);
    tudo_selecionado(&mut c);
    c.digitar_tudo(&["ARRAYPOLAR", "0,0", "4", "360", ""]);
    assert_eq!(c.quantas(), 4);
}

#[test]
fn ordem_de_desenho_camada_cor_e_tipo_de_linha() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 1000.0, 0.0);
    linha_horizontal(&mut b, 0.0, 1000.0, 400.0);
    let ids = b.ids();
    b.com(|pl, m| pl.enquadrar_tudo(m));
    // Para trás (a opção T do `DR`) na segunda linha: ela passa a ser a primeira da lista.
    b.clicar(p(500.0, 400.0));
    b.digitar("DR");
    assert!(b.prompt().contains("Ordem de desenho"), "{}", b.prompt());
    b.digitar("T");
    assert_eq!(b.ids(), vec![ids[1], ids[0]], "{}", b.mensagens());
    // `TOFRONT` com a seleção prévia a leva de volta para a frente.
    b.clicar(p(500.0, 400.0));
    b.digitar("TOFRONT");
    assert_eq!(b.ids(), vec![ids[0], ids[1]], "{}", b.mensagens());
    // Cor.
    tudo_selecionado(&mut b);
    b.digitar_tudo(&["COR", "#FF8800"]);
    assert!(
        b.entidades()
            .iter()
            .all(|e| e.comuns.cor_rgb == Some(0xFF8800)),
        "{}",
        b.mensagens()
    );
    // Camada e tipo de linha que não existem: recusa e não muda nada.
    let antes = b.entidades();
    tudo_selecionado(&mut b);
    b.digitar_tudo(&["LA", "NAOEXISTE"]);
    assert_eq!(b.entidades(), antes, "{}", b.mensagens());
    assert_eq!(b.prompt(), "Comando:");
}

#[test]
fn match_properties_copia_a_cor() {
    let mut b = Banca::nova();
    linha_horizontal(&mut b, 0.0, 1000.0, 0.0);
    linha_horizontal(&mut b, 0.0, 1000.0, 400.0);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(500.0, 0.0));
    b.digitar_tudo(&["COR", "1"]);
    b.digitar("MA");
    b.clicar(p(500.0, 0.0));
    b.arrastar(p(-100.0, 300.0), p(1100.0, 500.0));
    b.digitar("");
    let cores: Vec<_> = b.entidades().iter().map(|e| e.comuns.cor).collect();
    assert_eq!(cores[0], 1);
    assert_eq!(cores[0], cores[1], "{cores:?} {}", b.mensagens());
}
