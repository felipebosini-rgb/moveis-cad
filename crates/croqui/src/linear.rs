//! Mínimos quadrados com restrições lineares, por projeção ortogonal.
//!
//! Problema: achar o `x` mais perto de `x0` (soma dos quadrados das diferenças) que cumpre as
//! linhas `coef · x = alvo`, na ordem dada.
//!
//! Por que isso dá o ponto mais próximo: cada linha é um plano (ou hiperplano) no espaço das
//! incógnitas, e cumpri-la é ficar sobre ele. Se as linhas aceitas formam uma base ortonormal
//! `q_1, ..., q_k` do espaço delas, com o valor `c_i` que o ponto precisa ter em cada `q_i`, então
//! a solução é a projeção de `x0` sobre a interseção dos planos:
//!
//! `x = x0 + Σ q_i (c_i − q_i·x0)`
//!
//! Por quê: decompondo `x − x0` em (parte nas direções `q_i`) + (parte perpendicular a elas), a
//! parte perpendicular não afeta nenhuma restrição, então o menor deslocamento é zero nela; e nas
//! direções `q_i` o deslocamento precisa chegar a `c_i − q_i·x0`, que é o menor possível. Isso é
//! exatamente a fórmula acima.
//!
//! Como a base é construída: cada linha, já normalizada (coeficientes divididos pela norma e
//! alvo também), perde a projeção sobre a base que já foi aceita (o mesmo vale para o alvo). O
//! que sobra é ortogonal à base; se é grande, vira o próximo vetor da base. Se é quase zero, a
//! linha é combinação das anteriores: se o alvo confere, é redundante (não atrapalha); se não
//! confere, é conflito, e a combinação das linhas aceitas que ela repete diz de quais ela depende.
//! A reortogonalização (duas passadas) mantém a base ortogonal mesmo com erro de ponto flutuante.

/// Abaixo desta norma, o que sobra de uma linha é combinação das já aceitas.
const NORMA_DEPENDENTE: f64 = 1e-9;

/// Peso mínimo (na combinação das linhas aceitas) para uma linha aparecer como dependência do
/// conflito.
const PESO_DA_DEPENDENCIA: f64 = 1e-6;

/// Uma restrição `coef · x = alvo`. `tolerancia` vale em unidades da linha normalizada (coeficientes
/// divididos pela norma): uma linha redundante só é aceita se o alvo dela confere dentro disso.
#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    pub coef: Vec<f64>,
    pub alvo: f64,
    pub tolerancia: f64,
}

/// Uma linha recusada por conflito, com os índices das linhas aceitas de que ela depende (peso
/// maior que `1e-6` na combinação).
#[derive(Clone, Debug, PartialEq)]
pub struct Conflito {
    pub linha: usize,
    pub depende_de: Vec<usize>,
}

/// Resultado do ajuste. `x` é o ponto mais perto de `x0` que cumpre as linhas aceitas; as linhas
/// são classificadas pelos índices de entrada.
#[derive(Clone, Debug, PartialEq)]
pub struct Ajuste {
    pub x: Vec<f64>,
    pub aceitas: Vec<usize>,
    pub redundantes: Vec<usize>,
    pub conflitos: Vec<Conflito>,
}

/// Elemento da base ortonormal. `comb` é a combinação de cada vetor em termos das linhas aceitas
/// (já normalizadas), por índice de linha de entrada; serve para explicar conflitos.
struct Direcao {
    q: Vec<f64>,
    s: f64,
    comb: Vec<f64>,
}

fn produto(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norma(a: &[f64]) -> f64 {
    produto(a, a).sqrt()
}

/// Acha o `x` mais perto de `x0` que cumpre `linhas`, na ordem dada. Linha com número de
/// coeficientes diferente de `x0`, ou com valor não finito, vai para `conflitos` sem dependências.
/// Sem linhas, devolve `x0`.
pub fn ajustar(x0: &[f64], linhas: &[Linha]) -> Ajuste {
    let n = x0.len();
    let m = linhas.len();
    let mut base: Vec<Direcao> = Vec::new();
    let mut aceitas = Vec::new();
    let mut redundantes = Vec::new();
    let mut conflitos = Vec::new();

    for (k, linha) in linhas.iter().enumerate() {
        let valida = linha.coef.len() == n
            && linha.coef.iter().all(|c| c.is_finite())
            && linha.alvo.is_finite()
            && linha.tolerancia.is_finite();
        if !valida {
            conflitos.push(Conflito {
                linha: k,
                depende_de: Vec::new(),
            });
            continue;
        }

        // Linha normalizada: a combinação dela é ela mesma (vetor `k` da entrada).
        let norma_linha = norma(&linha.coef);
        let (mut v, mut tv) = if norma_linha > 0.0 {
            (
                linha
                    .coef
                    .iter()
                    .map(|c| c / norma_linha)
                    .collect::<Vec<f64>>(),
                linha.alvo / norma_linha,
            )
        } else {
            // Linha sem coeficientes: `0 = alvo`, sem normalização possível.
            (vec![0.0; n], linha.alvo)
        };
        // Soma, por linha de entrada, dos pesos com que a parte já aceita compõe esta linha.
        let mut acumulado = vec![0.0; m];

        // Gram-Schmidt modificado, com uma segunda passada (reortogonalização).
        for _ in 0..2 {
            for d in &base {
                let h = produto(&d.q, &v);
                if h != 0.0 {
                    for (vi, qi) in v.iter_mut().zip(&d.q) {
                        *vi -= h * qi;
                    }
                    tv -= h * d.s;
                    for (ci, di) in acumulado.iter_mut().zip(&d.comb) {
                        *ci += h * di;
                    }
                }
            }
        }

        let resto = norma(&v);
        if resto >= NORMA_DEPENDENTE {
            // Vetor novo da base: o que sobrou, normalizado. Sua combinação é a da linha menos a
            // parte já aceita (`e_k - acumulado`), também normalizada.
            let inverso = 1.0 / resto;
            let q: Vec<f64> = v.iter().map(|vi| vi * inverso).collect();
            let s = tv * inverso;
            let mut comb: Vec<f64> = acumulado.iter().map(|c| -c * inverso).collect();
            comb[k] += inverso;
            base.push(Direcao { q, s, comb });
            aceitas.push(k);
        } else if tv.abs() <= linha.tolerancia {
            redundantes.push(k);
        } else {
            // A linha é combinação das aceitas, e o alvo não confere: a combinação diz de quais.
            let depende_de = acumulado
                .iter()
                .enumerate()
                .filter(|(_, c)| c.abs() > PESO_DA_DEPENDENCIA)
                .map(|(j, _)| j)
                .collect();
            conflitos.push(Conflito {
                linha: k,
                depende_de,
            });
        }
    }

    // x = x0 + Σ q_i (c_i − q_i·x0): a projeção de x0 sobre a interseção dos planos aceitos.
    let mut x = x0.to_vec();
    for d in &base {
        let delta = d.s - produto(&d.q, x0);
        for (xi, qi) in x.iter_mut().zip(&d.q) {
            *xi += delta * qi;
        }
    }

    Ajuste {
        x,
        aceitas,
        redundantes,
        conflitos,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linha(coef: &[f64], alvo: f64) -> Linha {
        Linha {
            coef: coef.to_vec(),
            alvo,
            tolerancia: 1e-6,
        }
    }

    #[test]
    fn sem_linhas_devolve_o_proprio_ponto() {
        let a = ajustar(&[1.5, -2.0, 7.0], &[]);
        assert_eq!(a.x, vec![1.5, -2.0, 7.0]);
        assert!(a.aceitas.is_empty() && a.redundantes.is_empty() && a.conflitos.is_empty());
    }

    #[test]
    fn identidade_fixa_cada_incognita_no_alvo() {
        let linhas = vec![
            linha(&[1.0, 0.0, 0.0], 10.0),
            linha(&[0.0, 1.0, 0.0], -3.0),
            linha(&[0.0, 0.0, 1.0], 0.5),
        ];
        let a = ajustar(&[0.0, 0.0, 0.0], &linhas);
        assert_eq!(a.x, vec![10.0, -3.0, 0.5]);
        assert_eq!(a.aceitas, vec![0, 1, 2]);
    }

    #[test]
    fn restricao_ajusta_o_que_esta_mais_perto_de_x0() {
        // x + y = 10, a partir de (2, 2): o ponto da reta mais perto de (2, 2) é (5, 5). O
        // deslocamento (3, 3) é paralelo à normal (1, 1), como deve ser na projeção.
        let a = ajustar(&[2.0, 2.0], &[linha(&[1.0, 1.0], 10.0)]);
        assert!((a.x[0] - 5.0).abs() < 1e-12 && (a.x[1] - 5.0).abs() < 1e-12);
    }

    #[test]
    fn redundante_nao_atrapalha_e_nao_conflita() {
        let linhas = vec![
            linha(&[1.0, 0.0], 4.0),
            linha(&[0.0, 1.0], 1.0),
            // 2x = 8: o mesmo que a primeira, em outra escala.
            linha(&[2.0, 0.0], 8.0),
        ];
        let a = ajustar(&[0.0, 0.0], &linhas);
        assert_eq!(a.redundantes, vec![2]);
        assert!(a.conflitos.is_empty());
        assert!((a.x[0] - 4.0).abs() < 1e-12 && (a.x[1] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn conflito_fica_de_fora_e_aponta_as_linhas_certas() {
        // Linha 2 = linha 0 + linha 1 (em coeficientes), mas o alvo não bate: conflito.
        let linhas = vec![
            linha(&[1.0, 0.0, 0.0], 1.0),
            linha(&[0.0, 1.0, 0.0], 2.0),
            linha(&[1.0, 1.0, 0.0], 10.0),
        ];
        let a = ajustar(&[0.0, 0.0, 0.0], &linhas);
        assert_eq!(a.aceitas, vec![0, 1]);
        assert_eq!(a.conflitos.len(), 1);
        assert_eq!(a.conflitos[0].linha, 2);
        assert_eq!(a.conflitos[0].depende_de, vec![0, 1]);
        // As aceitas continuam cumpridas.
        assert!((a.x[0] - 1.0).abs() < 1e-12 && (a.x[1] - 2.0).abs() < 1e-12);
    }

    #[test]
    fn conflito_de_duas_linhas_iguais_em_alvo_diferente() {
        let linhas = vec![linha(&[1.0], 5.0), linha(&[1.0], 6.0)];
        let a = ajustar(&[0.0], &linhas);
        assert_eq!(a.aceitas, vec![0]);
        assert_eq!(a.conflitos[0].depende_de, vec![0]);
        assert!((a.x[0] - 5.0).abs() < 1e-12);
    }

    #[test]
    fn linha_sem_coeficientes_e_redundante_ou_conflito() {
        let a = ajustar(&[1.0], &[linha(&[0.0], 0.0), linha(&[0.0], 3.0)]);
        assert_eq!(a.redundantes, vec![0]);
        assert_eq!(a.conflitos.len(), 1);
        assert!(a.conflitos[0].depende_de.is_empty());
        assert_eq!(a.x, vec![1.0]);
    }

    #[test]
    fn linha_com_valor_invalido_vai_para_conflito_sem_dependencia() {
        let a = ajustar(
            &[1.0, 2.0],
            &[linha(&[f64::NAN, 1.0], 3.0), linha(&[1.0], 3.0)],
        );
        assert_eq!(a.conflitos.len(), 2);
        assert!(a.aceitas.is_empty());
        assert_eq!(a.x, vec![1.0, 2.0]);
    }

    #[test]
    fn duzentas_variaveis_cumprem_as_linhas_com_semente_fixa() {
        // Gerador congruencial simples, de semente fixa: o teste é determinístico.
        let mut semente: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut proximo = move || {
            semente = semente
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((semente >> 11) as f64) / ((1u64 << 53) as f64) * 2.0 - 1.0
        };
        let n = 200;
        let x0: Vec<f64> = (0..n).map(|_| proximo() * 100.0).collect();
        let linhas: Vec<Linha> = (0..150)
            .map(|_| Linha {
                coef: (0..n).map(|_| proximo()).collect(),
                alvo: proximo() * 50.0,
                tolerancia: 1e-6,
            })
            .collect();
        let a = ajustar(&x0, &linhas);
        assert_eq!(
            a.aceitas.len(),
            150,
            "todas as linhas aleatórias são independentes"
        );
        assert!(a.conflitos.is_empty() && a.redundantes.is_empty());
        // Tolerância absoluta de 1e-6 (sem escalar pela norma).
        for l in &linhas {
            let lhs = produto(&l.coef, &a.x);
            assert!(
                (lhs - l.alvo).abs() <= 1e-6,
                "linha não cumprida: {lhs} != {}",
                l.alvo
            );
        }
        // x − x0 é combinação das linhas aceitas: o resíduo de projetá-lo nelas é menor que 1e-6.
        let mut base: Vec<Vec<f64>> = Vec::new();
        for &k in &a.aceitas {
            let mut v = linhas[k].coef.clone();
            for q in &base {
                let h = produto(q, &v);
                for (vi, qi) in v.iter_mut().zip(q) {
                    *vi -= h * qi;
                }
            }
            let nv = norma(&v);
            base.push(v.iter().map(|c| c / nv).collect());
        }
        let mut d: Vec<f64> = a.x.iter().zip(&x0).map(|(xi, x0i)| xi - x0i).collect();
        for q in &base {
            let h = produto(q, &d);
            for (di, qi) in d.iter_mut().zip(q) {
                *di -= h * qi;
            }
        }
        assert!(norma(&d) < 1e-6, "resíduo fora das linhas: {}", norma(&d));
    }
}
