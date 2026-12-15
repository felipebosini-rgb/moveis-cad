//! As caixas P99 da planta são calculadas uma vez por geração, não a cada quadro (R9 da revisão do
//! PR 136): o cálculo lê e desserializa os laudos dos blocos em quarentena.

use editor::Sessao;
use modelo::Projeto;

#[test]
fn caixas_p99_nao_se_recalculam_a_cada_quadro_da_planta() {
    let mut s = Sessao::com_projeto(Projeto::novo("caixas P99"));
    for _ in 0..3 {
        s.planta_com(|_, _| ());
    }
    assert_eq!(
        s.caixas_p99_calculos(),
        1,
        "três quadros sem mudança = um cálculo"
    );
}

#[test]
fn caixas_p99_se_refazem_quando_a_planta_recebe_laudos_pendentes() {
    let mut s = Sessao::com_projeto(Projeto::novo("caixas P99"));
    s.planta_com(|_, _| ());
    assert_eq!(s.caixas_p99_calculos(), 1);
    // A chegada de laudos em segundo plano (cena importada e laudo pendente) muda o que as caixas leem,
    // sem subir a versão do projeto: a planta tem de perceber.
    s.receber_laudos_pendentes(Vec::new());
    s.planta_com(|_, _| ());
    assert_eq!(s.caixas_p99_calculos(), 2);
    s.planta_com(|_, _| ());
    assert_eq!(
        s.caixas_p99_calculos(),
        2,
        "sem nova chegada, não recalcula"
    );
}
