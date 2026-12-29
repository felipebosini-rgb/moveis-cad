//! Partes convexas de uma região (`partes_da_regiao`), área comum (`tem_area_comum`) e contorno
//! simples (`contorno_simples`). Tudo em micrômetros inteiros: 1 mm = 1000.
//!
//! As áreas são conferidas em dobro (fórmula de Gauss em `i128`), para dar exato sem decimal.

use modelo::{contorno_simples, linhas_da_regiao, partes_da_regiao, tem_area_comum};
use std::f64::consts::PI;

type Pt = [i64; 2];

/// Dobro da área, positivo se anti-horário.
fn dobro(p: &[Pt]) -> i128 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            i128::from(a[0]) * i128::from(b[1]) - i128::from(b[0]) * i128::from(a[1])
        })
        .sum()
}

fn cruz(a: Pt, b: Pt, c: Pt) -> i128 {
    (i128::from(b[0]) - i128::from(a[0])) * (i128::from(c[1]) - i128::from(a[1]))
        - (i128::from(b[1]) - i128::from(a[1])) * (i128::from(c[0]) - i128::from(a[0]))
}

/// Parte convexa, anti-horária, com área e sem curva para a direita.
fn convexa_anti_horaria(p: &[Pt]) -> bool {
    let n = p.len();
    n >= 3 && dobro(p) > 0 && (0..n).all(|i| cruz(p[(i + n - 1) % n], p[i], p[(i + 1) % n]) >= 0)
}

fn quadrado(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<Pt> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Pontos de um arco de círculo, de `graus_ini` a `graus_fim` (passos iguais), arredondados.
fn arco(cx: f64, cy: f64, r: f64, graus_ini: f64, graus_fim: f64, passos: usize) -> Vec<Pt> {
    (0..=passos)
        .map(|k| {
            let g = graus_ini + (graus_fim - graus_ini) * k as f64 / passos as f64;
            let rad = g.to_radians();
            [
                (cx + r * rad.cos()).round() as i64,
                (cy + r * rad.sin()).round() as i64,
            ]
        })
        .collect()
}

/// Espelha um contorno em x (`mx`) e/ou em y (`my`) dentro de uma chapa de `lado`.
fn espelha(p: &[Pt], mx: bool, my: bool, lado: i64) -> Vec<Pt> {
    p.iter()
        .map(|q| {
            [
                if mx { lado - q[0] } else { q[0] },
                if my { lado - q[1] } else { q[1] },
            ]
        })
        .collect()
}

/// Canto de um disco de 800 mm: o canto (0, 0) com o arco de 54 lados de (400, 0) a (0, 400).
fn canto_do_disco() -> Vec<Pt> {
    let mut c = vec![[0, 0]];
    c.extend(arco(400_000.0, 400_000.0, 400_000.0, 270.0, 180.0, 54));
    c
}

/// Os quatro cantos de um disco de 800 mm, em ordem: (0,0), (800,0), (800,800), (0,800).
fn quatro_cantos() -> Vec<Vec<Pt>> {
    let c = canto_do_disco();
    vec![
        c.clone(),
        espelha(&c, true, false, 800_000),
        espelha(&c, true, true, 800_000),
        espelha(&c, false, true, 800_000),
    ]
}

/// Confere as partes: todas convexas e anti-horárias, e a soma do dobro das áreas igual ao
/// esperado.
fn confere(partes: &[Vec<Pt>], dobro_esperado: i128) {
    for p in partes {
        assert!(
            convexa_anti_horaria(p),
            "parte não convexa ou horária: {p:?}"
        );
    }
    let soma: i128 = partes.iter().map(|p| dobro(p)).sum();
    assert_eq!(soma, dobro_esperado, "área das partes");
}

#[test]
fn quadrado_sem_recorte_e_uma_parte_igual_ao_quadrado() {
    let chapa = vec![quadrado(0, 0, 1000, 1000)];
    let partes = partes_da_regiao(&chapa, |d| d[0]);
    assert_eq!(
        partes,
        vec![vec![[0, 0], [1000, 0], [1000, 1000], [0, 1000]]]
    );
}

#[test]
fn contorno_horario_e_anti_horario_dao_o_mesmo() {
    let anti = vec![quadrado(0, 0, 1000, 1000)];
    let mut horario = quadrado(0, 0, 1000, 1000);
    horario.reverse();
    let horario = vec![horario];
    let dentro = |d: &[bool]| d[0];
    assert_eq!(
        partes_da_regiao(&anti, dentro),
        partes_da_regiao(&horario, dentro)
    );
}

#[test]
fn l_por_um_contorno_concavo_vira_duas_partes_exatas() {
    // L de 600 × 600 mm com o recorte de 400 × 400 mm no canto de cima à direita.
    let l = vec![vec![
        [0, 0],
        [600_000, 0],
        [600_000, 200_000],
        [200_000, 200_000],
        [200_000, 600_000],
        [0, 600_000],
    ]];
    let partes = partes_da_regiao(&l, |d| d[0]);
    assert_eq!(
        partes,
        vec![
            vec![[0, 0], [600_000, 0], [600_000, 200_000], [0, 200_000]],
            vec![
                [0, 200_000],
                [200_000, 200_000],
                [200_000, 600_000],
                [0, 600_000]
            ],
        ]
    );
}

#[test]
fn curva_concava_com_base_igual_abre_parte_nova() {
    // A aresta da esquerda muda de inclinação em (500, 1000) e a base de cima coincide com a de
    // baixo. A curva é para dentro, então a parte não pode fechar: sai em duas partes convexas.
    let contorno = vec![vec![
        [0, 0],
        [2_000, 0],
        [2_000, 2_000],
        [300, 2_000],
        [500, 1_000],
    ]];
    let partes = partes_da_regiao(&contorno, |d| d[0]);
    assert_eq!(
        partes,
        vec![
            vec![[0, 0], [2_000, 0], [2_000, 1_000], [500, 1_000]],
            vec![[500, 1_000], [2_000, 1_000], [2_000, 2_000], [300, 2_000]],
        ]
    );
}

#[test]
fn disco_de_216_lados_e_uma_parte_com_area_de_gauss() {
    // Chapa de 800 × 800 menos os quatro cantos: sobra o disco de 800 mm, de 216 lados.
    let mut contornos = vec![quadrado(0, 0, 800_000, 800_000)];
    contornos.extend(quatro_cantos());
    let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1..].iter().any(|&x| x));
    assert_eq!(partes.len(), 1, "o disco sai como uma parte só");
    assert_eq!(partes[0].len(), 216, "e com os 216 vértices");
    let quadrado_dobro = dobro(&contornos[0]);
    let cantos: i128 = contornos[1..].iter().map(|c| dobro(c).abs()).sum();
    confere(&partes, quadrado_dobro - cantos);
}

#[test]
fn disco_com_furo_de_72_lados_tem_area_certa_e_partes_convexas() {
    let mut contornos = vec![quadrado(0, 0, 800_000, 800_000)];
    contornos.extend(quatro_cantos());
    // Furo de 200 mm de raio no centro, com 72 lados.
    let furo = arco(400_000.0, 400_000.0, 200_000.0, 0.0, 360.0, 72);
    let esperado = dobro(&contornos[0])
        - contornos[1..].iter().map(|c| dobro(c).abs()).sum::<i128>()
        - dobro(&furo).abs();
    contornos.push(furo);
    let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1..].iter().any(|&x| x));
    // Tolerância de 0,5 mm² (1 000 000 em dobro). Motivo: os pontos de junção dos cortes nas
    // arestas curvas são arredondados ao µm (erro de até 0,5 µm na borda, vezes a altura da
    // faixa, somado ao longo do perímetro). O erro medido é 0,0797 mm².
    let soma: i128 = partes.iter().map(|p| dobro(p)).sum();
    assert!(
        (soma - esperado).abs() <= 1_000_000,
        "diferença em dobro: {}",
        soma - esperado
    );
    for p in &partes {
        assert!(
            convexa_anti_horaria(p),
            "parte não convexa ou horária: {p:?}"
        );
    }
}

#[test]
fn losango_no_meio_da_chapa_e_chapa_menos_losango() {
    let chapa = quadrado(0, 0, 800_000, 800_000);
    let losango = vec![
        [400_000, 300_000],
        [500_000, 400_000],
        [400_000, 500_000],
        [300_000, 400_000],
    ];
    let contornos = vec![chapa.clone(), losango.clone()];
    let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1]);
    confere(&partes, dobro(&chapa) - dobro(&losango).abs());
}

#[test]
fn recorte_que_passa_da_chapa_tira_so_o_pedaco_de_dentro() {
    let chapa = quadrado(0, 0, 800_000, 800_000);
    let recorte = quadrado(700_000, 100_000, 900_000, 300_000);
    let contornos = vec![chapa.clone(), recorte];
    let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1]);
    // Tira 100 × 200 mm, que é 2 × 10^10 µm²; em dobro, 4 × 10^10.
    confere(&partes, dobro(&chapa) - 2 * (100_000 * 200_000));
}

#[test]
fn dois_recortes_que_se_sobrepoem_contam_a_area_comum_uma_vez() {
    let chapa = quadrado(0, 0, 800_000, 800_000);
    let a = quadrado(100_000, 100_000, 300_000, 300_000);
    let b = quadrado(200_000, 200_000, 400_000, 400_000);
    let contornos = vec![chapa.clone(), a, b];
    let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1] && !d[2]);
    // Área tirada: 40 000 + 40 000 − 10 000 = 70 000 mm².
    confere(&partes, dobro(&chapa) - 2 * 70_000_000_000);
}

#[test]
fn dois_recortes_que_se_encostam_por_aresta_nao_se_somam_em_dobro() {
    let chapa = quadrado(0, 0, 800_000, 800_000);
    let a = quadrado(100_000, 100_000, 300_000, 300_000);
    let b = quadrado(300_000, 100_000, 500_000, 300_000);
    let contornos = vec![chapa.clone(), a, b];
    let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1] && !d[2]);
    // Área tirada: 80 000 mm².
    confere(&partes, dobro(&chapa) - 2 * 80_000_000_000);
}

#[test]
fn recorte_que_divide_a_chapa_em_duas_faz_duas_partes_exatas() {
    let chapa = quadrado(0, 0, 800_000, 800_000);
    let faixa = quadrado(0, 390_000, 800_000, 410_000);
    let contornos = vec![chapa, faixa];
    let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1]);
    assert_eq!(
        partes,
        vec![
            vec![[0, 0], [800_000, 0], [800_000, 390_000], [0, 390_000]],
            vec![
                [0, 410_000],
                [800_000, 410_000],
                [800_000, 800_000],
                [0, 800_000]
            ],
        ]
    );
}

#[test]
fn circulo_girado_7_graus_tem_partes_convexas_e_area_ate_0_01_mm2() {
    // Disco de 400 mm de raio, de 216 lados, girado 7 graus, dentro de uma chapa de 800 mm.
    let passos = 216;
    let disco: Vec<Pt> = (0..passos)
        .map(|k| {
            let g = 7.0 + 360.0 * k as f64 / passos as f64;
            let rad = g.to_radians();
            [
                (400_000.0 + 400_000.0 * rad.cos()).round() as i64,
                (400_000.0 + 400_000.0 * rad.sin()).round() as i64,
            ]
        })
        .collect();
    let contornos = vec![quadrado(0, 0, 800_000, 800_000), disco.clone()];
    let partes = partes_da_regiao(&contornos, |d| d[0] && d[1]);
    for p in &partes {
        assert!(convexa_anti_horaria(p), "parte não convexa: {p:?}");
    }
    let soma: i128 = partes.iter().map(|p| dobro(p)).sum();
    // 0,01 mm² = 10 000 µm²; em dobro, 20 000.
    assert!(
        (soma - dobro(&disco)).abs() <= 20_000,
        "diferença {}",
        soma - dobro(&disco)
    );
}

#[test]
fn ponto_do_meio_so_entra_onde_a_aresta_muda() {
    // Triângulo com hipotenusa de (10 000, 0) a (0, 7 000). Um quadrado longe, com vértices na
    // altura 1 234, corta a hipotenusa numa faixa. Ali a aresta é a mesma: o ponto arredondado
    // (8 237, 1 234) não sai de propósito, e a parte fica com 3 pontos.
    let triangulo = vec![[0, 0], [10_000, 0], [0, 7_000]];
    let longe = quadrado(20_000, 1_234, 21_000, 2_000);
    let contornos = vec![triangulo, longe];
    let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1]);
    assert_eq!(partes, vec![vec![[0, 0], [10_000, 0], [0, 7_000]]]);
}

/// Gerador congruencial simples, com semente fixa, para o teste de propriedade.
struct Lcg(u64);

impl Lcg {
    fn prox(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn entre(&mut self, a: i64, b: i64) -> i64 {
        a + (self.prox() % ((b - a + 1) as u64)) as i64
    }
    fn fracao(&mut self) -> f64 {
        self.prox() as f64 / (1u64 << 31) as f64
    }
}

/// Polígono estrelado: vértices em ângulos crescentes ao redor de um centro, com raios sorteados.
fn estrela(g: &mut Lcg) -> Vec<Pt> {
    let k = g.entre(5, 9) as usize;
    let cx = g.entre(100_000, 700_000) as f64;
    let cy = g.entre(100_000, 700_000) as f64;
    let passo = 2.0 * PI / k as f64;
    (0..k)
        .map(|i| {
            let ang = passo * i as f64 + g.fracao() * passo * 0.4;
            let r = g.entre(50_000, 250_000) as f64;
            [
                (cx + r * ang.cos()).round() as i64,
                (cy + r * ang.sin()).round() as i64,
            ]
        })
        .collect()
}

/// Se o ponto `q` está dentro do polígono (regra do ray casting, em ponto flutuante).
fn dentro_do_poligono(p: &[Pt], q: Pt) -> bool {
    let n = p.len();
    let (qx, qy) = (q[0] as f64, q[1] as f64);
    let mut dentro = false;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let (ax, ay, bx, by) = (a[0] as f64, a[1] as f64, b[0] as f64, b[1] as f64);
        if (ay > qy) != (by > qy) && qx < ax + (qy - ay) * (bx - ax) / (by - ay) {
            dentro = !dentro;
        }
    }
    dentro
}

/// Distância, em µm, de `q` ao trecho de `a` a `b`.
fn distancia_ao_trecho(q: Pt, a: Pt, b: Pt) -> f64 {
    let (px, py) = (q[0] as f64, q[1] as f64);
    let (ax, ay) = (a[0] as f64, a[1] as f64);
    let (dx, dy) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    };
    ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
}

/// Se `q` está a menos de `limite` µm de alguma aresta de algum contorno.
fn perto_de_alguma_aresta(contornos: &[Vec<Pt>], q: Pt, limite: f64) -> bool {
    contornos.iter().any(|c| {
        let n = c.len();
        (0..n).any(|i| distancia_ao_trecho(q, c[i], c[(i + 1) % n]) < limite)
    })
}

#[test]
fn propriedade_com_300_casos_de_semente_fixa() {
    let lado = 800_000i64;
    let area_chapa = (lado as f64) * (lado as f64);
    let mut g = Lcg(0x5EED_0A5C_0000_0001);
    for caso in 0..300 {
        let n_estrelas = g.entre(1, 3) as usize;
        let estrelas: Vec<Vec<Pt>> = (0..n_estrelas).map(|_| estrela(&mut g)).collect();
        let mut contornos = vec![quadrado(0, 0, lado, lado)];
        contornos.extend(estrelas.iter().cloned());
        let partes = partes_da_regiao(&contornos, |d| d[0] && !d[1..].iter().any(|&x| x));
        for p in &partes {
            assert!(
                convexa_anti_horaria(p),
                "caso {caso}: parte não convexa {p:?}"
            );
        }
        let mut contagem = 0usize;
        let mut validos = 0usize;
        for _ in 0..2000 {
            let q = [g.entre(0, lado), g.entre(0, lado)];
            // Ponto a menos de 2 µm de uma aresta fica fora: do contorno da chapa e dos recortes, e
            // dos cortes entre as partes (um ponto sobre um corte não está em parte nenhuma, pelo
            // teste estrito abaixo). O arredondamento ao µm põe a aresta até 1 µm do lugar.
            if perto_de_alguma_aresta(&contornos, q, 2.0) || perto_de_alguma_aresta(&partes, q, 2.0)
            {
                continue;
            }
            validos += 1;
            // Dentro da região: na chapa e fora de todas as estrelas. Então está em exatamente uma
            // parte; fora dela, em nenhuma.
            let dentro_da_regiao = !estrelas.iter().any(|e| dentro_do_poligono(e, q));
            if dentro_da_regiao {
                contagem += 1;
            }
            let nas_partes = partes
                .iter()
                .filter(|p| {
                    let n = p.len();
                    (0..n).all(|i| cruz(p[i], p[(i + 1) % n], q) > 0)
                })
                .count();
            assert_eq!(
                nas_partes,
                usize::from(dentro_da_regiao),
                "caso {caso}: ponto {q:?} em {nas_partes} partes"
            );
        }
        let area_partes = partes.iter().map(|p| dobro(p)).sum::<i128>() as f64 / 2.0;
        let area_amostra = contagem as f64 / validos as f64 * area_chapa;
        assert!(
            (area_partes - area_amostra).abs() <= 0.03 * area_chapa,
            "caso {caso}: partes {area_partes} x amostra {area_amostra}"
        );
    }
}

#[test]
fn tem_area_comum_por_aresta_ponto_dentro_iguais_cruz_e_separados() {
    let a = quadrado(0, 0, 1_000_000, 1_000_000);
    // Encostados por aresta.
    assert!(!tem_area_comum(
        &a,
        &quadrado(1_000_000, 0, 2_000_000, 1_000_000)
    ));
    // Encostados por ponto.
    assert!(!tem_area_comum(
        &a,
        &quadrado(1_000_000, 1_000_000, 2_000_000, 2_000_000)
    ));
    // Um dentro do outro.
    assert!(tem_area_comum(
        &a,
        &quadrado(200_000, 200_000, 800_000, 800_000)
    ));
    // Iguais.
    assert!(tem_area_comum(&a, &a));
    // Cruzados em cruz, sem vértice de um dentro do outro.
    let barra_h = quadrado(0, 400_000, 1_000_000, 600_000);
    let barra_v = quadrado(400_000, 0, 600_000, 1_000_000);
    assert!(tem_area_comum(&barra_h, &barra_v));
    // Separados.
    assert!(!tem_area_comum(
        &a,
        &quadrado(1_500_000, 0, 2_000_000, 500_000)
    ));
}

#[test]
fn contorno_simples_aceita_triangulo_e_l_e_recusa_gravata_pico_e_reta() {
    assert!(contorno_simples(&[[0, 0], [1000, 0], [0, 1000]]));
    assert!(contorno_simples(&[
        [0, 0],
        [600_000, 0],
        [600_000, 200_000],
        [200_000, 200_000],
        [200_000, 600_000],
        [0, 600_000],
    ]));
    // Gravata: as duas diagonais se cruzam.
    assert!(!contorno_simples(&[
        [0, 0],
        [1000, 1000],
        [1000, 0],
        [0, 1000]
    ]));
    // Três pontos na mesma reta: área zero.
    assert!(!contorno_simples(&[[0, 0], [1000, 0], [2000, 0]]));
    // Pico: a aresta (0,0)-(2000,0) toca o vértice (1000,0) de outra aresta.
    assert!(!contorno_simples(&[
        [0, 0],
        [2000, 0],
        [1000, 0],
        [1000, 1000]
    ]));
    // Menos de três pontos distintos.
    assert!(!contorno_simples(&[[0, 0], [0, 0], [1000, 0]]));
}

/// A chapa de 800 mm e os quatro recortes de canto. O arco de cada um é de 400 mm, centrado no
/// meio da chapa (400, 400), com 54 lados; o canto mais o arco dá o recorte. Contorno 0 é a chapa;
/// 1 a 4 são os recortes. A peça é o disco de 400 mm no meio, menos os recortes.
fn chapa_com_quatro_cantos() -> Vec<Vec<Pt>> {
    let canto = |cx: i64, cy: i64, ini: f64, fim: f64| {
        let mut p = vec![[cx, cy]];
        p.extend(arco(400_000.0, 400_000.0, 400_000.0, ini, fim, 54));
        p
    };
    vec![
        quadrado(0, 0, 800_000, 800_000),
        canto(0, 0, 270.0, 180.0),
        canto(800_000, 0, 270.0, 360.0),
        canto(800_000, 800_000, 0.0, 90.0),
        canto(0, 800_000, 90.0, 180.0),
    ]
}

/// A peça é dentro da chapa e fora de todos os recortes (contorno 0 é a chapa).
fn dentro_sem_recortes(d: &[bool]) -> bool {
    d[0] && !d[1..].iter().any(|&x| x)
}

#[test]
fn linhas_quadrado_sem_recorte_sao_4() {
    let linhas = linhas_da_regiao(&[quadrado(0, 0, 800_000, 800_000)], |d| d[0]);
    assert_eq!(linhas.len(), 4);
}

#[test]
fn linhas_disco_de_216_lados_pelos_quatro_cantos_sao_216() {
    let linhas = linhas_da_regiao(&chapa_com_quatro_cantos(), dentro_sem_recortes);
    assert_eq!(linhas.len(), 216);
    // Todo vértice do resultado está a 400 mm do meio da chapa, com 1 µm de folga do arredondamento.
    assert!(linhas.iter().all(|&(p, q)| {
        [p, q].iter().all(|v| {
            let d = ((v[0] - 400_000) as f64).hypot((v[1] - 400_000) as f64);
            (d - 400_000.0).abs() <= 1.0
        })
    }));
}

#[test]
fn linhas_disco_com_furo_de_72_lados_sao_288() {
    let mut contornos = chapa_com_quatro_cantos();
    // Furo de 100 mm de diâmetro (raio 50 mm) no centro (o contorno fecha no próprio ponto de partida).
    // Conta: o contorno da chapa dá 216 trechos e o furo de 72 lados dá 72; 216 + 72 = 288.
    contornos.push(arco(400_000.0, 400_000.0, 50_000.0, 0.0, 360.0, 72));
    let linhas = linhas_da_regiao(&contornos, dentro_sem_recortes);
    assert_eq!(linhas.len(), 288);
}

#[test]
fn linhas_l_por_retangulo_no_canto_sao_6() {
    let contornos = [
        quadrado(0, 0, 800_000, 800_000),
        quadrado(0, 0, 400_000, 400_000),
    ];
    let linhas = linhas_da_regiao(&contornos, |d| d[0] && !d[1]);
    assert_eq!(linhas.len(), 6);
    // O canto de dentro do L: a aresta vertical de x = 400 mm, de y = 0 a 400 mm.
    assert!(linhas.contains(&([400_000, 0], [400_000, 400_000])));
}

#[test]
fn linhas_losango_dentro_da_chapa_sao_8() {
    let losango = vec![
        [400_000, 100_000],
        [700_000, 400_000],
        [400_000, 700_000],
        [100_000, 400_000],
    ];
    let contornos = [quadrado(0, 0, 800_000, 800_000), losango];
    let linhas = linhas_da_regiao(&contornos, |d| d[0] && !d[1]);
    assert_eq!(linhas.len(), 8);
}

#[test]
fn linhas_recorte_que_passa_da_chapa_so_conta_o_que_fica_dentro() {
    // O recorte de 600 a 1000 mm sai da chapa de 800 mm: as arestas fora dela não contam.
    let contornos = [
        quadrado(0, 0, 800_000, 800_000),
        quadrado(600_000, 600_000, 1_000_000, 1_000_000),
    ];
    let linhas = linhas_da_regiao(&contornos, |d| d[0] && !d[1]);
    // Chapa: 4 trechos (base, esquerda, direita abaixo de y = 600, topo à esquerda de x = 600).
    // Recorte: 2 trechos dentro da chapa (a aresta de y = 600 de x = 600 a 800, e a de x = 600 de y = 600 a 800).
    assert_eq!(linhas.len(), 6);
    assert!(
        linhas.iter().all(|&(p, q)| p[0] <= 800_000
            && q[0] <= 800_000
            && p[1] <= 800_000
            && q[1] <= 800_000)
    );
}

#[test]
fn linhas_dois_recortes_que_se_encostam_perdem_a_aresta_comum() {
    // A e B dividem a aresta x = 400 mm, de y = 100 a 400 mm: ela some; sobram 4 + 3 + 3.
    let contornos = [
        quadrado(0, 0, 800_000, 800_000),
        quadrado(100_000, 100_000, 400_000, 400_000),
        quadrado(400_000, 100_000, 700_000, 400_000),
    ];
    let linhas = linhas_da_regiao(&contornos, |d| d[0] && !d[1] && !d[2]);
    assert_eq!(linhas.len(), 10);
    assert!(!linhas.contains(&([400_000, 100_000], [400_000, 400_000])));
}

#[test]
fn linhas_trecho_repetido_sai_uma_vez() {
    // O mesmo recorte duas vezes: as quatro arestas dele saem uma vez cada, não duas.
    let a = quadrado(100_000, 100_000, 400_000, 400_000);
    let contornos = [quadrado(0, 0, 800_000, 800_000), a.clone(), a];
    let linhas = linhas_da_regiao(&contornos, |d| d[0] && !d[1] && !d[2]);
    assert_eq!(linhas.len(), 8);
}

#[test]
fn linhas_sem_nada_dentro_ou_sem_contorno_sao_vazias() {
    assert!(linhas_da_regiao(&[quadrado(0, 0, 800_000, 800_000)], |_| false).is_empty());
    assert!(linhas_da_regiao(&[], |_| true).is_empty());
}
