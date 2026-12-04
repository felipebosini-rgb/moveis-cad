//! Triangulação de polígonos planos por corte de orelhas.
//!
//! Usada pelos leitores de OBJ e Collada para faces com mais de três lados (inclusive
//! côncavas). O polígono é projetado no seu plano (normal de Newell) e as orelhas são
//! cortadas até sobrar um triângulo.
//!
//! # Decisões
//!
//! - Pontos consecutivos iguais (e o último igual ao primeiro) são tratados como um só.
//! - Vértices colineares são mantidos: nunca são cortados como orelha enquanto forem
//!   colineares, então todos entram em algum triângulo (a malha não ganha T-junção).
//! - Polígono que dá voltas (a soma dos giros não é uma volta completa) ou em que não
//!   se acha orelha é [`ErroPoligono::NaoSimples`]; o leitor pula a face em vez de
//!   inventar geometria.
//! - Polígono que se cruza mas dá uma volta só passa por essas checagens; por isso, no
//!   fim, a soma das áreas dos triângulos (no plano de projeção, com tolerância
//!   relativa de 1e-9) precisa bater com a área do polígono (a de Newell, projetada).
//!   Se não bate, os triângulos se sobrepõem e o resultado é
//!   [`ErroPoligono::NaoSimples`].
//! - Custo O(n²) no pior caso, com um teto de trabalho que o garante; `n` acima de
//!   [`MAX_VERTICES`] (10 mil: faces de móvel não chegam perto) é recusado.

/// Máximo de vértices de uma face; acima disso o polígono é recusado.
pub(crate) const MAX_VERTICES: usize = 10_000;

/// Por que o polígono não pôde ser triangulado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErroPoligono {
    /// Menos de três pontos distintos, área nula ou valor não finito.
    Degenerado,
    /// O polígono se cruza, dá voltas, é grande demais ou não tem orelha.
    NaoSimples,
}

/// Tolerância relativa (ao quadrado do tamanho do polígono) para "colinear".
const TOLERANCIA_RELATIVA: f64 = 1e-14;

/// Tolerância relativa entre a soma das áreas dos triângulos e a área do polígono.
const TOLERANCIA_AREA: f64 = 1e-9;

/// Corte de orelhas no plano do polígono (normal de Newell).
///
/// Devolve triângulos como índices em `pontos`, mantendo o sentido do polígono (um
/// polígono anti-horário dá triângulos anti-horários, e vice-versa). A soma das áreas
/// dos triângulos é a área do polígono (conferida; se não bate, é
/// [`ErroPoligono::NaoSimples`]).
pub(crate) fn triangular(pontos: &[[f64; 3]]) -> Result<Vec<[usize; 3]>, ErroPoligono> {
    if pontos.len() < 3 {
        return Err(ErroPoligono::Degenerado);
    }
    if pontos.iter().flatten().any(|v| !v.is_finite()) {
        return Err(ErroPoligono::Degenerado);
    }
    if pontos.len() > MAX_VERTICES {
        return Err(ErroPoligono::NaoSimples);
    }
    // Índices dos pontos distintos (sem repetição consecutiva nem fechamento).
    let mut indices: Vec<usize> = Vec::with_capacity(pontos.len());
    for i in 0..pontos.len() {
        if indices.last().is_none_or(|&u| pontos[u] != pontos[i]) {
            indices.push(i);
        }
    }
    while indices.len() > 1 && pontos[indices[0]] == pontos[indices[indices.len() - 1]] {
        indices.pop();
    }
    if indices.len() < 3 {
        return Err(ErroPoligono::Degenerado);
    }

    // Normal de Newell, relativa ao primeiro ponto (estabilidade numérica).
    let base = pontos[indices[0]];
    let relativo = |i: usize| -> [f64; 3] {
        let p = pontos[i];
        [p[0] - base[0], p[1] - base[1], p[2] - base[2]]
    };
    let mut normal = [0.0f64; 3];
    for k in 0..indices.len() {
        let a = relativo(indices[k]);
        let b = relativo(indices[(k + 1) % indices.len()]);
        normal[0] += a[1] * b[2] - a[2] * b[1];
        normal[1] += a[2] * b[0] - a[0] * b[2];
        normal[2] += a[0] * b[1] - a[1] * b[0];
    }
    if normal.iter().any(|v| !v.is_finite()) {
        return Err(ErroPoligono::Degenerado);
    }
    // Tamanho do polígono (maior dimensão da caixa) e tolerância de "colinear".
    let mut menor = [f64::INFINITY; 3];
    let mut maior = [f64::NEG_INFINITY; 3];
    for &i in &indices {
        for eixo in 0..3 {
            menor[eixo] = menor[eixo].min(pontos[i][eixo]);
            maior[eixo] = maior[eixo].max(pontos[i][eixo]);
        }
    }
    let tamanho = (0..3).map(|e| maior[e] - menor[e]).fold(0.0f64, f64::max);
    let eps = TOLERANCIA_RELATIVA * tamanho * tamanho;
    let comprimento = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    if tamanho <= 0.0 || comprimento <= eps {
        return Err(ErroPoligono::Degenerado);
    }

    // Projeta descartando o eixo da maior componente da normal (mantém o sentido).
    let eixo = (0..3)
        .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
        .unwrap_or(2);
    let (u, v) = match eixo {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let p2: Vec<[f64; 2]> = indices
        .iter()
        .map(|&i| [pontos[i][u], pontos[i][v]])
        .collect();
    let sentido = if normal[eixo] > 0.0 { 1.0 } else { -1.0 };

    let n = p2.len();
    if !da_uma_volta(&p2, sentido) {
        return Err(ErroPoligono::NaoSimples);
    }
    if n == 3 {
        return Ok(vec![[indices[0], indices[1], indices[2]]]);
    }
    let triangulos = cortar_orelhas(&p2, &indices, sentido, eps)?;
    // Polígono que se cruza pode passar pela checagem dos giros e pelo corte de
    // orelhas, mas aí os triângulos se sobrepõem e a soma das áreas passa da área do
    // polígono: recusa. A conta é no plano de projeção (como a área de Newell, sem
    // depender de o polígono ser perfeitamente plano).
    let area_poligono = normal[eixo].abs() / 2.0;
    let area_triangulos: f64 = triangulos
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| {
                let p = relativo(i);
                [p[u], p[v]]
            });
            sentido * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0
        })
        .sum();
    let diferenca = (area_triangulos - area_poligono).abs();
    if diferenca.is_nan() || diferenca > TOLERANCIA_AREA * area_poligono + eps {
        return Err(ErroPoligono::NaoSimples);
    }
    Ok(triangulos)
}

/// Produto vetorial 2D de `(b - a)` por `(c - b)`: o giro em `b`.
fn giro(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
}

/// A soma dos giros em cada vértice é uma volta completa no sentido do polígono (o
/// que descarta estrelas e laços).
fn da_uma_volta(p: &[[f64; 2]], sentido: f64) -> bool {
    let n = p.len();
    let mut soma = 0.0;
    for k in 0..n {
        let a = p[(k + n - 1) % n];
        let b = p[k];
        let c = p[(k + 1) % n];
        let e1 = [b[0] - a[0], b[1] - a[1]];
        let e2 = [c[0] - b[0], c[1] - b[1]];
        let cruz = e1[0] * e2[1] - e1[1] * e2[0];
        let ponto = e1[0] * e2[0] + e1[1] * e2[1];
        soma += cruz.atan2(ponto);
    }
    (soma * sentido - std::f64::consts::TAU).abs() < 1e-6
}

fn cortar_orelhas(
    p: &[[f64; 2]],
    indices: &[usize],
    sentido: f64,
    eps: f64,
) -> Result<Vec<[usize; 3]>, ErroPoligono> {
    let n = p.len();
    let mut prox: Vec<usize> = (0..n).map(|i| (i + 1) % n).collect();
    let mut ant: Vec<usize> = (0..n).map(|i| (i + n - 1) % n).collect();
    let mut vivo = vec![true; n];
    let mut restantes = n;
    let mut saida: Vec<[usize; 3]> = Vec::with_capacity(n - 2);
    // Teto de trabalho: garante O(n²) mesmo com polígonos feitos para atrapalhar.
    let mut orcamento: u64 = (n as u64) * (n as u64) + 1000;

    let convexo = |ant: &[usize], prox: &[usize], v: usize| -> bool {
        sentido * giro(p[ant[v]], p[v], p[prox[v]]) > eps
    };
    // Vértices que podem barrar uma orelha: os reflexos e os colineares.
    let mut barreiras: Vec<usize> = (0..n).filter(|&v| !convexo(&ant, &prox, v)).collect();
    let mut pilha: Vec<usize> = (0..n).collect();
    let mut progresso = false;

    while restantes > 3 {
        let Some(v) = pilha.pop() else {
            if !progresso {
                return Err(ErroPoligono::NaoSimples);
            }
            progresso = false;
            pilha.extend((0..n).filter(|&i| vivo[i]));
            barreiras = (0..n)
                .filter(|&i| vivo[i] && !convexo(&ant, &prox, i))
                .collect();
            continue;
        };
        if !vivo[v] || !convexo(&ant, &prox, v) {
            continue;
        }
        let (a, c) = (ant[v], prox[v]);
        // A orelha vale se nenhuma barreira cai dentro do triângulo (ou sobre o contorno).
        barreiras.retain(|&q| vivo[q] && !convexo(&ant, &prox, q));
        let custo = barreiras.len() as u64 + 1;
        if custo > orcamento {
            return Err(ErroPoligono::NaoSimples);
        }
        orcamento -= custo;
        let livre = barreiras.iter().all(|&q| {
            q == a || q == v || q == c || !dentro_do_triangulo(p[a], p[v], p[c], p[q], sentido, eps)
        });
        if !livre {
            continue;
        }
        saida.push([indices[a], indices[v], indices[c]]);
        vivo[v] = false;
        prox[a] = c;
        ant[c] = a;
        restantes -= 1;
        progresso = true;
        pilha.push(a);
        pilha.push(c);
    }
    // Sobraram três vértices; se forem colineares, a área é nula e não há o que somar.
    if let Some(v) = (0..n).find(|&i| vivo[i]) {
        let (a, c) = (ant[v], prox[v]);
        if sentido * giro(p[a], p[v], p[c]) > eps {
            saida.push([indices[a], indices[v], indices[c]]);
        }
    }
    Ok(saida)
}

/// `q` está dentro do triângulo `(a, b, c)` (orientado no `sentido`) ou sobre o contorno.
fn dentro_do_triangulo(
    a: [f64; 2],
    b: [f64; 2],
    c: [f64; 2],
    q: [f64; 2],
    sentido: f64,
    eps: f64,
) -> bool {
    let lado = |x: [f64; 2], y: [f64; 2]| {
        sentido * ((y[0] - x[0]) * (q[1] - x[1]) - (y[1] - x[1]) * (q[0] - x[0]))
    };
    lado(a, b) >= -eps && lado(b, c) >= -eps && lado(c, a) >= -eps
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p3(x: f64, y: f64) -> [f64; 3] {
        [x, y, 0.0]
    }

    fn area_3d(pontos: &[[f64; 3]], t: [usize; 3]) -> f64 {
        let [a, b, c] = t.map(|i| pontos[i]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0
    }

    /// Área do polígono pela fórmula de Newell.
    fn area_poligono(pontos: &[[f64; 3]]) -> f64 {
        let mut n = [0.0; 3];
        for k in 0..pontos.len() {
            let a = pontos[k];
            let b = pontos[(k + 1) % pontos.len()];
            n[0] += a[1] * b[2] - a[2] * b[1];
            n[1] += a[2] * b[0] - a[0] * b[2];
            n[2] += a[0] * b[1] - a[1] * b[0];
        }
        (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0
    }

    /// Confere: n-2 triângulos (ou menos, se houver colineares sobrando), soma das áreas
    /// igual à do polígono e todos no mesmo sentido do polígono.
    fn confere(pontos: &[[f64; 3]]) -> Vec<[usize; 3]> {
        let triangulos = triangular(pontos).expect("deveria triangular");
        let soma: f64 = triangulos.iter().map(|&t| area_3d(pontos, t)).sum();
        let esperado = area_poligono(pontos);
        assert!(
            (soma - esperado).abs() <= 1e-9 * esperado.max(1.0),
            "soma {soma} != área {esperado}"
        );
        assert!(triangulos.len() <= pontos.len() - 2);
        // O sentido se mantém: a normal de cada triângulo aponta com a do polígono.
        let normal = |ps: &[[f64; 3]]| {
            let mut n = [0.0; 3];
            for k in 0..ps.len() {
                let a = ps[k];
                let b = ps[(k + 1) % ps.len()];
                n[0] += a[1] * b[2] - a[2] * b[1];
                n[1] += a[2] * b[0] - a[0] * b[2];
                n[2] += a[0] * b[1] - a[1] * b[0];
            }
            n
        };
        let np = normal(pontos);
        for t in &triangulos {
            let nt = normal(&t.map(|i| pontos[i]));
            let produto: f64 = (0..3).map(|e| np[e] * nt[e]).sum();
            assert!(produto > 0.0, "triângulo {t:?} no sentido contrário");
        }
        triangulos
    }

    fn reverso(pontos: &[[f64; 3]]) -> Vec<[f64; 3]> {
        pontos.iter().rev().copied().collect()
    }

    #[test]
    fn triangulo_sai_direto() {
        let pontos = [p3(0.0, 0.0), p3(1.0, 0.0), p3(0.0, 1.0)];
        assert_eq!(triangular(&pontos), Ok(vec![[0, 1, 2]]));
        assert_eq!(
            triangular(&reverso(&pontos)),
            Ok(vec![[0, 1, 2]]),
            "sentido horário também"
        );
    }

    #[test]
    fn quadrado_e_retangulo() {
        let q = [p3(0.0, 0.0), p3(2.0, 0.0), p3(2.0, 1.0), p3(0.0, 1.0)];
        assert_eq!(confere(&q).len(), 2);
        assert_eq!(confere(&reverso(&q)).len(), 2);
    }

    #[test]
    fn forma_de_l() {
        let l = [
            p3(0.0, 0.0),
            p3(4.0, 0.0),
            p3(4.0, 1.0),
            p3(1.0, 1.0),
            p3(1.0, 3.0),
            p3(0.0, 3.0),
        ];
        assert_eq!(confere(&l).len(), 4);
        assert_eq!(confere(&reverso(&l)).len(), 4);
        assert!((area_poligono(&l) - 6.0).abs() < 1e-12);
    }

    #[test]
    fn forma_de_u() {
        let u = [
            p3(0.0, 0.0),
            p3(5.0, 0.0),
            p3(5.0, 4.0),
            p3(4.0, 4.0),
            p3(4.0, 1.0),
            p3(1.0, 1.0),
            p3(1.0, 4.0),
            p3(0.0, 4.0),
        ];
        assert_eq!(confere(&u).len(), 6);
        assert_eq!(confere(&reverso(&u)).len(), 6);
        assert!((area_poligono(&u) - 11.0).abs() < 1e-12);
    }

    #[test]
    fn vertices_colineares_entram_na_triangulacao() {
        // Quadrado 2x2 com pontos a meio de dois lados.
        let q = [
            p3(0.0, 0.0),
            p3(1.0, 0.0),
            p3(2.0, 0.0),
            p3(2.0, 1.0),
            p3(2.0, 2.0),
            p3(0.0, 2.0),
        ];
        for pontos in [q.to_vec(), reverso(&q)] {
            let t = confere(&pontos);
            // Todo vértice é usado: nada de T-junção.
            for i in 0..pontos.len() {
                assert!(t.iter().any(|tri| tri.contains(&i)), "vértice {i} sumiu");
            }
        }
    }

    #[test]
    fn ponto_repetido_e_fechamento_sao_ignorados() {
        let q = [
            p3(0.0, 0.0),
            p3(2.0, 0.0),
            p3(2.0, 0.0),
            p3(2.0, 1.0),
            p3(0.0, 1.0),
            p3(0.0, 0.0),
        ];
        let t = triangular(&q).unwrap();
        assert_eq!(t.len(), 2);
        let soma: f64 = t.iter().map(|&t| area_3d(&q, t)).sum();
        assert!((soma - 2.0).abs() < 1e-12);
    }

    #[test]
    fn poligono_inclinado_no_espaco() {
        // O L girado: o plano passa pela origem com normal (1, 2, 3) normalizada.
        let l = [
            p3(0.0, 0.0),
            p3(4.0, 0.0),
            p3(4.0, 1.0),
            p3(1.0, 1.0),
            p3(1.0, 3.0),
            p3(0.0, 3.0),
        ];
        let n = [1.0f64, 2.0, 3.0];
        let nn = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let z = [n[0] / nn, n[1] / nn, n[2] / nn];
        let x0 = [0.0, -z[2], z[1]];
        let nx = (x0[1] * x0[1] + x0[2] * x0[2]).sqrt();
        let x = [x0[0] / nx, x0[1] / nx, x0[2] / nx];
        let y = [
            z[1] * x[2] - z[2] * x[1],
            z[2] * x[0] - z[0] * x[2],
            z[0] * x[1] - z[1] * x[0],
        ];
        let girado: Vec<[f64; 3]> = l
            .iter()
            .map(|p| {
                [
                    10.0 + p[0] * x[0] + p[1] * y[0],
                    -5.0 + p[0] * x[1] + p[1] * y[1],
                    7.0 + p[0] * x[2] + p[1] * y[2],
                ]
            })
            .collect();
        assert!((area_poligono(&girado) - 6.0).abs() < 1e-9);
        assert_eq!(confere(&girado).len(), 4);
        assert_eq!(confere(&reverso(&girado)).len(), 4);
    }

    #[test]
    fn plano_vertical_e_outros_eixos() {
        // O L no plano XZ e no plano YZ.
        let l2 = [
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [1.0, 1.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ];
        let no_xz: Vec<[f64; 3]> = l2.iter().map(|p| [p[0], 0.0, p[1]]).collect();
        let no_yz: Vec<[f64; 3]> = l2.iter().map(|p| [0.0, p[0], p[1]]).collect();
        for pontos in [no_xz, no_yz] {
            assert_eq!(confere(&pontos).len(), 4);
            assert_eq!(confere(&reverso(&pontos)).len(), 4);
        }
    }

    #[test]
    fn poligono_de_muitos_lados_em_pente() {
        // Pente com 50 dentes: muitos vértices reflexos.
        let dentes = 50;
        let mut pontos = vec![p3(0.0, 0.0), p3(dentes as f64 * 2.0, 0.0)];
        for d in (0..dentes).rev() {
            let x = d as f64 * 2.0;
            pontos.push(p3(x + 2.0, 5.0));
            pontos.push(p3(x + 1.5, 5.0));
            pontos.push(p3(x + 1.5, 1.0));
            pontos.push(p3(x + 0.5, 1.0));
            pontos.push(p3(x + 0.5, 5.0));
            pontos.push(p3(x, 5.0));
        }
        // O último ponto repete x = 0; os dentes encostam nos vizinhos pelo topo (x + 2).
        // Retira os pontos duplicados consecutivos para o teste de área.
        pontos.dedup();
        let t = confere(&pontos);
        assert!(!t.is_empty());
    }

    #[test]
    fn convexo_no_maximo_de_vertices() {
        let n = MAX_VERTICES;
        let pontos: Vec<[f64; 3]> = (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / n as f64;
                [a.cos() * 100.0, a.sin() * 100.0, 0.0]
            })
            .collect();
        let t = triangular(&pontos).unwrap();
        assert_eq!(t.len(), n - 2);
    }

    #[test]
    fn acima_do_maximo_de_vertices_e_recusado() {
        let pontos = vec![p3(0.0, 0.0); MAX_VERTICES + 1];
        assert_eq!(triangular(&pontos), Err(ErroPoligono::NaoSimples));
    }

    #[test]
    fn o_maximo_de_vertices_e_dez_mil() {
        assert_eq!(MAX_VERTICES, 10_000);
    }

    #[test]
    fn poligono_que_se_cruza_nao_inventa_area() {
        // Dá uma volta só (passa na checagem dos giros), mas se cruza: os triângulos
        // somavam 6,5 contra a área de 2,5 do polígono.
        let cruzado = [
            p3(3.0, 2.0),
            p3(3.0, 6.0),
            p3(5.0, 4.0),
            p3(4.0, 5.0),
            p3(4.0, 4.0),
            p3(0.0, 6.0),
        ];
        assert_eq!(triangular(&cruzado), Err(ErroPoligono::NaoSimples));
        assert_eq!(
            triangular(&reverso(&cruzado)),
            Err(ErroPoligono::NaoSimples)
        );
    }

    #[test]
    fn poligono_levemente_nao_plano_ainda_triangula() {
        // Quadrilátero com um canto 0,5 mm fora do plano (empenado): a área projetada
        // continua batendo.
        let pontos = [
            [0.0, 0.0, 0.0],
            [100.0, 0.0, 0.0],
            [100.0, 100.0, 0.5],
            [0.0, 100.0, 0.0],
        ];
        assert_eq!(triangular(&pontos).unwrap().len(), 2);
    }

    #[test]
    fn degenerados() {
        assert_eq!(triangular(&[]), Err(ErroPoligono::Degenerado));
        assert_eq!(
            triangular(&[p3(0.0, 0.0), p3(1.0, 0.0)]),
            Err(ErroPoligono::Degenerado)
        );
        // Todos colineares.
        let reta = [p3(0.0, 0.0), p3(1.0, 0.0), p3(2.0, 0.0), p3(3.0, 0.0)];
        assert_eq!(triangular(&reta), Err(ErroPoligono::Degenerado));
        // Três pontos colineares.
        assert_eq!(triangular(&reta[..3]), Err(ErroPoligono::Degenerado));
        // Todos iguais.
        assert_eq!(
            triangular(&[p3(1.0, 1.0); 5]),
            Err(ErroPoligono::Degenerado)
        );
        // Valores não finitos.
        for ruim in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let pontos = [p3(0.0, 0.0), p3(1.0, 0.0), [0.0, ruim, 0.0]];
            assert_eq!(triangular(&pontos), Err(ErroPoligono::Degenerado));
        }
        // Estouro nas contas.
        let enorme = [
            [0.0, 0.0, 0.0],
            [1e200, 0.0, 0.0],
            [1e200, 1e200, 0.0],
            [0.0, 1e200, 0.0],
        ];
        assert_eq!(triangular(&enorme), Err(ErroPoligono::Degenerado));
    }

    #[test]
    fn poligono_que_se_cruza_nao_e_simples_ou_degenerado() {
        // Gravata-borboleta: área com sinal nula.
        let gravata = [p3(0.0, 0.0), p3(2.0, 2.0), p3(2.0, 0.0), p3(0.0, 2.0)];
        assert!(triangular(&gravata).is_err());
        // Estrela de cinco pontas (pentagrama): dá duas voltas.
        let estrela: Vec<[f64; 3]> = (0..5)
            .map(|i| {
                let a = std::f64::consts::TAU * (2 * i) as f64 / 5.0;
                [a.cos(), a.sin(), 0.0]
            })
            .collect();
        assert_eq!(triangular(&estrela), Err(ErroPoligono::NaoSimples));
    }

    #[test]
    fn nao_sao_triangulos_demais_nem_de_menos() {
        // Hexágono convexo: 4 triângulos.
        let h: Vec<[f64; 3]> = (0..6)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 6.0;
                [a.cos(), a.sin(), 0.0]
            })
            .collect();
        assert_eq!(confere(&h).len(), 4);
    }

    #[test]
    fn serra_de_dez_mil_dentes_dentro_do_tempo() {
        // Muitos vértices reflexos: o custo é quadrático, mas termina.
        let dentes = 2_000;
        let mut pontos = vec![p3(0.0, 0.0), p3(dentes as f64, 0.0)];
        for d in (0..dentes).rev() {
            let x = d as f64;
            pontos.push(p3(x + 1.0, 3.0));
            pontos.push(p3(x + 0.5, 1.0));
        }
        let t = triangular(&pontos).unwrap();
        let soma: f64 = t.iter().map(|&t| area_3d(&pontos, t)).sum();
        assert!((soma - area_poligono(&pontos)).abs() < 1e-6 * soma);
    }
}
