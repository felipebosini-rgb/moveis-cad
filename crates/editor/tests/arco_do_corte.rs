//! O arco de girar o corte: pega, gira de 15 em 15 em volta da vertical, mantém o centro no plano, volta com o Esc
//! e some onde não cabe. A conta de encaixe e de desembrulho fica nos testes do próprio arquivo
//! `sessao/arco_do_corte.rs`.

use editor::camera::{TipoProjecao, VistaPronta};
use editor::exemplo::projeto_de_exemplo;
use editor::sessao::Ferramenta;
use editor::{ArcoDoCorte, DirecaoDoCorte, Sessao};

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

/// Liga o corte na direção dada (com o ângulo, no Inclinado), na vista isométrica em perspectiva, enquadrado.
fn preparar(direcao: DirecaoDoCorte, angulo: Option<(f64, f64)>) -> Sessao {
    let mut s = sessao();
    s.definir_projecao(TipoProjecao::Perspectiva);
    s.definir_vista(VistaPronta::Isometrica);
    s.definir_viewport(1000.0, 700.0);
    s.escolher_direcao_do_corte(direcao);
    if let Some((inclinacao, giro)) = angulo {
        assert!(
            s.definir_angulo_do_corte(inclinacao, giro),
            "o ângulo não pegou"
        );
    }
    s.alternar_corte_3d();
    s.enquadrar_tudo();
    s
}

/// O arco na tela (ele tem de existir).
fn arco(s: &mut Sessao) -> ArcoDoCorte {
    s.arco_do_corte().expect("há arco")
}

/// Diferença angular (graus) trazida para (−180, 180].
fn dif(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

// Índices dos pontos do arco: o ponto de índice k é o ângulo g − 50 + 5k. Índice 10 é o meio (g), 13 é g + 15, 16 é
// g + 30 e 4 é g − 30. Em De frente e De lado a seta cobre o meio do arco, então os testes de lá começam em 13.

#[test]
fn arco_tem_21_pontos_e_pega_no_meio() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    let a = arco(&mut s);
    assert_eq!(a.pontos.len(), 21);
    assert!(a.pega, "na ferramenta Selecionar o arco pega");
    let meio = a.pontos[10];
    assert!(
        s.iniciar_arrasto_arco_corte(meio),
        "o meio do arco não pegou"
    );
    assert!(s.arrastando_arco_corte());
    s.encerrar_arrasto_arco_corte();
}

#[test]
fn arrastar_para_30_dá_giro_30_e_para_menos_30_dá_330_com_o_centro_no_plano() {
    for (indice, esperado) in [(16_usize, 30.0), (4, 330.0)] {
        let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
        let a = arco(&mut s);
        assert!(s.iniciar_arrasto_arco_corte(a.pontos[10]));
        assert!(s.atualizar_arrasto_arco_corte(a.pontos[indice], false));
        let giro = s.corte_ajustavel().giro();
        assert!(
            dif(giro, esperado).abs() < 1e-6,
            "giro {giro}, esperado {esperado}"
        );
        // O centro fica no plano: a âncora guardada cai a zero de distância do plano de corte.
        let centro = s.corte_ajustavel().ancora_do_giro().expect("há âncora");
        let plano = s.corte_3d().expect("corte ligado");
        assert!(plano.distancia(centro).abs() < 1e-6);
        s.encerrar_arrasto_arco_corte();
    }
}

#[test]
fn arrastar_15_em_de_frente_vira_inclinado_com_giro_15_e_centro_no_plano() {
    let mut s = preparar(DirecaoDoCorte::DeFrente, None);
    let a = arco(&mut s);
    assert!(s.iniciar_arrasto_arco_corte(a.pontos[13]));
    // Índice 16 é a = 0 + 30: o acumulado é 15 e o giro encaixa em 15.
    assert!(s.atualizar_arrasto_arco_corte(a.pontos[16], false));
    let c = s.corte_ajustavel();
    assert_eq!(c.direcao(), DirecaoDoCorte::Inclinado);
    assert_eq!(c.inclinacao(), 90.0);
    assert!((c.giro() - 15.0).abs() < 1e-6, "giro {}", c.giro());
    let centro = c.ancora_do_giro().expect("há âncora");
    let plano = s.corte_3d().expect("corte ligado");
    assert!(plano.distancia(centro).abs() < 1e-6);
    s.encerrar_arrasto_arco_corte();
}

#[test]
fn clique_sem_mover_em_de_frente_nao_muda_o_corte() {
    let mut s = preparar(DirecaoDoCorte::DeFrente, None);
    let antes = *s.corte_ajustavel();
    let a = arco(&mut s);
    assert!(s.iniciar_arrasto_arco_corte(a.pontos[13]));
    assert!(!s.atualizar_arrasto_arco_corte(a.pontos[13], false));
    s.encerrar_arrasto_arco_corte();
    assert_eq!(*s.corte_ajustavel(), antes);
}

#[test]
fn esc_volta_o_corte_inteiro_nas_tres_direcoes() {
    for direcao in [
        DirecaoDoCorte::DeFrente,
        DirecaoDoCorte::DeLado,
        DirecaoDoCorte::Inclinado,
    ] {
        let angulo = (direcao == DirecaoDoCorte::Inclinado).then_some((45.0, 0.0));
        let mut s = preparar(direcao, angulo);
        let antes = *s.corte_ajustavel();
        let a = arco(&mut s);
        assert!(
            s.iniciar_arrasto_arco_corte(a.pontos[13]),
            "{direcao:?}: não pegou"
        );
        let a16 = arco(&mut s).pontos[16];
        assert!(
            s.atualizar_arrasto_arco_corte(a16, false),
            "{direcao:?}: não girou"
        );
        assert!(
            s.cancelar_arrasto_arco_corte(),
            "{direcao:?}: o Esc não cancelou"
        );
        assert_eq!(
            *s.corte_ajustavel(),
            antes,
            "{direcao:?}: o Esc não voltou tudo"
        );
    }
}

#[test]
fn deitado_realista_e_fita_nao_tem_arco_que_pegue() {
    let mut s = preparar(DirecaoDoCorte::Deitado, None);
    assert!(s.arco_do_corte().is_none(), "no Deitado não há arco");

    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let a = arco(&mut s);
    assert!(!a.pega, "fora de Selecionar o arco não pega");
    let meio = a.pontos[10];
    assert!(!s.sobre_o_arco_do_corte(meio));
    assert!(!s.iniciar_arrasto_arco_corte(meio));
}
