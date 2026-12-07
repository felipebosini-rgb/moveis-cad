//! Etapa 5C, grupo 3: DIM, TEXT, MTEXT, HATCH, ZOOM completo, PAN, alças e a prévia do comando.

mod planta_comum;

use editor::planta::TeclaDeComando;
use modelo::Forma2D;
use planta_comum::*;

#[test]
fn cota_linear_e_alinhada() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["DLI", "0,0", "1000,0", "500,300"]);
    let cotas = b
        .entidades()
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .count();
    assert_eq!(cotas, 1, "{}", b.mensagens());
    b.digitar_tudo(&["D", "0,0", "300,400", "100,100"]);
    let cotas = b
        .entidades()
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .count();
    assert_eq!(cotas, 2, "{}", b.mensagens());
    assert_eq!(b.passos_de_desfazer(), 2);
}

#[test]
fn texto_e_texto_de_varios_paragrafos() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["T", "10,10", "2,5", "0", "Cozinha"]);
    let achou = b.entidades().iter().any(|e| match &e.forma {
        Forma2D::Texto(t) => t.valor == "Cozinha" && (t.altura - 2.5).abs() < 1e-9,
        _ => false,
    });
    assert!(achou, "{}", b.mensagens());
    b.digitar_tudo(&["MT", "0,0", "100,50", "Sala de estar"]);
    assert!(
        b.entidades()
            .iter()
            .any(|e| matches!(e.forma, Forma2D::TextoMultilinha(_)))
    );
}

#[test]
fn hachura_dos_contornos_escolhidos() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["REC", "0,0", "1000,500"]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("H");
    b.digitar_tudo(&["P", "SOLID"]);
    b.clicar(p(1000.0, 250.0));
    b.digitar("");
    let hachuras = b
        .entidades()
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Hachura(_)))
        .count();
    assert_eq!(hachuras, 1, "{}", b.mensagens());
}

#[test]
fn zoom_janela_e_objeto() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "10000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar_tudo(&["Z", "W", "0,0", "1000,500"]);
    let (mn, mx) = b.planta.visao().caixa_visivel();
    assert!(
        mn.x <= 0.0 && mx.x >= 1000.0 && mx.x < 3000.0,
        "{mn:?} {mx:?}"
    );
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(5000.0, 0.0));
    b.digitar("Z O");
    let (_, mx) = b.planta.visao().caixa_visivel();
    assert!(mx.x >= 10000.0);
    // Fator inválido: avisa e não muda.
    let e = b.planta.visao().escala();
    b.digitar("Z -3");
    assert_eq!(b.planta.visao().escala(), e);
    assert!(b.prompt().starts_with("Canto da janela"), "{}", b.prompt());
    b.tecla(TeclaDeComando::Esc);
}

#[test]
fn alca_arrastada_move_a_ponta_em_um_passo() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(500.0, 0.0));
    let alcas = b.com(|pl, m| pl.alcas_da_selecao(m));
    assert!(alcas.len() >= 2, "uma linha tem ao menos as duas pontas");
    // Prévia durante o arrasto.
    let (pa, pb) = {
        let v = b.planta.visao();
        (v.para_tela(p(1000.0, 0.0)), v.para_tela(p(1000.0, 300.0)))
    };
    use editor::mouse::Modificadores;
    use editor::planta::BotaoDoMouse;
    b.com(|pl, m| pl.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM));
    b.com(|pl, m| pl.mover_mouse(m, pb, Modificadores::NENHUM));
    let q = b.com(|pl, m| pl.quadro(m));
    assert!(!q.previa.is_empty(), "o arrasto mostra a prévia");
    assert_eq!(b.quantas(), 1);
    b.com(|pl, m| pl.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM));
    let l = b.linhas();
    assert!(perto(l[0].1, p(1000.0, 300.0)), "{l:?}");
    assert_eq!(b.passos_de_desfazer(), 2, "o desenho e a alça");
    b.tecla(TeclaDeComando::CtrlZ);
    assert!(perto(b.linhas()[0].1, p(1000.0, 0.0)));
}

#[test]
fn quadro_traz_marcador_elastico_e_previa() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("L");
    b.digitar("1000,0");
    // O cursor perto da ponta (1000,0) captura a ponta.
    let px = b.planta.visao().para_tela(p(1002.0, 3.0));
    b.com(|pl, m| pl.mover_mouse(m, px, editor::mouse::Modificadores::NENHUM));
    let q = b.com(|pl, m| pl.quadro(m));
    assert!(q.marcador.is_some(), "o marcador de captura aparece");
    assert!(q.elastico.is_some());
    assert!(!q.previa.is_empty());
    assert_eq!(q.prompt, b.prompt());
    assert!(q.fundo.is_none());
    b.tecla(TeclaDeComando::Esc);
}
