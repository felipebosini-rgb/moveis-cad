//! O arco de girar o corte: pega, gira de 15 em 15 em volta da vertical, mantém o centro no plano, volta com o Esc
//! e some onde não cabe. A conta de encaixe e de desembrulho fica nos testes do próprio arquivo
//! `sessao/arco_do_corte.rs`. Os testes põem o ponteiro na projeção de `C + R·(sen a, −cos a, 0)`, com o `a` que
//! quiser: `C` é a âncora do giro e `R` sai do próprio arco (o ponto do meio), por bisseção.

use editor::camera::{TipoProjecao, VistaPronta};
use editor::exemplo::projeto_de_exemplo;
use editor::recurso_arquivo::hash_sha256;
use editor::sessao::Ferramenta;
use editor::{ArcoDoCorte, DirecaoDoCorte, Sessao, SetaDoCorte};
use importador::Formato;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Malha, Material, No};
use importador::escrita_glb::escrever_glb;
use modelo::{ObjetoMalha, Recurso, Transformacao};
use std::collections::BTreeMap;
use vista3d::{Linha3d, ModoVista};

/// A cor do corte (laranja), como em `contorno_do_corte.rs`.
const COR: [u8; 4] = [255, 138, 0, 255];
const LARGURA: f64 = 1000.0;
const ALTURA: f64 = 700.0;

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

/// Liga o corte na direção dada (com o ângulo, no Inclinado), na vista isométrica, enquadrado.
fn preparar(direcao: DirecaoDoCorte, angulo: Option<(f64, f64)>) -> Sessao {
    preparar_com(TipoProjecao::Perspectiva, direcao, angulo)
}

/// Como `preparar`, em qualquer projeção.
fn preparar_com(
    projecao: TipoProjecao,
    direcao: DirecaoDoCorte,
    angulo: Option<(f64, f64)>,
) -> Sessao {
    let mut s = sessao();
    preparar_em(&mut s, projecao, direcao, angulo);
    s
}

fn preparar_em(
    s: &mut Sessao,
    projecao: TipoProjecao,
    direcao: DirecaoDoCorte,
    angulo: Option<(f64, f64)>,
) {
    s.definir_projecao(projecao);
    s.definir_vista(VistaPronta::Isometrica);
    s.definir_viewport(LARGURA, ALTURA);
    s.escolher_direcao_do_corte(direcao);
    if let Some((inclinacao, giro)) = angulo {
        assert!(
            s.definir_angulo_do_corte(inclinacao, giro),
            "o ângulo não pegou"
        );
    }
    s.alternar_corte_3d();
    s.enquadrar_tudo();
}

/// O arco na tela (ele tem de existir).
fn arco(s: &mut Sessao) -> ArcoDoCorte {
    s.arco_do_corte().expect("há arco")
}

/// O centro `C` do giro (a âncora guardada). Só existe depois de um ângulo ou de um arrasto.
fn centro(s: &Sessao) -> [f64; 3] {
    s.corte_ajustavel().ancora_do_giro().expect("há âncora")
}

/// A projeção na tela de `C + R·(sen a, −cos a, 0)`, `a` em graus.
fn projeta(s: &mut Sessao, c: [f64; 3], r: f64, a: f64) -> Option<(f64, f64)> {
    let a = a.to_radians();
    let p = [c[0] + r * a.sin(), c[1] - r * a.cos(), c[2]];
    let (x, y, _) = s.camera_vista().projetar(p, LARGURA, ALTURA)?;
    Some((x, y))
}

/// O raio `R` (mm) do arco com o centro `c` e o giro `g`: o que põe a projeção do ponto `g` sobre o `meio` da tela.
/// Bisseção: a distância à projeção do centro cresce com `R`.
fn raio_do_arco(s: &mut Sessao, c: [f64; 3], g: f64, meio: (f64, f64)) -> f64 {
    let base = projeta(s, c, 0.0, g).expect("o centro projeta");
    let alvo = (meio.0 - base.0).hypot(meio.1 - base.1);
    let (mut lo, mut hi) = (1e-3, 1e4);
    for _ in 0..200 {
        let meio_r = (lo + hi) / 2.0;
        let d =
            projeta(s, c, meio_r, g).map_or(f64::INFINITY, |p| (p.0 - base.0).hypot(p.1 - base.1));
        if d < alvo {
            lo = meio_r;
        } else {
            hi = meio_r;
        }
    }
    (lo + hi) / 2.0
}

/// Diferença angular (graus) trazida para (−180, 180].
fn dif(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// As linhas da cor do corte que a vista desenha agora.
fn linhas_do_corte(s: &mut Sessao) -> Vec<Linha3d> {
    s.anotacoes().into_iter().filter(|l| l.cor == COR).collect()
}

/// Pega no arco no ângulo `de` (absoluto, graus) e leva o ponteiro ao `ate`. Devolve se o giro mudou. Solta no fim.
fn arrastar(s: &mut Sessao, c: [f64; 3], r: f64, de: f64, ate: f64, fino: bool) -> bool {
    let p0 = projeta(s, c, r, de).expect("o ponto de pegar projeta");
    assert!(
        s.iniciar_arrasto_arco_corte(p0),
        "não pegou o arco em {de}°"
    );
    let p1 = projeta(s, c, r, ate).expect("o ponto de destino projeta");
    let mudou = s.atualizar_arrasto_arco_corte(p1, fino);
    s.encerrar_arrasto_arco_corte();
    mudou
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

/// Item 1: em perspectiva e na paralela, com e sem inverter, o ponteiro a 30° dá 30 e a −30° dá 330; o centro fica no
/// plano nos dois casos.
#[test]
fn sentido_em_perspectiva_e_paralela_com_e_sem_inverter() {
    for projecao in [TipoProjecao::Perspectiva, TipoProjecao::Paralela] {
        for inverter in [false, true] {
            for (alvo, esperado) in [(30.0, 30.0), (-30.0, 330.0)] {
                let mut s = preparar_com(projecao, DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
                if inverter {
                    s.inverter_corte_3d();
                }
                let c = centro(&s);
                let meio = arco(&mut s).pontos[10];
                let r = raio_do_arco(&mut s, c, 0.0, meio);
                assert!(
                    s.iniciar_arrasto_arco_corte(meio),
                    "{projecao:?} inv {inverter}: não pegou"
                );
                let p = projeta(&mut s, c, r, alvo).expect("projeta");
                assert!(s.atualizar_arrasto_arco_corte(p, false));
                let giro = s.corte_ajustavel().giro();
                assert!(
                    dif(giro, esperado).abs() < 1e-6,
                    "{projecao:?} inv {inverter}: giro {giro}, esperado {esperado}"
                );
                let plano = s.corte_3d().expect("corte ligado");
                assert!(
                    plano.distancia(c).abs() < 1e-6,
                    "{projecao:?} inv {inverter}: centro fora do plano"
                );
                s.encerrar_arrasto_arco_corte();
            }
        }
    }
}

/// Item 2: encaixe pelo ponteiro. 37° dá 30, 38° dá 45, fino em 37,4 dá 37; começando em 22,5, 3° não muda e 10° dá 30.
#[test]
fn encaixe_pelo_ponteiro() {
    for (alvo, fino, esperado) in [(37.0, false, 30.0), (38.0, false, 45.0), (37.4, true, 37.0)] {
        let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
        let c = centro(&s);
        let meio = arco(&mut s).pontos[10];
        let r = raio_do_arco(&mut s, c, 0.0, meio);
        assert!(s.iniciar_arrasto_arco_corte(meio));
        let p = projeta(&mut s, c, r, alvo).expect("projeta");
        assert!(s.atualizar_arrasto_arco_corte(p, fino));
        let giro = s.corte_ajustavel().giro();
        assert!(
            (giro - esperado).abs() < 1e-6,
            "alvo {alvo} fino {fino}: giro {giro}"
        );
        s.encerrar_arrasto_arco_corte();
    }
    // Começando em 22,5.
    for (alvo, esperado) in [(25.5, 22.5), (32.5, 30.0)] {
        let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 22.5)));
        let c = centro(&s);
        let meio = arco(&mut s).pontos[10];
        let r = raio_do_arco(&mut s, c, 22.5, meio);
        assert!(s.iniciar_arrasto_arco_corte(meio));
        let p = projeta(&mut s, c, r, alvo).expect("projeta");
        s.atualizar_arrasto_arco_corte(p, false);
        let giro = s.corte_ajustavel().giro();
        assert!(
            (giro - esperado).abs() < 1e-6,
            "de 22,5 até {alvo}: giro {giro}, esperado {esperado}"
        );
        s.encerrar_arrasto_arco_corte();
    }
}

/// Item 3: duas voltas inteiras de 5 em 5°, nos dois sentidos: cada passo muda o giro em no máximo 15° (circular), e no
/// fim o giro é o do começo.
#[test]
fn duas_voltas_sem_pulo_e_voltam_ao_comeco() {
    for sentido in [1.0_f64, -1.0] {
        let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
        let c = centro(&s);
        let meio = arco(&mut s).pontos[10];
        let r = raio_do_arco(&mut s, c, 0.0, meio);
        assert!(s.iniciar_arrasto_arco_corte(meio));
        let mut antes = s.corte_ajustavel().giro();
        for k in 1..=144 {
            let p = projeta(&mut s, c, r, sentido * 5.0 * f64::from(k)).expect("projeta");
            s.atualizar_arrasto_arco_corte(p, false);
            let depois = s.corte_ajustavel().giro();
            assert!(
                dif(depois, antes).abs() <= 15.0 + 1e-9,
                "sentido {sentido}, passo {k}: pulou de {antes} para {depois}"
            );
            antes = depois;
        }
        let fim = s.corte_ajustavel().giro();
        assert!(
            dif(fim, 0.0).abs() < 1e-6,
            "sentido {sentido}: terminou em {fim}, não em 0"
        );
        s.encerrar_arrasto_arco_corte();
    }
}

/// Item 4: no Realista não há arco; no Sombreado ele volta.
#[test]
fn realista_nao_tem_arco_e_sombreado_tem() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    assert!(s.arco_do_corte().is_some());
    s.definir_modo_vista(ModoVista::Realista);
    assert!(s.arco_do_corte().is_none(), "no Realista não há arco");
    s.definir_modo_vista(ModoVista::Sombreado);
    assert!(s.arco_do_corte().is_some(), "no Sombreado o arco volta");
}

/// Item 5: De frente, o ponto do meio do arco cai na seta: a seta pega, o arco não e o arrasto do arco não começa.
#[test]
fn onde_seta_e_arco_se_cruzam_pega_a_seta() {
    let mut s = preparar(DirecaoDoCorte::DeFrente, None);
    let meio = arco(&mut s).pontos[10];
    assert!(
        s.sobre_a_seta_do_corte(meio),
        "a seta devia pegar o meio do arco"
    );
    assert!(
        !s.sobre_o_arco_do_corte(meio),
        "o arco não pega onde a seta ganha"
    );
    assert!(!s.iniciar_arrasto_arco_corte(meio));
}

/// Item 6: girar de novo depois de soltar mantém o centro (âncora). Dez idas e voltas não derivam a cota nem a normal.
#[test]
fn girar_de_novo_mantem_o_centro_e_dez_voltas_nao_derivam() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    let c = centro(&s);
    let meio = arco(&mut s).pontos[10];
    let r = raio_do_arco(&mut s, c, 0.0, meio);
    let cota0 = s.corte_ajustavel().cota();
    let normal0 = s.corte_3d().expect("ligado").normal();
    assert!(arrastar(&mut s, c, r, 0.0, 30.0, false));
    assert_eq!(centro(&s), c, "o centro mudou depois do primeiro giro");
    // Volta ao começo (0°), para as dez voltas partirem do mesmo estado que a cota e a normal do começo.
    assert!(
        arrastar(&mut s, c, r, 30.0, 0.0, false),
        "a volta ao começo não girou"
    );
    for _ in 0..10 {
        let g = s.corte_ajustavel().giro();
        assert!(arrastar(&mut s, c, r, g, g + 30.0, false));
        let g = s.corte_ajustavel().giro();
        assert!(arrastar(&mut s, c, r, g, g - 30.0, false));
    }
    assert!(dif(s.corte_ajustavel().giro(), 0.0).abs() < 1e-6);
    assert!(
        (s.corte_ajustavel().cota() - cota0).abs() < 1e-6,
        "a cota derivou"
    );
    let normal = s.corte_3d().expect("ligado").normal();
    for i in 0..3 {
        assert!((normal[i] - normal0[i]).abs() < 1e-6, "a normal derivou");
    }
    assert_eq!(centro(&s), c, "o centro mudou nas voltas");
}

/// Item 7: com 60 blocos de 4000 triângulos (240 mil cruzando o plano, acima do limite), o arrasto do arco deixa o
/// contorno leve; soltar traz a linha completa.
#[test]
fn arrasto_do_arco_em_cena_pesada_deixa_o_contorno_leve_e_soltar_traz_a_linha() {
    let mut s = sessao_com_blocos(60, 4000);
    preparar_em(
        &mut s,
        TipoProjecao::Perspectiva,
        DirecaoDoCorte::Inclinado,
        Some((45.0, 0.0)),
    );
    let _ = linhas_do_corte(&mut s);
    let contas = s.contas_do_contorno();
    let c = centro(&s);
    let meio = arco(&mut s).pontos[10];
    let r = raio_do_arco(&mut s, c, 0.0, meio);
    assert!(s.iniciar_arrasto_arco_corte(meio));
    let p = projeta(&mut s, c, r, 30.0).expect("projeta");
    assert!(s.atualizar_arrasto_arco_corte(p, false));
    let durante = linhas_do_corte(&mut s);
    assert_eq!(
        durante.len(),
        4,
        "durante o arrasto, só o retângulo do plano"
    );
    assert!(s.contorno_leve());
    assert_eq!(s.contas_do_contorno(), contas, "o arrasto leve não conta");
    s.encerrar_arrasto_arco_corte();
    let depois = linhas_do_corte(&mut s);
    assert!(depois.len() > 4, "ao soltar, o contorno volta");
    assert!(!s.contorno_leve());
    assert_eq!(s.contas_do_contorno(), contas + 1);
}

/// Item 8: um ponteiro cujo raio não cruza o plano do centro à frente do olho não muda nada, e o arrasto segue.
#[test]
fn ponteiro_que_nao_cruza_o_plano_nao_muda_nada() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    let c = centro(&s);
    let meio = arco(&mut s).pontos[10];
    assert!(s.iniciar_arrasto_arco_corte(meio));
    let antes = *s.corte_ajustavel();
    let cam = s.camera_vista();
    let mut achou = 0;
    for y in (-3000..=(ALTURA as i32)).step_by(25) {
        for x in (0..=(LARGURA as i32)).step_by(50) {
            let (px, py) = (f64::from(x), f64::from(y));
            let Some(raio) = cam.raio_do_pixel(px, py, LARGURA, ALTURA) else {
                continue;
            };
            let t = (c[2] - raio.origem[2]) / raio.direcao[2];
            if t.is_finite() && t > 0.0 {
                continue;
            }
            achou += 1;
            assert!(
                !s.atualizar_arrasto_arco_corte((px, py), false),
                "pixel ({px}, {py}) mexeu no corte"
            );
            assert_eq!(
                *s.corte_ajustavel(),
                antes,
                "pixel ({px}, {py}) mudou o corte"
            );
        }
    }
    assert!(
        achou > 0,
        "não achei nenhum pixel cujo raio não cruza o plano"
    );
    s.encerrar_arrasto_arco_corte();
}

/// Item 9: os três setters, inverter, trocar direção e desligar soltam o arrasto do arco.
#[test]
fn setters_inverter_direcao_e_desligar_soltam_o_arrasto_do_arco() {
    type Acao = fn(&mut Sessao);
    let acoes: [(&str, Acao); 6] = [
        ("definir_altura_corte_3d", |s| {
            s.definir_altura_corte_3d(300.0);
        }),
        ("definir_posicao_do_corte", |s| {
            s.definir_posicao_do_corte(10.0);
        }),
        ("definir_angulo_do_corte", |s| {
            s.definir_angulo_do_corte(30.0, 0.0);
        }),
        ("inverter_corte_3d", |s| {
            s.inverter_corte_3d();
        }),
        ("escolher_direcao_do_corte", |s| {
            s.escolher_direcao_do_corte(DirecaoDoCorte::DeLado);
        }),
        ("alternar_corte_3d", |s| {
            s.alternar_corte_3d();
        }),
    ];
    for (nome, acao) in acoes {
        let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
        let meio = arco(&mut s).pontos[10];
        assert!(s.iniciar_arrasto_arco_corte(meio), "{nome}: não pegou");
        assert!(
            s.arrastando_arco_corte(),
            "{nome}: antes, o arrasto devia estar em curso"
        );
        acao(&mut s);
        assert!(
            !s.arrastando_arco_corte(),
            "{nome}: o arrasto não foi solto"
        );
    }
}

/// O sentido unitário da seta, da base para a ponta (a cota sobe nesse sentido), como em `seta_do_corte.rs`.
fn sentido_mais(seta: &SetaDoCorte) -> (f64, f64) {
    let (dx, dy) = (
        seta.ponta_mais.0 - seta.base.0,
        seta.ponta_mais.1 - seta.base.1,
    );
    let n = (dx * dx + dy * dy).sqrt();
    (dx / n, dy / n)
}

/// O ponto para pegar a alça: a base da seta, ou o meio do arco (índice 10).
fn ponto_da_alca(s: &mut Sessao, alca: &str) -> (f64, f64) {
    match alca {
        "seta" => s.alca_do_corte_px().expect("há seta"),
        _ => arco(s).pontos[10],
    }
}

/// Pegar a alça (a seta ou o arco) e sair com `soltar_alca_do_corte` ou com o Esc (`cancelar_alca_do_corte`) deixa
/// nenhum arrasto em curso.
#[test]
fn pegar_e_sair_deixa_a_alca_solta_na_seta_e_no_arco() {
    for alca in ["seta", "arco"] {
        for saida in ["soltar", "cancelar"] {
            let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
            let ponto = ponto_da_alca(&mut s, alca);
            assert!(s.pegar_alca_do_corte(ponto), "{alca}: não pegou");
            assert!(
                s.arrastando_alca_corte(),
                "{alca}: o arrasto devia estar em curso"
            );
            if saida == "soltar" {
                s.soltar_alca_do_corte();
            } else {
                assert!(s.cancelar_alca_do_corte(), "{alca}: o Esc não cancelou");
            }
            assert!(
                !s.arrastando_alca_corte(),
                "{alca} com {saida}: o arrasto não saiu"
            );
        }
    }
}

/// O Esc devolve o corte inteiro ao do começo: o giro no arco, a cota na seta.
#[test]
fn cancelar_pela_alca_devolve_o_corte_inteiro() {
    // Arco: o giro volta a 0 e a âncora volta à que tinha antes do arrasto (a que aparece).
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    let giro0 = s.corte_ajustavel().giro();
    let ancora0 = s.corte_ajustavel().ancora_do_giro();
    let c = centro(&s);
    let meio = arco(&mut s).pontos[10];
    let r = raio_do_arco(&mut s, c, 0.0, meio);
    assert!(s.pegar_alca_do_corte(meio));
    let p = projeta(&mut s, c, r, 30.0).expect("projeta");
    assert!(s.arrastar_alca_do_corte(p, false), "o giro deveria mudar");
    assert!((s.corte_ajustavel().giro() - 30.0).abs() < 1e-6);
    assert!(s.cancelar_alca_do_corte());
    assert_eq!(s.corte_ajustavel().giro(), giro0, "o giro volta");
    assert_eq!(
        s.corte_ajustavel().ancora_do_giro(),
        ancora0,
        "a âncora volta"
    );

    // Seta: a cota volta à do começo.
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    let corte0 = *s.corte_ajustavel();
    let seta = s.seta_do_corte().expect("há seta");
    let (ux, uy) = sentido_mais(&seta);
    let esc = s.escala();
    assert!(s.pegar_alca_do_corte(seta.base));
    let mais = (seta.base.0 + ux * 40.0 * esc, seta.base.1 + uy * 40.0 * esc);
    assert!(
        s.arrastar_alca_do_corte(mais, false),
        "a cota deveria ter mudado"
    );
    assert!(s.cancelar_alca_do_corte());
    assert_eq!(
        *s.corte_ajustavel(),
        corte0,
        "o corte inteiro volta, com a âncora"
    );
    assert!(!s.arrastando_alca_corte());
}

/// Com Ctrl (`fino`), `arrastar_alca_do_corte` gira o arco de 1 em 1 grau; sem Ctrl, 1 grau não encaixa em 15 e o giro
/// fica.
#[test]
fn arrastar_alca_com_ctrl_gira_o_arco_de_1_em_1() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    let c = centro(&s);
    let meio = arco(&mut s).pontos[10];
    let r = raio_do_arco(&mut s, c, 0.0, meio);
    assert!(s.pegar_alca_do_corte(meio));
    let um = projeta(&mut s, c, r, 1.0).expect("projeta");
    assert!(
        !s.arrastar_alca_do_corte(um, false),
        "sem Ctrl, 1° não muda o giro"
    );
    assert!(s.arrastar_alca_do_corte(um, true), "com Ctrl, 1° gira");
    assert!((s.corte_ajustavel().giro() - 1.0).abs() < 1e-6);
    let dois = projeta(&mut s, c, r, 2.0).expect("projeta");
    assert!(s.arrastar_alca_do_corte(dois, true), "com Ctrl, mais 1°");
    assert!((s.corte_ajustavel().giro() - 2.0).abs() < 1e-6);
    s.soltar_alca_do_corte();
}

/// O Esc com o arco solta a barra, como o Esc com a seta: sem arrasto e sem barra, o ponteiro parado não completa o
/// contorno.
#[test]
fn cancelar_pelo_arco_solta_a_barra() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    let c = centro(&s);
    let meio = arco(&mut s).pontos[10];
    let r = raio_do_arco(&mut s, c, 0.0, meio);
    s.mover_corte_pela_barra(true);
    assert!(s.pegar_alca_do_corte(meio));
    let p = projeta(&mut s, c, r, 30.0).expect("projeta");
    assert!(s.arrastar_alca_do_corte(p, false));
    assert!(s.cancelar_alca_do_corte());
    assert!(
        !s.completar_se_parou(),
        "a barra ficou apertada depois do Esc com o arco"
    );
}

/// A projeção na tela (px físicos) de um ponto 3D, na vista dos testes.
fn na_tela(s: &mut Sessao, p: [f64; 3]) -> (f64, f64) {
    let (x, y, _) = s
        .camera_vista()
        .projetar(p, LARGURA, ALTURA)
        .expect("projeta");
    (x, y)
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// O produto escalar de dois vetores 3D.
fn produto(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A distância (px) de `p` à polilinha `pontos`.
fn distancia_a_polilinha(p: (f64, f64), pontos: &[(f64, f64)]) -> f64 {
    pontos
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let (vx, vy) = (b.0 - a.0, b.1 - a.1);
            let len2 = vx * vx + vy * vy;
            let t = if len2 == 0.0 {
                0.0
            } else {
                (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / len2).clamp(0.0, 1.0)
            };
            (p.0 - (a.0 + t * vx)).hypot(p.1 - (a.1 + t * vy))
        })
        .fold(f64::INFINITY, f64::min)
}

/// Um ponto sobre a reta de `meio` no sentido `u` cuja distância à polilinha é `alvo` px (bisseção).
fn ponto_a_distancia(
    pontos: &[(f64, f64)],
    meio: (f64, f64),
    u: (f64, f64),
    alvo: f64,
) -> (f64, f64) {
    let (mut lo, mut hi) = (0.0_f64, 1000.0_f64);
    for _ in 0..200 {
        let m = (lo + hi) / 2.0;
        let p = (meio.0 + u.0 * m, meio.1 + u.1 * m);
        if distancia_a_polilinha(p, pontos) < alvo {
            lo = m;
        } else {
            hi = m;
        }
    }
    (meio.0 + u.0 * lo, meio.1 + u.1 * lo)
}

/// De frente, pega no +15° (o meio está na seta) e gira 45° em dois arrastos: o primeiro vai a +50° (giro 30) e o
/// segundo sai do arco já girado, a +30° dele (acumulado 15, giro 45). Não solta.
fn girar_45_sem_soltar(s: &mut Sessao) {
    let fim1 = arco(s).pontos[20];
    let ini = arco(s).pontos[13];
    assert!(s.pegar_alca_do_corte(ini), "o arco devia pegar");
    assert!(
        s.arrastar_alca_do_corte(fim1, false),
        "o primeiro arrasto devia mudar o giro"
    );
    let fim2 = arco(s).pontos[16];
    assert!(
        s.arrastar_alca_do_corte(fim2, false),
        "o segundo arrasto devia mudar o giro"
    );
    assert!(
        (s.corte_ajustavel().giro() - 45.0).abs() < 1e-6,
        "giro {}",
        s.corte_ajustavel().giro()
    );
}

/// De frente, longe do centro da cena (posição + 1000 mm), com o arco girado 45° e solto. A seta segue a âncora.
fn longe_e_girado_45() -> Sessao {
    let mut s = preparar(DirecaoDoCorte::DeFrente, None);
    let posicao = s.painel_do_corte().posicao;
    s.definir_posicao_do_corte(posicao + 1000.0);
    s.enquadrar_tudo();
    assert!(s.seta_do_corte().is_some(), "a seta devia aparecer");
    girar_45_sem_soltar(&mut s);
    s.soltar_alca_do_corte();
    s
}

/// Item 5a: a seta fica na projeção da âncora (o centro do começo), durante o arrasto e depois de soltar.
#[test]
fn girar_longe_do_centro_deixa_a_seta_na_ancora() {
    let mut s = preparar(DirecaoDoCorte::DeFrente, None);
    let posicao = s.painel_do_corte().posicao;
    s.definir_posicao_do_corte(posicao + 1000.0);
    s.enquadrar_tudo();
    girar_45_sem_soltar(&mut s);
    let c = centro(&s);
    let base = s.seta_do_corte().expect("há seta").base;
    assert!(dist(base, na_tela(&mut s, c)) < 1e-6, "durante o arrasto");
    s.soltar_alca_do_corte();
    let base = s.seta_do_corte().expect("há seta").base;
    assert!(dist(base, na_tela(&mut s, c)) < 1e-6, "depois de soltar");
}

/// Item 5b: arrastar a seta leva o centro do arco junto (a base segue), e soltar não muda a base; a cota é `e·âncora`.
#[test]
fn arrastar_a_seta_com_a_ancora_longe_move_o_centro_e_soltar_nao_muda_a_base() {
    let mut s = longe_e_girado_45();
    let c0 = centro(&s);
    let seta = s.seta_do_corte().expect("há seta");
    let (ux, uy) = sentido_mais(&seta);
    let esc = s.escala();
    assert!(s.pegar_alca_do_corte(seta.base), "a seta devia pegar");
    let mais = (seta.base.0 + ux * 40.0 * esc, seta.base.1 + uy * 40.0 * esc);
    assert!(s.arrastar_alca_do_corte(mais, false), "a cota devia mudar");
    let c1 = centro(&s);
    assert!(c1 != c0, "o centro devia acompanhar a seta");
    let base = s.seta_do_corte().expect("há seta").base;
    assert!(
        dist(base, na_tela(&mut s, c1)) < 1e-6,
        "a base segue o centro"
    );
    s.soltar_alca_do_corte();
    let depois = s.seta_do_corte().expect("há seta").base;
    assert!(dist(base, depois) < 1e-6, "soltar não muda a base");
    let e = s.corte_ajustavel().eixo();
    let cota = s.corte_ajustavel().cota();
    assert!(
        (produto(e, c1) - cota).abs() < 1e-6,
        "cota {cota} ≠ e·âncora"
    );
}

/// Item 5c: o arco some abaixo de 5° de inclinação e com a vista de frente (câmera na horizontal).
#[test]
fn arco_some_abaixo_de_5_graus_e_na_vista_de_frente() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((4.0, 0.0)));
    assert!(s.arco_do_corte().is_none(), "4° não tem arco");
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((6.0, 0.0)));
    assert!(s.arco_do_corte().is_some(), "6° tem arco");
    s.definir_vista(VistaPronta::Frente);
    assert!(s.seta_do_corte().is_some(), "só o arco some, não a seta");
    assert!(
        s.arco_do_corte().is_none(),
        "na vista de frente não há arco"
    );
}

/// Item 5d: de frente na cota X, girar 45° e voltar para De frente mantém a cota X.
#[test]
fn voltar_para_de_frente_mantem_a_cota() {
    let mut s = preparar(DirecaoDoCorte::DeFrente, None);
    let x = s.corte_ajustavel().cota();
    girar_45_sem_soltar(&mut s);
    s.soltar_alca_do_corte();
    s.escolher_direcao_do_corte(DirecaoDoCorte::DeFrente);
    assert!(
        (s.corte_ajustavel().cota() - x).abs() < 1e-6,
        "a cota mudou"
    );
}

/// Item 5e: De lado, girar +15° vira Inclinado com giro 105, inclinação 90 e centro no plano.
#[test]
fn de_lado_girar_15_vira_inclinado_com_giro_105() {
    let mut s = preparar(DirecaoDoCorte::DeLado, None);
    let alvo = arco(&mut s).pontos[16];
    let meio = arco(&mut s).pontos[13];
    assert!(s.pegar_alca_do_corte(meio));
    assert!(s.arrastar_alca_do_corte(alvo, false));
    s.soltar_alca_do_corte();
    let c = s.corte_ajustavel();
    assert_eq!(c.direcao(), DirecaoDoCorte::Inclinado);
    assert_eq!(c.inclinacao(), 90.0);
    assert!(dif(c.giro(), 105.0).abs() < 1e-6, "giro {}", c.giro());
    let centro = c.ancora_do_giro().expect("há âncora");
    let plano = s.corte_3d().expect("corte ligado");
    assert!(plano.distancia(centro).abs() < 1e-6);
}

/// Item 5f: o raio do arco em px dobra da escala 1 para a 2, e a pega segue 9 × escala (pega) e 11 × escala (não).
///
/// A razão mede-se só na projeção paralela: em perspectiva, dobrar o raio em mm aproxima da câmera o ponto da frente do
/// círculo, e ele aparece a mais que o dobro. Só na paralela a distância na tela é proporcional à escala. A pega é
/// conferida nas duas projeções.
#[test]
fn escala_dobra_o_arco_e_a_pega_segue_a_escala() {
    let mut razoes = Vec::new();
    for projecao in [TipoProjecao::Perspectiva, TipoProjecao::Paralela] {
        // Uma só sessão e uma só câmera por projeção: a escala é a única coisa que muda entre as duas medidas.
        let mut s = preparar_com(projecao, DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
        let mut raios = Vec::new();
        for esc in [1.0, 2.0] {
            s.definir_escala(esc);
            let base = s.seta_do_corte().expect("há seta").base;
            let pontos = arco(&mut s).pontos;
            let meio = pontos[13];
            raios.push(dist(base, meio));
            let u = {
                let (dx, dy) = (meio.0 - base.0, meio.1 - base.1);
                let n = dx.hypot(dy);
                (dx / n, dy / n)
            };
            let perto = ponto_a_distancia(&pontos, meio, u, 9.0 * esc);
            let longe = ponto_a_distancia(&pontos, meio, u, 11.0 * esc);
            assert!(
                s.sobre_o_arco_do_corte(perto),
                "{projecao:?} escala {esc}: a 9× não pegou"
            );
            assert!(
                !s.sobre_o_arco_do_corte(longe),
                "{projecao:?} escala {esc}: a 11× pegou"
            );
        }
        razoes.push(raios[1] / raios[0]);
    }
    let razao = razoes[1];
    assert!(
        (razao - 2.0).abs() <= 2.0e-6,
        "na paralela a razão devia ser 2 (1e-6 relativo), deu {razao}"
    );
}

/// Item 5g: na vista de topo, +30° no mundo dá giro 30.
#[test]
fn de_topo_mais_30_da_giro_30() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    s.definir_vista(VistaPronta::Topo);
    s.enquadrar_tudo();
    let alvo = arco(&mut s).pontos[19];
    let meio = arco(&mut s).pontos[13];
    assert!(s.pegar_alca_do_corte(meio));
    assert!(s.arrastar_alca_do_corte(alvo, false));
    assert!(dif(s.corte_ajustavel().giro(), 30.0).abs() < 1e-6);
    s.soltar_alca_do_corte();
}

/// Com a câmera por baixo, o sentido na tela inverte, mas +30° no mundo ainda dá giro 30.
#[test]
fn por_baixo_mais_30_da_giro_30() {
    let mut s = preparar(DirecaoDoCorte::Inclinado, Some((45.0, 0.0)));
    s.definir_elevacao_da_camera(-60.0);
    s.enquadrar_tudo();
    let pontos = arco(&mut s).pontos;
    // De −30° a 0°: daqui, a seta cobre o arco perto de +15° e ganharia dele.
    assert!(s.pegar_alca_do_corte(pontos[4]));
    assert!(s.arrastando_arco_corte(), "pegou o arco, não a seta");
    assert!(s.arrastar_alca_do_corte(pontos[10], false));
    assert!(dif(s.corte_ajustavel().giro(), 30.0).abs() < 1e-6);
    s.soltar_alca_do_corte();
}

/// Cena de `n` blocos iguais no mesmo lugar, cada um de `triangulos` triângulos (como em `contorno_do_corte.rs`).
fn sessao_com_blocos(n: usize, triangulos: usize) -> Sessao {
    let mut projeto = projeto_de_exemplo();
    let glb = escrever_glb(&cena_do_bloco(triangulos)).expect("escrever o GLB");
    let hash = hash_sha256(&glb);
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash}.glb"), glb);
    let ambiente = projeto.ambientes().iter().next().expect("ambiente").0;
    projeto
        .transacao("Blocos do arco", |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: "bloco.glb".to_owned(),
                extensao: "glb".to_owned(),
                hash: hash.clone(),
            });
            for k in 0..n {
                tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    nome: format!("Bloco {k}"),
                    recurso: id_rec,
                    posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                    ambiente,
                    etiquetas: Vec::new(),
                    dicas: None,
                    mm_por_unidade: None,
                    partes_ocultas: Vec::new(),
                    impressoes_das_partes: Vec::new(),
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
            }
            Ok(())
        })
        .expect("transação válida");
    let (sessao, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "avisos inesperados: {avisos:?}");
    sessao
}

fn cena_do_bloco(triangulos: usize) -> Cena {
    let tris = (0..triangulos)
        .map(|i| {
            let (x, y, z) = (
                (i % 100) as f64 * 0.01,
                (i / 100) as f64 * 0.01,
                (i % 100) as f64 * 0.01,
            );
            Triangulo {
                posicoes: [[x, y, z], [x + 0.008, y, z + 0.5], [x, y + 0.008, z + 0.9]],
                material: Some(0),
                uvs: None,
                uv_para_veio: true,
            }
        })
        .collect();
    Cena {
        formato: Formato::Glb,
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        gerador: None,
        medicao_incompleta: None,
        malhas: vec![Malha {
            nome: Some("Malha".to_owned()),
            triangulos: tris,
            extras: None,
        }],
        nos: vec![No {
            nome: Some("Bloco".to_owned()),
            pai: None,
            filhos: Vec::new(),
            malha: Some(0),
            candidata: None,
            corpos: Vec::new(),
            matriz_local: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            matriz_global: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            indice_origem: 0,
            extras: None,
        }],
        raizes: vec![0],
        materiais: vec![Material {
            nome: Some("Padrao".to_owned()),
            cor_base: [0.8, 0.8, 0.8, 1.0],
            opacidade: 1.0,
            vidro: false,
            textura_cor_base: None,
            extras: None,
        }],
        texturas: Vec::new(),
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        extras: None,
    }
}
