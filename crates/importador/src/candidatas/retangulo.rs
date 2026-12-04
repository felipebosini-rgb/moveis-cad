//! Casco convexo 2D e retângulo envolvente de área mínima (rotating calipers).

use std::cmp::Ordering;

/// Ponto (ou vetor) 2D.
pub(super) type Ponto2 = [f64; 2];

/// Tolerância relativa para considerar duas áreas ou dois lados iguais.
const EPS_REL: f64 = 1e-9;
/// Tolerância absoluta para comparar componentes de vetores unitários.
const EPS_EIXO: f64 = 1e-9;
/// Tolerância relativa (ao produto dos comprimentos) para descartar pontos
/// colineares no casco.
const EPS_COLINEAR: f64 = 1e-12;

fn sub2(a: Ponto2, b: Ponto2) -> Ponto2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn ponto2(a: Ponto2, b: Ponto2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cruz2(a: Ponto2, b: Ponto2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn norma2(a: Ponto2) -> f64 {
    ponto2(a, a).sqrt()
}

fn normalizar2(a: Ponto2) -> Option<Ponto2> {
    let n = norma2(a);
    if n.is_finite() && n > 0.0 {
        Some([a[0] / n, a[1] / n])
    } else {
        None
    }
}

/// Mesma ideia de `vetor::canonizar`, em 2D.
fn canonizar2(a: Ponto2) -> Ponto2 {
    let indice = if a[0].abs() >= a[1].abs() - EPS_EIXO {
        0
    } else {
        1
    };
    let sinal = if a[indice] < 0.0 { -1.0 } else { 1.0 };
    [sinal * a[0] + 0.0, sinal * a[1] + 0.0]
}

/// Comparação lexicográfica com tolerância.
fn comparar2(a: Ponto2, b: Ponto2) -> Ordering {
    for i in 0..2 {
        let d = a[i] - b[i];
        if d.abs() > EPS_EIXO {
            return if d < 0.0 {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
    }
    Ordering::Equal
}

/// Casco convexo (Andrew, monotone chain), em sentido anti-horário, sem pontos
/// repetidos nem colineares. Com menos de 3 pontos distintos devolve-os como estão.
pub(super) fn casco_convexo(mut pontos: Vec<Ponto2>) -> Vec<Ponto2> {
    pontos.sort_by(|a, b| a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1])));
    pontos.dedup();
    if pontos.len() < 3 {
        return pontos;
    }

    // `true` se o ponto do meio precisa sair (não faz curva à esquerda).
    fn sai(a: Ponto2, b: Ponto2, c: Ponto2) -> bool {
        let ab = sub2(b, a);
        let ac = sub2(c, a);
        cruz2(ab, ac) <= EPS_COLINEAR * norma2(ab) * norma2(ac)
    }

    let mut casco: Vec<Ponto2> = Vec::with_capacity(pontos.len() + 1);
    for &p in &pontos {
        while let [.., a, b] = casco[..] {
            if !sai(a, b, p) {
                break;
            }
            casco.pop();
        }
        casco.push(p);
    }
    let minimo = casco.len() + 1;
    for &p in pontos.iter().rev().skip(1) {
        while casco.len() >= minimo {
            let [.., a, b] = casco[..] else { break };
            if !sai(a, b, p) {
                break;
            }
            casco.pop();
        }
        casco.push(p);
    }
    casco.pop();
    casco
}

/// Retângulo envolvente alinhado a um par de eixos ortonormais `u`, `v` (`v` é `u`
/// girado 90 graus no sentido anti-horário).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Retangulo {
    pub u: Ponto2,
    pub v: Ponto2,
    pub min_u: f64,
    pub max_u: f64,
    pub min_v: f64,
    pub max_v: f64,
}

/// Retângulo já com lado maior (comprimento) e lado menor (largura) separados.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Medidas {
    pub comprimento: f64,
    pub largura: f64,
    pub eixo_comprimento: Ponto2,
    pub eixo_largura: Ponto2,
    pub centro: Ponto2,
}

impl Retangulo {
    pub(super) fn area(&self) -> f64 {
        (self.max_u - self.min_u) * (self.max_v - self.min_v)
    }

    /// Separa comprimento (lado maior) e largura (lado menor). Quando os lados são
    /// iguais (dentro de [`EPS_REL`]), o comprimento fica com o eixo canônico
    /// lexicograficamente menor, para o resultado ser estável.
    pub(super) fn medidas(&self) -> Medidas {
        let lu = self.max_u - self.min_u;
        let lv = self.max_v - self.min_v;
        let eps = EPS_REL * lu.max(lv);
        let u_e_comprimento = if lu > lv + eps {
            true
        } else if lv > lu + eps {
            false
        } else {
            comparar2(canonizar2(self.u), canonizar2(self.v)) != Ordering::Greater
        };
        let cu = 0.5 * (self.min_u + self.max_u);
        let cv = 0.5 * (self.min_v + self.max_v);
        let centro = [
            self.u[0] * cu + self.v[0] * cv,
            self.u[1] * cu + self.v[1] * cv,
        ];
        if u_e_comprimento {
            Medidas {
                comprimento: lu,
                largura: lv,
                eixo_comprimento: self.u,
                eixo_largura: self.v,
                centro,
            }
        } else {
            Medidas {
                comprimento: lv,
                largura: lu,
                eixo_comprimento: self.v,
                eixo_largura: self.u,
                centro,
            }
        }
    }

    /// `true` se `self` deve substituir `atual` como melhor retângulo: área menor
    /// (além da tolerância) ou, em empate, eixo do comprimento canônico menor.
    fn preferivel_a(&self, atual: &Retangulo) -> bool {
        let (an, aa) = (self.area(), atual.area());
        let eps = EPS_REL * an.max(aa);
        if an < aa - eps {
            true
        } else if an > aa + eps {
            false
        } else {
            let eixo_novo = canonizar2(self.medidas().eixo_comprimento);
            let eixo_atual = canonizar2(atual.medidas().eixo_comprimento);
            comparar2(eixo_novo, eixo_atual) == Ordering::Less
        }
    }
}

/// Avança `indice` (no sentido anti-horário) enquanto a projeção em `direcao`
/// multiplicada por `sinal` continua crescendo.
fn avancar(indice: &mut usize, casco: &[Ponto2], direcao: Ponto2, sinal: f64) {
    let n = casco.len();
    if n == 0 {
        return;
    }
    for _ in 0..n {
        let atual = casco[*indice % n];
        let proximo = casco[(*indice + 1) % n];
        if sinal * ponto2(sub2(proximo, atual), direcao) > 0.0 {
            *indice = (*indice + 1) % n;
        } else {
            break;
        }
    }
}

/// Retângulo envolvente de área mínima de um casco convexo anti-horário (saída de
/// [`casco_convexo`]). O ótimo tem um lado colinear com uma aresta do casco, então
/// basta girar um pêndulo de quatro pontas por todas as arestas (O(n)).
/// Empates são resolvidos de forma determinística (ver [`Retangulo::medidas`]).
pub(super) fn retangulo_minimo(casco: &[Ponto2]) -> Option<Retangulo> {
    let n = casco.len();
    if n < 3 {
        return None;
    }
    let (mut direita, mut topo, mut esquerda) = (1 % n, 0, 0);
    let mut melhor: Option<Retangulo> = None;
    for i in 0..n {
        let inicio = casco[i];
        let Some(u) = normalizar2(sub2(casco[(i + 1) % n], inicio)) else {
            continue;
        };
        let v = [-u[1], u[0]];
        avancar(&mut direita, casco, u, 1.0);
        if i == 0 {
            topo = direita;
        }
        avancar(&mut topo, casco, v, 1.0);
        if i == 0 {
            esquerda = topo;
        }
        avancar(&mut esquerda, casco, u, -1.0);
        let candidato = Retangulo {
            u,
            v,
            min_u: ponto2(casco[esquerda % n], u),
            max_u: ponto2(casco[direita % n], u),
            min_v: ponto2(inicio, v),
            max_v: ponto2(casco[topo % n], v),
        };
        if !candidato.area().is_finite() {
            continue;
        }
        if melhor.is_none_or(|m| candidato.preferivel_a(&m)) {
            melhor = Some(candidato);
        }
    }
    melhor
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Gerador congruencial simples e determinístico (sem dependências).
    struct Sorteio(u64);

    impl Sorteio {
        fn proximo(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }
    }

    /// Referência O(n²): testa todas as arestas do casco.
    fn forca_bruta(casco: &[Ponto2]) -> f64 {
        let n = casco.len();
        let mut melhor = f64::INFINITY;
        for i in 0..n {
            let Some(u) = normalizar2(sub2(casco[(i + 1) % n], casco[i])) else {
                continue;
            };
            let v = [-u[1], u[0]];
            let (mut a, mut b, mut c, mut d) = (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            );
            for p in casco {
                a = a.min(ponto2(*p, u));
                b = b.max(ponto2(*p, u));
                c = c.min(ponto2(*p, v));
                d = d.max(ponto2(*p, v));
            }
            melhor = melhor.min((b - a) * (d - c));
        }
        melhor
    }

    #[test]
    fn casco_de_quadrado_com_pontos_internos_e_colineares() {
        let pontos = vec![
            [0.0, 0.0],
            [2.0, 0.0],
            [1.0, 0.0],
            [2.0, 2.0],
            [0.0, 2.0],
            [1.0, 1.0],
            [0.0, 1.0],
            [0.0, 0.0],
        ];
        let casco = casco_convexo(pontos);
        assert_eq!(casco.len(), 4);
        // Anti-horário: área com sinal positivo.
        let area: f64 = (0..4)
            .map(|i| cruz2(casco[i], casco[(i + 1) % 4]))
            .sum::<f64>()
            / 2.0;
        assert!((area - 4.0).abs() < 1e-12);
    }

    #[test]
    fn casco_degenerado() {
        assert!(casco_convexo(vec![]).is_empty());
        assert_eq!(casco_convexo(vec![[1.0, 1.0], [1.0, 1.0]]).len(), 1);
        assert!(retangulo_minimo(&[[0.0, 0.0], [1.0, 0.0]]).is_none());
        // Pontos colineares: o casco tem 2 pontos, sem retângulo.
        let reta = casco_convexo(vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]);
        assert!(retangulo_minimo(&reta).is_none());
    }

    #[test]
    fn retangulo_de_retangulo_girado() {
        let (c, s) = (0.6_f64, 0.8_f64);
        let gira = |x: f64, y: f64| [c * x - s * y + 5.0, s * x + c * y - 3.0];
        let casco = casco_convexo(vec![
            gira(0.0, 0.0),
            gira(10.0, 0.0),
            gira(10.0, 4.0),
            gira(0.0, 4.0),
        ]);
        let r = retangulo_minimo(&casco).expect("retângulo");
        let m = r.medidas();
        assert!((m.comprimento - 10.0).abs() < 1e-9);
        assert!((m.largura - 4.0).abs() < 1e-9);
        let esperado = gira(5.0, 2.0);
        assert!((m.centro[0] - esperado[0]).abs() < 1e-9);
        assert!((m.centro[1] - esperado[1]).abs() < 1e-9);
        assert!((ponto2(m.eixo_comprimento, [c, s]).abs() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn calipers_bate_com_forca_bruta_em_nuvens_aleatorias() {
        let mut sorteio = Sorteio(42);
        for rodada in 0..200 {
            let quantidade = 3 + (rodada % 40);
            let pontos: Vec<Ponto2> = (0..quantidade)
                .map(|_| [sorteio.proximo() * 100.0, sorteio.proximo() * 50.0])
                .collect();
            let casco = casco_convexo(pontos);
            if casco.len() < 3 {
                continue;
            }
            let rapido = retangulo_minimo(&casco).expect("retângulo").area();
            let bruto = forca_bruta(&casco);
            assert!(
                (rapido - bruto).abs() <= 1e-9 * bruto,
                "rodada {rodada}: {rapido} != {bruto}"
            );
        }
    }

    #[test]
    fn calipers_bate_com_forca_bruta_em_poligonos_regulares() {
        for lados in [5, 6, 7, 12, 48, 100] {
            let pontos: Vec<Ponto2> = (0..lados)
                .map(|k| {
                    let a = std::f64::consts::TAU * f64::from(k) / f64::from(lados) + 0.3;
                    [30.0 * a.cos(), 20.0 * a.sin()]
                })
                .collect();
            let casco = casco_convexo(pontos);
            let rapido = retangulo_minimo(&casco).expect("retângulo").area();
            let bruto = forca_bruta(&casco);
            assert!((rapido - bruto).abs() <= 1e-9 * bruto, "{lados} lados");
        }
    }

    #[test]
    fn quadrado_tem_desempate_estavel() {
        let quadrado = vec![[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0]];
        let a = retangulo_minimo(&casco_convexo(quadrado.clone())).expect("a");
        let mut invertido = quadrado;
        invertido.reverse();
        let b = retangulo_minimo(&casco_convexo(invertido)).expect("b");
        assert_eq!(a.medidas(), b.medidas());
    }
}
