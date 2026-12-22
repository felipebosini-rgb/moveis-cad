//! O símbolo 2D de cada eletrodoméstico gerado por código, para a planta: a mesma receita e as mesmas
//! posições do 3D (bocas, zonas, ralo, janela), em traços no plano XY, em mm locais (o mesmo
//! referencial do 3D: a frente em −Y, a base na origem). O contorno é o retângulo exato L × P; o resto
//! são detalhes. Quem desenha (o `cad2d`) põe o objeto na posição e no giro dele e escolhe a camada:
//! o tracejado vale quando a base está acima do plano de corte.

use modelo::{AberturaDaLavadora, ObjetoParametrico, TipoParametrico};

use crate::modelos::{bocas_do_cooktop, bocas_do_fogao, lado_grelha, zona_raio};

/// Se o traço é o contorno do objeto (o retângulo L × P e as linhas de fora) ou um detalhe dentro dele.
/// O desenho da planta dá a cada classe a sua camada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClasseDoTraco {
    Contorno,
    Detalhe,
}

/// Um traço do símbolo, em mm locais (X, Y). Os ângulos dos arcos são em graus, no sentido
/// anti-horário, como no desenho do `modelo`.
#[derive(Clone, Debug, PartialEq)]
pub enum Traco {
    Polilinha {
        pontos: Vec<[f64; 2]>,
        fechada: bool,
        classe: ClasseDoTraco,
    },
    Circulo {
        centro: [f64; 2],
        raio: f64,
        classe: ClasseDoTraco,
    },
    Arco {
        centro: [f64; 2],
        raio: f64,
        inicio_graus: f64,
        fim_graus: f64,
        classe: ClasseDoTraco,
    },
}

/// O símbolo de planta da receita. Mesma receita, mesmos traços.
pub fn simbolo_planta(r: &ObjetoParametrico) -> Vec<Traco> {
    use ClasseDoTraco::{Contorno, Detalhe};
    let [l, p, _] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let mut t = Vec::new();
    t.push(retangulo(-hl, hl, -hp, hp, Contorno));
    match r.tipo {
        TipoParametrico::Geladeira { .. } => {
            // A linha da face das portas (a frente, antes do puxador) e uma diagonal simples: a
            // geladeira não tem a linha da porta nem o X de planta.
            t.push(linha([-hl, -hp + 25.0], [hl, -hp + 25.0], Detalhe));
            t.push(linha([-hl, -hp], [hl, hp], Detalhe));
        }
        TipoParametrico::Fogao { bocas } => {
            t.push(linha([-hl, -hp + 30.0], [hl, -hp + 30.0], Detalhe));
            for b in bocas_do_fogao(r, bocas) {
                t.push(circulo([b.cx, b.cy], 0.22 * lado_grelha(b.celula), Detalhe));
            }
        }
        TipoParametrico::Cooktop { bocas, inducao } => {
            for b in bocas_do_cooktop(r, bocas) {
                let raio = if inducao {
                    zona_raio(b.celula)
                } else {
                    0.22 * lado_grelha(b.celula)
                };
                t.push(circulo([b.cx, b.cy], raio, Detalhe));
            }
        }
        TipoParametrico::Forno => {
            // Cavidade (o corpo, recuado da moldura) e a linha da moldura da frente.
            t.push(retangulo(
                -hl + 25.0,
                hl - 25.0,
                -hp + 42.0,
                hp - 25.0,
                Detalhe,
            ));
            t.push(linha([-hl, -hp + 30.0], [hl, -hp + 30.0], Detalhe));
        }
        TipoParametrico::MicroOndas => {
            t.push(retangulo(
                -hl + 25.0,
                hl - 25.0,
                -hp + 38.0,
                hp - 25.0,
                Detalhe,
            ));
            t.push(linha([-hl, -hp + 30.0], [hl, -hp + 30.0], Detalhe));
        }
        TipoParametrico::Coifa { ilha } => {
            // A saia (o topo dela, a 0 do contorno da base) e a chaminé, com as medidas do 3D.
            if ilha {
                let cw = 150.0_f64.min(hl - 100.0);
                let cd = 100.0_f64.min(hp - 100.0);
                t.push(retangulo(
                    -(hl - 100.0),
                    hl - 100.0,
                    -(hp - 100.0),
                    hp - 100.0,
                    Detalhe,
                ));
                t.push(retangulo(-cw, cw, -cd, cd, Detalhe));
            } else {
                let cw = 180.0_f64.min(hl - 80.0);
                let cd = 120.0_f64.min(p - 60.0);
                t.push(retangulo(-(hl - 80.0), hl - 80.0, -hp + 60.0, hp, Detalhe));
                t.push(retangulo(-cw, cw, hp - cd, hp, Detalhe));
            }
        }
        TipoParametrico::LavaLoucas => {
            // Duas linhas: a face da porta e o rodapé, recuado 36 mm atrás dela. Sem círculo.
            t.push(linha([-hl, -hp + 30.0], [hl, -hp + 30.0], Detalhe));
            t.push(linha([-hl, -hp + 66.0], [hl, -hp + 66.0], Detalhe));
        }
        TipoParametrico::Lavadora { abertura } => {
            let frente = match abertura {
                AberturaDaLavadora::Frontal => -hp + 30.0,
                AberturaDaLavadora::Superior => -hp + 8.0,
            };
            t.push(linha([-hl, frente], [hl, frente], Detalhe));
            t.push(circulo([0.0, 0.0], 0.7 * hl.min(hp), Detalhe));
        }
        TipoParametrico::Secadora => {
            t.push(linha([-hl, -hp + 30.0], [hl, -hp + 30.0], Detalhe));
            t.push(circulo([0.0, 0.0], 0.7 * hl.min(hp), Detalhe));
        }
        TipoParametrico::Tanque { .. } => {
            // Cuba de cantos arredondados (40 mm de parede) e o ralo, atrás da rampa.
            arredondado(
                &mut t,
                -hl + 40.0,
                hl - 40.0,
                -hp + 40.0,
                hp - 40.0,
                40.0,
                Detalhe,
            );
            t.push(circulo([0.0, hp - 70.0], 20.0, Detalhe));
        }
        TipoParametrico::Televisor { com_pe } => {
            // A linha da tela: na frente do painel (com pé) ou na face da moldura (na parede).
            let y = if com_pe {
                let fundo = (p * 0.5).min(60.0);
                hp - fundo - 3.0
            } else {
                -hp + 3.0
            };
            t.push(linha([-hl + 8.0, y], [hl - 8.0, y], Detalhe));
        }
        TipoParametrico::ArCondicionado => {
            // A curva da frente é no perfil (Y, Z) do 3D: ao longo da largura ela é reta, em −hp.
            t.push(linha([-hl, -hp], [hl, -hp], Detalhe));
        }
    }
    t
}

/// O retângulo de `x0..x1` por `y0..y1`, fechado.
fn retangulo(x0: f64, x1: f64, y0: f64, y1: f64, classe: ClasseDoTraco) -> Traco {
    Traco::Polilinha {
        pontos: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
        fechada: true,
        classe,
    }
}

fn linha(a: [f64; 2], b: [f64; 2], classe: ClasseDoTraco) -> Traco {
    Traco::Polilinha {
        pontos: vec![a, b],
        fechada: false,
        classe,
    }
}

fn circulo(centro: [f64; 2], raio: f64, classe: ClasseDoTraco) -> Traco {
    Traco::Circulo {
        centro,
        raio,
        classe,
    }
}

/// Um retângulo de cantos arredondados (raio `r`): quatro retas e quatro arcos de um quarto de volta.
fn arredondado(
    t: &mut Vec<Traco>,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    r: f64,
    classe: ClasseDoTraco,
) {
    t.push(linha([x0 + r, y0], [x1 - r, y0], classe));
    t.push(linha([x1, y0 + r], [x1, y1 - r], classe));
    t.push(linha([x1 - r, y1], [x0 + r, y1], classe));
    t.push(linha([x0, y1 - r], [x0, y0 + r], classe));
    let quartos = [
        ([x1 - r, y0 + r], -90.0),
        ([x1 - r, y1 - r], 0.0),
        ([x0 + r, y1 - r], 90.0),
        ([x0 + r, y0 + r], 180.0),
    ];
    for (centro, inicio) in quartos {
        t.push(Traco::Arco {
            centro,
            raio: r,
            inicio_graus: inicio,
            fim_graus: inicio + 90.0,
            classe,
        });
    }
}
