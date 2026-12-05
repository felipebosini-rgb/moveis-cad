//! Tipos de linha: os traços e espaços de um [`TipoLinha`](crate::documento::TipoLinha)
//! aplicados a um caminho de retas e arcos.
//!
//! # Regras
//!
//! - O padrão do tipo de linha (traço > 0, espaço < 0, ponto = 0, em unidades do desenho) é
//!   multiplicado por `$LTSCALE` do documento e pela escala de tipo da entidade (grupo 48; zero,
//!   negativa ou não finita vale 1). A escala de inserção do bloco **não** entra: o desenho do
//!   traço é medido nas coordenadas finais, como o AutoCAD faz.
//! - O padrão começa com o primeiro elemento no começo do caminho e **continua** de uma peça
//!   para a seguinte (num polilinha o traço dobra a esquina); cada entidade recomeça o padrão.
//! - Um ponto (elemento 0) vira um segmento de comprimento zero.
//! - Tipo de linha que não existe, sem elementos ou com período zero: contínuo. Padrão com
//!   traços demais para o caminho (mais que `teto_de_tracos`): contínuo, com aviso.
//! - O arco é dividido em arcos menores (não em retas), na medida do comprimento do arco.

use modelo::Ponto2D;

/// Uma peça de um caminho, em coordenadas finais.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Peca {
    Reta {
        a: Ponto2D,
        b: Ponto2D,
    },
    /// Arco de `inicio` a `fim` graus, anti-horário. `inverso`: o caminho anda de `fim` para
    /// `inicio` (sentido horário). `circulo`: círculo inteiro.
    Arco {
        centro: Ponto2D,
        raio: f64,
        inicio: f64,
        fim: f64,
        inverso: bool,
        circulo: bool,
    },
}

/// Varredura (graus, positiva) de um arco de `inicio` a `fim` anti-horário; zero vale volta
/// inteira.
pub fn varredura(inicio: f64, fim: f64, circulo: bool) -> f64 {
    if circulo {
        return 360.0;
    }
    let v = super::geometria::normalizar(fim - inicio);
    if v == 0.0 { 360.0 } else { v }
}

impl Peca {
    /// Comprimento da peça.
    pub fn comprimento(&self) -> f64 {
        match *self {
            Peca::Reta { a, b } => (b.x - a.x).hypot(b.y - a.y),
            Peca::Arco {
                raio,
                inicio,
                fim,
                circulo,
                ..
            } => raio * varredura(inicio, fim, circulo).to_radians(),
        }
    }
}

/// O padrão escalado: elementos (positivo traço, negativo espaço, zero ponto) e o período.
#[derive(Clone, Debug, PartialEq)]
pub struct Padrao {
    pub elementos: Vec<f64>,
    pub periodo: f64,
}

impl Padrao {
    /// O padrão de um tipo de linha com a escala dada, ou `None` se vale contínuo (sem
    /// elementos, período zero, escala inválida ou elemento não finito).
    pub fn novo(elementos: &[f64], escala: f64) -> Option<Padrao> {
        if elementos.is_empty() || !(escala > 0.0) || !escala.is_finite() {
            return None;
        }
        let e: Vec<f64> = elementos.iter().map(|x| x * escala).collect();
        if e.iter().any(|x| !x.is_finite()) {
            return None;
        }
        let periodo: f64 = e.iter().map(|x| x.abs()).sum();
        if !(periodo > 0.0) || !periodo.is_finite() {
            return None;
        }
        Some(Padrao {
            elementos: e,
            periodo,
        })
    }
}

/// O pedaço visível de uma peça: de `t0` a `t1` (comprimentos desde o começo da peça, na
/// direção do caminho).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trecho {
    pub t0: f64,
    pub t1: f64,
}

/// O padrão gerou trechos demais.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estouro;

/// Anda o padrão pelo caminho. Guarda a posição no padrão entre uma peça e a seguinte.
pub struct Tracejador<'a> {
    padrao: &'a Padrao,
    indice: usize,
    /// O que falta do elemento atual.
    resto: f64,
}

impl<'a> Tracejador<'a> {
    pub fn novo(padrao: &'a Padrao) -> Self {
        Tracejador {
            padrao,
            indice: 0,
            resto: padrao.elementos[0].abs(),
        }
    }

    /// Divide uma peça de `comprimento` em trechos visíveis, na ordem do caminho, e continua o
    /// padrão para a peça seguinte. `Err(Estouro)` se passa de `teto` trechos.
    pub fn andar(
        &mut self,
        comprimento: f64,
        teto: usize,
        saida: &mut Vec<Trecho>,
    ) -> Result<(), Estouro> {
        let el = &self.padrao.elementos;
        let n = el.len();
        let mut t = 0.0_f64;
        let mut guarda = 0usize;
        loop {
            // Pontos (elementos 0) na posição atual: no máximo uma volta.
            let mut so_pontos = 0;
            while el[self.indice] == 0.0 && so_pontos < n {
                if t <= comprimento {
                    saida.push(Trecho { t0: t, t1: t });
                    if saida.len() > teto {
                        return Err(Estouro);
                    }
                }
                self.indice = (self.indice + 1) % n;
                self.resto = el[self.indice].abs();
                so_pontos += 1;
            }
            if t >= comprimento {
                break;
            }
            let passo = self.resto.min(comprimento - t);
            if el[self.indice] > 0.0 && passo > 0.0 {
                saida.push(Trecho {
                    t0: t,
                    t1: t + passo,
                });
                if saida.len() > teto {
                    return Err(Estouro);
                }
            }
            t += passo;
            self.resto -= passo;
            if self.resto <= 1e-12 * self.padrao.periodo {
                self.indice = (self.indice + 1) % n;
                self.resto = el[self.indice].abs();
            }
            guarda += 1;
            if guarda > teto.saturating_mul(2).saturating_add(n * 2) {
                return Err(Estouro);
            }
        }
        Ok(())
    }
}

/// O ponto de uma peça a `t` de distância do começo, e o trecho `t0..t1` dela como peça.
pub fn recortar(peca: &Peca, trecho: Trecho) -> Peca {
    match *peca {
        Peca::Reta { a, b } => {
            let l = (b.x - a.x).hypot(b.y - a.y);
            if l <= 0.0 {
                return Peca::Reta { a, b: a };
            }
            let f = |t: f64| Ponto2D::novo(a.x + (b.x - a.x) * t / l, a.y + (b.y - a.y) * t / l);
            Peca::Reta {
                a: f(trecho.t0),
                b: f(trecho.t1),
            }
        }
        Peca::Arco {
            centro,
            raio,
            inicio,
            fim,
            inverso,
            circulo,
        } => {
            let varre = varredura(inicio, fim, circulo);
            let ang = |t: f64| {
                if raio > 0.0 {
                    (t / raio).to_degrees()
                } else {
                    0.0
                }
            };
            let (i, f) = if inverso {
                (
                    inicio + varre - ang(trecho.t1),
                    inicio + varre - ang(trecho.t0),
                )
            } else {
                (inicio + ang(trecho.t0), inicio + ang(trecho.t1))
            };
            Peca::Arco {
                centro,
                raio,
                inicio: super::geometria::normalizar(i),
                fim: super::geometria::normalizar(f),
                inverso: false,
                circulo: false,
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn trechos(p: &Padrao, comprimento: f64) -> Vec<(f64, f64)> {
        let mut t = Tracejador::novo(p);
        let mut v = Vec::new();
        t.andar(comprimento, 1000, &mut v).unwrap();
        v.iter().map(|x| (x.t0, x.t1)).collect()
    }

    #[test]
    fn traco_e_espaco() {
        let p = Padrao::novo(&[10.0, -5.0], 1.0).unwrap();
        let v = trechos(&p, 40.0);
        assert_eq!(v, vec![(0.0, 10.0), (15.0, 25.0), (30.0, 40.0)]);
    }

    #[test]
    fn escala_multiplica_o_padrao() {
        let p = Padrao::novo(&[10.0, -5.0], 2.0).unwrap();
        assert_eq!(trechos(&p, 30.0), vec![(0.0, 20.0)]);
    }

    #[test]
    fn o_padrao_continua_na_peca_seguinte() {
        let p = Padrao::novo(&[10.0, -5.0], 1.0).unwrap();
        let mut t = Tracejador::novo(&p);
        let mut v = Vec::new();
        t.andar(7.0, 100, &mut v).unwrap();
        assert_eq!(v, vec![Trecho { t0: 0.0, t1: 7.0 }]);
        v.clear();
        // Faltam 3 do traço, depois 5 de espaço, depois outro traço.
        t.andar(20.0, 100, &mut v).unwrap();
        assert_eq!(
            v,
            vec![Trecho { t0: 0.0, t1: 3.0 }, Trecho { t0: 8.0, t1: 18.0 }]
        );
    }

    #[test]
    fn ponto_vira_trecho_de_comprimento_zero() {
        let p = Padrao::novo(&[0.0, -5.0], 1.0).unwrap();
        let v = trechos(&p, 12.0);
        assert_eq!(v, vec![(0.0, 0.0), (5.0, 5.0), (10.0, 10.0)]);
    }

    #[test]
    fn padrao_invalido_vale_continuo() {
        assert!(Padrao::novo(&[], 1.0).is_none());
        assert!(Padrao::novo(&[0.0], 1.0).is_none());
        assert!(Padrao::novo(&[1.0, -1.0], 0.0).is_none());
        assert!(Padrao::novo(&[1.0, -1.0], f64::NAN).is_none());
        assert!(Padrao::novo(&[f64::INFINITY, -1.0], 1.0).is_none());
    }

    #[test]
    fn teto_de_tracos() {
        let p = Padrao::novo(&[0.001, -0.001], 1.0).unwrap();
        let mut t = Tracejador::novo(&p);
        let mut v = Vec::new();
        assert!(t.andar(1000.0, 100, &mut v).is_err());
    }

    #[test]
    fn recorta_arco_nos_dois_sentidos() {
        let arco = Peca::Arco {
            centro: Ponto2D::novo(0.0, 0.0),
            raio: 10.0,
            inicio: 0.0,
            fim: 90.0,
            inverso: false,
            circulo: false,
        };
        let comp = arco.comprimento();
        assert!((comp - 10.0 * std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        let Peca::Arco { inicio, fim, .. } = recortar(
            &arco,
            Trecho {
                t0: 0.0,
                t1: comp / 2.0,
            },
        ) else {
            panic!()
        };
        assert!((inicio - 0.0).abs() < 1e-9 && (fim - 45.0).abs() < 1e-9);
        let inverso = Peca::Arco {
            centro: Ponto2D::novo(0.0, 0.0),
            raio: 10.0,
            inicio: 0.0,
            fim: 90.0,
            inverso: true,
            circulo: false,
        };
        let Peca::Arco { inicio, fim, .. } = recortar(
            &inverso,
            Trecho {
                t0: 0.0,
                t1: comp / 2.0,
            },
        ) else {
            panic!()
        };
        assert!((inicio - 45.0).abs() < 1e-9 && (fim - 90.0).abs() < 1e-9);
    }
}
