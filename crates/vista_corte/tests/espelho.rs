//! Testes do espelhamento da vista 2D do corte 3D (plano do corte ajustável, seção 8). Com corte em pé ou
//! inclinado, a direita do desenho é `normal × Z` (a direita de quem está do lado retirado) e o desenho não sai
//! espelhado. Com corte deitado, sai como antes. As coordenadas são em mm, como sai o desenho (x para a direita,
//! y para cima no papel).

use vista_corte::{
    CAMADA_CORTADO, CAMADA_OCULTA, CAMADA_VISTA, MalhaCorte, OpcoesCorte, Plano, VistaDeCorte,
    gerar_vista_corte,
};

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

/// Os traços visíveis e os tapados (com `beyond`): a peça inteira, como ela aparece no papel.
fn todos_os_tracos(v: &VistaDeCorte) -> Vec<[[f64; 2]; 2]> {
    let mut ls = linhas(v, CAMADA_VISTA);
    ls.extend(linhas(v, CAMADA_OCULTA));
    ls
}

/// `true` se algum ponto de algum traço cai em `(x, y)` (mm no papel), dentro da tolerância.
fn tem_ponto_perto(ls: &[[[f64; 2]; 2]], x: f64, y: f64) -> bool {
    ls.iter()
        .flatten()
        .any(|p| (p[0] - x).abs() <= TOL && (p[1] - y).abs() <= TOL)
}

/// Corte inclinado: o desenho inteiro cabe no intervalo de x dado (mm). Não se compara y: com a inclinação ele
/// mistura y e z.
fn confere_inclinado(normal: [f64; 3], x: (f64, f64)) {
    let v = gerar(&peca(), &plano_para(normal), true);
    let ls = todos_os_tracos(&v);
    assert!(!ls.is_empty(), "a vista saiu sem traços");
    let ((x0, x1), _) = limites(&ls);
    assert!(
        (x0 - x.0).abs() <= TOL && (x1 - x.1).abs() <= TOL,
        "desenho em x {x0}..{x1}, esperado {}..{}",
        x.0,
        x.1
    );
}

/// Corte inclinado de 30° para a frente: a torre fica acima da base (Z para cima). Com a normal `(0, 0.5, -0.866)`,
/// a direita é +X e a vertical do papel é `0,866·y + 0,5·z`. O canto da torre no topo (x 0, y 0, z 1000) sai em
/// (0, 500) e o do contato com a base (z 200) sai em (0, 100): o topo fica mais alto no papel.
#[test]
fn inclinado_30_graus_torre_fica_acima_da_base() {
    let v = gerar(&peca(), &plano_para([0.0, 0.5, -0.866_025_4]), true);
    let ls = todos_os_tracos(&v);
    assert!(
        tem_ponto_perto(&ls, 0.0, 500.0),
        "o topo da torre deveria sair em (0, 500)"
    );
    assert!(
        tem_ponto_perto(&ls, 0.0, 100.0),
        "o contato da torre com a base deveria sair em (0, 100)"
    );
}

/// Corte deitado (planta): o desenho sai em x 0..1000 e y 0..1000, como sempre. A torre fica no canto (x 0..200,
/// y 0..200): os traços que cabem nesse quadrado têm de cobri-lo.
fn confere_deitado(normal: [f64; 3]) {
    let v = gerar(&peca(), &plano_para(normal), true);
    let ls = todos_os_tracos(&v);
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
    let torre: Vec<[[f64; 2]; 2]> = ls
        .iter()
        .copied()
        .filter(|l| l.iter().all(|p| p[0] <= 200.0 + TOL && p[1] <= 200.0 + TOL))
        .collect();
    assert!(!torre.is_empty(), "nenhum traço no quadrado da torre");
    let ((tx0, tx1), (ty0, ty1)) = limites(&torre);
    assert!(
        tx0.abs() <= TOL
            && (tx1 - 200.0).abs() <= TOL
            && ty0.abs() <= TOL
            && (ty1 - 200.0).abs() <= TOL,
        "torre na planta em x {tx0}..{tx1}, y {ty0}..{ty1}, esperado 0..200 nos dois"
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

/// As tampas da vista: cada hachura é uma região cortada (a base e a torre), e cada contorno é uma lista de vértices.
fn hachuras(v: &VistaDeCorte) -> Vec<&modelo::Hachura> {
    v.vista
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            modelo::Forma2D::Hachura(h) => Some(h),
            _ => None,
        })
        .collect()
}

/// Os lados (pares de vértices, fechando cada contorno) de uma tampa, em mm do papel.
fn segmentos_de(h: &modelo::Hachura) -> Vec<[[f64; 2]; 2]> {
    h.contornos
        .iter()
        .flat_map(|c| {
            let vs = &c.vertices;
            vs.iter()
                .zip(vs.iter().cycle().skip(1))
                .map(|(a, b)| [[a.x, a.y], [b.x, b.y]])
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Os lados de todas as tampas da vista.
fn segmentos_das_tampas(v: &VistaDeCorte) -> Vec<[[f64; 2]; 2]> {
    hachuras(v).iter().flat_map(|h| segmentos_de(h)).collect()
}

/// Corte em pé ou inclinado que atravessa a peça (com `beyond`). Nenhum ponto de nenhuma camada passa de x = 0. A
/// torre (traços com algum ponto acima de y = 300 no papel) e a base (o resto) saem nos intervalos de x dados (mm)
/// no contorno cortado e nas tampas, que são obrigatórios. A vista visível e a tapada só entram em conta se tiverem
/// traços: a tampa tira o que fica atrás dela, então a visível pode sair vazia ou parcial.
fn confere_camadas_em_pe(v: &VistaDeCorte, torre: (f64, f64), base: (f64, f64)) {
    let camadas = [
        ("CORTE-CORTADO", linhas(v, CAMADA_CORTADO), true),
        ("tampa", segmentos_das_tampas(v), true),
        ("CORTE-VISTA", linhas(v, CAMADA_VISTA), false),
        ("CORTE-OCULTA", linhas(v, CAMADA_OCULTA), false),
    ];
    for (nome, ls, obrigatoria) in camadas {
        if ls.is_empty() {
            assert!(!obrigatoria, "{nome} saiu vazia");
            continue;
        }
        let ((_, x1), _) = limites(&ls);
        assert!(x1 <= TOL, "{nome} com x positivo: {x1}");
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
        if obrigatoria {
            assert!(
                !alta.is_empty() && !baixa.is_empty(),
                "{nome}: falta a torre ou a base"
            );
        }
        if !alta.is_empty() {
            let ((tx0, tx1), _) = limites(&alta);
            assert!(
                (tx0 - torre.0).abs() <= TOL && (tx1 - torre.1).abs() <= TOL,
                "{nome}: torre em x {tx0}..{tx1}, esperado {}..{}",
                torre.0,
                torre.1
            );
        }
        if !baixa.is_empty() {
            let ((bx0, bx1), _) = limites(&baixa);
            assert!(
                (bx0 - base.0).abs() <= TOL && (bx1 - base.1).abs() <= TOL,
                "{nome}: base em x {bx0}..{bx1}, esperado {}..{}",
                base.0,
                base.1
            );
        }
    }
}

/// Corte em y (normal `(0, -1, 0)`, direita -X) que fica y <= 100 e atravessa a base e a torre: cada uma é cortada
/// e sai com a tampa. Nada passa de x = 0.
#[test]
fn corte_em_pe_que_atravessa_a_peca_sai_sem_espelho() {
    let plano = Plano::novo([0.0, -1.0, 0.0], [500.0, 100.0, 500.0]).expect("plano válido");
    let v = gerar(&peca(), &plano, true);
    assert_eq!(hachuras(&v).len(), 2, "uma tampa por peça cortada");
    confere_camadas_em_pe(&v, (-200.0, 0.0), (-1000.0, 0.0));
}

/// Corte inclinado (normal `(0, -0.5, 0.866)`, direita -X) que passa por (0, 300, 300) e atravessa as duas peças. A
/// base e a torre saem cada uma com a sua tampa: a da base em x -1000..0 e a da torre em x -200..0.
#[test]
fn corte_inclinado_que_atravessa_as_duas_pecas_sai_sem_espelho() {
    let plano = Plano::novo([0.0, -0.5, 0.866_025_4], [0.0, 300.0, 300.0]).expect("plano válido");
    let v = gerar(&peca(), &plano, true);
    let tampas = hachuras(&v);
    assert_eq!(tampas.len(), 2, "uma tampa por peça cortada");
    let intervalos: Vec<(f64, f64)> = tampas.iter().map(|h| limites(&segmentos_de(h)).0).collect();
    for (x0, x1) in &intervalos {
        assert!(*x1 <= TOL, "tampa com x positivo: {x1}");
        assert!(*x0 < *x1, "tampa degenerada em x {x0}..{x1}");
    }
    let perto =
        |i: &(f64, f64), e: (f64, f64)| (i.0 - e.0).abs() <= TOL && (i.1 - e.1).abs() <= TOL;
    assert!(
        intervalos.iter().any(|i| perto(i, (-1000.0, 0.0))),
        "nenhuma tampa em x -1000..0: {intervalos:?}"
    );
    assert!(
        intervalos.iter().any(|i| perto(i, (-200.0, 0.0))),
        "nenhuma tampa em x -200..0: {intervalos:?}"
    );
    // O contorno cortado vai de -1000 (a base) até 0. A vista visível só tem o que a tampa não cobre, então não se
    // compara o começo dela: só que não passa de x = 0.
    let cortado = linhas(&v, CAMADA_CORTADO);
    assert!(!cortado.is_empty(), "o contorno cortado saiu vazio");
    let ((cx0, cx1), _) = limites(&cortado);
    assert!(cx1 <= TOL, "contorno cortado com x positivo: {cx1}");
    assert!(
        (cx0 + 1000.0).abs() <= TOL,
        "contorno cortado começa em x {cx0}, esperado -1000"
    );
    let visivel = linhas(&v, CAMADA_VISTA);
    for l in &visivel {
        assert!(
            l.iter().all(|p| p[0] <= TOL),
            "traço visível com x positivo: {l:?}"
        );
    }
}
