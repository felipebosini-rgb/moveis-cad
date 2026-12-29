//! Conta pura dos arcos do contorno (mm). Os desenhos são inventados: círculos, retângulos, elipse e reta.

use modelo_livre::arcos::{LacoArredondado, arredondar, lados_de_arco};

const EIXO: [f64; 2] = [1.0, 0.0];

/// Um círculo de `n` lados, raio `r`, com o primeiro vértice no ângulo `inicio` (graus).
fn circulo(n: usize, r: f64, inicio: f64) -> Vec<[f64; 2]> {
    (0..n)
        .map(|k| {
            let a = (inicio + 360.0 * k as f64 / n as f64).to_radians();
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

/// Caixa [x0, y0, x1, y1] de um conjunto de pontos.
fn caixa(pts: &[[f64; 2]]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in pts {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9
}

/// Os dois conjuntos têm os mesmos pontos (a ordem e o ponto de partida não importam).
fn mesmo_conjunto(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .all(|p| b.iter().any(|q| perto(p[0], q[0]) && perto(p[1], q[1])))
}

/// O maior salto de distância ao centro entre dois pontos seguidos (o laço fecha).
fn maior_salto_de_raio(pts: &[[f64; 2]], c: [f64; 2]) -> f64 {
    let r: Vec<f64> = pts
        .iter()
        .map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt())
        .collect();
    let n = r.len();
    (0..n)
        .map(|i| (r[i] - r[(i + 1) % n]).abs())
        .fold(0.0, f64::max)
}

fn raio_de(p: [f64; 2], c: [f64; 2]) -> f64 {
    ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt()
}

#[test]
fn circulo_de_24_lados_vira_216_pontos_a_400_mm() {
    let entrada = circulo(24, 400.0, 0.0);
    let r: LacoArredondado = arredondar(&entrada, EIXO);
    assert_eq!(r.arcos, 1);
    assert!(!r.curva_em_lados_retos);
    assert_eq!(r.pontos.len(), 216);
    assert!(r.lado_de_arco.iter().all(|&x| x));
    for p in &r.pontos {
        assert!((raio_de(*p, [0.0, 0.0]) - 400.0).abs() <= 1e-9);
    }
    let b = caixa(&r.pontos);
    assert!(perto(b[0], -400.0) && perto(b[1], -400.0) && perto(b[2], 400.0) && perto(b[3], 400.0));
    // Desvio entre a corda e a curva: a distância do meio de cada corda ao centro.
    let n = r.pontos.len();
    for i in 0..n {
        let (p, q) = (r.pontos[i], r.pontos[(i + 1) % n]);
        let meio = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        assert!(400.0 - raio_de(meio, [0.0, 0.0]) <= 0.05 + 1e-9);
    }
}

#[test]
fn circulo_girado_3_graus_ganha_os_quatro_extremos() {
    let r = arredondar(&circulo(24, 400.0, 3.0), EIXO);
    assert_eq!(r.arcos, 1);
    assert_eq!(r.pontos.len(), 220);
    let b = caixa(&r.pontos);
    assert!(perto(b[0], -400.0) && perto(b[1], -400.0) && perto(b[2], 400.0) && perto(b[3], 400.0));
}

#[test]
fn hexagono_e_octogono_ficam_como_desenhados() {
    for n in [6, 8] {
        let entrada = circulo(n, 400.0, 0.0);
        let r = arredondar(&entrada, EIXO);
        assert_eq!(r.arcos, 0, "{n} lados");
        assert_eq!(r.pontos, entrada, "{n} lados");
        assert!(r.lado_de_arco.iter().all(|&x| !x));
    }
}

#[test]
fn vinte_e_quatro_lados_e_arco_e_vinte_e_tres_nao() {
    let r24 = arredondar(&circulo(24, 400.0, 0.0), EIXO);
    assert_eq!(r24.arcos, 1);
    let entrada23 = circulo(23, 400.0, 0.0);
    let r23 = arredondar(&entrada23, EIXO);
    assert_eq!(r23.arcos, 0);
    assert_eq!(r23.pontos, entrada23);
}

/// Retângulo 600 × 400 com cantos de raio 50: cada canto tem 6 lados de 15 graus.
fn retangulo_com_cantos() -> Vec<[f64; 2]> {
    let cantos = [
        (50.0, 50.0, 180.0),  // inferior esquerdo
        (550.0, 50.0, 270.0), // inferior direito
        (550.0, 350.0, 0.0),  // superior direito
        (50.0, 350.0, 90.0),  // superior esquerdo
    ];
    let mut pts = Vec::new();
    for (cx, cy, a0) in cantos {
        for k in 0..=6 {
            let a = (a0 + 15.0 * k as f64).to_radians();
            pts.push([cx + 50.0 * a.cos(), cy + 50.0 * a.sin()]);
        }
    }
    pts
}

#[test]
fn retangulo_com_cantos_de_raio_50_tem_4_arcos_nos_lugares() {
    let entrada = retangulo_com_cantos();
    let r = arredondar(&entrada, EIXO);
    assert_eq!(r.arcos, 4);
    // Cada canto: 6 lados em 3 partes = 18 pontos; mais os 4 lados retos (1 ponto cada): 4 × 18 + 4 = 76.
    assert_eq!(r.pontos.len(), 76);
    let b = caixa(&r.pontos);
    assert!(perto(b[0], 0.0) && perto(b[1], 0.0) && perto(b[2], 600.0) && perto(b[3], 400.0));
    // Os pontos de tangência (vértices do desenho) continuam no laço.
    for p in [
        [0.0, 50.0],
        [50.0, 0.0],
        [550.0, 0.0],
        [600.0, 50.0],
        [600.0, 350.0],
        [550.0, 400.0],
        [50.0, 400.0],
        [0.0, 350.0],
    ] {
        assert!(
            r.pontos
                .iter()
                .any(|q| perto(q[0], p[0]) && perto(q[1], p[1])),
            "{p:?}"
        );
    }
}

#[test]
fn quatro_lados_num_arco_de_canto_nao_e_arco() {
    // Canto de raio 50 com 4 lados de 15 graus (de 180 a 240), e o resto do retângulo em linha reta.
    let mut pts = Vec::new();
    for k in 0..=4 {
        let a = (180.0 + 15.0 * k as f64).to_radians();
        pts.push([50.0 + 50.0 * a.cos(), 50.0 + 50.0 * a.sin()]);
    }
    pts.push([550.0, 0.0]);
    pts.push([600.0, 0.0]);
    pts.push([600.0, 400.0]);
    pts.push([0.0, 400.0]);
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 0);
    assert_eq!(r.pontos, pts);
}

#[test]
fn arco_concavo_de_mordida_fica_redondo_para_dentro() {
    // Retângulo 600 × 400 com uma mordida de raio 50 no lado de cima, centro (300, 400), de 0 a −180 graus.
    let mut pts = vec![[0.0, 0.0], [600.0, 0.0], [600.0, 400.0]];
    for k in 0..=12 {
        let a = (-15.0 * k as f64).to_radians();
        pts.push([300.0 + 50.0 * a.cos(), 400.0 + 50.0 * a.sin()]);
    }
    pts.push([0.0, 400.0]);
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 1);
    // 4 retos (1 ponto cada) + 12 lados da mordida × 3 partes = 36, e mais o ponto (250, 400): 41.
    assert_eq!(r.pontos.len(), 41);
    let centro = [300.0, 400.0];
    let no_arco: Vec<&[f64; 2]> = r
        .pontos
        .iter()
        .filter(|p| (raio_de(**p, centro) - 50.0).abs() < 1e-6)
        .collect();
    assert_eq!(no_arco.len(), 37);
    // Para dentro do retângulo: nenhum ponto da mordida passa do lado de cima.
    assert!(no_arco.iter().all(|p| p[1] <= 400.0 + 1e-9));
}

#[test]
fn dois_arcos_seguidos_de_raios_diferentes_nao_se_misturam() {
    // Arco A: centro (0, 0), raio 200, de 0 a 90 graus. Arco B: centro (0, 100), raio 100, de 90 a 180 graus.
    let mut pts = Vec::new();
    for k in 0..=6 {
        let a = (15.0 * k as f64).to_radians();
        pts.push([200.0 * a.cos(), 200.0 * a.sin()]);
    }
    for k in 1..=6 {
        let a = (90.0 + 15.0 * k as f64).to_radians();
        pts.push([100.0 * a.cos(), 100.0 + 100.0 * a.sin()]);
    }
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 2);
    for p in &r.pontos {
        let no_a = (raio_de(*p, [0.0, 0.0]) - 200.0).abs() <= 1e-6;
        let no_b = (raio_de(*p, [0.0, 100.0]) - 100.0).abs() <= 1e-6;
        assert!(no_a || no_b, "{p:?} não está em nenhum dos dois arcos");
    }
}

#[test]
fn circulo_cortado_por_reta_fica_sem_degrau() {
    // Círculo de 24 lados, raio 400. A reta corta os lados 23→0 e 10→11 no meio.
    let c = circulo(24, 400.0, 0.0);
    let meio = |p: [f64; 2], q: [f64; 2]| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    let a = meio(c[23], c[0]);
    let b = meio(c[10], c[11]);
    let mut pts = vec![a];
    pts.extend_from_slice(&c[0..=10]);
    pts.push(b);
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 1);
    // Ponta A → P0: 1 + 4 pontos; 10 lados de 9 pontos = 90; P10 → B: 1 + 4; B: 1. Total 101.
    assert_eq!(r.pontos.len(), 101);
    assert!(
        r.pontos
            .iter()
            .any(|p| perto(p[0], a[0]) && perto(p[1], a[1]))
    );
    assert!(
        r.pontos
            .iter()
            .any(|p| perto(p[0], b[0]) && perto(p[1], b[1]))
    );
    assert!(maior_salto_de_raio(&r.pontos, [0.0, 0.0]) < 1.0);
}

#[test]
fn elipse_de_48_lados_nao_tem_arco_so_aviso() {
    let entrada: Vec<[f64; 2]> = (0..48)
        .map(|k| {
            let t = 2.0 * std::f64::consts::PI * k as f64 / 48.0;
            [400.0 * t.cos(), 250.0 * t.sin()]
        })
        .collect();
    let r = arredondar(&entrada, EIXO);
    assert_eq!(r.arcos, 0);
    assert_eq!(r.pontos, entrada);
    assert!(r.curva_em_lados_retos);
}

#[test]
fn reta_longa_dividida_nao_tem_arco_nem_aviso() {
    let mut pts: Vec<[f64; 2]> = (0..=10).map(|k| [100.0 * k as f64, 0.0]).collect();
    pts.push([1000.0, 300.0]);
    pts.push([0.0, 300.0]);
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 0);
    // A reta de 0 a 1000 é um lado só: os vértices no meio são colineares e saem (correção 1, B2).
    assert_eq!(
        r.pontos,
        vec![[0.0, 0.0], [1000.0, 0.0], [1000.0, 300.0], [0.0, 300.0]]
    );
    assert!(!r.curva_em_lados_retos);
}

#[test]
fn sentido_horario_da_o_mesmo_conjunto_de_pontos() {
    let ida = circulo(24, 400.0, 0.0);
    let mut volta = ida.clone();
    volta.reverse();
    let r1 = arredondar(&ida, EIXO);
    let r2 = arredondar(&volta, EIXO);
    assert_eq!(r1.arcos, r2.arcos);
    assert!(mesmo_conjunto(&r1.pontos, &r2.pontos));
}

#[test]
fn ruido_de_0_002_mm_continua_arco() {
    let pts: Vec<[f64; 2]> = circulo(24, 400.0, 0.0)
        .into_iter()
        .enumerate()
        .map(|(k, p)| {
            let d = if k % 2 == 0 { 0.002 } else { -0.002 };
            [p[0] + d, p[1] - d]
        })
        .collect();
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 1);
    assert_eq!(r.pontos.len(), 216);
}

#[test]
fn comecar_em_outro_vertice_da_o_mesmo_resultado() {
    let base = circulo(24, 400.0, 0.0);
    let mut girado = base.clone();
    girado.rotate_left(5);
    let r1 = arredondar(&base, EIXO);
    let r2 = arredondar(&girado, EIXO);
    assert_eq!(r1.arcos, r2.arcos);
    assert!(mesmo_conjunto(&r1.pontos, &r2.pontos));
}

#[test]
fn ponto_repetido_sai_antes_de_achar_o_arco() {
    let mut pts = circulo(24, 400.0, 0.0);
    let repetido = pts[5];
    pts.insert(6, repetido);
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 1);
    assert_eq!(r.pontos.len(), 216);
}

#[test]
fn laco_vazio_ou_curto_volta_igual() {
    let vazio: Vec<[f64; 2]> = Vec::new();
    let r0 = arredondar(&vazio, EIXO);
    assert!(r0.pontos.is_empty());
    assert_eq!(r0.arcos, 0);
    let dois = vec![[0.0, 0.0], [10.0, 0.0]];
    let r2 = arredondar(&dois, EIXO);
    assert_eq!(r2.pontos, dois);
    assert_eq!(r2.arcos, 0);
}

#[test]
fn raio_acima_de_100_mil_mm_nao_e_arco() {
    let entrada = circulo(24, 200_000.0, 0.0);
    let r = arredondar(&entrada, EIXO);
    assert_eq!(r.arcos, 0);
    assert_eq!(r.pontos, entrada);
}

#[test]
fn laco_de_1000_lados_fica_linear() {
    let entrada = circulo(1000, 400.0, 0.0);
    let inicio = std::time::Instant::now();
    let r = arredondar(&entrada, EIXO);
    // Sem asserção de tempo: o tempo é relatado no `--nocapture`.
    eprintln!("1000 lados: {:?}", inicio.elapsed());
    assert_eq!(r.arcos, 1);
    assert_eq!(r.pontos.len(), 1000);
}

#[test]
fn lados_de_arco_do_circulo_de_24_lados_sao_todos_de_arco() {
    let lados = lados_de_arco(&circulo(24, 400.0, 0.0));
    assert_eq!(lados.len(), 24);
    assert!(lados.iter().all(|&l| l), "{lados:?}");
}

#[test]
fn lados_de_arco_do_retangulo_com_cantos_sao_24_de_arco_e_4_retos() {
    let pts = retangulo_com_cantos();
    let lados = lados_de_arco(&pts);
    assert_eq!(lados.len(), pts.len());
    assert_eq!(lados.iter().filter(|&&l| l).count(), 24);
    assert_eq!(lados.iter().filter(|&&l| !l).count(), 4);
}

#[test]
fn lados_de_arco_do_hexagono_sao_todos_retos() {
    assert_eq!(lados_de_arco(&circulo(6, 100.0, 0.0)), vec![false; 6]);
}

#[test]
fn laco_que_comeca_no_meio_de_um_lado_da_o_mesmo_disco() {
    // Laço que começa no meio da corda entre os vértices 0 e 1: meio, v1, ..., v23, v0. O ponto do meio não é vértice:
    // sai, e os dois lados que ele forma seguem de arco.
    let limpo = circulo(24, 400.0, 0.0);
    let meio = [
        (limpo[0][0] + limpo[1][0]) / 2.0,
        (limpo[0][1] + limpo[1][1]) / 2.0,
    ];
    let mut pts = vec![meio];
    pts.extend_from_slice(&limpo[1..]);
    pts.push(limpo[0]);
    assert_eq!(pts.len(), 25);
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 1);
    assert!(mesmo_conjunto(&r.pontos, &arredondar(&limpo, EIXO).pontos));
    let lados = lados_de_arco(&pts);
    assert_eq!(lados.len(), pts.len());
    assert!(lados.iter().all(|&l| l), "{lados:?}");
}

#[test]
fn tres_vertices_no_mesmo_lado_saem_e_o_disco_fica_igual() {
    // Entre os vértices 3 e 4 do círculo de 24 lados entram 3 pontos em linha reta, a 1/4, 1/2 e 3/4 da corda.
    // Eles não são vértices do disco: saem, e o disco sai igual ao limpo.
    let limpo = circulo(24, 400.0, 0.0);
    let (a, b) = (limpo[3], limpo[4]);
    let mut pts = limpo[..=3].to_vec();
    for t in [0.25, 0.5, 0.75] {
        pts.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
    }
    pts.extend_from_slice(&limpo[4..]);
    assert_eq!(pts.len(), 27);
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 1);
    assert!(mesmo_conjunto(&r.pontos, &arredondar(&limpo, EIXO).pontos));
    let lados = lados_de_arco(&pts);
    assert_eq!(lados.len(), pts.len());
    assert!(lados.iter().all(|&l| l), "{lados:?}");
}

#[test]
fn lado_de_tamanho_zero_e_falso_e_o_circulo_com_ponto_repetido_segue_de_arco() {
    // Círculo de 24 lados com o vértice 5 repetido: 25 lados, o de tamanho zero é falso e os 24 reais são de arco.
    let mut dup = circulo(24, 400.0, 0.0);
    dup.insert(6, dup[5]);
    let lados = lados_de_arco(&dup);
    assert_eq!(lados.len(), 25);
    assert!(!lados[5], "{lados:?}");
    assert_eq!(lados.iter().filter(|&&l| l).count(), 24, "{lados:?}");
}

#[test]
fn extremo_nao_entra_no_lado_parcial() {
    // Círculo de 24 lados, raio 400, primeiro vértice a 7,5 graus. A reta y = -10 corta os lados 352,5→7,5 (ponto E) e
    // 172,5→187,5 (ponto E2); fica a parte de cima. Os extremos de 0 e de 180 graus caem nos lados parciais: não entram.
    let c = circulo(24, 400.0, 7.5);
    let corta = |p: [f64; 2], q: [f64; 2]| {
        let t = (-10.0 - p[1]) / (q[1] - p[1]);
        [p[0] + t * (q[0] - p[0]), -10.0]
    };
    let e = corta(c[23], c[0]);
    let e2 = corta(c[11], c[12]);
    let mut pts = vec![e];
    pts.extend_from_slice(&c[0..12]);
    pts.push(e2);
    let r = arredondar(&pts, EIXO);
    assert_eq!(r.arcos, 1);
    let origem = [0.0, 0.0];
    // 1) Entre pontos vizinhos do laço (o lado reto de E2 até E não tem ponto no meio), o raio muda até 1 mm.
    let n = r.pontos.len();
    for i in 0..n {
        let (p, q) = (r.pontos[i], r.pontos[(i + 1) % n]);
        let salto = (raio_de(p, origem) - raio_de(q, origem)).abs();
        assert!(salto <= 1.0, "salto de {salto} mm entre {p:?} e {q:?}");
    }
    // 2) Do último vértice inteiro (172,5 graus) até E2, o raio só diminui (folga de 1e-6).
    let ia = r
        .pontos
        .iter()
        .position(|p| perto(p[0], c[11][0]) && perto(p[1], c[11][1]))
        .expect("vértice inteiro");
    let ib = r
        .pontos
        .iter()
        .position(|p| perto(p[0], e2[0]) && perto(p[1], e2[1]))
        .expect("E2");
    assert!(ia < ib);
    for k in ia..ib {
        let (r0, r1) = (
            raio_de(r.pontos[k], origem),
            raio_de(r.pontos[k + 1], origem),
        );
        assert!(
            r1 <= r0 + 1e-6,
            "o raio sobe de {r0} para {r1} no ponto {k}"
        );
    }
    // 3) A largura em x é a do ponto mais afastado que sobra. Esperada pela regra do raio interpolado nos dois lados
    // parciais (raio linear no ângulo: de |E| até 400, e de 400 até |E2|), amostrada fina, sem usar o resultado.
    let tau = std::f64::consts::TAU;
    let (th_e, th_0) = (e[1].atan2(e[0]), 7.5_f64.to_radians());
    let (th_11, th_e2) = (172.5_f64.to_radians(), e2[1].atan2(e2[0]).rem_euclid(tau));
    let (re, re2) = (raio_de(e, origem), raio_de(e2, origem));
    let mut x_max = (400.0 * th_0.cos()).max(-400.0 * th_11.cos());
    let mut x_min = (-400.0 * th_0.cos()).min(400.0 * th_11.cos());
    let passos = 20_000;
    for k in 0..=passos {
        let f = k as f64 / passos as f64;
        let th = th_e + (th_0 - th_e) * f;
        x_max = x_max.max((re + (400.0 - re) * f) * th.cos());
        let th2 = th_11 + (th_e2 - th_11) * f;
        x_min = x_min.min((400.0 + (re2 - 400.0) * f) * th2.cos());
    }
    let maior = r
        .pontos
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let menor = r.pontos.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let (largura, esperada) = (maior - menor, x_max - x_min);
    // Folga de 0,1 mm: a amostra fina e os pontos do laço diferem uns 0,02 mm em cada ponta. O bico de 0 grau dava 2 mm.
    assert!(
        (largura - esperada).abs() <= 0.1,
        "largura {largura} mm, esperada {esperada} mm"
    );
}

#[test]
fn ponto_no_meio_de_reta_sai_e_o_lado_herda_o_arco() {
    // Círculo de 24 lados com o meio do lado 0→1 posto no laço: o meio é colinear, sai, e os dois pedaços do lado
    // herdam o arco (correção 1, B2).
    let c = circulo(24, 400.0, 0.0);
    let meio = [(c[0][0] + c[1][0]) / 2.0, (c[0][1] + c[1][1]) / 2.0];
    let mut com = c.clone();
    com.insert(1, meio);
    let r = arredondar(&com, EIXO);
    assert_eq!(r.pontos, arredondar(&c, EIXO).pontos);
    assert_eq!(r.arcos, 1);
    let lados = lados_de_arco(&com);
    assert_eq!(lados.len(), 25);
    assert!(lados.iter().all(|&l| l), "{lados:?}");
}
