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
//! Área que a fresa alcança (`FB021`): a varredura corta a abertura da área (erosão pelo raio,
//! dilatação pelo raio). A diferença para a área pedida só pode ser o canto convexo que a fresa
//! redonda deixa, pela fórmula `r²·(tan(d/2) − d/2)` (d é o giro do canto), mais a tolerância da
//! parede. Um gargalo mais estreito que a fresa fica de fora dessa conta e recusa a fresa.

use super::contorno::{self, AREA_MINIMA_MM2, Laco, Ponto, mm, percorrer, um};
use super::{Ctx, ErroTrajetoria, Movimento, Operacao, TipoDeOperacao, recorte};
use crate::maquina::Ferramenta;
use cavalier_contours::polyline::{
    BooleanOp, PlineOrientation, PlineSource, PlineSourceMut, Polyline,
};

/// Quanto a parede pode recuar (mm) para a volta caber numa área da largura da fresa: 10 µm.
pub(crate) const TOLERANCIA_MM: f64 = 0.01;

/// Folga fixa da conta de abertura, em mm²: o resíduo numérico das compensações. Medido em 1,5 mm²
/// num haltere de pescoço de 6 mm com fresa de 4 mm (a fresa passa, e o teste exige isso); um dente
/// de 5 × 7 mm (35 mm²) continua recusado.
const FOLGA_DA_ABERTURA_MM2: f64 = 2.0;

/// Limite de voltas, por segurança: uma área maior que isso não é de peça.
const VOLTAS_MAXIMAS: usize = 100_000;

/// Passo entre voltas, em mm: o percentual do cadastro sobre o diâmetro da fresa.
pub(crate) fn passo(ctx: &Ctx, f: &Ferramenta) -> f64 {
    mm(i64::from(f.diametro.um())) * f64::from(ctx.corte.passo_lateral) / 100.0
}

/// Voltas de uma área (mm), de dentro para fora. A parede fica a `raio` da borda da área; se nem
/// uma volta cabe assim e a área tem a largura da fresa, a parede vai `TOLERANCIA_MM` para dentro.
/// Com `alivio`, a parede ganha o alívio de canto. Vazio se a área não tem interior para a fresa.
pub(crate) fn voltas(
    area: &Polyline<f64>,
    raio: f64,
    passo: f64,
    horario: bool,
    alivio: Option<&[Ponto]>,
) -> Vec<Laco> {
    for parede in [raio, raio - TOLERANCIA_MM] {
        let mut por_nivel = niveis(area, parede, passo, horario);
        if por_nivel.is_empty() {
            continue;
        }
        descarta_aneis_cobertos(&mut por_nivel, raio);
        if let Some(reais) = alivio {
            for laco in &mut por_nivel[0] {
                *laco = contorno::com_alivio_de_canto(laco, parede, raio, reais);
            }
        }
        return por_nivel.into_iter().rev().flatten().collect();
    }
    Vec::new()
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

/// Área (mm²) que a fresa de raio `raio` alcança dentro de `area`: a erosão pelo raio (o centro da
/// fresa fica a um raio da parede; as voltas são essa erosão) seguida da dilatação pelo raio. Sem
/// interior nessa conta, a parede vai `TOLERANCIA_MM` para dentro, como nas voltas.
/// A área que a fresa alcança e se a conta teve de recuar a parede `TOLERANCIA_MM` (a área é do
/// tamanho exato da fresa). Só nesse caso a parede pode ter erro de `TOLERANCIA_MM` ao longo do
/// perímetro.
fn abertura(area: &Polyline<f64>, raio: f64) -> (f64, bool) {
    let ccw = anti_horario(area);
    for (recuou, parede) in [(false, raio), (true, raio - TOLERANCIA_MM)] {
        let erodidas: Vec<Polyline<f64>> = ccw
            .parallel_offset(parede)
            .into_iter()
            .filter(|s| s.area().abs() > AREA_MINIMA_MM2)
            .collect();
        if erodidas.is_empty() {
            continue;
        }
        let dilatadas: Vec<Polyline<f64>> = erodidas
            .iter()
            .flat_map(|e| {
                anti_horario(e)
                    .parallel_offset(-raio)
                    .into_iter()
                    .filter(|d| d.area().abs() > AREA_MINIMA_MM2)
                    .map(|d| anti_horario(&d))
                    .collect::<Vec<_>>()
            })
            .collect();
        return (area_da_uniao(dilatadas), recuou);
    }
    (0.0, true)
}

/// Área (mm²) da união das formas: funde as que se sobrepõem até não sobrar par sobreposto (a
/// erosão pode separar a área em partes cujas dilatações se cruzam).
fn area_da_uniao(mut formas: Vec<Polyline<f64>>) -> f64 {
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
    formas.iter().map(|f| f.area().abs()).sum()
}

/// Perímetro (mm) de uma polilinha de segmentos retos.
fn perimetro(pl: &Polyline<f64>) -> f64 {
    let v: Vec<Ponto> = pl.vertex_data.iter().map(|p| (p.x, p.y)).collect();
    let n = v.len();
    (0..n)
        .map(|i| (v[(i + 1) % n].0 - v[i].0).hypot(v[(i + 1) % n].1 - v[i].1))
        .sum()
}

/// Área (mm²) que a fresa redonda não alcança nos cantos convexos de `pl` (anti-horário): cada canto
/// de giro `d` (radianos) deixa `r²·(tan(d/2) − d/2)`, que é o canto de ângulo interno `π − d`.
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

/// Operação de varredura com a fresa `f`.
///
/// `FB021` (`Geometria`) se a área não tem interior para a fresa, ou se a borda pede um raio
/// maior que o espaço entre peças.
/// Recusa a área que a fresa de raio `raio` não alcança. A parte perdida tem de ser só o canto
/// convexo da fórmula e a folga da parede; o que sobra disso é um gargalo mais estreito que a fresa
/// (FB021). A área já vem estendida na borda, quando toca a borda.
pub(crate) fn conferir_abertura(pl: &Polyline<f64>, raio: f64) -> Result<(), String> {
    let pedida = pl.area().abs();
    let (alcancada, recuou) = abertura(pl, raio);
    let perda = pedida - alcancada;
    let folga = FOLGA_DA_ABERTURA_MM2
        + if recuou {
            2.0 * TOLERANCIA_MM * perimetro(pl)
        } else {
            0.0
        };
    let cantos = area_dos_cantos(&anti_horario(pl), raio);
    if perda > cantos + folga {
        return Err(format!(
            "a fresa de {} mm não alcança {:.1} mm² da área: a área tem um gargalo mais estreito que a fresa",
            raio * 2.0,
            perda - cantos
        ));
    }
    Ok(())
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
    conferir_abertura(&pl, raio).map_err(geometria)?;
    // Vértices reais do desenho: os da área pedida, fora da borda. Os da extensão (além da borda)
    // não são do desenho, e o alívio não vai a eles.
    let reais = fora_da_borda(v.area, v.retangulo);
    let alivio = ctx.alivio_de_canto.then_some(reais.as_slice());
    let voltas = voltas(&pl, raio, passo(ctx, f), v.horario, alivio);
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
        let perda = quadrado.area().abs() - abertura(&quadrado, r).0;
        assert!(
            (perda - previsto).abs() < 1e-3,
            "perda {perda}, previsto {previsto}"
        );
        let cantos = area_dos_cantos(&anti_horario(&quadrado), r);
        assert!((cantos - previsto).abs() < 1e-9, "cantos {cantos}");
    }
}
