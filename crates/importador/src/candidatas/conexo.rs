//! Conectividade da malha: uma chapa é um corpo só.

use super::grade::Grade;
use super::preparo::lado_da_grade;
use super::solda::{soldar, teto_de_comparacoes};
use super::vetor::{Vetor3, celula, distancia2, vizinhas_proximas};
use super::{Tol, Util};

fn achar(pai: &mut [usize], mut x: usize) -> usize {
    let mut raiz = x;
    while pai[raiz] != raiz {
        raiz = pai[raiz];
    }
    while pai[x] != raiz {
        let proximo = pai[x];
        pai[x] = raiz;
        x = proximo;
    }
    raiz
}

fn unir(pai: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (achar(pai, a), achar(pai, b));
    if ra != rb {
        pai[ra.max(rb)] = ra.min(rb);
    }
}

/// `true` se todos os triângulos formam um só corpo: triângulos ligados por vértice
/// compartilhado, com vértices a menos de `tol.linear` considerados o mesmo
/// (grade espacial com checagem das células vizinhas + união-busca). Passando de 64
/// comparações por vértice (nuvem de pontos distintos todos dentro da tolerância),
/// devolve `false`.
pub(super) fn corpo_unico(uteis: &[Util<'_>], tol: &Tol) -> bool {
    let vertices: Vec<Vetor3> = uteis.iter().flat_map(|u| u.tri.posicoes).collect();
    if vertices.is_empty() {
        return true;
    }
    let mut pai: Vec<usize> = (0..vertices.len()).collect();
    for i in 0..uteis.len() {
        unir(&mut pai, 3 * i, 3 * i + 1);
        unir(&mut pai, 3 * i, 3 * i + 2);
    }

    let lado = lado_da_grade(tol);
    let limite2 = tol.linear * tol.linear;
    let mut grade = Grade::nova(vertices.len());
    let teto = teto_de_comparacoes(vertices.len());
    let mut comparacoes = 0usize;
    for (i, &v) in vertices.iter().enumerate() {
        let mut identico = false;
        'busca: for c in vizinhas_proximas(v, lado, tol.linear) {
            for j in grade.valores(c) {
                comparacoes += 1;
                if comparacoes > teto {
                    // Muitos pontos distintos dentro da tolerância uns dos outros
                    // (custo quadrático): na dúvida, não é um corpo só.
                    return false;
                }
                let d2 = distancia2(v, vertices[j]);
                if d2 <= limite2 {
                    unir(&mut pai, i, j);
                    if d2 == 0.0 {
                        // Vértice repetido (comum: um vértice é de dezenas de
                        // triângulos). O representante já cobre as vizinhanças; não
                        // inserir de novo evita custo quadrático.
                        identico = true;
                        break 'busca;
                    }
                }
            }
        }
        if !identico {
            grade.inserir(celula(v, lado), i);
        }
    }

    let raiz = achar(&mut pai, 0);
    (0..vertices.len()).all(|i| achar(&mut pai, i) == raiz)
}

/// `true` se nenhuma aresta (par de vértices soldados) é usada por mais de 2 triângulos.
///
/// Uma chapa não tem contato com outra peça nem faces sobrepostas: aresta com 3 ou
/// mais triângulos quer dizer duas peças fundidas (ou faces repetidas com outra
/// triangulação), e a medição da malha inteira seria de outra coisa (por exemplo,
/// duas chapas coplanares encostadas viram uma de comprimento somado).
///
/// As lascas ficam de fora da conta: são triângulos finos de T-junção, que repetem
/// arestas de triângulos vizinhos sem haver sobreposição de peças. Triângulo com dois
/// vértices soldados no mesmo é degenerado e também não conta.
pub(super) fn arestas_com_no_maximo_dois_triangulos(uteis: &[Util<'_>], tol: &Tol) -> bool {
    let faces: Vec<&Util<'_>> = uteis.iter().filter(|u| !u.lasca).collect();
    let cantos: Vec<Vetor3> = faces.iter().flat_map(|u| u.tri.posicoes).collect();
    let Some((ids, _)) = soldar(&cantos, tol) else {
        // Solda cara demais: na dúvida, não é uma chapa.
        return false;
    };
    let mut arestas: Vec<(usize, usize)> = Vec::with_capacity(ids.len());
    for v in ids.as_chunks::<3>().0 {
        if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            continue;
        }
        for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
            arestas.push((a.min(b), a.max(b)));
        }
    }
    arestas.sort_unstable();
    arestas
        .chunk_by(|x, y| x == y)
        .all(|grupo| grupo.len() <= 2)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::candidatas::preparo::preparar;
    use crate::candidatas::{Tolerancias, Triangulo};

    fn tol() -> Tol {
        Tol::nova(&Tolerancias::default()).expect("tolerâncias válidas")
    }

    fn tri(a: Vetor3, b: Vetor3, c: Vetor3) -> Triangulo {
        Triangulo {
            posicoes: [a, b, c],
            uvs: None,
            uv_para_veio: true,
            material: None,
        }
    }

    fn conexa(malha: &[Triangulo]) -> bool {
        let uteis = preparar(malha, &tol()).expect("malha válida");
        corpo_unico(&uteis, &tol())
    }

    #[test]
    fn triangulos_que_compartilham_vertice_sao_um_corpo() {
        let m = [
            tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]),
            tri([10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
            tri([10.0, 10.0, 0.0], [20.0, 10.0, 0.0], [10.0, 20.0, 0.0]),
        ];
        assert!(conexa(&m));
    }

    #[test]
    fn vertices_dentro_da_tolerancia_sao_fundidos() {
        let m = [
            tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]),
            tri([10.02, 0.0, 0.0], [20.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        ];
        assert!(conexa(&m));
    }

    #[test]
    fn folga_maior_que_a_tolerancia_separa_os_corpos() {
        let m = [
            tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]),
            tri([10.05, 0.0, 0.0], [20.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        ];
        assert!(!conexa(&m));
    }

    #[test]
    fn fusao_atravessa_fronteira_de_celula() {
        // Vértices a 0,02 mm um do outro, em lados opostos de uma fronteira de célula
        // (o lado da célula é 8 x 0,03 = 0,24 mm).
        let m = [
            tri([0.0, 0.0, 0.0], [0.24 - 0.01, 5.0, 0.0], [0.0, 5.0, 3.0]),
            tri([0.24 + 0.01, 5.0, 0.0], [9.0, 5.0, 0.0], [9.0, 0.0, 3.0]),
        ];
        assert!(conexa(&m));
    }

    #[test]
    fn nuvem_de_pontos_distintos_dentro_da_tolerancia_nao_e_quadratica() {
        let mut estado = 12345u64;
        let mut r = move || {
            estado = estado
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (estado >> 11) as f64 / (1u64 << 53) as f64 * 0.01
        };
        let mut p = move || [r(), r(), r()];
        let m: Vec<Triangulo> = (0..20_000).map(|_| tri(p(), p(), p())).collect();
        let uteis = preparar(&m, &tol()).expect("malha válida");
        let inicio = std::time::Instant::now();
        // Resultado seguro (não é chapa), e rápido.
        assert!(!corpo_unico(&uteis, &tol()));
        assert!(inicio.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn vertice_muito_repetido_nao_e_quadratico() {
        // Leque de 50 mil triângulos em torno de um vértice só.
        let n = 50_000;
        let m: Vec<Triangulo> = (0..n)
            .map(|i| {
                let (a, b) = (f64::from(i), f64::from(i + 1));
                tri([0.0, 0.0, 0.0], [a, 1.0, 0.0], [b, 1.0, 0.0])
            })
            .collect();
        let inicio = std::time::Instant::now();
        assert!(conexa(&m));
        assert!(inicio.elapsed() < std::time::Duration::from_secs(10));
    }
}
