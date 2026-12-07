//! Correções da revisão independente do PR 41 (etapa 5, PR 2). Cada teste nasceu de uma sonda
//! da revisão (`sondas-pr41/tests/s0N_*.rs`) que falhava antes da correção.

use editor::Sessao;
use editor::planta::TeclaDeComando;
use modelo::{Forma2D, Ponto2D, Projeto};

fn linhas(s: &Sessao) -> usize {
    s.projeto()
        .desenhos()
        .iter()
        .flat_map(|(_, d)| d.documento.modelo.iter())
        .filter(|e| matches!(e.forma, Forma2D::Linha(_)))
        .count()
}

// ------------------------------------------------------------------------------ achado 1

/// Roteiro: linha A, linha B, OFFSET (um deslocamento), desfazer DE FORA (barra ou 3D), opção
/// `U` do comando. Devolve (linhas depois do U, linhas no fim, o que o refazer refez).
fn roteiro_desfazer_por_fora(pela_barra: bool) -> (usize, usize, Option<String>) {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, editor::planta::OpcaoDeVista::DesenhoLivre, None)
            .ok();
    });
    s.planta_com(|p, m| {
        for t in ["L", "0,0", "1000,0", ""] {
            p.linha_enter(m, t);
        }
    });
    s.planta_com(|p, m| {
        for t in ["L", "0,500", "1000,500", ""] {
            p.linha_enter(m, t);
        }
        p.enquadrar_tudo(m);
    });
    assert_eq!(linhas(&s), 2);
    s.planta_com(|p, m| {
        p.linha_enter(m, "O");
        p.linha_enter(m, "100");
        p.clicar_em(m, Ponto2D::novo(500.0, 500.0), Default::default());
        p.clicar_em(m, Ponto2D::novo(500.0, 900.0), Default::default());
    });
    assert_eq!(
        linhas(&s),
        3,
        "{:?}",
        s.planta().linha_de_comando().linhas()
    );
    assert!(s.planta().comando_ativo().is_some(), "o OFFSET continua");
    if pela_barra {
        s.planta_com(|p, m| p.desfazer_do_projeto(m));
    } else {
        s.desfazer();
    }
    assert_eq!(linhas(&s), 2, "o deslocamento saiu");
    s.planta_com(|p, m| p.linha_enter(m, "U"));
    let depois_do_u = linhas(&s);
    s.planta_com(|p, m| {
        p.clicar_em(m, Ponto2D::novo(500.0, 0.0), Default::default());
        p.clicar_em(m, Ponto2D::novo(500.0, -300.0), Default::default());
        p.tecla(m, TeclaDeComando::Esc);
    });
    let refeito = s.refazer();
    (depois_do_u, linhas(&s), refeito)
}

#[test]
fn desfazer_de_fora_no_meio_do_comando_nao_deixa_o_u_desfazer_o_que_veio_antes() {
    for pela_barra in [true, false] {
        let (depois_do_u, fim, refeito) = roteiro_desfazer_por_fora(pela_barra);
        let via = if pela_barra { "barra" } else { "vista 3D" };
        assert_eq!(
            depois_do_u, 2,
            "pela {via}: o U desfez a linha B (antes do comando)"
        );
        assert_eq!(fim, 3, "pela {via}: o deslocamento seguinte grava um passo");
        assert_eq!(refeito, None, "pela {via}: nada a refazer depois de gravar");
    }
}

fn livre() -> Sessao {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, editor::planta::OpcaoDeVista::DesenhoLivre, None)
            .ok();
    });
    s
}

fn digitar(s: &mut Sessao, textos: &[&str]) {
    s.planta_com(|p, m| {
        for t in textos {
            p.linha_enter(m, t);
        }
    });
}

fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Default::default()));
}

#[test]
fn ctrl_z_do_comando_depois_do_desfazer_de_fora_nao_passa_do_que_o_comando_gravou() {
    let mut s = livre();
    digitar(&mut s, &["L", "0,0", "1000,0", ""]);
    digitar(&mut s, &["L", "0,500", "1000,500", ""]);
    s.planta_com(|p, m| p.enquadrar_tudo(m));
    digitar(&mut s, &["O", "100"]);
    clicar(&mut s, 500.0, 500.0);
    clicar(&mut s, 500.0, 900.0);
    assert_eq!(linhas(&s), 3);
    s.planta_com(|p, m| p.desfazer_do_projeto(m));
    assert_eq!(linhas(&s), 2);
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::CtrlZ));
    assert_eq!(linhas(&s), 2, "o Ctrl+Z do OFFSET desfez a linha de antes do comando");
    assert!(s.planta().comando_ativo().is_some(), "o comando continua");
}

#[test]
fn desfazer_do_comando_continua_valendo_para_os_passos_dele_e_refazer_de_fora_o_reabilita() {
    let mut s = livre();
    digitar(&mut s, &["L", "0,0", "1000,0", ""]);
    digitar(&mut s, &["L", "0,500", "1000,500", ""]);
    s.planta_com(|p, m| p.enquadrar_tudo(m));
    digitar(&mut s, &["O", "100"]);
    clicar(&mut s, 500.0, 500.0);
    clicar(&mut s, 500.0, 900.0); // 1o deslocamento: 3 linhas
    clicar(&mut s, 500.0, 600.0);
    clicar(&mut s, 500.0, 300.0); // 2o deslocamento: 4 linhas
    assert_eq!(linhas(&s), 4);
    digitar(&mut s, &["U"]);
    assert_eq!(linhas(&s), 3, "U desfaz o último deslocamento");
    // Desfazer de fora do primeiro deslocamento; o refazer de fora o traz de volta.
    s.planta_com(|p, m| p.desfazer_do_projeto(m));
    assert_eq!(linhas(&s), 2);
    s.planta_com(|p, m| p.refazer_do_projeto(m));
    assert_eq!(linhas(&s), 3);
    digitar(&mut s, &["U"]);
    assert_eq!(linhas(&s), 2, "o passo do comando refeito por fora volta a valer");
    digitar(&mut s, &["U"]);
    assert_eq!(linhas(&s), 2, "o passo seguinte é de antes do comando: não é tocado");
}
