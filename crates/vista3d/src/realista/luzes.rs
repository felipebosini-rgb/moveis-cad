//! Luzes artificiais do modo Realista: **pontual**, **spot** (cone com abertura e suavidade) e
//! **fita de LED** (luz em linha). Potência em lúmens (ou em watts com a eficácia luminosa
//! dada) e cor pela **temperatura de cor em kelvin**.
//!
//! # Unidades
//!
//! Tudo é fotométrico, na mesma escala do sol (lux): a intensidade luminosa `I` está em candelas
//! e a iluminância em um ponto é `E = I · cosθ / d²` (com `d` em metros). A cena está em mm.
//!
//! | Luz | Intensidade |
//! |---|---|
//! | pontual | `I = Φ / 4π` (isotrópica) |
//! | spot | `I = Φ / (2π (1 − cos α))`, `α` = meio-ângulo da abertura: o fluxo é o que cai **dentro do cone** |
//! | fita | luz em linha com emissão de Lambert em torno de um eixo: `J0 = Φ_m / π` cd por metro de fita, `I(ω) = J0 · dl · cosθ_e` |
//!
//! A **fita** é integrada na GPU por amostras ao longo do segmento (centros de trechos iguais),
//! em número crescente com o comprimento e decrescente com a distância (trechos de no máximo 35 %
//! da distância ao segmento, de 2 a 32 amostras): perto dela o erro da soma discreta fica abaixo de
//! 2 %, e o brilho não vira "bolinhas". Aproximação por pontos, sem solução analítica.
//!
//! # Alcance e vazamento
//!
//! Cada luz vale até o **alcance** em que a iluminância cai a [`LIMIAR_LUX`] (0,5 lux),
//! com uma suavização nos últimos 20 % (a luz some sem borda). Mais longe que isso a luz não conta
//! (com a exposição de um interior à noite, 0,5 lux já é bem abaixo do que se enxerga).
//!
//! **Sombras**: só os spots principais têm sombra (até [`QualidadeRealista::sombras_spot`]; os de
//! maior intensidade em candelas, desempate pela ordem da lista), e só se `sombra` estiver ligada.
//! Luz pontual e fita **não** têm sombra: a luz de um cômodo **vaza** pelas paredes para o cômodo
//! do lado, dentro do alcance. É o limite principal desta fase (cubemaps de sombra por luz
//! ficam fora do orçamento de tempo e memória de uma iGPU).
//!
//! # Agrupamento por região da tela
//!
//! Sem buffers de armazenamento nem compute, a lista de luzes de cada pixel vem de uma **grade de
//! regiões** de [`LADO_REGIAO_PX`] pixels feita na CPU a cada quadro ([`agrupar`]) e gravada em
//! texturas: a grade (`R32Uint`: `(deslocamento << 8) | quantidade`) e a lista de índices
//! (`R16Uint`). Uma região guarda até [`MAX_LUZES_POR_REGIAO`] luzes (as mais intensas); a cena,
//! até [`MAX_LUZES`].

use crate::matematica::{
    Mat4, V3, comprimento, dot, normalizar, olhar_para, perspectiva, recortar,
};

use super::opcoes::QualidadeRealista;

/// Luzes que uma cena pode ter (as mais intensas, se passar).
pub const MAX_LUZES: usize = 1024;
/// Luzes por região da tela.
pub const MAX_LUZES_POR_REGIAO: usize = 64;
/// Lado de cada região da grade, em pixels.
pub const LADO_REGIAO_PX: u32 = 32;
/// Iluminância (lux) em que uma luz deixa de contar.
pub const LIMIAR_LUX: f64 = 0.5;
/// Eficácia luminosa padrão de um LED moderno, em lm/W (usada ao dar a potência em watts sem dizer
/// a eficácia).
pub const EFICACIA_LED_LM_POR_W: f64 = 100.0;
/// Largura do mapa de luzes em texels (256 luzes de 4 texels por linha).
pub const LUZES_POR_LINHA: usize = 256;
/// Largura da textura de lista de índices.
pub const LARGURA_LISTA: u32 = 2048;
/// Alcance máximo de qualquer luz, em mm (50 m).
pub const ALCANCE_MAXIMO_MM: f64 = 50_000.0;
/// Aberturas de spot aceitas (graus, ângulo total do cone).
pub const ABERTURA_MINIMA_GRAUS: f64 = 2.0;
pub const ABERTURA_MAXIMA_GRAUS: f64 = 170.0;

/// Quanta luz a fonte emite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fluxo {
    /// Fluxo luminoso total, em lúmens.
    Lumens(f64),
    /// Só para a [fita](TipoLuz::Fita): lúmens por metro de comprimento.
    LumensPorMetro(f64),
    /// Potência elétrica e eficácia luminosa (lm/W). LED: ~100; incandescente: ~12.
    Watts { watts: f64, lumens_por_watt: f64 },
}

/// O tipo de luz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TipoLuz {
    /// Isotrópica, num ponto.
    Pontual,
    /// Cone: `direcao` (para onde a luz vai), `abertura_graus` (**ângulo total** do cone, como no
    /// catálogo: 60° = 30° de cada lado do eixo) e `suavidade` (0 = borda dura, 1 = a intensidade
    /// cai do eixo até a borda; o miolo sem queda é `1 − suavidade` do meio-ângulo).
    Spot {
        direcao: V3,
        abertura_graus: f64,
        suavidade: f64,
    },
    /// Fita de LED: do ponto `posicao` até `fim`, emitindo (Lambert) em torno de `direcao_emissao`.
    Fita { fim: V3, direcao_emissao: V3 },
}

/// Uma luz da cena (em mm, mundo, Z para cima).
#[derive(Clone, Debug, PartialEq)]
pub struct Luz {
    /// Posição (o início, na fita).
    pub posicao: V3,
    pub tipo: TipoLuz,
    pub fluxo: Fluxo,
    /// Temperatura de cor em kelvin (1000 a 40000): 2700 = incandescente quente, 4000 = neutra,
    /// 6500 = luz do dia.
    pub temperatura_k: f64,
    /// Projeta sombra (só vale para spots; ver o [módulo](self)).
    pub sombra: bool,
}

impl Luz {
    pub fn pontual(posicao: V3, lumens: f64, temperatura_k: f64) -> Self {
        Luz {
            posicao,
            tipo: TipoLuz::Pontual,
            fluxo: Fluxo::Lumens(lumens),
            temperatura_k,
            sombra: false,
        }
    }

    pub fn spot(
        posicao: V3,
        direcao: V3,
        abertura_graus: f64,
        suavidade: f64,
        lumens: f64,
        temperatura_k: f64,
    ) -> Self {
        Luz {
            posicao,
            tipo: TipoLuz::Spot {
                direcao,
                abertura_graus,
                suavidade,
            },
            fluxo: Fluxo::Lumens(lumens),
            temperatura_k,
            sombra: true,
        }
    }

    pub fn fita(
        inicio: V3,
        fim: V3,
        direcao_emissao: V3,
        lumens_por_metro: f64,
        temperatura_k: f64,
    ) -> Self {
        Luz {
            posicao: inicio,
            tipo: TipoLuz::Fita {
                fim,
                direcao_emissao,
            },
            fluxo: Fluxo::LumensPorMetro(lumens_por_metro),
            temperatura_k,
            sombra: false,
        }
    }

    /// Comprimento da fita, em mm (0 nas outras).
    pub fn comprimento_mm(&self) -> f64 {
        match self.tipo {
            TipoLuz::Fita { fim, .. } => comprimento([
                fim[0] - self.posicao[0],
                fim[1] - self.posicao[1],
                fim[2] - self.posicao[2],
            ]),
            _ => 0.0,
        }
    }

    /// O fluxo total, em lúmens.
    pub fn lumens(&self) -> f64 {
        match self.fluxo {
            Fluxo::Lumens(l) => l,
            Fluxo::LumensPorMetro(m) => m * self.comprimento_mm() / 1000.0,
            Fluxo::Watts {
                watts,
                lumens_por_watt,
            } => watts * lumens_por_watt,
        }
    }

    /// Meio-ângulo do cone do spot, em radianos (π para as outras: toda a esfera).
    pub fn meio_angulo(&self) -> f64 {
        match self.tipo {
            TipoLuz::Spot { abertura_graus, .. } => {
                abertura_graus
                    .clamp(ABERTURA_MINIMA_GRAUS, ABERTURA_MAXIMA_GRAUS)
                    .to_radians()
                    / 2.0
            }
            _ => std::f64::consts::PI,
        }
    }

    /// Intensidade luminosa em candelas: a do eixo no spot e na pontual; na fita, a de **todo** o
    /// fluxo concentrado num ponto (`Φ/π`, para ordenar e calcular o alcance sem subestimar).
    pub fn intensidade_cd(&self) -> f64 {
        let fluxo = self.lumens().max(0.0);
        match self.tipo {
            TipoLuz::Pontual => fluxo / (4.0 * std::f64::consts::PI),
            TipoLuz::Spot { .. } => {
                fluxo / (2.0 * std::f64::consts::PI * (1.0 - self.meio_angulo().cos()))
            }
            TipoLuz::Fita { .. } => fluxo / std::f64::consts::PI,
        }
    }

    /// A cor da luz (RGB linear, luminância 1; ver [`kelvin_para_rgb`]).
    pub fn cor(&self) -> [f64; 3] {
        kelvin_para_rgb(self.temperatura_k)
    }

    /// Alcance em mm: onde a iluminância do eixo cai a [`LIMIAR_LUX`].
    pub fn alcance_mm(&self) -> f64 {
        let metros = (self.intensidade_cd() / LIMIAR_LUX).sqrt();
        (metros * 1000.0).clamp(1.0, ALCANCE_MAXIMO_MM)
    }

    /// A luz é utilizável: números finitos, fluxo positivo, temperatura na faixa, e um spot com
    /// direção não nula (a fita, com início e fim diferentes).
    pub fn e_valida(&self) -> bool {
        let finito = |v: V3| v.iter().all(|c| c.is_finite());
        let base = finito(self.posicao)
            && self.lumens().is_finite()
            && self.lumens() > 0.0
            && self.temperatura_k.is_finite();
        base && match self.tipo {
            TipoLuz::Pontual => true,
            TipoLuz::Spot {
                direcao,
                abertura_graus,
                suavidade,
            } => {
                finito(direcao)
                    && comprimento(direcao) > 1e-9
                    && abertura_graus.is_finite()
                    && suavidade.is_finite()
            }
            TipoLuz::Fita {
                fim,
                direcao_emissao,
            } => {
                finito(fim)
                    && finito(direcao_emissao)
                    && comprimento(direcao_emissao) > 1e-9
                    && self.comprimento_mm() > 1e-6
            }
        }
    }
}

/// Cor de um corpo negro de `kelvin` como RGB **linear** (sRGB) de luminância relativa 1, de modo
/// que os lúmens continuam valendo o que a potência diz e só a cor muda.
///
/// A cromaticidade vem da aproximação de **Krystek (1985)** do lugar geométrico de Planck no
/// diagrama CIE 1960 UCS (válida de 1000 a 15000 K; fora disso o valor é preso aos extremos);
/// depois xyY → XYZ → sRGB linear (matriz da IEC 61966-2-1, ponto branco D65); canais negativos
/// (cores fora da gama sRGB, nas temperaturas muito baixas) são zerados e o resultado é
/// renormalizado para a luminância 1.
pub fn kelvin_para_rgb(kelvin: f64) -> [f64; 3] {
    let (x, y) = cromaticidade_de_planck(kelvin);
    // xyY (Y = 1) -> XYZ.
    let (xx, zz) = (x / y, (1.0 - x - y) / y);
    let r = 3.240_454_2 * xx - 1.537_138_5 - 0.498_531_4 * zz;
    let g = -0.969_266 * xx + 1.876_010_8 + 0.041_556 * zz;
    let b = 0.055_643_4 * xx - 0.204_025_9 + 1.057_225_2 * zz;
    let (r, g, b) = (r.max(0.0), g.max(0.0), b.max(0.0));
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if lum <= 1e-12 {
        return [1.0; 3];
    }
    [r / lum, g / lum, b / lum]
}

/// Cromaticidade CIE 1931 `(x, y)` do corpo negro (Krystek 1985).
pub fn cromaticidade_de_planck(kelvin: f64) -> (f64, f64) {
    let t = if kelvin.is_finite() {
        kelvin.clamp(1000.0, 15000.0)
    } else {
        6500.0
    };
    let u = (0.860_117_757 + 1.541_182_54e-4 * t + 1.286_412_12e-7 * t * t)
        / (1.0 + 8.424_202_35e-4 * t + 7.081_451_63e-7 * t * t);
    let v = (0.317_398_726 + 4.228_062_45e-5 * t + 4.204_816_91e-8 * t * t)
        / (1.0 - 2.897_418_16e-5 * t + 1.614_560_53e-7 * t * t);
    let d = 2.0 * u - 8.0 * v + 4.0;
    (3.0 * u / d, 2.0 * v / d)
}

/// As luzes prontas para a GPU: válidas, ordenadas da mais para a menos intensa (cd; desempate
/// pela ordem original) e cortadas em [`MAX_LUZES`].
#[derive(Clone, Debug, PartialEq)]
pub struct LuzesPreparadas {
    /// A luz de cada posição e o índice dela na lista original.
    pub luzes: Vec<(usize, Luz)>,
}

/// Valida e ordena as luzes.
pub fn preparar(luzes: &[Luz]) -> LuzesPreparadas {
    let mut v: Vec<(usize, Luz)> = luzes
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, l)| l.e_valida())
        .collect();
    v.sort_by(|a, b| {
        b.1.intensidade_cd()
            .total_cmp(&a.1.intensidade_cd())
            .then(a.0.cmp(&b.0))
    });
    v.truncate(MAX_LUZES);
    LuzesPreparadas { luzes: v }
}

/// Uma luz com sombra: o índice dela em [`LuzesPreparadas::luzes`] e a matriz (mundo relativo →
/// recorte do mapa de sombra) e a escala do texel (`2 tan(meio-ângulo) / tamanho`, o lado do texel
/// em mm por mm de distância).
#[derive(Clone, Debug, PartialEq)]
pub struct SombraSpot {
    pub indice: usize,
    pub matriz: Mat4,
    pub escala_texel: f64,
}

impl LuzesPreparadas {
    /// Os spots que projetam sombra: até `q.sombras_spot`, os mais intensos com `sombra` ligada.
    /// `origem` é a origem da geometria na GPU; o plano de profundidade vai de 5 mm até o alcance.
    pub fn sombras(&self, q: &QualidadeRealista, origem: V3) -> Vec<SombraSpot> {
        let mut r = Vec::new();
        for (i, (_, l)) in self.luzes.iter().enumerate() {
            if r.len() >= q.sombras_spot as usize {
                break;
            }
            let TipoLuz::Spot { direcao, .. } = l.tipo else {
                continue;
            };
            if !l.sombra {
                continue;
            }
            let pos = [
                l.posicao[0] - origem[0],
                l.posicao[1] - origem[1],
                l.posicao[2] - origem[2],
            ];
            let d = normalizar(direcao);
            let alvo = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
            let cima = if d[2].abs() > 0.99 {
                [0.0, 1.0, 0.0]
            } else {
                [0.0, 0.0, 1.0]
            };
            let meio = l.meio_angulo();
            // Um pouco além da borda do cone, para o filtro PCF não cortar a sombra na borda.
            let fov = (2.0 * meio * 1.06).min(170f64.to_radians());
            let visao = olhar_para(pos, alvo, cima);
            let proj = perspectiva(fov, 1.0, 5.0, l.alcance_mm().max(10.0));
            r.push(SombraSpot {
                indice: i,
                matriz: crate::matematica::multiplicar(&proj, &visao),
                escala_texel: 2.0 * (fov / 2.0).tan() / f64::from(q.tamanho_sombra_spot),
            });
        }
        r
    }

    /// Os texels `Rgba32Float` do mapa de luzes (4 por luz, 256 luzes por linha), com as posições
    /// relativas a `origem`. `sombras` diz qual luz tem qual camada de sombra.
    ///
    /// | texel | conteúdo |
    /// |---|---|
    /// | 0 | posição (xyz) e tipo (0 pontual, 1 spot, 2 fita) |
    /// | 1 | cor × intensidade (rgb; fita: cd por metro de fita) e alcance em mm |
    /// | 2 | spot: direção e cosseno do meio-ângulo; fita: eixo de emissão e comprimento (mm) |
    /// | 3 | spot: cosseno interno, camada da sombra (−1 = sem) e escala do texel; fita: direção do segmento |
    pub fn texels(&self, origem: V3, sombras: &[SombraSpot]) -> Vec<f32> {
        let linhas = self.luzes.len().div_ceil(LUZES_POR_LINHA).max(1);
        let mut v = vec![0.0f32; LUZES_POR_LINHA * 4 * linhas * 4];
        for (k, (_, l)) in self.luzes.iter().enumerate() {
            let (x, y) = ((k % LUZES_POR_LINHA) * 4, k / LUZES_POR_LINHA);
            let base = (y * LUZES_POR_LINHA * 4 + x) * 4;
            let rel = |p: V3| {
                [
                    (p[0] - origem[0]) as f32,
                    (p[1] - origem[1]) as f32,
                    (p[2] - origem[2]) as f32,
                ]
            };
            let cor = l.cor();
            let alcance = l.alcance_mm() as f32;
            let p = rel(l.posicao);
            let (tipo, intensidade) = match l.tipo {
                TipoLuz::Pontual => (0.0, l.intensidade_cd()),
                TipoLuz::Spot { .. } => (1.0, l.intensidade_cd()),
                // Fita: cd por metro de fita (J0 = Φ_m / π).
                TipoLuz::Fita { .. } => (
                    2.0,
                    l.lumens() / (l.comprimento_mm() / 1000.0).max(1e-9) / std::f64::consts::PI,
                ),
            };
            let t0 = [p[0], p[1], p[2], tipo];
            let t1 = [
                (cor[0] * intensidade) as f32,
                (cor[1] * intensidade) as f32,
                (cor[2] * intensidade) as f32,
                alcance,
            ];
            let (t2, t3) = match l.tipo {
                TipoLuz::Pontual => ([0.0; 4], [0.0, -1.0, 0.0, 0.0]),
                TipoLuz::Spot {
                    direcao, suavidade, ..
                } => {
                    let d = normalizar(direcao);
                    let meio = l.meio_angulo();
                    let interno = meio * (1.0 - suavidade.clamp(0.0, 1.0));
                    let camada = sombras
                        .iter()
                        .position(|s| s.indice == k)
                        .map_or(-1.0, |i| i as f32);
                    let escala = sombras
                        .iter()
                        .find(|s| s.indice == k)
                        .map_or(0.0, |s| s.escala_texel as f32);
                    (
                        [d[0] as f32, d[1] as f32, d[2] as f32, meio.cos() as f32],
                        [interno.cos() as f32, camada, escala, 0.0],
                    )
                }
                TipoLuz::Fita {
                    fim,
                    direcao_emissao,
                } => {
                    let e = normalizar(direcao_emissao);
                    let seg = normalizar([
                        fim[0] - l.posicao[0],
                        fim[1] - l.posicao[1],
                        fim[2] - l.posicao[2],
                    ]);
                    (
                        [
                            e[0] as f32,
                            e[1] as f32,
                            e[2] as f32,
                            l.comprimento_mm() as f32,
                        ],
                        [seg[0] as f32, seg[1] as f32, seg[2] as f32, 0.0],
                    )
                }
            };
            for (i, t) in [t0, t1, t2, t3].iter().enumerate() {
                v[base + i * 4..base + i * 4 + 4].copy_from_slice(t);
            }
        }
        v
    }

    /// Esfera que envolve a região de influência de uma luz: centro (mundo) e raio (mm).
    fn esfera(&self, k: usize) -> (V3, f64) {
        let l = &self.luzes[k].1;
        let alcance = l.alcance_mm();
        match l.tipo {
            TipoLuz::Fita { fim, .. } => {
                let c = [
                    (l.posicao[0] + fim[0]) * 0.5,
                    (l.posicao[1] + fim[1]) * 0.5,
                    (l.posicao[2] + fim[2]) * 0.5,
                ];
                (c, l.comprimento_mm() * 0.5 + alcance)
            }
            _ => (l.posicao, alcance),
        }
    }
}

/// A grade de regiões: para cada região, as luzes que podem acendê-la.
#[derive(Clone, Debug, PartialEq)]
pub struct Agrupamento {
    pub regioes_x: u32,
    pub regioes_y: u32,
    /// `(deslocamento << 8) | quantidade` por região, linha a linha.
    pub grade: Vec<u32>,
    /// Índices das luzes (em [`LuzesPreparadas::luzes`]), uma região depois da outra.
    pub lista: Vec<u16>,
    /// Regiões que passaram de [`MAX_LUZES_POR_REGIAO`] e perderam luzes.
    pub regioes_cheias: u32,
}

impl Agrupamento {
    /// As luzes de uma região.
    pub fn luzes_da_regiao(&self, rx: u32, ry: u32) -> &[u16] {
        let v = self.grade[(ry * self.regioes_x + rx) as usize];
        let (inicio, n) = ((v >> 8) as usize, (v & 0xff) as usize);
        &self.lista[inicio..inicio + n]
    }
}

/// Retângulo de regiões `(x0, y0, x1, y1)` (inclusivo) tocado pela esfera, ou `None` se ela fica
/// fora da tela. Se algum canto da caixa da esfera passa por trás do olho, vale a tela inteira.
fn regioes_da_esfera(
    centro: V3,
    raio: f64,
    vp: &Mat4,
    largura: u32,
    altura: u32,
    rx: u32,
    ry: u32,
) -> Option<(u32, u32, u32, u32)> {
    let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
    for i in 0..8 {
        let p = [
            centro[0] + if i & 1 == 0 { -raio } else { raio },
            centro[1] + if i & 2 == 0 { -raio } else { raio },
            centro[2] + if i & 4 == 0 { -raio } else { raio },
        ];
        let c = recortar(vp, p);
        if c[3] <= 1e-6 {
            return Some((0, 0, rx - 1, ry - 1));
        }
        let (x, y) = (
            (c[0] / c[3] * 0.5 + 0.5) * f64::from(largura),
            (0.5 - c[1] / c[3] * 0.5) * f64::from(altura),
        );
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x), max[1].max(y)];
    }
    // Margem de 2 pixels (o deslocamento subpixel do acúmulo e o arredondamento).
    let (x0, y0, x1, y1) = (min[0] - 2.0, min[1] - 2.0, max[0] + 2.0, max[1] + 2.0);
    if x1 < 0.0 || y1 < 0.0 || x0 >= f64::from(largura) || y0 >= f64::from(altura) {
        return None;
    }
    let lado = f64::from(LADO_REGIAO_PX);
    let tx = |v: f64, m: u32| ((v.max(0.0) / lado).floor() as u32).min(m - 1);
    Some((tx(x0, rx), tx(y0, ry), tx(x1, rx), tx(y1, ry)))
}

/// Agrupa as luzes por região da tela. `vp` é a matriz de visão-projeção com o mundo relativo a
/// `origem` (a que vai para a GPU, **sem** o deslocamento subpixel); a esfera de cada luz usa as
/// posições relativas a `origem`. As luzes entram em cada região na ordem de intensidade.
pub fn agrupar(
    luzes: &LuzesPreparadas,
    origem: V3,
    vp: &Mat4,
    largura: u32,
    altura: u32,
) -> Agrupamento {
    let (largura, altura) = (largura.max(1), altura.max(1));
    let regioes_x = largura.div_ceil(LADO_REGIAO_PX);
    let regioes_y = altura.div_ceil(LADO_REGIAO_PX);
    let mut por_regiao: Vec<Vec<u16>> = vec![Vec::new(); (regioes_x * regioes_y) as usize];
    let mut cheias = vec![false; por_regiao.len()];
    for k in 0..luzes.luzes.len() {
        let (c, r) = luzes.esfera(k);
        let c = [c[0] - origem[0], c[1] - origem[1], c[2] - origem[2]];
        let Some((x0, y0, x1, y1)) =
            regioes_da_esfera(c, r, vp, largura, altura, regioes_x, regioes_y)
        else {
            continue;
        };
        for ry in y0..=y1 {
            for rx in x0..=x1 {
                let i = (ry * regioes_x + rx) as usize;
                if por_regiao[i].len() < MAX_LUZES_POR_REGIAO {
                    por_regiao[i].push(k as u16);
                } else {
                    cheias[i] = true;
                }
            }
        }
    }
    let mut grade = Vec::with_capacity(por_regiao.len());
    let mut lista = Vec::new();
    for l in &por_regiao {
        grade.push(((lista.len() as u32) << 8) | l.len() as u32);
        lista.extend_from_slice(l);
    }
    Agrupamento {
        regioes_x,
        regioes_y,
        grade,
        lista,
        regioes_cheias: cheias.iter().filter(|c| **c).count() as u32,
    }
}

/// Distância (mm) entre dois pontos; auxiliar dos testes e da bancada.
pub fn distancia_ate(a: V3, b: V3) -> f64 {
    dot(
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]],
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]],
    )
    .sqrt()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::camera::CameraVista;

    fn camera() -> CameraVista {
        CameraVista {
            olho: [0.0, -4000.0, 1500.0],
            alvo: [0.0, 0.0, 1000.0],
            cima: [0.0, 0.0, 1.0],
            projecao: crate::Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            perto: 100.0,
            longe: 50_000.0,
        }
    }

    fn vp(c: &CameraVista, origem: V3, l: u32, a: u32) -> Mat4 {
        c.matriz_visao_projecao_relativa(origem, f64::from(l) / f64::from(a))
    }

    #[test]
    fn kelvin_confere_com_a_cromaticidade_publicada_do_corpo_negro() {
        // Valores de referência (CIE 1931 2°, tabela do locus de Planck, Wyszecki & Stiles).
        let tabela = [
            (2000.0, 0.5267, 0.4133),
            (2700.0, 0.4599, 0.4106),
            (3000.0, 0.4369, 0.4041),
            (4000.0, 0.3805, 0.3768),
            (5000.0, 0.3451, 0.3516),
            (6500.0, 0.3135, 0.3237),
            (10000.0, 0.2807, 0.2884),
        ];
        for (k, x, y) in tabela {
            let (cx, cy) = cromaticidade_de_planck(k);
            assert!(
                (cx - x).abs() < 0.003 && (cy - y).abs() < 0.003,
                "{k} K: ({cx}, {cy})"
            );
        }
    }

    #[test]
    fn kelvin_da_rgb_de_luminancia_um_quente_para_baixo_e_frio_para_cima() {
        for k in [1800.0, 2700.0, 3000.0, 4000.0, 6500.0, 10000.0] {
            let c = kelvin_para_rgb(k);
            let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            assert!((lum - 1.0).abs() < 1e-9, "{k}: {lum}");
            assert!(c.iter().all(|v| *v >= 0.0));
        }
        let q = kelvin_para_rgb(2700.0);
        assert!(q[0] > q[1] && q[1] > q[2], "{q:?}");
        // Conhecido (a cor de 2700 K em sRGB 8 bits é ~(255, 169, 87), em luz linear ~(1; 0,40;
        // 0,095)): o verde fica em ~40 % do vermelho e o azul em ~10 %.
        assert!(q[1] / q[0] > 0.3 && q[1] / q[0] < 0.5, "{q:?}");
        assert!(q[2] / q[0] > 0.05 && q[2] / q[0] < 0.15, "{q:?}");
        let f = kelvin_para_rgb(10000.0);
        assert!(f[2] > f[0], "{f:?}");
        // 6500 K é quase branco.
        let d = kelvin_para_rgb(6500.0);
        assert!(d.iter().all(|v| (v - 1.0).abs() < 0.08), "{d:?}");
        // Fora da faixa e não finito não derrubam.
        assert_eq!(kelvin_para_rgb(-5.0), kelvin_para_rgb(1000.0));
        assert!(kelvin_para_rgb(f64::NAN).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn lumens_viram_candelas_pelas_formulas() {
        let p = Luz::pontual([0.0; 3], 1000.0, 3000.0);
        assert!((p.intensidade_cd() - 1000.0 / (4.0 * std::f64::consts::PI)).abs() < 1e-9);
        // Spot de 60 graus: I = 1000 / (2π (1 − cos 30°)).
        let s = Luz::spot([0.0; 3], [0.0, 0.0, -1.0], 60.0, 0.2, 1000.0, 3000.0);
        let esperado = 1000.0 / (2.0 * std::f64::consts::PI * (1.0 - 30f64.to_radians().cos()));
        assert!((s.intensidade_cd() - esperado).abs() < 1e-6);
        assert!(s.intensidade_cd() > 5.0 * p.intensidade_cd());
        // Watts com a eficácia: 10 W a 100 lm/W = 1000 lm.
        let mut w = p.clone();
        w.fluxo = Fluxo::Watts {
            watts: 10.0,
            lumens_por_watt: EFICACIA_LED_LM_POR_W,
        };
        assert_eq!(w.lumens(), 1000.0);
        // Fita de 2 m a 600 lm/m: 1200 lm.
        let f = Luz::fita(
            [0.0; 3],
            [2000.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            600.0,
            3000.0,
        );
        assert!((f.lumens() - 1200.0).abs() < 1e-9);
        assert!((f.comprimento_mm() - 2000.0).abs() < 1e-9);
    }

    #[test]
    fn o_alcance_e_onde_a_iluminancia_cai_ao_limiar_e_cresce_com_a_potencia() {
        let p = Luz::pontual([0.0; 3], 1000.0, 3000.0);
        let r = p.alcance_mm() / 1000.0;
        // I / r² = limiar.
        assert!((p.intensidade_cd() / (r * r) - LIMIAR_LUX).abs() < 1e-6);
        let forte = Luz::pontual([0.0; 3], 4000.0, 3000.0);
        assert!((forte.alcance_mm() / p.alcance_mm() - 2.0).abs() < 1e-6);
        // Luz absurda fica presa ao máximo.
        assert_eq!(
            Luz::pontual([0.0; 3], 1e12, 3000.0).alcance_mm(),
            ALCANCE_MAXIMO_MM
        );
    }

    #[test]
    fn luzes_invalidas_sao_descartadas_e_as_validas_ordenadas_pela_intensidade() {
        let boas = [
            Luz::pontual([0.0; 3], 100.0, 3000.0),
            Luz::pontual([1.0, 0.0, 0.0], 800.0, 3000.0),
            Luz::pontual([2.0, 0.0, 0.0], 400.0, 3000.0),
        ];
        let mut todas = boas.to_vec();
        todas.push(Luz::pontual([f64::NAN, 0.0, 0.0], 100.0, 3000.0));
        todas.push(Luz::pontual([0.0; 3], -5.0, 3000.0));
        todas.push(Luz::pontual([0.0; 3], 0.0, 3000.0));
        todas.push(Luz::spot([0.0; 3], [0.0; 3], 40.0, 0.1, 500.0, 3000.0));
        todas.push(Luz::fita(
            [0.0; 3],
            [0.0; 3],
            [0.0, 0.0, -1.0],
            500.0,
            3000.0,
        ));
        let p = preparar(&todas);
        let ordem: Vec<usize> = p.luzes.iter().map(|(i, _)| *i).collect();
        assert_eq!(ordem, vec![1, 2, 0]);
        // Mais que o limite: só as mais intensas.
        let muitas: Vec<Luz> = (0..MAX_LUZES + 10)
            .map(|i| Luz::pontual([i as f64, 0.0, 0.0], 100.0 + i as f64, 3000.0))
            .collect();
        let p = preparar(&muitas);
        assert_eq!(p.luzes.len(), MAX_LUZES);
        assert_eq!(p.luzes[0].0, MAX_LUZES + 9);
    }

    #[test]
    fn so_os_spots_mais_intensos_com_sombra_ganham_camada() {
        let mut q = QualidadeRealista::navegacao();
        q.sombras_spot = 2;
        let mut luzes = vec![Luz::pontual([0.0; 3], 9000.0, 3000.0)];
        for (i, lm) in [300.0, 900.0, 600.0, 1200.0].iter().enumerate() {
            luzes.push(Luz::spot(
                [i as f64 * 500.0, 0.0, 2500.0],
                [0.0, 0.0, -1.0],
                50.0,
                0.3,
                *lm,
                3000.0,
            ));
        }
        luzes[2].sombra = false; // o de 900 lm não projeta sombra
        let p = preparar(&luzes);
        let s = p.sombras(&q, [0.0; 3]);
        assert_eq!(s.len(), 2);
        // Ordem de intensidade: pontual 9000 (cd 716), spot 1200, 900 (sem sombra), 600, 300.
        let originais: Vec<usize> = s.iter().map(|x| p.luzes[x.indice].0).collect();
        assert_eq!(originais, vec![4, 3]);
        // A matriz leva um ponto no eixo do cone ao centro do mapa.
        let spot = &p.luzes[s[0].indice].1;
        let ponto = [spot.posicao[0], spot.posicao[1], spot.posicao[2] - 1500.0];
        let c = recortar(&s[0].matriz, ponto);
        assert!((c[0] / c[3]).abs() < 1e-9 && (c[1] / c[3]).abs() < 1e-9);
        assert!(c[2] / c[3] > 0.0 && c[2] / c[3] < 1.0);
        // Sem sombras pedidas, nenhuma.
        q.sombras_spot = 0;
        assert!(p.sombras(&q, [0.0; 3]).is_empty());
    }

    #[test]
    fn a_tabela_guarda_posicao_relativa_cor_alcance_cone_e_camada_de_sombra() {
        let q = QualidadeRealista::navegacao();
        let luzes = vec![
            Luz::pontual([1100.0, 200.0, 300.0], 1000.0, 2700.0),
            Luz::spot(
                [0.0, 0.0, 2500.0],
                [0.0, 0.0, -2.0],
                60.0,
                0.5,
                1000.0,
                4000.0,
            ),
            Luz::fita(
                [0.0, 0.0, 0.0],
                [3000.0, 0.0, 0.0],
                [0.0, 0.0, -1.0],
                600.0,
                3000.0,
            ),
        ];
        let p = preparar(&luzes);
        let sombras = p.sombras(&q, [100.0, 0.0, 0.0]);
        let t = p.texels([100.0, 0.0, 0.0], &sombras);
        assert_eq!(t.len(), LUZES_POR_LINHA * 4 * 4);
        // Posição das luzes na ordem de intensidade: spot (cd alto), fita (Φ/π = 573), pontual (80).
        let ordem: Vec<usize> = p.luzes.iter().map(|(i, _)| *i).collect();
        assert_eq!(ordem, vec![1, 2, 0]);
        // Spot: tipo 1, posição relativa (−100, 0, 2500), direção normalizada, cos(30°), interno
        // cos(15°), camada 0.
        assert_eq!(&t[0..4], &[-100.0, 0.0, 2500.0, 1.0]);
        assert!((t[8] - 0.0).abs() < 1e-6 && (t[10] + 1.0).abs() < 1e-6);
        assert!((t[11] - 30f32.to_radians().cos()).abs() < 1e-6);
        assert!((t[12] - 15f32.to_radians().cos()).abs() < 1e-6);
        assert_eq!(t[13], 0.0);
        assert!(t[14] > 0.0);
        // A cor × intensidade tem a proporção de 4000 K e o alcance bate com o da luz.
        let cor = luzes[1].cor();
        assert!((f64::from(t[4]) / f64::from(t[5]) - cor[0] / cor[1]).abs() < 1e-3);
        assert!((f64::from(t[7]) - luzes[1].alcance_mm()).abs() < 1e-2);
        // Fita (segundo): tipo 2, eixo de emissão para baixo, comprimento 3000, segmento em +X.
        let f = 16;
        assert_eq!(t[f + 3], 2.0);
        assert_eq!(&t[f + 8..f + 12], &[0.0, 0.0, -1.0, 3000.0]);
        assert_eq!(&t[f + 12..f + 15], &[1.0, 0.0, 0.0]);
        // J0 = 600 lm/m / π.
        assert!(
            (f64::from(t[f + 5]) / luzes[2].cor()[1] - 600.0 / std::f64::consts::PI).abs() < 0.01
        );
        // Pontual (terceiro): tipo 0.
        assert_eq!(t[32 + 3], 0.0);
        assert_eq!(t[32 + 13], -1.0);
    }

    #[test]
    fn o_agrupamento_poe_cada_luz_so_nas_regioes_que_ela_alcanca() {
        let (l, a) = (640, 360);
        let c = camera();
        let m = vp(&c, [0.0; 3], l, a);
        // Uma luz fraca à esquerda (alcance de ~1,6 m), uma à direita.
        let esq = Luz::pontual([-2800.0, 0.0, 1000.0], 15.0, 3000.0);
        let dir = Luz::pontual([2800.0, 0.0, 1000.0], 15.0, 3000.0);
        assert!(esq.alcance_mm() < 1700.0);
        let p = preparar(&[esq, dir]);
        let g = agrupar(&p, [0.0; 3], &m, l, a);
        assert_eq!((g.regioes_x, g.regioes_y), (20, 12));
        assert_eq!(g.grade.len(), 240);
        // Região da esquerda só tem a luz da esquerda; a da direita, a da direita; o centro, nenhuma.
        let ids = |rx, ry| -> Vec<usize> {
            g.luzes_da_regiao(rx, ry)
                .iter()
                .map(|k| p.luzes[usize::from(*k)].0)
                .collect()
        };
        assert_eq!(ids(3, 6), vec![0]);
        assert_eq!(ids(16, 6), vec![1]);
        assert!(ids(10, 6).is_empty());
        // Ninguém está em lugar nenhum fora dos retângulos: a soma das listas confere.
        assert_eq!(
            g.lista.len(),
            g.grade.iter().map(|v| (v & 0xff) as usize).sum::<usize>()
        );
    }

    #[test]
    fn luz_fora_da_tela_nao_entra_e_luz_atras_do_olho_vale_a_tela_toda() {
        let (l, a) = (320, 180);
        let c = camera();
        let m = vp(&c, [0.0; 3], l, a);
        let longe = Luz::pontual([60_000.0, 0.0, 1000.0], 50.0, 3000.0);
        let p = preparar(&[longe]);
        assert!(agrupar(&p, [0.0; 3], &m, l, a).lista.is_empty());
        // Uma luz forte junto do olho (a esfera cruza o plano do olho): tela inteira.
        let perto = Luz::pontual([0.0, -4100.0, 1500.0], 5000.0, 3000.0);
        let g = agrupar(&preparar(&[perto]), [0.0; 3], &m, l, a);
        assert_eq!(g.lista.len() as u32, g.regioes_x * g.regioes_y);
    }

    #[test]
    fn a_regiao_cheia_guarda_as_mais_intensas_e_conta_as_cheias() {
        let (l, a) = (320, 180);
        let c = camera();
        let m = vp(&c, [0.0; 3], l, a);
        let luzes: Vec<Luz> = (0..MAX_LUZES_POR_REGIAO + 20)
            .map(|i| Luz::pontual([0.0, 0.0, 1000.0], 500.0 + i as f64, 3000.0))
            .collect();
        let p = preparar(&luzes);
        let g = agrupar(&p, [0.0; 3], &m, l, a);
        let (rx, ry) = (g.regioes_x / 2, g.regioes_y / 2);
        let no_centro = g.luzes_da_regiao(rx, ry);
        assert_eq!(no_centro.len(), MAX_LUZES_POR_REGIAO);
        // As guardadas são as primeiras da ordem de intensidade (índices 0..63 da lista preparada).
        assert_eq!(no_centro[0], 0);
        assert_eq!(
            usize::from(no_centro[MAX_LUZES_POR_REGIAO - 1]),
            MAX_LUZES_POR_REGIAO - 1
        );
        assert!(g.regioes_cheias > 0);
    }

    #[test]
    fn o_agrupamento_e_deterministico() {
        let (l, a) = (640, 360);
        let m = vp(&camera(), [10.0, 0.0, 0.0], l, a);
        let luzes: Vec<Luz> = (0..200)
            .map(|i| {
                Luz::pontual(
                    [
                        (i % 20) as f64 * 300.0 - 3000.0,
                        (i / 20) as f64 * 400.0,
                        2400.0,
                    ],
                    400.0,
                    3000.0,
                )
            })
            .collect();
        let p = preparar(&luzes);
        assert_eq!(
            agrupar(&p, [10.0, 0.0, 0.0], &m, l, a),
            agrupar(&p, [10.0, 0.0, 0.0], &m, l, a)
        );
    }
}
