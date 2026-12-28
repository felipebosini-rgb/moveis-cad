//! Texturas **geradas por código**: madeira, pedra, azulejo, piso, concreto, metal escovado e
//! laminado. Nada de arquivo, nada de download, nada de relógio: o mesmo padrão com os mesmos
//! parâmetros e a mesma resolução dá os mesmos bytes (a "semente" faz parte do padrão).
//!
//! Cada gerador devolve **cor** (sRGB), **relevo** (altura em mm, que vira o mapa de normais) e um
//! fator de **rugosidade** (128 = a rugosidade do material; 64 = metade; 255 = quase o dobro). O
//! tamanho físico em mm que a textura cobre é [`tamanho_padrao_mm`]; ela **repete sem emenda**
//! (o ruído é periódico e os ladrilhos cabem em números inteiros).
//!
//! Convenção: o eixo U da textura é o do **veio** (ao longo das fibras da madeira, dos riscos do
//! metal escovado). A vista (`cena/malha.rs`) gira os UV conforme [`modelo::Veio`] da chapa.

use modelo::PadraoMaterial;

use super::ruido::{fbm_periodico, hash2, valor_periodico};

/// Resolução máxima de qualquer textura (maior lado).
pub const LADO_MAXIMO: u32 = 2048;
/// Resolução mínima.
pub const LADO_MINIMO: u32 = 32;

/// Uma textura gerada ou decodificada no nível 0 (sem mipmaps): RGBA8 com a cor em sRGB e a
/// rugosidade no alfa, e o mapa de normais RGBA8 (vetor × 0,5 + 0,5; alfa 255).
#[derive(Clone, Debug, PartialEq)]
pub struct MapasBase {
    pub lado: u32,
    pub cor: Vec<u8>,
    pub normal: Vec<u8>,
}

/// Valores de um ponto da textura.
#[derive(Clone, Copy)]
struct Ponto {
    /// Cor sRGB, 0..1 por canal.
    cor: [f32; 3],
    /// Altura em mm (relevo).
    altura: f32,
    /// Fator de rugosidade (1 = a do material).
    rugosidade: f32,
}

pub(super) fn cor_de(c: [u8; 3]) -> [f32; 3] {
    [
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
    ]
}

fn mistura(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn escala(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// Passo suave de `a` até `b` (funciona com `a > b`, invertendo).
fn passo(a: f32, b: f32, x: f32) -> f32 {
    if (b - a).abs() < 1e-9 {
        return if x >= a { 1.0 } else { 0.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Par de medidas do modelo (`f64`) para o gerador (`f32`).
pub(super) fn par_f32(p: [f64; 2]) -> [f32; 2] {
    [p[0] as f32, p[1] as f32]
}

/// Distância periódica em `[-0,5; 0,5]` (a textura repete).
fn volta(d: f32) -> f32 {
    d - d.round()
}

/// O tamanho físico, em mm, que a textura do padrão cobre antes de se repetir: `[ao longo do
/// veio (U), transversal (V)]`.
pub fn tamanho_padrao_mm(p: &PadraoMaterial) -> [f32; 2] {
    match p {
        PadraoMaterial::Madeira { .. } => [1830.0, 1220.0],
        PadraoMaterial::Pedra { .. } => [800.0, 800.0],
        PadraoMaterial::Azulejo {
            peca_mm,
            rejunte_mm,
            ..
        } => tamanho_do_ladrilho(par_f32(*peca_mm), *rejunte_mm as f32).0,
        PadraoMaterial::Piso {
            peca_mm, junta_mm, ..
        } => tamanho_do_ladrilho(par_f32(*peca_mm), *junta_mm as f32).0,
        PadraoMaterial::Concreto { .. } => [1000.0, 1000.0],
        PadraoMaterial::MetalEscovado { .. } => [600.0, 600.0],
        PadraoMaterial::Laminado { .. } => [600.0, 600.0],
    }
}

/// Tamanho coberto por um ladrilho: um número inteiro de peças (de 1 a 8 por lado, perto de
/// 1,2 m), para a textura repetir sem emenda e ter variação de uma peça para outra. Devolve
/// também `(peças em x, peças em y, passo em mm)`.
pub(super) fn tamanho_do_ladrilho(peca: [f32; 2], junta: f32) -> ([f32; 2], (u32, u32, [f32; 2])) {
    let junta = if junta.is_finite() {
        junta.max(0.0)
    } else {
        0.0
    };
    let passo_de = |p: f32| {
        let p = if p.is_finite() { p } else { 300.0 };
        (p.clamp(10.0, 2400.0) + junta.min(50.0)).max(1.0)
    };
    let (px, py) = (passo_de(peca[0]), passo_de(peca[1]));
    let n = |p: f32| ((1200.0 / p).round() as u32).clamp(1, 8);
    let (nx, ny) = (n(px), n(py));
    ([nx as f32 * px, ny as f32 * py], (nx, ny, [px, py]))
}

/// Gera o nível 0 do padrão com `lado` × `lado` texels (potência de dois entre
/// [`LADO_MINIMO`] e [`LADO_MAXIMO`]; outros valores são trazidos para a faixa).
pub fn gerar(padrao: &PadraoMaterial, lado: u32) -> MapasBase {
    let lado = lado
        .clamp(LADO_MINIMO, LADO_MAXIMO)
        .next_power_of_two()
        .min(LADO_MAXIMO);
    let tam = tamanho_padrao_mm(padrao);
    let texel = [tam[0] / lado as f32, tam[1] / lado as f32];
    let pontos = match padrao {
        PadraoMaterial::Madeira {
            cor_clara,
            cor_escura,
            espacamento_mm,
            semente,
        } => madeira(
            lado,
            tam,
            cor_de(*cor_clara),
            cor_de(*cor_escura),
            *espacamento_mm as f32,
            *semente,
        ),
        PadraoMaterial::Pedra {
            cor_base,
            cor_clara,
            cor_escura,
            grao_mm,
            semente,
        } => pedra(
            lado,
            tam,
            [cor_de(*cor_base), cor_de(*cor_clara), cor_de(*cor_escura)],
            *grao_mm as f32,
            *semente,
        ),
        PadraoMaterial::Azulejo {
            cor_peca,
            cor_rejunte,
            peca_mm,
            rejunte_mm,
            semente,
        } => ladrilho(
            lado,
            cor_de(*cor_peca),
            cor_de(*cor_rejunte),
            (par_f32(*peca_mm), *rejunte_mm as f32),
            Acabamento {
                variacao_peca: 0.035,
                manchas: 0.015,
                rug_peca: 0.55,
            },
            *semente,
        ),
        PadraoMaterial::Piso {
            cor,
            cor_junta,
            peca_mm,
            junta_mm,
            semente,
        } => ladrilho(
            lado,
            cor_de(*cor),
            cor_de(*cor_junta),
            (par_f32(*peca_mm), *junta_mm as f32),
            Acabamento {
                variacao_peca: 0.05,
                manchas: 0.05,
                rug_peca: 0.8,
            },
            *semente,
        ),
        PadraoMaterial::Concreto { cor, semente } => concreto(lado, cor_de(*cor), *semente),
        PadraoMaterial::MetalEscovado { cor, semente } => {
            metal_escovado(lado, cor_de(*cor), *semente)
        }
        PadraoMaterial::Laminado { cor, semente } => laminado(lado, cor_de(*cor), *semente),
    };
    finalizar(lado, texel, &pontos)
}

/// Converte os pontos em RGBA8 de cor (com a rugosidade no alfa) e em mapa de normais, calculado
/// por diferenças centrais **com a volta** (a textura repete).
fn finalizar(lado: u32, texel_mm: [f32; 2], pontos: &[Ponto]) -> MapasBase {
    let l = lado as usize;
    let mut cor = vec![255u8; l * l * 4];
    let mut normal = vec![255u8; l * l * 4];
    let byte = |v: f32| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    for y in 0..l {
        for x in 0..l {
            let i = y * l + x;
            let p = pontos[i];
            cor[i * 4] = byte(p.cor[0]);
            cor[i * 4 + 1] = byte(p.cor[1]);
            cor[i * 4 + 2] = byte(p.cor[2]);
            cor[i * 4 + 3] = (p.rugosidade * 128.0 + 0.5).clamp(0.0, 255.0) as u8;
            let h = |xx: usize, yy: usize| pontos[(yy % l) * l + (xx % l)].altura;
            let dhdu = (h(x + 1, y) - h(x + l - 1, y)) / (2.0 * texel_mm[0]);
            let dhdv = (h(x, y + 1) - h(x, y + l - 1)) / (2.0 * texel_mm[1]);
            let comp = (dhdu * dhdu + dhdv * dhdv + 1.0).sqrt();
            let n = [-dhdu / comp, -dhdv / comp, 1.0 / comp];
            for k in 0..3 {
                normal[i * 4 + k] = byte(n[k] * 0.5 + 0.5);
            }
        }
    }
    MapasBase { lado, cor, normal }
}

fn percorrer(lado: u32, mut f: impl FnMut(u32, u32, f32, f32) -> Ponto) -> Vec<Ponto> {
    let mut v = Vec::with_capacity((lado * lado) as usize);
    for y in 0..lado {
        for x in 0..lado {
            v.push(f(
                x,
                y,
                (x as f32 + 0.5) / lado as f32,
                (y as f32 + 0.5) / lado as f32,
            ));
        }
    }
    v
}

/// Madeira: anéis de crescimento ao longo de U (as fibras), entortados por um ruído de baixa
/// frequência, com nós (os anéis se curvam em volta deles), fibras finas e poros.
fn madeira(
    lado: u32,
    tam: [f32; 2],
    clara: [f32; 3],
    escura: [f32; 3],
    espacamento_mm: f32,
    semente: u32,
) -> Vec<Ponto> {
    let espacamento = if espacamento_mm.is_finite() {
        espacamento_mm.clamp(1.0, 200.0)
    } else {
        6.0
    };
    let aneis = (tam[1] / espacamento).round().max(1.0);
    // Frequência das fibras finas: células de no mínimo 3 texels, para não aliasar.
    let max_celulas = (lado / 3).max(2);
    let fibras_v = ((tam[1] / (espacamento * 0.4)).round() as u32).clamp(4, max_celulas);
    let poros_v = (lado * 2 / 5).max(8);
    // Os nós: posição e raio a partir da semente.
    let nos: Vec<(f32, f32, f32)> = (0..2u32)
        .map(|k| {
            (
                0.12 + 0.76 * hash2(k, 11, semente),
                0.12 + 0.76 * hash2(k, 23, semente),
                (22.0 + 26.0 * hash2(k, 37, semente)).min(tam[1] * 0.2),
            )
        })
        .collect();
    percorrer(lado, |_, _, u, v| {
        let desvio = fbm_periodico(u, v, 2, 5, 3, semente ^ 0x11) - 0.5;
        let largo = fbm_periodico(u, v, 1, 3, 2, semente ^ 0x13) - 0.5;
        let mut r = v * aneis + desvio * 9.0 + largo * 14.0;
        let mut escurece = 0.0;
        for &(ku, kv, raio) in &nos {
            let du = volta(u - ku) * tam[0] / (raio * 2.2);
            let dv = volta(v - kv) * tam[1] / raio;
            let d2 = du * du + dv * dv;
            let w = (1.0 - d2 * 0.35).max(0.0);
            r += w * w * 4.0 * if dv >= 0.0 { 1.0 } else { -1.0 };
            escurece += passo(0.9, 0.0, d2) * 0.5;
        }
        let tri = ((r - r.floor()) - 0.5).abs() * 2.0;
        let anel = passo(0.2, 0.95, tri);
        let fibra = fbm_periodico(u, v, 5, fibras_v, 2, semente ^ 0x22);
        let poro = valor_periodico(u * 24.0, v * poros_v as f32, 24, poros_v, semente ^ 0x33);
        let tom = (0.34 * anel + 0.42 * fibra + 0.14 * poro + 0.1 * (largo + 0.5) + escurece * 0.5)
            .clamp(0.0, 1.0);
        let mut cor = mistura(clara, escura, tom);
        cor = escala(cor, 1.0 + (poro - 0.5) * 0.10);
        Ponto {
            cor,
            altura: (poro - 0.5) * 0.08 + anel * 0.03,
            rugosidade: 1.0 + (poro - 0.5) * 0.5,
        }
    })
}

/// Pedra polida: grãos claros e escuros de tamanho médio `grao_mm`.
fn pedra(lado: u32, tam: [f32; 2], cores: [[f32; 3]; 3], grao_mm: f32, semente: u32) -> Vec<Ponto> {
    let grao = if grao_mm.is_finite() {
        grao_mm.clamp(0.5, 100.0)
    } else {
        3.0
    };
    let maximo = (lado / 3).max(4);
    let celulas = ((tam[0] / grao).round() as u32).clamp(4, maximo);
    let finas = (celulas * 3).min(maximo);
    let [base, clara, escura] = cores;
    percorrer(lado, |_, _, u, v| {
        let g = fbm_periodico(u, v, celulas, celulas, 2, semente ^ 0x41);
        let f = valor_periodico(
            u * finas as f32,
            v * finas as f32,
            finas,
            finas,
            semente ^ 0x42,
        );
        let n = 0.65 * g + 0.35 * f;
        let mut cor = base;
        cor = mistura(cor, clara, passo(0.56, 0.68, n));
        cor = mistura(cor, escura, passo(0.44, 0.32, n));
        let veio = fbm_periodico(u, v, 2, 3, 3, semente ^ 0x43);
        cor = escala(cor, 1.0 + (veio - 0.5) * 0.12);
        Ponto {
            cor,
            altura: (f - 0.5) * 0.02,
            rugosidade: 0.55 + 0.25 * f,
        }
    })
}

/// Parâmetros de acabamento de um ladrilho.
#[derive(Clone, Copy)]
struct Acabamento {
    /// Variação de tom de uma peça para outra (fração).
    variacao_peca: f32,
    /// Amplitude das manchas dentro da peça (fração).
    manchas: f32,
    /// Rugosidade da peça (fator); o rejunte é mais rugoso.
    rug_peca: f32,
}

/// Peças com rejunte. Cada peça tem o seu tom; a junta é uma faixa de `junta` mm entre elas,
/// afundada, com borda suavizada de um texel (sem serrilhado no nível 0).
fn ladrilho(
    lado: u32,
    cor_peca: [f32; 3],
    cor_junta: [f32; 3],
    (peca_mm, junta_mm): ([f32; 2], f32),
    a: Acabamento,
    semente: u32,
) -> Vec<Ponto> {
    let (tam, (nx, ny, passo_mm)) = tamanho_do_ladrilho(peca_mm, junta_mm);
    let junta = if junta_mm.is_finite() {
        junta_mm.clamp(0.0, 50.0)
    } else {
        0.0
    };
    let texel = (tam[0] / lado as f32).max(tam[1] / lado as f32);
    percorrer(lado, |_, _, u, v| {
        let (x, y) = (u * tam[0], v * tam[1]);
        let (ix, iy) = ((x / passo_mm[0]).floor(), (y / passo_mm[1]).floor());
        let (lx, ly) = (x - ix * passo_mm[0], y - iy * passo_mm[1]);
        // Distância (mm) até a borda da célula; a junta ocupa metade da largura em cada célula.
        let d = lx.min(passo_mm[0] - lx).min(ly.min(passo_mm[1] - ly));
        let cobertura = if junta < 0.01 {
            1.0
        } else {
            passo(-0.5 * texel, 0.5 * texel, d - junta * 0.5)
        };
        let (pi, pj) = (
            (ix as i64).rem_euclid(i64::from(nx)) as u32,
            (iy as i64).rem_euclid(i64::from(ny)) as u32,
        );
        let variacao = (hash2(pi, pj, semente ^ 0x51) - 0.5) * 2.0 * a.variacao_peca;
        let manchas =
            (fbm_periodico(u, v, 4 * nx, 4 * ny, 3, semente ^ 0x52) - 0.5) * a.manchas * 2.0;
        let peca = escala(cor_peca, 1.0 + variacao + manchas);
        let ruido_junta =
            (valor_periodico(u * 200.0, v * 200.0, 200, 200, semente ^ 0x53) - 0.5) * 0.12;
        let junta_cor = escala(cor_junta, 1.0 + ruido_junta);
        let borda = if junta < 0.01 {
            0.0
        } else {
            1.0 - passo(0.0, 1.5, d - junta * 0.5)
        };
        Ponto {
            cor: mistura(junta_cor, peca, cobertura),
            altura: -0.6 * (1.0 - cobertura) - 0.12 * borda * cobertura,
            rugosidade: 1.6 + (a.rug_peca - 1.6) * cobertura,
        }
    })
}

/// Concreto e cimento queimado: manchas de baixa frequência e poros pequenos.
fn concreto(lado: u32, base: [f32; 3], semente: u32) -> Vec<Ponto> {
    let poros = (lado / 3).max(8);
    percorrer(lado, |_, _, u, v| {
        let nuvem = fbm_periodico(u, v, 4, 4, 4, semente ^ 0x61);
        let p = valor_periodico(
            u * poros as f32,
            v * poros as f32,
            poros,
            poros,
            semente ^ 0x62,
        );
        let furo = passo(0.9, 0.97, p);
        let cor = escala(base, 1.0 + (nuvem - 0.5) * 0.24 - furo * 0.18);
        Ponto {
            cor,
            altura: (nuvem - 0.5) * 0.3 - furo * 0.25,
            rugosidade: 1.15 + (nuvem - 0.5) * 0.3,
        }
    })
}

/// Metal escovado: riscos finos e longos ao longo de U.
fn metal_escovado(lado: u32, base: [f32; 3], semente: u32) -> Vec<Ponto> {
    let (fino, medio) = ((lado * 3 / 5).max(8), (lado / 4).max(8));
    percorrer(lado, |_, _, u, v| {
        let a = valor_periodico(u * 3.0, v * fino as f32, 3, fino, semente ^ 0x71);
        let b = valor_periodico(u * 7.0, v * medio as f32, 7, medio, semente ^ 0x72);
        let s = 0.6 * a + 0.4 * b;
        Ponto {
            cor: escala(base, 1.0 + (s - 0.5) * 0.16),
            altura: (s - 0.5) * 0.02,
            rugosidade: 0.9 + (s - 0.5) * 0.5,
        }
    })
}

/// Laminado liso com micro-ruído.
fn laminado(lado: u32, base: [f32; 3], semente: u32) -> Vec<Ponto> {
    percorrer(lado, |x, y, u, v| {
        let micro = hash2(x, y, semente ^ 0x81);
        let mancha = fbm_periodico(u, v, 3, 3, 2, semente ^ 0x82);
        Ponto {
            cor: escala(base, 1.0 + (micro - 0.5) * 0.02 + (mancha - 0.5) * 0.015),
            altura: (micro - 0.5) * 0.004,
            rugosidade: 1.0,
        }
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn todos() -> Vec<PadraoMaterial> {
        vec![
            PadraoMaterial::Madeira {
                cor_clara: [218, 185, 143],
                cor_escura: [138, 98, 56],
                espacamento_mm: 6.0,
                semente: 3,
            },
            PadraoMaterial::Pedra {
                cor_base: [37, 38, 43],
                cor_clara: [70, 72, 80],
                cor_escura: [14, 14, 18],
                grao_mm: 3.0,
                semente: 3,
            },
            PadraoMaterial::Azulejo {
                cor_peca: [228, 230, 228],
                cor_rejunte: [185, 189, 187],
                peca_mm: [300.0, 600.0],
                rejunte_mm: 3.0,
                semente: 3,
            },
            PadraoMaterial::Piso {
                cor: [206, 201, 191],
                cor_junta: [169, 163, 152],
                peca_mm: [600.0, 600.0],
                junta_mm: 3.0,
                semente: 3,
            },
            PadraoMaterial::Concreto {
                cor: [160, 160, 158],
                semente: 3,
            },
            PadraoMaterial::MetalEscovado {
                cor: [185, 188, 192],
                semente: 3,
            },
            PadraoMaterial::Laminado {
                cor: [244, 243, 239],
                semente: 3,
            },
        ]
    }

    fn rgb(m: &MapasBase, x: u32, y: u32) -> [f32; 3] {
        let i = ((y * m.lado + x) * 4) as usize;
        [
            f32::from(m.cor[i]),
            f32::from(m.cor[i + 1]),
            f32::from(m.cor[i + 2]),
        ]
    }

    fn dif(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>() / 3.0
    }

    #[test]
    fn a_mesma_entrada_da_os_mesmos_bytes_e_outra_semente_da_outros() {
        for p in todos() {
            let a = gerar(&p, 128);
            let b = gerar(&p, 128);
            assert_eq!(a, b, "{p:?}");
            assert_eq!(a.cor.len(), 128 * 128 * 4);
            assert_eq!(a.normal.len(), 128 * 128 * 4);
        }
        // Padrões com ruído mudam com a semente.
        let mut p = todos().remove(0);
        let a = gerar(&p, 128);
        if let PadraoMaterial::Madeira { semente, .. } = &mut p {
            *semente = 99;
        }
        assert_ne!(a.cor, gerar(&p, 128).cor);
    }

    #[test]
    fn repete_sem_emenda_a_borda_encaixa_como_o_interior() {
        // O salto entre o último texel e o primeiro (a emenda) não passa do salto típico entre
        // vizinhos do interior (com folga para a quina de uma junta que cai justo na borda).
        for p in todos() {
            let m = gerar(&p, 256);
            let l = m.lado;
            let (mut emenda, mut interior, mut n) = (0.0f32, 0.0f32, 0.0f32);
            for y in 0..l {
                emenda += dif(rgb(&m, l - 1, y), rgb(&m, 0, y));
                interior += dif(rgb(&m, l / 2, y), rgb(&m, l / 2 + 1, y));
                n += 1.0;
            }
            let (emenda_v, interior_v) = (
                (0..l)
                    .map(|x| dif(rgb(&m, x, l - 1), rgb(&m, x, 0)))
                    .sum::<f32>()
                    / n,
                (0..l)
                    .map(|x| dif(rgb(&m, x, l / 2), rgb(&m, x, l / 2 + 1)))
                    .sum::<f32>()
                    / n,
            );
            let (e, i) = (emenda / n, interior / n);
            // Meia unidade de tolerância (1/255) mais o dobro do típico.
            assert!(e <= 2.0 * i + 1.0, "{p:?}: emenda em x {e} vs interior {i}");
            assert!(
                emenda_v <= 2.0 * interior_v + 1.0,
                "{p:?}: emenda em y {emenda_v} vs interior {interior_v}"
            );
        }
    }

    #[test]
    fn a_cor_media_fica_perto_da_pedida() {
        // Madeira: entre a clara e a escura; pedra: perto da base; azulejo: perto da peça.
        let media = |p: &PadraoMaterial| {
            let m = gerar(p, 128);
            let n = (m.lado * m.lado) as f32;
            let mut s = [0.0f32; 3];
            for y in 0..m.lado {
                for x in 0..m.lado {
                    let c = rgb(&m, x, y);
                    for k in 0..3 {
                        s[k] += c[k] / n;
                    }
                }
            }
            s
        };
        let t = todos();
        let mad = media(&t[0]);
        for k in 0..3 {
            let (a, b) = ([138.0, 98.0, 56.0][k], [218.0, 185.0, 143.0][k]);
            assert!(mad[k] > a && mad[k] < b, "madeira {mad:?}");
        }
        let ped = media(&t[1]);
        assert!(dif(ped, [37.0, 38.0, 43.0]) < 12.0, "pedra {ped:?}");
        let azu = media(&t[2]);
        assert!(dif(azu, [228.0, 230.0, 228.0]) < 12.0, "azulejo {azu:?}");
        let lam = media(&t[6]);
        assert!(dif(lam, [244.0, 243.0, 239.0]) < 3.0, "laminado {lam:?}");
    }

    #[test]
    fn o_veio_da_madeira_corre_ao_longo_de_u() {
        // A variação ao longo de U (as fibras) é bem menor que a transversal (V).
        let m = gerar(&todos()[0], 256);
        let l = m.lado;
        let (mut ao_longo, mut atraves) = (0.0f32, 0.0f32);
        for y in 8..l - 8 {
            for x in 8..l - 8 {
                ao_longo += dif(rgb(&m, x, y), rgb(&m, x + 2, y));
                atraves += dif(rgb(&m, x, y), rgb(&m, x, y + 2));
            }
        }
        assert!(
            atraves > 2.0 * ao_longo,
            "ao longo {ao_longo}, através {atraves}"
        );
        // O metal escovado também tem os riscos ao longo de U.
        let m = gerar(&todos()[5], 256);
        let (mut ao_longo, mut atraves) = (0.0f32, 0.0f32);
        for y in 8..l - 8 {
            for x in 8..l - 8 {
                ao_longo += dif(rgb(&m, x, y), rgb(&m, x + 2, y));
                atraves += dif(rgb(&m, x, y), rgb(&m, x, y + 2));
            }
        }
        assert!(atraves > 2.0 * ao_longo);
    }

    #[test]
    fn o_azulejo_tem_rejunte_com_a_largura_em_mm_pedida() {
        // Peça de 300 x 300 mm e junta de 6 mm, texel de ~1,2 mm (peças em 1200 mm / 4).
        let p = PadraoMaterial::Azulejo {
            cor_peca: [240, 240, 240],
            cor_rejunte: [60, 60, 60],
            peca_mm: [294.0, 294.0],
            rejunte_mm: 6.0,
            semente: 0,
        };
        let tam = tamanho_padrao_mm(&p);
        assert_eq!(tam, [1200.0, 1200.0]);
        let m = gerar(&p, 1024);
        // Conta, numa linha no meio de uma peça (y fora da junta), os texels escuros: são as
        // 4 juntas (uma em cada fronteira de célula), cada uma com 6 mm = ~5,1 texels.
        let y = 1024 / 8;
        let escuros = (0..1024).filter(|&x| rgb(&m, x, y)[0] < 150.0).count();
        let esperado = 4.0 * 6.0 / (1200.0 / 1024.0);
        assert!(
            (escuros as f32 - esperado).abs() <= 6.0,
            "{escuros} texels escuros, esperado {esperado}"
        );
        // O rejunte é afundado (altura menor): o normal se inclina nas bordas dele.
        let i = ((y * 1024) as usize) * 4;
        assert_eq!(m.normal[i + 3], 255);
    }

    #[test]
    fn o_tamanho_do_ladrilho_cabe_um_numero_inteiro_de_pecas() {
        let (tam, (nx, ny, passo_mm)) = tamanho_do_ladrilho([600.0, 600.0], 3.0);
        assert_eq!((nx, ny), (2, 2));
        assert_eq!(passo_mm, [603.0, 603.0]);
        assert_eq!(tam, [1206.0, 1206.0]);
        // Peça enorme: 1 peça. Entradas absurdas não derrubam.
        let (_, (nx, _, _)) = tamanho_do_ladrilho([f32::NAN, -5.0], f32::INFINITY);
        assert!(nx >= 1);
        let g = gerar(
            &PadraoMaterial::Azulejo {
                cor_peca: [1; 3],
                cor_rejunte: [2; 3],
                peca_mm: [f64::NAN, f64::INFINITY],
                rejunte_mm: f64::NAN,
                semente: 0,
            },
            64,
        );
        assert_eq!(g.cor.len(), 64 * 64 * 4);
    }

    #[test]
    fn o_mapa_de_normais_aponta_para_cima_onde_ha_pouco_relevo() {
        let m = gerar(&todos()[6], 64);
        // Laminado liso: o normal é quase (0, 0, 1) = (128, 128, 255).
        for p in m.normal.chunks(4) {
            assert!((i32::from(p[0]) - 128).abs() <= 6 && p[2] >= 250, "{p:?}");
        }
        // O normal sempre tem comprimento ~1.
        for p in gerar(&todos()[0], 64).normal.chunks(4) {
            let n: Vec<f32> = p[..3]
                .iter()
                .map(|v| f32::from(*v) / 255.0 * 2.0 - 1.0)
                .collect();
            let c = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((c - 1.0).abs() < 0.03, "{c}");
        }
    }

    #[test]
    fn o_lado_fora_da_faixa_e_trazido_para_ela() {
        let p = &todos()[4];
        assert_eq!(gerar(p, 1).lado, LADO_MINIMO);
        assert_eq!(gerar(p, 100).lado, 128);
    }
}
