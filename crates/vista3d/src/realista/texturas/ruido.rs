//! Ruído de valor **periódico** e determinístico, base dos padrões gerados.
//!
//! Só usa inteiros e as quatro operações de ponto flutuante (nada de `sin`, `cos`, `powf`), então
//! o resultado é o mesmo em qualquer máquina e a textura **repete sem emenda**: o reticulado dá a
//! volta (módulo o período), e uma textura que cobre `[0, 1)` encaixa nela mesma.

/// Mistura de 32 bits (a "lowbias32" de Chris Wellons, domínio público) para o hash do reticulado.
fn mistura(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Hash de um ponto do reticulado com a semente, em `[0, 1)`.
pub fn hash2(ix: u32, iy: u32, semente: u32) -> f32 {
    let h = mistura(
        ix.wrapping_mul(0x9e37_79b1)
            ^ mistura(iy.wrapping_add(0x85eb_ca6b))
            ^ mistura(semente.wrapping_add(0xc2b2_ae35)),
    );
    (h >> 8) as f32 / 16_777_216.0
}

/// Curva de suavização quíntica (continuidade até a segunda derivada).
fn suave(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Ruído de valor em `[0, 1]` no ponto `(x, y)` medido em células do reticulado, que se repete a
/// cada `periodo_x` e `periodo_y` células.
pub fn valor_periodico(x: f32, y: f32, periodo_x: u32, periodo_y: u32, semente: u32) -> f32 {
    let (px, py) = (periodo_x.max(1), periodo_y.max(1));
    let (fx, fy) = (x.floor(), y.floor());
    let (tx, ty) = (suave(x - fx), suave(y - fy));
    let (ix, iy) = (fx as i64, fy as i64);
    let a = |dx: i64, dy: i64| {
        hash2(
            (ix + dx).rem_euclid(i64::from(px)) as u32,
            (iy + dy).rem_euclid(i64::from(py)) as u32,
            semente,
        )
    };
    let (v00, v10, v01, v11) = (a(0, 0), a(1, 0), a(0, 1), a(1, 1));
    let em_cima = v00 + (v10 - v00) * tx;
    let embaixo = v01 + (v11 - v01) * tx;
    em_cima + (embaixo - em_cima) * ty
}

/// Soma de `oitavas` ruídos periódicos (cada um com o dobro da frequência e metade do peso),
/// normalizada para `[0, 1]`. `(u, v)` em `[0, 1)` sobre a textura; `celulas_x`/`celulas_y` são as
/// células da primeira oitava ao longo da textura (inteiros, o que mantém a repetição exata).
pub fn fbm_periodico(
    u: f32,
    v: f32,
    celulas_x: u32,
    celulas_y: u32,
    oitavas: u32,
    semente: u32,
) -> f32 {
    let (mut soma, mut peso, mut total) = (0.0, 1.0, 0.0);
    let (mut cx, mut cy) = (celulas_x.max(1), celulas_y.max(1));
    for o in 0..oitavas.max(1) {
        soma += peso
            * valor_periodico(
                u * cx as f32,
                v * cy as f32,
                cx,
                cy,
                semente.wrapping_add(o.wrapping_mul(0x0100_0193)),
            );
        total += peso;
        peso *= 0.5;
        cx = cx.saturating_mul(2).min(1 << 16);
        cy = cy.saturating_mul(2).min(1 << 16);
    }
    soma / total
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_hash_e_deterministico_e_fica_em_zero_a_um() {
        assert_eq!(hash2(3, 5, 7), hash2(3, 5, 7));
        assert_ne!(hash2(3, 5, 7), hash2(5, 3, 7));
        assert_ne!(hash2(3, 5, 7), hash2(3, 5, 8));
        let mut soma = 0.0f64;
        for i in 0..64 {
            for j in 0..64 {
                let h = hash2(i, j, 1);
                assert!((0.0..1.0).contains(&h));
                soma += f64::from(h);
            }
        }
        // Distribuição razoavelmente uniforme (média perto de 0,5).
        assert!((soma / 4096.0 - 0.5).abs() < 0.03, "{}", soma / 4096.0);
    }

    #[test]
    fn o_ruido_se_repete_no_periodo_e_e_continuo() {
        for (x, y) in [(0.3, 0.7), (2.5, 1.2), (3.9, 3.9)] {
            let a = valor_periodico(x, y, 4, 4, 9);
            let b = valor_periodico(x + 4.0, y, 4, 4, 9);
            let c = valor_periodico(x, y + 4.0, 4, 4, 9);
            assert!((a - b).abs() < 1e-6 && (a - c).abs() < 1e-6);
        }
        // Continuidade na fronteira do período.
        let antes = valor_periodico(3.9999, 1.0, 4, 4, 9);
        let depois = valor_periodico(4.0001, 1.0, 4, 4, 9);
        assert!((antes - depois).abs() < 1e-3);
    }

    #[test]
    fn o_fbm_fica_em_zero_a_um_e_encaixa_na_textura() {
        for k in 0..50 {
            let u = k as f32 / 50.0;
            let r = fbm_periodico(u, 0.37, 4, 3, 3, 5);
            assert!((0.0..=1.0).contains(&r));
        }
        // u = 0 e u = 1 são o mesmo ponto da textura que se repete.
        let a = fbm_periodico(0.0, 0.4, 4, 3, 3, 5);
        let b = fbm_periodico(1.0, 0.4, 4, 3, 3, 5);
        assert!((a - b).abs() < 1e-5);
    }
}
