//! Testes da revisão: erro silencioso é pior que `None`.
//!
//! Cobrem sanidade da espessura, classificação linear (ruído de f32, T-junções,
//! lascas), montagens e vários corpos, `retangular` estrito, determinismo,
//! mão direita dos eixos, faces duplicadas e material/veio.

mod comum;
use comum::*;

use std::f64::consts::{FRAC_PI_2, TAU};

fn tol() -> Tolerancias {
    Tolerancias::default()
}

fn medir_ok(malha: &[Triangulo]) -> Candidata {
    medir(malha, &tol()).expect("deveria ser candidata")
}

// ---------------------------------------------------------------------------
// Item 1: sanidade da espessura (chapa = espessura é a menor medida)
// ---------------------------------------------------------------------------

#[test]
fn tampo_com_borda_boleada_nao_vira_chapa_errada() {
    let (c, l, e, r) = (1800.0, 600.0, 25.0, 10.0);
    // Perfil no plano yz com a borda frontal em meia-cana (8 facetas por quarto).
    let mut perfil: Vec<P2> = vec![[0.0, 0.0], [l - r, 0.0]];
    for k in 1..=8 {
        let a = -FRAC_PI_2 + FRAC_PI_2 * f64::from(k) / 8.0;
        perfil.push([l - r + r * a.cos(), r + r * a.sin()]);
    }
    perfil.push([l, e - r]);
    for k in 1..=8 {
        let a = FRAC_PI_2 * f64::from(k) / 8.0;
        perfil.push([l - r + r * a.cos(), e - r + r * a.sin()]);
    }
    perfil.push([0.0, e]);
    let malha = eixos_zxy(&prisma(&perfil, &[], c));
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn lateral_com_meia_esquadria_nao_vira_chapa_errada() {
    let perfil: Vec<P2> = vec![[0.0, 0.0], [720.0, 0.0], [702.0, 18.0], [0.0, 18.0]];
    let malha = eixos_zxy(&prisma(&perfil, &[], 560.0));
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn furo_de_cavilha_na_borda_nao_vira_chapa_errada() {
    let mut m = caixa(720.0, 560.0, 18.0);
    m.drain(8..10); // remove a face x=0 e refaz com furo
    let (cy, cz, r, prof) = (280.0, 9.0, 4.0, 30.0);
    let circ: Vec<P2> = (0..24)
        .map(|k| {
            let a = TAU * f64::from(k) / 24.0;
            [cy + r * a.cos(), cz + r * a.sin()]
        })
        .collect();
    m.extend(eixos_zxy(&tampa(
        &retangulo(560.0, 18.0),
        std::slice::from_ref(&circ),
        0.0,
        true,
    )));
    m.extend(eixos_zxy(&parede(&circ, 0.0, prof)));
    m.extend(eixos_zxy(&tampa(&circ, &[], prof, true)));
    assert_eq!(medir(&m, &tol()), None);
}

/// Lateral x=c inclinada em `graus` (desloca x dos vértices em x>0 conforme z).
fn caixa_fora_de_esquadro(graus: f64) -> Vec<Triangulo> {
    let k = graus.to_radians().tan();
    caixa(720.0, 560.0, 18.0)
        .iter()
        .map(|t| Triangulo {
            posicoes: t.posicoes.map(|p| {
                if p[0] > 0.0 {
                    [p[0] + k * p[2], p[1], p[2]]
                } else {
                    p
                }
            }),
            ..*t
        })
        .collect()
}

#[test]
fn lateral_fora_de_esquadro_nunca_vira_prisma_de_espessura_560() {
    // Pelo critério linear a lateral inclinada 18 mm * tan(a) deve caber em 0,03 mm
    // (a <= 0,095 grau): a peça continua sendo a chapa de 18 mm. Passando disso, a
    // única direção que serve é a do prisma de 560 mm, que a sanidade recusa.
    for graus in [0.04, 0.049, 0.051, 0.09] {
        let c = medir_ok(&caixa_fora_de_esquadro(graus));
        assert!(perto(c.espessura_mm, 18.0, 1e-6), "{graus}: {c:?}");
        assert!(perto(c.comprimento_mm, 720.0, 0.05), "{graus}: {c:?}");
        assert!(perto(c.largura_mm, 560.0, 0.05), "{graus}: {c:?}");
    }
    for graus in [0.1, 0.2, 1.0] {
        assert_eq!(
            medir(&caixa_fora_de_esquadro(graus), &tol()),
            None,
            "{graus}"
        );
    }
}

#[test]
fn lateral_04_grau_fora_de_esquadro_continua_constante() {
    // Item 6: a diferença de áreas entre as faces (0,0126 mm * 560 mm) cabe em
    // tol * 2 * (comprimento + largura).
    let c = medir_ok(&caixa_fora_de_esquadro(0.04));
    assert!(c.espessura_constante);
}

#[test]
fn pe_continua_candidata_com_espessura_igual_a_largura() {
    let c = medir_ok(&caixa(40.0, 40.0, 700.0));
    afirmar_medidas(&c, 700.0, 40.0, 40.0, 1e-9);
}

// ---------------------------------------------------------------------------
// Item 2: classificação linear (ruído de f32, T-junção, lascas)
// ---------------------------------------------------------------------------

fn rotacoes(i: usize) -> (f64, f64, f64) {
    let i = i as f64;
    (0.1 * i, -0.07 * i + 0.3, 0.13 * i)
}

#[test]
fn chapa_2750_com_tjuncao_e_f32_em_varias_rotacoes() {
    for i in 0..40 {
        let (rx, ry, rz) = rotacoes(i);
        for base in [
            caixa(2750.0, 1830.0, 18.0),
            caixa_com_tjuncao(2750.0, 1830.0, 18.0),
        ] {
            let m = f32_mm(&rotacionar(&base, rx, ry, rz, [0.0; 3]));
            let c = medir(&m, &tol()).unwrap_or_else(|| panic!("rotação {i}: None"));
            assert!(perto(c.espessura_mm, 18.0, 0.02), "rotação {i}: {c:?}");
            assert!(perto(c.comprimento_mm, 2750.0, 0.05), "rotação {i}: {c:?}");
            assert!(perto(c.largura_mm, 1830.0, 0.05), "rotação {i}: {c:?}");
            assert!(c.retangular && c.espessura_constante, "rotação {i}: {c:?}");
        }
    }
}

#[test]
fn chapa_a_20_metros_em_f32_de_metros_convertida_com_transformar() {
    for (rx, ry, rz) in [
        (0.0, 0.0, 0.5),
        (0.1, 0.05, 0.5),
        (0.3, -0.2, 0.7),
        (1.2, 0.4, -2.0),
    ] {
        for base in [
            caixa(2750.0, 1830.0, 18.0),
            caixa_com_tjuncao(2750.0, 1830.0, 18.0),
        ] {
            let longe = rotacionar(&base, rx, ry, rz, [20000.0, 15000.0, 800.0]);
            let em_metros = em_metros_f32(&longe);
            let mm = transformar(&em_metros, &matriz_identidade(), 1000.0);
            let c = medir(&mm, &tol()).expect("a 20 m em f32");
            assert!(perto(c.espessura_mm, 18.0, 0.02), "{c:?}");
            assert!(perto(c.comprimento_mm, 2750.0, 0.05), "{c:?}");
            assert!(perto(c.largura_mm, 1830.0, 0.05), "{c:?}");
            assert!(c.retangular && c.espessura_constante, "{c:?}");
        }
    }
}

#[test]
fn lascas_no_topo_nao_mudam_a_espessura() {
    // Ponto interno do topo a h mm da aresta: gera triângulos de altura h. Abaixo da
    // tolerância linear (0,03) são lascas; acima, triângulos finos mas válidos.
    for h in [5.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.005] {
        let exata = rotacionar(
            &caixa_com_lasca(2750.0, 1830.0, 18.0, h),
            0.1,
            0.05,
            0.5,
            [20000.0, 15000.0, 800.0],
        );
        let metros = transformar(&em_metros_f32(&exata), &matriz_identidade(), 1000.0);
        let local = f32_mm(&rotacionar(
            &caixa_com_lasca(2750.0, 1830.0, 18.0, h),
            0.3,
            -0.2,
            0.7,
            [0.0; 3],
        ));
        for (nome, malha) in [("exata", exata), ("20 m f32", metros), ("local f32", local)] {
            let c = medir(&malha, &tol()).unwrap_or_else(|| panic!("lasca {h} {nome}: None"));
            assert!(perto(c.espessura_mm, 18.0, 0.02), "lasca {h} {nome}: {c:?}");
            assert!(
                perto(c.comprimento_mm, 2750.0, 0.05),
                "lasca {h} {nome}: {c:?}"
            );
            assert!(c.retangular, "lasca {h} {nome}: {c:?}");
        }
    }
}

#[test]
fn topo_levemente_inclinado_so_passa_se_couber_na_tolerancia_linear() {
    // Inclinação de 2750 mm * tan(a): precisa caber em 0,03 mm (a <= 0,00063 grau).
    // Acima disso a medida sairia errada em silêncio: melhor None.
    let topo_inclinado = |graus: f64| -> Vec<Triangulo> {
        let k = graus.to_radians().tan();
        caixa(2750.0, 1830.0, 18.0)
            .iter()
            .map(|t| Triangulo {
                posicoes: t.posicoes.map(|p| {
                    if p[2] > 0.0 {
                        [p[0], p[1], p[2] + k * p[0]]
                    } else {
                        p
                    }
                }),
                ..*t
            })
            .collect()
    };
    for graus in [0.0, 0.0002, 0.0005] {
        let c = medir_ok(&topo_inclinado(graus));
        assert!(perto(c.espessura_mm, 18.0, 0.03), "{graus}: {c:?}");
    }
    for graus in [0.005, 0.04, 0.2] {
        assert_eq!(medir(&topo_inclinado(graus), &tol()), None, "{graus}");
    }
}

// ---------------------------------------------------------------------------
// Item 3: montagens e vários corpos
// ---------------------------------------------------------------------------

#[test]
fn armario_inteiro_numa_malha_nao_e_chapa() {
    let (w, d, h, e) = (700.0, 550.0, 2000.0, 18.0);
    let mut m = Vec::new();
    m.extend(caixa_em(0.0, 6.0, 0.0, e, d, h));
    m.extend(caixa_em(w - e, 6.0, 0.0, w, d, h));
    m.extend(caixa_em(e, 6.0, 0.0, w - e, d, e));
    m.extend(caixa_em(e, 6.0, h - e, w - e, d, h));
    m.extend(caixa_em(e, 6.0, 1000.0, w - e, d - 20.0, 1000.0 + e));
    m.extend(caixa_em(0.0, 0.0, 0.0, w, 6.0, h));
    assert_eq!(medir(&m, &tol()), None);
}

#[test]
fn gaveta_aberta_em_cima_nao_e_chapa() {
    let mut g = Vec::new();
    g.extend(caixa_em(0.0, 0.0, 0.0, 500.0, 400.0, 15.0));
    g.extend(caixa_em(0.0, 0.0, 15.0, 15.0, 400.0, 150.0));
    g.extend(caixa_em(485.0, 0.0, 15.0, 500.0, 400.0, 150.0));
    g.extend(caixa_em(15.0, 0.0, 15.0, 485.0, 15.0, 150.0));
    g.extend(caixa_em(15.0, 385.0, 15.0, 485.0, 400.0, 150.0));
    assert_eq!(medir(&g, &tol()), None);
}

#[test]
fn duas_prateleiras_empilhadas_nao_sao_chapa() {
    let mut p = caixa_em(0.0, 0.0, 0.0, 720.0, 560.0, 18.0);
    p.extend(caixa_em(0.0, 0.0, 300.0, 720.0, 560.0, 318.0));
    assert_eq!(medir(&p, &tol()), None);
}

#[test]
fn duas_chapas_lado_a_lado_com_folga_sao_dois_corpos() {
    let mut q = caixa_em(0.0, 0.0, 0.0, 720.0, 560.0, 18.0);
    q.extend(caixa_em(723.0, 0.0, 0.0, 1443.0, 560.0, 18.0));
    assert_eq!(medir(&q, &tol()), None);
    // Cada uma sozinha continua candidata.
    assert!(medir(&q[..12], &tol()).is_some());
    assert!(medir(&q[12..], &tol()).is_some());
}

#[test]
fn bandeja_com_rebaixo_enorme_nao_e_chapa() {
    // Rebaixo de 700 x 500 sobre 720 x 560: a face de cima fica com 13% da de baixo.
    let malha = caixa_com_rebaixo(
        720.0,
        560.0,
        18.0,
        &retangulo_em(10.0, 30.0, 710.0, 530.0),
        8.0,
    );
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn chapa_com_rasgo_de_fundo_continua_candidata() {
    let malha = caixa_com_rebaixo(
        720.0,
        560.0,
        18.0,
        &retangulo_em(100.0, 100.0, 300.0, 200.0),
        8.0,
    );
    let c = medir_ok(&malha);
    assert!(!c.espessura_constante);
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
}

// ---------------------------------------------------------------------------
// Item 4: `retangular` exige laterais sobre os quatro lados
// ---------------------------------------------------------------------------

#[test]
fn furos_pequenos_e_chanfro_nao_sao_retangulares() {
    // Furo 6x6: a área perdida (36 mm2) cabe na tolerância de área, mas as paredes
    // do furo não estão sobre os lados.
    let furo = retangulo_em(100.0, 100.0, 106.0, 106.0);
    let c = medir_ok(&prisma(&retangulo(720.0, 560.0), &[furo], 18.0));
    assert!(!c.retangular, "{c:?}");
    assert!(c.espessura_constante);
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);

    let furo = retangulo_em(100.0, 100.0, 112.0, 111.0);
    let c = medir_ok(&prisma(&retangulo(2750.0, 1830.0), &[furo], 18.0));
    assert!(!c.retangular, "{c:?}");

    let octogono: Vec<P2> = (0..8)
        .map(|k| {
            let a = TAU * f64::from(k) / 8.0;
            [200.0 + 4.0 * a.cos(), 200.0 + 4.0 * a.sin()]
        })
        .collect();
    let c = medir_ok(&prisma(&retangulo(720.0, 560.0), &[octogono], 18.0));
    assert!(!c.retangular, "{c:?}");

    let chanfro: Vec<P2> = vec![
        [0.0, 0.0],
        [712.0, 0.0],
        [720.0, 8.0],
        [720.0, 560.0],
        [0.0, 560.0],
    ];
    let c = medir_ok(&prisma(&chanfro, &[], 18.0));
    assert!(!c.retangular, "{c:?}");
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
}

#[test]
fn retangular_continua_valendo_com_ruido_e_rotacao() {
    for i in 0..10 {
        let (rx, ry, rz) = rotacoes(i);
        let m = f32_mm(&rotacionar(
            &caixa_com_tjuncao(2750.0, 1830.0, 18.0),
            rx,
            ry,
            rz,
            [0.0; 3],
        ));
        assert!(medir_ok(&m).retangular, "rotação {i}");
    }
}

// ---------------------------------------------------------------------------
// Item 5: determinismo com muitas normais distintas
// ---------------------------------------------------------------------------

fn tampo_redondo(segmentos: usize) -> Vec<Triangulo> {
    let contorno: Vec<P2> = (0..segmentos)
        .map(|k| {
            let a = TAU * k as f64 / segmentos as f64;
            [300.0 * a.cos(), 300.0 * a.sin()]
        })
        .collect();
    prisma(&contorno, &[], 25.0)
}

fn tampas_e_laterais(malha: &[Triangulo], z_topo: f64) -> (Vec<Triangulo>, Vec<Triangulo>) {
    malha.iter().partition(|t| {
        t.posicoes.iter().all(|p| p[2] == 0.0) || t.posicoes.iter().all(|p| p[2] == z_topo)
    })
}

#[test]
fn tampo_redondo_com_muitos_segmentos_nao_depende_da_ordem() {
    for segmentos in [1100, 2501] {
        let m = tampo_redondo(segmentos);
        let (tampas, laterais) = tampas_e_laterais(&m, 25.0);
        let mut tampas_primeiro = tampas.clone();
        tampas_primeiro.extend(laterais.clone());
        let mut laterais_primeiro = laterais;
        laterais_primeiro.extend(tampas);
        let a = medir(&tampas_primeiro, &tol())
            .unwrap_or_else(|| panic!("{segmentos}: tampas primeiro"));
        let b = medir(&laterais_primeiro, &tol())
            .unwrap_or_else(|| panic!("{segmentos}: laterais primeiro"));
        assert_eq!(a, b, "{segmentos}");
        assert!(perto(a.espessura_mm, 25.0, 1e-9));
        assert!(!a.retangular);
    }
}

#[test]
fn ruido_f32_nao_quebra_a_ordem_dos_triangulos() {
    let contorno: Vec<P2> = (0..60)
        .map(|k| {
            let a = TAU * f64::from(k) / 60.0;
            [600.0 * a.cos(), 400.0 * a.sin()]
        })
        .collect();
    let base = transformar(
        &em_metros_f32(&rotacionar(
            &prisma(&contorno, &[], 18.0),
            0.2,
            0.1,
            0.9,
            [20000.0, 3000.0, 900.0],
        )),
        &matriz_identidade(),
        1000.0,
    );
    let referencia = medir_ok(&base);
    for semente in 1..20 {
        assert_eq!(
            medir_ok(&embaralhar(&base, semente)),
            referencia,
            "semente {semente}"
        );
    }
}

// ---------------------------------------------------------------------------
// Item 7: triedro de mão direita
// ---------------------------------------------------------------------------

#[test]
fn eixos_formam_triedro_de_mao_direita() {
    for i in 0..30 {
        let (rx, ry, rz) = rotacoes(i);
        let m = rotacionar(
            &caixa(720.0, 560.0, 18.0),
            3.7 * rx,
            ry,
            rz,
            [1.0, 2.0, 3.0],
        );
        for malha in [
            m.clone(),
            inverter_sentido(&m),
            embaralhar(&m, i as u64 + 1),
        ] {
            let c = medir_ok(&malha);
            afirmar_base_ortonormal(&c);
            assert!(
                perto(determinante_dos_eixos(&c), 1.0, 1e-9),
                "rotação {i}: {c:?}"
            );
        }
    }
}

#[test]
fn eixos_de_mao_direita_tambem_em_malha_espelhada() {
    let mut m = matriz_identidade();
    m[0] = -1.0;
    let espelhada = transformar(
        &rotacionar(&caixa(720.0, 560.0, 18.0), 0.3, 0.2, 0.1, [0.0; 3]),
        &m,
        1.0,
    );
    let c = medir_ok(&espelhada);
    assert!(perto(determinante_dos_eixos(&c), 1.0, 1e-9), "{c:?}");
}

#[test]
fn eixo_largura_e_espessura_vezes_comprimento() {
    let c = medir_ok(&rotacionar(
        &caixa(720.0, 560.0, 18.0),
        0.4,
        1.1,
        -2.0,
        [0.0; 3],
    ));
    let esperado = cruz(c.eixo_espessura, c.eixo_comprimento);
    for (obtido, esperado) in c.eixo_largura.iter().zip(esperado) {
        assert!(perto(*obtido, esperado, 1e-12));
    }
}

// ---------------------------------------------------------------------------
// Item 8: faces duplicadas
// ---------------------------------------------------------------------------

#[test]
fn tampa_duplicada_nao_muda_o_resultado() {
    let base = caixa(720.0, 560.0, 18.0);
    let referencia = medir_ok(&base);
    // Topo repetido com o mesmo sentido, com sentido invertido e com vértices girados.
    let mut m = base.clone();
    m.extend_from_slice(&base[2..4]);
    assert!(quase_igual(&medir_ok(&m), &referencia, 1e-9));
    let mut m = base.clone();
    m.extend(inverter_sentido(&base[2..4]));
    let c = medir_ok(&m);
    assert!(c.retangular && c.espessura_constante, "{c:?}");
    assert!(quase_igual(&c, &referencia, 1e-9));
    let mut m = base.clone();
    m.extend(base[2..4].iter().map(|t| Triangulo {
        posicoes: [t.posicoes[1], t.posicoes[2], t.posicoes[0]],
        ..*t
    }));
    assert!(quase_igual(&medir_ok(&m), &referencia, 1e-9));
}

#[test]
fn tudo_duplicado_dupla_face() {
    let base = rotacionar(&caixa(720.0, 560.0, 18.0), 0.3, 0.2, 0.1, [5.0, 5.0, 5.0]);
    let mut todos = base.clone();
    todos.extend(inverter_sentido(&base));
    let c = medir_ok(&todos);
    assert!(c.retangular && c.espessura_constante, "{c:?}");
    assert!(quase_igual(&c, &medir_ok(&base), 1e-9));
}

#[test]
fn duplicata_com_ruido_dentro_da_tolerancia_linear_tambem_some() {
    let base = caixa(720.0, 560.0, 18.0);
    let mut m = base.clone();
    m.extend(base[2..4].iter().map(|t| Triangulo {
        posicoes: t.posicoes.map(|p| [p[0] + 0.01, p[1], p[2]]),
        ..*t
    }));
    let c = medir_ok(&m);
    assert!(c.espessura_constante, "{c:?}");
}

// ---------------------------------------------------------------------------
// Item 9: material (área sem material conta) e veio (referência determinística)
// ---------------------------------------------------------------------------

#[test]
fn area_sem_material_maior_que_a_com_material_da_none() {
    // Base (triângulos 0 e 1) com material 3; topo (2 e 3) sem material, mais um
    // rebaixo... aqui: topo inteiro sem material e base só com metade.
    let malha = com_material(&caixa(720.0, 560.0, 18.0), |i| {
        if i == 0 { Some(3) } else { None }
    });
    assert_eq!(medir_ok(&malha).material, None);
}

#[test]
fn empate_entre_sem_material_e_com_material_fica_com_o_material() {
    let malha = com_material(&caixa(720.0, 560.0, 18.0), |i| match i {
        0 | 1 => Some(3),
        _ => None,
    });
    assert_eq!(medir_ok(&malha).material, Some(3));
}

#[test]
fn material_com_maior_area_vence_o_sem_material() {
    let malha = com_material(&caixa(720.0, 560.0, 18.0), |i| match i {
        0..=2 => Some(6),
        _ => None,
    });
    assert_eq!(medir_ok(&malha).material, Some(6));
}

#[test]
fn veio_usa_faces_sem_material_quando_ele_domina() {
    let eu = [1.0, 0.0, 0.0];
    let ev = [0.0, 1.0, 0.0];
    let malha = com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0);
    let malha = com_material(&malha, |i| if i == 0 { Some(2) } else { None });
    let c = medir_ok(&malha);
    assert_eq!(c.material, None);
    assert!(c.veio.is_some());
}

#[test]
fn referencia_do_veio_nao_depende_da_ordem_de_entrada() {
    // Cada triângulo externo com U a um ângulo ligeiramente diferente (dentro de 0,5
    // grau): a média e a referência têm de sair idênticas em qualquer ordem.
    let mut malha = caixa(720.0, 560.0, 18.0);
    for (i, t) in malha.iter_mut().enumerate().take(4) {
        let (s, c) = (0.05 * i as f64).to_radians().sin_cos();
        let (eu, ev) = ([c, s, 0.0], [-s, c, 0.0]);
        t.uvs = Some(t.posicoes.map(|p| [dot(p, eu) / 720.0, dot(p, ev) / 720.0]));
    }
    let referencia = medir_ok(&malha);
    assert!(referencia.veio.is_some());
    for semente in 1..30 {
        assert_eq!(
            medir_ok(&embaralhar(&malha, semente)),
            referencia,
            "{semente}"
        );
    }
}
