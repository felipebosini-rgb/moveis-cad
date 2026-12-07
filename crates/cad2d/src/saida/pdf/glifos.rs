//! As letras como **formas reaproveitadas** (Form XObjects): uma forma por caractere do documento,
//! com o contorno exato da Liberation Sans, e cada letra do desenho é só uma chamada (`Do`) com a
//! posição.
//!
//! Por que não desenhar o contorno de cada letra no conteúdo: uma prancha A0 com 5 000 móveis tem
//! 130 mil letras, e um contorno de letra em retas pesa cerca de 1 KB no arquivo (as medidas: o
//! conteúdo da A0 de 500 paredes e 5 000 móveis passava de 118 MB). A forma guarda o contorno uma
//! vez por caractere e a letra custa 40 bytes. De quebra, o contorno vai **exato**: as curvas da
//! fonte (de segundo grau, convertidas sem perda em Béziers cúbicas) em vez de ligadas em retas.
//!
//! Cada forma está em **milésimos da altura do texto**, com a origem na origem da letra e a linha
//! de base em `y = 0` (a forma leva `/Matrix [0,001 0 0 0,001 0 0]`, que leva isso para
//! múltiplos da altura). A página põe a matriz do trecho (escala, giro, base) uma vez e cada letra
//! só se desloca em `x` (ver [`pagina`](super::pagina)). A cor é a do preenchimento no momento do
//! `Do` (as formas não escolhem cor).

use std::collections::HashMap;

use pdf_writer::Content;

use crate::fonte::{Comando, Fonte};

/// Quantas unidades da forma valem uma altura de texto.
pub(super) const UNIDADES_POR_ALTURA: f64 = 1000.0;

/// Uma forma de letra pronta para virar objeto do PDF.
pub(super) struct Glifo {
    /// O contorno (`m l c h` e `f*`).
    pub conteudo: Vec<u8>,
    /// A caixa `[x mín, y mín, x máx, y máx]` da forma, em unidades dela.
    pub caixa: [f32; 4],
}

/// As formas do documento, na ordem em que cada caractere aparece pela primeira vez.
#[derive(Default)]
pub(super) struct Glifos {
    indices: HashMap<char, Option<usize>>,
    formas: Vec<Glifo>,
}

impl Glifos {
    /// O índice da forma do caractere, ou `None` se ele não tem contorno (espaço e parecidos).
    pub(super) fn indice(&mut self, c: char) -> Option<usize> {
        if let Some(&i) = self.indices.get(&c) {
            return i;
        }
        let i = Fonte::padrao()
            .contorno(c)
            .and_then(|ct| construir(&ct.comandos))
            .map(|g| {
                self.formas.push(g);
                self.formas.len() - 1
            });
        self.indices.insert(c, i);
        i
    }

    pub(super) fn quantas(&self) -> usize {
        self.formas.len()
    }

    pub(super) fn forma(&self, i: usize) -> &Glifo {
        &self.formas[i]
    }
}

/// Um número da forma, com 2 casas (0,00001 da altura do texto).
fn n(x: f64) -> f32 {
    ((x * UNIDADES_POR_ALTURA * 100.0).round() / 100.0) as f32
}

fn construir(comandos: &[Comando]) -> Option<Glifo> {
    let mut c = Content::new();
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let mut cobrir = |x: f64, y: f64| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    let mut ultimo = (0.0_f64, 0.0_f64);
    let mut aberto = false;
    let mut desenhou = false;
    for cmd in comandos {
        match *cmd {
            Comando::Mover(x, y) => {
                if aberto {
                    c.close_path();
                }
                c.move_to(n(x), n(y));
                cobrir(x, y);
                ultimo = (x, y);
                aberto = true;
            }
            Comando::Linha(x, y) => {
                c.line_to(n(x), n(y));
                cobrir(x, y);
                ultimo = (x, y);
                desenhou = true;
            }
            Comando::Quadratica(cx, cy, x, y) => {
                // Segundo grau em terceiro grau, sem perda.
                let c1 = (
                    ultimo.0 + 2.0 / 3.0 * (cx - ultimo.0),
                    ultimo.1 + 2.0 / 3.0 * (cy - ultimo.1),
                );
                let c2 = (x + 2.0 / 3.0 * (cx - x), y + 2.0 / 3.0 * (cy - y));
                c.cubic_to(n(c1.0), n(c1.1), n(c2.0), n(c2.1), n(x), n(y));
                cobrir(cx, cy);
                cobrir(x, y);
                ultimo = (x, y);
                desenhou = true;
            }
            Comando::Cubica(ax, ay, bx, by, x, y) => {
                c.cubic_to(n(ax), n(ay), n(bx), n(by), n(x), n(y));
                cobrir(ax, ay);
                cobrir(bx, by);
                cobrir(x, y);
                ultimo = (x, y);
                desenhou = true;
            }
            Comando::Fechar => {
                if aberto {
                    c.close_path();
                    aberto = false;
                }
            }
        }
    }
    if !desenhou || !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
        return None;
    }
    if aberto {
        c.close_path();
    }
    c.fill_even_odd();
    let folga = 1.0;
    Some(Glifo {
        conteudo: c.finish().to_vec(),
        caixa: [
            (x0 * UNIDADES_POR_ALTURA - folga).floor() as f32,
            (y0 * UNIDADES_POR_ALTURA - folga).floor() as f32,
            (x1 * UNIDADES_POR_ALTURA + folga).ceil() as f32,
            (y1 * UNIDADES_POR_ALTURA + folga).ceil() as f32,
        ],
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn letra_tem_forma_e_espaco_nao() {
        let mut g = Glifos::default();
        assert_eq!(g.indice('o'), Some(0));
        assert_eq!(g.indice(' '), None);
        assert_eq!(g.indice('o'), Some(0), "a mesma letra, a mesma forma");
        assert_eq!(g.indice('ç'), Some(1));
        assert_eq!(g.quantas(), 2);
        let f = g.forma(0);
        let texto = String::from_utf8_lossy(&f.conteudo);
        assert!(texto.trim_end().ends_with("f*"), "{texto}");
        assert!(texto.contains(" c\n"), "o `o` tem curvas: {texto}");
        // A caixa de um `o` fica dentro de 0..1 altura (de 0 a 1000 unidades, com folga).
        assert!(
            f.caixa[0] > -200.0 && f.caixa[2] < 1000.0 && f.caixa[3] < 1100.0,
            "{:?}",
            f.caixa
        );
    }

    #[test]
    fn contorno_vazio_nao_vira_forma() {
        assert!(construir(&[]).is_none());
        assert!(construir(&[Comando::Mover(0.0, 0.0), Comando::Fechar]).is_none());
    }

    #[test]
    fn quadratica_vira_cubica_sem_perda() {
        // A cúbica de pontos de controle P0 + 2/3 (Q - P0) e P1 + 2/3 (Q - P1) é a mesma curva:
        // no meio (t = 0,5) as duas dão o mesmo ponto.
        let g = construir(&[
            Comando::Mover(0.0, 0.0),
            Comando::Quadratica(0.5, 1.0, 1.0, 0.0),
            Comando::Fechar,
        ])
        .unwrap();
        let texto = String::from_utf8_lossy(&g.conteudo).into_owned();
        let c: Vec<f64> = texto
            .lines()
            .find(|l| l.ends_with(" c"))
            .unwrap()
            .split_whitespace()
            .take(6)
            .map(|v| v.parse().unwrap())
            .collect();
        let (c1, c2) = ((c[0], c[1]), (c[2], c[3]));
        let meio = (
            (0.0 + 3.0 * c1.0 + 3.0 * c2.0 + 1000.0) / 8.0,
            (0.0 + 3.0 * c1.1 + 3.0 * c2.1 + 0.0) / 8.0,
        );
        // Quadrática em t = 0,5: (P0 + 2Q + P1) / 4 = (500, 500).
        assert!(
            (meio.0 - 500.0).abs() < 0.01 && (meio.1 - 500.0).abs() < 0.01,
            "{meio:?}"
        );
    }
}
