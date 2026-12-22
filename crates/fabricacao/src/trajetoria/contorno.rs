//! Contorno da peça: a fresa anda por fora da linha de corte, um raio para fora, e corta a peça
//! em passadas com rampa sobre o próprio caminho.
//!
//! A geometria do caminho sai de `cavalier_contours` (offset de polilinha, em f64 e em mm). Este
//! módulo pega essa polilinha e a percorre: cada trecho vira `Corte` (reta) ou `Arco` (trecho de
//! círculo), com a altura z interpolada ao longo do comprimento. Tudo volta para micrômetros
//! inteiros na saída.
//!
//! # Entrada: rampa sobre o próprio caminho
//!
//! A primeira passada desce de `z` a `z - pp` ao longo de `comprimento_da_rampa` **andando sobre o
//! próprio caminho fechado**, depois segue a volta inteira no fundo da passada e volta ao ponto de
//! partida. A passada seguinte começa de novo no mesmo ponto e desce mais uma passada pela rampa.
//! No fim, o trecho da rampa é percorrido outra vez no fundo, para não sobrar cunha.
//!
//! Por que sobre o próprio caminho e não por fora em arco: a entrada por fora cairia dentro da peça
//! vizinha no nesting (o espaço entre peças é só a fresa mais a folga). Quando a rampa é mais longa
//! que o caminho, ela dá mais de uma volta: é uma hélice.
//!
//! O ponto de partida fica no meio do segmento reto mais longo, longe dos cantos, onde a marca da
//! entrada sai menos.

use cavalier_contours::polyline::{
    PlineOffsetOptions, PlineOrientation, PlineSource, PlineSourceMut, Polyline,
    seg_arc_radius_and_center,
};

use super::{Colocada, Movimento, P};

/// Ponto em milímetros (o cálculo de caminho é em f64).
pub(crate) type Ponto = (f64, f64);

/// Trecho de um caminho fechado: reta ou arco de círculo.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Trecho {
    Reta {
        a: Ponto,
        b: Ponto,
        comprimento: f64,
    },
    Arco {
        centro: Ponto,
        raio: f64,
        horario: bool,
        ang_a: f64,
        comprimento: f64,
    },
}

impl Trecho {
    fn comprimento(&self) -> f64 {
        match *self {
            Trecho::Reta { comprimento, .. } | Trecho::Arco { comprimento, .. } => comprimento,
        }
    }

    /// Ponto a `s` milímetros do início do trecho.
    fn ponto(&self, s: f64) -> Ponto {
        match *self {
            Trecho::Reta { a, b, comprimento } => {
                let t = if comprimento > 0.0 {
                    (s / comprimento).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            }
            Trecho::Arco {
                centro,
                raio,
                horario,
                ang_a,
                ..
            } => {
                let sinal = if horario { -1.0 } else { 1.0 };
                let ang = ang_a + sinal * s / raio;
                (centro.0 + raio * ang.cos(), centro.1 + raio * ang.sin())
            }
        }
    }
}

/// Um caminho fechado, começando no meio do segmento reto mais longo.
#[derive(Clone, Debug)]
pub(crate) struct Laco {
    pub trechos: Vec<Trecho>,
    /// Comprimento de uma volta, em milímetros.
    pub perimetro: f64,
}

/// Converte uma polilinha fechada de `cavalier_contours` em trechos (retas e arcos).
pub(crate) fn trechos_da_polilinha(pl: &Polyline<f64>) -> Vec<Trecho> {
    let v = &pl.vertex_data;
    let n = v.len();
    (0..n)
        .map(|i| {
            let (v1, v2) = (v[i], v[(i + 1) % n]);
            let (a, b) = ((v1.x, v1.y), (v2.x, v2.y));
            if v1.bulge == 0.0 {
                Trecho::Reta {
                    a,
                    b,
                    comprimento: (b.0 - a.0).hypot(b.1 - a.1),
                }
            } else {
                let (raio, c) = seg_arc_radius_and_center(v1, v2);
                let centro = (c.x, c.y);
                Trecho::Arco {
                    centro,
                    raio,
                    horario: v1.bulge < 0.0,
                    ang_a: (a.1 - centro.1).atan2(a.0 - centro.0),
                    comprimento: raio * 4.0 * v1.bulge.abs().atan(),
                }
            }
        })
        .collect()
}

impl Laco {
    /// O laço a partir dos trechos, começando no meio do reto mais longo (o primeiro de maior
    /// comprimento, no empate). Sem reto nenhum (um círculo só, por exemplo), começa no primeiro
    /// trecho.
    pub(crate) fn novo(trechos: Vec<Trecho>) -> Option<Laco> {
        let perimetro: f64 = trechos.iter().map(Trecho::comprimento).sum();
        let mut maior: Option<(usize, f64)> = None;
        for (i, t) in trechos.iter().enumerate() {
            let Trecho::Reta { comprimento, .. } = t else {
                continue;
            };
            if maior.is_none_or(|(_, c)| *comprimento > c) {
                maior = Some((i, *comprimento));
            }
        }
        let trechos = match maior {
            Some((k, _)) => {
                let Trecho::Reta { a, b, comprimento } = trechos[k] else {
                    return None;
                };
                let meio = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                let metade = comprimento / 2.0;
                let mut novos = vec![Trecho::Reta {
                    a: meio,
                    b,
                    comprimento: metade,
                }];
                novos.extend_from_slice(&trechos[k + 1..]);
                novos.extend_from_slice(&trechos[..k]);
                novos.push(Trecho::Reta {
                    a,
                    b: meio,
                    comprimento: metade,
                });
                novos
            }
            None => trechos,
        };
        if trechos.is_empty() || perimetro <= 0.0 {
            return None;
        }
        Some(Laco { trechos, perimetro })
    }

    /// Ponto de partida (e de chegada) do laço.
    pub(crate) fn inicio(&self) -> Ponto {
        self.trechos[0].ponto(0.0)
    }
}

/// Área (mm²) abaixo da qual um caminho de deslocamento é resto, não volta.
pub(crate) const AREA_MINIMA_MM2: f64 = 1e-6;

impl Trecho {
    /// Divide o trecho em `s` milímetros do início: o da frente e o de trás.
    pub(crate) fn dividir(&self, s: f64) -> (Trecho, Trecho) {
        match *self {
            Trecho::Reta { a, b, comprimento } => {
                let p = self.ponto(s);
                (
                    Trecho::Reta {
                        a,
                        b: p,
                        comprimento: s,
                    },
                    Trecho::Reta {
                        a: p,
                        b,
                        comprimento: comprimento - s,
                    },
                )
            }
            Trecho::Arco {
                centro,
                raio,
                horario,
                ang_a,
                comprimento,
            } => {
                let sinal = if horario { -1.0 } else { 1.0 };
                let ang_m = ang_a + sinal * s / raio;
                (
                    Trecho::Arco {
                        centro,
                        raio,
                        horario,
                        ang_a,
                        comprimento: s,
                    },
                    Trecho::Arco {
                        centro,
                        raio,
                        horario,
                        ang_a: ang_m,
                        comprimento: comprimento - s,
                    },
                )
            }
        }
    }
}

/// Pontos de amostra de um laço: o início de cada trecho e o centro (média dos inícios). Para um
/// anel pequeno, eles dizem se o anel inteiro já foi coberto pela volta de fora.
pub(crate) fn pontos_de_amostra(laco: &Laco) -> Vec<Ponto> {
    let mut pontos: Vec<Ponto> = laco.trechos.iter().map(|t| t.ponto(0.0)).collect();
    let n = pontos.len().max(1) as f64;
    let (sx, sy) = pontos
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.0, y + p.1));
    pontos.push((sx / n, sy / n));
    pontos
}

/// Distância (mm) de `p` ao laço, medida a cada `passo` mm do caminho.
pub(crate) fn distancia_ao_laco(laco: &Laco, p: Ponto, passo: f64) -> f64 {
    laco.mais_proximo(p, passo).2
}

impl Laco {
    /// O mesmo laço, começando no ponto `s` milímetros do início do trecho `i`.
    pub(crate) fn comecando_em(&self, i: usize, s: f64) -> Laco {
        let n = self.trechos.len();
        let (antes, depois) = self.trechos[i].dividir(s);
        let mut trechos = Vec::with_capacity(n + 1);
        trechos.push(depois);
        trechos.extend((1..n).map(|k| self.trechos[(i + k) % n]));
        trechos.push(antes);
        Laco {
            trechos,
            perimetro: self.perimetro,
        }
    }

    /// O ponto do laço mais próximo de `p`, amostrando cada trecho a cada `passo` mm. Devolve o
    /// índice do trecho, a distância dele ao início e a distância de `p` até ali (mm).
    pub(crate) fn mais_proximo(&self, p: Ponto, passo: f64) -> (usize, f64, f64) {
        let mut melhor = (0usize, 0.0f64, f64::MAX);
        for (i, t) in self.trechos.iter().enumerate() {
            let l = t.comprimento();
            let n = ((l / passo).ceil() as usize).max(1);
            for k in 0..=n {
                let s = l * k as f64 / n as f64;
                let q = t.ponto(s);
                let d = (q.0 - p.0).hypot(q.1 - p.1);
                if d < melhor.2 {
                    melhor = (i, s, d);
                }
            }
        }
        melhor
    }
}

/// Vetor unitário, `None` se o vetor é zero.
fn unitario((x, y): Ponto) -> Option<Ponto> {
    let n = x.hypot(y);
    (n > 1e-9).then(|| (x / n, y / n))
}

/// Distância (mm) para dizer que o vértice do alívio é um vértice real do desenho (5 µm).
const TOLERANCIA_DO_VERTICE_MM: f64 = 0.005;

/// Menor ângulo interno (graus) de canto que recebe alívio. Abaixo disso a volta da fresa até o
/// vértice comeria a parede: num V de 40 graus com fresa de 6 mm a volta leva 2,45 mm de cada lado
/// do canto. Exatamente 60 graus alivia. Só afeta a trajetória; o alívio do DXF não muda.
pub(crate) const ANGULO_MINIMO_DO_ALIVIO_GRAUS: f64 = 60.0;

/// Alívio de canto: em cada canto vivo do caminho (dois retos seguidos que se desviam), que a fresa
/// redonda não alcança, a fresa vai pela bissetriz até tocar o vértice do desenho e volta. `distancia`
/// (mm) é a da parede ao caminho, e `raio` o da fresa: o vértice fica a `distancia / cos(φ/2)` do
/// canto, com `φ` o desvio do caminho nele, e a volta é esse trecho menos o raio.
///
/// Só há alívio quando esse vértice é um vértice real do desenho (`reais`, em mm, fora da borda da
/// peça): um canto do caminho que não corresponde a vértice nenhum (o vértice virtual de um trecho
/// curto que o offset engole) não recebe alívio, porque a fresa cortaria material que o desenho
/// mantém.
pub(crate) fn com_alivio_de_canto(laco: &Laco, distancia: f64, raio: f64, reais: &[Ponto]) -> Laco {
    let n = laco.trechos.len();
    let mut trechos = Vec::with_capacity(3 * n);
    for i in 0..n {
        let atual = laco.trechos[i];
        trechos.push(atual);
        let proximo = laco.trechos[(i + 1) % n];
        let (
            Trecho::Reta { a: a1, b: c, .. },
            Trecho::Reta {
                b: fim_do_seguinte, ..
            },
        ) = (atual, proximo)
        else {
            continue;
        };
        let (Some(u1), Some(u2)) = (
            unitario((c.0 - a1.0, c.1 - a1.1)),
            unitario((fim_do_seguinte.0 - c.0, fim_do_seguinte.1 - c.1)),
        ) else {
            continue;
        };
        let phi = (u1.0 * u2.0 + u1.1 * u2.1).clamp(-1.0, 1.0).acos();
        let Some(bissetriz) = unitario((u1.0 - u2.0, u1.1 - u2.1)) else {
            continue;
        };
        if phi < 1e-6 {
            continue;
        }
        // Ângulo interno do canto é π - φ. Abaixo do mínimo não há alívio (60 exatos alivia).
        let angulo_interno = std::f64::consts::PI - phi;
        if angulo_interno < ANGULO_MINIMO_DO_ALIVIO_GRAUS.to_radians() - 1e-9 {
            continue;
        }
        // O vértice do desenho fica do lado de fora da curva: `u1 - u2` aponta para ele.
        let ate_o_vertice = distancia / (phi / 2.0).cos();
        let vertice = (
            c.0 + bissetriz.0 * ate_o_vertice,
            c.1 + bissetriz.1 * ate_o_vertice,
        );
        let e_real = reais
            .iter()
            .any(|v| (v.0 - vertice.0).hypot(v.1 - vertice.1) <= TOLERANCIA_DO_VERTICE_MM);
        if !e_real {
            continue;
        }
        let volta = ate_o_vertice - raio;
        if volta <= 1e-6 {
            continue;
        }
        let ponta = (c.0 + bissetriz.0 * volta, c.1 + bissetriz.1 * volta);
        trechos.push(Trecho::Reta {
            a: c,
            b: ponta,
            comprimento: volta,
        });
        trechos.push(Trecho::Reta {
            a: ponta,
            b: c,
            comprimento: volta,
        });
    }
    let perimetro = trechos.iter().map(Trecho::comprimento).sum();
    Laco { trechos, perimetro }
}

/// Polilinha fechada, no sentido anti-horário, a partir de pontos em mm.
pub(crate) fn poligono(pontos: &[Ponto]) -> Polyline<f64> {
    let mut pl = Polyline::new_closed();
    for &(x, y) in pontos {
        pl.add(x, y, 0.0);
    }
    if pl.orientation() == PlineOrientation::Clockwise {
        pl.invert_direction_mut();
    }
    pl
}

/// Laço de uma polilinha fechada, no sentido pedido (`horario`: visto de cima).
pub(crate) fn laco_de(mut pl: Polyline<f64>, horario: bool) -> Option<Laco> {
    let atual_horario = pl.orientation() == PlineOrientation::Clockwise;
    if atual_horario != horario {
        pl.invert_direction_mut();
    }
    Laco::novo(trechos_da_polilinha(&pl))
}

/// A polilinha anti-horária deslocada `d` mm (positivo entra). Todo deslocamento da trajetória passa
/// por aqui: com as tolerâncias padrão, a biblioteca devolve nada, ou um laço errado, quando a curva em
/// segmentos encolhe a poucos µm por segmento (canto redondo com o raio da fresa). Em 4.200 cantos
/// redondos, 2.919 saem certos com o padrão e todos com estas.
pub(crate) fn deslocar(ccw: &Polyline<f64>, d: f64) -> Vec<Polyline<f64>> {
    ccw.parallel_offset_opt(
        d,
        &PlineOffsetOptions {
            pos_equal_eps: 1e-9,
            offset_dist_eps: 1e-7,
            ..Default::default()
        },
    )
}

/// Quanto a parede recua (mm) quando o raio exato não dá um caminho válido: 10 µm.
pub(crate) const RECUO_DA_PAREDE_MM: f64 = 0.01;

/// O caminho da fresa a um `raio` do `desenho`, `por_fora` ou por dentro, já conferido
/// (`conferir_caminho`). Se o raio exato não dá um caminho só e certo (braço da largura da fresa), tenta
/// com a parede `RECUO_DA_PAREDE_MM` mais perto.
pub(crate) fn caminho_conferido(
    desenho: &Polyline<f64>,
    raio: f64,
    por_fora: bool,
    horario: bool,
) -> Result<Laco, String> {
    let mut erro = String::new();
    for r in [raio, raio - RECUO_DA_PAREDE_MM] {
        let mut partes = caminhos_do_deslocamento(desenho, if por_fora { -r } else { r }, horario);
        let caminho = match (partes.pop(), partes.is_empty()) {
            (Some(unico), true) => unico,
            (Some(_), false) => {
                erro = "o caminho da fresa se parte em mais de uma parte (gargalo)".to_owned();
                continue;
            }
            (None, _) => {
                erro = "o desenho não tem caminho para a fresa".to_owned();
                continue;
            }
        };
        match conferir_caminho(desenho, &caminho, raio, por_fora) {
            Ok(()) => return Ok(caminho),
            Err(e) => erro = e,
        }
    }
    Err(erro)
}

/// Desvio (mm) aceito entre o caminho e o desenho nas travas contra erro da biblioteca de
/// deslocamento: a parede pode recuar 10 µm (`RECUO_DA_PAREDE_MM`), mais o arredondamento.
pub(crate) const DESVIO_DO_CAMINHO_MM: f64 = 0.02;

/// Trava do caminho de contorno, sem usar a biblioteca que o calculou: todo ponto dele está a um
/// `raio` do `desenho` (segmentos retos), do lado certo (`por_fora` ou por dentro), e nenhum ponto do
/// desenho fica a mais de três raios dele (a ponta do canto mais agudo aceito fica a dois raios da
/// fresa). Senão a fresa cortaria a peça ou pularia um trecho.
fn conferir_caminho(
    desenho: &Polyline<f64>,
    caminho: &Laco,
    raio: f64,
    por_fora: bool,
) -> Result<(), String> {
    const PASSO_MM: f64 = 1.0;
    let retas = segmentos_retos(desenho);
    let erro = || Err("o caminho calculado não acompanha o desenho".to_owned());
    for t in &caminho.trechos {
        let l = t.comprimento();
        let n = (l / PASSO_MM).ceil().max(2.0) as usize;
        for k in 0..n {
            let p = t.ponto(l * k as f64 / n as f64);
            if (distancia_a_retas(p, &retas) - raio).abs() > DESVIO_DO_CAMINHO_MM
                || dentro(p, &retas) == por_fora
            {
                return erro();
            }
        }
    }
    for &(a, b) in &retas {
        let n = ((b.0 - a.0).hypot(b.1 - a.1) / PASSO_MM).ceil().max(1.0) as usize;
        for k in 0..n {
            let t = k as f64 / n as f64;
            let p = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            if caminho.distancia(p) > 3.0 * raio + DESVIO_DO_CAMINHO_MM {
                return erro();
            }
        }
    }
    Ok(())
}

/// Os trechos retos do desenho (pares de pontas, em mm).
pub(crate) fn segmentos_retos(desenho: &Polyline<f64>) -> Vec<(Ponto, Ponto)> {
    let v = &desenho.vertex_data;
    let n = v.len();
    (0..n)
        .map(|i| ((v[i].x, v[i].y), (v[(i + 1) % n].x, v[(i + 1) % n].y)))
        .collect()
}

/// Distância de um ponto ao trecho reto mais próximo.
pub(crate) fn distancia_a_retas(p: Ponto, retas: &[(Ponto, Ponto)]) -> f64 {
    retas
        .iter()
        .map(|&(a, b)| distancia_ao_segmento(p, a, b))
        .fold(f64::MAX, f64::min)
}

fn distancia_ao_segmento(p: Ponto, a: Ponto, b: Ponto) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let c2 = dx * dx + dy * dy;
    let t = if c2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / c2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

/// Se o ponto está dentro da área fechada pelos trechos retos (regra par-ímpar).
pub(crate) fn dentro(p: Ponto, retas: &[(Ponto, Ponto)]) -> bool {
    retas
        .iter()
        .filter(|(a, b)| {
            (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0)
        })
        .count()
        % 2
        == 1
}

impl Laco {
    /// O começo e o meio de cada trecho.
    pub(crate) fn pontos_de_prova(&self) -> impl Iterator<Item = Ponto> + '_ {
        self.trechos
            .iter()
            .flat_map(|t| [t.ponto(0.0), t.ponto(t.comprimento() / 2.0)])
    }

    /// Distância exata (mm) de `p` ao laço.
    pub(crate) fn distancia(&self, p: Ponto) -> f64 {
        self.trechos
            .iter()
            .map(|t| t.distancia(p))
            .fold(f64::MAX, f64::min)
    }
}

impl Trecho {
    fn distancia(&self, p: Ponto) -> f64 {
        match *self {
            Trecho::Reta { a, b, .. } => distancia_ao_segmento(p, a, b),
            Trecho::Arco {
                centro,
                raio,
                horario,
                ang_a,
                comprimento,
            } => {
                let sinal = if horario { -1.0 } else { 1.0 };
                let (dx, dy) = (p.0 - centro.0, p.1 - centro.1);
                let giro = (sinal * (dy.atan2(dx) - ang_a)).rem_euclid(std::f64::consts::TAU);
                if giro * raio <= comprimento {
                    (dx.hypot(dy) - raio).abs()
                } else {
                    let ate = |q: Ponto| (p.0 - q.0).hypot(p.1 - q.1);
                    ate(self.ponto(0.0)).min(ate(self.ponto(comprimento)))
                }
            }
        }
    }
}

/// Caminho da fresa para a polilinha deslocada `deslocamento` mm: negativo sai para fora de uma
/// polilinha anti-horária (é o contorno da peça), positivo entra (é o miolo de um recorte). É a
/// maior das partes que sai; `None` se nenhuma sai (é o `FB021`).
#[cfg(test)]
pub(crate) fn caminho_de_offset(
    pl: &Polyline<f64>,
    deslocamento: f64,
    horario: bool,
) -> Option<Laco> {
    // O deslocamento só vale num anti-horário (positivo entra, negativo sai): a polilinha de uma
    // booleana pode vir no sentido horário, então normaliza antes.
    let mut ccw = pl.clone();
    if ccw.orientation() == PlineOrientation::Clockwise {
        ccw.invert_direction_mut();
    }
    let mut melhor: Option<(f64, Polyline<f64>)> = None;
    for s in deslocar(&ccw, deslocamento) {
        let area = s.area().abs();
        if melhor.as_ref().is_none_or(|(a, _)| area > *a) {
            melhor = Some((area, s));
        }
    }
    let (_, caminho) = melhor?;
    laco_de(caminho, horario)
}

/// Todos os caminhos (um laço por parte) da polilinha deslocada `deslocamento` mm, no sentido
/// pedido. Vazio se o deslocamento não deixa nada.
pub(crate) fn caminhos_do_deslocamento(
    pl: &Polyline<f64>,
    deslocamento: f64,
    horario: bool,
) -> Vec<Laco> {
    let mut ccw = pl.clone();
    if ccw.orientation() == PlineOrientation::Clockwise {
        ccw.invert_direction_mut();
    }
    deslocar(&ccw, deslocamento)
        .into_iter()
        .filter(|s| s.area().abs() > AREA_MINIMA_MM2)
        .filter_map(|s| laco_de(s, horario))
        .collect()
}

/// Caminho da fresa para o contorno externo de uma peça: o retângulo (anti-horário, em mm)
/// deslocado um raio para fora. `None` se o deslocamento não sai (ver o chamador).
#[cfg(test)]
pub(crate) fn caminho_externo(pontos: &[Ponto], raio: f64, horario: bool) -> Option<Laco> {
    caminho_de_offset(&poligono(pontos), -raio, horario)
}

/// Milímetros a partir de micrômetros.
pub(crate) fn mm(um: i64) -> f64 {
    um as f64 / 1_000.0
}

/// Micrômetros a partir de milímetros (arredondado).
pub(crate) fn um(mm: f64) -> i64 {
    (mm * 1_000.0).round() as i64
}

/// Retângulo da peça na chapa (quadro de corte levado à chapa inteira), em mm, no sentido
/// anti-horário.
pub(crate) fn retangulo_da_peca(c: &Colocada) -> Vec<Ponto> {
    let (comp, larg) = (c.quadro.comp, c.quadro.larg);
    [(0, 0), (comp, 0), (comp, larg), (0, larg)]
        .iter()
        .map(|&p| {
            let (x, y) = c.na_chapa_de_quadro(p);
            (mm(x), mm(y))
        })
        .collect()
}

/// Movimentos do laço: `percorrer` desce de `z_de` a `z_para` (mm, negativos) ao longo de `rampa`
/// milímetros e segue em `z_para` até `ate` milímetros de caminho. Devolve os movimentos e o ponto
/// em que a ferramenta para.
pub(crate) fn percorrer(
    laco: &Laco,
    z_de: f64,
    z_para: f64,
    rampa: f64,
    ate: f64,
    avanco_de_entrada: u32,
    avanco_de_corte: u32,
) -> (Vec<Movimento>, Ponto) {
    const EPS: f64 = 1e-9;
    let zde = |d: f64| {
        if rampa <= 0.0 || d >= rampa {
            z_para
        } else {
            z_de + (z_para - z_de) * d / rampa
        }
    };
    let mut movimentos = Vec::new();
    let mut fim = laco.inicio();
    let inicio_em_um = ponto_um(fim);
    let mut d = 0.0;
    let n = laco.trechos.len();
    let mut i = 0usize;
    while d < ate - EPS {
        let trecho = laco.trechos[i % n];
        let l = trecho.comprimento();
        // Pontos de quebra do trecho: o fim da rampa e o fim do caminho pedido. Se o caminho acaba
        // dentro deste trecho, para ali (não completa o trecho).
        let para_aqui = ate < d + l - EPS;
        let mut quebras = Vec::new();
        if rampa > d + EPS && rampa < d + l - EPS {
            quebras.push(rampa - d);
        }
        quebras.push(if para_aqui { ate - d } else { l });
        quebras.sort_by(f64::total_cmp);
        let mut u = 0.0;
        for uf in quebras {
            if uf <= u + EPS {
                continue;
            }
            let (z_a, z_b) = (zde(d + u), zde(d + uf));
            let avanco = if z_b < z_a - EPS {
                avanco_de_entrada
            } else {
                avanco_de_corte
            };
            let p = trecho.ponto(uf);
            let (x, y, z) = (um(p.0), um(p.1), um(z_b));
            let mov = match trecho {
                Trecho::Reta { .. } => Movimento::Corte { x, y, z, avanco },
                Trecho::Arco {
                    centro, horario, ..
                } => Movimento::Arco {
                    x,
                    y,
                    z,
                    cx: um(centro.0),
                    cy: um(centro.1),
                    horario,
                    avanco,
                },
            };
            empilhar(&mut movimentos, mov, inicio_em_um, avanco_de_entrada);
            fim = p;
            u = uf;
        }
        d += l;
        i += 1;
        if para_aqui {
            break;
        }
    }
    (movimentos, fim)
}

/// Acrescenta um movimento de `percorrer`. Um movimento que acaba onde o anterior acabou (pedaço de
/// menos de 1 µm, depois de arredondar) não vira movimento novo: funde-se no anterior, que leva a
/// altura final e, se a fusão desce, o avanço de entrada. Sem anterior, um arco que acaba onde o
/// laço começa vira corte reto parado: arco de fim igual ao início é volta inteira em G2/G3.
fn empilhar(movimentos: &mut Vec<Movimento>, mov: Movimento, inicio: P, entrada: u32) {
    let (x, y, z) = match mov {
        Movimento::Corte { x, y, z, .. } | Movimento::Arco { x, y, z, .. } => (x, y, z),
        Movimento::Rapido { .. } => {
            movimentos.push(mov);
            return;
        }
    };
    if let Some(ultimo) = movimentos.last_mut() {
        if xy_do_movimento(ultimo) == (x, y) {
            fundir_z(ultimo, z, entrada);
            return;
        }
    } else if (x, y) == inicio
        && let Movimento::Arco { avanco, .. } = mov
    {
        movimentos.push(Movimento::Corte { x, y, z, avanco });
        return;
    }
    movimentos.push(mov);
}

/// Ponto (x, y) em micrômetros de um movimento de corte.
fn xy_do_movimento(m: &Movimento) -> P {
    match *m {
        Movimento::Rapido { x, y, .. }
        | Movimento::Corte { x, y, .. }
        | Movimento::Arco { x, y, .. } => (x, y),
    }
}

/// Leva a altura `z_novo` ao movimento que ficou com o mesmo ponto final; se ele desce até lá, usa
/// o avanço de entrada.
fn fundir_z(m: &mut Movimento, z_novo: i64, entrada: u32) {
    if let Movimento::Corte { z, avanco, .. } | Movimento::Arco { z, avanco, .. } = m {
        if z_novo < *z {
            *avanco = entrada;
        }
        *z = z_novo;
    }
}

/// Quantas voltas o laço precisa para a rampa: pelo menos uma, e cobre a rampa inteira.
pub(crate) fn distancia_da_volta(laco: &Laco, rampa: f64) -> f64 {
    let voltas = if rampa > 0.0 {
        (rampa / laco.perimetro).ceil().max(1.0)
    } else {
        1.0
    };
    laco.perimetro * voltas
}

/// Passadas de um laço, de `de_um` até `ate_um` (micrômetros de profundidade, positivos), em `n`
/// passadas iguais. Cada passada desce pela rampa e fecha a volta; no fim repete a rampa no fundo.
/// Começa e termina na altura segura (ver `operacao`).
pub(crate) fn passadas_do_laco(
    laco: &Laco,
    de_um: i64,
    ate_um: i64,
    passadas: i64,
    rampa_mm: f64,
    avanco_de_entrada: u32,
    avanco_de_corte: u32,
) -> (Vec<Movimento>, Ponto) {
    let ate_volta = distancia_da_volta(laco, rampa_mm);
    let mut movimentos = Vec::new();
    let mut z_de = -mm(de_um);
    let mut fim = laco.inicio();
    for k in 1..=passadas {
        let z_para = -mm(de_um + (ate_um - de_um) * k / passadas);
        let (m, f) = percorrer(
            laco,
            z_de,
            z_para,
            rampa_mm,
            ate_volta,
            avanco_de_entrada,
            avanco_de_corte,
        );
        movimentos.extend(m);
        fim = f;
        z_de = z_para;
    }
    if rampa_mm > 0.0 {
        // Fundo da rampa: o trecho da rampa é percorrido de novo, na profundidade final.
        let (m, f) = percorrer(
            laco,
            z_de,
            z_de,
            rampa_mm,
            rampa_mm,
            avanco_de_corte,
            avanco_de_corte,
        );
        movimentos.extend(m);
        fim = f;
    }
    (movimentos, fim)
}

/// Converte um ponto de milímetros para micrômetros da chapa.
pub(crate) fn ponto_um(p: Ponto) -> P {
    (um(p.0), um(p.1))
}

/// Operação de contorno (ou de soltar a pele): a fresa `ferramenta` desce de `de` a `ate`
/// micrômetros de profundidade em passadas iguais, sobre o laço, e sobe à altura segura no fim.
pub(crate) fn operacao(
    ctx: &super::Ctx,
    tipo: super::TipoDeOperacao,
    ferramenta: &crate::maquina::Ferramenta,
    peca: &str,
    laco: &Laco,
    de: i64,
    ate: i64,
) -> super::Operacao {
    let n = super::furo::passadas(
        ate - de,
        i64::from(ferramenta.profundidade_por_passada.um()),
    );
    let rampa = mm(i64::from(ctx.corte.comprimento_da_rampa.um()));
    let entrada = ferramenta.avanco_de_entrada;
    let corte = ferramenta.avanco_de_corte;
    let (ini_x, ini_y) = ponto_um(laco.inicio());
    let mut movimentos = vec![
        Movimento::Rapido {
            x: ini_x,
            y: ini_y,
            z: ctx.altura_segura,
        },
        Movimento::Corte {
            x: ini_x,
            y: ini_y,
            z: -de,
            avanco: entrada,
        },
    ];
    let (m, fim) = passadas_do_laco(laco, de, ate, n, rampa, entrada, corte);
    movimentos.extend(m);
    let (fx, fy) = ponto_um(fim);
    movimentos.push(Movimento::Rapido {
        x: fx,
        y: fy,
        z: ctx.altura_segura,
    });
    super::Operacao {
        tipo,
        ferramenta: ferramenta.posicao,
        peca: peca.to_owned(),
        movimentos,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn retangulo(comp: f64, larg: f64) -> Vec<Ponto> {
        vec![(0.0, 0.0), (comp, 0.0), (comp, larg), (0.0, larg)]
    }

    /// Caixa (x0, y0, x1, y1) dos pontos do caminho (início e fim de cada trecho).
    fn caixa(laco: &Laco) -> (f64, f64, f64, f64) {
        let mut c = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for t in &laco.trechos {
            for s in [0.0, t.comprimento()] {
                let p = t.ponto(s);
                c = (c.0.min(p.0), c.1.min(p.1), c.2.max(p.0), c.3.max(p.1));
            }
        }
        c
    }

    /// Área com sinal do laço (positiva = anti-horário), por amostragem dos trechos.
    fn area_assinada(laco: &Laco) -> f64 {
        let mut pontos = Vec::new();
        for t in &laco.trechos {
            for k in 0..=20 {
                pontos.push(t.ponto(t.comprimento() * f64::from(k) / 20.0));
            }
        }
        let n = pontos.len();
        (0..n)
            .map(|i| {
                let (a, b) = (pontos[i], pontos[(i + 1) % n]);
                (a.0 * b.1 - b.0 * a.1) / 2.0
            })
            .sum()
    }

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn zs(movs: &[Movimento]) -> Vec<i64> {
        movs.iter()
            .filter_map(|m| match *m {
                Movimento::Corte { z, .. } | Movimento::Arco { z, .. } => Some(z),
                Movimento::Rapido { .. } => None,
            })
            .collect()
    }

    #[test]
    fn centro_anda_um_raio_para_fora_da_peca() {
        // Peça de 560 com fresa de 6: o centro anda de -3 a 563 em x (e de -3 a 403 em y).
        let laco = caminho_externo(&retangulo(560.0, 400.0), 3.0, false).expect("caminho");
        let (x0, y0, x1, y1) = caixa(&laco);
        assert!(perto(x0, -3.0) && perto(x1, 563.0), "x: {x0} a {x1}");
        assert!(perto(y0, -3.0) && perto(y1, 403.0), "y: {y0} a {y1}");
    }

    #[test]
    fn volta_sai_no_sentido_pedido() {
        let horario = caminho_externo(&retangulo(100.0, 50.0), 2.0, true).expect("horário");
        let anti = caminho_externo(&retangulo(100.0, 50.0), 2.0, false).expect("anti-horário");
        assert!(area_assinada(&horario) < 0.0, "horário tem área negativa");
        assert!(area_assinada(&anti) > 0.0, "anti-horário tem área positiva");
    }

    #[test]
    fn partida_fica_no_meio_do_reto_mais_longo() {
        let laco = caminho_externo(&retangulo(560.0, 400.0), 3.0, false).expect("caminho");
        let (x, y) = laco.inicio();
        assert!(perto(x, 280.0), "x = {x}");
        assert!(perto(y, -3.0) || perto(y, 403.0), "y = {y}");
    }

    #[test]
    fn rampa_desce_a_passada_no_fim_dela_e_a_volta_fecha_no_inicio() {
        // Retângulo 100 x 50 sem raio: o primeiro reto (meio da base até o canto) tem 50 mm.
        let laco = caminho_externo(&retangulo(100.0, 50.0), 0.0, false).expect("caminho");
        let (movs, fim) = percorrer(&laco, 0.0, -5.0, 20.0, laco.perimetro, 3_000, 6_000);
        let z = zs(&movs);
        // A rampa de 20 mm termina em -5 mm com avanço de entrada; o resto do trecho, em corte.
        assert_eq!(z[0], -5_000);
        assert!(matches!(movs[0], Movimento::Corte { avanco: 3_000, .. }));
        assert!(matches!(movs[1], Movimento::Corte { avanco: 6_000, .. }));
        assert_eq!(z[1], -5_000);
        let (ix, iy) = laco.inicio();
        assert!(perto(fim.0, ix) && perto(fim.1, iy), "fim {fim:?}");
    }

    #[test]
    fn rampa_mais_longa_que_a_volta_da_mais_de_uma_volta() {
        // Volta de 40 mm com rampa de 100 mm: a rampa dá 3 voltas (a hélice), e o z desce sempre.
        let laco = caminho_externo(&retangulo(10.0, 10.0), 0.0, false).expect("caminho");
        assert!(perto(laco.perimetro, 40.0));
        let (movs, fim) = percorrer(&laco, 0.0, -5.0, 100.0, 120.0, 3_000, 6_000);
        let z = zs(&movs);
        assert_eq!(*z.last().expect("há movimentos"), -5_000);
        assert!(z.windows(2).all(|w| w[1] <= w[0]), "o z nunca sobe: {z:?}");
        let (ix, iy) = laco.inicio();
        assert!(perto(fim.0, ix) && perto(fim.1, iy));
    }

    #[test]
    fn alivio_nao_mexe_no_canto_de_menos_de_60_graus_e_alivia_o_de_60() {
        // R8: canto de ângulo interno abaixo de 60 graus não recebe alívio. A volta da fresa até o
        // vértice comeria a parede (um V de 20 por 60 com fresa de 6 comia 2,45 mm de cada lado). O de
        // 60 graus exatos recebe. Mede-se no ápice de um triângulo: alívio ali = um trecho a mais.
        let raio = 3.0;
        for (angulo, aliviado) in [(40.0_f64, false), (60.0, true)] {
            let m = (angulo / 2.0).to_radians();
            let l = 100.0;
            let triangulo = vec![
                (0.0, 0.0),
                (l * m.cos(), l * m.sin()),
                (l * m.cos(), -l * m.sin()),
            ];
            let caminho = caminho_de_offset(&poligono(&triangulo), raio, false)
                .expect("o caminho do triângulo");
            let apice = (raio / m.sin(), 0.0);
            let com = com_alivio_de_canto(&caminho, raio, raio, &triangulo);
            let no_apice = com
                .trechos
                .iter()
                .filter(|t| {
                    matches!(t, Trecho::Reta { a, .. } if (a.0 - apice.0).hypot(a.1 - apice.1) < 1e-6)
                })
                .count();
            assert_eq!(
                no_apice,
                if aliviado { 2 } else { 1 },
                "canto de {angulo} graus"
            );
        }
    }
}
