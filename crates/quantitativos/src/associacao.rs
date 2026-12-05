//! Associação geométrica de abertura a cômodo.
//!
//! Parede e abertura não apontam para cômodo: a ligação é geométrica e recalculada a cada
//! exportação. Funções puras, sem acesso ao projeto, para serem testadas com números na mão.
//! Especificação: `docs/especificacoes/2026-12-04-quantitativos.md`, "Associação de abertura
//! a cômodo".

use modelo::{LadoReferencia, Parede, PontoPlanta, TOLERANCIA_POLIGONO};

/// Maior seno do ângulo entre a aresta do cômodo e o eixo da parede para as duas contarem
/// como paralelas.
pub const SENO_MAXIMO_PARALELISMO: f64 = 1e-3;

/// O que a associação precisa da parede: eixo, espessura e de que lado a espessura cresce.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EixoDeParede {
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub espessura: f64,
    pub lado_referencia: LadoReferencia,
}

impl EixoDeParede {
    /// O eixo de uma parede do modelo.
    pub fn de(parede: &Parede) -> Self {
        EixoDeParede {
            inicio: parede.inicio,
            fim: parede.fim,
            espessura: parede.espessura,
            lado_referencia: parede.lado_referencia,
        }
    }

    /// Comprimento do eixo, em mm.
    pub fn comprimento(&self) -> f64 {
        (self.fim.x - self.inicio.x).hypot(self.fim.y - self.inicio.y)
    }

    /// Distâncias assinadas das duas faces ao eixo, ao longo da normal à esquerda
    /// `n = (-u.y, u.x)`: `(menor, maior)`.
    ///
    /// - `centro`: `-e/2` e `+e/2`;
    /// - `esquerdo` (o eixo é a face esquerda, a parede cresce para a direita): `-e` e `0`;
    /// - `direito` (o eixo é a face direita, a parede cresce para a esquerda): `0` e `+e`.
    pub fn faixa(&self) -> (f64, f64) {
        let e = self.espessura;
        match self.lado_referencia {
            LadoReferencia::Centro => (-e / 2.0, e / 2.0),
            LadoReferencia::Esquerdo => (-e, 0.0),
            LadoReferencia::Direito => (0.0, e),
        }
    }
}

/// O trecho `[s0, s1]` do eixo que a abertura ocupa: `[posicao, min(posicao + largura, L)]`.
/// `None` se não sobra trecho (parede de comprimento zero, abertura começando depois do fim
/// ou de largura zero).
pub fn trecho_da_abertura(comprimento: f64, posicao: f64, largura: f64) -> Option<(f64, f64)> {
    let s0 = posicao;
    let s1 = (posicao + largura).min(comprimento);
    if s1 <= s0 || comprimento <= TOLERANCIA_POLIGONO {
        return None;
    }
    Some((s0, s1))
}

/// A parede no plano: eixo, direção `u`, normal à esquerda `n` e a faixa das faces com a
/// tolerância. Base comum da associação de abertura e do trecho de contorno coberto por parede.
struct ParedeNoPlano {
    inicio: PontoPlanta,
    comprimento: f64,
    u: (f64, f64),
    n: (f64, f64),
    espessura: f64,
    faixa_min: f64,
    faixa_max: f64,
}

/// Caixa envolvente alinhada aos eixos, em mm.
#[derive(Clone, Copy, Debug)]
struct Caixa {
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
}

impl Caixa {
    /// A caixa da aresta `p -> q` pode tocar esta, alargada de `folga` em todos os lados?
    fn pode_tocar(&self, p: &PontoPlanta, q: &PontoPlanta, folga: f64) -> bool {
        p.x.min(q.x) <= self.x_max + folga
            && p.x.max(q.x) >= self.x_min - folga
            && p.y.min(q.y) <= self.y_max + folga
            && p.y.max(q.y) >= self.y_min - folga
    }
}

/// Folga extra, em mm, que absorve o arredondamento do `f64` na caixa.
const FOLGA_DA_CAIXA_MM: f64 = 1.0;

/// Onde uma aresta do contorno fica sobre uma parede que a recebe.
struct ArestaNaParede {
    /// Comprimento da aresta, em mm.
    comprimento: f64,
    /// Coordenada, ao longo do eixo, do início e do fim da aresta (`tp`, `tq`).
    tp: f64,
    tq: f64,
}

impl ParedeNoPlano {
    /// `None` para parede de comprimento zero.
    fn nova(eixo: &EixoDeParede, tolerancia_mm: f64) -> Option<Self> {
        let comprimento = eixo.comprimento();
        if comprimento <= TOLERANCIA_POLIGONO {
            return None;
        }
        let u = (
            (eixo.fim.x - eixo.inicio.x) / comprimento,
            (eixo.fim.y - eixo.inicio.y) / comprimento,
        );
        let (face_min, face_max) = eixo.faixa();
        Some(ParedeNoPlano {
            inicio: eixo.inicio,
            comprimento,
            u,
            n: (-u.1, u.0),
            espessura: eixo.espessura,
            faixa_min: face_min - tolerancia_mm,
            faixa_max: face_max + tolerancia_mm,
        })
    }

    /// Caixa envolvente do retângulo `[s0, s1]` (ao longo do eixo) x `[faixa_min, faixa_max]`
    /// (ao longo da normal, já com a tolerância).
    fn caixa(&self, s0: f64, s1: f64) -> Caixa {
        let mut c = Caixa {
            x_min: f64::INFINITY,
            x_max: f64::NEG_INFINITY,
            y_min: f64::INFINITY,
            y_max: f64::NEG_INFINITY,
        };
        for s in [s0, s1] {
            for f in [self.faixa_min, self.faixa_max] {
                let x = self.inicio.x + self.u.0 * s + self.n.0 * f;
                let y = self.inicio.y + self.u.1 * s + self.n.1 * f;
                c.x_min = c.x_min.min(x);
                c.x_max = c.x_max.max(x);
                c.y_min = c.y_min.min(y);
                c.y_max = c.y_max.max(y);
            }
        }
        c
    }

    /// Pré-filtro por caixa: `false` só quando a aresta `p -> q` não pode ser recebida com
    /// sobreposição em `caixa` (a caixa do trecho `[s0, s1]` da parede). Conservador: a aresta
    /// aceita pela regra tem o ponto médio na faixa e inclina até `seno <= 1e-3`, então
    /// qualquer ponto dela se afasta do ponto médio, ao longo da normal, no máximo
    /// `5e-4 * comprimento`; `|dx| + |dy|` limita o comprimento sem `hypot`.
    fn aresta_perto(caixa: &Caixa, p: &PontoPlanta, q: &PontoPlanta) -> bool {
        let desvio = 0.5 * SENO_MAXIMO_PARALELISMO * ((q.x - p.x).abs() + (q.y - p.y).abs());
        caixa.pode_tocar(p, q, desvio + FOLGA_DA_CAIXA_MM)
    }

    /// A regra comum de "a parede recebe a aresta `p -> q`": a aresta (de comprimento maior
    /// que [`TOLERANCIA_POLIGONO`]) é paralela ao eixo (`|u × e_unit| <= 1e-3`) e a distância
    /// assinada da reta ao eixo, ao longo de `n`, está em `[min(faces) - tol, max(faces) +
    /// tol]`, medida no ponto médio da aresta para não depender do sentido do desenho.
    fn receber_aresta(&self, p: &PontoPlanta, q: &PontoPlanta) -> Option<ArestaNaParede> {
        let (dx, dy) = (q.x - p.x, q.y - p.y);
        let le = dx.hypot(dy);
        if le <= TOLERANCIA_POLIGONO {
            return None;
        }
        let e_unit = (dx / le, dy / le);
        let seno = self.u.0 * e_unit.1 - self.u.1 * e_unit.0;
        if seno.abs() > SENO_MAXIMO_PARALELISMO {
            return None;
        }
        let (mx, my) = (
            (p.x + q.x) / 2.0 - self.inicio.x,
            (p.y + q.y) / 2.0 - self.inicio.y,
        );
        let distancia = mx * self.n.0 + my * self.n.1;
        if !(distancia >= self.faixa_min && distancia <= self.faixa_max) {
            return None;
        }
        Some(ArestaNaParede {
            comprimento: le,
            tp: (p.x - self.inicio.x) * self.u.0 + (p.y - self.inicio.y) * self.u.1,
            tq: (q.x - self.inicio.x) * self.u.0 + (q.y - self.inicio.y) * self.u.1,
        })
    }
}

/// Largura da abertura (mm) que o cômodo de `contorno` recebe.
///
/// Uma aresta `p_i -> p_{i+1}` do contorno recebe a abertura quando a parede a recebe
/// (paralela e na faixa das faces com a tolerância: vale contorno desenhado na face da parede
/// e no eixo; ver `ParedeNoPlano::receber_aresta`) e a projeção de `[s0, s1]` sobre a aresta
/// se sobrepõe a ela em mais de [`TOLERANCIA_POLIGONO`].
///
/// A largura é a soma das sobreposições em todas as arestas que recebem, limitada a
/// `s1 - s0`. Arestas e paredes de comprimento zero são ignoradas. Devolve 0 se nada
/// encosta.
pub fn largura_recebida(
    eixo: &EixoDeParede,
    posicao: f64,
    largura: f64,
    contorno: &[PontoPlanta],
    tolerancia_mm: f64,
) -> f64 {
    largura_recebida_com(eixo, posicao, largura, contorno, tolerancia_mm, true)
}

/// [`largura_recebida`] sem o pré-filtro por caixa: a referência dos testes.
#[cfg(test)]
pub(crate) fn largura_recebida_sem_filtro(
    eixo: &EixoDeParede,
    posicao: f64,
    largura: f64,
    contorno: &[PontoPlanta],
    tolerancia_mm: f64,
) -> f64 {
    largura_recebida_com(eixo, posicao, largura, contorno, tolerancia_mm, false)
}

fn largura_recebida_com(
    eixo: &EixoDeParede,
    posicao: f64,
    largura: f64,
    contorno: &[PontoPlanta],
    tolerancia_mm: f64,
    filtrar: bool,
) -> f64 {
    let Some((s0, s1)) = trecho_da_abertura(eixo.comprimento(), posicao, largura) else {
        return 0.0;
    };
    let Some(parede) = ParedeNoPlano::nova(eixo, tolerancia_mm) else {
        return 0.0;
    };
    let caixa = parede.caixa(s0, s1);
    let mut soma = 0.0;
    for (i, p) in contorno.iter().enumerate() {
        let q = &contorno[(i + 1) % contorno.len()];
        if filtrar && !ParedeNoPlano::aresta_perto(&caixa, p, q) {
            continue;
        }
        let Some(aresta) = parede.receber_aresta(p, q) else {
            continue;
        };
        let (t0, t1) = if aresta.tp <= aresta.tq {
            (aresta.tp, aresta.tq)
        } else {
            (aresta.tq, aresta.tp)
        };
        let sobreposicao = t1.min(s1) - t0.max(s0);
        if sobreposicao > TOLERANCIA_POLIGONO {
            soma += sobreposicao;
        }
    }
    soma.min(s1 - s0)
}

/// Quanto do contorno tem parede, em mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoberturaDoContorno {
    /// Soma, por aresta, da união dos trechos cobertos por alguma parede.
    pub coberto: f64,
    /// Soma dos comprimentos das arestas (as de comprimento zero não contam).
    pub total: f64,
    /// Área de parede sobre o contorno, em mm²: soma de (trecho coberto x min(altura da
    /// parede que cobre, altura máxima)); onde duas paredes cobrem o mesmo trecho vale a
    /// maior altura, sem contar duas vezes.
    pub parede_mm2: f64,
}

impl CoberturaDoContorno {
    /// Comprimento do contorno sem parede (divisa aberta), nunca negativo.
    pub fn sem_parede(&self) -> f64 {
        (self.total - self.coberto).max(0.0)
    }
}

/// Trechos do contorno cobertos por parede (só o comprimento: `parede_mm2` vale `coberto`).
/// Ver [`cobertura_do_contorno_com_altura`].
pub fn cobertura_do_contorno(
    contorno: &[PontoPlanta],
    paredes: &[EixoDeParede],
    tolerancia_mm: f64,
) -> CoberturaDoContorno {
    let paredes: Vec<(EixoDeParede, f64)> = paredes.iter().map(|e| (*e, 1.0)).collect();
    cobertura_do_contorno_com(contorno, &paredes, 1.0, tolerancia_mm, true)
}

/// Trechos do contorno cobertos por parede, com a altura de cada parede.
///
/// Para cada aresta, o trecho coberto é a união das projeções, sobre a aresta, das paredes de
/// `paredes` (eixo e altura, em mm) que a recebem pela mesma regra de [`largura_recebida`]
/// (paralela, aresta na faixa das faces com a tolerância), cada uma limitada ao seu
/// comprimento `[0, L]`, **estendido nas duas pontas** pela metade da maior espessura entre
/// ela e as paredes que tocam essa ponta (parede desenhada aparada na face da outra, com o
/// contorno no eixo). Ponta que não toca outra parede não se estende. A área é, por trecho,
/// `min(altura da parede, altura_maxima_mm)`, com a maior altura onde as paredes se
/// sobrepõem. Quem chama escolhe quais paredes entram (as do estado final, do mesmo nível, de
/// comprimento e altura positivos).
pub fn cobertura_do_contorno_com_altura(
    contorno: &[PontoPlanta],
    paredes: &[(EixoDeParede, f64)],
    altura_maxima_mm: f64,
    tolerancia_mm: f64,
) -> CoberturaDoContorno {
    cobertura_do_contorno_com(contorno, paredes, altura_maxima_mm, tolerancia_mm, true)
}

/// [`cobertura_do_contorno`] sem o pré-filtro por caixa: a referência dos testes.
#[cfg(test)]
pub(crate) fn cobertura_do_contorno_sem_filtro(
    contorno: &[PontoPlanta],
    paredes: &[EixoDeParede],
    tolerancia_mm: f64,
) -> CoberturaDoContorno {
    let paredes: Vec<(EixoDeParede, f64)> = paredes.iter().map(|e| (*e, 1.0)).collect();
    cobertura_do_contorno_com(contorno, &paredes, 1.0, tolerancia_mm, false)
}

/// O quanto cada ponta da parede `i` se estende: a metade da maior espessura entre ela e as
/// paredes (de `todas`) que tocam a ponta, ou 0 se nenhuma toca. "Toca" é o ponto da ponta
/// estar na faixa das faces da outra (com a tolerância) e dentro do comprimento dela
/// (também com a tolerância).
fn extensao_das_pontas(i: usize, todas: &[(ParedeNoPlano, f64)], tolerancia_mm: f64) -> (f64, f64) {
    let w = &todas[i].0;
    let estender = |t: f64| {
        let (x, y) = (w.inicio.x + w.u.0 * t, w.inicio.y + w.u.1 * t);
        let mut maior: Option<f64> = None;
        for (j, (o, _)) in todas.iter().enumerate() {
            if j == i {
                continue;
            }
            let (dx, dy) = (x - o.inicio.x, y - o.inicio.y);
            let s = dx * o.u.0 + dy * o.u.1;
            let d = dx * o.n.0 + dy * o.n.1;
            if d >= o.faixa_min
                && d <= o.faixa_max
                && s >= -tolerancia_mm
                && s <= o.comprimento + tolerancia_mm
            {
                maior = Some(maior.map_or(o.espessura, |m: f64| m.max(o.espessura)));
            }
        }
        maior.map_or(0.0, |m| m.max(w.espessura) / 2.0)
    };
    (estender(0.0), estender(w.comprimento))
}

fn cobertura_do_contorno_com(
    contorno: &[PontoPlanta],
    paredes: &[(EixoDeParede, f64)],
    altura_maxima_mm: f64,
    tolerancia_mm: f64,
    filtrar: bool,
) -> CoberturaDoContorno {
    let paredes: Vec<(ParedeNoPlano, f64)> = paredes
        .iter()
        .filter_map(|(e, h)| {
            ParedeNoPlano::nova(e, tolerancia_mm).map(|w| (w, h.min(altura_maxima_mm)))
        })
        .collect();
    // A extensão de uma ponta é a metade da maior espessura entre duas paredes, no máximo a
    // metade da maior espessura do conjunto: a caixa de cada parede cresce isso nas duas
    // pontas, para o pré-filtro não descartar aresta que a extensão faria cobrir.
    let meia_maior_espessura = paredes.iter().map(|(w, _)| w.espessura).fold(0.0, f64::max) / 2.0;
    let caixas: Vec<Caixa> = paredes
        .iter()
        .map(|(w, _)| w.caixa(-meia_maior_espessura, w.comprimento + meia_maior_espessura))
        .collect();
    // Extensão das pontas, calculada só para a parede que alguma aresta recebe.
    let mut extensoes: Vec<Option<(f64, f64)>> = vec![None; paredes.len()];
    let (mut coberto, mut total, mut area) = (0.0, 0.0, 0.0);
    for (i, p) in contorno.iter().enumerate() {
        let q = &contorno[(i + 1) % contorno.len()];
        let le = (q.x - p.x).hypot(q.y - p.y);
        if le <= TOLERANCIA_POLIGONO {
            continue;
        }
        total += le;
        // Intervalos `[d0, d1]` na aresta (distância desde `p`) cobertos por cada parede.
        let mut intervalos: Vec<(f64, f64, f64)> = Vec::new();
        for (k, (w, altura)) in paredes.iter().enumerate() {
            if filtrar && !ParedeNoPlano::aresta_perto(&caixas[k], p, q) {
                continue;
            }
            let Some(a) = w.receber_aresta(p, q) else {
                continue;
            };
            let (antes, depois) = *extensoes[k]
                .get_or_insert_with(|| extensao_das_pontas(k, &paredes, tolerancia_mm));
            // A parede ocupa `t` em `[-antes, L + depois]`; `d = t - tp` se a aresta segue o
            // eixo e `d = tp - t` se vai contra.
            let (d0, d1) = if a.tq >= a.tp {
                (-antes - a.tp, w.comprimento + depois - a.tp)
            } else {
                (a.tp - w.comprimento - depois, a.tp + antes)
            };
            let (d0, d1) = (d0.max(0.0), d1.min(a.comprimento));
            if d1 > d0 {
                intervalos.push((d0, d1, *altura));
            }
        }
        // Varredura pelos pontos de quebra: em cada trecho elementar vale a maior altura.
        let mut quebras: Vec<f64> = intervalos
            .iter()
            .flat_map(|&(d0, d1, _)| [d0, d1])
            .collect();
        quebras.sort_by(f64::total_cmp);
        quebras.dedup();
        for par in quebras.windows(2) {
            let (a, b) = (par[0], par[1]);
            let meio = (a + b) / 2.0;
            let maior = intervalos
                .iter()
                .filter(|&&(d0, d1, _)| d0 <= meio && meio <= d1)
                .map(|&(_, _, h)| h)
                .max_by(f64::total_cmp);
            if let Some(h) = maior {
                coberto += b - a;
                area += (b - a) * h;
            }
        }
    }
    CoberturaDoContorno {
        coberto,
        total,
        parede_mm2: area,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    /// Parede do eixo x de 0 a 4000, 150 mm de espessura.
    fn eixo(lado: LadoReferencia) -> EixoDeParede {
        EixoDeParede {
            inicio: p(0.0, 0.0),
            fim: p(4000.0, 0.0),
            espessura: 150.0,
            lado_referencia: lado,
        }
    }

    /// Cômodo cuja aresta de baixo fica em `y = baixo`: retângulo 4000 x 3000 acima dela.
    fn sala(baixo: f64) -> Vec<PontoPlanta> {
        vec![
            p(0.0, baixo),
            p(4000.0, baixo),
            p(4000.0, baixo + 3000.0),
            p(0.0, baixo + 3000.0),
        ]
    }

    const TOL: f64 = 20.0;

    #[test]
    fn faixas_por_lado_de_referencia() {
        assert_eq!(eixo(LadoReferencia::Centro).faixa(), (-75.0, 75.0));
        assert_eq!(eixo(LadoReferencia::Esquerdo).faixa(), (-150.0, 0.0));
        assert_eq!(eixo(LadoReferencia::Direito).faixa(), (0.0, 150.0));
    }

    #[test]
    fn trecho_e_cortado_no_fim_da_parede() {
        assert_eq!(
            trecho_da_abertura(4000.0, 1000.0, 800.0),
            Some((1000.0, 1800.0))
        );
        assert_eq!(
            trecho_da_abertura(4000.0, 3600.0, 800.0),
            Some((3600.0, 4000.0))
        );
        assert_eq!(trecho_da_abertura(4000.0, 4000.0, 800.0), None);
        assert_eq!(trecho_da_abertura(4000.0, 4500.0, 800.0), None);
        assert_eq!(trecho_da_abertura(4000.0, 100.0, 0.0), None);
        assert_eq!(trecho_da_abertura(0.0, 0.0, 800.0), None);
    }

    #[test]
    fn contorno_no_eixo_e_na_face_recebe_no_centro() {
        let e = eixo(LadoReferencia::Centro);
        // Contorno no eixo, nas duas faces (±75) e dentro da tolerância (75 + 20).
        for baixo in [0.0, 75.0, -75.0, 94.0, -94.0] {
            let w = largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL);
            assert!((w - 800.0).abs() < 1e-9, "baixo = {baixo}: {w}");
        }
        // Passou da tolerância.
        for baixo in [96.0, -96.0, 500.0] {
            assert_eq!(largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL), 0.0);
        }
    }

    #[test]
    fn faixa_do_lado_esquerdo_fica_a_direita_do_eixo() {
        // Esquerdo: faces em 0 e -150 (a parede está abaixo do eixo, a normal aponta para cima).
        let e = eixo(LadoReferencia::Esquerdo);
        for baixo in [0.0, -150.0, 19.0, -169.0] {
            let w = largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL);
            assert!((w - 800.0).abs() < 1e-9, "baixo = {baixo}: {w}");
        }
        for baixo in [21.0, -171.0, 150.0] {
            assert_eq!(largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL), 0.0);
        }
    }

    #[test]
    fn faixa_do_lado_direito_fica_a_esquerda_do_eixo() {
        // Direito: faces em 0 e +150 (a parede está acima do eixo).
        let e = eixo(LadoReferencia::Direito);
        for baixo in [0.0, 150.0, -19.0, 169.0] {
            let w = largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL);
            assert!((w - 800.0).abs() < 1e-9, "baixo = {baixo}: {w}");
        }
        for baixo in [-21.0, 171.0, -150.0] {
            assert_eq!(largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL), 0.0);
        }
    }

    #[test]
    fn tolerancia_zero_exige_estar_entre_as_faces() {
        let e = eixo(LadoReferencia::Centro);
        assert!(largura_recebida(&e, 1000.0, 800.0, &sala(75.0), 0.0) > 0.0);
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &sala(76.0), 0.0), 0.0);
    }

    #[test]
    fn sentido_do_desenho_do_contorno_nao_importa() {
        let e = eixo(LadoReferencia::Centro);
        let mut s = sala(0.0);
        let horario = largura_recebida(&e, 1000.0, 800.0, &s, TOL);
        s.reverse();
        let anti = largura_recebida(&e, 1000.0, 800.0, &s, TOL);
        assert_eq!(horario, anti);
        assert!((horario - 800.0).abs() < 1e-9);
    }

    #[test]
    fn aresta_nao_paralela_nao_recebe() {
        let e = eixo(LadoReferencia::Centro);
        // Inclinada 0,01 rad (seno 0,01 > 1e-3): fora.
        let inclinada = vec![
            p(0.0, 0.0),
            p(4000.0, 40.0),
            p(4000.0, 3000.0),
            p(0.0, 3000.0),
        ];
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &inclinada, TOL), 0.0);
        // Inclinada 0,0005 rad (seno 5e-4 <= 1e-3): vale, no ponto médio (a 1 mm do eixo).
        let quase = vec![
            p(0.0, 0.0),
            p(4000.0, 2.0),
            p(4000.0, 3000.0),
            p(0.0, 3000.0),
        ];
        let w = largura_recebida(&e, 1000.0, 800.0, &quase, TOL);
        assert!((w - 800.0).abs() < 1e-9, "{w}");
        // Perpendicular: fora.
        let perpendicular = vec![p(0.0, -100.0), p(0.0, 100.0), p(-3000.0, 100.0)];
        assert_eq!(largura_recebida(&e, 100.0, 50.0, &perpendicular, TOL), 0.0);
    }

    #[test]
    fn sobreposicao_parcial_e_encosto_no_vertice() {
        let e = eixo(LadoReferencia::Centro);
        // Aresta de x = 0 a 1300: a abertura [1000, 1800] sobrepõe 300.
        let curta = vec![
            p(0.0, 0.0),
            p(1300.0, 0.0),
            p(1300.0, 2000.0),
            p(0.0, 2000.0),
        ];
        let w = largura_recebida(&e, 1000.0, 800.0, &curta, TOL);
        assert!((w - 300.0).abs() < 1e-9, "{w}");
        // Aresta que só encosta no começo da abertura: sobreposição zero.
        let encosta = vec![
            p(0.0, 0.0),
            p(1000.0, 0.0),
            p(1000.0, 2000.0),
            p(0.0, 2000.0),
        ];
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &encosta, TOL), 0.0);
        // Sobreposição de 0,0005 mm (abaixo de 0,001): não conta.
        let migalha = vec![
            p(0.0, 0.0),
            p(1000.0005, 0.0),
            p(1000.0005, 2000.0),
            p(0.0, 2000.0),
        ];
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &migalha, TOL), 0.0);
    }

    #[test]
    fn soma_de_arestas_no_canto_em_l() {
        // Cômodo em L com duas arestas colineares em y = 0 (de 0 a 2000 e de 2000 a 4000,
        // com um vértice colinear no meio): a abertura [1500, 2500] recebe 500 + 500.
        let l = vec![
            p(0.0, 0.0),
            p(2000.0, 0.0),
            p(4000.0, 0.0),
            p(4000.0, 3000.0),
            p(0.0, 3000.0),
        ];
        let e = eixo(LadoReferencia::Centro);
        let w = largura_recebida(&e, 1500.0, 1000.0, &l, TOL);
        assert!((w - 1000.0).abs() < 1e-9, "{w}");
    }

    #[test]
    fn soma_e_limitada_a_largura_da_abertura() {
        // Cômodo estreito (140 mm) com as duas arestas compridas dentro da faixa do eixo
        // com tolerância 1000: cada uma recebe 800, a soma (1600) é limitada a 800.
        let estreito = vec![
            p(0.0, -70.0),
            p(4000.0, -70.0),
            p(4000.0, 70.0),
            p(0.0, 70.0),
        ];
        let e = eixo(LadoReferencia::Centro);
        let w = largura_recebida(&e, 1000.0, 800.0, &estreito, 1000.0);
        assert!((w - 800.0).abs() < 1e-9, "{w}");
    }

    #[test]
    fn abertura_que_passa_do_fim_e_cortada() {
        let e = eixo(LadoReferencia::Centro);
        let w = largura_recebida(&e, 3600.0, 800.0, &sala(0.0), TOL);
        assert!((w - 400.0).abs() < 1e-9, "{w}");
        assert_eq!(largura_recebida(&e, 4200.0, 800.0, &sala(0.0), TOL), 0.0);
    }

    #[test]
    fn parede_e_aresta_de_comprimento_zero_sao_ignoradas() {
        let ponto = EixoDeParede {
            inicio: p(10.0, 10.0),
            fim: p(10.0, 10.0),
            espessura: 150.0,
            lado_referencia: LadoReferencia::Centro,
        };
        assert_eq!(largura_recebida(&ponto, 0.0, 800.0, &sala(10.0), TOL), 0.0);
        // Aresta repetida (comprimento zero) no contorno não atrapalha as outras.
        let e = eixo(LadoReferencia::Centro);
        let mut s = sala(0.0);
        s.insert(1, p(0.0, 0.0));
        let w = largura_recebida(&e, 1000.0, 800.0, &s, TOL);
        assert!((w - 800.0).abs() < 1e-9, "{w}");
        // Contorno vazio ou de um ponto: nada.
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &[], TOL), 0.0);
        assert_eq!(
            largura_recebida(&e, 1000.0, 800.0, &[p(0.0, 0.0)], TOL),
            0.0
        );
    }

    #[test]
    fn parede_em_qualquer_direcao() {
        // Parede vertical de baixo para cima em x = 4000 (normal à esquerda aponta para -x).
        let e = EixoDeParede {
            inicio: p(4000.0, 0.0),
            fim: p(4000.0, 3000.0),
            espessura: 150.0,
            lado_referencia: LadoReferencia::Esquerdo,
        };
        // Esquerdo: faces em 0 e -150 ao longo de n = (-1, 0): a parede ocupa x de 4000 a 4150.
        // A sala de 0 a 4000 tem a aresta direita em x = 4000 (d = 0): recebe.
        let w = largura_recebida(&e, 500.0, 900.0, &sala(0.0), TOL);
        assert!((w - 900.0).abs() < 1e-9, "{w}");
        // Um cômodo do outro lado (arestas em x = 4150 + 4000...) não recebe.
        let fora = vec![
            p(4300.0, 0.0),
            p(8000.0, 0.0),
            p(8000.0, 3000.0),
            p(4300.0, 3000.0),
        ];
        assert_eq!(largura_recebida(&e, 500.0, 900.0, &fora, TOL), 0.0);
        // E um que encosta na face externa (x = 4150, d = -150) recebe.
        let vizinho = vec![
            p(4150.0, 0.0),
            p(8000.0, 0.0),
            p(8000.0, 3000.0),
            p(4150.0, 3000.0),
        ];
        let w = largura_recebida(&e, 500.0, 900.0, &vizinho, TOL);
        assert!((w - 900.0).abs() < 1e-9, "{w}");
    }

    #[test]
    fn cobertura_do_contorno_so_conta_o_trecho_com_parede() {
        let sul = EixoDeParede {
            inicio: p(0.0, 0.0),
            fim: p(7000.0, 0.0),
            espessura: 150.0,
            lado_referencia: LadoReferencia::Centro,
        };
        let leste = EixoDeParede {
            inicio: p(4000.0, 0.0),
            fim: p(4000.0, 3000.0),
            espessura: 150.0,
            lado_referencia: LadoReferencia::Centro,
        };
        // Sala de 4000 x 3000: o sul (parede mais longa que a aresta) cobre 4000.
        let c = cobertura_do_contorno(&sala(0.0), &[sul], TOL);
        assert_eq!(
            (c.coberto, c.total, c.sem_parede()),
            (4000.0, 14000.0, 10000.0)
        );
        // Com a parede da divisa leste, mais 3000.
        let c = cobertura_do_contorno(&sala(0.0), &[sul, leste], TOL);
        assert_eq!((c.coberto, c.sem_parede()), (7000.0, 7000.0));
        // Sem paredes, nada coberto.
        assert_eq!(cobertura_do_contorno(&sala(0.0), &[], TOL).coberto, 0.0);
    }

    #[test]
    fn cobertura_une_paredes_sobrepostas_e_nao_depende_do_sentido() {
        // Duas paredes no eixo x, de 500 a 2500 e de 2000 a 3000 (sobrepõem 500), e uma
        // terceira de sentido contrário de 3500 a 4000: cobrem [500, 3000] e [3500, 4000].
        let eixos = [
            EixoDeParede {
                inicio: p(500.0, 0.0),
                fim: p(2500.0, 0.0),
                espessura: 150.0,
                lado_referencia: LadoReferencia::Centro,
            },
            EixoDeParede {
                inicio: p(2000.0, 0.0),
                fim: p(3000.0, 0.0),
                espessura: 150.0,
                lado_referencia: LadoReferencia::Centro,
            },
            EixoDeParede {
                inicio: p(4000.0, 0.0),
                fim: p(3500.0, 0.0),
                espessura: 150.0,
                lado_referencia: LadoReferencia::Centro,
            },
        ];
        let mut horario = sala(0.0);
        let anti = cobertura_do_contorno(&horario, &eixos, TOL);
        assert!((anti.coberto - 3000.0).abs() < 1e-9, "{anti:?}");
        horario.reverse();
        let h = cobertura_do_contorno(&horario, &eixos, TOL);
        assert!((h.coberto - 3000.0).abs() < 1e-9, "{h:?}");
        // Parede fora da faixa (50 mm acima da aresta com tolerância 20) não cobre.
        let longe = EixoDeParede {
            inicio: p(0.0, 200.0),
            fim: p(4000.0, 200.0),
            espessura: 150.0,
            lado_referencia: LadoReferencia::Centro,
        };
        assert_eq!(
            cobertura_do_contorno(&sala(0.0), &[longe], TOL).coberto,
            0.0
        );
    }

    #[test]
    fn so_a_ponta_que_toca_outra_parede_se_estende_pela_metade_da_maior_espessura() {
        // Sul de 500 a 2000 (150 mm, no eixo) e leste vertical em x = 2000 (300 mm, cruzando o
        // eixo da sul): a ponta em 2000 toca o leste e se estende (300 / 2) até 2150; a ponta
        // solta em 500 não se estende.
        let sul = EixoDeParede {
            inicio: p(500.0, 0.0),
            fim: p(2000.0, 0.0),
            espessura: 150.0,
            lado_referencia: LadoReferencia::Centro,
        };
        let leste = EixoDeParede {
            inicio: p(2000.0, -1000.0),
            fim: p(2000.0, 1000.0),
            espessura: 300.0,
            lado_referencia: LadoReferencia::Centro,
        };
        let sozinha = cobertura_do_contorno(&sala(0.0), &[sul], TOL);
        assert!((sozinha.coberto - 1500.0).abs() < 1e-9, "{sozinha:?}");
        let junto = cobertura_do_contorno(&sala(0.0), &[sul, leste], TOL);
        assert!((junto.coberto - 1650.0).abs() < 1e-9, "{junto:?}");
        // A ponta a mais de uma tolerância do comprimento da outra parede não toca.
        let curta = EixoDeParede {
            fim: p(2000.0, -100.0),
            ..leste
        };
        let longe = cobertura_do_contorno(&sala(0.0), &[sul, curta], TOL);
        assert!((longe.coberto - 1500.0).abs() < 1e-9, "{longe:?}");
    }

    mod pre_filtro {
        use super::*;
        use proptest::prelude::*;

        /// Giro e translação do plano, para sair dos eixos e chegar longe da origem.
        fn mover(x: f64, y: f64, ang: f64, tx: f64, ty: f64) -> PontoPlanta {
            let (c, s) = (ang.cos(), ang.sin());
            p(x * c - y * s + tx, x * s + y * c + ty)
        }

        fn lado(i: u8) -> LadoReferencia {
            match i % 3 {
                0 => LadoReferencia::Centro,
                1 => LadoReferencia::Esquerdo,
                _ => LadoReferencia::Direito,
            }
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(48))]

            /// Contornos e paredes numa grade de 1 m, com pequenos desvios, para as arestas
            /// caírem na faixa das paredes; o resultado com e sem o filtro tem de ser idêntico.
            #[test]
            fn filtro_por_caixa_nao_muda_o_resultado(
                grade in proptest::collection::vec((0u32..5, 0u32..5, -6i32..6, -6i32..6), 3..14),
                paredes in proptest::collection::vec(
                    (0u32..5, 0u32..5, 0u32..5, 0u32..5, 0u32..300, 0u8..3), 1..8),
                aberturas in proptest::collection::vec((-500.0..7000.0f64, 0.0..2500.0f64), 1..6),
                ang in prop_oneof![Just(0.0), 0.0..std::f64::consts::TAU],
                tx in -1.0e9..1.0e9f64,
                ty in -1.0e9..1.0e9f64,
                tolerancia in 0.0..60.0f64,
            ) {
                let contorno: Vec<PontoPlanta> = grade
                    .iter()
                    .map(|&(x, y, dx, dy)| {
                        mover(f64::from(x) * 1000.0 + f64::from(dx) * 0.5,
                              f64::from(y) * 1000.0 + f64::from(dy) * 0.5, ang, tx, ty)
                    })
                    .collect();
                let eixos: Vec<EixoDeParede> = paredes
                    .iter()
                    .map(|&(x0, y0, x1, y1, e, l)| EixoDeParede {
                        inicio: mover(f64::from(x0) * 1000.0, f64::from(y0) * 1000.0, ang, tx, ty),
                        fim: mover(f64::from(x1) * 1000.0, f64::from(y1) * 1000.0, ang, tx, ty),
                        espessura: f64::from(e),
                        lado_referencia: lado(l),
                    })
                    .collect();
                for eixo in &eixos {
                    for &(posicao, largura) in &aberturas {
                        let com = largura_recebida(eixo, posicao, largura, &contorno, tolerancia);
                        let sem = largura_recebida_sem_filtro(eixo, posicao, largura, &contorno, tolerancia);
                        prop_assert_eq!(com.to_bits(), sem.to_bits());
                    }
                }
                let com = cobertura_do_contorno(&contorno, &eixos, tolerancia);
                let sem = cobertura_do_contorno_sem_filtro(&contorno, &eixos, tolerancia);
                prop_assert_eq!(com.coberto.to_bits(), sem.coberto.to_bits());
                prop_assert_eq!(com.total.to_bits(), sem.total.to_bits());
            }
        }

        #[test]
        fn filtro_descarta_parede_longe_e_mantem_a_vizinha() {
            let contorno = sala(0.0);
            let perto = eixo(LadoReferencia::Centro);
            let longe = EixoDeParede {
                inicio: p(0.0, 90_000.0),
                fim: p(4000.0, 90_000.0),
                ..perto
            };
            for e in [perto, longe] {
                assert_eq!(
                    largura_recebida(&e, 1000.0, 800.0, &contorno, 20.0),
                    largura_recebida_sem_filtro(&e, 1000.0, 800.0, &contorno, 20.0)
                );
            }
            assert_eq!(
                largura_recebida(&perto, 1000.0, 800.0, &contorno, 20.0),
                800.0
            );
            assert_eq!(
                largura_recebida(&longe, 1000.0, 800.0, &contorno, 20.0),
                0.0
            );
        }
    }
}
