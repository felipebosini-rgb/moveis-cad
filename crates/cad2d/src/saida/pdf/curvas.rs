//! Arcos e círculos em curvas de Bézier cúbicas, com erro máximo conhecido.
//!
//! O PDF só tem retas e Béziers cúbicas. Um arco de ângulo `θ` vira uma Bézier com pontos de
//! controle a `k = 4/3 · tan(θ/4)` do raio ao longo da tangente das pontas; o desvio radial
//! máximo dessa curva, em relação ao arco verdadeiro, vale cerca de `2,72e-4 · r` para `θ` = 90° e
//! cai com a sexta potência do ângulo (`erro ∝ θ⁶`). Por isso:
//!
//! 1. nenhum pedaço passa de 90° (um círculo inteiro são 4 Béziers, no mínimo); e
//! 2. se o raio é grande (`2,72e-4 · r` passa da tolerância), o arco é partido em mais pedaços
//!    até o erro de cada um caber na tolerância [`TOLERANCIA_MM`].
//!
//! A tolerância usada aqui (0,0075 mm) fica abaixo da exigida pelo plano (0,01 mm) para sobrar
//! margem para o arredondamento das coordenadas no arquivo (0,001 pt = 0,00035 mm). Os testes
//! medem o erro de verdade, amostrando as curvas.

use std::f64::consts::FRAC_PI_2;

/// A tolerância de projeto do desvio radial de cada Bézier, em mm de papel.
pub(super) const TOLERANCIA_MM: f64 = 0.0075;

/// O desvio radial relativo (`erro / raio`) de uma Bézier de 90°.
const ERRO_RELATIVO_DO_QUARTO: f64 = 2.72e-4;

/// Máximo de Béziers de um arco: um raio absurdo não gera milhões de curvas.
pub(super) const MAXIMO_DE_PEDACOS: usize = 4096;

/// Quantas Béziers o arco de `varre` radianos (de 0 a 2π) e raio `raio` (mm) precisa: pedaços de
/// no máximo 90° e pequenos o bastante para o erro caber em [`TOLERANCIA_MM`].
pub(super) fn pedacos_do_arco(raio: f64, varre: f64) -> usize {
    let quartos = (varre / FRAC_PI_2).max(0.0);
    let por_angulo = (quartos - 1e-9).ceil().max(1.0);
    // erro(θ) = e1 · r · (θ / 90°)^6 <= tolerância  =>  θ / 90° <= (tol / (e1 · r))^(1/6)
    let fator = (ERRO_RELATIVO_DO_QUARTO * raio / TOLERANCIA_MM).max(1.0);
    let por_erro = (quartos * fator.powf(1.0 / 6.0)).ceil();
    por_angulo.max(por_erro).min(MAXIMO_DE_PEDACOS as f64) as usize
}

/// Um pedaço de arco: os dois pontos de controle e o ponto final (o inicial é o final do
/// anterior), em mm.
pub(super) type Bezier = [(f64, f64); 3];

/// O ponto inicial e as `n` Béziers do arco de centro `centro`, raio `raio`, que começa em
/// `inicio` radianos e varre `varre` radianos no sentido anti-horário.
pub(super) fn bezieres_do_arco(
    centro: (f64, f64),
    raio: f64,
    inicio: f64,
    varre: f64,
    n: usize,
) -> ((f64, f64), Vec<Bezier>) {
    let n = n.max(1);
    let passo = varre / n as f64;
    let k = 4.0 / 3.0 * (passo / 4.0).tan();
    let ponto = |a: f64| (centro.0 + raio * a.cos(), centro.1 + raio * a.sin());
    let tangente = |a: f64| (-raio * a.sin(), raio * a.cos());
    let mut saida = Vec::with_capacity(n);
    for i in 0..n {
        let a0 = inicio + passo * i as f64;
        // O último pedaço termina exatamente no fim (sem acumular erro de soma).
        let a1 = if i + 1 == n {
            inicio + varre
        } else {
            inicio + passo * (i + 1) as f64
        };
        let (p0, p3) = (ponto(a0), ponto(a1));
        let (t0, t3) = (tangente(a0), tangente(a1));
        saida.push([
            (p0.0 + k * t0.0, p0.1 + k * t0.1),
            (p3.0 - k * t3.0, p3.1 - k * t3.1),
            p3,
        ]);
    }
    (ponto(inicio), saida)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O maior desvio radial (mm) de uma Bézier `p0 .. p3` em relação ao círculo de centro `c` e
    /// raio `r`, amostrando 400 pontos.
    fn desvio(c: (f64, f64), r: f64, p0: (f64, f64), b: &Bezier) -> f64 {
        let mut pior = 0.0_f64;
        for i in 0..=400 {
            let t = f64::from(i) / 400.0;
            let u = 1.0 - t;
            let x = u * u * u * p0.0
                + 3.0 * u * u * t * b[0].0
                + 3.0 * u * t * t * b[1].0
                + t * t * t * b[2].0;
            let y = u * u * u * p0.1
                + 3.0 * u * u * t * b[0].1
                + 3.0 * u * t * t * b[1].1
                + t * t * t * b[2].1;
            pior = pior.max((((x - c.0).powi(2) + (y - c.1).powi(2)).sqrt() - r).abs());
        }
        pior
    }

    fn pior_desvio(c: (f64, f64), r: f64, inicio: f64, varre: f64) -> (f64, usize) {
        let n = pedacos_do_arco(r, varre);
        let (mut p0, bs) = bezieres_do_arco(c, r, inicio, varre, n);
        let mut pior = 0.0_f64;
        for b in &bs {
            pior = pior.max(desvio(c, r, p0, b));
            p0 = b[2];
        }
        (pior, n)
    }

    #[test]
    fn circulo_pequeno_tem_quatro_bezieres() {
        assert_eq!(pedacos_do_arco(10.0, std::f64::consts::TAU), 4);
        assert_eq!(pedacos_do_arco(10.0, FRAC_PI_2), 1);
        assert_eq!(pedacos_do_arco(10.0, FRAC_PI_2 + 0.01), 2);
        assert_eq!(pedacos_do_arco(10.0, 0.001), 1);
    }

    #[test]
    fn erro_menor_que_0_01_mm_para_raios_de_0_001_a_100_mil_mm() {
        for &r in &[
            0.001, 0.1, 1.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 1000.0, 5000.0, 20_000.0,
            100_000.0,
        ] {
            for &(inicio, varre) in &[
                (0.0, std::f64::consts::TAU),
                (0.3, FRAC_PI_2),
                (1.0, 3.0),
                (4.0, 0.2),
                (0.0, 6.0),
            ] {
                let (erro, n) = pior_desvio((12.5, -7.25), r, inicio, varre);
                assert!(
                    erro <= 0.01,
                    "raio {r}, varre {varre}: erro {erro} mm com {n} pedaços"
                );
                assert!(n <= MAXIMO_DE_PEDACOS);
            }
        }
    }

    #[test]
    fn o_erro_do_quarto_de_circulo_bate_com_a_constante() {
        let (erro, _) = pior_desvio((0.0, 0.0), 1000.0, 0.0, FRAC_PI_2);
        // Com r = 1000 o quarto sozinho daria 0,27 mm: o código parte em mais pedaços.
        assert!(erro <= 0.01);
        let (mut p0, bs) = bezieres_do_arco((0.0, 0.0), 1000.0, 0.0, FRAC_PI_2, 1);
        let um = desvio((0.0, 0.0), 1000.0, p0, &bs[0]);
        assert!((um - 0.272).abs() < 0.01, "um quarto de raio 1000: {um}");
        p0 = bs[0][2];
        assert!((p0.0).abs() < 1e-9 && (p0.1 - 1000.0).abs() < 1e-9);
    }

    #[test]
    fn as_pontas_do_arco_sao_exatas() {
        let (p0, bs) = bezieres_do_arco((10.0, 20.0), 50.0, 0.7, 2.5, 7);
        assert!((p0.0 - (10.0 + 50.0 * 0.7_f64.cos())).abs() < 1e-12);
        let fim = bs.last().unwrap()[2];
        assert!((fim.0 - (10.0 + 50.0 * 3.2_f64.cos())).abs() < 1e-9);
        assert!((fim.1 - (20.0 + 50.0 * 3.2_f64.sin())).abs() < 1e-9);
    }

    #[test]
    fn raio_absurdo_nao_gera_curvas_demais() {
        assert!(pedacos_do_arco(1e12, std::f64::consts::TAU) <= MAXIMO_DE_PEDACOS);
    }
}
