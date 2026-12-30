//! A seta do corte 3D: pega em qualquer ponto dela, segue o ponteiro com exatidão, não pega quando o eixo aponta
//! para o olho, sai da cena e volta com o zoom. A conta pura (`t_no_eixo`) fica nos testes do próprio arquivo
//! `sessao/seta_do_corte.rs`.

use editor::camera::{TipoProjecao, VistaPronta};
use editor::exemplo::projeto_de_exemplo;
use editor::sessao::Ferramenta;
use editor::{DirecaoDoCorte, Sessao, SetaDoCorte, SituacaoDaSeta};
use vista3d::ModoVista;
use vista3d::matematica::{Caixa3, V3, dot, escalar, somar, subtrair};

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

/// Liga o corte na direção dada (com o ângulo, no Inclinado), na vista e na projeção dadas, e inverte se pedido.
fn preparar(
    s: &mut Sessao,
    vista: VistaPronta,
    projecao: TipoProjecao,
    direcao: DirecaoDoCorte,
    angulo: Option<f64>,
    inverter: bool,
) {
    s.definir_projecao(projecao);
    s.definir_vista(vista);
    s.escolher_direcao_do_corte(direcao);
    if let Some(graus) = angulo {
        assert!(s.definir_angulo_do_corte(graus, 0.0), "o ângulo não pegou");
    }
    s.alternar_corte_3d();
    if inverter {
        s.inverter_corte_3d();
    }
}

/// A seta que pega, com a situação conferida.
fn seta_livre(s: &mut Sessao) -> SetaDoCorte {
    let seta = s.seta_do_corte().expect("há seta");
    assert_eq!(seta.situacao, SituacaoDaSeta::Livre);
    seta
}

/// O sentido, em pixels, da ponta `+e` a partir da base, unitário.
fn sentido_mais(seta: &SetaDoCorte) -> (f64, f64) {
    let (dx, dy) = (
        seta.ponta_mais.0 - seta.base.0,
        seta.ponta_mais.1 - seta.base.1,
    );
    let n = (dx * dx + dy * dy).sqrt();
    (dx / n, dy / n)
}

fn distancia(p: (f64, f64), q: (f64, f64)) -> f64 {
    ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
}

/// O ponto do plano mais perto do centro da caixa: o `A` da seta quando a base está na tela.
fn mais_perto_do_centro(s: &mut Sessao) -> V3 {
    let plano = s.corte_3d().expect("corte ligado");
    let caixa: Caixa3 = s.cena().caixa();
    let (n, p0, c) = (plano.normal(), plano.ponto(), caixa.centro());
    let d = dot(subtrair(c, p0), n);
    somar(c, escalar(n, -d))
}

#[test]
fn pegar_na_base_e_levar_ao_ponto_a_mais_300_soma_300_mm() {
    let cameras = [
        (VistaPronta::Isometrica, TipoProjecao::Perspectiva),
        (VistaPronta::Direita, TipoProjecao::Perspectiva),
        (VistaPronta::Esquerda, TipoProjecao::Perspectiva),
        (VistaPronta::Isometrica, TipoProjecao::Paralela),
    ];
    let direcoes = [
        (DirecaoDoCorte::Deitado, None),
        (DirecaoDoCorte::DeFrente, None),
        (DirecaoDoCorte::DeLado, None),
        (DirecaoDoCorte::Inclinado, Some(30.0)),
        (DirecaoDoCorte::Inclinado, Some(40.0)),
    ];
    let mut rodaram = 0;
    for (vista, projecao) in cameras {
        for (direcao, angulo) in direcoes {
            for inverter in [false, true] {
                let mut s = sessao();
                preparar(&mut s, vista, projecao, direcao, angulo, inverter);
                let seta = s.seta_do_corte().expect("há seta");
                if seta.situacao != SituacaoDaSeta::Livre {
                    continue;
                }
                let a = mais_perto_do_centro(&mut s);
                let e = s.corte_ajustavel().eixo();
                let (l, alt) = s.viewport();
                let alvo = s
                    .camera_vista()
                    .projetar(somar(a, escalar(e, 300.0)), l, alt)
                    .expect("o ponto A + 300·e aparece na tela");
                let c0 = s.corte_ajustavel().cota();
                assert!(
                    s.iniciar_arrasto_alca_corte(seta.base),
                    "não pegou em {vista:?} {direcao:?} inverter={inverter}"
                );
                assert!(s.atualizar_arrasto_alca_corte((alvo.0, alvo.1)));
                s.encerrar_arrasto_alca_corte();
                let c1 = s.corte_ajustavel().cota();
                assert!(
                    (c1 - c0 - 300.0).abs() <= 0.5,
                    "{vista:?} {direcao:?} inverter={inverter}: a cota foi de {c0} para {c1}"
                );
                rodaram += 1;
            }
        }
    }
    assert!(rodaram >= 12, "só rodaram {rodaram} combinações");
}

#[test]
fn pegar_a_60_px_da_base_nao_da_pulo() {
    let mut s = sessao();
    preparar(
        &mut s,
        VistaPronta::Isometrica,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Deitado,
        None,
        false,
    );
    let seta = seta_livre(&mut s);
    let (ux, uy) = sentido_mais(&seta);
    let esc = s.escala();
    let sobre = (seta.base.0 + ux * 60.0 * esc, seta.base.1 + uy * 60.0 * esc);
    let c0 = s.corte_ajustavel().cota();
    assert!(s.iniciar_arrasto_alca_corte(sobre), "a 60 px não pegou");
    assert!(
        !s.atualizar_arrasto_alca_corte(sobre),
        "no mesmo ponto a cota não deveria mudar"
    );
    assert_eq!(s.corte_ajustavel().cota(), c0);
    s.encerrar_arrasto_alca_corte();
}

#[test]
fn fora_da_seta_nao_pega_e_a_8_px_pega() {
    let mut s = sessao();
    preparar(
        &mut s,
        VistaPronta::Isometrica,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Deitado,
        None,
        false,
    );
    let seta = seta_livre(&mut s);
    let (ux, uy) = sentido_mais(&seta);
    let (px, py) = (-uy, ux);
    let esc = s.escala();
    let longe = (seta.base.0 + px * 15.0 * esc, seta.base.1 + py * 15.0 * esc);
    assert!(!s.sobre_a_seta_do_corte(longe));
    assert!(!s.iniciar_arrasto_alca_corte(longe));
    let perto = (seta.base.0 + px * 8.0 * esc, seta.base.1 + py * 8.0 * esc);
    assert!(s.iniciar_arrasto_alca_corte(perto), "a 8 px não pegou");
    s.encerrar_arrasto_alca_corte();
}

#[test]
fn vista_de_topo_com_deitado_nao_pega_e_nao_tem_nan() {
    let mut s = sessao();
    preparar(
        &mut s,
        VistaPronta::Topo,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Deitado,
        None,
        false,
    );
    let seta = s.seta_do_corte().expect("a seta existe, mas não pega");
    assert_eq!(seta.situacao, SituacaoDaSeta::EixoParaOOlho);
    for p in [seta.base, seta.ponta_mais, seta.ponta_menos] {
        assert!(
            p.0.is_finite() && p.1.is_finite(),
            "ponto sem número: {p:?}"
        );
    }
    assert!(!s.iniciar_arrasto_alca_corte(seta.base));
}

#[test]
fn ferramenta_fita_nao_pega_e_realista_nao_tem_seta() {
    let mut s = sessao();
    preparar(
        &mut s,
        VistaPronta::Isometrica,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Deitado,
        None,
        false,
    );
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let seta = s.seta_do_corte().expect("há seta");
    assert_eq!(seta.situacao, SituacaoDaSeta::OutraFerramenta);
    assert!(!s.iniciar_arrasto_alca_corte(seta.base));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.definir_modo_vista(ModoVista::Realista);
    assert!(s.seta_do_corte().is_none());
}

#[test]
fn arrastar_alem_da_cena_para_no_fim_mais_50_mm_e_fora_da_cena_nao_pula() {
    let mut s = sessao();
    preparar(
        &mut s,
        VistaPronta::Isometrica,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Deitado,
        None,
        false,
    );
    let caixa = s.cena().caixa();
    let e = s.corte_ajustavel().eixo();
    let maior = caixa
        .cantos()
        .iter()
        .map(|c| dot(e, *c))
        .fold(f64::NEG_INFINITY, f64::max);
    let seta = seta_livre(&mut s);
    let (ux, uy) = sentido_mais(&seta);
    let longe = (seta.base.0 + ux * 5000.0, seta.base.1 + uy * 5000.0);
    assert!(s.iniciar_arrasto_alca_corte(seta.base));
    s.atualizar_arrasto_alca_corte(longe);
    let c = s.corte_ajustavel().cota();
    assert!(
        (c - (maior + 50.0)).abs() <= 0.5,
        "a cota foi a {c}, o fim da cena mais 50 é {}",
        maior + 50.0
    );
    s.encerrar_arrasto_alca_corte();

    // Corte 500 mm fora da cena: pegar não move a cota.
    s.definir_altura_corte_3d(maior + 500.0);
    let c0 = s.corte_ajustavel().cota();
    let seta = s.seta_do_corte().expect("há seta");
    assert!(
        s.iniciar_arrasto_alca_corte(seta.base),
        "não pegou fora da cena"
    );
    assert!(!s.atualizar_arrasto_alca_corte(seta.base));
    assert_eq!(s.corte_ajustavel().cota(), c0, "pulou ao pegar");
    s.encerrar_arrasto_alca_corte();
}

#[test]
fn cancelar_volta_a_cota_do_comeco_e_sem_arrasto_devolve_falso() {
    let mut s = sessao();
    preparar(
        &mut s,
        VistaPronta::Isometrica,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Deitado,
        None,
        false,
    );
    let seta = seta_livre(&mut s);
    let (ux, uy) = sentido_mais(&seta);
    let esc = s.escala();
    let c0 = s.corte_ajustavel().cota();
    assert!(s.iniciar_arrasto_alca_corte(seta.base));
    let mais = (seta.base.0 + ux * 40.0 * esc, seta.base.1 + uy * 40.0 * esc);
    assert!(
        s.atualizar_arrasto_alca_corte(mais),
        "a cota deveria ter mudado"
    );
    assert!(s.cancelar_arrasto_alca_corte());
    assert_eq!(s.corte_ajustavel().cota(), c0);
    assert!(!s.arrastando_alca_corte());
    assert!(!s.cancelar_arrasto_alca_corte());
}

#[test]
fn zoom_de_perto_com_a_base_fora_da_tela_traz_a_seta_de_volta() {
    let mut s = sessao();
    preparar(
        &mut s,
        VistaPronta::Isometrica,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Deitado,
        None,
        false,
    );
    let (l, alt) = s.viewport();
    let a = mais_perto_do_centro(&mut s);
    let dentro = |p: (f64, f64)| (0.0..=l).contains(&p.0) && (0.0..=alt).contains(&p.1);
    let mut saiu = false;
    for _ in 0..200 {
        s.roda(5.0, (0.0, 0.0));
        let px = s.camera_vista().projetar(a, l, alt).map(|(x, y, _)| (x, y));
        if px.is_none_or(|p| !dentro(p)) {
            saiu = true;
            break;
        }
    }
    assert!(saiu, "o zoom não tirou a base da tela");
    let seta: SetaDoCorte = s.seta_do_corte().expect("a seta reaparece");
    assert!(
        dentro(seta.base),
        "a base {:?} ficou fora da tela",
        seta.base
    );
}

#[test]
fn a_seta_tem_90_px_por_lado_com_escala_1_e_1_5() {
    for escala in [1.0, 1.5] {
        let mut s = sessao();
        s.definir_escala(escala);
        preparar(
            &mut s,
            VistaPronta::Frente,
            TipoProjecao::Perspectiva,
            DirecaoDoCorte::Deitado,
            None,
            false,
        );
        let seta = seta_livre(&mut s);
        let esperado = 90.0 * escala;
        for ponta in [seta.ponta_mais, seta.ponta_menos] {
            let len = distancia(seta.base, ponta);
            assert!(
                (len - esperado).abs() <= 0.02 * esperado,
                "escala {escala}: lado de {len} px, esperado {esperado}"
            );
        }
    }
}
