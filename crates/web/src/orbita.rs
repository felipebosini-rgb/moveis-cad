//! Órbita, zoom e deslocamento da vista 3D pelo toque (T0-c2). Lógica pura: sem web_sys e sem
//! wgpu, então roda e testa no Linux com `cargo test -p web`.
//!
//! - Um dedo (ou a caneta) gira a vista em volta do projeto.
//! - Dois dedos pinçam (zoom) e, junto com a distância, arrastam o meio (deslocar). No pinça, o
//!   ponto do projeto que está sob o meio dos dedos continua ali: o zoom amplia em torno dele.
//! - Os ângulos são em radianos. O zoom é um multiplicador da vista que enquadra o projeto
//!   inteiro (1 = "Ajustar"). O deslocamento é em milímetros do mundo, no plano da imagem.
//!
//! A câmera de fato (matrizes do `vista3d`) é montada em `vista_3d`, a partir daqui. Como a escala
//! em milímetros depende da cena e da área, quem chama passa essas medidas em [`Medidas`].

use crate::gesto::Ponto;

/// Zoom mínimo: a vista mostra o dobro do que cabe no "Ajustar".
pub const ZOOM_MINIMO: f64 = 0.5;
/// Zoom máximo: 1000 vezes o "Ajustar". Antes era 16, e o zoom parava de perto. Como no SketchUp,
/// que não tem teto de zoom, dá para chegar a uma cota ou a um encontro de perto.
pub const ZOOM_MAXIMO: f64 = 1000.0;
/// Radianos por pixel de arrasto de um dedo (um arrasto de ~600 px dá uma volta quase inteira).
const RADIANOS_POR_PIXEL: f64 = 0.008;
/// Elevação mínima (4 graus): a câmera fica acima do piso, nunca rasante.
pub const ELEVACAO_MINIMA: f64 = 0.069_813_170_079_773_18;
/// Elevação máxima (88 graus): perto do zênite a orientação da câmera fica instável.
pub const ELEVACAO_MAXIMA: f64 = 1.535_889_741_755_01;
/// Azimute do "Ajustar": 45 graus, a mesma direção de canto do editor.
pub const AZIMUTE_INICIAL: f64 = std::f64::consts::FRAC_PI_4;
/// Elevação do "Ajustar": 55 graus, uma vista de cima inclinada. A isométrica do editor (35,26
/// graus) deixava os móveis atrás das paredes de 2,7 m; de 55 graus eles aparecem por cima.
pub const ELEVACAO_INICIAL: f64 = 0.959_931_088_596_881_5;

/// Como a vista está agora: de onde se olha, quanto se amplia e onde está o alvo da câmera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbita {
    /// Ângulo em volta do eixo vertical (radianos).
    pub azimute: f64,
    /// Altura do olho sobre o piso (radianos, de `ELEVACAO_MINIMA` a `ELEVACAO_MAXIMA`).
    pub elevacao: f64,
    /// Multiplicador do enquadramento (de `ZOOM_MINIMO` a `ZOOM_MAXIMO`).
    pub zoom: f64,
    /// Onde está o alvo da câmera em relação ao centro da cena, em milímetros no plano da imagem:
    /// `[para a direita, para cima]`. Com zero, o alvo é o centro da cena.
    pub deslocamento: [f64; 2],
}

impl Orbita {
    /// A vista do "Ajustar": o projeto inteiro, na vista de cima inclinada, sem deslocamento.
    pub const INICIAL: Orbita = Orbita {
        azimute: AZIMUTE_INICIAL,
        elevacao: ELEVACAO_INICIAL,
        zoom: 1.0,
        deslocamento: [0.0, 0.0],
    };

    /// A vista com os limites aplicados. `limite_mm` é o deslocamento máximo em cada eixo (a
    /// diagonal da cena: qualquer canto da caixa cabe no centro da tela, com folga). Número que
    /// não serve (NaN, infinito) volta ao padrão de "Ajustar" naquele campo, para a conta seguinte
    /// nunca virar NaN.
    pub fn limitada(self, limite_mm: f64) -> Orbita {
        let angulo = |v: f64, padrao: f64| if v.is_finite() { v } else { padrao };
        let zoom = if self.zoom.is_finite() {
            self.zoom.clamp(ZOOM_MINIMO, ZOOM_MAXIMO)
        } else {
            Orbita::INICIAL.zoom
        };
        let limite = if limite_mm.is_finite() && limite_mm > 0.0 {
            limite_mm
        } else {
            0.0
        };
        let d = |v: f64| {
            if v.is_finite() {
                v.clamp(-limite, limite)
            } else {
                0.0
            }
        };
        Orbita {
            azimute: angulo(self.azimute, AZIMUTE_INICIAL),
            elevacao: angulo(self.elevacao, ELEVACAO_INICIAL)
                .clamp(ELEVACAO_MINIMA, ELEVACAO_MAXIMA),
            zoom,
            deslocamento: [d(self.deslocamento[0]), d(self.deslocamento[1])],
        }
    }

    /// A vista com o zoom vezes `fator`, preso entre os limites (ver `limitada`). O resto fica igual.
    pub fn com_zoom(self, fator: f64, limite_mm: f64) -> Orbita {
        Orbita {
            zoom: self.zoom * fator,
            ..self
        }
        .limitada(limite_mm)
    }
}

/// O que o gesto precisa saber da área e da cena para passar de pixels a milímetros.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medidas {
    /// Largura da área do desenho, em pixels de CSS.
    pub largura_px: f64,
    /// Altura da área do desenho, em pixels de CSS.
    pub altura_px: f64,
    /// Milímetros de mundo por pixel de CSS com zoom 1 (a altura do "Ajustar" dividida pela
    /// altura da área). Com outro zoom, divide-se pelo zoom.
    pub mm_por_px: f64,
    /// Limite do deslocamento em cada eixo, em milímetros (a diagonal da cena).
    pub limite_mm: f64,
}

/// Milímetros por pixel de CSS na vista `orbita` (o zoom já entra). Número que não serve vale zero:
/// então o deslocamento não muda, em vez de virar NaN.
fn mm_por_pixel(orbita: &Orbita, medidas: &Medidas) -> f64 {
    let k = medidas.mm_por_px / orbita.zoom;
    if k.is_finite() && k > 0.0 { k } else { 0.0 }
}

/// O ponto do plano da imagem (em milímetros, a partir do centro da cena) que está sob o pixel `p`
/// da área, na vista `orbita`. Serve para conferir que um gesto não move o que está sob o dedo.
pub fn ponto_do_plano_sob(orbita: &Orbita, medidas: &Medidas, p: Ponto) -> [f64; 2] {
    let k = mm_por_pixel(orbita, medidas);
    let (cx, cy) = (medidas.largura_px / 2.0, medidas.altura_px / 2.0);
    [
        orbita.deslocamento[0] + (p.x - cx) * k,
        orbita.deslocamento[1] - (p.y - cy) * k,
    ]
}

/// Direção do olho a partir do centro da vista (vetor unitário), com Z para cima. Para o azimute
/// e a elevação do "Ajustar" dá a mesma direção de `camera_isometrica_para` (o `vista3d`).
pub fn direcao_do_olho(azimute: f64, elevacao: f64) -> [f64; 3] {
    [
        azimute.sin() * elevacao.cos(),
        -azimute.cos() * elevacao.cos(),
        elevacao.sin(),
    ]
}

/// Os ponteiros (dedos ou caneta) da área e a vista de quando o conjunto mudou pela última vez.
/// Cada movimento calcula a vista a partir desse ponto de partida, então o gesto não acumula erro.
#[derive(Debug, Default)]
pub struct GestosOrbita {
    /// Ponteiros pressionados agora, pelo id do ponteiro, em ordem de chegada.
    ativos: Vec<(i32, Ponto)>,
    /// A vista e a posição dos dois primeiros ponteiros no momento da última mudança do conjunto.
    base: Option<(Orbita, Vec<(i32, Ponto)>)>,
}

impl GestosOrbita {
    /// Um ponteiro encostou na área, com a vista atual.
    pub fn pressionar(&mut self, id: i32, ponto: Ponto, orbita: Orbita) {
        self.ativos.retain(|(i, _)| *i != id);
        self.ativos.push((id, ponto));
        self.recomecar(orbita);
    }

    /// Um ponteiro se moveu. Devolve a vista nova se ele é um dos que estão pressionados.
    pub fn mover(&mut self, id: i32, ponto: Ponto, medidas: &Medidas) -> Option<Orbita> {
        let entrada = self.ativos.iter_mut().find(|(i, _)| *i == id)?;
        entrada.1 = ponto;
        let (base_orbita, base_pontos) = self.base.as_ref()?;
        let base_orbita = *base_orbita;
        let vista = match (base_pontos.as_slice(), self.atuais(base_pontos)) {
            ([(_, a0), (_, b0), ..], Some((a1, b1))) => {
                pinca(base_orbita, *a0, *b0, a1, b1, medidas)
            }
            ([(_, p0), ..], _) => {
                let (_, p1) = self.ativos.iter().find(|(i, _)| *i == base_pontos[0].0)?;
                gira(base_orbita, *p0, *p1)
            }
            _ => return None,
        };
        Some(vista.limitada(medidas.limite_mm))
    }

    /// Um ponteiro saiu da área, com a vista atual. Quem ficou continua o gesto dali.
    pub fn soltar(&mut self, id: i32, orbita: Orbita) {
        self.ativos.retain(|(i, _)| *i != id);
        self.recomecar(orbita);
    }

    /// Há algum ponteiro pressionado?
    pub fn ocupado(&self) -> bool {
        !self.ativos.is_empty()
    }

    fn recomecar(&mut self, orbita: Orbita) {
        self.base = if self.ativos.is_empty() {
            None
        } else {
            // Só os dois primeiros valem para o pinça; um terceiro dedo não muda o gesto.
            let pontos: Vec<(i32, Ponto)> = self.ativos.iter().take(2).copied().collect();
            Some((orbita, pontos))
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

/// Um dedo girando: o arrasto horizontal muda o azimute e o vertical muda a elevação (arrastar
/// para baixo põe a vista mais de cima, como nos visualizadores 3D comuns).
fn gira(base: Orbita, p0: Ponto, p1: Ponto) -> Orbita {
    Orbita {
        azimute: base.azimute - (p1.x - p0.x) * RADIANOS_POR_PIXEL,
        elevacao: base.elevacao + (p1.y - p0.y) * RADIANOS_POR_PIXEL,
        ..base
    }
}

/// Dois dedos: a distância entre eles dá o zoom, e o meio que se arrasta desloca a vista. O
/// ponto do projeto sob o meio dos dedos no começo continua sob o meio no fim (com o zoom e o
/// arrasto juntos). O azimute e a elevação não mudam no pinça.
fn pinca(base: Orbita, a0: Ponto, b0: Ponto, a1: Ponto, b1: Ponto, medidas: &Medidas) -> Orbita {
    let d0 = distancia(a0, b0);
    let d1 = distancia(a1, b1);
    let (m0, m1) = (meio(a0, b0), meio(a1, b1));
    let zoom = if d0.is_finite() && d1.is_finite() && d0 > 1e-6 && d1 > 1e-6 && base.zoom > 0.0 {
        // Dedos afastando (d1 > d0) amplia: a distância do enquadramento diminui.
        base.zoom * d1 / d0
    } else {
        // Dedos sobrepostos (ou perdidos): mantém o zoom e só desloca.
        base.zoom
    };
    let nova = Orbita { zoom, ..base };
    // O ponto do plano sob `m0`, na vista antiga, tem de ficar sob `m1` na vista nova: a conta sai
    // de `ponto_do_plano_sob` para os dois lados, sem depender do sinal dos eixos.
    let sob_m0 = ponto_do_plano_sob(&base, medidas, m0);
    let k1 = mm_por_pixel(&nova, medidas);
    let (cx, cy) = (medidas.largura_px / 2.0, medidas.altura_px / 2.0);
    Orbita {
        deslocamento: [sob_m0[0] - (m1.x - cx) * k1, sob_m0[1] + (m1.y - cy) * k1],
        ..nova
    }
}

fn distancia(a: Ponto, b: Ponto) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

fn meio(a: Ponto, b: Ponto) -> Ponto {
    Ponto {
        x: (a.x + b.x) / 2.0,
        y: (a.y + b.y) / 2.0,
    }
}

/// Lado maior máximo do desenho, em pixels. Acima disso a memória do iPad (e o tempo do quadro)
/// não compensam: a imagem fica um pouco menos nítida e o resto do desenho segue igual.
pub const LADO_MAXIMO_DO_ALVO: u32 = 2048;
/// Densidade de pixels usada no desenho. Acima de 2 não faz diferença visível no iPad e custa
/// memória de GPU.
pub const DPR_MAXIMO: f64 = 2.0;

/// Tamanho do alvo do desenho, em pixels, a partir do tamanho da área em pixels de CSS e da
/// densidade da tela. Devolve `(0, 0)` se a área não tem tamanho (a aba escondida, por exemplo):
/// quem chama não desenha nada então.
pub fn tamanho_do_alvo(largura_css: f64, altura_css: f64, dpr: f64) -> (u32, u32) {
    if !(largura_css.is_finite() && altura_css.is_finite()) || largura_css < 1.0 || altura_css < 1.0
    {
        return (0, 0);
    }
    let fator = if dpr.is_finite() && dpr > 0.0 {
        dpr.min(DPR_MAXIMO)
    } else {
        1.0
    };
    let (mut w, mut h) = ((largura_css * fator).round(), (altura_css * fator).round());
    let maior = w.max(h);
    if maior > f64::from(LADO_MAXIMO_DO_ALVO) {
        let s = f64::from(LADO_MAXIMO_DO_ALVO) / maior;
        w = (w * s).round();
        h = (h * s).round();
    }
    (w.max(1.0) as u32, h.max(1.0) as u32)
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

    /// Área de 1000 x 800 px, com `mm_por_px` milímetros por pixel no zoom 1 e um limite folgado.
    fn medidas(mm_por_px: f64) -> Medidas {
        Medidas {
            largura_px: 1000.0,
            altura_px: 800.0,
            mm_por_px,
            limite_mm: 10_000.0,
        }
    }

    #[test]
    fn com_zoom_multiplica_e_prende_nos_limites() {
        let mais = Orbita::INICIAL.com_zoom(1.25, 1000.0);
        assert!(perto(mais.zoom, 1.25));
        assert_eq!(mais.azimute, Orbita::INICIAL.azimute);
        assert_eq!(mais.elevacao, Orbita::INICIAL.elevacao);
        assert_eq!(mais.deslocamento, Orbita::INICIAL.deslocamento);
        let no_maximo = Orbita {
            zoom: ZOOM_MAXIMO,
            ..Orbita::INICIAL
        }
        .com_zoom(1.25, 1000.0);
        assert!(perto(no_maximo.zoom, ZOOM_MAXIMO));
        let no_minimo = Orbita {
            zoom: ZOOM_MINIMO,
            ..Orbita::INICIAL
        }
        .com_zoom(0.8, 1000.0);
        assert!(perto(no_minimo.zoom, ZOOM_MINIMO));
        assert!(perto(Orbita::INICIAL.com_zoom(f64::NAN, 1000.0).zoom, 1.0));
    }

    #[test]
    fn constantes_batem_com_a_conta_exata() {
        assert!(perto(ELEVACAO_INICIAL, 55.0f64.to_radians()));
        assert!(perto(ELEVACAO_MINIMA, 4.0f64.to_radians()));
        assert!(perto(ELEVACAO_MAXIMA, 88.0f64.to_radians()));
    }

    #[test]
    fn direcao_do_olho_e_unitaria_e_bate_com_a_isometrica() {
        let d = direcao_do_olho(AZIMUTE_INICIAL, ELEVACAO_INICIAL);
        assert!(perto(d.iter().map(|c| c * c).sum::<f64>(), 1.0));
        // Mesma conta de `camera_isometrica_para` (o `vista3d`), para o ângulo da isométrica do editor.
        let az = 45.0f64.to_radians();
        let el = (1.0f64 / 2.0f64.sqrt()).atan();
        let iso = direcao_do_olho(az, el);
        assert!(perto(iso[0], az.sin() * el.cos()));
        assert!(perto(iso[1], -az.cos() * el.cos()));
        assert!(perto(iso[2], el.sin()));
        // Vista de cima (elevação 90 graus) aponta para o alto.
        let topo = direcao_do_olho(0.3, std::f64::consts::FRAC_PI_2);
        assert!(perto(topo[2], 1.0) && perto(topo[0], 0.0));
    }

    #[test]
    fn limitada_prende_zoom_elevacao_e_desloca_e_zera_o_que_nao_serve() {
        let baixo = Orbita {
            zoom: 0.01,
            elevacao: -3.0,
            ..Orbita::INICIAL
        }
        .limitada(1000.0);
        assert!(perto(baixo.zoom, ZOOM_MINIMO));
        assert!(perto(baixo.elevacao, ELEVACAO_MINIMA));
        let alto = Orbita {
            zoom: 5000.0,
            elevacao: 9.0,
            deslocamento: [50_000.0, -50_000.0],
            ..Orbita::INICIAL
        }
        .limitada(1500.0);
        assert!(perto(alto.zoom, ZOOM_MAXIMO));
        assert!(perto(alto.elevacao, ELEVACAO_MAXIMA));
        assert!(perto(alto.deslocamento[0], 1500.0));
        assert!(perto(alto.deslocamento[1], -1500.0));
        let nan = Orbita {
            zoom: f64::NAN,
            azimute: f64::INFINITY,
            deslocamento: [f64::NAN, 0.5],
            ..Orbita::INICIAL
        }
        .limitada(1000.0);
        assert_eq!(nan.zoom, Orbita::INICIAL.zoom);
        assert_eq!(nan.azimute, AZIMUTE_INICIAL);
        assert_eq!(nan.deslocamento, [0.0, 0.5]);
    }

    #[test]
    fn no_zoom_maximo_centra_qualquer_canto_da_caixa() {
        // Caixa de 5000 x 3600 mm (o cômodo de 3,6 x 3,0 m com paredes de 2,7 m, com folga): o
        // deslocamento que põe um canto no centro da tela é o próprio canto, em milímetros.
        let (meia_u, meia_v) = (2500.0, 1800.0);
        let diagonal = (2.0f64 * meia_u).hypot(2.0 * meia_v);
        let m = Medidas {
            largura_px: 1180.0,
            altura_px: 568.0,
            mm_por_px: 9.0,
            limite_mm: diagonal,
        };
        for (u, v) in [
            (meia_u, meia_v),
            (-meia_u, meia_v),
            (meia_u, -meia_v),
            (-meia_u, -meia_v),
        ] {
            let vista = Orbita {
                zoom: ZOOM_MAXIMO,
                deslocamento: [u, v],
                ..Orbita::INICIAL
            }
            .limitada(diagonal);
            assert_eq!(vista.deslocamento, [u, v], "o canto ({u}, {v}) foi cortado");
            let sob_centro =
                ponto_do_plano_sob(&vista, &m, p(m.largura_px / 2.0, m.altura_px / 2.0));
            assert!(perto(sob_centro[0], u) && perto(sob_centro[1], v));
        }
    }

    #[test]
    fn um_dedo_gira_a_partir_da_vista_de_quando_pousou() {
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(100.0, 100.0), Orbita::INICIAL);
        // 100 px para a direita: azimute diminui 0,8 rad; 50 px para baixo: elevação sobe 0,4 rad.
        let v = g.mover(1, p(200.0, 150.0), &medidas(1.0)).expect("vista");
        assert!(perto(v.azimute, AZIMUTE_INICIAL - 0.8));
        assert!(perto(v.elevacao, ELEVACAO_INICIAL + 0.4));
        assert!(perto(v.zoom, 1.0));
        assert_eq!(v.deslocamento, [0.0, 0.0]);
        g.soltar(1, v);
        assert!(!g.ocupado());
        assert!(g.mover(1, p(0.0, 0.0), &medidas(1.0)).is_none());
    }

    #[test]
    fn elevacao_nao_passa_do_limite_ao_girar_para_baixo() {
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(0.0, 0.0), Orbita::INICIAL);
        let v = g.mover(1, p(0.0, 5000.0), &medidas(1.0)).expect("vista");
        assert!(perto(v.elevacao, ELEVACAO_MAXIMA));
    }

    #[test]
    fn dois_dedos_arrastam_o_conteudo_junto_com_os_dedos() {
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(100.0, 200.0), Orbita::INICIAL);
        g.pressionar(2, p(300.0, 200.0), Orbita::INICIAL);
        // Os dois dedos andam 40 px para a direita e 30 px para baixo: a distância continua 200 px
        // (zoom 1) e o meio anda (40, 30). Com 2 mm por px, o alvo vai para (-80, 60) mm.
        g.mover(1, p(140.0, 230.0), &medidas(2.0))
            .expect("vista do pinça");
        let v = g
            .mover(2, p(340.0, 230.0), &medidas(2.0))
            .expect("vista do pinça");
        assert!(perto(v.zoom, 1.0));
        // O conteúdo segue os dedos: o alvo vai para a esquerda e para cima do arrasto.
        assert!(perto(v.deslocamento[0], -80.0));
        assert!(perto(v.deslocamento[1], 60.0));
        assert!(perto(v.azimute, AZIMUTE_INICIAL) && perto(v.elevacao, ELEVACAO_INICIAL));
    }

    #[test]
    fn pinca_para_fora_aumenta_o_zoom() {
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(100.0, 400.0), Orbita::INICIAL);
        g.pressionar(2, p(300.0, 400.0), Orbita::INICIAL);
        // Distância 200 -> 400 px: zoom dobra.
        let v = g
            .mover(2, p(500.0, 400.0), &medidas(1.0))
            .expect("vista do pinça");
        assert!(perto(v.zoom, 2.0));
    }

    #[test]
    fn pinca_mantem_fixo_o_ponto_do_projeto_sob_os_dedos() {
        // Vista já deslocada e ampliada; os dedos se afastam e o meio se move ao mesmo tempo.
        let base = Orbita {
            zoom: 4.0,
            deslocamento: [700.0, -300.0],
            ..Orbita::INICIAL
        };
        let m = medidas(3.0);
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(300.0, 250.0), base);
        g.pressionar(2, p(340.0, 290.0), base);
        let meio_antes = p(320.0, 270.0);
        let sob_antes = ponto_do_plano_sob(&base, &m, meio_antes);
        let nova = g.mover(2, p(460.0, 330.0), &m).expect("vista do pinça");
        // Dedos: distância 56,6 -> 178,9 px (zoom ~12,6); meio (320,270) -> (380,290).
        assert!(nova.zoom > base.zoom);
        let sob_depois = ponto_do_plano_sob(&nova, &m, p(380.0, 290.0));
        assert!(
            perto(sob_antes[0], sob_depois[0]),
            "{sob_antes:?} x {sob_depois:?}"
        );
        assert!(
            perto(sob_antes[1], sob_depois[1]),
            "{sob_antes:?} x {sob_depois:?}"
        );
    }

    #[test]
    fn pinca_em_torno_de_um_ponto_deslocado_nao_o_move_na_tela() {
        // O alvo está longe do centro (o balcão, por exemplo). Os dedos se abrem em torno de um
        // meio fixo: o que está sob esse meio continua exatamente sob ele.
        let base = Orbita {
            zoom: 2.0,
            deslocamento: [-1800.0, 900.0],
            ..Orbita::INICIAL
        };
        let m = medidas(5.0);
        let meio_fixo = p(500.0, 400.0);
        let sob_antes = ponto_do_plano_sob(&base, &m, meio_fixo);
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(450.0, 400.0), base);
        g.pressionar(2, p(550.0, 400.0), base);
        // Os dois dedos se abrem de 100 para 200 px, simétricos em torno do meio (500, 400).
        g.mover(1, p(400.0, 400.0), &m).expect("vista do pinça");
        let nova = g.mover(2, p(600.0, 400.0), &m).expect("vista do pinça");
        assert!(perto(nova.zoom, 4.0));
        let sob_depois = ponto_do_plano_sob(&nova, &m, meio_fixo);
        assert!(perto(sob_antes[0], sob_depois[0]) && perto(sob_antes[1], sob_depois[1]));
    }

    #[test]
    fn pinca_com_zoom_fora_do_limite_prende_no_maximo() {
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(0.0, 400.0), Orbita::INICIAL);
        g.pressionar(2, p(10.0, 400.0), Orbita::INICIAL);
        let v = g
            .mover(2, p(10_000.0, 400.0), &medidas(1.0))
            .expect("vista do pinça");
        assert!(perto(v.zoom, ZOOM_MAXIMO));
    }

    #[test]
    fn terceiro_dedo_nao_muda_o_pinca_dos_dois_primeiros() {
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(0.0, 100.0), Orbita::INICIAL);
        g.pressionar(2, p(100.0, 100.0), Orbita::INICIAL);
        g.pressionar(3, p(500.0, 500.0), Orbita::INICIAL);
        let antes = g.mover(1, p(0.0, 100.0), &medidas(1.0)).expect("vista");
        let depois = g.mover(3, p(900.0, 900.0), &medidas(1.0)).expect("vista");
        assert!(perto(depois.zoom, antes.zoom));
        assert_eq!(depois.deslocamento, antes.deslocamento);
        // Agora o dedo 2 se afasta: o zoom segue só os dedos 1 e 2 (de 100 para 300 px: zoom 3).
        let com_dois = g
            .mover(2, p(300.0, 100.0), &medidas(1.0))
            .expect("vista do pinça");
        assert!(perto(com_dois.zoom, 3.0));
    }

    #[test]
    fn soltar_um_dedo_continua_o_outro_sem_salto() {
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(0.0, 400.0), Orbita::INICIAL);
        g.pressionar(2, p(100.0, 400.0), Orbita::INICIAL);
        let no_pinca = g.mover(2, p(200.0, 400.0), &medidas(1.0)).expect("pinça");
        g.soltar(2, no_pinca);
        // Com só o dedo 1, arrastar 80 px para a esquerda gira a partir da vista que ficou.
        let v = g.mover(1, p(-80.0, 400.0), &medidas(1.0)).expect("giro");
        assert!(perto(v.zoom, no_pinca.zoom));
        assert_eq!(v.deslocamento, no_pinca.deslocamento);
        assert!(perto(
            v.azimute,
            no_pinca.azimute + 80.0 * RADIANOS_POR_PIXEL
        ));
    }

    #[test]
    fn dedos_sobrepostos_nao_dividem_por_zero() {
        let mut g = GestosOrbita::default();
        g.pressionar(1, p(50.0, 50.0), Orbita::INICIAL);
        g.pressionar(2, p(50.0, 50.0), Orbita::INICIAL);
        let v = g.mover(2, p(50.0, 50.0), &medidas(1.0)).expect("vista");
        assert!(v.zoom.is_finite() && v.deslocamento.iter().all(|c| c.is_finite()));
        // Escala inválida (área sem tamanho): o deslocamento não muda, e nada vira NaN.
        let sem_escala = Medidas {
            mm_por_px: f64::NAN,
            ..medidas(1.0)
        };
        let w = g.mover(2, p(90.0, 50.0), &sem_escala).expect("vista");
        assert_eq!(w.deslocamento, [0.0, 0.0]);
    }

    #[test]
    fn tamanho_do_alvo_limita_a_densidade_e_o_lado_maior() {
        // iPad em paisagem a 2x: 1180 x 820 CSS -> 2360 x 1640, reduzido para o lado de 2048.
        let (w, h) = tamanho_do_alvo(1180.0, 820.0, 2.0);
        assert_eq!(w, 2048);
        assert!(h <= 2048 && h > 1400);
        assert!((f64::from(w) / f64::from(h) - 1180.0 / 820.0).abs() < 0.01);
        // Densidade 3 vale como 2.
        assert_eq!(tamanho_do_alvo(500.0, 300.0, 3.0), (1000, 600));
        // Densidade inválida vale 1.
        assert_eq!(tamanho_do_alvo(500.0, 300.0, f64::NAN), (500, 300));
    }

    #[test]
    fn tamanho_do_alvo_sem_area_nao_desenha() {
        assert_eq!(tamanho_do_alvo(0.0, 300.0, 2.0), (0, 0));
        assert_eq!(tamanho_do_alvo(300.0, 0.0, 2.0), (0, 0));
        assert_eq!(tamanho_do_alvo(f64::NAN, 300.0, 2.0), (0, 0));
    }
}
