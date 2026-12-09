//! Forma das usinagens: retângulo envolvente na face e profundidade efetiva.
//!
//! Todas as contas são em inteiros de 64 bits (ou 128 nos quadrados), a partir de micrômetros,
//! para não estourar com medidas enormes. O retângulo é guardado com as coordenadas **em
//! dobro** (meio micrômetro vira 1), porque o raio de um furo de diâmetro ímpar em
//! micrômetros cai no meio.

use modelo::{Dimensoes, Face, Medida, Usinagem};

/// Retângulo numa face, com as coordenadas em dobro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Retangulo {
    pub(super) x0: i64,
    pub(super) y0: i64,
    pub(super) x1: i64,
    pub(super) y1: i64,
}

/// O dobro de uma medida, em micrômetros.
pub(super) fn dobro(m: Medida) -> i64 {
    2 * i64::from(m.um())
}

/// Metade de um valor em dobro, arredondada para baixo.
pub(super) fn metade_para_baixo(v: i64) -> i64 {
    v.div_euclid(2)
}

/// Metade de um valor em dobro, arredondada para cima.
pub(super) fn metade_para_cima(v: i64) -> i64 {
    v.saturating_add(1).div_euclid(2)
}

/// Converte micrômetros de 64 bits em [`Medida`], saturando.
pub(super) fn medida(v: i64) -> Medida {
    Medida::de_um(i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX }))
}

/// A face e o retângulo envolvente da usinagem nessa face. Para o furo é o quadrado que
/// circunscreve o círculo; para o rasgo, o retângulo do rasgo (o envolvente, se for
/// inclinado); para rebaixo e recorte, o retângulo envolvente do contorno. `None` se o
/// contorno é vazio.
pub(super) fn retangulo(u: &Usinagem) -> Option<(Face, Retangulo)> {
    match u {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            ..
        } => {
            let r = i64::from(diametro.um()).max(0);
            let (cx, cy) = (dobro(*x), dobro(*y));
            Some((
                *face,
                Retangulo {
                    x0: cx.saturating_sub(r),
                    y0: cy.saturating_sub(r),
                    x1: cx.saturating_add(r),
                    y1: cy.saturating_add(r),
                },
            ))
        }
        Usinagem::Rasgo {
            face,
            de,
            ate,
            largura,
            ..
        } => {
            let meia = i64::from(largura.um()).max(0);
            let (ax, ay, bx, by) = (dobro(de.x), dobro(de.y), dobro(ate.x), dobro(ate.y));
            let r = if ax == bx {
                Retangulo {
                    x0: ax.saturating_sub(meia),
                    x1: ax.saturating_add(meia),
                    y0: ay.min(by),
                    y1: ay.max(by),
                }
            } else if ay == by {
                Retangulo {
                    x0: ax.min(bx),
                    x1: ax.max(bx),
                    y0: ay.saturating_sub(meia),
                    y1: ay.saturating_add(meia),
                }
            } else {
                rasgo_inclinado(ax, ay, bx, by, meia)
            };
            Some((*face, r))
        }
        Usinagem::Rebaixo { face, contorno, .. } => {
            envolvente(contorno.iter().map(|p| (dobro(p.x), dobro(p.y)))).map(|r| (*face, r))
        }
        Usinagem::Recorte { contorno, .. } => {
            envolvente(contorno.iter().map(|p| (dobro(p.x), dobro(p.y))))
                .map(|r| (Face::Principal, r))
        }
    }
}

/// Envolvente do retângulo girado de um rasgo diagonal, arredondada para fora.
fn rasgo_inclinado(ax: i64, ay: i64, bx: i64, by: i64, meia: i64) -> Retangulo {
    // As conversões são aproximadas; os valores cabem folgados na mantissa de um f64.
    let (fax, fay, fbx, fby) = (ax as f64, ay as f64, bx as f64, by as f64);
    let (dx, dy) = (fbx - fax, fby - fay);
    let comprimento = dx.hypot(dy);
    let (nx, ny) = if comprimento > 0.0 {
        (
            -dy / comprimento * meia as f64,
            dx / comprimento * meia as f64,
        )
    } else {
        (0.0, 0.0)
    };
    let xs = [fax + nx, fax - nx, fbx + nx, fbx - nx];
    let ys = [fay + ny, fay - ny, fby + ny, fby - ny];
    let minimo = |v: &[f64; 4]| v.iter().copied().fold(f64::INFINITY, f64::min);
    let maximo = |v: &[f64; 4]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // `as` satura nos limites do i64 e converte NaN em zero.
    Retangulo {
        x0: minimo(&xs).floor() as i64,
        y0: minimo(&ys).floor() as i64,
        x1: maximo(&xs).ceil() as i64,
        y1: maximo(&ys).ceil() as i64,
    }
}

fn envolvente(pontos: impl Iterator<Item = (i64, i64)>) -> Option<Retangulo> {
    let mut r: Option<Retangulo> = None;
    for (x, y) in pontos {
        r = Some(match r {
            None => Retangulo {
                x0: x,
                y0: y,
                x1: x,
                y1: y,
            },
            Some(r) => Retangulo {
                x0: r.x0.min(x),
                y0: r.y0.min(y),
                x1: r.x1.max(x),
                y1: r.y1.max(y),
            },
        });
    }
    r
}

/// A profundidade efetiva da usinagem, em micrômetros, limitada ao que a peça tem na direção
/// dela. Furo passante e recorte atravessam a peça inteira. Profundidade negativa vale zero.
pub(super) fn profundidade_efetiva(u: &Usinagem, d: Dimensoes) -> i64 {
    let (atravessada, pedida) = match u {
        Usinagem::Furo {
            face,
            passante,
            profundidade,
            ..
        } => {
            let a = i64::from(face.espessura_atravessada(d).um());
            (
                a,
                if *passante {
                    a
                } else {
                    i64::from(profundidade.um())
                },
            )
        }
        Usinagem::Rasgo {
            face, profundidade, ..
        }
        | Usinagem::Rebaixo {
            face, profundidade, ..
        } => (
            i64::from(face.espessura_atravessada(d).um()),
            i64::from(profundidade.um()),
        ),
        Usinagem::Recorte { .. } => {
            let a = i64::from(d.espessura.um());
            (a, a)
        }
    };
    pedida.clamp(0, atravessada.max(0))
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{OrigemUsinagem, Ponto2};

    fn mm(v: i32) -> Medida {
        Medida::de_decimos(v * 10)
    }

    #[test]
    fn furo_vira_quadrado_em_dobro() {
        let u = Usinagem::Furo {
            face: Face::Principal,
            x: mm(10),
            y: mm(20),
            diametro: mm(5),
            profundidade: mm(1),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        };
        let (face, r) = retangulo(&u).expect("furo tem retângulo");
        assert_eq!(face, Face::Principal);
        // Em dobro: centro 20000, raio 2,5 mm = 5000 em dobro.
        assert_eq!((r.x0, r.x1, r.y0, r.y1), (15_000, 25_000, 35_000, 45_000));
    }

    #[test]
    fn rasgo_reto_e_inclinado() {
        let reto = Usinagem::Rasgo {
            face: Face::Principal,
            de: Ponto2::novo(mm(0), mm(18)),
            ate: Ponto2::novo(mm(720), mm(18)),
            largura: mm(6),
            profundidade: mm(8),
            origem: OrigemUsinagem::Receita,
        };
        let (_, r) = retangulo(&reto).expect("retângulo");
        assert_eq!(r.y0, 2 * 15_000);
        assert_eq!(r.y1, 2 * 21_000);
        let inclinado = Usinagem::Rasgo {
            face: Face::Principal,
            de: Ponto2::novo(mm(0), mm(0)),
            ate: Ponto2::novo(mm(100), mm(100)),
            largura: mm(10),
            profundidade: mm(8),
            origem: OrigemUsinagem::Receita,
        };
        let (_, r) = retangulo(&inclinado).expect("retângulo");
        assert!(r.x0 < 0 && r.x1 > 2 * 100_000);
    }

    #[test]
    fn contorno_vazio_nao_tem_retangulo() {
        let u = Usinagem::Recorte {
            contorno: vec![],
            origem: OrigemUsinagem::Manual,
            fita: None,
        };
        assert!(retangulo(&u).is_none());
    }
}
