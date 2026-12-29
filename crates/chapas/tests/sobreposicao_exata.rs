//! CH003 pela forma exata do recorte, não pela caixa que o envolve.
//!
//! O caso de origem é a peça redonda na fresa: um tampo de 800 mm com um recorte por canto (o
//! canto e o arco do disco de Ø 800 mm). A caixa de cada canto cobria um quarto do tampo e dava
//! CH003 falso em qualquer furo. Os outros casos cobrem forma (losango, L), tangência, rebaixo,
//! a ordem dos pontos do contorno e o centro dentro do recorte.

mod verificacao;

use chapas::verificacao::{Achado, Codigo};
use modelo::*;
use verificacao::*;

/// Ponto em milímetros.
fn ponto(x: f64, y: f64) -> Ponto2 {
    Ponto2::novo(mm(x), mm(y))
}

fn recorte(pontos: &[(f64, f64)]) -> Usinagem {
    Usinagem::Recorte {
        contorno: pontos.iter().map(|&(x, y)| ponto(x, y)).collect(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

fn rebaixo(pontos: &[(f64, f64)], profundidade: f64) -> Usinagem {
    Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: pontos.iter().map(|&(x, y)| ponto(x, y)).collect(),
        profundidade: mm(profundidade),
        origem: OrigemUsinagem::Manual,
    }
}

/// Verifica um tampo de 800 × 800 mm com as usinagens dadas e devolve os achados.
fn tampo_com(usinagens: Vec<Usinagem>) -> Vec<Achado> {
    let mut c = Cenario::armario();
    let t = c.chapa(TAMPO);
    t.comprimento = mm(800.0);
    t.largura = mm(800.0);
    t.usinagens = usinagens;
    c.verificar()
}

/// Pontos do arco do disco de Ø 800 mm (centro (400, 400), raio 400), de `de` a `ate` graus, de
/// 1 em 1 grau. A corda de 1 grau fica a menos de 0,02 mm do arco.
fn arco(de: i32, ate: i32) -> Vec<(f64, f64)> {
    let passo = if ate >= de { 1 } else { -1 };
    let mut pontos = Vec::new();
    let mut g = de;
    loop {
        let r = f64::from(g).to_radians();
        pontos.push((400.0 + 400.0 * r.cos(), 400.0 + 400.0 * r.sin()));
        if g == ate {
            break;
        }
        g += passo;
    }
    pontos
}

/// Recorte de canto: o canto e o arco do disco entre as duas bordas que ele junta.
fn canto(c: (f64, f64), arco: Vec<(f64, f64)>) -> Usinagem {
    let mut pontos = vec![c];
    pontos.extend(arco);
    recorte(&pontos)
}

/// Os quatro recortes de canto da peça redonda.
fn cantos_do_disco() -> Vec<Usinagem> {
    vec![
        canto((0.0, 0.0), arco(270, 180)),
        canto((800.0, 0.0), arco(270, 360)),
        canto((800.0, 800.0), arco(0, 90)),
        canto((0.0, 800.0), arco(90, 180)),
    ]
}

/// Furo de face na diagonal do canto (0, 0), com o centro a `distancia` mm do centro do disco.
fn furo_na_diagonal(distancia: f64, diametro: f64) -> Usinagem {
    let off = 400.0 - distancia / 2f64.sqrt();
    furo(Face::Principal, off, off, diametro, 8.0)
}

/// L de 800 mm: o vazio é o quadrante de cima à direita (x > 400 e y > 400).
fn em_l() -> Usinagem {
    recorte(&[
        (0.0, 0.0),
        (800.0, 0.0),
        (800.0, 400.0),
        (400.0, 400.0),
        (400.0, 800.0),
        (0.0, 800.0),
    ])
}

#[test]
fn tampo_redondo_com_furo_de_35_no_centro_nao_acusa() {
    let mut usinagens = cantos_do_disco();
    usinagens.push(furo(Face::Principal, 400.0, 400.0, 35.0, 8.0));
    nao_dispara(&tampo_com(usinagens), Codigo::UsinagensSobrepostas);
}

#[test]
fn furo_de_35_a_380_do_centro_no_tampo_redondo_nao_acusa_e_a_390_acusa() {
    let com_furo = |distancia: f64| {
        let mut usinagens = cantos_do_disco();
        usinagens.push(furo_na_diagonal(distancia, 35.0));
        tampo_com(usinagens)
    };
    // Centro a 380 mm, raio 17,5: 397,5 < 400 (o arco). A 390: 407,5 > 400, invade o canto.
    nao_dispara(&com_furo(380.0), Codigo::UsinagensSobrepostas);
    let achados = com_furo(390.0);
    dispara(&achados, Codigo::UsinagensSobrepostas, &[chapa(TAMPO)]);
}

#[test]
fn dois_cantos_do_disco_so_se_encostam_e_nao_acusam() {
    nao_dispara(&tampo_com(cantos_do_disco()), Codigo::UsinagensSobrepostas);
}

#[test]
fn furo_de_borda_8_por_30_no_meio_da_borda_acusa_os_dois_cantos() {
    // Entra pela borda y = 0 em x = 400, z = 7,5 (no meio da espessura), 30 mm para dentro.
    // Os cantos (0, 0) e (800, 0) chegam ao ponto (400, 0) e a sombra do furo entra nos dois.
    let mut usinagens = cantos_do_disco();
    usinagens.push(furo(Face::C1, 400.0, 7.5, 8.0, 30.0));
    let achados = tampo_com(usinagens);
    dispara(&achados, Codigo::UsinagensSobrepostas, &[chapa(TAMPO)]);
}

#[test]
fn losango_com_furo_no_canto_da_caixa_nao_acusa_e_no_meio_acusa() {
    let losango = || recorte(&[(400.0, 0.0), (800.0, 400.0), (400.0, 800.0), (0.0, 400.0)]);
    // (60, 60) está no canto da caixa, fora do losango (|x − 400| + |y − 400| = 680 > 400).
    let no_canto = vec![losango(), furo(Face::Principal, 60.0, 60.0, 20.0, 8.0)];
    nao_dispara(&tampo_com(no_canto), Codigo::UsinagensSobrepostas);
    let no_meio = vec![losango(), furo(Face::Principal, 400.0, 400.0, 20.0, 8.0)];
    dispara(
        &tampo_com(no_meio),
        Codigo::UsinagensSobrepostas,
        &[chapa(TAMPO)],
    );
}

#[test]
fn recorte_em_l_com_furo_no_vazio_nao_acusa_e_no_corpo_acusa() {
    let no_vazio = vec![em_l(), furo(Face::Principal, 600.0, 600.0, 35.0, 8.0)];
    nao_dispara(&tampo_com(no_vazio), Codigo::UsinagensSobrepostas);
    let no_corpo = vec![em_l(), furo(Face::Principal, 200.0, 600.0, 35.0, 8.0)];
    dispara(
        &tampo_com(no_corpo),
        Codigo::UsinagensSobrepostas,
        &[chapa(TAMPO)],
    );
}

#[test]
fn furo_tangente_pelo_vazio_do_l_nao_acusa_e_um_passo_para_dentro_acusa() {
    // Borda do L em x = 400 (y de 400 a 800). Furo Ø35 com centro em x = 417,5: encosta por fora.
    let tangente = vec![em_l(), furo(Face::Principal, 417.5, 600.0, 35.0, 8.0)];
    nao_dispara(&tampo_com(tangente), Codigo::UsinagensSobrepostas);
    // Centro em x = 416,5: a parede esquerda do furo vai até x = 399, dentro do corpo do L.
    let entra = vec![em_l(), furo(Face::Principal, 416.5, 600.0, 35.0, 8.0)];
    dispara(
        &tampo_com(entra),
        Codigo::UsinagensSobrepostas,
        &[chapa(TAMPO)],
    );
}

#[test]
fn recorte_horario_e_anti_horario_dao_o_mesmo_resultado() {
    let anti = vec![
        (0.0, 0.0),
        (800.0, 0.0),
        (800.0, 400.0),
        (400.0, 400.0),
        (400.0, 800.0),
        (0.0, 800.0),
    ];
    let horario: Vec<(f64, f64)> = anti.iter().rev().copied().collect();
    for pontos in [&anti, &horario] {
        let no_vazio = vec![
            recorte(pontos),
            furo(Face::Principal, 600.0, 600.0, 35.0, 8.0),
        ];
        nao_dispara(&tampo_com(no_vazio), Codigo::UsinagensSobrepostas);
        let no_corpo = vec![
            recorte(pontos),
            furo(Face::Principal, 200.0, 600.0, 35.0, 8.0),
        ];
        dispara(
            &tampo_com(no_corpo),
            Codigo::UsinagensSobrepostas,
            &[chapa(TAMPO)],
        );
    }
}

#[test]
fn recorte_interno_com_a_caixa_sobre_o_canto_do_disco_nao_acusa() {
    // Triângulo dentro do disco: a caixa dele cruza a caixa do canto (0, 0), mas o triângulo
    // fica longe do arco e não toca o canto.
    let mut usinagens = cantos_do_disco();
    usinagens.push(recorte(&[(200.0, 200.0), (300.0, 200.0), (200.0, 300.0)]));
    nao_dispara(&tampo_com(usinagens), Codigo::UsinagensSobrepostas);
}

#[test]
fn furo_dentro_de_recorte_grande_acusa_pelo_centro_dentro() {
    // Triângulo de catetos de 800 mm: o furo Ø35 em (100, 100) está dentro, a mais de 17,5 mm
    // de cada aresta. Só o teste de centro dentro acusa.
    let triangulo = recorte(&[(0.0, 0.0), (800.0, 0.0), (0.0, 800.0)]);
    let usinagens = vec![triangulo, furo(Face::Principal, 100.0, 100.0, 35.0, 8.0)];
    dispara(
        &tampo_com(usinagens),
        Codigo::UsinagensSobrepostas,
        &[chapa(TAMPO)],
    );
}

#[test]
fn dois_recortes_que_se_cruzam_acusam() {
    let quadrado = recorte(&[
        (100.0, 100.0),
        (300.0, 100.0),
        (300.0, 300.0),
        (100.0, 300.0),
    ]);
    let usinagens = vec![em_l(), quadrado];
    dispara(
        &tampo_com(usinagens),
        Codigo::UsinagensSobrepostas,
        &[chapa(TAMPO)],
    );
}

#[test]
fn coordenadas_no_limite_da_medida_nao_estouram() {
    // L é o maior valor da `Medida` em milímetros: 2^31 − 1 µm. O furo tem diâmetro L e centro
    // (−L/4, L/4), a L/(2·√2) ≈ 0,354·L da diagonal y = x, menos que o raio 0,5·L: ele cruza o
    // triângulo. Na aresta de baixo, (−L, −L)–(L, −L), em µm: ab = (2^32, 0), ac = (3L/4, 5L/4),
    // a projeção cai no meio e cr = 2,5·L²; 4·cr² = 25·L⁴ ≈ 25·2^124 > 2^127 (i128). A conta
    // tem de responder "sobrepõe", sem pânico.
    let l = 2_147_483.647;
    let triangulo = recorte(&[(-l, -l), (l, -l), (l, l)]);
    let furo_de_face = furo(Face::Principal, -l / 4.0, l / 4.0, l, 8.0);
    dispara(
        &tampo_com(vec![triangulo, furo_de_face]),
        Codigo::UsinagensSobrepostas,
        &[chapa(TAMPO)],
    );
}

#[test]
fn rebaixo_na_concavidade_do_l_nao_acusa_e_no_corpo_acusa() {
    let na_concavidade = rebaixo(
        &[
            (450.0, 450.0),
            (750.0, 450.0),
            (750.0, 750.0),
            (450.0, 750.0),
        ],
        5.0,
    );
    nao_dispara(
        &tampo_com(vec![em_l(), na_concavidade]),
        Codigo::UsinagensSobrepostas,
    );
    let no_corpo = rebaixo(
        &[
            (300.0, 300.0),
            (500.0, 300.0),
            (500.0, 500.0),
            (300.0, 500.0),
        ],
        5.0,
    );
    dispara(
        &tampo_com(vec![em_l(), no_corpo]),
        Codigo::UsinagensSobrepostas,
        &[chapa(TAMPO)],
    );
}
