//! Bench manual da medição de um modelo grande (fora da bateria padrão: `#[ignore]`).
//!
//! Gera uma cena sintética em memória: 2.000 definições (cada uma uma chapa de 948 triângulos) e N
//! nós, cada um apontando para uma definição e posto numa grade de translações. Mede com `montar`
//! e imprime o tempo, quantos nós viraram candidata e se terminou (ou o erro).
//!
//! Rodar (release, que é o caminho do relatório):
//!
//! ```text
//! cargo test --release -p importador --test medicao_grande -- --ignored --nocapture
//! ```

use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, Opcoes, montar};
use std::time::Instant;

const DEFINICOES: usize = 2_000;
/// Chapa tesselada de 16 x 13 células (384 x 273 mm), 18 mm de espessura: topo, fundo e laterais.
/// São 948 triângulos por definição (~1,9 M no total, como no bench antigo).
const COLUNAS: usize = 16;
const LINHAS: usize = 13;
const ESPESSURA: f64 = 18.0;

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

fn chapa() -> Vec<Triangulo> {
    let p = |i: usize, j: usize, z: f64| [i as f64 * 24.0, j as f64 * 21.0, z];
    let mut t = Vec::new();
    let mut quad = |a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]| {
        for posicoes in [[a, b, c], [a, c, d]] {
            t.push(Triangulo {
                posicoes,
                uvs: None,
                uv_para_veio: true,
                material: None,
            });
        }
    };
    for j in 0..LINHAS {
        for i in 0..COLUNAS {
            quad(
                p(i, j, ESPESSURA),
                p(i + 1, j, ESPESSURA),
                p(i + 1, j + 1, ESPESSURA),
                p(i, j + 1, ESPESSURA),
            );
            quad(
                p(i, j, 0.0),
                p(i, j + 1, 0.0),
                p(i + 1, j + 1, 0.0),
                p(i + 1, j, 0.0),
            );
        }
    }
    for i in 0..COLUNAS {
        for y in [0, LINHAS] {
            quad(
                p(i, y, 0.0),
                p(i + 1, y, 0.0),
                p(i + 1, y, ESPESSURA),
                p(i, y, ESPESSURA),
            );
        }
    }
    for j in 0..LINHAS {
        for x in [0, COLUNAS] {
            quad(
                p(x, j, 0.0),
                p(x, j + 1, 0.0),
                p(x, j + 1, ESPESSURA),
                p(x, j, ESPESSURA),
            );
        }
    }
    t
}

/// Cena com `nos` nós: o nó `k` usa a definição `k % DEFINICOES` e fica numa grade de 700 x 500 mm.
fn cena_sintetica(nos: usize) -> CenaBruta {
    let malhas = (0..DEFINICOES)
        .map(|_| Malha {
            nome: None,
            triangulos: chapa(),
            extras: None,
        })
        .collect();
    let nos_brutos = (0..nos)
        .map(|k| {
            let mut matriz = IDENTIDADE;
            matriz[12] = (k % 100) as f64 * 700.0;
            matriz[13] = ((k / 100) % 100) as f64 * 500.0;
            NoBruto {
                nome: None,
                filhos: Vec::new(),
                matriz_local: matriz,
                malha: Some(k % DEFINICOES),
                extras: None,
            }
        })
        .collect();
    CenaBruta {
        formato: Formato::Obj,
        nos: nos_brutos,
        raizes: (0..nos).collect(),
        malhas,
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    }
}

fn medir_e_imprimir(rotulo: &str, nos: usize) {
    let nos_triangulos = nos * chapa().len();
    let bruta = cena_sintetica(nos);
    let inicio = Instant::now();
    let resultado = montar(bruta, &Opcoes::default());
    let tempo = inicio.elapsed();
    match resultado {
        Ok(cena) => {
            let com_candidata = cena.nos.iter().filter(|n| n.candidata.is_some()).count();
            println!(
                "{rotulo}: {nos} nós ({nos_triangulos} triângulos nas cópias): terminou em {:.2} s; \
                 nós com candidata: {com_candidata}; medição incompleta: {:?}",
                tempo.as_secs_f64(),
                cena.medicao_incompleta,
            );
        }
        Err(erro) => println!(
            "{rotulo}: {nos} nós ({nos_triangulos} triângulos nas cópias): ERRO em {:.2} s: {erro}",
            tempo.as_secs_f64()
        ),
    }
}

#[test]
#[ignore = "bench manual: rodar em release com --ignored --nocapture"]
fn medicao_de_modelo_grande() {
    // 20 mil nós: cerca de 19 M triângulos somados nas medições (abaixo do limite antigo de 20 M).
    medir_e_imprimir("A (20 mil nós)", 20_000);
    // 24,2 mil nós: cerca de 23 M triângulos somados (acima do limite antigo de 20 M, que dava erro).
    medir_e_imprimir("B (24,2 mil nós)", 24_200);
}
