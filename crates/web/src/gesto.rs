//! Zoom e deslocamento da planta pelo toque: um dedo (ou a caneta, se a tela dela for de
//! arrastar) desloca, dois dedos pinçam. Só conta: não toca no navegador, então roda e testa
//! no Linux. As coordenadas são do canto da área da planta (não da janela).

/// Zoom mínimo: a planta cabe inteira na área (1 = "Ajustar").
pub const ZOOM_MINIMO: f64 = 1.0;
/// Zoom máximo: 8 vezes a planta ajustada, o bastante para conferir uma cota de perto.
pub const ZOOM_MAXIMO: f64 = 8.0;

/// Ponto na área da planta, em pixels de tela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ponto {
    pub x: f64,
    pub y: f64,
}

impl Ponto {
    fn distancia(self, outro: Ponto) -> f64 {
        ((self.x - outro.x).powi(2) + (self.y - outro.y).powi(2)).sqrt()
    }

    fn meio(self, outro: Ponto) -> Ponto {
        Ponto {
            x: (self.x + outro.x) / 2.0,
            y: (self.y + outro.y) / 2.0,
        }
    }
}

/// Como a planta está na área: zoom e onde a origem dela cai (canto superior esquerdo da área).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vista {
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
}

impl Vista {
    /// A planta ajustada à área, sem deslocamento.
    pub const AJUSTADA: Vista = Vista {
        zoom: ZOOM_MINIMO,
        x: 0.0,
        y: 0.0,
    };

    /// A vista com o zoom entre os limites e a planta sempre cobrindo a área (sem borda vazia
    /// entre a planta ampliada e a janela). `largura` e `altura` são da área, em pixels.
    pub fn limitada(self, largura: f64, altura: f64) -> Vista {
        let zoom = if self.zoom.is_finite() {
            self.zoom.clamp(ZOOM_MINIMO, ZOOM_MAXIMO)
        } else {
            ZOOM_MINIMO
        };
        Vista {
            zoom,
            x: prender(self.x, largura, zoom),
            y: prender(self.y, altura, zoom),
        }
    }

    /// A vista com o zoom vezes `fator` (preso entre os limites), e o ponto da planta que está no centro da
    /// área continua no centro. `largura` e `altura` são da área, em pixels. Zoom que não serve (NaN, zero ou
    /// negativo) parte de `AJUSTADA`.
    pub fn com_zoom_no_centro(self, fator: f64, largura: f64, altura: f64) -> Vista {
        let antiga = if self.zoom.is_finite() && self.zoom > 0.0 {
            self
        } else {
            Vista::AJUSTADA
        };
        let nova_zoom = (antiga.zoom * fator).clamp(ZOOM_MINIMO, ZOOM_MAXIMO);
        let (cx, cy) = (largura / 2.0, altura / 2.0);
        let escala = nova_zoom / antiga.zoom;
        Vista {
            zoom: nova_zoom,
            x: cx - (cx - antiga.x) * escala,
            y: cy - (cy - antiga.y) * escala,
        }
        .limitada(largura, altura)
    }
}

/// O deslocamento `d` (x ou y) prendido para que `zoom * tamanho` cubra `tamanho`: vai de
/// `tamanho * (1 - zoom)` até 0. Área de tamanho zero ou número inválido fica em 0.
fn prender(d: f64, tamanho: f64, zoom: f64) -> f64 {
    if !tamanho.is_finite() || tamanho <= 0.0 || !d.is_finite() {
        return 0.0;
    }
    d.clamp(tamanho * (1.0 - zoom), 0.0)
}

/// Os ponteiros (dedos ou caneta) que estão na área e a vista de quando o conjunto mudou pela
/// última vez. Cada movimento calcula a vista a partir desse ponto de partida, então o gesto
/// não acumula erro de arredondamento.
#[derive(Debug, Default)]
pub struct Gestos {
    /// Ponteiros pressionados agora, pelo id do ponteiro, em ordem de chegada.
    ativos: Vec<(i32, Ponto)>,
    /// A vista e a posição de cada ponteiro no momento da última mudança do conjunto.
    base: Option<(Vista, Vec<(i32, Ponto)>)>,
}

impl Gestos {
    /// Um ponteiro encostou na área, com a vista atual.
    pub fn pressionar(&mut self, id: i32, ponto: Ponto, vista: Vista) {
        self.ativos.retain(|(i, _)| *i != id);
        self.ativos.push((id, ponto));
        self.recomecar(vista);
    }

    /// Um ponteiro se moveu. Devolve a vista nova se ele é um dos que estão pressionados.
    pub fn mover(&mut self, id: i32, ponto: Ponto, largura: f64, altura: f64) -> Option<Vista> {
        let entrada = self.ativos.iter_mut().find(|(i, _)| *i == id)?;
        entrada.1 = ponto;
        let (base_vista, base_pontos) = self.base.as_ref()?;
        let vista = match (base_pontos.as_slice(), self.atuais(base_pontos)) {
            ([(_, a0), (_, b0), ..], Some((a1, b1))) => pinca(*base_vista, *a0, *b0, a1, b1),
            ([(_, p0), ..], _) => {
                let (_, p1) = self.ativos.iter().find(|(i, _)| *i == base_pontos[0].0)?;
                Vista {
                    zoom: base_vista.zoom,
                    x: base_vista.x + (p1.x - p0.x),
                    y: base_vista.y + (p1.y - p0.y),
                }
            }
            _ => return None,
        };
        Some(vista.limitada(largura, altura))
    }

    /// Um ponteiro saiu da área, com a vista atual. Quem ficou continua o gesto dali.
    pub fn soltar(&mut self, id: i32, vista: Vista) {
        self.ativos.retain(|(i, _)| *i != id);
        self.recomecar(vista);
    }

    /// Há algum ponteiro pressionado?
    pub fn ocupado(&self) -> bool {
        !self.ativos.is_empty()
    }

    fn recomecar(&mut self, vista: Vista) {
        self.base = if self.ativos.is_empty() {
            None
        } else {
            // Só os dois primeiros valem para o pinça; um terceiro dedo não muda o gesto.
            let pontos: Vec<(i32, Ponto)> = self.ativos.iter().take(2).copied().collect();
            Some((vista, pontos))
        };
    }

    /// Onde estão agora os dois ponteiros da base, se os dois ainda estão pressionados.
    fn atuais(&self, base_pontos: &[(i32, Ponto)]) -> Option<(Ponto, Ponto)> {
        let posicao = |id: i32| self.ativos.iter().find(|(i, _)| *i == id).map(|(_, p)| *p);
        Some((
            posicao(base_pontos.first()?.0)?,
            posicao(base_pontos.get(1)?.0)?,
        ))
    }
}

/// A vista do pinça: o zoom segue a distância entre os dois dedos e o ponto da planta que estava
/// entre eles continua entre eles (a planta não "escorrega" enquanto se pinça).
fn pinca(base: Vista, a0: Ponto, b0: Ponto, a1: Ponto, b1: Ponto) -> Vista {
    let d0 = a0.distancia(b0);
    let d1 = a1.distancia(b1);
    let distancias_validas = d0.is_finite() && d1.is_finite() && d0 > 1e-6 && d1 > 1e-6;
    if !distancias_validas || !base.zoom.is_finite() || base.zoom <= 0.0 {
        // Dedos sobrepostos (ou perdidos): só desloca pelo meio, sem trocar o zoom.
        let (c0, c1) = (a0.meio(b0), a1.meio(b1));
        return Vista {
            zoom: base.zoom,
            x: base.x + (c1.x - c0.x),
            y: base.y + (c1.y - c0.y),
        };
    }
    let zoom = (base.zoom * d1 / d0).clamp(ZOOM_MINIMO, ZOOM_MAXIMO);
    let (c0, c1) = (a0.meio(b0), a1.meio(b1));
    // Ponto da planta sob o meio dos dedos no início, em coordenadas da planta (sem zoom).
    let sob = Ponto {
        x: (c0.x - base.x) / base.zoom,
        y: (c0.y - base.y) / base.zoom,
    };
    Vista {
        zoom,
        x: c1.x - sob.x * zoom,
        y: c1.y - sob.y * zoom,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(x: f64, y: f64) -> Ponto {
        Ponto { x, y }
    }

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn zoom_fica_entre_os_limites() {
        let baixo = Vista {
            zoom: 0.1,
            x: 0.0,
            y: 0.0,
        }
        .limitada(100.0, 100.0);
        assert!(perto(baixo.zoom, ZOOM_MINIMO));
        let alto = Vista {
            zoom: 50.0,
            x: 0.0,
            y: 0.0,
        }
        .limitada(100.0, 100.0);
        assert!(perto(alto.zoom, ZOOM_MAXIMO));
        let nan = Vista {
            zoom: f64::NAN,
            x: f64::NAN,
            y: 0.0,
        }
        .limitada(100.0, 100.0);
        assert!(perto(nan.zoom, ZOOM_MINIMO));
        assert!(perto(nan.x, 0.0));
    }

    #[test]
    fn deslocamento_nao_deixa_borda_vazia() {
        // Zoom 2 numa área de 100: a planta ocupa de -100 a 100 em relação à área, então o
        // deslocamento fica entre -100 e 0.
        let v = Vista {
            zoom: 2.0,
            x: 50.0,
            y: -500.0,
        }
        .limitada(100.0, 100.0);
        assert!(perto(v.x, 0.0), "à esquerda já cobre a borda");
        assert!(perto(v.y, -100.0), "embaixo prende no fim da planta");
        // Área de tamanho zero não deixa a conta virar NaN.
        let z = Vista {
            zoom: 2.0,
            x: 5.0,
            y: 5.0,
        }
        .limitada(0.0, 0.0);
        assert!(perto(z.x, 0.0) && perto(z.y, 0.0));
    }

    #[test]
    fn um_dedo_desloca_a_partir_da_vista_de_quando_pousou() {
        let mut g = Gestos::default();
        let base = Vista {
            zoom: 2.0,
            x: -20.0,
            y: -20.0,
        };
        g.pressionar(1, p(50.0, 50.0), base);
        // Dedo andou (+20, -10): a vista anda o mesmo, sem trocar o zoom.
        let v = g.mover(1, p(70.0, 40.0), 200.0, 200.0).expect("vista");
        assert!(perto(v.zoom, 2.0));
        assert!(perto(v.x, 0.0));
        assert!(perto(v.y, -30.0));
        g.soltar(1, v);
        assert!(!g.ocupado());
        assert!(g.mover(1, p(0.0, 0.0), 200.0, 200.0).is_none());
    }

    #[test]
    fn pinca_para_dentro_aumenta_o_zoom_e_mantem_o_meio_no_lugar() {
        let mut g = Gestos::default();
        let base = Vista::AJUSTADA;
        g.pressionar(1, p(100.0, 200.0), base);
        g.pressionar(2, p(300.0, 200.0), base);
        // Distância 200 -> 400 (zoom dobra). Meio: (200,200) -> (300,200). O ponto da planta que
        // estava no meio (200,200) vai para (300,200): x = 300 - 200 * 2 = -100, y = 200 - 400 = -200.
        let v = g
            .mover(2, p(500.0, 200.0), 1000.0, 1000.0)
            .expect("vista do pinça");
        assert!(perto(v.zoom, 2.0));
        assert!(perto(v.x, -100.0));
        assert!(perto(v.y, -200.0));
    }

    #[test]
    fn pinca_com_zoom_fora_do_limite_prende_no_maximo() {
        let mut g = Gestos::default();
        g.pressionar(1, p(0.0, 0.0), Vista::AJUSTADA);
        g.pressionar(2, p(10.0, 0.0), Vista::AJUSTADA);
        let v = g
            .mover(2, p(10_000.0, 0.0), 500.0, 500.0)
            .expect("vista do pinça");
        assert!(perto(v.zoom, ZOOM_MAXIMO));
    }

    #[test]
    fn terceiro_dedo_nao_muda_o_pinca_dos_dois_primeiros() {
        let mut g = Gestos::default();
        g.pressionar(1, p(0.0, 100.0), Vista::AJUSTADA);
        g.pressionar(2, p(100.0, 100.0), Vista::AJUSTADA);
        g.pressionar(3, p(500.0, 500.0), Vista::AJUSTADA);
        // O dedo 3 se afasta muito: a vista é a mesma de antes (zoom 1, sem deslocamento). Se o
        // gesto usasse o 3 no lugar do 2, o zoom mudaria aqui.
        let antes = g.mover(1, p(0.0, 100.0), 1000.0, 1000.0).expect("vista");
        let depois = g.mover(3, p(900.0, 900.0), 1000.0, 1000.0).expect("vista");
        assert!(perto(depois.zoom, 1.0));
        assert!(perto(depois.x, antes.x) && perto(depois.y, antes.y));
        // Agora o dedo 2 se afasta: o zoom segue só os dedos 1 e 2 (de 100 para 300 px: zoom 3).
        let com_dois = g
            .mover(2, p(300.0, 100.0), 1000.0, 1000.0)
            .expect("vista do pinça");
        assert!(perto(com_dois.zoom, 3.0));
    }

    #[test]
    fn soltar_um_dedo_continua_o_outro_sem_salto() {
        let mut g = Gestos::default();
        g.pressionar(1, p(0.0, 0.0), Vista::AJUSTADA);
        g.pressionar(2, p(100.0, 0.0), Vista::AJUSTADA);
        let no_pinca = g.mover(2, p(200.0, 0.0), 1000.0, 1000.0).expect("pinça");
        g.soltar(2, no_pinca);
        // Com só o dedo 1, arrastar 30 px para a esquerda parte da vista que ficou (zoom 2, x 0).
        let v = g.mover(1, p(-30.0, 0.0), 1000.0, 1000.0).expect("arrasto");
        assert!(perto(v.zoom, no_pinca.zoom));
        assert!(perto(v.x, no_pinca.x - 30.0));
    }

    #[test]
    fn zoom_no_centro_a_partir_da_ajustada_dobra_e_volta() {
        let dobrada = Vista::AJUSTADA.com_zoom_no_centro(2.0, 1000.0, 500.0);
        assert!(perto(dobrada.zoom, 2.0));
        assert!(perto(dobrada.x, -500.0));
        assert!(perto(dobrada.y, -250.0));
        let volta = dobrada.com_zoom_no_centro(0.5, 1000.0, 500.0);
        assert!(perto(volta.zoom, ZOOM_MINIMO));
        assert!(perto(volta.x, 0.0));
        assert!(perto(volta.y, 0.0));
    }

    #[test]
    fn zoom_no_centro_mantem_o_centro_da_area() {
        let vista = Vista {
            zoom: 2.0,
            x: -300.0,
            y: -100.0,
        };
        let v = vista.com_zoom_no_centro(1.25, 1000.0, 500.0);
        assert!(perto(v.zoom, 2.5));
        assert!(perto(v.x, -500.0));
        assert!(perto(v.y, -187.5));
    }

    #[test]
    fn zoom_no_centro_no_maximo_nao_passa_e_nao_desloca() {
        let no_maximo = Vista {
            zoom: ZOOM_MAXIMO,
            x: -300.0,
            y: -100.0,
        };
        let v = no_maximo.com_zoom_no_centro(1.25, 1000.0, 500.0);
        assert!(perto(v.zoom, ZOOM_MAXIMO));
        assert!(perto(v.x, -300.0));
        assert!(perto(v.y, -100.0));
    }

    #[test]
    fn zoom_no_centro_no_minimo_com_afastar_volta_a_ajustada() {
        let v = Vista::AJUSTADA.com_zoom_no_centro(0.8, 1000.0, 500.0);
        assert!(perto(v.zoom, ZOOM_MINIMO));
        assert!(perto(v.x, 0.0));
        assert!(perto(v.y, 0.0));
    }

    #[test]
    fn zoom_no_centro_com_area_zero_nao_da_nan() {
        let v = Vista::AJUSTADA.com_zoom_no_centro(2.0, 0.0, 0.0);
        assert!(v.zoom.is_finite() && v.x.is_finite() && v.y.is_finite());
    }

    #[test]
    fn dedos_sobrepostos_nao_dividem_por_zero() {
        let mut g = Gestos::default();
        g.pressionar(1, p(50.0, 50.0), Vista::AJUSTADA);
        g.pressionar(2, p(50.0, 50.0), Vista::AJUSTADA);
        let v = g.mover(2, p(50.0, 50.0), 100.0, 100.0).expect("vista");
        assert!(v.zoom.is_finite() && v.x.is_finite() && v.y.is_finite());
    }
}
