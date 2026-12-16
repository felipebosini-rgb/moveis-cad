//! Emenda de traços 2D (mm do projeto): tira as duplicatas e junta os segmentos colineares que se tocam ou se
//! sobrepõem. Os extremos são comparados numa grade de 1 µm (`GRADE_MM`), para que um mesmo ponto calculado por
//! dois triângulos (ou duas arestas) caia no mesmo lugar. O que sai são as coordenadas originais.
//! A conta da reta é feita em inteiros de 128 bits, então não há erro de arredondamento na comparação.

use std::collections::BTreeMap;

/// Um traço 2D: dois pontos `[x, y]` em mm.
pub type Traco = [[f64; 2]; 2];

/// Tamanho da grade de comparação (mm). Dois extremos a menos disso um do outro são o mesmo ponto.
const GRADE_MM: f64 = 1e-3;

/// Um extremo: a posição na grade (para comparar) e a coordenada original (para sair).
#[derive(Clone, Copy)]
struct Extremo {
    grade: [i128; 2],
    original: [f64; 2],
}

impl Extremo {
    fn novo(p: [f64; 2]) -> Extremo {
        Extremo {
            grade: [
                (p[0] / GRADE_MM).round() as i128,
                (p[1] / GRADE_MM).round() as i128,
            ],
            original: p,
        }
    }
}

/// Um traço posto numa reta: `t0` e `t1` são a posição ao longo da reta dos extremos `a` (em `t0`) e `b`.
struct Posto {
    t0: i128,
    t1: i128,
    a: Extremo,
    b: Extremo,
}

/// Emenda os traços: sem duplicatas, sem traço de comprimento zero na grade, e colineares que se tocam ou se
/// sobrepõem viram um só. A saída é determinística (ordenada pela reta e depois pela posição).
pub fn emendar(tracos: &[Traco]) -> Vec<Traco> {
    // Duplicatas: o par de extremos na grade, ordenado, é a chave.
    let mut unicos: BTreeMap<([i128; 2], [i128; 2]), (Extremo, Extremo)> = BTreeMap::new();
    for t in tracos {
        let (mut a, mut b) = (Extremo::novo(t[0]), Extremo::novo(t[1]));
        if a.grade == b.grade {
            continue;
        }
        if a.grade > b.grade {
            std::mem::swap(&mut a, &mut b);
        }
        unicos.entry((a.grade, b.grade)).or_insert((a, b));
    }

    // Retas: direção reduzida (ux, uy), com ux > 0 ou (ux = 0 e uy > 0); constante c = ux*y - uy*x.
    // Traços com a mesma direção e o mesmo c estão na mesma reta.
    let mut retas: BTreeMap<([i128; 2], i128), Vec<Posto>> = BTreeMap::new();
    for (a, b) in unicos.into_values() {
        let dx = b.grade[0].wrapping_sub(a.grade[0]);
        let dy = b.grade[1].wrapping_sub(a.grade[1]);
        let g = mdc(dx.unsigned_abs(), dy.unsigned_abs());
        if g == 0 {
            continue;
        }
        let g = g as i128;
        let (mut ux, mut uy) = (dx / g, dy / g);
        if ux < 0 || (ux == 0 && uy < 0) {
            ux = ux.wrapping_neg();
            uy = uy.wrapping_neg();
        }
        let c = ux
            .wrapping_mul(a.grade[1])
            .wrapping_sub(uy.wrapping_mul(a.grade[0]));
        let parametro = |e: &Extremo| {
            ux.wrapping_mul(e.grade[0])
                .wrapping_add(uy.wrapping_mul(e.grade[1]))
        };
        let (ta, tb) = (parametro(&a), parametro(&b));
        let posto = if ta <= tb {
            Posto {
                t0: ta,
                t1: tb,
                a,
                b,
            }
        } else {
            Posto {
                t0: tb,
                t1: ta,
                a: b,
                b: a,
            }
        };
        retas.entry(([ux, uy], c)).or_default().push(posto);
    }

    // Dentro de cada reta: junta enquanto o próximo começa antes do fim do atual (tocando ou sobrepondo).
    let mut saida = Vec::new();
    for (_, mut grupo) in retas {
        grupo.sort_by_key(|p| p.t0);
        let mut atual: Option<Posto> = None;
        for p in grupo {
            match atual.as_mut() {
                Some(c) if p.t0 <= c.t1 => {
                    if p.t1 > c.t1 {
                        c.t1 = p.t1;
                        c.b = p.b;
                    }
                }
                _ => {
                    if let Some(c) = atual.take() {
                        saida.push([c.a.original, c.b.original]);
                    }
                    atual = Some(p);
                }
            }
        }
        if let Some(c) = atual {
            saida.push([c.a.original, c.b.original]);
        }
    }
    saida
}

/// Máximo divisor comum (Euclides).
fn mdc(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

#[cfg(test)]
mod testes {
    use super::*;

    fn comprimento_total(ts: &[Traco]) -> f64 {
        ts.iter()
            .map(|t| ((t[0][0] - t[1][0]).powi(2) + (t[0][1] - t[1][1]).powi(2)).sqrt())
            .sum()
    }

    #[test]
    fn tira_duplicatas_exatas_e_invertidas() {
        let s = emendar(&[
            [[0.0, 0.0], [10.0, 0.0]],
            [[10.0, 0.0], [0.0, 0.0]],
            [[0.0, 0.0], [10.0, 0.0]],
        ]);
        assert_eq!(s.len(), 1);
        assert!((comprimento_total(&s) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn emenda_colineares_que_se_tocam() {
        let s = emendar(&[[[0.0, 0.0], [5.0, 0.0]], [[5.0, 0.0], [10.0, 0.0]]]);
        assert_eq!(s.len(), 1);
        assert!((comprimento_total(&s) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn emenda_sobrepostos_e_mantem_os_separados() {
        let s = emendar(&[
            [[0.0, 0.0], [6.0, 0.0]],
            [[4.0, 0.0], [10.0, 0.0]],
            [[20.0, 0.0], [25.0, 0.0]],
        ]);
        assert_eq!(s.len(), 2);
        assert!((comprimento_total(&s) - 15.0).abs() < 1e-9);
    }

    #[test]
    fn nao_emenda_com_folga_nem_retas_diferentes() {
        let s = emendar(&[
            [[0.0, 0.0], [4.0, 0.0]],
            [[5.0, 0.0], [10.0, 0.0]],
            [[0.0, 0.0], [1.0, 1.0]],
        ]);
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn descarta_comprimento_zero_na_grade() {
        let s = emendar(&[[[3.0, 3.0], [3.0, 3.0]], [[1.0, 1.0], [1.0000001, 1.0]]]);
        assert!(s.is_empty());
    }

    #[test]
    fn diagonal_contigua_vira_um() {
        let s = emendar(&[[[0.0, 0.0], [1.0, 1.0]], [[1.0, 1.0], [2.0, 2.0]]]);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn a_uniao_dos_tracos_nao_muda_o_comprimento() {
        // Traços horizontais e verticais, aleatórios numa grade 0..12 (semente fixa). Conta-se cada unidade da
        // grade coberta uma vez só: o comprimento que sai da emenda tem de ser o da união.
        let mut semente: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut sorteio = |n: u64| {
            semente = semente
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (semente >> 33) % n
        };
        let mut entrada = Vec::new();
        let mut unidades = std::collections::HashSet::new();
        for _ in 0..300 {
            let (x0, y0) = (sorteio(12) as i32, sorteio(12) as i32);
            let comp = sorteio(5) as i32;
            if sorteio(2) == 0 {
                entrada.push([[x0 as f64, y0 as f64], [(x0 + comp) as f64, y0 as f64]]);
                unidades.extend((x0..x0 + comp).map(|x| (0u8, x, y0)));
            } else {
                entrada.push([[x0 as f64, y0 as f64], [x0 as f64, (y0 + comp) as f64]]);
                unidades.extend((y0..y0 + comp).map(|y| (1u8, x0, y)));
            }
        }
        let saida = emendar(&entrada);
        let total = comprimento_total(&saida);
        assert!(
            (total - unidades.len() as f64).abs() < 1e-9,
            "a emenda deu {total} mm, a união tem {} unidades",
            unidades.len()
        );
    }

    #[test]
    fn coordenadas_longe_da_origem_tambem_emendam() {
        let x = 7.4e9;
        let s = emendar(&[
            [[x, 0.0], [x + 5.0, 0.0]],
            [[x + 5.0, 0.0], [x + 10.0, 0.0]],
        ]);
        assert_eq!(s.len(), 1);
        assert!((comprimento_total(&s) - 10.0).abs() < 1e-3);
    }
}
