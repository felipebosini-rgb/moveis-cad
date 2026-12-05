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
//! | spot | `I = Φ / (2π (1 − cos β))`, `β` = meio-ângulo da abertura (a de **meia intensidade**, como nos catálogos): o fluxo é o nominal, com ou sem suavidade (ver abaixo) |
//! | fita | luz em linha com emissão de Lambert em torno de um eixo: `J0 = Φ_m / π` cd por metro de fita, `I(ω) = J0 · dl · cosθ_e` |
//!
//! A **fita** é tratada como uma linha de comprimento `L` com emissão de Lambert: o termo difuso é
//! a **integral exata** da iluminância ao longo do segmento (forma fechada, com os trechos
//! cortados onde o cosseno de emissão ou o de recepção muda de sinal), sem amostras e portanto sem
//! "bolinhas" a qualquer distância; o termo especular usa o ponto da fita mais perto do raio
//! refletido (ponto representativo, Karis 2013), com o lobo alargado pelo comprimento visto.
//!
//! # O cone do spot
//!
//! `abertura_graus` é o **ângulo total de meia intensidade** (50 % da intensidade do eixo), como nos
//! catálogos e arquivos IES ("beam angle"). A `suavidade` abre uma transição suave (smoothstep no
//! cosseno) em volta desse ângulo: o cosseno do ângulo de **meia intensidade** fica **no meio** da
//! transição, de `cos β − h` (corte, intensidade 0) a `cos β + h` (miolo, intensidade 1), com
//! `h = suavidade · min(1 − cos β, cos β)`. Como o smoothstep tem média 1/2 nessa faixa, o fluxo
//! do cone é exatamente `I · 2π (1 − cos β)` para **qualquer** suavidade: o fluxo nominal se
//! conserva (teste numérico em [`Luz::perfil_do_spot`]). Com `suavidade = 0` é um cone de borda
//! dura em `β`.
//!
//! # Alcance e vazamento
//!
//! Cada luz vale até o **alcance** em que a iluminância cai ao limiar do quadro
//! ([`limiar_para_ev`]: 0,5 lux no mínimo, e mais alto com a exposição de dia, onde uma iluminância
//! menor nem aparece), com uma suavização nos últimos 20 % (a luz some sem borda).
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
//! (`R16Uint`). Uma região guarda até [`MAX_LUZES_POR_REGIAO`] luzes, **as que mais iluminam
//! aquela região**: para cada região e luz estima-se a iluminância `I / d²_min` (com `d_min` a
//! distância da luz ao volume que a região enxerga, da câmera até o fundo da cena), descarta-se a
//! luz que não chega ao limiar (e o spot cujo cone não toca a região) e ordena-se pelo que
//! sobrou. Assim, num apartamento com centenas de luzes, as luzes perto da câmera entram e as de
//! outros cômodos saem. Cada espelho planar tem a sua grade, feita com a vista refletida. A cena
//! guarda até [`MAX_LUZES`] luzes (as mais intensas, se passar).

use crate::matematica::{
    Mat4, V3, comprimento, dot, inversa, normalizar, olhar_para, perspectiva, recortar,
    transformar_ponto,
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
    /// Cone: `direcao` (para onde a luz vai), `abertura_graus` (**ângulo total de meia
    /// intensidade**, como no catálogo: 60° = a intensidade cai a 50 % a 30° do eixo) e
    /// `suavidade` (0 = borda dura nesse ângulo, 1 = a transição mais larga possível em volta
    /// dele). O fluxo nominal vale para qualquer suavidade; ver "O cone do spot" no
    /// [módulo](self).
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

    /// Meio-ângulo do cone do spot (`β`, o de **meia intensidade**), em radianos (π para as
    /// outras: toda a esfera).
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

    /// Cossenos `(interno, corte)` do perfil do spot: intensidade 1 até `interno` e 0 a partir de
    /// `corte` (ver "O cone do spot" no [módulo](self)). Valem `cos β ± h`, com
    /// `h = suavidade · min(1 − cos β, cos β)`; sem suavidade os dois são `cos β`.
    pub fn cossenos_do_cone(&self) -> (f64, f64) {
        let TipoLuz::Spot { suavidade, .. } = self.tipo else {
            return (-1.0, -1.0);
        };
        let c = self.meio_angulo().cos();
        let s = if suavidade.is_finite() {
            suavidade.clamp(0.0, 1.0)
        } else {
            0.0
        };
        // A borda dura (suavidade 0) tem uma transição mínima de 1e-4 no cosseno, centrada em `β`:
        // a meia intensidade e o fluxo continuam valendo, e o shader não divide por zero.
        let h = (s * (1.0 - c).min(c.max(0.0))).max(5.0e-5);
        ((c + h).min(1.0), (c - h).max(-1.0))
    }

    /// Meio-ângulo em que o spot corta (intensidade 0), em radianos: o do cone **mais a
    /// transição**. É o que limita a esfera de influência e o campo de visão do mapa de sombra.
    pub fn angulo_de_corte(&self) -> f64 {
        match self.tipo {
            TipoLuz::Spot { .. } => self.cossenos_do_cone().1.clamp(-1.0, 1.0).acos(),
            _ => std::f64::consts::PI,
        }
    }

    /// Perfil do spot (0 a 1) para o cosseno do ângulo com o eixo: exatamente o que o shader faz
    /// (smoothstep entre o cosseno de corte e o interno). 1 no miolo, 0 fora, 0,5 em `β`.
    pub fn perfil_do_spot(&self, cos_angulo: f64) -> f64 {
        let (interno, corte) = self.cossenos_do_cone();
        let t = ((cos_angulo - corte) / (interno - corte).max(1.0e-4)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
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
        self.alcance_para_mm(LIMIAR_LUX)
    }

    /// Alcance em mm: onde a iluminância do eixo cai a `limiar_lux` (ver [`limiar_para_ev`]).
    pub fn alcance_para_mm(&self, limiar_lux: f64) -> f64 {
        let metros = (self.intensidade_cd() / limiar_lux.max(1e-6)).sqrt();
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
    /// Iluminância (lux) em que cada luz deixa de contar: define o alcance de todas.
    pub limiar_lux: f64,
}

/// Iluminância (lux) abaixo da qual uma luz não aparece no quadro com a exposição `ev`: a
/// luminância de um branco difuso, `E / π`, vezes o fator de exposição, menor que `2e-4` (metade
/// de um degrau de 8 bits em luz linear). Nunca abaixo de [`LIMIAR_LUX`] nem acima de 20 lux:
/// de noite (EV baixo) as luzes alcançam longe, de dia (EV 12 a 15) deixam de contar mais perto.
pub fn limiar_para_ev(ev: f64) -> f64 {
    if !ev.is_finite() {
        return LIMIAR_LUX;
    }
    let lux = 2.0e-4 * std::f64::consts::PI * 1.2 * ev.clamp(-10.0, 25.0).exp2();
    lux.clamp(LIMIAR_LUX, 20.0)
}

/// Valida e ordena as luzes (com o limiar padrão, [`LIMIAR_LUX`]).
pub fn preparar(luzes: &[Luz]) -> LuzesPreparadas {
    preparar_com_limiar(luzes, LIMIAR_LUX)
}

/// Como [`preparar`], com o limiar de iluminância do quadro (ver [`limiar_para_ev`]).
pub fn preparar_com_limiar(luzes: &[Luz], limiar_lux: f64) -> LuzesPreparadas {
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
    LuzesPreparadas {
        luzes: v,
        limiar_lux: if limiar_lux.is_finite() {
            limiar_lux.max(1e-6)
        } else {
            LIMIAR_LUX
        },
    }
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
            // Um pouco além do corte do cone (fim da transição), para o filtro PCF não cortar a
            // sombra na borda.
            let fov = (2.0 * l.angulo_de_corte() * 1.06).min(170f64.to_radians());
            let visao = olhar_para(pos, alvo, cima);
            let proj = perspectiva(fov, 1.0, 5.0, l.alcance_para_mm(self.limiar_lux).max(10.0));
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
    /// | 2 | spot: direção e cosseno de **corte** do cone; fita: eixo de emissão e comprimento (mm) |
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
            let alcance = l.alcance_para_mm(self.limiar_lux) as f32;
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
                TipoLuz::Spot { direcao, .. } => {
                    let d = normalizar(direcao);
                    // Cossenos de corte (intensidade 0) e interno (intensidade 1): a meia
                    // intensidade fica no meio, em `cos β`.
                    let (interno, corte) = l.cossenos_do_cone();
                    let camada = sombras
                        .iter()
                        .position(|s| s.indice == k)
                        .map_or(-1.0, |i| i as f32);
                    let escala = sombras
                        .iter()
                        .find(|s| s.indice == k)
                        .map_or(0.0, |s| s.escala_texel as f32);
                    (
                        [d[0] as f32, d[1] as f32, d[2] as f32, corte as f32],
                        [interno as f32, camada, escala, 0.0],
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

    /// Esfera que envolve a região de influência de uma luz: centro (mundo) e raio (mm). O spot
    /// usa a menor esfera que envolve o **setor** do cone (da luz até o alcance), não a esfera
    /// inteira em volta dele.
    fn esfera(&self, k: usize) -> (V3, f64) {
        Self::esfera_de(&self.luzes[k].1, self.limiar_lux)
    }

    /// [`Self::esfera`] para uma luz solta e um limiar.
    fn esfera_de(l: &Luz, limiar_lux: f64) -> (V3, f64) {
        let alcance = l.alcance_para_mm(limiar_lux);
        match l.tipo {
            TipoLuz::Fita { fim, .. } => {
                let c = [
                    (l.posicao[0] + fim[0]) * 0.5,
                    (l.posicao[1] + fim[1]) * 0.5,
                    (l.posicao[2] + fim[2]) * 0.5,
                ];
                (c, l.comprimento_mm() * 0.5 + alcance)
            }
            TipoLuz::Spot { direcao, .. } => {
                // Setor de raio R e meio-ângulo α < 60°: centro no eixo a R / (2 cos α), raio igual
                // à distância ao vértice. Acima disso, a esfera de raio R na luz.
                let alfa = l.angulo_de_corte();
                if alfa < 60f64.to_radians() {
                    let c = alcance / (2.0 * alfa.cos());
                    let d = normalizar(direcao);
                    (
                        [
                            l.posicao[0] + d[0] * c,
                            l.posicao[1] + d[1] * c,
                            l.posicao[2] + d[2] * c,
                        ],
                        c,
                    )
                } else {
                    (l.posicao, alcance)
                }
            }
            TipoLuz::Pontual => (l.posicao, alcance),
        }
    }
}

/// Uma luz já preparada para o agrupamento: com a posição relativa à origem da vista e tudo o
/// que não depende da região calculado uma vez (o spot tem trigonometria e raiz que, refeitas
/// por região, dominavam o custo com muitas luzes).
struct LuzParaGrade {
    /// Posição (e fim da fita) relativas à origem.
    luz: Luz,
    intensidade_cd: f64,
    /// Esfera que envolve a região de influência da luz (relativa à origem).
    esfera: (V3, f64),
    /// Só no spot.
    cone: Option<ConeDoSpot>,
}

/// O cone de um spot: eixo unitário, seno e cosseno do ângulo de corte e alcance (mm).
struct ConeDoSpot {
    eixo: V3,
    seno: f64,
    cosseno: f64,
    alcance: f64,
}

impl LuzParaGrade {
    /// `luz` já com as posições relativas à origem; `esfera` é a de [`LuzesPreparadas::esfera_de`]
    /// (também relativa à origem).
    fn nova(luz: Luz, esfera: (V3, f64), limiar_lux: f64) -> Self {
        let cone = match luz.tipo {
            TipoLuz::Spot { direcao, .. } => {
                let (seno, cosseno) = luz.angulo_de_corte().sin_cos();
                Some(ConeDoSpot {
                    eixo: normalizar(direcao),
                    seno,
                    cosseno,
                    alcance: luz.alcance_para_mm(limiar_lux),
                })
            }
            _ => None,
        };
        LuzParaGrade {
            intensidade_cd: luz.intensidade_cd(),
            luz,
            esfera,
            cone,
        }
    }

    /// Estimativa da iluminância (lux) que a luz joga na região `r` e, no spot, se o cone toca a
    /// região. `None` se o cone não toca (a luz não conta nesta região).
    fn iluminancia_na_regiao(&self, r: &RaioDaRegiao) -> Option<f64> {
        let l = &self.luz;
        let lux_de = |intensidade: f64, d_mm: f64| intensidade / (d_mm * d_mm * 1.0e-6);
        match (l.tipo, &self.cone) {
            (TipoLuz::Spot { .. }, Some(cone)) => {
                // O cone pode cruzar o volume da região longe do ponto do raio mais perto da luz
                // (o piso, atrás da luz): amostra o raio em `AMOSTRAS_CONE + 1` pontos, com o raio
                // do volume ali somado a meio passo (conservador), e testa cada esfera contra o
                // cone (Wronski, "Volumetric fog"/culling de luzes). A estimativa é a da
                // amostra que o cone alcança e que está mais perto da luz.
                // Só a parte do raio que passa perto da esfera que envolve o setor do cone pode
                // tocá-lo: as amostras ficam nesse trecho (e nada se amostra se o raio não chega
                // lá), o que corta o custo e deixa o passo bem menor que o do raio inteiro.
                let (ta, tb) = r.trecho_perto_da_esfera(self.esfera)?;
                let passo = (tb - ta) / AMOSTRAS_CONE as f64;
                let mut melhor: Option<f64> = None;
                for i in 0..=AMOSTRAS_CONE {
                    let t = ta + passo * f64::from(i);
                    let q = [
                        r.o[0] + r.d[0] * t,
                        r.o[1] + r.d[1] * t,
                        r.o[2] + r.d[2] * t,
                    ];
                    let raio = r.raio_em(t) + 0.5 * passo;
                    let v = subtrair_v(q, l.posicao);
                    let ao_longo = dot(v, cone.eixo);
                    let ao_quadrado = dot(v, v);
                    let lateral = (ao_quadrado - ao_longo * ao_longo).max(0.0).sqrt();
                    let fora_do_cone = cone.cosseno * lateral - ao_longo * cone.seno > raio
                        || ao_longo < -raio
                        || ao_longo > raio + cone.alcance;
                    if fora_do_cone {
                        continue;
                    }
                    let d = (ao_quadrado.sqrt() - raio).max(DISTANCIA_PISO_MM);
                    let lux = lux_de(self.intensidade_cd, d);
                    melhor = Some(melhor.map_or(lux, |m: f64| m.max(lux)));
                }
                melhor
            }
            (TipoLuz::Fita { fim, .. }, _) => {
                // Cinco amostras ao longo da fita, cada uma com um quinto do fluxo.
                let mut total = 0.0;
                for i in 0..5 {
                    let t = f64::from(i) / 4.0;
                    let p = [
                        l.posicao[0] + (fim[0] - l.posicao[0]) * t,
                        l.posicao[1] + (fim[1] - l.posicao[1]) * t,
                        l.posicao[2] + (fim[2] - l.posicao[2]) * t,
                    ];
                    let (d, _, _) = r.distancia_minima(p);
                    total += lux_de(self.intensidade_cd / 5.0, d);
                }
                Some(total)
            }
            _ => {
                let (d, _, _) = r.distancia_minima(l.posicao);
                Some(lux_de(self.intensidade_cd, d))
            }
        }
    }
}

fn subtrair_v(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// O volume que uma região de pixels enxerga, como um tronco em volta do raio do centro dela:
/// o raio vai do plano de perto até `comp` mm (o fundo da cena) e o raio do tronco cresce
/// linearmente de `r0` a `r1` (exato para a perspectiva e para a projeção paralela).
struct RaioDaRegiao {
    o: V3,
    d: V3,
    comp: f64,
    /// Comprimento total entre o plano de perto e o de longe (para interpolar o raio).
    total: f64,
    r0: f64,
    r1: f64,
}

/// Menor distância que a estimativa admite (mm): uma luz dentro do volume da região vale como se
/// estivesse a 20 mm (o shader limita em 8 mm).
const DISTANCIA_PISO_MM: f64 = 20.0;

/// Intervalos em que o trecho do raio de cada região, perto do cone do spot, é amostrado (as
/// amostras são `AMOSTRAS_CONE + 1`, nas pontas inclusive).
const AMOSTRAS_CONE: u32 = 8;

impl RaioDaRegiao {
    /// Raio do volume (mm) a `t` mm do plano de perto.
    fn raio_em(&self, t: f64) -> f64 {
        self.r0 + (self.r1 - self.r0) * (t / self.total.max(1e-9))
    }

    /// O trecho `[ta, tb]` do raio (mm do plano de perto, dentro de `[0, comp]`) cujo volume da
    /// região pode tocar a esfera `(centro, raio)`: dentro dele a distância do raio ao centro é
    /// no máximo `raio` mais o maior raio do volume. `None` se o raio passa longe.
    fn trecho_perto_da_esfera(&self, (centro, raio): (V3, f64)) -> Option<(f64, f64)> {
        let folga = raio + self.r0.max(self.r1);
        let v = subtrair_v(centro, self.o);
        let ao_longo = dot(v, self.d);
        let lateral2 = (dot(v, v) - ao_longo * ao_longo).max(0.0);
        let meia2 = folga * folga - lateral2;
        if meia2 < 0.0 {
            return None;
        }
        let meia = meia2.sqrt();
        let (ta, tb) = ((ao_longo - meia).max(0.0), (ao_longo + meia).min(self.comp));
        (tb >= ta).then_some((ta, tb))
    }

    /// Distância mínima da luz em `p` ao volume da região, o ponto do raio mais perto dela e o
    /// raio do volume ali.
    fn distancia_minima(&self, p: V3) -> (f64, V3, f64) {
        let t = dot(subtrair_v(p, self.o), self.d).clamp(0.0, self.comp);
        let q = [
            self.o[0] + self.d[0] * t,
            self.o[1] + self.d[1] * t,
            self.o[2] + self.d[2] * t,
        ];
        let raio = self.raio_em(t);
        let d = (comprimento(subtrair_v(p, q)) - raio).max(DISTANCIA_PISO_MM);
        (d, q, raio)
    }
}

/// O volume da região `(rx, ry)`: `None` se a matriz não tem inversa ou a vista é degenerada.
fn raio_da_regiao(
    inv: &Mat4,
    (rx, ry): (u32, u32),
    (largura, altura): (u32, u32),
    longe_mm: f64,
) -> Option<RaioDaRegiao> {
    let (w, h) = (f64::from(largura), f64::from(altura));
    let lado = f64::from(LADO_REGIAO_PX);
    let (x0, y0) = (f64::from(rx) * lado, f64::from(ry) * lado);
    let (x1, y1) = ((x0 + lado).min(w), (y0 + lado).min(h));
    let ndc =
        |x: f64, y: f64, z: f64| transformar_ponto(inv, [x / w * 2.0 - 1.0, 1.0 - y / h * 2.0, z]);
    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let (p0, p1) = (ndc(cx, cy, 0.0), ndc(cx, cy, 1.0));
    let eixo = subtrair_v(p1, p0);
    let total = comprimento(eixo);
    if !total.is_finite() || total < 1e-9 || !p0.iter().all(|v| v.is_finite()) {
        return None;
    }
    let mut r0: f64 = 0.0;
    let mut r1: f64 = 0.0;
    for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        r0 = r0.max(comprimento(subtrair_v(ndc(x, y, 0.0), p0)));
        r1 = r1.max(comprimento(subtrair_v(ndc(x, y, 1.0), p1)));
    }
    Some(RaioDaRegiao {
        o: p0,
        d: normalizar(eixo),
        comp: longe_mm.clamp(1.0, total),
        total,
        r0,
        r1,
    })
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
/// posições relativas a `origem`. `longe_mm` é o quanto a cena se estende à frente do plano de
/// perto (a distância ao fundo da cena): limita o volume que cada região enxerga.
///
/// Em cada região entram as luzes que a iluminam acima do limiar, **da que mais ilumina para a que
/// menos ilumina** (iluminância estimada `I / d²_min`; o spot só conta se o cone toca a região),
/// até [`MAX_LUZES_POR_REGIAO`]. Empates se desfazem pela ordem das luzes preparadas.
pub fn agrupar(
    luzes: &LuzesPreparadas,
    origem: V3,
    vp: &Mat4,
    largura: u32,
    altura: u32,
    longe_mm: f64,
) -> Agrupamento {
    let (largura, altura) = (largura.max(1), altura.max(1));
    let regioes_x = largura.div_ceil(LADO_REGIAO_PX);
    let regioes_y = altura.div_ceil(LADO_REGIAO_PX);
    let n_regioes = (regioes_x * regioes_y) as usize;
    let inversa_vp = inversa(vp);
    // O volume de cada região, calculado uma vez (`None`: sem estimativa; a luz entra sem ordem).
    let raios: Vec<Option<RaioDaRegiao>> = (0..n_regioes)
        .map(|i| {
            let (rx, ry) = (i as u32 % regioes_x, i as u32 / regioes_x);
            inversa_vp
                .as_ref()
                .and_then(|inv| raio_da_regiao(inv, (rx, ry), (largura, altura), longe_mm))
        })
        .collect();
    let mut por_regiao: Vec<Vec<(f64, u16)>> = vec![Vec::new(); n_regioes];
    for k in 0..luzes.luzes.len() {
        let (c, r) = luzes.esfera(k);
        let c = [c[0] - origem[0], c[1] - origem[1], c[2] - origem[2]];
        let Some((x0, y0, x1, y1)) =
            regioes_da_esfera(c, r, vp, largura, altura, regioes_x, regioes_y)
        else {
            continue;
        };
        // As posições da luz relativas à origem (os raios das regiões estão nesse espaço).
        let mut rel = luzes.luzes[k].1.clone();
        rel.posicao = subtrair_v(rel.posicao, origem);
        if let TipoLuz::Fita { fim, .. } = &mut rel.tipo {
            *fim = subtrair_v(*fim, origem);
        }
        let para_grade = LuzParaGrade::nova(rel, (c, r), luzes.limiar_lux);
        for ry in y0..=y1 {
            for rx in x0..=x1 {
                let i = (ry * regioes_x + rx) as usize;
                let lux = match &raios[i] {
                    Some(raio) => match para_grade.iluminancia_na_regiao(raio) {
                        Some(lux) if lux >= luzes.limiar_lux => lux,
                        _ => continue,
                    },
                    None => 0.0,
                };
                por_regiao[i].push((lux, k as u16));
            }
        }
    }
    let mut grade = Vec::with_capacity(n_regioes);
    let mut lista = Vec::new();
    let mut cheias = 0;
    for l in &mut por_regiao {
        // Ordem total (mais iluminância primeiro, empate pelo índice): seleciona as primeiras
        // sem ordenar as milhares que ficam de fora, e ordena só as que ficam.
        let mais_forte = |a: &(f64, u16), b: &(f64, u16)| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1));
        if l.len() > MAX_LUZES_POR_REGIAO {
            cheias += 1;
            l.select_nth_unstable_by(MAX_LUZES_POR_REGIAO - 1, mais_forte);
            l.truncate(MAX_LUZES_POR_REGIAO);
        }
        l.sort_by(mais_forte);
        grade.push(((lista.len() as u32) << 8) | l.len() as u32);
        lista.extend(l.iter().map(|(_, k)| *k));
    }
    Agrupamento {
        regioes_x,
        regioes_y,
        grade,
        lista,
        regioes_cheias: cheias,
    }
}

/// O que muda o resultado de [`agrupar`] além das luzes: a vista e o tamanho.
#[derive(Clone, Debug, PartialEq)]
struct ChaveDeVista {
    origem: V3,
    vp: Mat4,
    largura: u32,
    altura: u32,
    longe_mm: f64,
}

/// Guarda o último agrupamento de cada vista (a da câmera e a de cada espelho) enquanto as luzes,
/// o limiar, a matriz e o tamanho não mudam: quadro parado, troca de qualidade e quadros extras
/// do acúmulo não refazem o agrupamento (dezenas de ms de CPU com centenas de luzes).
#[derive(Debug, Default)]
pub struct CacheDeAgrupamentos {
    luzes: Vec<(usize, Luz)>,
    limiar_lux: f64,
    vistas: Vec<Option<(ChaveDeVista, Agrupamento)>>,
    calculos: u64,
}

impl CacheDeAgrupamentos {
    /// Quantas vezes [`agrupar`] foi de fato executado (os acertos do cache não contam).
    pub fn calculos(&self) -> u64 {
        self.calculos
    }

    /// O agrupamento da vista número `indice` (0 = câmera, 1.. = espelhos), do cache se nada
    /// mudou desde a última vez, senão calculado e guardado. Os argumentos são os de [`agrupar`].
    pub fn obter(
        &mut self,
        indice: usize,
        luzes: &LuzesPreparadas,
        origem: V3,
        vp: &Mat4,
        (largura, altura): (u32, u32),
        longe_mm: f64,
    ) -> Agrupamento {
        if self.luzes != luzes.luzes || self.limiar_lux.to_bits() != luzes.limiar_lux.to_bits() {
            self.luzes.clone_from(&luzes.luzes);
            self.limiar_lux = luzes.limiar_lux;
            self.vistas.clear();
        }
        if self.vistas.len() <= indice {
            self.vistas.resize_with(indice + 1, || None);
        }
        let chave = ChaveDeVista {
            origem,
            vp: *vp,
            largura,
            altura,
            longe_mm,
        };
        if let Some((k, g)) = &self.vistas[indice]
            && *k == chave
        {
            return g.clone();
        }
        self.calculos += 1;
        let g = agrupar(luzes, origem, vp, largura, altura, longe_mm);
        self.vistas[indice] = Some((chave, g.clone()));
        g
    }

    /// Esquece tudo (luzes e agrupamentos).
    pub fn limpar(&mut self) {
        *self = Self::default();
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

    /// Quanto a cena se estende, nos testes de agrupamento (mm).
    const LONGE: f64 = 20_000.0;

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
        // Spot de 60° e suavidade 0,5: β = 30°, h = 0,5 · min(1 − cos β, cos β) = 0,067; cosseno de
        // corte cos β − h, interno cos β + h; tipo 1, posição relativa (−100, 0, 2500), direção
        // normalizada, camada 0.
        assert_eq!(&t[0..4], &[-100.0, 0.0, 2500.0, 1.0]);
        assert!((t[8] - 0.0).abs() < 1e-6 && (t[10] + 1.0).abs() < 1e-6);
        let c30 = 30f64.to_radians().cos();
        let h = 0.5 * (1.0 - c30);
        assert!((f64::from(t[11]) - (c30 - h)).abs() < 1e-6, "{}", t[11]);
        assert!((f64::from(t[12]) - (c30 + h)).abs() < 1e-6, "{}", t[12]);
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
        let g = agrupar(&p, [0.0; 3], &m, l, a, LONGE);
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
        assert!(agrupar(&p, [0.0; 3], &m, l, a, LONGE).lista.is_empty());
        // Uma luz forte junto do olho (a esfera cruza o plano do olho): tela inteira.
        let perto = Luz::pontual([0.0, -4100.0, 1500.0], 5000.0, 3000.0);
        let g = agrupar(&preparar(&[perto]), [0.0; 3], &m, l, a, LONGE);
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
        let g = agrupar(&p, [0.0; 3], &m, l, a, LONGE);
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
    fn o_spot_conserva_o_fluxo_nominal_com_qualquer_suavidade_e_tem_meia_intensidade_na_abertura() {
        for abertura in [20.0, 60.0, 70.0, 120.0, 170.0] {
            for suavidade in [0.0, 0.3, 0.6, 1.0] {
                let l = Luz::spot(
                    [0.0; 3],
                    [0.0, 0.0, -1.0],
                    abertura,
                    suavidade,
                    1000.0,
                    3000.0,
                );
                let beta = l.meio_angulo();
                // Meia intensidade no ângulo da abertura (a borda dura passa por 0,5 no degrau).
                let p = l.perfil_do_spot(beta.cos());
                assert!((p - 0.5).abs() < 1e-9, "{abertura}° s={suavidade}: {p}");
                if suavidade == 0.0 {
                    // Borda dura: 1 logo dentro do cone e 0 logo fora.
                    assert_eq!(l.perfil_do_spot(beta.cos() + 1e-3), 1.0);
                    assert_eq!(l.perfil_do_spot(beta.cos() - 1e-3), 0.0);
                }
                assert!((l.perfil_do_spot(1.0) - 1.0).abs() < 1e-12);
                assert!(l.perfil_do_spot(l.angulo_de_corte().cos() - 1e-3) == 0.0);
                // Integral do perfil sobre a esfera: Φ = I · ∫ perfil dΩ (regra do ponto médio
                // em ângulo, com muitos passos).
                let n = 200_000;
                let passo = std::f64::consts::PI / f64::from(n);
                let mut integral = 0.0;
                for i in 0..n {
                    let teta = (f64::from(i) + 0.5) * passo;
                    integral += l.perfil_do_spot(teta.cos()) * teta.sin() * passo;
                }
                integral *= 2.0 * std::f64::consts::PI;
                let fluxo = l.intensidade_cd() * integral;
                assert!(
                    (fluxo - 1000.0).abs() < 1000.0 * 2e-3,
                    "{abertura}° s={suavidade}: fluxo {fluxo} lm (esperado 1000)"
                );
            }
        }
    }

    #[test]
    fn a_abertura_de_70_graus_do_catalogo_chega_a_meia_intensidade_a_35_graus() {
        let l = Luz::spot([0.0; 3], [0.0, 0.0, -1.0], 70.0, 0.6, 900.0, 3000.0);
        assert!((l.meio_angulo().to_degrees() - 35.0).abs() < 1e-9);
        // O corte vai além de 35° e o miolo fica aquém: 21,9° a 44,8° com suavidade 0,6.
        let (interno, corte) = l.cossenos_do_cone();
        assert!(
            (interno.acos().to_degrees() - 21.9).abs() < 0.1,
            "{interno}"
        );
        assert!((corte.acos().to_degrees() - 44.8).abs() < 0.1, "{corte}");
        assert!((l.perfil_do_spot(35f64.to_radians().cos()) - 0.5).abs() < 1e-9);
        // A borda dura (suavidade 0) tem o corte e o miolo em 35°.
        let dura = Luz::spot([0.0; 3], [0.0, 0.0, -1.0], 70.0, 0.0, 900.0, 3000.0);
        assert!((dura.angulo_de_corte().to_degrees() - 35.0).abs() < 0.01);
    }

    #[test]
    fn o_limiar_sobe_com_a_exposicao_e_fica_entre_meio_lux_e_vinte() {
        assert_eq!(limiar_para_ev(6.5), LIMIAR_LUX);
        assert!(limiar_para_ev(12.5) > 2.0 && limiar_para_ev(12.5) < 8.0);
        assert!(limiar_para_ev(13.0) > limiar_para_ev(12.5));
        assert_eq!(limiar_para_ev(25.0), 20.0);
        assert_eq!(limiar_para_ev(f64::NAN), LIMIAR_LUX);
        // A mesma luz alcança menos de dia que de noite.
        let l = Luz::spot([0.0; 3], [0.0, 0.0, -1.0], 60.0, 0.3, 500.0, 3000.0);
        assert!(l.alcance_para_mm(limiar_para_ev(12.5)) < 0.5 * l.alcance_para_mm(LIMIAR_LUX));
    }

    /// Apartamento de 18 x 15 m com 120 spots de 500 lm (60°, para baixo) numa grade de 1,5 m, e
    /// a câmera num cômodo do canto oposto às primeiras luzes da lista.
    fn apartamento() -> (Vec<Luz>, CameraVista) {
        let mut lista = Vec::new();
        for i in 0..12 {
            for j in 0..10 {
                lista.push(Luz::spot(
                    [
                        750.0 + 1500.0 * f64::from(i),
                        750.0 + 1500.0 * f64::from(j),
                        2600.0,
                    ],
                    [0.0, 0.0, -1.0],
                    60.0,
                    0.5,
                    500.0,
                    3000.0,
                ));
            }
        }
        let camera = CameraVista {
            olho: [16_000.0, 11_500.0, 1600.0],
            alvo: [16_500.0, 14_500.0, 1000.0],
            cima: [0.0, 0.0, 1.0],
            projecao: crate::Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            perto: 100.0,
            longe: 50_000.0,
        };
        (lista, camera)
    }

    #[test]
    fn num_apartamento_com_120_spots_as_luzes_perto_da_camera_entram_em_cada_regiao() {
        let (lista, cam) = apartamento();
        let (l, a) = (1920, 1080);
        let origem = cam.alvo;
        let m = vp(&cam, origem, l, a);
        for limiar in [LIMIAR_LUX, limiar_para_ev(12.5)] {
            let prep = preparar_com_limiar(&lista, limiar);
            let g = agrupar(&prep, origem, &m, l, a, 20_000.0);
            let n = (g.regioes_x * g.regioes_y) as usize;
            // A região cheia continua limitada, e a lista de cada região não passa de 64.
            for ry in 0..g.regioes_y {
                for rx in 0..g.regioes_x {
                    assert!(g.luzes_da_regiao(rx, ry).len() <= MAX_LUZES_POR_REGIAO);
                }
            }
            assert_eq!(g.grade.len(), n);
            // O que a região vê: o ponto onde o raio do centro dela encontra o piso (z = 0) ou, se
            // não houver, o alvo. Toda luz cujo cone ilumina esse ponto precisa estar na lista.
            let inv = inversa(&m).unwrap();
            let centro = |rx: u32, ry: u32| {
                let (px, py) = (
                    f64::from(rx * LADO_REGIAO_PX + LADO_REGIAO_PX / 2),
                    f64::from(ry * LADO_REGIAO_PX + LADO_REGIAO_PX / 2),
                );
                let ndc = |z: f64| {
                    transformar_ponto(
                        &inv,
                        [
                            px / f64::from(l) * 2.0 - 1.0,
                            1.0 - py / f64::from(a) * 2.0,
                            z,
                        ],
                    )
                };
                let (p0, p1) = (ndc(0.0), ndc(1.0));
                // Em coordenadas relativas à origem: o piso fica em z = -origem[2].
                let t = (-origem[2] - p0[2]) / (p1[2] - p0[2]);
                [
                    p0[0] + (p1[0] - p0[0]) * t + origem[0],
                    p0[1] + (p1[1] - p0[1]) * t + origem[1],
                    0.0,
                ]
            };
            let mut verificadas = 0;
            let mut regioes = Vec::new();
            for ry in (g.regioes_y - 8)..g.regioes_y {
                for rx in [g.regioes_x / 4, g.regioes_x / 2, g.regioes_x * 3 / 4] {
                    regioes.push((rx, ry));
                }
            }
            for (rx, ry) in regioes {
                let ponto = centro(rx, ry);
                let na_regiao: Vec<usize> = g
                    .luzes_da_regiao(rx, ry)
                    .iter()
                    .map(|k| prep.luzes[usize::from(*k)].0)
                    .collect();
                let iluminam: Vec<usize> = lista
                    .iter()
                    .enumerate()
                    .filter(|(_, luz)| {
                        let v = [
                            ponto[0] - luz.posicao[0],
                            ponto[1] - luz.posicao[1],
                            ponto[2] - luz.posicao[2],
                        ];
                        let d = comprimento(v);
                        let c = dot(normalizar(v), [0.0, 0.0, -1.0]);
                        // Dentro do miolo do cone e com iluminância acima do limiar.
                        c >= luz.cossenos_do_cone().0
                            && luz.intensidade_cd() / (d * d * 1e-6) > limiar * 2.0
                    })
                    .map(|(i, _)| i)
                    .collect();
                for i in &iluminam {
                    assert!(
                        na_regiao.contains(i),
                        "limiar {limiar}: a luz {i} ilumina {ponto:?} (região {rx},{ry}) e ficou \
                         fora: {na_regiao:?}"
                    );
                }
                verificadas += iluminam.len();
            }
            assert!(verificadas >= 12, "só {verificadas} conferências");
        }
    }

    #[test]
    fn o_agrupamento_nao_poe_todas_as_luzes_em_todas_as_regioes_nem_o_spot_que_olha_para_longe() {
        let (lista, cam) = apartamento();
        let (l, a) = (1920, 1080);
        let m = vp(&cam, cam.alvo, l, a);
        let prep = preparar_com_limiar(&lista, limiar_para_ev(12.5));
        let g = agrupar(&prep, cam.alvo, &m, l, a, 20_000.0);
        let cheias = (0..g.regioes_y)
            .flat_map(|y| (0..g.regioes_x).map(move |x| (x, y)))
            .filter(|(x, y)| g.luzes_da_regiao(*x, *y).len() == prep.luzes.len())
            .count();
        assert_eq!(cheias, 0, "nenhuma região deveria receber as 120 luzes");
        // Um spot logo acima da câmera, apontado para cima: o cone não toca nada do que ela vê.
        let mut para_cima = lista.clone();
        para_cima.push(Luz::spot(
            [16_000.0, 12_500.0, 2600.0],
            [0.0, 0.0, 1.0],
            40.0,
            0.2,
            3000.0,
            3000.0,
        ));
        let mut para_baixo = para_cima.clone();
        if let Some(Luz {
            tipo: TipoLuz::Spot { direcao, .. },
            ..
        }) = para_baixo.last_mut()
        {
            *direcao = [0.0, 0.0, -1.0];
        }
        let conta = |luzes: &[Luz]| -> usize {
            let p = preparar_com_limiar(luzes, limiar_para_ev(12.5));
            let g = agrupar(&p, cam.alvo, &m, l, a, 20_000.0);
            let ultima = luzes.len() - 1;
            (0..g.regioes_y)
                .flat_map(|y| (0..g.regioes_x).map(move |x| (x, y)))
                .filter(|(x, y)| {
                    g.luzes_da_regiao(*x, *y)
                        .iter()
                        .any(|k| p.luzes[usize::from(*k)].0 == ultima)
                })
                .count()
        };
        // O volume de cada região vai até o fundo da cena (20 m aqui) e o teste do cone é
        // conservador, então o spot para cima ainda toca as regiões que veem longe e acima do
        // teto; ele toca muito menos que o mesmo spot para baixo.
        let (cima, baixo) = (conta(&para_cima), conta(&para_baixo));
        assert!(baixo > 100, "{baixo}");
        assert!(cima * 2 < baixo, "para cima {cima}, para baixo {baixo}");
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
            agrupar(&p, [10.0, 0.0, 0.0], &m, l, a, LONGE),
            agrupar(&p, [10.0, 0.0, 0.0], &m, l, a, LONGE)
        );
    }

    /// Grade de `nx x ny` spots de 500 lm (60°, para baixo, a 2600 mm) com `passo` mm entre eles.
    fn grade_de_spots(passo: f64, nx: u32, ny: u32) -> Vec<Luz> {
        let mut lista = Vec::new();
        for i in 0..nx {
            for j in 0..ny {
                lista.push(Luz::spot(
                    [
                        passo * (f64::from(i) + 0.5),
                        passo * (f64::from(j) + 0.5),
                        2600.0,
                    ],
                    [0.0, 0.0, -1.0],
                    60.0,
                    0.5,
                    500.0,
                    3000.0,
                ));
            }
        }
        lista
    }

    /// Câmera na borda da grade de [`grade_de_spots`] de 16 x 16 m, olhando para fora dela (a do
    /// apartamento de 120 spots).
    fn camera_do_canto() -> CameraVista {
        CameraVista {
            olho: [16_000.0, 11_500.0, 1600.0],
            alvo: [16_500.0, 14_500.0, 1000.0],
            cima: [0.0, 0.0, 1.0],
            projecao: crate::Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            perto: 100.0,
            longe: 50_000.0,
        }
    }

    /// Para cada região da metade de baixo da tela (que vê o chão perto), confere que as luzes
    /// que acendem o ponto do chão visto pelo centro dela estão na lista da região; devolve
    /// `(faltas, conferidas)`. Só entram as 4 luzes mais perto do ponto cujo cone o alcança acima
    /// do limiar.
    fn faltas_no_chao_visto(
        lista: &[Luz],
        prep: &LuzesPreparadas,
        g: &Agrupamento,
        m: &Mat4,
        origem: V3,
        (l, a): (u32, u32),
    ) -> (usize, usize) {
        let inv = inversa(m).expect("matriz inversa");
        let (mut faltas, mut conferidas) = (0, 0);
        for ry in g.regioes_y / 2..g.regioes_y {
            for rx in 0..g.regioes_x {
                let lado = f64::from(LADO_REGIAO_PX);
                let (px, py) = (
                    f64::from(rx) * lado + lado / 2.0,
                    f64::from(ry) * lado + lado / 2.0,
                );
                let ndc = |z: f64| {
                    transformar_ponto(
                        &inv,
                        [
                            px / f64::from(l) * 2.0 - 1.0,
                            1.0 - py / f64::from(a) * 2.0,
                            z,
                        ],
                    )
                };
                let (p0, p1) = (ndc(0.0), ndc(1.0));
                let t = (-origem[2] - p0[2]) / (p1[2] - p0[2]);
                if !(0.0..=1.0).contains(&t) {
                    continue;
                }
                let chao = [
                    p0[0] + (p1[0] - p0[0]) * t + origem[0],
                    p0[1] + (p1[1] - p0[1]) * t + origem[1],
                    0.0,
                ];
                let mut por_distancia: Vec<(f64, usize)> = lista
                    .iter()
                    .enumerate()
                    .map(|(i, luz)| (distancia_ate(luz.posicao, chao), i))
                    .collect();
                por_distancia.sort_by(|x, y| x.0.total_cmp(&y.0));
                let na_regiao: Vec<usize> = g
                    .luzes_da_regiao(rx, ry)
                    .iter()
                    .map(|k| prep.luzes[usize::from(*k)].0)
                    .collect();
                for (d, i) in por_distancia.iter().take(4) {
                    let luz = &lista[*i];
                    let cosseno = (luz.posicao[2] - chao[2]) / d;
                    let perfil = luz.perfil_do_spot(cosseno);
                    let lux = luz.intensidade_cd() * perfil / (d * d * 1.0e-6);
                    if perfil > 0.01 && lux > prep.limiar_lux {
                        conferidas += 1;
                        if !na_regiao.contains(i) {
                            faltas += 1;
                        }
                    }
                }
            }
        }
        (faltas, conferidas)
    }

    /// 1024 spots a cada 0,5 m: muitas regiões enchem (mais de 64 luzes as alcançam) e o corte
    /// tem de ficar com as que iluminam o que a região VÊ (contribuição local), não com as de
    /// maior intensidade global (todas iguais aqui: a ordem global cairia na ordem da lista e
    /// deixaria de fora as luzes encostadas no chão visto). Perde-se até 2 % das 4 luzes mais
    /// perto do chão visto (a estimativa por região é conservadora, não exata; a global perde
    /// ~30 %).
    #[test]
    fn a_regiao_cheia_corta_pela_contribuicao_local_e_nao_pela_intensidade_global() {
        let lista = grade_de_spots(500.0, 32, 32);
        let cam = camera_do_canto();
        let (l, a) = (1920, 1080);
        let origem = cam.alvo;
        let m = vp(&cam, origem, l, a);
        let prep = preparar_com_limiar(&lista, limiar_para_ev(0.0));
        let g = agrupar(&prep, origem, &m, l, a, 20_000.0);
        assert!(
            g.regioes_cheias > 100,
            "o cenário devia encher muitas regiões: {}",
            g.regioes_cheias
        );
        let (faltas, conferidas) = faltas_no_chao_visto(&lista, &prep, &g, &m, origem, (l, a));
        assert!(conferidas > 500, "só {conferidas} conferências");
        assert!(
            faltas * 50 <= conferidas,
            "{faltas} luzes de {conferidas} que acendem o chão visto ficaram fora da região"
        );
    }

    /// Medida (não é teste): tempo de `agrupar` com muitas luzes a 1920x1080, num núcleo.
    /// `cargo test --release -p vista3d --lib medida_do_agrupamento -- --ignored --nocapture`
    #[test]
    #[ignore = "medida de desempenho: rode em release"]
    fn medida_do_agrupamento() {
        let cam = camera_do_canto();
        let (l, a) = (1920, 1080);
        let origem = cam.alvo;
        let m = vp(&cam, origem, l, a);
        for (nome, lista) in [
            ("120 spots", grade_de_spots(1500.0, 12, 10)),
            ("256 spots", grade_de_spots(1000.0, 16, 16)),
            ("1024 spots", grade_de_spots(500.0, 32, 32)),
        ] {
            let prep = preparar_com_limiar(&lista, limiar_para_ev(0.0));
            let melhor = (0..5)
                .map(|_| {
                    let t0 = std::time::Instant::now();
                    let g = agrupar(&prep, origem, &m, l, a, 20_000.0);
                    std::hint::black_box(&g);
                    t0.elapsed().as_secs_f64() * 1e3
                })
                .fold(f64::MAX, f64::min);
            println!("agrupar, {nome}: {melhor:.1} ms (melhor de 5)");
        }
    }

    #[test]
    fn o_cache_so_refaz_o_agrupamento_quando_algo_muda() {
        let (l, a) = (640, 360);
        let c = camera();
        let origem = [10.0, 0.0, 0.0];
        let m = vp(&c, origem, l, a);
        let luzes: Vec<Luz> = (0..30)
            .map(|i| {
                Luz::pontual(
                    [f64::from(i) * 250.0 - 3000.0, 300.0, 2400.0],
                    400.0,
                    3000.0,
                )
            })
            .collect();
        let p = preparar(&luzes);
        let mut cache = CacheDeAgrupamentos::default();
        let g1 = cache.obter(0, &p, origem, &m, (l, a), LONGE);
        assert_eq!(g1, agrupar(&p, origem, &m, l, a, LONGE));
        assert_eq!(cache.calculos(), 1);
        // Quadro parado: o mesmo resultado, sem calcular.
        assert_eq!(cache.obter(0, &p, origem, &m, (l, a), LONGE), g1);
        assert_eq!(cache.calculos(), 1);
        // Outra vista (espelho) tem a própria entrada e não derruba a da câmera.
        let outra = vp(&c, origem, l / 2, a / 2);
        cache.obter(1, &p, origem, &outra, (l / 2, a / 2), LONGE);
        assert_eq!(cache.calculos(), 2);
        cache.obter(0, &p, origem, &m, (l, a), LONGE);
        assert_eq!(cache.calculos(), 2);
        // A câmera mexeu (matriz), o tamanho mudou, o fundo da cena mudou: refaz.
        let mexida = vp(
            &CameraVista {
                olho: [10.0, -3900.0, 1500.0],
                ..c
            },
            origem,
            l,
            a,
        );
        let g2 = cache.obter(0, &p, origem, &mexida, (l, a), LONGE);
        assert_eq!(cache.calculos(), 3);
        assert_eq!(g2, agrupar(&p, origem, &mexida, l, a, LONGE));
        cache.obter(0, &p, origem, &mexida, (l / 2, a / 2), LONGE);
        assert_eq!(cache.calculos(), 4);
        cache.obter(0, &p, origem, &mexida, (l / 2, a / 2), LONGE / 2.0);
        assert_eq!(cache.calculos(), 5);
        // A origem da vista também entra na conta.
        cache.obter(
            0,
            &p,
            [11.0, 0.0, 0.0],
            &mexida,
            (l / 2, a / 2),
            LONGE / 2.0,
        );
        assert_eq!(cache.calculos(), 6);
        // Luzes diferentes (uma a mais) ou outro limiar: refaz tudo.
        let mut mais = luzes.clone();
        mais.push(Luz::pontual([0.0, 300.0, 2400.0], 400.0, 3000.0));
        let p2 = preparar(&mais);
        let g3 = cache.obter(
            0,
            &p2,
            [11.0, 0.0, 0.0],
            &mexida,
            (l / 2, a / 2),
            LONGE / 2.0,
        );
        assert_eq!(cache.calculos(), 7);
        assert_eq!(
            g3,
            agrupar(&p2, [11.0, 0.0, 0.0], &mexida, l / 2, a / 2, LONGE / 2.0)
        );
        let p3 = preparar_com_limiar(&mais, limiar_para_ev(12.5));
        cache.obter(
            0,
            &p3,
            [11.0, 0.0, 0.0],
            &mexida,
            (l / 2, a / 2),
            LONGE / 2.0,
        );
        assert_eq!(cache.calculos(), 8);
    }
}
