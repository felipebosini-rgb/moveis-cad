//! Conta pura dos recortes da chapa (µm). As medidas são em milímetros e viram µm na entrada (`mm`). Áreas conferidas à
//! mão: a sobra de cada caso está escrita no comentário.

use modelo_livre::contorno_da_placa::{PontoUm, recortes_da_placa};

const C: i64 = 600_000;
const L: i64 = 400_000;

/// Pontos em milímetros, convertidos para µm.
fn mm(pts: &[(i64, i64)]) -> Vec<PontoUm> {
    pts.iter().map(|&(x, y)| [x * 1000, y * 1000]).collect()
}

/// O polígono a partir do menor ponto: a mesma forma, qualquer ponto de partida.
fn canonico(p: &[PontoUm]) -> Vec<PontoUm> {
    let i = (0..p.len()).min_by_key(|&i| p[i]).unwrap_or(0);
    p[i..].iter().chain(p[..i].iter()).copied().collect()
}

/// Os polígonos como conjunto (ordem e ponto de partida não importam).
fn conjunto(polis: &[Vec<PontoUm>]) -> Vec<Vec<PontoUm>> {
    let mut v: Vec<Vec<PontoUm>> = polis.iter().map(|p| canonico(p)).collect();
    v.sort();
    v
}

/// Área em dobro (shoelace com sinal), para conferir à mão.
fn area2(p: &[PontoUm]) -> i128 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a[0] as i128 * b[1] as i128 - b[0] as i128 * a[1] as i128
        })
        .sum()
}

/// Os recortes de um retângulo de 600 × 400 mm com o contorno dado (mm); `None` se a conta recusa.
fn recortes_mm(fora: &[(i64, i64)]) -> Option<Vec<Vec<PontoUm>>> {
    recortes_da_placa(C, L, &mm(fora), &[])
}

/// O L de 600 × 400 mm com o entalhe de 200 × 150 mm no canto (600, 400).
fn l_mm() -> Vec<(i64, i64)> {
    vec![
        (0, 0),
        (600, 0),
        (600, 250),
        (400, 250),
        (400, 400),
        (0, 400),
    ]
}

/// A sobra do entalhe do L: 200 × 150 mm = 30 000 mm².
fn sobra_do_l() -> Vec<Vec<PontoUm>> {
    vec![mm(&[(600, 250), (600, 400), (400, 400), (400, 250)])]
}

/// Confere a conta de área: sobras + de fora = retângulo, em dobro.
fn confere_area(fora: &[(i64, i64)], recortes: &[Vec<PontoUm>]) {
    let sobras: i128 = recortes.iter().map(|r| area2(r)).sum();
    let de_fora = area2(&mm(fora));
    assert_eq!(sobras + de_fora, 2 * C as i128 * L as i128);
}

#[test]
fn retangulo_puro_nao_tem_recorte() {
    let r = recortes_mm(&[(0, 0), (600, 0), (600, 400), (0, 400)]);
    assert_eq!(r, Some(vec![]));
}

#[test]
fn l_tem_uma_sobra_de_200_por_150_mm() {
    let r = recortes_mm(&l_mm()).expect("L");
    assert_eq!(conjunto(&r), conjunto(&sobra_do_l()));
    confere_area(&l_mm(), &r);
}

#[test]
fn canto_a_45_graus_tem_a_sobra_de_triangulo() {
    // Sobra: (100,400) (0,400) (0,300): 100 × 100 / 2 = 5 000 mm².
    let fora = [(0, 0), (600, 0), (600, 400), (100, 400), (0, 300)];
    let r = recortes_mm(&fora).expect("canto");
    assert_eq!(
        conjunto(&r),
        conjunto(&[mm(&[(100, 400), (0, 400), (0, 300)])])
    );
    confere_area(&fora, &r);
}

#[test]
fn furo_quadrado_sai_como_recorte_anti_horario() {
    // Furo de 100 × 100 mm, dentro do retângulo: área 10 000 mm².
    let furo = mm(&[(200, 100), (300, 100), (300, 200), (200, 200)]);
    let r = recortes_da_placa(
        C,
        L,
        &mm(&[(0, 0), (600, 0), (600, 400), (0, 400)]),
        std::slice::from_ref(&furo),
    )
    .expect("furo");
    assert_eq!(r, vec![furo.clone()]);
    assert!(area2(&r[0]) > 0);
}

#[test]
fn u_tem_uma_sobra_de_4_pontos_no_meio_do_lado() {
    // Sobra: (400,400) (200,400) (200,100) (400,100): 200 × 300 = 60 000 mm².
    let fora = [
        (0, 0),
        (600, 0),
        (600, 400),
        (400, 400),
        (400, 100),
        (200, 100),
        (200, 400),
        (0, 400),
    ];
    let r = recortes_mm(&fora).expect("U");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].len(), 4);
    assert_eq!(
        conjunto(&r),
        conjunto(&[mm(&[(400, 400), (200, 400), (200, 100), (400, 100)])])
    );
    confere_area(&fora, &r);
}

#[test]
fn t_tem_duas_sobras() {
    // Sobras: (400,0) (600,0) (600,300) (400,300), 200 × 300; e (0,300) (0,0) (200,0) (200,300), 200 × 300.
    let fora = [
        (200, 0),
        (400, 0),
        (400, 300),
        (600, 300),
        (600, 400),
        (0, 400),
        (0, 300),
        (200, 300),
    ];
    let r = recortes_mm(&fora).expect("T");
    assert_eq!(r.len(), 2);
    assert_eq!(
        conjunto(&r),
        conjunto(&[
            mm(&[(400, 0), (600, 0), (600, 300), (400, 300)]),
            mm(&[(0, 300), (0, 0), (200, 0), (200, 300)]),
        ])
    );
    confere_area(&fora, &r);
}

#[test]
fn cruz_tem_quatro_sobras_de_200_por_150_mm() {
    let fora = [
        (200, 0),
        (400, 0),
        (400, 150),
        (600, 150),
        (600, 250),
        (400, 250),
        (400, 400),
        (200, 400),
        (200, 250),
        (0, 250),
        (0, 150),
        (200, 150),
    ];
    let r = recortes_mm(&fora).expect("cruz");
    assert_eq!(r.len(), 4);
    assert_eq!(
        conjunto(&r),
        conjunto(&[
            mm(&[(0, 150), (0, 0), (200, 0), (200, 150)]),
            mm(&[(400, 0), (600, 0), (600, 150), (400, 150)]),
            mm(&[(600, 250), (600, 400), (400, 400), (400, 250)]),
            mm(&[(200, 400), (0, 400), (0, 250), (200, 250)]),
        ])
    );
    confere_area(&fora, &r);
}

#[test]
fn losango_que_toca_os_quatro_lados_tem_quatro_triangulos() {
    // Cada canto: triângulo de 300 × 200 / 2 = 30 000 mm².
    let fora = [(300, 0), (600, 200), (300, 400), (0, 200)];
    let r = recortes_mm(&fora).expect("losango");
    assert_eq!(r.len(), 4);
    assert_eq!(
        conjunto(&r),
        conjunto(&[
            mm(&[(300, 0), (600, 0), (600, 200)]),
            mm(&[(600, 200), (600, 400), (300, 400)]),
            mm(&[(300, 400), (0, 400), (0, 200)]),
            mm(&[(0, 200), (0, 0), (300, 0)]),
        ])
    );
    confere_area(&fora, &r);
}

#[test]
fn octogono_tem_quatro_cantos_de_100_mm() {
    // Cada canto: triângulo de 100 × 100 / 2 = 5 000 mm².
    let fora = [
        (100, 0),
        (500, 0),
        (600, 100),
        (600, 300),
        (500, 400),
        (100, 400),
        (0, 300),
        (0, 100),
    ];
    let r = recortes_mm(&fora).expect("octogono");
    assert_eq!(r.len(), 4);
    assert_eq!(
        conjunto(&r),
        conjunto(&[
            mm(&[(500, 0), (600, 0), (600, 100)]),
            mm(&[(600, 300), (600, 400), (500, 400)]),
            mm(&[(100, 400), (0, 400), (0, 300)]),
            mm(&[(0, 100), (0, 0), (100, 0)]),
        ])
    );
    confere_area(&fora, &r);
}

#[test]
fn sentido_horario_da_o_mesmo_recorte() {
    let mut horario = l_mm();
    horario.reverse();
    let r = recortes_mm(&horario).expect("horário");
    assert_eq!(conjunto(&r), conjunto(&sobra_do_l()));
    assert!(area2(&r[0]) > 0, "sai anti-horário");
}

#[test]
fn comecar_em_outro_ponto_da_o_mesmo_conjunto() {
    let mut girado = l_mm();
    girado.rotate_left(2);
    let r = recortes_mm(&girado).expect("girado");
    assert_eq!(conjunto(&r), conjunto(&sobra_do_l()));
}

#[test]
fn ponto_na_reta_dos_vizinhos_sai() {
    // (600,100) está sobre o lado de (600,0) a (600,250): não muda a sobra.
    let mut com_ponto = l_mm();
    com_ponto.insert(2, (600, 100));
    let r = recortes_mm(&com_ponto).expect("com ponto na reta");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].len(), 4);
    assert_eq!(conjunto(&r), conjunto(&sobra_do_l()));
}

#[test]
fn ponto_a_15_micrometros_do_lado_encosta_e_a_30_nao() {
    // Com (15, 0): encosta em (0, 0), e a peça vira o retângulo: sem recorte.
    let encosta = [[15, 0], [C, 0], [C, L], [0, L]];
    assert_eq!(recortes_da_placa(C, L, &encosta, &[]), Some(vec![]));
    // Com (30, 0): não encosta. Sobra (0,400) (0,0) (30,0): 30 µm × 400 mm / 2 = 6 000 000 µm².
    let nao_encosta = [[30, 0], [C, 0], [C, L], [0, L]];
    let r = recortes_da_placa(C, L, &nao_encosta, &[]).expect("30 µm");
    assert_eq!(r, vec![vec![[0, L], [0, 0], [30, 0]]]);
    assert_eq!(area2(&r[0]), 12_000_000);
}

#[test]
fn furo_que_toca_a_beira_da_none() {
    let furo = mm(&[(0, 100), (100, 100), (100, 200), (0, 200)]);
    let r = recortes_da_placa(
        C,
        L,
        &mm(&[(0, 0), (600, 0), (600, 400), (0, 400)]),
        &[furo],
    );
    assert_eq!(r, None);
}

#[test]
fn furo_que_toca_o_de_fora_da_none() {
    let furo = mm(&[(600, 100), (300, 100), (300, 200)]);
    let r = recortes_da_placa(
        C,
        L,
        &mm(&[(0, 0), (600, 0), (600, 400), (0, 400)]),
        &[furo],
    );
    assert_eq!(r, None);
}

#[test]
fn furo_fora_do_contorno_da_none() {
    // Na região do entalhe do L: fora da peça.
    let furo = mm(&[(450, 300), (550, 300), (550, 350), (450, 350)]);
    let r = recortada_com_furo(&l_mm(), vec![furo]);
    assert_eq!(r, None);
}

#[test]
fn furo_dentro_de_outro_furo_da_none() {
    let grande = mm(&[(100, 100), (500, 100), (500, 300), (100, 300)]);
    let pequeno = mm(&[(200, 200), (300, 200), (300, 250), (200, 250)]);
    let r = recortada_com_furo(
        &[(0, 0), (600, 0), (600, 400), (0, 400)],
        vec![grande, pequeno],
    );
    assert_eq!(r, None);
}

#[test]
fn contorno_que_nao_toca_os_quatro_lados_da_none() {
    // Triângulo que não encosta no lado de cima: sem o retângulo que o envolve.
    let r = recortes_mm(&[(0, 0), (600, 0), (300, 300)]);
    assert_eq!(r, None);
}

#[test]
fn contorno_em_8_da_none() {
    // Dois laços que se cruzam: a área de fora tem sinal, e uma sobra sairia com área negativa.
    let r = recortes_mm(&[(0, 0), (600, 400), (600, 0), (0, 300), (0, 400)]);
    assert_eq!(r, None);
}

/// Os recortes de um L de 600 × 400 mm com os furos dados (mm).
fn recortada_com_furo(fora: &[(i64, i64)], furos: Vec<Vec<PontoUm>>) -> Option<Vec<Vec<PontoUm>>> {
    recortes_da_placa(C, L, &mm(fora), &furos)
}
