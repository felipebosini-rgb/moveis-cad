//! Testes do espelhamento da vista 2D do corte 3D (plano do corte ajustável, seção 8). Com corte em pé ou
//! inclinado, a direita do desenho é `normal × Z` (a direita de quem está do lado retirado) e o desenho não sai
//! espelhado. Com corte deitado, sai como antes. As coordenadas são em mm, como sai o desenho (x para a direita,
//! y para cima no papel).

use vista_corte::{CAMADA_VISTA, MalhaCorte, OpcoesCorte, Plano, VistaDeCorte, gerar_vista_corte};

/// Tolerância do roteiro: escala x 0,05 mm (no papel), com a escala padrão 1:50, são 2,5 mm do modelo.
const TOL: f64 = 50.0 * 0.05;

/// Uma caixa alinhada aos eixos, com triângulos e arestas como a `caixa_orientada` da vista 3D.
fn caixa(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> MalhaCorte {
    MalhaCorte {
        posicoes: vec![
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
        ],
        triangulos: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ],
        arestas: vec![
            [0, 1],
            [1, 2],
            [2, 3],
            [3, 0],
            [4, 5],
            [5, 6],
            [6, 7],
            [7, 4],
            [0, 4],
            [1, 5],
            [2, 6],
            [3, 7],
        ],
    }
}

fn opcoes(beyond: bool) -> OpcoesCorte {
    OpcoesCorte {
        beyond,
        ..OpcoesCorte::default()
    }
}

fn gerar(malhas: &[MalhaCorte], plano: &Plano, beyond: bool) -> VistaDeCorte {
    gerar_vista_corte(malhas, plano, &opcoes(beyond)).expect("a vista deveria sair")
}

/// As linhas de uma camada, como pares de pontos (mm do projeto).
fn linhas(v: &VistaDeCorte, camada: &str) -> Vec<[[f64; 2]; 2]> {
    v.vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            modelo::Forma2D::Linha(l) => Some([[l.inicio.x, l.inicio.y], [l.fim.x, l.fim.y]]),
            _ => None,
        })
        .collect()
}

/// Os intervalos de x e de y (mm) de um conjunto de linhas: `((x0, x1), (y0, y1))`.
fn limites(ls: &[[[f64; 2]; 2]]) -> ((f64, f64), (f64, f64)) {
    let pts: Vec<[f64; 2]> = ls.iter().flat_map(|l| [l[0], l[1]]).collect();
    let f = |i: usize, g: fn(f64, f64) -> f64, ini: f64| pts.iter().map(|p| p[i]).fold(ini, g);
    (
        (
            f(0, f64::min, f64::INFINITY),
            f(0, f64::max, f64::NEG_INFINITY),
        ),
        (
            f(1, f64::min, f64::INFINITY),
            f(1, f64::max, f64::NEG_INFINITY),
        ),
    )
}

/// A peça assimétrica: a base (x 0..1000, y 0..1000, z 0..200) e a torre no canto x = 0, y = 0 (x 0..200,
/// y 0..200, z 200..1000). Sem simetria, o espelho aparece.
fn peca() -> [MalhaCorte; 2] {
    [
        caixa(0.0, 1000.0, 0.0, 1000.0, 0.0, 200.0),
        caixa(0.0, 200.0, 0.0, 200.0, 200.0, 1000.0),
    ]
}

/// Plano com a normal dada, passando a 5000 mm do centro da peça no sentido contrário da normal: a peça inteira
/// fica do lado da normal, e nada é retirado.
fn plano_para(normal: [f64; 3]) -> Plano {
    const CENTRO: [f64; 3] = [500.0, 500.0, 500.0];
    let ponto = [
        CENTRO[0] - 5000.0 * normal[0],
        CENTRO[1] - 5000.0 * normal[1],
        CENTRO[2] - 5000.0 * normal[2],
    ];
    Plano::novo(normal, ponto).expect("plano válido")
}

/// Corte em pé (normal horizontal, Z para cima): a torre e a base saem nos intervalos de x dados (mm). A torre são
/// os traços com algum ponto acima de y = 300 no papel (a base vai só até z = 200); a base são os traços com
/// todos os pontos até y = 300.
fn confere_em_pe(normal: [f64; 3], torre: (f64, f64), base: (f64, f64)) {
    let v = gerar(&peca(), &plano_para(normal), false);
    let ls = linhas(&v, CAMADA_VISTA);
    let alta: Vec<[[f64; 2]; 2]> = ls
        .iter()
        .copied()
        .filter(|l| l.iter().any(|p| p[1] > 300.0))
        .collect();
    let baixa: Vec<[[f64; 2]; 2]> = ls
        .iter()
        .copied()
        .filter(|l| l.iter().all(|p| p[1] <= 300.0))
        .collect();
    assert!(
        !alta.is_empty() && !baixa.is_empty(),
        "faltam traços da torre ou da base: {ls:?}"
    );
    let ((tx0, tx1), _) = limites(&alta);
    let ((bx0, bx1), _) = limites(&baixa);
    assert!(
        (tx0 - torre.0).abs() <= TOL && (tx1 - torre.1).abs() <= TOL,
        "torre em x {tx0}..{tx1}, esperado {}..{}",
        torre.0,
        torre.1
    );
    assert!(
        (bx0 - base.0).abs() <= TOL && (bx1 - base.1).abs() <= TOL,
        "base em x {bx0}..{bx1}, esperado {}..{}",
        base.0,
        base.1
    );
}

/// Corte inclinado: o desenho inteiro cabe no intervalo de x dado (mm). Não se compara y: com a inclinação ele
/// mistura y e z.
fn confere_inclinado(normal: [f64; 3], x: (f64, f64)) {
    let v = gerar(&peca(), &plano_para(normal), false);
    let ls = linhas(&v, CAMADA_VISTA);
    assert!(!ls.is_empty(), "a vista saiu sem traços");
    let ((x0, x1), _) = limites(&ls);
    assert!(
        (x0 - x.0).abs() <= TOL && (x1 - x.1).abs() <= TOL,
        "desenho em x {x0}..{x1}, esperado {}..{}",
        x.0,
        x.1
    );
}

/// Corte deitado (planta): o desenho sai em x 0..1000 e y 0..1000, como sempre.
fn confere_deitado(normal: [f64; 3]) {
    let v = gerar(&peca(), &plano_para(normal), false);
    let ls = linhas(&v, CAMADA_VISTA);
    assert!(!ls.is_empty(), "a planta saiu sem traços");
    let ((x0, x1), (y0, y1)) = limites(&ls);
    assert!(
        x0.abs() <= TOL && (x1 - 1000.0).abs() <= TOL,
        "planta em x {x0}..{x1}, esperado 0..1000"
    );
    assert!(
        y0.abs() <= TOL && (y1 - 1000.0).abs() <= TOL,
        "planta em y {y0}..{y1}, esperado 0..1000"
    );
}

#[test]
fn em_pe_normal_mais_y_sai_sem_espelho() {
    confere_em_pe([0.0, 1.0, 0.0], (0.0, 200.0), (0.0, 1000.0));
}

#[test]
fn em_pe_normal_menos_y_sai_sem_espelho() {
    confere_em_pe([0.0, -1.0, 0.0], (-200.0, 0.0), (-1000.0, 0.0));
}

#[test]
fn em_pe_normal_menos_x_sai_sem_espelho() {
    confere_em_pe([-1.0, 0.0, 0.0], (0.0, 200.0), (0.0, 1000.0));
}

#[test]
fn em_pe_normal_mais_x_sai_sem_espelho() {
    confere_em_pe([1.0, 0.0, 0.0], (-200.0, 0.0), (-1000.0, 0.0));
}

#[test]
fn inclinado_30_graus_para_a_frente_sai_sem_espelho() {
    confere_inclinado([0.0, 0.5, -0.8660254], (0.0, 1000.0));
}

#[test]
fn inclinado_30_graus_para_o_oposto_sai_sem_espelho() {
    confere_inclinado([0.0, -0.5, 0.8660254], (-1000.0, 0.0));
}

#[test]
fn giro_180_inclinado_45_graus_sai_sem_espelho() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    confere_inclinado([0.0, -s, -s], (-1000.0, 0.0));
}

#[test]
fn deitado_normal_para_baixo_sai_como_antes() {
    confere_deitado([0.0, 0.0, -1.0]);
}

#[test]
fn deitado_normal_para_cima_sai_como_antes() {
    confere_deitado([0.0, 0.0, 1.0]);
}
