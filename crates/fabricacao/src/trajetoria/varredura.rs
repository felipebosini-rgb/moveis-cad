//! Varredura de área: rebaixo, rasgo e miolo pequeno de recorte. A fresa corta a área inteira em
//! voltas deslocadas para dentro: a primeira volta é a mais interna, e a última (com a fresa
//! encostada na parede) acaba a parede. Cada passada desce do topo da passada à profundidade dela.
//!
//! Entre voltas, a ligação é reta no fundo quando vai até o ponto mais próximo da volta seguinte
//! e tem até dois passos de comprimento; senão a fresa sobe à altura segura e entra de novo.
//!
//! Área aberta na borda da peça: a aresta que está sobre a borda é estendida um raio para fora,
//! para a fresa cortar a ponta inteira (sem isso sobram os cantos arredondados). Por isso raio
//! maior que o espaço entre peças é erro (`FB021`): a fresa atingiria a vizinha.
//!
//! Largura igual à da fresa: a área não tem interior para voltas. A parede vai 10 µm para dentro,
//! e as duas paredes deixam uma volta só, pelo meio do rasgo, que corta a largura toda.
//!
//! O que a fresa não alcança (`FB021`): mede-se o que sobra da área pedida depois da abertura (erosão
//! e dilatação pelo raio), ou, no contorno, o que o fechamento acrescenta à linha da peça. Cada região
//! que sobra é classificada: só é canto aceito (vivo, chanfrado ou arredondado menor que a fresa) se é
//! limitada por UM arco da fresa, com ela encostada em ao menos um lado e a ponta perto (ver
//! `classificar`). Gargalo, bico e fenda são recusados. A faixa inventada fora da peça (a extensão na borda) não conta.

use super::contorno::{self, AREA_MINIMA_MM2, Laco, Ponto, mm, percorrer, um};
use super::{Ctx, ErroTrajetoria, Movimento, Operacao, TipoDeOperacao, recorte};
use crate::maquina::Ferramenta;
use cavalier_contours::polyline::{
    BooleanOp, PlineOrientation, PlineSource, PlineSourceMut, Polyline, seg_arc_radius_and_center,
};

/// Quanto a parede pode recuar (mm) para a volta caber numa área da largura da fresa: 10 µm.
pub(crate) const TOLERANCIA_MM: f64 = contorno::RECUO_DA_PAREDE_MM;

/// Desvio (mm) para um trecho reto do que sobra ser do desenho: o erro numérico das booleanas.
const TOLERANCIA_DESENHO_MM: f64 = 0.001;

/// Desvio (mm) do raio de um arco para ele ser o arco da fresa.
const TOLERANCIA_RAIO_MM: f64 = 0.001;

/// Ângulo (graus) de tangência entre o arco da fresa e o desenho nas duas pontas. Dez graus, por
/// causa de curva feita em segmentos: a corda de um arco do desenho não é tangente de forma exata.
const TOLERANCIA_TANGENCIA_GRAUS: f64 = 10.0;

/// Quão longe da fresa (em raios) pode ficar a ponta de um canto vivo: o canto de ângulo interno `t`
/// deixa a ponta a `r / sen(t/2) − r`, que chega a dois raios perto de 39 graus.
const ALCANCE_DO_CANTO_VIVO: f64 = 2.0;

/// O mesmo para os outros cantos (arredondado, chanfrado ou de lado mais curto que o raio). O canto
/// de 90 graus vivo deixa 0,41 raio, e arredondar ou chanfrar só diminui isso: mais que meio raio é
/// um bico ou topo estreito, que uma fresa menor faz.
const ALCANCE_DO_CANTO_CURTO: f64 = 0.5;

/// Limite de voltas, por segurança: uma área maior que isso não é de peça.
const VOLTAS_MAXIMAS: usize = 100_000;

/// Passo entre voltas, em mm: o percentual do cadastro sobre o diâmetro da fresa.
pub(crate) fn passo(ctx: &Ctx, f: &Ferramenta) -> f64 {
    mm(i64::from(f.diametro.um())) * f64::from(ctx.corte.passo_lateral) / 100.0
}

/// Voltas de uma área (mm), de dentro para fora. A parede fica a `raio` da borda da área; se nem
/// uma volta cabe assim e a área tem a largura da fresa, a parede vai `TOLERANCIA_MM` para dentro.
/// Com `alivio`, a parede ganha o alívio de canto. Vazio se a área não tem interior para a fresa; erro
/// se as voltas não cobrem a área (`conferir_voltas`).
pub(crate) fn voltas(
    area: &Polyline<f64>,
    raio: f64,
    passo: f64,
    horario: bool,
    alivio: Option<&[Ponto]>,
) -> Result<Vec<Laco>, String> {
    let mut erro = None;
    for parede in [raio, raio - TOLERANCIA_MM] {
        let mut por_nivel = niveis(area, parede, passo, horario);
        if por_nivel.is_empty() {
            continue;
        }
        descarta_aneis_cobertos(&mut por_nivel, raio);
        if let Err(e) = conferir_voltas(area, &por_nivel, parede, passo, raio) {
            erro = Some(e);
            continue;
        }
        if let Some(reais) = alivio {
            for laco in &mut por_nivel[0] {
                *laco = contorno::com_alivio_de_canto(laco, parede, raio, reais);
            }
        }
        return Ok(por_nivel.into_iter().rev().flatten().collect());
    }
    erro.map_or(Ok(Vec::new()), Err)
}

/// Trava das voltas, sem usar a biblioteca que as calculou: a volta que falta deixaria o meio da área em
/// pé. Um ponto a `δ` da borda da área (`δ ≥ parede`) fica entre a volta `k = (δ − parede) / passo` e a
/// seguinte, e o caminho mais curto dele até a borda cruza a volta `k`: a distância até ela é menor que
/// um passo, que é no máximo o raio (`passo_lateral` até 50%). Prova pontos numa grade de meio raio,
/// mais aberta nas áreas grandes: uma ilha menor que a grade escapa (vista em 1 de cada 4.000 rebaixos
/// sorteados, a até 0,73 mm da fresa). Pelo lado de fora, as pontas e o meio de cada trecho da volta `k`
/// têm de estar a `parede + k · passo` da borda, dentro da área.
fn conferir_voltas(
    area: &Polyline<f64>,
    por_nivel: &[Vec<Laco>],
    parede: f64,
    passo: f64,
    raio: f64,
) -> Result<(), String> {
    const PONTOS_MAXIMOS: f64 = 100_000.0;
    let retas = contorno::segmentos_retos(area);
    for (k, laco) in por_nivel
        .iter()
        .enumerate()
        .flat_map(|(k, n)| n.iter().map(move |l| (k, l)))
    {
        let fundo = parede + k as f64 * passo;
        if laco.pontos_de_prova().any(|p| {
            (contorno::distancia_a_retas(p, &retas) - fundo).abs() > contorno::DESVIO_DO_CAMINHO_MM
                || !contorno::dentro(p, &retas)
        }) {
            return Err("as voltas calculadas não acompanham o desenho".to_owned());
        }
    }
    let pontos: Vec<Ponto> = retas.iter().map(|r| r.0).collect();
    let (x0, y0, x1, y1) = caixa(&pontos);
    let grade = (raio / 2.0).max(((x1 - x0) * (y1 - y0) / PONTOS_MAXIMOS).sqrt());
    let (nx, ny) = (
        ((x1 - x0) / grade).ceil() as usize,
        ((y1 - y0) / grade).ceil() as usize,
    );
    for i in 0..nx {
        for j in 0..ny {
            let p = (x0 + (i as f64 + 0.5) * grade, y0 + (j as f64 + 0.5) * grade);
            let fundo = contorno::distancia_a_retas(p, &retas) - parede;
            if fundo < 0.0 || !contorno::dentro(p, &retas) {
                continue;
            }
            let k = ((fundo / passo) as usize).min(por_nivel.len() - 1);
            let perto = por_nivel[k]
                .iter()
                .map(|l| l.distancia(p))
                .fold(f64::MAX, f64::min);
            if perto > raio + contorno::DESVIO_DO_CAMINHO_MM {
                return Err("as voltas calculadas não cobrem a área toda".to_owned());
            }
        }
    }
    Ok(())
}

/// Tira os anéis internos que a volta de fora já cobre. Um anel está coberto quando o centro dele
/// está a menos de `raio − R − folga` de uma volta do nível de fora (R: o maior vértice ao centro),
/// pela desigualdade triangular todo o interior do anel fica a menos de `raio`. Num anel minúsculo
/// isso era um mergulho disfarçado, com a rampa dando centenas de voltas (M3). O nível mais de fora
/// nunca sai.
fn descarta_aneis_cobertos(por_nivel: &mut Vec<Vec<Laco>>, raio: f64) {
    const FOLGA_MM: f64 = 0.05;
    loop {
        let n = por_nivel.len();
        if n < 2 {
            break;
        }
        let externo = &por_nivel[n - 2];
        let coberto = por_nivel[n - 1].iter().all(|anel| {
            let mut pontos = contorno::pontos_de_amostra(anel);
            let Some(centro) = pontos.pop() else {
                return false;
            };
            let maior = pontos
                .iter()
                .map(|v| (v.0 - centro.0).hypot(v.1 - centro.1))
                .fold(0.0, f64::max);
            let perto = externo
                .iter()
                .map(|volta| contorno::distancia_ao_laco(volta, centro, raio / 40.0))
                .fold(f64::MAX, f64::min);
            perto + maior + FOLGA_MM <= raio
        });
        if !coberto {
            break;
        }
        por_nivel.pop();
    }
}

/// A polilinha no sentido anti-horário (o deslocamento só vale nele).
fn anti_horario(pl: &Polyline<f64>) -> Polyline<f64> {
    let mut ccw = pl.clone();
    if ccw.orientation() == PlineOrientation::Clockwise {
        ccw.invert_direction_mut();
    }
    ccw
}

/// As linhas deslocadas de `pl` (anti-horária) por `d` (positivo para dentro), sem restos minúsculos.
fn deslocadas(pl: &Polyline<f64>, d: f64) -> Vec<Polyline<f64>> {
    contorno::deslocar(pl, d)
        .into_iter()
        .filter(|s| s.area().abs() > AREA_MINIMA_MM2)
        .map(|s| anti_horario(&s))
        .collect()
}

/// O que a fresa alcança dentro de `ccw` (anti-horária): a erosão pelo raio (o centro da fresa fica a
/// um raio da parede; as voltas são essa erosão) seguida da dilatação pelo raio. Numa área do tamanho
/// exato da fresa a erosão some; aí a parede recua `TOLERANCIA_MM`, como nas voltas.
fn alcance(ccw: &Polyline<f64>, raio: f64) -> Vec<Polyline<f64>> {
    let centros = [raio, raio - TOLERANCIA_MM]
        .into_iter()
        .map(|parede| deslocadas(ccw, parede))
        .find(|c| !c.is_empty())
        .unwrap_or_default();
    centros.iter().flat_map(|c| deslocadas(c, -raio)).collect()
}

/// Fechamento de `ccw` pela fresa: a dilatação pelo raio, erodida pelo raio. O que ele acrescenta
/// sobre a linha da peça é o que a fresa não alcança por fora (canto reentrante da linha).
fn fechamento(ccw: &Polyline<f64>, raio: f64) -> Vec<Polyline<f64>> {
    deslocadas(ccw, -raio)
        .iter()
        .flat_map(|c| deslocadas(c, raio))
        .collect()
}

/// A união das formas, em polilinhas: funde as que se sobrepõem até não sobrar par sobreposto (a
/// erosão pode separar a área em partes cujas dilatações se cruzam).
fn uniao_de_formas(mut formas: Vec<Polyline<f64>>) -> Vec<Polyline<f64>> {
    let mut trocou = true;
    while trocou {
        trocou = false;
        'pares: for i in 0..formas.len() {
            for j in (i + 1)..formas.len() {
                let u = formas[i].boolean(&formas[j], BooleanOp::Or);
                if u.pos_plines.len() == 1 && u.neg_plines.is_empty() {
                    formas[i] = anti_horario(&u.pos_plines[0].pline);
                    formas.swap_remove(j);
                    trocou = true;
                    break 'pares;
                }
            }
        }
    }
    formas
}

/// As regiões de `x` que ficam fora da união de `y` (`x` menos `y`). Região com furo não tem
/// classificação: a conta recusa.
fn sobra(x: Vec<Polyline<f64>>, y: &[Polyline<f64>]) -> Result<Vec<Polyline<f64>>, String> {
    let mut restos = x;
    for f in y {
        let mut proximos = Vec::new();
        for r in &restos {
            let d = r.boolean(f, BooleanOp::Not);
            if !d.neg_plines.is_empty() {
                return Err("o que sobra tem um furo".to_owned());
            }
            proximos.extend(
                d.pos_plines
                    .into_iter()
                    .map(|p| p.pline)
                    .filter(|p| p.area().abs() > AREA_MINIMA_MM2),
            );
        }
        restos = proximos;
    }
    Ok(restos)
}

/// Área (mm²) que a fresa redonda não alcança nos cantos convexos de `pl` (anti-horário): cada canto
/// de giro `d` (radianos) deixa `r²·(tan(d/2) − d/2)`, que é o canto de ângulo interno `π − d`. Só a
/// prova do quadrado a usa: o desenho é classificado região a região (ver `conferir_abertura`).
#[cfg(test)]
fn area_dos_cantos(pl: &Polyline<f64>, raio: f64) -> f64 {
    let v: Vec<Ponto> = pl.vertex_data.iter().map(|p| (p.x, p.y)).collect();
    let n = v.len();
    (0..n)
        .map(|i| {
            let (p, c, q) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            let (ax, ay) = (c.0 - p.0, c.1 - p.1);
            let (bx, by) = (q.0 - c.0, q.1 - c.1);
            let giro = (ax * by - ay * bx).atan2(ax * bx + ay * by);
            if giro > 0.0 {
                raio * raio * ((giro / 2.0).tan() - giro / 2.0)
            } else {
                0.0
            }
        })
        .sum()
}

/// Os anéis de cada nível (parede mais `k` passos), da parede para dentro.
fn niveis(area: &Polyline<f64>, parede: f64, passo: f64, horario: bool) -> Vec<Vec<Laco>> {
    let mut por_nivel: Vec<Vec<Laco>> = Vec::new();
    for k in 0..VOLTAS_MAXIMAS {
        let anel = contorno::caminhos_do_deslocamento(area, parede + k as f64 * passo, horario);
        if anel.is_empty() {
            break;
        }
        por_nivel.push(anel);
    }
    por_nivel
}

/// Movimentos da varredura: `n` passadas iguais, de cima para baixo, até `prof` (µm). Cada passada
/// percorre as voltas de dentro para fora. A primeira volta desce pela rampa; as demais ficam na
/// profundidade da passada. Começa e termina na altura segura.
pub(crate) fn movimentos(ctx: &Ctx, f: &Ferramenta, voltas: &[Laco], prof: i64) -> Vec<Movimento> {
    let passo = passo(ctx, f);
    let rampa = mm(i64::from(ctx.corte.comprimento_da_rampa.um()));
    let topo = ctx.altura_segura;
    let (entrada, corte) = (f.avanco_de_entrada, f.avanco_de_corte);
    let n = super::furo::passadas(prof, i64::from(f.profundidade_por_passada.um()));
    let mut m: Vec<Movimento> = Vec::new();
    let mut pos: Option<Ponto> = None;
    for k in 0..n {
        let z_de = -mm(prof * k / n);
        let z_para = -mm(prof * (k + 1) / n);
        for (i, laco) in voltas.iter().enumerate() {
            if i == 0 {
                let ini = laco.inicio();
                if let Some(p) = pos {
                    m.push(Movimento::Rapido {
                        x: um(p.0),
                        y: um(p.1),
                        z: topo,
                    });
                }
                m.push(Movimento::Rapido {
                    x: um(ini.0),
                    y: um(ini.1),
                    z: topo,
                });
                m.push(Movimento::Corte {
                    x: um(ini.0),
                    y: um(ini.1),
                    z: um(z_de),
                    avanco: entrada,
                });
                let (mv, fim) = percorrer(
                    laco,
                    z_de,
                    z_para,
                    rampa,
                    contorno::distancia_da_volta(laco, rampa),
                    entrada,
                    corte,
                );
                m.extend(mv);
                pos = Some(fim);
            } else {
                let p = pos.unwrap_or_else(|| laco.inicio());
                let (ti, s, d) = laco.mais_proximo(p, passo / 4.0);
                let girado = laco.comecando_em(ti, s);
                let q = girado.inicio();
                if d <= 2.0 * passo {
                    m.push(Movimento::Corte {
                        x: um(q.0),
                        y: um(q.1),
                        z: um(z_para),
                        avanco: corte,
                    });
                    let (mv, fim) =
                        percorrer(&girado, z_para, z_para, 0.0, girado.perimetro, corte, corte);
                    m.extend(mv);
                    pos = Some(fim);
                } else {
                    // Braço longe: a fresa sobe, vai ao começo da volta e reentra pela rampa sobre
                    // ela (uma volta inteira), e não mergulha reto em material cheio (I5).
                    m.push(Movimento::Rapido {
                        x: um(p.0),
                        y: um(p.1),
                        z: topo,
                    });
                    m.push(Movimento::Rapido {
                        x: um(q.0),
                        y: um(q.1),
                        z: topo,
                    });
                    // Desce reto até o topo da passada (`z_de`, material já tirado ali pela passada
                    // anterior, ou a própria chapa na primeira) e só então começa a rampa (R2). Assim a
                    // rampa tem o comprimento do cadastro dentro do material, e não no ar.
                    if z_de < mm(topo) {
                        m.push(Movimento::Corte {
                            x: um(q.0),
                            y: um(q.1),
                            z: um(z_de),
                            avanco: entrada,
                        });
                    }
                    let rampa_de_entrada = if rampa > 0.0 { rampa } else { girado.perimetro };
                    let (mv, _) = percorrer(
                        &girado,
                        z_de,
                        z_para,
                        rampa_de_entrada,
                        contorno::distancia_da_volta(&girado, rampa_de_entrada),
                        entrada,
                        corte,
                    );
                    m.extend(mv);
                    // O começo da volta, onde a rampa ainda não chegou ao fundo, é repetido no fundo.
                    let (mv, fim) = percorrer(
                        &girado,
                        z_para,
                        z_para,
                        0.0,
                        rampa_de_entrada.min(girado.perimetro),
                        corte,
                        corte,
                    );
                    m.extend(mv);
                    pos = Some(fim);
                }
            }
        }
    }
    // A rampa de cada passada só chega ao fundo no fim dela: a primeira volta é percorrida de novo
    // na profundidade final, para o trecho da rampa não ficar raso.
    if let (Some(laco), true) = (voltas.first(), rampa > 0.0) {
        let z_fundo = -mm(prof);
        let ini = laco.inicio();
        if let Some(p) = pos {
            m.push(Movimento::Rapido {
                x: um(p.0),
                y: um(p.1),
                z: topo,
            });
        }
        m.push(Movimento::Rapido {
            x: um(ini.0),
            y: um(ini.1),
            z: topo,
        });
        m.push(Movimento::Corte {
            x: um(ini.0),
            y: um(ini.1),
            z: um(z_fundo),
            avanco: entrada,
        });
        let (mv, fim) = percorrer(
            laco,
            z_fundo,
            z_fundo,
            rampa,
            contorno::distancia_da_volta(laco, rampa),
            corte,
            corte,
        );
        m.extend(mv);
        pos = Some(fim);
    }
    if let Some(p) = pos {
        m.push(Movimento::Rapido {
            x: um(p.0),
            y: um(p.1),
            z: topo,
        });
    }
    m
}

/// A direção para fora da borda se a aresta `a`-`b` está sobre um lado do retângulo `borda`
/// (mm); `None` se não está.
fn para_fora_da_borda(a: Ponto, b: Ponto, borda: (f64, f64, f64, f64)) -> Option<(f64, f64)> {
    const EPS: f64 = 1e-6;
    let (x0, y0, x1, y1) = borda;
    if (a.0 - b.0).abs() < EPS {
        if (a.0 - x0).abs() < EPS {
            return Some((-1.0, 0.0));
        }
        if (a.0 - x1).abs() < EPS {
            return Some((1.0, 0.0));
        }
    } else if (a.1 - b.1).abs() < EPS {
        if (a.1 - y0).abs() < EPS {
            return Some((0.0, -1.0));
        }
        if (a.1 - y1).abs() < EPS {
            return Some((0.0, 1.0));
        }
    }
    None
}

/// Os pontos que não estão sobre a borda `retangulo` (vértices reais de uma área que não é da borda).
pub(crate) fn fora_da_borda(pontos: &[Ponto], retangulo: &[Ponto]) -> Vec<Ponto> {
    pontos
        .iter()
        .copied()
        .filter(|p| !recorte::toca_a_borda(&[*p], retangulo))
        .collect()
}

/// Caixa (x0, y0, x1, y1) de um conjunto de pontos.
fn caixa(pontos: &[Ponto]) -> (f64, f64, f64, f64) {
    pontos.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)),
    )
}

/// Estende a área (mm) um `raio` para fora em cada aresta que está sobre a borda `retangulo`.
/// `None` se a união não dá uma área só.
pub(crate) fn estender_nas_bordas(
    area: &[Ponto],
    retangulo: &[Ponto],
    raio: f64,
) -> Option<Vec<Ponto>> {
    let borda = caixa(retangulo);
    let mut atual = contorno::poligono(area);
    let n = area.len();
    for i in 0..n {
        let (a, b) = (area[i], area[(i + 1) % n]);
        let Some((ox, oy)) = para_fora_da_borda(a, b, borda) else {
            continue;
        };
        // A faixa entra 10 µm na área: aresta coincidente faz a booleana falhar.
        let entra = TOLERANCIA_MM;
        let faixa = contorno::poligono(&[
            (a.0 - ox * entra, a.1 - oy * entra),
            (b.0 - ox * entra, b.1 - oy * entra),
            (b.0 + ox * raio, b.1 + oy * raio),
            (a.0 + ox * raio, a.1 + oy * raio),
        ]);
        let uniao = atual.boolean(&faixa, BooleanOp::Or);
        if uniao.pos_plines.len() != 1 || !uniao.neg_plines.is_empty() {
            return None;
        }
        atual = uniao.pos_plines[0].pline.clone();
    }
    Some(atual.vertex_data.iter().map(|v| (v.x, v.y)).collect())
}

/// O que varrer: a área (mm, na chapa) e a peça na chapa, a profundidade (µm) e o sentido das
/// voltas (`horario`, visto de cima).
pub(crate) struct Varredura<'a> {
    pub tipo: TipoDeOperacao,
    pub peca: &'a str,
    pub area: &'a [Ponto],
    pub retangulo: &'a [Ponto],
    pub prof: i64,
    pub horario: bool,
}

/// Recusa a área que a fresa de raio `raio` não alcança (`FB021`). `pedida` é a área a varrer, já
/// estendida na borda quando toca a borda; `desenho` é a área real da peça. O que sobra é medido em
/// `desenho` (a faixa inventada fora da peça não conta) e cada região que sobra é classificada.
pub(crate) fn conferir_abertura(
    pedida: &Polyline<f64>,
    desenho: &Polyline<f64>,
    raio: f64,
) -> Result<(), String> {
    let real = anti_horario(desenho);
    let formas = alcance(&anti_horario(pedida), raio);
    sobra(vec![real.clone()], &uniao_de_formas(formas))
        .and_then(|s| classificar_sobras(&s, &real, raio))
        .map_err(|m| mensagem(raio, &m))
}

/// Recusa o contorno da peça que a fresa de raio `raio` não alcança por dentro dos cantos reentrantes
/// da linha (`FB021`). Mede a linha da peça, não o entalhe: o que o fechamento acrescenta sobre
/// `linha` é o que a fresa não alcança, e cada região é classificada como em `conferir_abertura`.
pub(crate) fn conferir_fecho(linha: &Polyline<f64>, raio: f64) -> Result<(), String> {
    let ccw = anti_horario(linha);
    let mut erro = String::new();
    // Entalhe da largura exata da fresa: o centro anda por uma linha sem área, e a parede recua
    // `TOLERANCIA_MM`, como nas voltas.
    for r in [raio, raio - TOLERANCIA_MM] {
        let formas = uniao_de_formas(fechamento(&ccw, r));
        // O fechamento contém a linha da peça; se não contém, a biblioteca errou, e a sobra não diz nada.
        let fora = sobra(vec![ccw.clone()], &formas).map_err(|m| mensagem(raio, &m))?;
        if fora.iter().map(|f| f.area().abs()).sum::<f64>()
            > contorno::DESVIO_DO_CAMINHO_MM * ccw.path_length()
        {
            erro = mensagem(raio, "não tem um caminho em volta da peça");
            continue;
        }
        return sobra(formas, std::slice::from_ref(&ccw))
            .and_then(|s| classificar_sobras(&s, &ccw, r))
            .map_err(|m| mensagem(raio, &m));
    }
    Err(erro)
}

fn mensagem(raio: f64, motivo: &str) -> String {
    format!("a fresa de {} mm {motivo}", raio * 2.0)
}

/// Um arco da fresa numa região que sobra: as pontas `a` e `b`, o centro, o raio, o sentido (`horario`)
/// e o ângulo varrido (radianos).
#[derive(Clone, Copy)]
struct Arco {
    a: Ponto,
    b: Ponto,
    centro: Ponto,
    raio: f64,
    horario: bool,
    varrido: f64,
}

/// Classifica cada região que sobra; uma recusada recusa a conta.
fn classificar_sobras(
    sobras: &[Polyline<f64>],
    desenho: &Polyline<f64>,
    raio: f64,
) -> Result<(), String> {
    for s in sobras {
        classificar(s, desenho, raio)
            .map_err(|m| format!("não alcança {:.1} mm² da área: {m}", s.area().abs()))?;
    }
    Ok(())
}

/// Uma região que sobra: canto aceito, ou o motivo da recusa. Só é canto aceito se é
/// limitada por UM arco da fresa (raio `raio`) e pelo trecho do desenho entre as duas pontas dele, com
/// a fresa encostada (tangente) em ao menos um lado, e a ponta perto do arco: `ALCANCE_DO_CANTO_VIVO`
/// num canto vivo, `ALCANCE_DO_CANTO_CURTO` nos outros. Gargalo, bico e fenda não passam.
fn classificar(regiao: &Polyline<f64>, desenho: &Polyline<f64>, raio: f64) -> Result<(), String> {
    let v = &regiao.vertex_data;
    let n = v.len();
    let retas = contorno::segmentos_retos(desenho);
    let mut arcos: Vec<Option<Arco>> = Vec::with_capacity(n);
    for i in 0..n {
        let (v1, v2) = (v[i], v[(i + 1) % n]);
        let (a, b) = ((v1.x, v1.y), (v2.x, v2.y));
        if v1.bulge == 0.0 {
            let meio = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            if contorno::distancia_a_retas(meio, &retas) > TOLERANCIA_DESENHO_MM {
                return Err("tem um trecho que não é do desenho".to_owned());
            }
            arcos.push(None);
        } else {
            let (r_arco, c) = seg_arc_radius_and_center(v1, v2);
            if (r_arco - raio).abs() > TOLERANCIA_RAIO_MM {
                return Err("tem um arco que não é o da fresa".to_owned());
            }
            arcos.push(Some(Arco {
                a,
                b,
                centro: (c.x, c.y),
                raio: r_arco,
                horario: v1.bulge < 0.0,
                varrido: 4.0 * v1.bulge.abs().atan(),
            }));
        }
    }
    let eh_arco = |i: usize| arcos[i].is_some();
    let inicios: Vec<usize> = (0..n)
        .filter(|&i| eh_arco(i) && !eh_arco((i + n - 1) % n))
        .collect();
    let [inicio] = inicios.as_slice() else {
        return Err("não é limitada por um arco só da fresa".to_owned());
    };
    let inicio = *inicio;
    let mut k = 0;
    while eh_arco((inicio + k) % n) {
        k += 1;
    }
    let da_fresa: Vec<Arco> = (0..k).filter_map(|j| arcos[(inicio + j) % n]).collect();
    let centro = da_fresa[0].centro;
    if da_fresa
        .iter()
        .any(|a| (a.centro.0 - centro.0).hypot(a.centro.1 - centro.1) > TOLERANCIA_RAIO_MM)
    {
        return Err("tem arcos com centros diferentes".to_owned());
    }
    // Tangente nas duas pontas: o desenho vizinho segue a direção do arco (até a tolerância).
    let ponto = |i: usize| (v[i % n].x, v[i % n].y);
    let antes = direcao(ponto(inicio + n - 1), ponto(inicio));
    let depois = direcao(ponto(inicio + k), ponto(inicio + k + 1));
    let primeiro = da_fresa[0];
    let ultimo = da_fresa[da_fresa.len() - 1];
    let tangentes = [
        tangente(primeiro, primeiro.a, antes),
        tangente(ultimo, ultimo.b, depois),
    ];
    if tangentes == [false, false] {
        return Err("a fresa fica apoiada em duas quinas (boca mais estreita que ela)".to_owned());
    }
    let maior = v
        .iter()
        .map(|q| {
            da_fresa
                .iter()
                .map(|a| distancia_ao_arco(a, (q.x, q.y)))
                .fold(f64::MAX, f64::min)
        })
        .fold(0.0, f64::max);
    // Canto vivo: dois lados que se encontram num vértice só, com a fresa encostada nos dois.
    let trecho: Vec<Ponto> = (inicio + k..=inicio + n).map(ponto).collect();
    let canto_vivo = tangentes == [true, true] && quinas(&trecho) == 1;
    let limite = if canto_vivo {
        ALCANCE_DO_CANTO_VIVO
    } else {
        ALCANCE_DO_CANTO_CURTO
    } * raio;
    if maior > limite + TOLERANCIA_DESENHO_MM {
        return Err(format!(
            "sobra material a {maior:.1} mm da fresa, num bico ou topo mais estreito que ela"
        ));
    }
    Ok(())
}

/// Quantas vezes o trecho `pontos` muda de direção (mais de um grau).
fn quinas(pontos: &[Ponto]) -> usize {
    let direcoes: Vec<Ponto> = pontos
        .windows(2)
        .filter_map(|w| direcao(w[0], w[1]))
        .collect();
    direcoes
        .windows(2)
        .filter(|d| (d[0].0 * d[1].1 - d[0].1 * d[1].0).abs() > 1f64.to_radians().sin())
        .count()
}

/// Direção unitária de `a` para `b` (`None` se as pontas coincidem).
fn direcao(a: Ponto, b: Ponto) -> Option<Ponto> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let c = dx.hypot(dy);
    (c > 0.0).then_some((dx / c, dy / c))
}

/// O arco é tangente ao desenho na ponta `p` se a direção `d` do desenho ali é perpendicular ao raio
/// (com a tolerância de `TOLERANCIA_TANGENCIA_GRAUS`).
fn tangente(arco: Arco, p: Ponto, d: Option<Ponto>) -> bool {
    let Some((dx, dy)) = d else {
        return false;
    };
    let (ux, uy) = (
        (p.0 - arco.centro.0) / arco.raio,
        (p.1 - arco.centro.1) / arco.raio,
    );
    (ux * dx + uy * dy).abs() <= TOLERANCIA_TANGENCIA_GRAUS.to_radians().sin()
}

/// Distância de um ponto ao arco (o do círculo se o ponto está na varredura do arco; senão, à ponta
/// mais próxima).
fn distancia_ao_arco(arco: &Arco, q: Ponto) -> f64 {
    let (dx, dy) = (q.0 - arco.centro.0, q.1 - arco.centro.1);
    let angulo_q = dy.atan2(dx);
    let angulo_a = (arco.a.1 - arco.centro.1).atan2(arco.a.0 - arco.centro.0);
    let sentido = if arco.horario { -1.0 } else { 1.0 };
    let passo = (sentido * (angulo_q - angulo_a)).rem_euclid(std::f64::consts::TAU);
    if passo <= arco.varrido {
        (dx.hypot(dy) - arco.raio).abs()
    } else {
        (q.0 - arco.a.0)
            .hypot(q.1 - arco.a.1)
            .min((q.0 - arco.b.0).hypot(q.1 - arco.b.1))
    }
}

pub(crate) fn operacao(
    ctx: &Ctx,
    f: &Ferramenta,
    v: Varredura,
) -> Result<Operacao, ErroTrajetoria> {
    let peca = v.peca;
    let geometria = |motivo: String| ErroTrajetoria::Geometria {
        peca: peca.to_owned(),
        motivo,
    };
    let raio = mm(i64::from(f.diametro.um())) / 2.0;
    let toca_borda = recorte::toca_a_borda(v.area, v.retangulo);
    let espaco = mm(ctx.espaco_entre_pecas);
    if toca_borda && raio > espaco {
        return Err(geometria(format!(
            "a fresa de {} mm passa do espaço de {} mm entre peças numa ponta aberta na borda",
            raio * 2.0,
            espaco
        )));
    }
    let area = if toca_borda {
        estender_nas_bordas(v.area, v.retangulo, raio)
            .ok_or_else(|| geometria("a área não estende na borda como uma peça só".to_owned()))?
    } else {
        v.area.to_vec()
    };
    let pl = contorno::poligono(&area);
    if pl.area().abs() < AREA_MINIMA_MM2 {
        return Err(geometria(
            "a área não tem superfície para varrer".to_owned(),
        ));
    }
    conferir_abertura(&pl, &contorno::poligono(v.area), raio).map_err(|m| {
        // Na ponta inclinada sobre a borda a sobra cresce com a fresa: trocar por uma menor não ajuda.
        geometria(if toca_borda {
            format!("{m} (área aberta na borda: se ela chega inclinada à borda, fresa menor não resolve; termine o desenho em ângulo reto com a borda)")
        } else {
            m
        })
    })?;
    // Vértices reais do desenho: os da área pedida, fora da borda. Os da extensão (além da borda)
    // não são do desenho, e o alívio não vai a eles.
    let reais = fora_da_borda(v.area, v.retangulo);
    let alivio = ctx.alivio_de_canto.then_some(reais.as_slice());
    let voltas = voltas(&pl, raio, passo(ctx, f), v.horario, alivio).map_err(geometria)?;
    if voltas.is_empty() {
        return Err(geometria(format!(
            "a fresa de {} mm é maior que a área a varrer",
            raio * 2.0
        )));
    }
    Ok(Operacao {
        tipo: v.tipo,
        ferramenta: f.posicao,
        peca: peca.to_owned(),
        movimentos: movimentos(ctx, f, &voltas, v.prof),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um quadrado de 20 mm: a abertura pela fresa de raio 4 mm perde só os quatro cantos, e o que
    /// perde é a fórmula `r²·(tan(d/2) − d/2)` com d = π/2 em cada um.
    #[test]
    fn quadrado_perde_so_os_quatro_cantos_da_formula() {
        let quadrado = contorno::poligono(&[(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)]);
        let r = 4.0;
        let previsto = 4.0 * r * r * (1.0 - std::f64::consts::FRAC_PI_4);
        let perda = quadrado.area().abs()
            - uniao_de_formas(alcance(&anti_horario(&quadrado), r))
                .iter()
                .map(|f| f.area().abs())
                .sum::<f64>();
        assert!(
            (perda - previsto).abs() < 1e-3,
            "perda {perda}, previsto {previsto}"
        );
        let cantos = area_dos_cantos(&anti_horario(&quadrado), r);
        assert!((cantos - previsto).abs() < 1e-9, "cantos {cantos}");
    }
}
