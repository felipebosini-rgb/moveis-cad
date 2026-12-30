//! O corte 3D ajustável na sessão: ligar, trocar a direção sem perder a posição de cada uma, o painel e a alça.
//! A regra pura (eixos, cotas, faixa, âncora do giro) fica nos testes do próprio `corte_ajustavel.rs`.

use editor::exemplo::projeto_de_exemplo;
use editor::{DirecaoDoCorte, Sessao};
use modelo::{PortasDaGeladeira, Projeto, TipoParametrico};
use vista3d::{PlanoDeCorte, ReferenciaObjeto};

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

/// Uma chapa qualquer do exemplo, para enquadrar a cena e achar a alça.
fn uma_chapa(s: &mut Sessao) {
    let cena = s.cena();
    let o = cena.objetos.first().expect("há chapas no exemplo");
    assert!(matches!(o.referencia, ReferenciaObjeto::Chapa { .. }));
}

/// Um objeto de cena sem catálogo: a geladeira duplex da receita padrão.
fn geladeira() -> modelo::ObjetoParametrico {
    objetos::padrao(&TipoParametrico::Geladeira {
        portas: PortasDaGeladeira::Duplex,
    })
}

/// O ponto do plano mais perto do centro: a âncora que o giro usa.
fn mais_perto_do_centro(plano: &PlanoDeCorte, centro: [f64; 3]) -> [f64; 3] {
    let (n, p) = (plano.normal(), plano.ponto());
    let d = (centro[0] - p[0]) * n[0] + (centro[1] - p[1]) * n[1] + (centro[2] - p[2]) * n[2];
    [
        centro[0] - n[0] * d,
        centro[1] - n[1] * d,
        centro[2] - n[2] * d,
    ]
}

/// Arrasta a alça `(dx, dy)` px a partir de onde ela está agora e devolve quanto ela andou na tela, `(dx, dy)`.
fn arrasta_alca(s: &mut Sessao, dx: f64, dy: f64) -> (f64, f64) {
    let (x, y) = s.alca_do_corte_px().expect("a alça aparece na tela");
    assert!(
        s.iniciar_arrasto_alca_corte((x, y)),
        "a alça não pegou em ({x}, {y})"
    );
    assert!(s.atualizar_arrasto_alca_corte((x + dx, y + dy)));
    s.encerrar_arrasto_alca_corte();
    let (x2, y2) = s.alca_do_corte_px().expect("a alça continua na tela");
    (x2 - x, y2 - y)
}

/// A alça tem de andar para o mesmo lado do ponteiro. Em Deitado, +60 px em y desce a alça na tela: delta y > 0. Em
/// DeLado, a seta não tem direção fixa na tela (vista Iso): sonda-se +60 px em y, e depois arrasta-se o mesmo
/// comprimento ao longo do andamento da alça; o produto escalar do andamento com o ponteiro tem de ser positivo.
fn exige_mesmo_sentido(s: &mut Sessao, deitado: bool, rotulo: &str) {
    let (bx, by) = arrasta_alca(s, 0.0, 60.0);
    if deitado {
        assert!(
            by > 0.0,
            "{rotulo}: a alça foi para y = {by} com o ponteiro em +60 px em y"
        );
        return;
    }
    let n = (bx * bx + by * by).sqrt();
    assert!(n > 1e-6, "{rotulo}: a sonda não moveu a alça");
    let (dx, dy) = (bx / n * 60.0, by / n * 60.0);
    let (ex, ey) = arrasta_alca(s, dx, dy);
    assert!(
        ex * dx + ey * dy > 0.0,
        "{rotulo}: a alça andou ({ex}, {ey}) com o ponteiro em ({dx}, {dy})"
    );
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
fn arrasto_da_alca_anda_no_sentido_do_ponteiro_em_deitado_e_delado_com_e_sem_inverter() {
    let mut s = sessao();
    uma_chapa(&mut s);
    s.enquadrar_tudo();
    s.alternar_corte_3d();
    exige_mesmo_sentido(&mut s, true, "Deitado normal");
    s.inverter_corte_3d();
    exige_mesmo_sentido(&mut s, true, "Deitado invertido");
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
    exige_mesmo_sentido(&mut s, false, "DeLado invertido");
    s.inverter_corte_3d();
    exige_mesmo_sentido(&mut s, false, "DeLado normal");
}

#[test]
fn inverter_escolher_e_alternar_soltam_o_arrasto_em_curso() {
    let mut s = sessao();
    uma_chapa(&mut s);
    s.enquadrar_tudo();
    s.alternar_corte_3d();
    let pegar = |s: &mut Sessao| {
        let (x, y) = s.alca_do_corte_px().expect("a alça aparece na tela");
        assert!(s.iniciar_arrasto_alca_corte((x, y)));
        assert!(s.arrastando_alca_corte());
    };
    pegar(&mut s);
    s.inverter_corte_3d();
    assert!(!s.arrastando_alca_corte());
    pegar(&mut s);
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
    assert!(!s.arrastando_alca_corte());
    pegar(&mut s);
    s.alternar_corte_3d();
    assert!(!s.arrastando_alca_corte());
}

#[test]
fn ligado_numa_cena_vazia_a_cota_nasce_com_a_primeira_caixa() {
    let mut s = Sessao::nova();
    assert!(s.cena().caixa().e_vazia());
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
    s.alternar_corte_3d();
    s.inserir_objeto_parametrico(geladeira(), None)
        .expect("insere o objeto");
    let caixa = s.cena().caixa();
    assert!(!caixa.e_vazia());
    let plano = s.corte_3d().expect("ligado");
    // DeLado: o plano passa pelo meio da caixa da cena.
    assert!(plano.distancia(caixa.centro()).abs() < 1e-6);
}

#[test]
fn painel_antes_de_ligar_e_igual_ao_de_depois_numa_cena_de_900() {
    let mut s = Sessao::nova();
    let mut receita = geladeira();
    receita.medida_mm = [600.0, 600.0, 900.0];
    s.inserir_objeto_parametrico(receita, None)
        .expect("insere o objeto de 900 mm");
    let caixa = s.cena().caixa();
    assert!(
        (caixa.max[2] - caixa.min[2] - 900.0).abs() < 1e-3,
        "altura {} com min {:?} max {:?}",
        caixa.max[2] - caixa.min[2],
        caixa.min,
        caixa.max
    );
    let antes = s.painel_do_corte();
    s.alternar_corte_3d();
    let depois = s.painel_do_corte();
    assert_eq!(antes.posicao, depois.posicao);
    assert_eq!(antes.faixa, depois.faixa);
    assert!(caixa.min[2].abs() < 1e-3, "a caixa parte do piso");
    assert!((depois.posicao - 450.0).abs() < 1e-3, "{}", depois.posicao);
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

#[test]
fn inclinado_com_a_cena_vazia_nao_prende_o_plano_na_origem() {
    let mut s = Sessao::nova();
    s.escolher_direcao_do_corte(DirecaoDoCorte::Inclinado);
    assert!(s.definir_angulo_do_corte(30.0, 0.0));
    assert_eq!(s.painel_do_corte().inclinacao, 30.0);
    s.alternar_corte_3d();
    s.inserir_objeto_parametrico(geladeira(), None)
        .expect("insere o objeto");
    let caixa = s.cena().caixa();
    let plano = s.corte_3d().expect("ligado");
    assert!(plano.distancia(caixa.centro()).abs() < 1e-6);
}

#[test]
fn a_ancora_do_giro_se_solta_quando_a_cena_e_remontada() {
    let mut s = sessao();
    uma_chapa(&mut s);
    s.enquadrar_tudo();
    s.alternar_corte_3d();
    s.escolher_direcao_do_corte(DirecaoDoCorte::Inclinado);
    // Com a cota fora do centro, a âncora do primeiro giro é o ponto do plano mais perto dele.
    assert!(s.definir_posicao_do_corte(500.0));
    assert!(s.definir_angulo_do_corte(30.0, 0.0));
    assert!(s.definir_angulo_do_corte(30.0, 45.0));
    let centro = s.cena().caixa().centro();
    let antes = s.corte_3d().expect("ligado");
    let esperado = mais_perto_do_centro(&antes, centro);
    // Remonta a cena: o próximo giro pega o ponto novo, não o guardado.
    s.alternar_mostrar_a_demolir();
    assert!(s.definir_angulo_do_corte(30.0, 90.0));
    let depois = s.corte_3d().expect("ligado");
    assert!(
        depois.distancia(esperado).abs() < 1e-6,
        "o giro depois da remontagem não passou pelo ponto novo: {}",
        depois.distancia(esperado)
    );
}

#[test]
fn inclinado_repetir_o_angulo_nao_muda_a_posicao_e_girar_e_voltar_devolve_500() {
    let mut s = sessao();
    uma_chapa(&mut s);
    s.enquadrar_tudo();
    s.alternar_corte_3d();
    s.escolher_direcao_do_corte(DirecaoDoCorte::Inclinado);
    assert!(s.definir_angulo_do_corte(30.0, 0.0));
    assert!(s.definir_posicao_do_corte(500.0));
    assert!((s.painel_do_corte().posicao - 500.0).abs() < 1e-6);
    assert!(s.definir_angulo_do_corte(30.0, 0.0));
    assert!(
        (s.painel_do_corte().posicao - 500.0).abs() < 1e-6,
        "repetir o mesmo ângulo mudou a posição: {}",
        s.painel_do_corte().posicao
    );
    assert!(s.definir_angulo_do_corte(30.0, 45.0));
    assert!(s.definir_angulo_do_corte(30.0, 0.0));
    assert!((s.painel_do_corte().posicao - 500.0).abs() < 1e-6);
}
