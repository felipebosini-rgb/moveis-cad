//! A seta do corte 3D: pega em qualquer ponto dela, segue o ponteiro com exatidão, não pega quando o eixo aponta
//! para o olho, sai da cena e volta com o zoom. A conta pura (`t_no_eixo`) fica nos testes do próprio arquivo
//! `sessao/seta_do_corte.rs`.

use editor::camera::{TipoProjecao, VistaPronta};
use editor::exemplo::projeto_de_exemplo;
use editor::sessao::Ferramenta;
use editor::{DirecaoDoCorte, Sessao, SetaDoCorte, SituacaoDaSeta};
use vista3d::ModoVista;
use vista3d::matematica::{Caixa3, V3, dot, escalar, normalizar, somar, subtrair};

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

/// As combinações (câmera, direção, lado) em que a seta não está `Livre`. Só o eixo apontando para o olho pode.
/// Conferido pela primeira rodada do teste; mudar isto exige entender por quê.
const NAO_LIVRES_ESPERADAS: &[(usize, usize, bool)] =
    &[(1, 2, false), (1, 2, true), (2, 2, false), (2, 2, true)];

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
    let mut nao_livres = Vec::new();
    for (ic, (vista, projecao)) in cameras.into_iter().enumerate() {
        for (id, (direcao, angulo)) in direcoes.into_iter().enumerate() {
            for inverter in [false, true] {
                let mut s = sessao();
                preparar(&mut s, vista, projecao, direcao, angulo, inverter);
                let seta = s.seta_do_corte().expect("há seta");
                if seta.situacao != SituacaoDaSeta::Livre {
                    assert_eq!(
                        seta.situacao,
                        SituacaoDaSeta::EixoParaOOlho,
                        "{vista:?} {direcao:?}"
                    );
                    nao_livres.push((ic, id, inverter));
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
    println!("nao livres: {nao_livres:?}");
    assert_eq!(
        nao_livres, NAO_LIVRES_ESPERADAS,
        "combinações que não são Livre"
    );
    assert_eq!(rodaram + nao_livres.len(), 40, "as 40 combinações contam");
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

/// Zoom para dentro, no centro da vista, com a cota 300 mm abaixo do centro da cena (o olho fica acima do plano), até a base (o ponto do plano mais
/// perto do centro) sair da tela. `true` se saiu. Com o plano perto do centro, o furo do centro continua na caixa.
fn levar_a_base_para_fora_da_tela(s: &mut Sessao) -> bool {
    let (l, alt) = s.viewport();
    let centro_z = s.cena().caixa().centro()[2];
    assert!(s.definir_altura_corte_3d(centro_z - 300.0));
    for _ in 0..200 {
        s.roda(5.0, (l / 2.0, alt / 2.0));
        let a = mais_perto_do_centro(s);
        let px = s.camera_vista().projetar(a, l, alt).map(|(x, y, _)| (x, y));
        if px.is_none_or(|p| !((0.0..=l).contains(&p.0) && (0.0..=alt).contains(&p.1))) {
            return true;
        }
    }
    false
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
    assert!(
        levar_a_base_para_fora_da_tela(&mut s),
        "a base não saiu da tela"
    );
    let (l, alt) = s.viewport();
    let seta: SetaDoCorte = s.seta_do_corte().expect("a seta reaparece");
    assert!(
        (0.0..=l).contains(&seta.base.0) && (0.0..=alt).contains(&seta.base.1),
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

/// Varre De lado com a câmera girada perto do eixo para o olho (elevação de −12 a 12, de 1 em 1°, e azimute de 0 a 360,
/// de 0,25 em 0,25°), com os ponteiros de 3 em 3 px ao longo de toda a seta e até 9 px além das pontas. Devolve (quantos pegam, quantos a até 10 px da seta
/// Livre são recusados pela conta do `t`). Confere em cada ponto que `sobre` implica `iniciar`.
fn varrer_de_lado(largura: f64, altura: f64) -> (usize, usize) {
    let mut s = sessao();
    s.definir_viewport(largura, altura);
    preparar(
        &mut s,
        VistaPronta::Direita,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::DeLado,
        None,
        false,
    );
    let (mut pegam, mut recusados_pelo_t) = (0, 0);
    for ie in -12..=12 {
        let elevacao = f64::from(ie);
        for ia in 0..1440 {
            let azimute = ia as f64 * 0.25;
            s.definir_azimute_da_camera(azimute);
            s.definir_elevacao_da_camera(elevacao);
            let Some(seta) = s.seta_do_corte() else {
                continue;
            };
            if seta.situacao != SituacaoDaSeta::Livre {
                continue;
            }
            let e = s.corte_ajustavel().eixo();
            let cam = s.camera_vista();
            let raio_base = cam
                .raio_do_pixel(seta.base.0, seta.base.1, largura, altura)
                .expect("raio");
            let b_base = dot(e, normalizar(raio_base.direcao));
            // Só onde a conta do t está perto do limite (1 − b² < 0,1 no A).
            if 1.0 - b_base * b_base >= 0.1 {
                continue;
            }
            let (ux, uy) = sentido_mais(&seta);
            let reta = (distancia(seta.base, seta.ponta_mais) + 9.0).ceil() as i32;
            for k in (-reta..=reta).step_by(3) {
                let d = k as f64;
                let pos = (seta.base.0 + ux * d, seta.base.1 + uy * d);
                let sobre = s.sobre_a_seta_do_corte(pos);
                let pega = s.iniciar_arrasto_alca_corte(pos);
                if pega {
                    s.encerrar_arrasto_alca_corte();
                }
                assert_eq!(
                    sobre, pega,
                    "el {elevacao} az {azimute} d {d}: sobre={sobre} pega={pega}"
                );
                if sobre {
                    pegam += 1;
                } else if distancia_ao_segmento_da_seta(&seta, pos) <= 10.0 * s.escala() {
                    let raio = s
                        .camera_vista()
                        .raio_do_pixel(pos.0, pos.1, largura, altura)
                        .expect("raio");
                    let b = dot(e, normalizar(raio.direcao));
                    if 1.0 - b * b < 0.03 {
                        recusados_pelo_t += 1;
                    }
                }
            }
        }
    }
    (pegam, recusados_pelo_t)
}

/// Pega a seta em De lado com a câmera girando perto do limite do eixo para o olho: nos dois viewports, o que `sobre`
/// aceita, `iniciar` pega; e num viewport pequeno, há pelo menos um ponto a até 10 px da seta Livre recusado pela conta
/// do t (o ponteiro com 1 − b² < 0,03).
#[test]
fn o_que_realca_sempre_pega() {
    let (pegam_grande, _) = varrer_de_lado(1000.0, 700.0);
    let (pegam_pequeno, recusados) = varrer_de_lado(400.0, 300.0);
    assert!(
        pegam_grande > 0,
        "nenhum ponto pegou no viewport 1000 × 700"
    );
    assert!(
        pegam_pequeno > 0,
        "nenhum ponto pegou no viewport 400 × 300"
    );
    assert!(
        recusados > 0,
        "nenhum ponto a até 10 px da seta Livre foi recusado pela conta do t"
    );
}

/// A distância (px) de um ponto ao segmento da seta, a mesma conta da regra.
fn distancia_ao_segmento_da_seta(seta: &SetaDoCorte, p: (f64, f64)) -> f64 {
    let (a, b) = (seta.ponta_menos, seta.ponta_mais);
    let v = (b.0 - a.0, b.1 - a.1);
    let w = (p.0 - a.0, p.1 - a.1);
    let q = v.0 * v.0 + v.1 * v.1;
    let t = ((w.0 * v.0 + w.1 * v.1) / q).clamp(0.0, 1.0);
    distancia(p, (a.0 + t * v.0, a.1 + t * v.1))
}

/// Esc (cancelar) devolve o corte inteiro do começo: a normal e a cota voltam, como se o arrasto não tivesse existido.
#[test]
fn esc_devolve_tudo_o_que_o_arrasto_mexeu() {
    let rodar = |com_arrasto: bool| -> (V3, f64) {
        let mut s = sessao();
        preparar(
            &mut s,
            VistaPronta::Isometrica,
            TipoProjecao::Perspectiva,
            DirecaoDoCorte::Inclinado,
            Some(30.0),
            false,
        );
        assert!(s.definir_angulo_do_corte(30.0, 45.0));
        if com_arrasto {
            let seta = seta_livre(&mut s);
            let a = mais_perto_do_centro(&mut s);
            let e = s.corte_ajustavel().eixo();
            let (l, alt) = s.viewport();
            let alvo = s
                .camera_vista()
                .projetar(somar(a, escalar(e, 100.0)), l, alt)
                .expect("aparece");
            assert!(s.iniciar_arrasto_alca_corte(seta.base));
            assert!(s.atualizar_arrasto_alca_corte((alvo.0, alvo.1)));
            assert!(s.cancelar_arrasto_alca_corte());
        }
        assert!(s.definir_angulo_do_corte(30.0, 0.0));
        (
            s.corte_3d().expect("ligado").normal(),
            s.corte_ajustavel().cota(),
        )
    };
    let mut inicial = sessao();
    preparar(
        &mut inicial,
        VistaPronta::Isometrica,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Inclinado,
        Some(30.0),
        false,
    );
    let (n0, c0) = (
        inicial.corte_3d().expect("ligado").normal(),
        inicial.corte_ajustavel().cota(),
    );
    let sem = rodar(false);
    let com = rodar(true);
    assert_eq!(
        com.0, sem.0,
        "a normal com Esc é diferente da normal sem o arrasto"
    );
    assert!(
        (com.1 - sem.1).abs() < 1e-6,
        "a cota com Esc é diferente da cota sem o arrasto"
    );
    for k in 0..3 {
        assert!((com.0[k] - n0[k]).abs() < 1e-6, "normal voltou diferente");
    }
    assert!((com.1 - c0).abs() < 1e-6, "cota voltou diferente");
}

/// Com a câmera um grau acima do plano horizontal e o plano 5 m abaixo da cena, o furo do centro cai longe da cena: não
/// há seta (a ajuda manda usar a barra). O teste afirma que o furo está à frente do olho e fora da caixa com 1000 mm de
/// folga, e só então que não há seta. Sem o filtro da folga, a seta apareceria.
#[test]
fn furo_do_centro_longe_da_cena_nao_da_seta() {
    let mut s = sessao();
    s.definir_projecao(TipoProjecao::Perspectiva);
    s.definir_vista(VistaPronta::Frente);
    s.definir_elevacao_da_camera(1.0);
    s.escolher_direcao_do_corte(DirecaoDoCorte::Deitado);
    s.alternar_corte_3d();
    let caixa = s.cena().caixa();
    assert!(s.definir_altura_corte_3d(caixa.min[2] - 5000.0));
    let (l, alt) = (800.0, 600.0);
    s.definir_viewport(l, alt);
    let plano = s.corte_3d().expect("corte ligado");
    let raio = s
        .camera_vista()
        .raio_do_pixel(l / 2.0, alt / 2.0, l, alt)
        .expect("raio do centro");
    let d = normalizar(raio.direcao);
    let n = plano.normal();
    let nd = dot(n, d);
    assert!(nd.abs() > 1e-6, "o raio do centro é paralelo ao plano");
    let k = dot(n, subtrair(plano.ponto(), raio.origem)) / nd;
    assert!(k > 0.0, "o furo do centro está atrás do olho");
    let furo = somar(raio.origem, escalar(d, k));
    let folga = 1000.0;
    let fora = (0..3).any(|i| furo[i] < caixa.min[i] - folga || furo[i] > caixa.max[i] + folga);
    assert!(fora, "o furo {furo:?} cai dentro da caixa com folga");
    assert!(s.seta_do_corte().is_none(), "a seta apareceu longe da cena");
}

/// Setters do corte soltam o arrasto em curso; o arrasto da própria seta (atualizar) não passa por eles.
#[test]
fn setters_do_corte_soltam_o_arrasto() {
    let inicio = || {
        let mut s = sessao();
        preparar(
            &mut s,
            VistaPronta::Isometrica,
            TipoProjecao::Perspectiva,
            DirecaoDoCorte::Inclinado,
            Some(30.0),
            false,
        );
        let seta = seta_livre(&mut s);
        let (ux, uy) = sentido_mais(&seta);
        let esc = s.escala();
        assert!(s.iniciar_arrasto_alca_corte(seta.base));
        assert!(s.atualizar_arrasto_alca_corte((
            seta.base.0 + ux * 20.0 * esc,
            seta.base.1 + uy * 20.0 * esc
        )));
        assert!(
            s.arrastando_alca_corte(),
            "o arrasto da seta não ficou em curso"
        );
        s
    };
    let mut s = inicio();
    assert!(s.definir_altura_corte_3d(900.0));
    assert!(
        !s.arrastando_alca_corte(),
        "definir_altura_corte_3d não soltou o arrasto"
    );
    let mut s = inicio();
    assert!(s.definir_posicao_do_corte(500.0));
    assert!(
        !s.arrastando_alca_corte(),
        "definir_posicao_do_corte não soltou o arrasto"
    );
    let mut s = inicio();
    assert!(s.definir_angulo_do_corte(35.0, 10.0));
    assert!(
        !s.arrastando_alca_corte(),
        "definir_angulo_do_corte não soltou o arrasto"
    );
}

/// A base sai da tela: a base da seta fica no centro da vista e no plano (o `A` é onde o raio do centro fura o plano),
/// e, se a seta pega, arrastar até `A + 100·e` anda 100 mm.
#[test]
fn base_fora_da_tela_fica_no_centro_e_arrasta_100_mm() {
    let mut s = sessao();
    preparar(
        &mut s,
        VistaPronta::Isometrica,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Deitado,
        None,
        false,
    );
    assert!(
        levar_a_base_para_fora_da_tela(&mut s),
        "a base não saiu da tela"
    );
    let (l, alt) = s.viewport();
    let seta = s
        .seta_do_corte()
        .expect("a seta aparece com o furo do centro");
    let centro = (l / 2.0, alt / 2.0);
    assert!(
        distancia(seta.base, centro) <= 0.5,
        "base {:?} longe do centro {centro:?}",
        seta.base
    );
    let plano = s.corte_3d().expect("ligado");
    let raio = s
        .camera_vista()
        .raio_do_pixel(centro.0, centro.1, l, alt)
        .expect("raio");
    let d = normalizar(raio.direcao);
    let n = plano.normal();
    let k = dot(n, subtrair(plano.ponto(), raio.origem)) / dot(n, d);
    let ponto_a = somar(raio.origem, escalar(d, k));
    let no_plano = s.camera_vista().projetar(ponto_a, l, alt).expect("projeta");
    assert!(
        distancia(seta.base, (no_plano.0, no_plano.1)) <= 0.5,
        "o A não está no plano do centro"
    );
    assert_eq!(seta.situacao, SituacaoDaSeta::Livre);
    let e = s.corte_ajustavel().eixo();
    let alvo = s
        .camera_vista()
        .projetar(somar(ponto_a, escalar(e, 100.0)), l, alt)
        .expect("aparece");
    let c0 = s.corte_ajustavel().cota();
    assert!(s.iniciar_arrasto_alca_corte(seta.base));
    assert!(s.atualizar_arrasto_alca_corte((alvo.0, alvo.1)));
    s.encerrar_arrasto_alca_corte();
    assert!((s.corte_ajustavel().cota() - c0 - 100.0).abs() <= 0.5);
}

/// Com escala 1,5 a seta pega a 12 px físicos (8 lógicos) e não pega a 18 (12 lógicos): a tolerância é de 10 px lógicos.
#[test]
fn tolerancia_de_10_px_logicos_com_escala_1_5() {
    let mut s = sessao();
    s.definir_escala(1.5);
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
    let perto = (seta.base.0 + px * 12.0, seta.base.1 + py * 12.0);
    assert!(s.sobre_a_seta_do_corte(perto), "12 px físicos não pegou");
    let longe = (seta.base.0 + px * 18.0, seta.base.1 + py * 18.0);
    assert!(!s.sobre_a_seta_do_corte(longe), "18 px físicos pegou");
}

/// Ponteiro atrás do olho (em perspectiva, `s <= 0`) não muda a cota: `atualizar_arrasto_alca_corte` devolve `false`.
#[test]
fn ponteiro_atras_do_olho_nao_muda_a_cota() {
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
    let a = mais_perto_do_centro(&mut s);
    let e = s.corte_ajustavel().eixo();
    assert!(s.iniciar_arrasto_alca_corte(seta.base));
    let (l, alt) = s.viewport();
    let cam = s.camera_vista();
    let mut atras = 0;
    for ix in -40..=60 {
        for iy in -40..=60 {
            let p = (l * ix as f64 / 20.0, alt * iy as f64 / 20.0);
            let raio = cam.raio_do_pixel(p.0, p.1, l, alt).expect("raio");
            let d = normalizar(raio.direcao);
            let w = subtrair(a, raio.origem);
            let b = dot(e, d);
            let den = 1.0 - b * b;
            if den < 0.03 {
                continue;
            }
            let t = (b * dot(d, w) - dot(e, w)) / den;
            if dot(d, w) + t * b > 0.0 {
                continue;
            }
            atras += 1;
            let antes = s.corte_ajustavel().cota();
            assert!(
                !s.atualizar_arrasto_alca_corte(p),
                "o pixel {p:?} atrás do olho mudou a cota"
            );
            assert_eq!(s.corte_ajustavel().cota(), antes);
        }
    }
    assert!(atras > 0, "nenhum pixel caiu atrás do olho");
    s.encerrar_arrasto_alca_corte();
}
