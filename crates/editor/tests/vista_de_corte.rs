//! A vista 2D do corte 3D na sessão (PR 2 das linhas ocultas): o pedido, o cálculo sem GPU e a gravação como
//! desenho 2D próprio, aberto na Planta.

use editor::exemplo::projeto_de_exemplo;
use editor::planta::QueMostrar;
use editor::{Aba, Sessao};
use modelo::DonoDesenho;

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

#[test]
fn pedido_recusa_sem_corte_ligado_e_escala_fora_da_faixa() {
    let mut s = sessao();
    let erro = s
        .preparar_vista_de_corte(50, false, "16/12/2026 10:00")
        .expect_err("sem o corte 3D não há vista");
    assert!(erro.contains("Ligue o corte 3D"), "{erro}");

    s.alternar_corte_3d();
    assert!(s.preparar_vista_de_corte(50, false, "x").is_ok());
    for ruim in [0, 1001] {
        let erro = s
            .preparar_vista_de_corte(ruim, false, "x")
            .expect_err("escala fora de 1 a 1000");
        assert!(erro.contains("não existe"), "{erro}");
    }
}

#[test]
fn pedido_leva_a_cena_do_projeto_e_a_escala_escolhida() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let pedido = s
        .preparar_vista_de_corte(20, true, "16/12/2026 10:00")
        .expect("pedido com o corte ligado");
    assert_eq!(pedido.opcoes.escala, 20);
    assert!(pedido.opcoes.beyond);
    assert!(!pedido.malhas.is_empty(), "o exemplo tem chapas");
    // A cena de cada objeto entra como malha em mm: o número de malhas é o de objetos da cena.
    assert_eq!(pedido.malhas.len(), s.cena().objetos.len());
}

#[test]
fn vista_calculada_vira_desenho_proprio_e_abre_na_planta() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let desenhos_antes = s.projeto().desenhos().iter().count();
    let pedido = s
        .preparar_vista_de_corte(50, false, "16/12/2026 10:00")
        .expect("pedido");
    let vista = pedido.calcular().expect("o exemplo sai sem erro");
    assert_eq!(vista.nome, "Corte 3D (16/12/2026 10:00)");

    let (id, avisos) = s
        .guardar_vista_de_corte(vista, 50)
        .expect("gravação do desenho");
    assert!(
        avisos.is_empty(),
        "o exemplo fica longe do teto: {avisos:?}"
    );

    // Um desenho novo, dono do projeto, com o nome da vista.
    assert_eq!(s.projeto().desenhos().iter().count(), desenhos_antes + 1);
    let desenho = s.projeto().obter(id).expect("o desenho gravado");
    assert_eq!(desenho.dono, DonoDesenho::Projeto);
    assert_eq!(desenho.nome, "Corte 3D (16/12/2026 10:00)");
    // A escala foi posta no desenho (unidade em mm e tipos de linha na escala 1:50).
    assert_eq!(desenho.documento.unidade, 4);
    assert_eq!(desenho.documento.escala_tipos_linha, 50.0);

    // Abre na Planta, com o desenho livre escolhido e só ele.
    assert_eq!(s.abas().ativa(), Aba::Planta);
    assert_eq!(s.planta().que_mostrar(), QueMostrar::Desenho);
    assert_eq!(s.planta().desenho_livre(s.projeto()), Some(id));
}

#[test]
fn guardar_a_vista_e_um_passo_de_desfazer() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let vista = s
        .preparar_vista_de_corte(50, false, "h")
        .expect("pedido")
        .calcular()
        .expect("vista");
    let antes = s.projeto().desenhos().iter().count();
    s.guardar_vista_de_corte(vista, 50).expect("gravação");
    assert_eq!(s.projeto().desenhos().iter().count(), antes + 1);
    assert!(s.desfazer().is_some());
    assert_eq!(s.projeto().desenhos().iter().count(), antes);
}

#[test]
fn projeto_so_para_leitura_nao_pede_nem_guarda() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let vista = s
        .preparar_vista_de_corte(50, false, "h")
        .expect("pedido")
        .calcular()
        .expect("vista");
    s.definir_somente_leitura(true);
    assert!(s.preparar_vista_de_corte(50, false, "h").is_err());
    assert!(s.guardar_vista_de_corte(vista, 50).is_err());
}
