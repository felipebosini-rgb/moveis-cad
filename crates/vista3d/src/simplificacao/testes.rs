use super::*;
use crate::cena::MalhaMundo;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

// --- geradores de malha -----------------------------------------------------------------------

/// Esfera por latitude e longitude (fechada, com vértices soldados nos polos).
pub(crate) fn esfera(raio: f64, aneis: u32, setores: u32, centro: V3) -> MalhaMundo {
    let mut m = MalhaMundo::default();
    m.posicoes.push([centro[0], centro[1], centro[2] + raio]);
    for i in 1..aneis {
        let t = std::f64::consts::PI * f64::from(i) / f64::from(aneis);
        for j in 0..setores {
            let f = 2.0 * std::f64::consts::PI * f64::from(j) / f64::from(setores);
            m.posicoes.push([
                centro[0] + raio * t.sin() * f.cos(),
                centro[1] + raio * t.sin() * f.sin(),
                centro[2] + raio * t.cos(),
            ]);
        }
    }
    m.posicoes.push([centro[0], centro[1], centro[2] - raio]);
    let sul = (m.posicoes.len() - 1) as u32;
    let v = |i: u32, j: u32| 1 + (i - 1) * setores + (j % setores);
    for j in 0..setores {
        m.triangulos.push([0, v(1, j), v(1, j + 1)]);
    }
    for i in 1..aneis - 1 {
        for j in 0..setores {
            m.triangulos.push([v(i, j), v(i + 1, j), v(i + 1, j + 1)]);
            m.triangulos.push([v(i, j), v(i + 1, j + 1), v(i, j + 1)]);
        }
    }
    for j in 0..setores {
        m.triangulos
            .push([sul, v(aneis - 1, j + 1), v(aneis - 1, j)]);
    }
    m.cores = vec![[200, 100, 50, 255]; m.triangulos.len()];
    m
}

/// Grade `n x n` em z = 0 (de 0 a `lado`), aberta (tem bordas), com ondulação `amplitude`.
pub(crate) fn grade(n: u32, lado: f64, amplitude: f64) -> MalhaMundo {
    let mut m = MalhaMundo::default();
    for i in 0..=n {
        for j in 0..=n {
            let (x, y) = (
                lado * f64::from(i) / f64::from(n),
                lado * f64::from(j) / f64::from(n),
            );
            let z = amplitude * (x * 0.02).sin() * (y * 0.015).cos();
            m.posicoes.push([x, y, z]);
        }
    }
    let v = |i: u32, j: u32| i * (n + 1) + j;
    for i in 0..n {
        for j in 0..n {
            m.triangulos.push([v(i, j), v(i + 1, j), v(i + 1, j + 1)]);
            m.triangulos.push([v(i, j), v(i + 1, j + 1), v(i, j + 1)]);
        }
    }
    m.cores = vec![[10, 20, 30, 255]; m.triangulos.len()];
    m
}

/// Toro com `u` x `v` divisões.
pub(crate) fn toro(maior: f64, menor: f64, u: u32, v: u32) -> MalhaMundo {
    let mut m = MalhaMundo::default();
    for i in 0..u {
        let a = 2.0 * std::f64::consts::PI * f64::from(i) / f64::from(u);
        for j in 0..v {
            let b = 2.0 * std::f64::consts::PI * f64::from(j) / f64::from(v);
            m.posicoes.push([
                (maior + menor * b.cos()) * a.cos(),
                (maior + menor * b.cos()) * a.sin(),
                menor * b.sin(),
            ]);
        }
    }
    let id = |i: u32, j: u32| (i % u) * v + (j % v);
    for i in 0..u {
        for j in 0..v {
            m.triangulos
                .push([id(i, j), id(i + 1, j), id(i + 1, j + 1)]);
            m.triangulos
                .push([id(i, j), id(i + 1, j + 1), id(i, j + 1)]);
        }
    }
    m.cores = vec![[1, 2, 3, 255]; m.triangulos.len()];
    m
}

// --- distância real (Hausdorff por amostragem) ------------------------------------------------

/// Pontos nos triângulos de `m` (cantos, meios e centro de cada um, mais uma grade 3 x 3).
fn amostras(m: &MalhaMundo, passo: usize) -> Vec<V3> {
    let mut r = Vec::new();
    for i in (0..m.triangulos.len()).step_by(passo.max(1)) {
        let [a, b, c] = m.vertices_do_triangulo(i);
        for (u, v) in [
            (0.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (0.5, 0.0),
            (0.0, 0.5),
            (0.5, 0.5),
            (1.0 / 3.0, 1.0 / 3.0),
        ] {
            let w = 1.0 - u - v;
            r.push([
                a[0] * w + b[0] * u + c[0] * v,
                a[1] * w + b[1] * u + c[1] * v,
                a[2] * w + b[2] * u + c[2] * v,
            ]);
        }
    }
    r
}

fn distancia_a_malha(p: V3, m: &MalhaMundo) -> f64 {
    let mut melhor = f64::MAX;
    for i in 0..m.triangulos.len() {
        let [a, b, c] = m.vertices_do_triangulo(i);
        let q = ponto_mais_perto_do_triangulo(p, a, b, c);
        melhor = melhor.min(distancia(p, q));
    }
    melhor
}

/// Distância de Hausdorff simétrica aproximada por amostragem.
pub(crate) fn hausdorff(a: &MalhaMundo, b: &MalhaMundo) -> f64 {
    let mut h = 0.0f64;
    for p in amostras(a, 7) {
        h = h.max(distancia_a_malha(p, b));
    }
    for p in amostras(b, 3) {
        h = h.max(distancia_a_malha(p, a));
    }
    h
}

fn volume_com_sinal(m: &MalhaMundo) -> f64 {
    let mut v = 0.0;
    for i in 0..m.triangulos.len() {
        let [a, b, c] = m.vertices_do_triangulo(i);
        v += dot(a, cruz(b, c)) / 6.0;
    }
    v
}

/// Arestas de borda (um só triângulo) como pares de posições (ordenados) da malha.
fn arestas_de_borda(m: &MalhaMundo) -> Vec<(V3, V3)> {
    let mut contagem: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for t in &m.triangulos {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *contagem.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    contagem
        .into_iter()
        .filter(|(_, n)| *n == 1)
        .map(|((a, b), _)| (m.posicoes[a as usize], m.posicoes[b as usize]))
        .collect()
}

fn distancia_ao_segmento(p: V3, a: V3, b: V3) -> f64 {
    let ab = subtrair(b, a);
    let t = (dot(subtrair(p, a), ab) / dot(ab, ab).max(1e-30)).clamp(0.0, 1.0);
    distancia(p, somar(a, escalar(ab, t)))
}

fn pares_nao_manifold(m: &MalhaMundo) -> usize {
    let mut contagem: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for t in &m.triangulos {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *contagem.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    contagem.values().filter(|n| **n > 2).count()
}

// --- testes -----------------------------------------------------------------------------------

#[test]
fn a_esfera_chega_perto_do_alvo_com_erro_pequeno_e_sem_inverter_faces() {
    let original = esfera(500.0, 48, 64, [100.0, -50.0, 20.0]);
    let n0 = original.triangulos.len();
    let r = simplificar(&original, n0 / 5, f64::INFINITY);
    let n = r.malha.triangulos.len();
    assert!(r.atingiu_o_alvo, "não chegou ao alvo: {n} de {}", n0 / 5);
    assert!(n <= n0 / 5 && n >= n0 / 5 - 2, "n = {n}");
    // O volume fica positivo (nenhuma face virou) e perto do original.
    let (v0, v1) = (volume_com_sinal(&original), volume_com_sinal(&r.malha));
    assert!(v0 > 0.0 && v1 > 0.0, "volumes {v0} {v1}");
    assert!((v1 / v0 - 1.0).abs() < 0.03, "volume {v0} -> {v1}");
    // Toda face aponta para fora (a esfera é convexa).
    for i in 0..n {
        let [a, b, c] = r.malha.vertices_do_triangulo(i);
        let centro = [
            (a[0] + b[0] + c[0]) / 3.0 - 100.0,
            (a[1] + b[1] + c[1]) / 3.0 + 50.0,
            (a[2] + b[2] + c[2]) / 3.0 - 20.0,
        ];
        let nn = r.malha.normal_do_triangulo(i);
        assert!(dot(nn, centro) > 0.0, "face {i} virada para dentro");
    }
    assert_eq!(pares_nao_manifold(&r.malha), 0);
    // O erro real (Hausdorff) fica dentro do declarado vezes o fator de segurança.
    let h = hausdorff(&original, &r.malha);
    assert!(
        h <= r.erro_mm * FATOR_DE_SEGURANCA_DO_ERRO,
        "Hausdorff {h} mm contra erro {} mm x {FATOR_DE_SEGURANCA_DO_ERRO}",
        r.erro_mm
    );
    assert!(h < 500.0 * 0.03, "a esfera perdeu mais de 3 % do raio: {h}");
}

#[test]
fn o_erro_declarado_cobre_o_hausdorff_em_varias_formas() {
    let formas = [
        ("esfera", esfera(300.0, 40, 56, [0.0; 3])),
        ("toro", toro(400.0, 100.0, 60, 30)),
        ("grade ondulada", grade(40, 1000.0, 120.0)),
    ];
    let mut pior = 0.0f64;
    for (nome, m) in &formas {
        for fracao in [0.5, 0.2, 0.08] {
            let alvo = (m.triangulos.len() as f64 * fracao) as usize;
            let r = simplificar(m, alvo, f64::INFINITY);
            let h = hausdorff(m, &r.malha);
            let razao = h / r.erro_mm.max(1e-9);
            pior = pior.max(razao);
            assert!(
                h <= r.erro_mm * FATOR_DE_SEGURANCA_DO_ERRO + 1e-6,
                "{nome} a {fracao}: Hausdorff {h} contra erro {} (razão {razao})",
                r.erro_mm
            );
        }
    }
    // O fator de segurança tem folga real sobre o pior caso medido (a razão fica documentada).
    assert!(pior < FATOR_DE_SEGURANCA_DO_ERRO, "pior razão {pior}");
}

#[test]
fn e_deterministica_byte_a_byte() {
    let m = toro(400.0, 100.0, 50, 24);
    let a = simplificar(&m, 300, f64::INFINITY);
    let b = simplificar(&m, 300, f64::INFINITY);
    assert_eq!(a.malha, b.malha);
    assert_eq!(a.erro_mm.to_bits(), b.erro_mm.to_bits());
    // E em etapas dá exatamente o mesmo resultado que de uma vez.
    let mut s = Simplificador::novo(&m);
    while s.avancar(300, f64::INFINITY, 7) == Parada::Orcamento {}
    assert_eq!(s.extrair(), a.malha);
}

#[test]
fn a_borda_aberta_nao_se_move_e_a_forma_dela_se_conserva() {
    let original = grade(40, 1000.0, 80.0);
    let r = simplificar(&original, 400, f64::INFINITY);
    assert!(r.malha.triangulos.len() < original.triangulos.len() / 2);
    let borda_antes = arestas_de_borda(&original);
    let borda_depois = arestas_de_borda(&r.malha);
    assert!(!borda_depois.is_empty());
    // Toda posição de vértice da borda de saída é uma posição da borda original (nenhum
    // vértice de borda se moveu) e as arestas de saída ficam sobre a borda original.
    for (a, b) in &borda_depois {
        for p in [a, b] {
            let d = borda_antes
                .iter()
                .map(|(x, y)| distancia_ao_segmento(*p, *x, *y))
                .fold(f64::MAX, f64::min);
            assert!(d < 1e-6, "vértice de borda fora da borda original: {d}");
        }
        let meio = escalar(somar(*a, *b), 0.5);
        let d = borda_antes
            .iter()
            .map(|(x, y)| distancia_ao_segmento(meio, *x, *y))
            .fold(f64::MAX, f64::min);
        assert!(
            d <= r.erro_mm * FATOR_DE_SEGURANCA_DO_ERRO,
            "meio da aresta de borda a {d} mm da borda original (erro {})",
            r.erro_mm
        );
    }
    // Os quatro cantos do quadrado ficam.
    for canto in [[0.0, 0.0], [1000.0, 0.0], [0.0, 1000.0], [1000.0, 1000.0]] {
        assert!(
            r.malha
                .posicoes
                .iter()
                .any(|p| (p[0] - canto[0]).abs() < 1e-6 && (p[1] - canto[1]).abs() < 1e-6),
            "canto {canto:?} perdido"
        );
    }
}

#[test]
fn a_costura_de_material_fica_no_lugar_e_cada_lado_guarda_o_seu_material() {
    // Grade 40 x 40 com a metade x < 500 numa aparência e o resto em outra: a costura é a linha
    // x = 500 (reta).
    let mut m = grade(40, 1000.0, 0.0);
    m.aparencias = (0..m.triangulos.len())
        .map(|i| {
            let [a, b, c] = m.vertices_do_triangulo(i);
            if (a[0] + b[0] + c[0]) / 3.0 < 500.0 {
                1
            } else {
                2
            }
        })
        .collect();
    let r = simplificar(&m, 300, f64::INFINITY);
    assert!(r.malha.triangulos.len() < 600);
    // Nenhum triângulo atravessa a costura e cada um mantém o material do lado em que está.
    let mut de_cada = [0usize; 3];
    for i in 0..r.malha.triangulos.len() {
        let [a, b, c] = r.malha.vertices_do_triangulo(i);
        let ap = r.malha.aparencia_do_triangulo(i);
        de_cada[ap as usize] += 1;
        let (min, max) = (a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]));
        if ap == 1 {
            assert!(
                max <= 500.0 + 1e-6,
                "triângulo do lado 1 passou da costura: {max}"
            );
        } else {
            assert!(
                min >= 500.0 - 1e-6,
                "triângulo do lado 2 passou da costura: {min}"
            );
        }
    }
    assert!(de_cada[1] > 0 && de_cada[2] > 0);
    // Todo vértice sobre a costura continua em x = 500 (a costura é reta e não se deforma).
    let sobre: Vec<_> = r
        .malha
        .posicoes
        .iter()
        .filter(|p| (p[0] - 500.0).abs() < 1e-6)
        .collect();
    assert!(sobre.len() >= 2);
}

#[test]
fn a_costura_de_cor_e_de_uv_tambem_e_preservada() {
    let mut m = grade(24, 600.0, 0.0);
    // Cor diferente na metade de cima.
    for i in 0..m.triangulos.len() {
        let [a, b, c] = m.vertices_do_triangulo(i);
        if (a[1] + b[1] + c[1]) / 3.0 >= 300.0 {
            m.cores[i] = [200, 0, 0, 255];
        }
    }
    let r = simplificar(&m, 120, f64::INFINITY);
    for i in 0..r.malha.triangulos.len() {
        let [a, b, c] = r.malha.vertices_do_triangulo(i);
        let (min, max) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        if r.malha.cores[i] == [200, 0, 0, 255] {
            assert!(min >= 300.0 - 1e-6);
        } else {
            assert!(max <= 300.0 + 1e-6);
        }
    }
    // UV: a descontinuidade de UV em y = 300 é costura mesmo com a mesma cor.
    let mut u = grade(24, 600.0, 0.0);
    u.uvs = (0..u.triangulos.len())
        .map(|i| {
            let [a, b, c] = u.vertices_do_triangulo(i);
            let desloc = if (a[1] + b[1] + c[1]) / 3.0 >= 300.0 {
                1000.0
            } else {
                0.0
            };
            [[a[0] as f32, a[1] as f32 + desloc]; 3].map(|x| x)
        })
        .collect();
    // O canto k do triângulo leva o UV do próprio vértice (contínuo dentro de cada metade).
    for i in 0..u.triangulos.len() {
        let v = u.vertices_do_triangulo(i);
        let desloc = if (v[0][1] + v[1][1] + v[2][1]) / 3.0 >= 300.0 {
            1000.0
        } else {
            0.0
        };
        u.uvs[i] = [0, 1, 2].map(|k| [v[k][0] as f32, v[k][1] as f32 + desloc]);
    }
    let r = simplificar(&u, 120, f64::INFINITY);
    assert_eq!(r.malha.uvs.len(), r.malha.triangulos.len());
    for i in 0..r.malha.triangulos.len() {
        let [a, b, c] = r.malha.vertices_do_triangulo(i);
        let (min, max) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        let de_cima = r.malha.uvs[i][0][1] >= 1000.0 - 1.0;
        if de_cima {
            assert!(
                min >= 300.0 - 1e-6,
                "triângulo de UV alto abaixo da costura"
            );
        } else {
            assert!(
                max <= 300.0 + 1e-6,
                "triângulo de UV baixo acima da costura"
            );
        }
    }
}

#[test]
fn malha_degenerada_ou_nao_manifold_nao_da_panico() {
    // Vazia.
    let r = simplificar(&MalhaMundo::default(), 0, f64::INFINITY);
    assert!(r.malha.triangulos.is_empty());
    // Triângulos com índice fora, repetido, coordenada NaN e infinita, e de área zero.
    let mut m = MalhaMundo {
        posicoes: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [f64::NAN, 0.0, 0.0],
            [f64::INFINITY, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [3.0, 0.0, 0.0], // colineares 1, 5, 6 com 0
        ],
        triangulos: vec![
            [0, 1, 2],
            [0, 1, 99],
            [0, 0, 1],
            [0, 1, 3],
            [0, 4, 2],
            [0, 5, 6],
            [1, 5, 6],
        ],
        cores: vec![[1; 4]; 7],
        ..Default::default()
    };
    let r = simplificar(&m, 0, f64::INFINITY);
    assert!(r.malha.triangulos.len() <= 3);
    // Aresta compartilhada por quatro triângulos (não manifold) e vértice "gravata-borboleta".
    m = MalhaMundo {
        posicoes: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [5.0, 5.0, 5.0],
            [6.0, 5.0, 5.0],
            [5.0, 6.0, 5.0],
            [4.0, 4.0, 5.0],
            [5.0, 4.0, 5.0],
        ],
        triangulos: vec![
            [0, 1, 2],
            [0, 1, 3],
            [0, 1, 4],
            [0, 1, 5],
            [6, 7, 8],
            [6, 9, 10],
        ],
        cores: vec![[1; 4]; 6],
        ..Default::default()
    };
    for alvo in [0, 1, 3, 100] {
        let r = simplificar(&m, alvo, f64::INFINITY);
        assert!(r.malha.triangulos.len() <= 6);
        for t in &r.malha.triangulos {
            assert!(t.iter().all(|v| (*v as usize) < r.malha.posicoes.len()));
        }
    }
    // Todos os pontos iguais.
    let m = MalhaMundo {
        posicoes: vec![[1.0; 3]; 5],
        triangulos: vec![[0, 1, 2], [2, 3, 4]],
        cores: vec![[1; 4]; 2],
        ..Default::default()
    };
    let _ = simplificar(&m, 0, f64::INFINITY);
    let _ = gerar_niveis(&m, &ConfigNiveis::default());
}

#[test]
fn o_erro_maximo_limita_o_resultado() {
    let m = esfera(400.0, 40, 56, [0.0; 3]);
    let livre = simplificar(&m, 100, f64::INFINITY);
    let limitado = simplificar(&m, 100, 2.0);
    // O limite vale para o erro quadrático dos colapsos; o erro medido pode passar um pouco.
    assert!(!limitado.atingiu_o_alvo);
    assert!(limitado.malha.triangulos.len() > livre.malha.triangulos.len());
    assert!(limitado.erro_mm < livre.erro_mm);
    assert!(hausdorff(&m, &limitado.malha) <= limitado.erro_mm * FATOR_DE_SEGURANCA_DO_ERRO);
}

#[test]
fn os_niveis_diminuem_e_o_erro_cresce() {
    let m = esfera(400.0, 80, 120, [0.0; 3]); // ~ 15 mil triângulos
    let config = ConfigNiveis {
        triangulos_minimos: 1000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let n = gerar_niveis(&m, &config);
    assert_eq!(
        n.niveis.len(),
        FRACOES_PADRAO.len(),
        "contagens: {:?}",
        contagens(&n)
    );
    let c = contagens(&n);
    for k in 1..c.len() {
        assert!(c[k] < c[k - 1]);
        assert!(n.niveis[k].erro_mm >= n.niveis[k - 1].erro_mm);
    }
    assert!(c[0] <= m.triangulos.len() / 2);
    // Abaixo do limite de triângulos, nenhum nível.
    let pequeno = gerar_niveis(&esfera(100.0, 10, 14, [0.0; 3]), &ConfigNiveis::default());
    assert!(pequeno.niveis.is_empty());
}

#[test]
fn o_nivel_vai_para_outra_posicao_so_por_translacao() {
    let m = esfera(400.0, 40, 56, [0.0; 3]);
    let config = ConfigNiveis {
        triangulos_minimos: 100,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let n = gerar_niveis(&m, &config);
    let minimo = [1000.0, 2000.0, 3000.0];
    let mesmo = n.malha_do_nivel(1, m.caixa().min).unwrap();
    let outro = n.malha_do_nivel(1, minimo).unwrap();
    let d = subtrair(minimo, m.caixa().min);
    for (a, b) in mesmo.posicoes.iter().zip(&outro.posicoes) {
        assert!(distancia(somar(*a, d), *b) < 1e-9);
    }
    assert!(n.malha_do_nivel(0, minimo).is_none());
    assert!(n.malha_do_nivel(99, minimo).is_none());
}

#[test]
fn a_chave_ignora_a_posicao_mas_nao_o_conteudo() {
    let a = esfera(300.0, 20, 28, [0.0; 3]);
    let b = esfera(300.0, 20, 28, [12345.678, -999.1, 42.0]);
    assert_eq!(chave_da_malha(&a), chave_da_malha(&b));
    let c = esfera(301.0, 20, 28, [0.0; 3]);
    assert_ne!(chave_da_malha(&a), chave_da_malha(&c));
    let mut d = a.clone();
    d.cores[0] = [9, 9, 9, 255];
    assert_ne!(chave_da_malha(&a), chave_da_malha(&d));
}

#[test]
fn escolha_do_nivel_pelo_tamanho_na_tela() {
    let m = esfera(400.0, 80, 120, [0.0; 3]);
    let config = ConfigNiveis {
        triangulos_minimos: 1000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let n = gerar_niveis(&m, &config);
    let caixa = m.caixa();
    let camera = |distancia: f64| CameraVista {
        olho: [0.0, -distancia, 0.0],
        alvo: [0.0; 3],
        cima: [0.0, 0.0, 1.0],
        projecao: modelo::Projecao::Perspectiva {
            campo_de_visao: 50.0,
        },
        perto: 10.0,
        longe: 1e7,
    };
    // Perto: malha completa. Longe: o mais grosso. No meio, cresce com a distância.
    let a_1 = escolher_nivel(&n, &caixa, &camera(450.0), 1080, 1.0);
    assert_eq!(a_1, 0);
    let longe = escolher_nivel(&n, &caixa, &camera(5.0e6), 1080, 1.0);
    assert_eq!(longe, n.niveis.len());
    let mut anterior = 0;
    for d in [500.0, 1500.0, 4000.0, 10_000.0, 40_000.0, 200_000.0, 2.0e6] {
        let k = escolher_nivel(&n, &caixa, &camera(d), 1080, 1.0);
        assert!(
            k >= anterior,
            "o nível voltou a ficar fino com a distância {d}"
        );
        anterior = k;
    }
    // O erro projetado do nível escolhido não passa da tolerância; o do próximo passa.
    for d in [800.0, 3000.0, 9000.0, 30_000.0] {
        let cam = camera(d);
        let k = escolher_nivel(&n, &caixa, &cam, 1080, 1.0);
        let dist = distancia_a_caixa(cam.olho, &caixa);
        let px = mm_por_pixel(&cam, dist, 1080);
        if k > 0 {
            assert!(n.niveis[k - 1].erro_mm * FATOR_DE_SEGURANCA_DO_ERRO / px <= 1.0);
        }
        if k < n.niveis.len() {
            assert!(n.niveis[k].erro_mm * FATOR_DE_SEGURANCA_DO_ERRO / px > 1.0);
        }
    }
    // Uma tolerância maior escolhe um nível mais grosso; uma imagem mais alta, mais fino.
    let cam = camera(6000.0);
    assert!(
        escolher_nivel(&n, &caixa, &cam, 1080, 4.0) >= escolher_nivel(&n, &caixa, &cam, 1080, 1.0)
    );
    assert!(
        escolher_nivel(&n, &caixa, &cam, 4320, 1.0) <= escolher_nivel(&n, &caixa, &cam, 1080, 1.0)
    );
    // Câmera dentro da caixa: completa.
    let dentro = CameraVista {
        olho: [0.0; 3],
        ..camera(1.0)
    };
    assert_eq!(escolher_nivel(&n, &caixa, &dentro, 1080, 1.0), 0);
    // Ortogonal: o tamanho do pixel não depende da distância.
    let orto = |altura: f64| CameraVista {
        projecao: modelo::Projecao::Ortogonal { altura },
        ..camera(1000.0)
    };
    assert_eq!(
        escolher_nivel(&n, &caixa, &orto(40.0), 1080, 1.0),
        0,
        "zoom enorme na ortogonal: malha completa"
    );
    assert_eq!(
        escolher_nivel(&n, &caixa, &orto(2.0e6), 1080, 1.0),
        n.niveis.len()
    );
}

#[test]
fn o_gerador_da_cena_so_pega_decoracao_pesada_sem_vidro_e_usa_o_cache() {
    use crate::cena::{Aparencia, ReferenciaObjeto};
    use modelo::{Id, Transformacao};
    let mut cena = CenaVista::vazia();
    let pesada = esfera(300.0, 40, 56, [0.0; 3]);
    let a = cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "sofá".into(),
        pesada.clone(),
    );
    // A mesma malha em outro lugar: mesma chave, um único conjunto de níveis.
    let deslocada = {
        let mut m = pesada.clone();
        for p in &mut m.posicoes {
            p[0] += 5000.0;
        }
        m
    };
    let b = cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "sofá 2".into(),
        deslocada,
    );
    // Chapa pesada (nunca), decoração leve e decoração de vidro.
    let c = cena.adicionar(
        ReferenciaObjeto::Chapa {
            chapa: Id::novo(),
            movel: Id::novo(),
        },
        "chapa".into(),
        pesada.clone(),
    );
    let d = cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "vaso".into(),
        esfera(50.0, 6, 8, [0.0; 3]),
    );
    let mut vidro = Aparencia::opaca("vidro", [200; 3], 0.1, 0.0);
    vidro.transparencia = 0.9;
    let ap = cena.adicionar_aparencia(vidro);
    let e = cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "garrafa".into(),
        pesada.clone().com_aparencia(ap),
    );
    let config = ConfigNiveis {
        triangulos_minimos: 1000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let cache = CacheDeNiveis::default();
    let n = NiveisDaCena::gerar(&cena, &cache, &config);
    let validos = n.validar(&cena);
    let tem = |id: u32| validos.por_objeto[(id - 1) as usize].is_some();
    assert!(tem(a) && tem(b), "as duas decorações pesadas ganham níveis");
    assert!(!tem(c), "chapa nunca");
    assert!(!tem(d), "decoração leve não");
    assert!(!tem(e), "vidro não");
    assert_eq!(
        cache.len(),
        1,
        "o mesmo recurso em dois lugares gera uma vez"
    );
    assert!(Arc::ptr_eq(
        n.por_objeto[0].as_ref().unwrap(),
        n.por_objeto[1].as_ref().unwrap()
    ));
    // Cena que mudou: o nível antigo não vale mais.
    let mut cena2 = cena.clone();
    cena2.objetos[0].malha.cores[0] = [7, 7, 7, 255];
    let v2 = n.validar(&cena2);
    assert!(v2.por_objeto[0].is_none());
    assert!(v2.por_objeto[1].is_some());
    let _ = Transformacao::identidade();
}

#[test]
fn gerar_em_etapas_da_o_mesmo_que_de_uma_vez() {
    use crate::cena::ReferenciaObjeto;
    use modelo::Id;
    let mut cena = CenaVista::vazia();
    for k in 0..3 {
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("o{k}"),
            esfera(300.0 + f64::from(k) * 40.0, 36, 52, [0.0; 3]),
        );
    }
    let config = ConfigNiveis {
        triangulos_minimos: 500,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let de_uma_vez = NiveisDaCena::gerar(&cena, &CacheDeNiveis::default(), &config);
    let cache = CacheDeNiveis::default();
    let mut g = GeradorDaCena::novo(&cena, config.clone());
    let mut chamadas = 0;
    while !g.avancar(&cena, &cache, 50) {
        chamadas += 1;
        assert!(chamadas < 100_000);
    }
    assert!(
        chamadas > 10,
        "o orçamento pequeno precisa dividir o trabalho"
    );
    let em_etapas = g.concluir();
    assert_eq!(em_etapas.chaves, de_uma_vez.chaves);
    for (x, y) in em_etapas.por_objeto.iter().zip(&de_uma_vez.por_objeto) {
        let (x, y) = (x.as_ref().unwrap(), y.as_ref().unwrap());
        assert_eq!(x.niveis.len(), y.niveis.len());
        for (p, q) in x.niveis.iter().zip(&y.niveis) {
            assert_eq!(p.malha, q.malha);
        }
    }
}

#[test]
#[ignore]
fn tabela_de_razoes() {
    let formas = [
        ("esfera", esfera(300.0, 40, 56, [0.0; 3])),
        ("toro", toro(400.0, 100.0, 60, 30)),
        ("grade ondulada", grade(40, 1000.0, 120.0)),
        ("grade onda forte", grade(60, 1000.0, 400.0)),
    ];
    for (nome, m) in &formas {
        for fracao in [0.5, 0.2, 0.08, 0.03] {
            let alvo = (m.triangulos.len() as f64 * fracao) as usize;
            let r = simplificar(m, alvo, f64::INFINITY);
            let h = hausdorff(m, &r.malha);
            println!(
                "{nome:18} {fracao:5} tri {:6} -> {:6} erro {:8.3} haus {:8.3} razao {:.2}",
                m.triangulos.len(),
                r.malha.triangulos.len(),
                r.erro_mm,
                h,
                h / r.erro_mm.max(1e-9)
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gerar_em_paralelo_da_exatamente_o_mesmo_que_gerar_em_sequencia() {
    use crate::cena::ReferenciaObjeto;
    use modelo::Id;
    let mut cena = CenaVista::vazia();
    for (k, (aneis, setores)) in [(40u32, 56u32), (30, 44), (50, 70), (40, 56)]
        .into_iter()
        .enumerate()
    {
        // A última é cópia da primeira, deslocada: mesma chave, um conjunto só.
        let mut m = esfera(300.0 + 20.0 * k as f64, aneis, setores, [0.0; 3]);
        if k == 3 {
            m = esfera(300.0, 40, 56, [0.0; 3]);
            for p in &mut m.posicoes {
                p[0] += 4000.0;
            }
        }
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("peça {k}"),
            m,
        );
    }
    let config = ConfigNiveis {
        triangulos_minimos: 1000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let sequencial = NiveisDaCena::gerar(&cena, &CacheDeNiveis::novo(), &config);
    for fios in [1, 3, 8] {
        let cache = CacheDeNiveis::novo();
        let paralelo = NiveisDaCena::gerar_em_paralelo(&cena, &cache, &config, fios);
        assert_eq!(paralelo.chaves, sequencial.chaves, "{fios} fios");
        assert_eq!(paralelo.objetos_com_niveis(), 4);
        // Três recursos diferentes no cache (a quarta peça é cópia da primeira).
        assert_eq!(cache.len(), 3, "{fios} fios");
        for (a, b) in paralelo.por_objeto.iter().zip(&sequencial.por_objeto) {
            let (a, b) = (a.as_ref().unwrap(), b.as_ref().unwrap());
            assert_eq!(a.niveis.len(), b.niveis.len());
            for (x, y) in a.niveis.iter().zip(&b.niveis) {
                assert_eq!(x.malha.triangulos, y.malha.triangulos);
                assert_eq!(x.malha.posicoes, y.malha.posicoes);
                assert_eq!(x.erro_mm.to_bits(), y.erro_mm.to_bits());
            }
        }
    }
}

/// A busca por cascas da grade tem podas (célula longe demais e fronteira do cubo); as duas são
/// exatas: o resultado é o de varrer todos os triângulos.
#[test]
fn a_distancia_da_grade_com_podas_e_a_mesma_da_busca_exaustiva() {
    use super::{GradeDeTriangulos, ponto_mais_perto_do_triangulo};
    let malhas = [
        toro(1500.0, 400.0, 48, 24),
        grade(30, 3000.0, 400.0),
        esfera(900.0, 20, 28, [100.0, -50.0, 30.0]),
    ];
    for m in &malhas {
        let grade = GradeDeTriangulos::nova(m).expect("grade");
        let caixa = m.caixa();
        let (lo, hi) = (caixa.min, caixa.max);
        // Pontos de um passo fixo dentro e fora da caixa (até 1,5 caixa de distância).
        let mut n = 0;
        for i in 0..14 {
            for j in 0..14 {
                for k in 0..9 {
                    let f = |t: usize, passos: usize, a: f64, b: f64| {
                        let e = b - a;
                        a - 0.5 * e + e * 2.0 * t as f64 / (passos - 1) as f64
                    };
                    let p = [
                        f(i, 14, lo[0], hi[0]) + 3.1 * j as f64,
                        f(j, 14, lo[1], hi[1]) - 1.7 * k as f64,
                        f(k, 9, lo[2], hi[2]) + 0.37 * i as f64,
                    ];
                    let mut exato = f64::INFINITY;
                    for t in 0..m.triangulos.len() {
                        let [a, b, c] = m.vertices_do_triangulo(t);
                        exato = exato.min(crate::matematica::distancia(
                            p,
                            ponto_mais_perto_do_triangulo(p, a, b, c),
                        ));
                    }
                    let com_poda = grade.distancia(p);
                    assert!(
                        (com_poda - exato).abs() <= 1e-9 * exato.max(1.0),
                        "ponto {p:?}: grade {com_poda}, exato {exato}"
                    );
                    n += 1;
                }
            }
        }
        assert_eq!(n, 14 * 14 * 9);
    }
}

// --- R1: sem o nível de 50 % e só com decoração pesada demais ---------------------------------

fn cena_de_decoracoes(n: usize, aneis: u32, setores: u32) -> CenaVista {
    use crate::cena::ReferenciaObjeto;
    use modelo::Id;
    let mut cena = CenaVista::vazia();
    for k in 0..n {
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("o{k}"),
            esfera(300.0 + k as f64 * 40.0, aneis, setores, [0.0; 3]),
        );
    }
    cena
}

#[test]
fn os_niveis_padrao_nao_tem_o_de_50_por_cento() {
    assert_eq!(FRACOES_PADRAO, [0.2, 0.08, 0.03]);
    let m = esfera(400.0, 80, 120, [0.0; 3]);
    let config = ConfigNiveis {
        triangulos_minimos: 1000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let n = gerar_niveis(&m, &config);
    // O primeiro nível já é o de ~20 %: nada entre ele e a malha completa.
    assert!(n.niveis[0].malha.triangulos.len() as f64 <= 0.25 * m.triangulos.len() as f64);
}

#[test]
fn so_gera_niveis_quando_a_decoracao_pesada_passa_do_limite_da_cena() {
    // 3 esferas de ~7 mil triângulos (21 mil no total): pesadas por objeto (mínimo de 1000), mas
    // a cena inteira fica longe das 500 mil.
    let cena = cena_de_decoracoes(3, 50, 70);
    let padrao = ConfigNiveis {
        triangulos_minimos: 1000,
        ..ConfigNiveis::default()
    };
    assert_eq!(padrao.triangulos_de_decoracao_para_gerar, 500_000);
    let total = triangulos_de_decoracao_pesada(&cena, &padrao);
    assert!(total > 15_000 && total < 500_000, "{total}");
    assert!(!cena_precisa_de_niveis(&cena, &padrao));
    // Em nenhum dos caminhos (sequencial, em etapas, paralelo) sai nível.
    let sem = NiveisDaCena::gerar(&cena, &CacheDeNiveis::default(), &padrao);
    assert_eq!(sem.objetos_com_niveis(), 0);
    let paralelo = NiveisDaCena::gerar_em_paralelo(&cena, &CacheDeNiveis::default(), &padrao, 2);
    assert_eq!(paralelo.objetos_com_niveis(), 0);
    // O limite é configurável: o mesmo conteúdo, com o limite no total exato, gera.
    let no_limite = ConfigNiveis {
        triangulos_de_decoracao_para_gerar: total,
        ..padrao.clone()
    };
    assert!(cena_precisa_de_niveis(&cena, &no_limite));
    let com = NiveisDaCena::gerar(&cena, &CacheDeNiveis::default(), &no_limite);
    assert_eq!(com.objetos_com_niveis(), 3);
    let um_a_mais = ConfigNiveis {
        triangulos_de_decoracao_para_gerar: total + 1,
        ..padrao
    };
    assert!(!cena_precisa_de_niveis(&cena, &um_a_mais));
}

// --- R3: cancelamento, cache com teto, metade dos núcleos, orçamento na medida ----------------

#[test]
fn a_geracao_cancelavel_para_entre_as_fatias_e_nao_entrega_nada() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let m = esfera(400.0, 160, 240, [0.0; 3]); // ~ 77 mil triângulos
    let config = ConfigNiveis {
        triangulos_minimos: 1000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    // Sem cancelar: termina e é igual ao de uma vez.
    let conferidas = AtomicUsize::new(0);
    let inteiro = gerar_niveis_cancelavel(&m, &config, &|| {
        conferidas.fetch_add(1, Ordering::SeqCst);
        false
    })
    .expect("sem cancelamento");
    assert!(
        conferidas.load(Ordering::SeqCst) > 5,
        "o cancelamento precisa ser conferido a cada fatia, não só no começo"
    );
    assert_eq!(contagens(&inteiro), contagens(&gerar_niveis(&m, &config)));
    // Cancelando na terceira conferência: abandona, sem terminar.
    let n = AtomicUsize::new(0);
    let r = gerar_niveis_cancelavel(&m, &config, &|| n.fetch_add(1, Ordering::SeqCst) >= 2);
    assert!(r.is_none());
    assert_eq!(n.load(Ordering::SeqCst), 3);
}

#[test]
fn a_geracao_da_cena_em_paralelo_cancelada_devolve_none_e_a_nao_cancelada_o_mesmo_de_sempre() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let cena = cena_de_decoracoes(3, 90, 130);
    let config = ConfigNiveis {
        triangulos_minimos: 500,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    // Já cancelada antes de começar: nada é gerado nem guardado.
    let cache = CacheDeNiveis::default();
    let r = NiveisDaCena::gerar_em_paralelo_cancelavel(&cena, &cache, &config, 2, &|| true);
    assert!(r.is_none());
    assert!(cache.is_empty());
    // Cancelada no meio do primeiro objeto (a quinta conferência): para antes de acabar os três.
    let n = AtomicUsize::new(0);
    let r = NiveisDaCena::gerar_em_paralelo_cancelavel(&cena, &cache, &config, 1, &|| {
        n.fetch_add(1, Ordering::SeqCst) >= 4
    });
    assert!(r.is_none());
    assert!(
        cache.len() < 3,
        "cancelou, mas gerou os três: {}",
        cache.len()
    );
    // Sem cancelar: igual ao sequencial.
    let paralelo = NiveisDaCena::gerar_em_paralelo_cancelavel(&cena, &cache, &config, 2, &|| false)
        .expect("sem cancelamento");
    let sequencial = NiveisDaCena::gerar(&cena, &CacheDeNiveis::default(), &config);
    assert_eq!(paralelo.chaves, sequencial.chaves);
    assert_eq!(paralelo.objetos_com_niveis(), 3);
}

// --- N1: cena nova só para entre objetos (ou se o objeto em curso saiu da cena) ---------------

#[test]
fn cena_nova_nao_joga_fora_o_objeto_em_curso_e_para_entre_objetos() {
    let cena = cena_de_decoracoes(3, 90, 130);
    let config = ConfigNiveis {
        triangulos_minimos: 500,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    // A cena mudou desde o começo e o objeto continua nela: o primeiro termina e vai para o
    // cache; a geração para antes do segundo.
    let cache = CacheDeNiveis::default();
    let r = NiveisDaCena::gerar_em_paralelo_com(
        &cena,
        &cache,
        &config,
        1,
        &Cancelamento {
            imediato: &|| false,
            cena_velha: &|| true,
            objeto_dispensado: &|_| false,
        },
    );
    // O primeiro conferido passa pela porta da frente (cena velha antes de começar): nada feito.
    assert!(r.is_none());
    assert_eq!(cache.len(), 0, "a cena velha já valia antes do 1º objeto");
    // A cena muda no meio do 1º objeto (depois de 3 conferências do cancelamento imediato).
    let n = AtomicUsize::new(0);
    let cache = CacheDeNiveis::default();
    let r = NiveisDaCena::gerar_em_paralelo_com(
        &cena,
        &cache,
        &config,
        1,
        &Cancelamento {
            imediato: &|| false,
            cena_velha: &|| n.fetch_add(1, Ordering::SeqCst) >= 1,
            objeto_dispensado: &|_| false,
        },
    );
    assert!(r.is_none(), "para antes do 2º objeto");
    assert_eq!(
        cache.len(),
        1,
        "o objeto em curso terminou e ficou no cache"
    );
}

#[test]
fn cena_nova_sem_o_objeto_em_curso_abandona_o_objeto_na_proxima_fatia() {
    let cena = cena_de_decoracoes(3, 90, 130);
    let config = ConfigNiveis {
        triangulos_minimos: 500,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let cache = CacheDeNiveis::default();
    let conferidas = AtomicUsize::new(0);
    let r = NiveisDaCena::gerar_em_paralelo_com(
        &cena,
        &cache,
        &config,
        1,
        &Cancelamento {
            imediato: &|| false,
            cena_velha: &|| true,
            objeto_dispensado: &|_| {
                conferidas.fetch_add(1, Ordering::SeqCst);
                true
            },
        },
    );
    // `cena_velha` já é verdadeiro na entrada do 1º objeto: nem começa. Para o objeto ser
    // abandonado no meio, a cena só muda depois que ele começou.
    assert!(r.is_none());
    assert_eq!(conferidas.load(Ordering::SeqCst), 0);
    let mudou = AtomicBool::new(false);
    let r = NiveisDaCena::gerar_em_paralelo_com(
        &cena,
        &cache,
        &config,
        1,
        &Cancelamento {
            imediato: &|| false,
            cena_velha: &|| mudou.load(Ordering::SeqCst),
            objeto_dispensado: &|_| {
                // A cena muda quando o objeto já está em curso; ele não existe mais na nova.
                mudou.store(true, Ordering::SeqCst);
                conferidas.fetch_add(1, Ordering::SeqCst);
                true
            },
        },
    );
    assert!(r.is_none());
    assert_eq!(conferidas.load(Ordering::SeqCst), 1);
    assert!(cache.is_empty(), "o objeto que saiu da cena não é guardado");
}

#[test]
fn o_cancelamento_imediato_continua_valendo_no_meio_do_objeto() {
    let cena = cena_de_decoracoes(2, 90, 130);
    let config = ConfigNiveis {
        triangulos_minimos: 500,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let cache = CacheDeNiveis::default();
    let n = AtomicUsize::new(0);
    let r = NiveisDaCena::gerar_em_paralelo_com(
        &cena,
        &cache,
        &config,
        1,
        &Cancelamento {
            imediato: &|| n.fetch_add(1, Ordering::SeqCst) >= 3,
            cena_velha: &|| false,
            objeto_dispensado: &|_| false,
        },
    );
    assert!(r.is_none());
    assert!(cache.is_empty());
}

fn niveis_de_teste(triangulos: usize) -> Arc<NiveisDaMalha> {
    let mut m = esfera(100.0, 6, 8, [0.0; 3]);
    // Engorda a malha com cópias de triângulos só para o cache ter tamanho.
    let t = m.triangulos.clone();
    let c = m.cores.clone();
    while m.triangulos.len() < triangulos {
        m.triangulos.extend_from_slice(&t);
        m.cores.extend_from_slice(&c);
    }
    Arc::new(NiveisDaMalha {
        niveis: vec![NivelDaMalha {
            malha: m,
            erro_mm: 1.0,
        }],
        triangulos_originais: triangulos * 4,
        referencia: [0.0; 3],
        colapsos: 0,
    })
}

#[test]
fn o_cache_com_teto_tira_primeiro_o_que_a_cena_nao_usa_do_mais_antigo_ao_mais_novo() {
    let cache = CacheDeNiveis::default();
    let tamanho = niveis_de_teste(2000).bytes_estimados();
    assert!(tamanho > 0);
    for chave in 1..=4 {
        cache.guardar(chave, niveis_de_teste(2000));
    }
    assert_eq!(cache.len(), 4);
    assert_eq!(cache.bytes_estimados(), 4 * tamanho);
    // A chave 1 é a mais antiga, mas foi usada agora há pouco.
    assert!(cache.obter(1).is_some());
    // Cena atual usa a 3. Teto de 2 entradas: saem a 2 e a 4 (as mais antigas fora de uso), e
    // ficam a 1 (recente) e a 3 (em uso).
    cache.aparar(&[3], 2 * tamanho);
    assert_eq!(cache.len(), 2);
    assert!(cache.obter(1).is_some() && cache.obter(3).is_some());
    assert!(cache.obter(2).is_none() && cache.obter(4).is_none());
    // O que está em uso nunca sai, mesmo passando do teto.
    cache.aparar(&[1, 3], 0);
    assert_eq!(cache.len(), 2);
    cache.limpar();
    assert!(cache.is_empty());
}

#[test]
fn a_geracao_da_cena_apara_o_cache_ao_terminar() {
    let cena = cena_de_decoracoes(2, 36, 52);
    let config = ConfigNiveis {
        triangulos_minimos: 500,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let cache = CacheDeNiveis::default();
    // Lixo de outro projeto, acima do teto: sai quando a geração desta cena termina.
    let lixo = niveis_de_teste(100_000);
    for chave in 1000..1100 {
        cache.guardar(chave, Arc::clone(&lixo));
    }
    assert!(cache.bytes_estimados() > TETO_DO_CACHE_BYTES);
    let n = NiveisDaCena::gerar(&cena, &cache, &config);
    assert!(cache.bytes_estimados() <= TETO_DO_CACHE_BYTES + 8 * n_bytes(&n));
    for chave in n.chaves.iter().flatten() {
        assert!(
            cache.obter(*chave).is_some(),
            "os níveis da cena atual ficam"
        );
    }
}

fn n_bytes(n: &NiveisDaCena) -> usize {
    n.por_objeto
        .iter()
        .flatten()
        .map(|x| x.bytes_estimados())
        .sum()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn as_threads_de_geracao_sao_metade_dos_nucleos_no_minimo_uma() {
    let nucleos = std::thread::available_parallelism().map_or(1, |n| n.get());
    assert_eq!(fios_padrao(), (nucleos / 2).max(1));
    assert!(fios_padrao() >= 1);
}

#[test]
fn a_medida_do_desvio_tambem_gasta_o_orcamento_da_fatia() {
    let m = esfera(400.0, 60, 90, [0.0; 3]); // ~ 10 mil triângulos
    let config = ConfigNiveis {
        triangulos_minimos: 500,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let de_uma_vez = gerar_niveis(&m, &config);
    let mut g = GeradorDeNiveis::novo(&m, &config);
    let (mut medindo_e_devolveu, mut chamadas) = (0, 0);
    while !g.avancar(40) {
        chamadas += 1;
        if g.medindo.is_some() {
            medindo_e_devolveu += 1;
        }
        assert!(chamadas < 1_000_000);
    }
    // Com 40 colapsos (320 consultas) por fatia, a medida de cada nível (milhares de consultas) é
    // dividida em muitas fatias: antes ela era uma chamada só.
    assert!(
        medindo_e_devolveu >= 3 * de_uma_vez.niveis.len(),
        "a medida não foi dividida: {medindo_e_devolveu} fatias em medição"
    );
    let em_fatias = g.concluir();
    assert_eq!(contagens(&em_fatias), contagens(&de_uma_vez));
    for (a, b) in em_fatias.niveis.iter().zip(&de_uma_vez.niveis) {
        assert_eq!(a.erro_mm.to_bits(), b.erro_mm.to_bits());
        assert_eq!(a.malha, b.malha);
    }
    // Orçamento zero não trava nem avança: devolve "não terminou".
    let mut g = GeradorDeNiveis::novo(&m, &config);
    assert!(!g.avancar(0));
}

/// Calibra [`AMOSTRAS_POR_COLAPSO`] e mede as partes que uma fatia não divide (para a
/// especificação): `cargo test --release -p vista3d --lib custo_das_partes -- --ignored --nocapture`.
#[test]
#[ignore = "só imprime tempos"]
fn custo_das_partes() {
    use std::time::Instant;
    let m = esfera(400.0, 200, 400, [0.0; 3]);
    println!("malha de {} triângulos", m.triangulos.len());
    let t = Instant::now();
    let mut s = Simplificador::novo(&m);
    println!(
        "Simplificador::novo: {:.0} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    let alvo = (m.triangulos.len() as f64 * 0.2) as usize;
    let t = Instant::now();
    s.avancar(alvo, f64::INFINITY, usize::MAX);
    let seg = t.elapsed().as_secs_f64();
    let por_colapso = seg / s.colapsos() as f64;
    println!(
        "{} colapsos em {:.0} ms = {:.1} us por colapso",
        s.colapsos(),
        seg * 1e3,
        por_colapso * 1e6
    );
    let t = Instant::now();
    let nivel = s.extrair();
    println!("extrair: {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    let original = Arc::new(m);
    let t = Instant::now();
    let mut medidor = MedidorDeDesvio::novo(&original, None, Arc::new(nivel), AMOSTRAS_DA_MEDIDA);
    println!(
        "MedidorDeDesvio::novo (2 grades e {} amostras): {:.0} ms",
        medidor.total(),
        t.elapsed().as_secs_f64() * 1e3
    );
    let t = Instant::now();
    let feitas = medidor.avancar(usize::MAX);
    let seg = t.elapsed().as_secs_f64();
    let por_consulta = seg / feitas as f64;
    println!(
        "{feitas} consultas em {:.0} ms = {:.2} us por consulta; um colapso = {:.1} consultas",
        seg * 1e3,
        por_consulta * 1e6,
        por_colapso / por_consulta
    );
}

/// Acha a maior fatia de 2000 colapsos numa esfera ondulada de 160 mil triângulos (como as
/// decorações do apartamento de teste): `cargo test --release -p vista3d --lib maior_fatia -- --ignored --nocapture`.
#[test]
#[ignore = "só imprime tempos"]
fn maior_fatia() {
    use std::time::Instant;
    let mut m = esfera(400.0, 200, 400, [0.0; 3]);
    for p in &mut m.posicoes {
        let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        let (t, f) = ((p[2] / r).acos(), p[1].atan2(p[0]));
        let k = 1.0 + 0.04 * (5.0 * t).sin() * (4.0 * f).cos() + 0.02 * (13.0 * t + 2.0 * f).sin();
        for c in p.iter_mut() {
            *c *= k;
        }
    }
    let config = ConfigNiveis {
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let t0 = Instant::now();
    let mut g = GeradorDeNiveis::novo(&m, &config);
    println!("novo: {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    let mut fatias: Vec<(f64, usize, bool, usize)> = Vec::new();
    let mut i = 0;
    loop {
        let medindo_antes = g.medindo.is_some();
        let t = Instant::now();
        let fim = g.avancar(2000);
        fatias.push((
            t.elapsed().as_secs_f64() * 1e3,
            i,
            medindo_antes,
            g.niveis.len(),
        ));
        i += 1;
        if fim {
            break;
        }
    }
    println!(
        "{} fatias, total {:.1} s",
        fatias.len(),
        t0.elapsed().as_secs_f64()
    );
    fatias.sort_by(|a, b| b.0.total_cmp(&a.0));
    for f in fatias.iter().take(6) {
        println!(
            "fatia {} : {:.0} ms (medindo antes: {}, níveis prontos: {})",
            f.1, f.0, f.2, f.3
        );
    }
}

/// Um leque (disco plano de `n` triângulos em volta de um vértice central): colapsar o centro
/// deixa um vértice de grau `n`, e reavaliar as arestas dele custa ~`n²`.
fn leque(n: u32) -> MalhaMundo {
    let mut m = MalhaMundo::default();
    m.posicoes.push([0.0; 3]);
    for k in 0..n {
        let a = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(n);
        m.posicoes.push([300.0 * a.cos(), 300.0 * a.sin(), 0.0]);
    }
    for k in 0..n {
        m.triangulos.push([0, 1 + k, 1 + (k + 1) % n]);
    }
    m.cores = vec![[200, 200, 200, 255]; n as usize];
    m
}

#[test]
fn o_orcamento_tambem_conta_o_trabalho_de_um_colapso_perto_de_vertice_de_grau_alto() {
    let m = leque(120);
    let mut s = Simplificador::novo(&m);
    // Orçamento de 10 colapsos (4 mil de trabalho): o primeiro colapso (o do centro, de grau
    // 120) já gasta dezenas de milhares, então a chamada para depois dele.
    let p = s.avancar(20, f64::INFINITY, 10);
    assert_eq!(p, Parada::Orcamento);
    assert!(
        s.colapsos() < 5,
        "fez {} colapsos: o trabalho não contou",
        s.colapsos()
    );
    assert!(s.trabalho() > 4_000);
    // Chamadas seguintes seguem de onde pararam e dão o mesmo resultado que uma só.
    let mut chamadas = 0;
    while s.avancar(20, f64::INFINITY, 10) == Parada::Orcamento {
        chamadas += 1;
        assert!(chamadas < 100_000);
    }
    let de_uma_vez = simplificar(&m, 20, f64::INFINITY);
    assert_eq!(s.extrair(), de_uma_vez.malha);
}

/// Grade plana texturizada: `u = x / 1000` e `v = y / 1000` (uma imagem por metro), com a UV
/// de cada canto dada pela própria posição. Sonda do defeito B1 (revisão do PR B).
fn grade_plana_com_uv(n: u32) -> MalhaMundo {
    let mut m = grade(n, 1000.0, 0.0);
    m.uvs = (0..m.triangulos.len())
        .map(|i| {
            let v = m.vertices_do_triangulo(i);
            [0, 1, 2].map(|k| [(v[k][0] / 1000.0) as f32, (v[k][1] / 1000.0) as f32])
        })
        .collect();
    m
}

#[test]
fn grade_plana_texturizada_simplificada_mantem_a_uv_colada_na_posicao() {
    let m = grade_plana_com_uv(40);
    assert_eq!(m.triangulos.len(), 3_200);
    // Só o simplificador (sem a medida do desvio, que é cara em debug): a sonda é de UV.
    let mut s = Simplificador::novo(&m);
    s.avancar(420, f64::INFINITY, usize::MAX);
    let saida = s.extrair();
    assert!(
        saida.triangulos.len() < m.triangulos.len() / 2,
        "a grade não simplificou: {} triângulos",
        saida.triangulos.len()
    );
    assert_eq!(saida.uvs.len(), saida.triangulos.len());
    let mut pior = 0.0f64;
    for i in 0..saida.triangulos.len() {
        let v = saida.vertices_do_triangulo(i);
        for k in 0..3 {
            let uv = saida.uvs[i][k];
            let du = (f64::from(uv[0]) - v[k][0] / 1000.0).abs();
            let dv = (f64::from(uv[1]) - v[k][1] / 1000.0).abs();
            pior = pior.max(du).max(dv);
        }
    }
    assert!(
        pior < 1e-4,
        "desvio de UV de {pior} imagem (esperado < 1e-4)"
    );
}
