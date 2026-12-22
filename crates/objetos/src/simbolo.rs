//! O símbolo 2D de cada eletrodoméstico gerado por código, para a planta: a mesma receita e as mesmas
//! posições do 3D (bocas, zonas, ralo, janela), em traços no plano XY, em mm locais (o mesmo
//! referencial do 3D: a frente em −Y, a base na origem). O contorno é o retângulo exato L × P; o resto
//! são detalhes. Quem desenha (o `cad2d`) põe o objeto na posição e no giro dele e escolhe a camada:
//! o tracejado vale quando a base está acima do plano de corte.

use modelo::{
    AberturaDaLavadora, FormaDaCuba, MontagemDaTorneira, ObjetoParametrico, TipoParametrico,
};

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
    // O envelope L × P só vale para as peças retangulares; as redondas e as de forma própria desenham o
    // próprio contorno (PR 7, I7).
    if tem_envelope_retangular(&r.tipo) {
        t.push(retangulo(-hl, hl, -hp, hp, Contorno));
    }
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
        TipoParametrico::Bacia { com_caixa } => simbolo_da_bacia(&mut t, (hl, hp), com_caixa),
        TipoParametrico::CubaDeBanheiro { forma } => {
            simbolo_da_cuba(&mut t, (hl, hp), forma);
        }
        TipoParametrico::Lavatorio { .. } => {
            // A borda externa com o canto arredondado do 3D (60 mm) e, por dentro, a bacia (40 mm de parede,
            // canto de 20). A coluna fica embaixo da cuba e não aparece de cima: não se desenha (M5).
            arredondado(&mut t, -hl, hl, -hp, hp, 60.0, Contorno);
            arredondado(
                &mut t,
                -hl + 40.0,
                hl - 40.0,
                -hp + 40.0,
                hp - 40.0,
                20.0,
                Detalhe,
            );
            t.push(circulo([0.0, 0.0], 18.0, Detalhe));
        }
        TipoParametrico::PiaDeCozinha { duas_cubas } => {
            // Borda de 15 mm, de canto 60 por fora (45 por dentro); a cuba por dentro, de canto 30 (como
            // no 3D, I3 da segunda rodada). A divisória e o ralo de cada cuba no centro dela.
            arredondado(&mut t, -hl, hl, -hp, hp, 60.0, Contorno);
            arredondado(
                &mut t,
                -hl + 15.0,
                hl - 15.0,
                -hp + 15.0,
                hp - 15.0,
                45.0,
                Detalhe,
            );
            arredondado(
                &mut t,
                -hl + 30.0,
                hl - 30.0,
                -hp + 30.0,
                hp - 30.0,
                30.0,
                Detalhe,
            );
            if duas_cubas {
                t.push(linha([0.0, -hp + 30.0], [0.0, hp - 30.0], Detalhe));
                for cx in [-hl / 2.0, hl / 2.0] {
                    t.push(circulo([cx, 0.0], 18.0, Detalhe));
                }
            } else {
                t.push(circulo([0.0, 0.0], 18.0, Detalhe));
            }
        }
        TipoParametrico::Torneira { montagem } => match montagem {
            MontagemDaTorneira::BancadaBaixa | MontagemDaTorneira::BancadaAlta => {
                // Base redonda com a coluna, e o bico como uma linha até a frente.
                // A base tem a meia largura e encosta no fundo (como no 3D); a coluna é 0,8 dela.
                let yc = hp - hl;
                t.push(circulo([0.0, yc], hl, Contorno));
                t.push(circulo([0.0, yc], 0.8 * hl, Detalhe));
                t.push(linha([0.0, yc], [0.0, -hp], Detalhe));
            }
            MontagemDaTorneira::Parede => {
                // A placa na parede (no fundo) e o bico que sai dela para a frente.
                t.push(retangulo(-hl, hl, hp - 20.0, hp, Contorno));
                t.push(linha([0.0, hp - 20.0], [0.0, -hp], Detalhe));
            }
        },
        TipoParametrico::Chuveiro { de_parede } => {
            // A cabeça vista de cima (um círculo de diâmetro L, na frente); o braço até a parede, se é de parede.
            if de_parede {
                // O braço vai até a placa (80 × 20, na parede): a placa é o que encosta na parede (menor 2).
                let yc = -hp + hl;
                t.push(circulo([0.0, yc], hl, Contorno));
                t.push(linha([0.0, yc + hl], [0.0, hp - 20.0], Detalhe));
                t.push(retangulo(-40.0, 40.0, hp - 20.0, hp, Contorno));
            } else {
                t.push(elipse_traco([0.0, 0.0], hl, hp, Contorno));
            }
        }
        TipoParametrico::BoxDeVidro { de_canto } => {
            // Canto: um L de vidro (na frente e à esquerda, de contorno) e outro L de trilho por dentro, 6 mm
            // afastado; o fundo e a direita ficam abertos (I3 da segunda rodada).
            if de_canto {
                t.push(Traco::Polilinha {
                    pontos: vec![
                        [-hl + 4.0, hp - 8.0],
                        [-hl + 4.0, -hp + 4.0],
                        [hl - 8.0, -hp + 4.0],
                    ],
                    fechada: false,
                    classe: Contorno,
                });
                t.push(Traco::Polilinha {
                    pontos: vec![
                        [-hl + 10.0, hp - 8.0],
                        [-hl + 10.0, -hp + 10.0],
                        [hl - 8.0, -hp + 10.0],
                    ],
                    fechada: false,
                    classe: Detalhe,
                });
            } else {
                t.push(linha([-hl + 8.0, -6.0], [8.0, -6.0], Detalhe));
                t.push(linha([-8.0, 6.0], [hl - 8.0, 6.0], Detalhe));
            }
        }
        TipoParametrico::Banheira { de_embutir } => {
            // O contorno externo (raio 150) e, por dentro, a parede: 40 mm, mais a borda de 15 mm no embutido
            // (raio 150 − folga − 40), como no 3D. O ralo tem 18 de raio, como no 3D.
            let folga = if de_embutir { 15.0 } else { 0.0 };
            arredondado(&mut t, -hl, hl, -hp, hp, 150.0, Contorno);
            arredondado(
                &mut t,
                -hl + folga + 40.0,
                hl - folga - 40.0,
                -hp + folga + 40.0,
                hp - folga - 40.0,
                150.0 - folga - 40.0,
                Detalhe,
            );
            t.push(circulo([hl - 200.0, 0.0], 18.0, Detalhe));
        }
    }
    t
}

/// Se a peça tem o retângulo L × P como contorno. Só as retangulares (eletrodomésticos e box reto): as
/// redondas, as de canto arredondado (pia, cuba embutida) e as de forma própria desenham a forma delas
/// (PR 7, I7).
fn tem_envelope_retangular(tipo: &TipoParametrico) -> bool {
    !matches!(
        tipo,
        TipoParametrico::Bacia { .. }
            | TipoParametrico::CubaDeBanheiro {
                forma: FormaDaCuba::ApoioRedonda | FormaDaCuba::ApoioRetangular,
            }
            | TipoParametrico::Lavatorio { .. }
            | TipoParametrico::Torneira { .. }
            | TipoParametrico::Chuveiro { .. }
            | TipoParametrico::BoxDeVidro { de_canto: true }
            | TipoParametrico::Banheira { .. }
            | TipoParametrico::PiaDeCozinha { .. }
            | TipoParametrico::CubaDeBanheiro {
                forma: FormaDaCuba::Embutir,
            }
    )
}

/// A bacia: o contorno é a planta em D do corpo traseiro (a frente é a elipse do vaso e, atrás, os lados
/// retos até a parede), nas duas bacias, como no 3D (PR 7, terceira rodada). Por dentro, o assento; na
/// caixa acoplada, o retângulo da caixa no fundo (também contorno).
fn simbolo_da_bacia(t: &mut Vec<Traco>, (hl, hp): (f64, f64), com_caixa: bool) {
    let (rx, ry, cy, fim) = crate::loucas::geometria_da_bacia(hl, hp, com_caixa);
    t.push(Traco::Polilinha {
        pontos: crate::loucas::planta_em_d(cy, rx, ry, hp),
        fechada: true,
        classe: ClasseDoTraco::Contorno,
    });
    t.push(elipse_traco(
        [0.0, cy],
        rx - 8.0,
        ry - 8.0,
        ClasseDoTraco::Detalhe,
    ));
    if com_caixa {
        t.push(retangulo(-hl, hl, fim, hp, ClasseDoTraco::Contorno));
    }
}

/// A cuba de banheiro: redonda (elipse com o ralo), retangular de apoio ou de embutir (retângulo com a
/// borda e o ralo no centro).
fn simbolo_da_cuba(t: &mut Vec<Traco>, (hl, hp): (f64, f64), forma: FormaDaCuba) {
    use ClasseDoTraco::Detalhe;
    match forma {
        FormaDaCuba::ApoioRedonda => {
            t.push(elipse_traco([0.0, 0.0], hl, hp, ClasseDoTraco::Contorno));
            t.push(elipse_traco([0.0, 0.0], hl - 30.0, hp - 30.0, Detalhe));
        }
        FormaDaCuba::ApoioRetangular => {
            // Canto de 40 mm por fora (como no 3D) e, por dentro, a parede de 35 mm (canto de 5).
            arredondado(t, -hl, hl, -hp, hp, 40.0, ClasseDoTraco::Contorno);
            arredondado(
                t,
                -hl + 35.0,
                hl - 35.0,
                -hp + 35.0,
                hp - 35.0,
                5.0,
                Detalhe,
            );
        }
        FormaDaCuba::Embutir => {
            // A borda (canto 60 por fora, 45 por dentro) e a cuba por dentro (canto 30), como no 3D.
            arredondado(t, -hl, hl, -hp, hp, 60.0, ClasseDoTraco::Contorno);
            arredondado(
                t,
                -hl + 15.0,
                hl - 15.0,
                -hp + 15.0,
                hp - 15.0,
                45.0,
                Detalhe,
            );
            arredondado(
                t,
                -hl + 30.0,
                hl - 30.0,
                -hp + 30.0,
                hp - 30.0,
                30.0,
                Detalhe,
            );
        }
    }
    t.push(circulo([0.0, 0.0], 18.0, Detalhe));
}

/// Uma elipse de semieixos `rx` e `ry`, fechada, como polilinha de 48 pontos.
fn elipse_traco(c: [f64; 2], rx: f64, ry: f64, classe: ClasseDoTraco) -> Traco {
    Traco::Polilinha {
        pontos: crate::loucas::elipse(c, rx, ry, crate::loucas::LADOS_CURVA),
        fechada: true,
        classe,
    }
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
