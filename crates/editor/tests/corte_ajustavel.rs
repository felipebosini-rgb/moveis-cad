//! O corte 3D ajustável na sessão: ligar, trocar a direção sem perder a posição de cada uma, o painel e a alça.
//! A regra pura (eixos, cotas, faixa) fica nos testes do próprio `corte_ajustavel.rs`.

use editor::exemplo::projeto_de_exemplo;
use editor::{DirecaoDoCorte, Sessao};
use modelo::Projeto;
use vista3d::ReferenciaObjeto;

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

/// Uma chapa qualquer do exemplo, para enquadrar a cena e achar a alça.
fn uma_chapa(s: &mut Sessao) {
    let cena = s.cena();
    let o = cena.objetos.first().expect("há chapas no exemplo");
    assert!(matches!(o.referencia, ReferenciaObjeto::Chapa { .. }));
}

#[test]
fn ligar_no_deitado_da_um_plano_horizontal_e_desligar_tira() {
    let mut s = sessao();
    assert!(s.corte_3d().is_none());
    s.alternar_corte_3d();
    let plano = s.corte_3d().expect("ligado corta");
    assert_eq!(plano.normal(), [0.0, 0.0, -1.0]);
    s.alternar_corte_3d();
    assert!(s.corte_3d().is_none());
}

#[test]
fn escolher_direcao_com_o_corte_desligado_so_guarda_a_escolha() {
    let mut s = sessao();
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeFrente);
    assert!(s.corte_3d().is_none());
    assert!(!s.corte_ajustavel().ligado());
    assert_eq!(s.painel_do_corte().direcao, DirecaoDoCorte::DeFrente);
    s.alternar_corte_3d();
    let plano = s.corte_3d().expect("ligado na direção guardada");
    assert_eq!(plano.normal(), [0.0, 1.0, 0.0]);
}

#[test]
fn posicao_de_cada_direcao_volta_ao_trocar_e_retornar() {
    let mut s = sessao();
    s.alternar_corte_3d();
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
    assert!(s.definir_posicao_do_corte(500.0));
    assert_eq!(s.painel_do_corte().posicao, 500.0);
    s.escolher_direcao_do_corte(DirecaoDoCorte::Deitado);
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
    assert_eq!(s.painel_do_corte().posicao, 500.0);
}

#[test]
fn painel_mostra_a_faixa_e_o_lado() {
    let mut s = sessao();
    s.alternar_corte_3d();
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
    let painel = s.painel_do_corte();
    assert!(painel.ligado);
    assert!(painel.faixa.is_some(), "a cena tem caixa, então há faixa");
    assert!(!painel.invertido);
    s.inverter_corte_3d();
    assert!(s.painel_do_corte().invertido);
}

#[test]
fn angulo_so_vale_com_o_inclinado_ativo() {
    let mut s = sessao();
    s.alternar_corte_3d();
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
    assert!(!s.definir_angulo_do_corte(30.0, 20.0));
    s.escolher_direcao_do_corte(DirecaoDoCorte::Inclinado);
    assert!(s.definir_angulo_do_corte(60.0, 30.0));
    let painel = s.painel_do_corte();
    assert_eq!(painel.inclinacao, 60.0);
    assert_eq!(painel.giro, 30.0);
    assert!(s.corte_3d().is_some());
}

#[test]
fn arrasto_da_alca_em_delado_segue_a_seta_com_e_sem_inverter() {
    let mut s = sessao();
    uma_chapa(&mut s);
    s.enquadrar_tudo();
    s.alternar_corte_3d();
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
    let (ax, ay) = s.alca_do_corte_px().expect("a alça aparece na tela");

    // Sem inverter: o arrasto move o plano ao longo da normal.
    let p0 = s.corte_3d().unwrap().ponto();
    assert!(s.iniciar_arrasto_alca_corte((ax, ay)));
    assert!(s.atualizar_arrasto_alca_corte((ax, ay + 60.0)));
    s.encerrar_arrasto_alca_corte();
    let p1 = s.corte_3d().unwrap().ponto();
    let andou_normal: [f64; 3] = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];

    // Invertido: a seta aponta para o outro lado, e o mesmo arrasto leva o plano para o mesmo sentido.
    s.inverter_corte_3d();
    let (bx, by) = s.alca_do_corte_px().expect("a alça continua na tela");
    assert!(s.iniciar_arrasto_alca_corte((bx, by)));
    assert!(s.atualizar_arrasto_alca_corte((bx, by + 60.0)));
    s.encerrar_arrasto_alca_corte();
    let p2 = s.corte_3d().unwrap().ponto();
    let andou_invertido: [f64; 3] = [p2[0] - p1[0], p2[1] - p1[1], p2[2] - p1[2]];

    let mesmo_sentido: f64 = andou_normal
        .iter()
        .zip(andou_invertido)
        .map(|(a, b)| a * b)
        .sum();
    assert!(
        mesmo_sentido > 0.0,
        "o plano andou para lados opostos: {andou_normal:?} e {andou_invertido:?}"
    );
}

#[test]
fn projeto_nao_muda_com_o_corte() {
    let mut s = sessao();
    let antes: Projeto = s.projeto().clone();
    s.alternar_corte_3d();
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeFrente);
    s.definir_posicao_do_corte(300.0);
    s.inverter_corte_3d();
    s.alternar_corte_3d();
    assert_eq!(s.projeto(), &antes);
}
