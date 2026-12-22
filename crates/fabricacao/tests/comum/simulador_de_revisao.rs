// Simulador da revisão: escrito do zero, em mm (f64), chapa inteira, sem usar nada de tests/comum.
#![allow(dead_code)]
use fabricacao::maquina::{ConfigMaquina, Ferramenta, SentidoDoCorte, TipoFerramenta};
use fabricacao::trajetoria::*;
use fabricacao::verificacao::Nivel;
use fabricacao::{PecaFabricacao, Perfil, pecas_do_projeto};
use modelo::*;
use std::collections::BTreeMap;

pub type P = (f64, f64);

/// Folga da conta de rampa: 5 % sobre a inclinação cadastrada (passada / rampa).
const FOLGA_DA_RAMPA: f64 = 1.05;

/// Folga da conta de rampa em milímetros de desnível (2 µm, dividido pelo trecho).
const FOLGA_DA_RAMPA_MM: f64 = 0.002;

/// Distância (mm) de um vértice de canto até um ponto de corte para contar como "osso" do alívio,
/// com fresa de raio 3 (6 mm). Cresce 0,2 mm por mm de raio acima de 3: a fresa de 12 (raio 6)
/// precisa de 8,6. Fresa menor fica com limite menor, nunca maior (não afrouxa).
const LIMITE_DO_OSSO_MM: f64 = 8.0;

/// Limite do osso do alívio para o maior raio de fresa da peça (mm).
fn limite_do_osso(raio: f64) -> f64 {
    LIMITE_DO_OSSO_MM + 0.2 * (raio - 3.0)
}
pub struct Ach {
    pub m: BTreeMap<String, (usize, String)>,
}
impl Ach {
    fn add(&mut self, k: &str, ex: String) {
        let e = self.m.entry(k.into()).or_insert((0, ex));
        e.0 += 1;
    }
}
pub struct Sim {
    pub s: f64,
    pub nx: usize,
    pub ny: usize,
    pub h: Vec<f32>,
}
impl Sim {
    // devolve (maior engajamento, tocou)
    fn stamp(&mut self, x: f64, y: f64, z: f64, r: f64) -> f64 {
        if z >= 0.0 {
            return 0.0;
        }
        let s = self.s;
        let i0 = (((x - r) / s).floor().max(0.0)) as usize;
        let j0 = (((y - r) / s).floor().max(0.0)) as usize;
        let i1 = (((x + r) / s).ceil().max(0.0) as usize).min(self.nx - 1);
        let j1 = (((y + r) / s).ceil().max(0.0) as usize).min(self.ny - 1);
        let mut e = 0.0f64;
        let zf = z as f32;
        for j in j0..=j1 {
            let dy = (j as f64 + 0.5) * s - y;
            let linha = j * self.nx;
            for (k, c) in self.h[linha + i0..=linha + i1].iter_mut().enumerate() {
                // A altura primeiro: quase toda célula sob a fresa já foi cortada pelo passo anterior.
                if zf < *c {
                    let dx = ((i0 + k) as f64 + 0.5) * s - x;
                    if dx * dx + dy * dy <= r * r {
                        e = e.max(f64::from(*c) - z);
                        *c = zf;
                    }
                }
            }
        }
        e
    }
}
fn um(m: Medida) -> f64 {
    f64::from(m.um()) / 1000.0
}
/// O quadrado da distância: a raiz fica para o fim da conta (ela pesa num teste sem otimização).
fn seg_dist2(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0)
    };
    let (ex, ey) = (a.0 + dx * t - p.0, a.1 + dy * t - p.1);
    ex * ex + ey * ey
}
/// distância com sinal: positiva dentro
pub fn sd(p: P, poli: &[P]) -> f64 {
    let n = poli.len();
    let (mut d, mut dentro) = (f64::MAX, false);
    for i in 0..n {
        let (a, b) = (poli[i], poli[(i + 1) % n]);
        d = d.min(seg_dist2(p, a, b));
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            dentro = !dentro;
        }
    }
    let d = d.sqrt();
    if dentro { d } else { -d }
}
/// (vértice, ângulo interno) dos cantos convexos
fn convexos(poli: &[P]) -> Vec<(P, f64)> {
    let n = poli.len();
    let ar: f64 = (0..n)
        .map(|i| poli[i].0 * poli[(i + 1) % n].1 - poli[(i + 1) % n].0 * poli[i].1)
        .sum();
    (0..n)
        .filter_map(|i| {
            let (a, b, c) = (poli[(i + n - 1) % n], poli[i], poli[(i + 1) % n]);
            let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
            let g = (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1) * ar.signum();
            (g > 1e-4).then_some((b, std::f64::consts::PI - g))
        })
        .collect()
}
pub struct Feat {
    pub nome: String,
    pub poli: Vec<P>,
    pub circ: Option<(P, f64)>,
    pub z: f64,
    pub recorte: bool,
    pub borda: bool,
    pub area: f64,
    pub tipo: &'static str,
}
impl Feat {
    fn sd(&self, p: P) -> f64 {
        match self.circ {
            Some((c, r)) => r - (p.0 - c.0).hypot(p.1 - c.1),
            None => sd(p, &self.poli),
        }
    }

    /// (x0, y0, x1, y1)
    fn caixa(&self) -> [f64; 4] {
        if let Some((c, r)) = self.circ {
            return [c.0 - r, c.1 - r, c.0 + r, c.1 + r];
        }
        self.poli
            .iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
                [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]
            })
    }
}

/// O ponto `p` está num canto redondo ou chanfrado menor que a fresa: por força bruta, nenhum centro
/// de fresa que caiba no desenho a alcança, mas um deles passa a meio raio (o canto de 90 graus deixa
/// 0,41 raio). Conta própria do simulador, que não usa a classificação do programa.
fn resto_de_canto_curto(f: &Feat, p: P, r: f64) -> bool {
    const PASSO: f64 = 0.1;
    let n = (1.5 * r / PASSO) as i64 + 1;
    let mut perto = 1.5 * r + 0.1;
    let mut achou = false;
    for i in -n..=n {
        for j in -n..=n {
            let (dx, dy) = (i as f64 * PASSO, j as f64 * PASSO);
            let d = (dx * dx + dy * dy).sqrt();
            if d <= perto && f.sd((p.0 + dx, p.1 + dy)) >= r - 0.02 {
                if d <= r - 0.15 {
                    return false;
                }
                perto = d;
                achou = true;
            }
        }
    }
    achou
}

/// O recorte com cada aresta que está dentro da peça afastada `d` para fora dele (para dentro da peça).
/// Conta própria do simulador: cada vértice novo é o cruzamento das duas retas vizinhas afastadas.
fn com_arestas_internas_para_fora(poli: &[P], peca: &[P], d: f64) -> Vec<P> {
    let n = poli.len();
    let area: f64 = (0..n)
        .map(|i| poli[i].0 * poli[(i + 1) % n].1 - poli[(i + 1) % n].0 * poli[i].1)
        .sum();
    // Reta de cada aresta como (normal para fora, distância da origem).
    let retas: Vec<(P, f64)> = (0..n)
        .map(|i| {
            let (a, b) = (poli[i], poli[(i + 1) % n]);
            let l = (b.0 - a.0).hypot(b.1 - a.1) * area.signum();
            let normal = ((b.1 - a.1) / l, -(b.0 - a.0) / l);
            let meio = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let afasta = if sd(meio, peca) > 0.01 { d } else { 0.0 };
            (normal, normal.0 * a.0 + normal.1 * a.1 + afasta)
        })
        .collect();
    (0..n)
        .map(|i| {
            let ((n1, c1), (n2, c2)) = (retas[(i + n - 1) % n], retas[i]);
            let det = n1.0 * n2.1 - n1.1 * n2.0;
            if det.abs() < 1e-9 {
                let k = c2 - n2.0 * poli[i].0 - n2.1 * poli[i].1;
                (poli[i].0 + n2.0 * k, poli[i].1 + n2.1 * k)
            } else {
                ((c1 * n2.1 - c2 * n1.1) / det, (n1.0 * c2 - n2.0 * c1) / det)
            }
        })
        .collect()
}

pub struct Op {
    pub verbose: bool,
    pub cel: f64,
}
pub fn erros(t: &Trajetorias) -> Vec<String> {
    t.verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro)
        .map(|v| format!("{} {}", v.codigo, v.mensagem))
        .collect()
}
pub fn avisos(t: &Trajetorias) -> Vec<String> {
    t.verificacoes
        .iter()
        .filter(|v| v.nivel != Nivel::Erro)
        .map(|v| format!("{} {}", v.codigo, v.mensagem))
        .collect()
}

/// Simula tudo e imprime os achados. Devolve os achados.
pub fn provar(
    _nome: &str,
    proj: &Projeto,
    perfil: &Perfil,
    cel: f64,
) -> BTreeMap<String, (usize, String)> {
    let t = trajetorias_do_projeto(proj, perfil);
    let pecas = pecas_do_projeto(proj, perfil);
    let Some(maq) = perfil.maquina.as_ref() else {
        return BTreeMap::new();
    };
    let Some(corte) = maq.corte.as_ref() else {
        return BTreeMap::new();
    };
    let mut ach = Ach { m: BTreeMap::new() };
    let Some(plano) = &t.plano else { return ach.m };
    let ferr = |p: u32| -> &Ferramenta { maq.ferramentas.iter().find(|f| f.posicao == p).unwrap() };
    for tc in &t.chapas {
        let ch = &plano.chapas[tc.chapa];
        let esp = um(ch.espessura);
        let fundo = -(esp + um(corte.passar_da_chapa));
        let (nx, ny) = (
            (um(ch.comprimento) / cel).ceil() as usize,
            (um(ch.largura) / cel).ceil() as usize,
        );
        let mut sim = Sim {
            s: cel,
            nx,
            ny,
            h: vec![0.0; nx * ny],
        };
        executar(&mut sim, tc, maq, &ferr, fundo, &mut ach);
        ordem(tc, &mut ach);
        sentido(tc, corte.sentido, &mut ach);
        conferir(&sim, ch, &pecas, tc, corte, perfil, &ferr, fundo, &mut ach);
    }
    ach.m
}

fn executar<'a>(
    sim: &mut Sim,
    tc: &TrajetoriaDaChapa,
    maq: &ConfigMaquina,
    ferr: &dyn Fn(u32) -> &'a Ferramenta,
    fundo: f64,
    ach: &mut Ach,
) {
    let seg = um(maq.mesa.altura_segura);
    let rampa = maq
        .corte
        .as_ref()
        .map_or(0.0, |c| um(c.comprimento_da_rampa));
    let mut pos: Option<(f64, f64, f64)> = None;
    let mut pi: Option<(i64, i64, i64)> = None;
    for (io, op) in tc.operacoes.iter().enumerate() {
        let f = ferr(op.ferramenta);
        let r = um(f.diametro) / 2.0;
        let pp = um(f.profundidade_por_passada);
        let id = |k: &str| format!("{k} | {:?}", op.tipo);
        let ult = op.movimentos.len() - 1;
        for (im, m) in op.movimentos.iter().enumerate() {
            let (x, y, z) = match *m {
                Movimento::Rapido { x, y, z }
                | Movimento::Corte { x, y, z, .. }
                | Movimento::Arco { x, y, z, .. } => (x, y, z),
            };
            let fim = (x as f64 / 1e3, y as f64 / 1e3, z as f64 / 1e3);
            let ini = pos.unwrap_or(fim);
            let ii = pi.unwrap_or((x, y, z));
            let onde = format!("op {io} mov {im} peca {} de {ini:?} a {fim:?}", op.peca);
            if (im == 0 || im == ult) && !(matches!(m, Movimento::Rapido { .. }) && fim.2 == seg) {
                ach.add(&id("nao comeca/termina na altura segura"), onde.clone());
            }
            if fim.2 < fundo - 1e-6 {
                ach.add(&id("abaixo do fundo"), onde.clone());
            }
            if fim.2 < -um(f.comprimento_util) - 1e-6 {
                ach.add(&id("mais fundo que o comprimento util"), onde.clone());
            }
            let mut eng = 0.0f64;
            match *m {
                Movimento::Rapido { .. } => {
                    let hor = (ii.0, ii.1) != (x, y);
                    if hor && (ini.2 < seg || fim.2 < seg) {
                        ach.add(&id("rapido horizontal baixo"), onde.clone());
                    }
                    if !hor && fim.2 < ini.2 && fim.2 < seg {
                        ach.add(&id("rapido desce abaixo da segura"), onde.clone());
                    }
                    let mut e = 0.0f64;
                    let l = (fim.0 - ini.0)
                        .hypot(fim.1 - ini.1)
                        .max((fim.2 - ini.2).abs());
                    let n = (l / 0.2).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let u = k as f64 / n as f64;
                        e = e.max(sim.stamp(
                            ini.0 + (fim.0 - ini.0) * u,
                            ini.1 + (fim.1 - ini.1) * u,
                            ini.2 + (fim.2 - ini.2) * u,
                            r,
                        ));
                    }
                    if e > 0.005 {
                        ach.add(&id("RAPIDO EM MATERIAL"), format!("{onde} eng {e:.3}"));
                    }
                }
                Movimento::Corte { avanco, .. } => {
                    let lxy = (fim.0 - ini.0).hypot(fim.1 - ini.1);
                    let n = (lxy.max(if lxy < 1e-9 {
                        0.0
                    } else {
                        (fim.2 - ini.2).abs()
                    }) / 0.12)
                        .ceil()
                        .max(1.0) as usize;
                    for k in 0..=n {
                        let u = k as f64 / n as f64;
                        eng = eng.max(sim.stamp(
                            ini.0 + (fim.0 - ini.0) * u,
                            ini.1 + (fim.1 - ini.1) * u,
                            ini.2 + (fim.2 - ini.2) * u,
                            r,
                        ));
                    }
                    avanco_e_passada(
                        ach, &id, &onde, f, avanco, ini.2, fim.2, eng, pp, lxy, op, rampa,
                    );
                }
                Movimento::Arco {
                    cx,
                    cy,
                    horario,
                    avanco,
                    ..
                } => {
                    let c = (cx as f64 / 1e3, cy as f64 / 1e3);
                    let (r0, r1) = (
                        (ini.0 - c.0).hypot(ini.1 - c.1),
                        (fim.0 - c.0).hypot(fim.1 - c.1),
                    );
                    if (r0 - r1).abs() > 0.003 {
                        ach.add(
                            &id("arco com raios diferentes"),
                            format!("{onde} r0 {r0} r1 {r1}"),
                        );
                    }
                    let a0 = (ini.1 - c.1).atan2(ini.0 - c.0);
                    let a1 = (fim.1 - c.1).atan2(fim.0 - c.0);
                    let tau = 2.0 * std::f64::consts::PI;
                    // como G2/G3: fim igual ao início = volta inteira
                    let mut v = if horario {
                        (a0 - a1).rem_euclid(tau)
                    } else {
                        (a1 - a0).rem_euclid(tau)
                    };
                    if (ii.0, ii.1) == (x, y) {
                        v = tau;
                    }
                    if op.tipo != TipoDeOperacao::Furo && v > 6.0 {
                        ach.add(
                            &id("ARCO QUE A MAQUINA LE COMO VOLTA INTEIRA"),
                            format!(
                                "{onde} centro {c:?} raio {r0:.4} varre {:.2} graus",
                                v.to_degrees()
                            ),
                        );
                    }
                    if op.tipo != TipoDeOperacao::Furo && (r0 - r).abs() > 0.003 {
                        ach.add(
                            &id("arco de raio diferente do da fresa (info)"),
                            format!("{onde} r0 {r0:.3}"),
                        );
                    }
                    let l = v * r0;
                    let n = (l / 0.12).ceil().max(4.0) as usize;
                    for k in 0..=n {
                        let u = k as f64 / n as f64;
                        let a = if horario { a0 - v * u } else { a0 + v * u };
                        let rr = r0 + (r1 - r0) * u;
                        eng = eng.max(sim.stamp(
                            c.0 + rr * a.cos(),
                            c.1 + rr * a.sin(),
                            ini.2 + (fim.2 - ini.2) * u,
                            r,
                        ));
                    }
                    avanco_e_passada(
                        ach, &id, &onde, f, avanco, ini.2, fim.2, eng, pp, l, op, rampa,
                    );
                }
            }
            pos = Some(fim);
            pi = Some((x, y, z));
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn avanco_e_passada(
    ach: &mut Ach,
    id: &dyn Fn(&str) -> String,
    onde: &str,
    f: &Ferramenta,
    av: u32,
    z0: f64,
    z1: f64,
    eng: f64,
    pp: f64,
    lxy: f64,
    op: &Operacao,
    rampa: f64,
) {
    if eng > pp + 0.02 {
        ach.add(
            &id("PASSADA MAIOR QUE A CADASTRADA"),
            format!("{onde} eng {eng:.3} pp {pp}"),
        );
    }
    if z1 < z0 - 1e-9 && eng > 0.01 {
        if av != f.avanco_de_entrada {
            ach.add(
                &id("DESCE EM MATERIAL COM AVANCO DE CORTE"),
                format!("{onde} av {av} desce {:.2} em {lxy:.2} mm", z0 - z1),
            );
        }
        if lxy < 1e-9
            && f.tipo == TipoFerramenta::Fresa
            && op.tipo != TipoDeOperacao::Furo
            && eng > 0.05
        {
            ach.add(
                &id("MERGULHO VERTICAL EM CHEIO"),
                format!("{onde} eng {eng:.2}"),
            );
        }
    }
    // Descida em material não pode ser mais inclinada que passada / rampa do cadastro, com a folga de
    // 5 % e de 2 µm sobre o trecho (a mesma conta do simulador de revisão da sonda).
    if f.tipo == TipoFerramenta::Fresa
        && lxy > 1e-9
        && eng > 0.05
        && rampa > 0.0
        && (z0 - z1) / lxy > pp / rampa * FOLGA_DA_RAMPA + FOLGA_DA_RAMPA_MM / lxy
    {
        ach.add(
            &id("RAMPA MAIS INGREME QUE A CADASTRADA"),
            format!(
                "{onde} desce {:.2} em {lxy:.2} mm ({:.1} graus; cadastro {:.1})",
                z0 - z1,
                ((z0 - z1) / lxy).atan().to_degrees(),
                (pp / rampa).atan().to_degrees()
            ),
        );
    }
    if av != f.avanco_de_corte && av != f.avanco_de_entrada {
        ach.add(&id("avanco estranho"), onde.into());
    }
}
fn ordem(tc: &TrajetoriaDaChapa, ach: &mut Ach) {
    let mut solta: Vec<&str> = vec![];
    let tem_pele: Vec<&str> = tc
        .operacoes
        .iter()
        .filter(|o| o.tipo == TipoDeOperacao::SoltarPele)
        .map(|o| o.peca.as_str())
        .collect();
    let mut fase = 0;
    for o in &tc.operacoes {
        if solta.contains(&o.peca.as_str()) {
            ach.add("USINA PECA JA SOLTA", format!("{:?} {}", o.tipo, o.peca));
        }
        if o.tipo == TipoDeOperacao::SoltarPele
            || (o.tipo == TipoDeOperacao::Contorno && !tem_pele.contains(&o.peca.as_str()))
        {
            solta.push(&o.peca);
        }
        let f = match o.tipo {
            TipoDeOperacao::Furo => 0,
            TipoDeOperacao::Rasgo | TipoDeOperacao::Rebaixo => 1,
            TipoDeOperacao::Recorte => 2,
            TipoDeOperacao::Contorno if tem_pele.contains(&o.peca.as_str()) => 3,
            TipoDeOperacao::SoltarPele => 4,
            _ => 5,
        };
        if f < fase {
            ach.add("ordem das fases", format!("{:?} {}", o.tipo, o.peca));
        }
        fase = fase.max(f);
    }
}
fn sentido(tc: &TrajetoriaDaChapa, s: SentidoDoCorte, ach: &mut Ach) {
    for o in &tc.operacoes {
        let mut a = 0.0;
        let mut p: Option<P> = None;
        let mut org = (0.0, 0.0);
        let mut arcos = (0, 0);
        for m in &o.movimentos {
            let (x, y) = match *m {
                Movimento::Rapido { x, y, .. }
                | Movimento::Corte { x, y, .. }
                | Movimento::Arco { x, y, .. } => (x as f64 / 1e3, y as f64 / 1e3),
            };
            if p.is_none() {
                org = (x, y);
            }
            let q = (x - org.0, y - org.1);
            if let (Some(p), false) = (p, matches!(m, Movimento::Rapido { .. })) {
                a += (p.0 * q.1 - q.0 * p.1) / 2.0;
            }
            if let Movimento::Arco { horario, .. } = m {
                if *horario { arcos.0 += 1 } else { arcos.1 += 1 }
            }
            p = Some(q);
        }
        let externo_h = s == SentidoDoCorte::Concordante;
        let externo = matches!(
            o.tipo,
            TipoDeOperacao::Contorno | TipoDeOperacao::SoltarPele
        );
        let deve_h = externo_h == externo;
        if o.tipo == TipoDeOperacao::Furo {
            if (deve_h && arcos.1 > 0) || (!deve_h && arcos.0 > 0) {
                ach.add(
                    "SENTIDO TROCADO | Furo (helice)",
                    format!("{} {s:?}", o.peca),
                );
            }
        } else if (a < 0.0) != deve_h {
            ach.add(
                &format!("SENTIDO TROCADO | {:?}", o.tipo),
                format!("{} area {a:.1} {s:?}", o.peca),
            );
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn conferir<'a>(
    sim: &Sim,
    ch: &fabricacao::ChapaDoPlano,
    pecas: &[PecaFabricacao],
    tc: &TrajetoriaDaChapa,
    corte: &fabricacao::maquina::ConfigCorte,
    perfil: &Perfil,
    ferr: &dyn Fn(u32) -> &'a Ferramenta,
    fundo: f64,
    ach: &mut Ach,
) {
    let s = sim.s;
    let tol = 0.03;
    let ref_ = um(ch.refilo);
    let alivio = perfil.usinagem.alivio_de_canto.is_some();
    let mut dono = vec![0u16; sim.nx * sim.ny]; // 0 = sucata, k+1 = peça pronta
    let mut dados = vec![];
    for (k, pp) in ch.pecas.iter().enumerate() {
        let pc = &pecas[pp.indice];
        let (cc, ll) = (um(pc.comprimento_corte), um(pc.largura_corte));
        let sobra = (
            cc - (um(pc.comprimento_final) - um(pc.fitas.desconto_no_comprimento())),
            ll - (um(pc.largura_final) - um(pc.fitas.desconto_na_largura())),
        );
        // só usado com sobra_sai_em = L2C2 (soma zero) ou dividida
        let soma = match perfil.medidas.sobra_sai_em {
            fabricacao::perfil::SobraSaiEm::Dividida => (sobra.0 / 2.0, sobra.1 / 2.0),
            _ => (0.0, 0.0),
        };
        let (ox, oy) = (um(pp.x) + ref_, um(pp.y) + ref_);
        let g = pp.girada;
        let tr = move |x: f64, y: f64| -> P {
            if g {
                (ox + ll - y, oy + x)
            } else {
                (ox + x, oy + y)
            }
        };
        let u2 = |p: &Ponto2| tr(um(p.x) + soma.0, um(p.y) + soma.1);
        let mut fs: Vec<Feat> = vec![];
        for u in &pc.usinagens {
            match u {
                Usinagem::Furo {
                    face: Face::Principal,
                    x,
                    y,
                    diametro,
                    profundidade,
                    passante,
                    ..
                } => fs.push(Feat {
                    nome: format!("furo {}", um(*diametro)),
                    poli: vec![],
                    circ: Some((tr(um(*x) + soma.0, um(*y) + soma.1), um(*diametro) / 2.0)),
                    z: if *passante { fundo } else { -um(*profundidade) },
                    recorte: false,
                    borda: false,
                    area: 0.0,
                    tipo: "Furo",
                }),
                Usinagem::Rasgo {
                    face: Face::Principal,
                    de,
                    ate,
                    largura,
                    profundidade,
                    ..
                } => {
                    let (a, b) = (u2(de), u2(ate));
                    let l = (b.0 - a.0).hypot(b.1 - a.1);
                    let w = um(*largura) / 2.0;
                    let n = (-(b.1 - a.1) / l * w, (b.0 - a.0) / l * w);
                    fs.push(Feat {
                        nome: format!("rasgo {}", um(*largura)),
                        poli: vec![
                            (a.0 + n.0, a.1 + n.1),
                            (b.0 + n.0, b.1 + n.1),
                            (b.0 - n.0, b.1 - n.1),
                            (a.0 - n.0, a.1 - n.1),
                        ],
                        circ: None,
                        z: -um(*profundidade),
                        recorte: false,
                        borda: false,
                        area: 0.0,
                        tipo: "Rasgo",
                    })
                }
                Usinagem::Rebaixo {
                    face: Face::Principal,
                    contorno,
                    profundidade,
                    ..
                } => fs.push(Feat {
                    nome: "rebaixo".into(),
                    poli: contorno.iter().map(&u2).collect(),
                    circ: None,
                    z: -um(*profundidade),
                    recorte: false,
                    borda: false,
                    area: 0.0,
                    tipo: "Rebaixo",
                }),
                Usinagem::Recorte { contorno, fita, .. } => {
                    let mut poli: Vec<P> = contorno.iter().map(&u2).collect();
                    // Aresta inclinada com fita: a peça é cortada menor que a final pela espessura
                    // descontada, como nas bordas retas.
                    let desconto = pc
                        .bordas_inclinadas
                        .iter()
                        .find(|b| Some(b.material) == *fita)
                        .map_or(0.0, |b| um(b.descontada));
                    if desconto > 0.0
                        && perfil.usinagem.momento
                            == fabricacao::perfil::MomentoDaUsinagem::AntesDaFita
                    {
                        let (w, h) = if g { (ll, cc) } else { (cc, ll) };
                        let peca = [(ox, oy), (ox + w, oy), (ox + w, oy + h), (ox, oy + h)];
                        poli = com_arestas_internas_para_fora(&poli, &peca, desconto);
                    }
                    let borda = contorno.iter().any(|p| {
                        let (x, y) = (um(p.x) + soma.0, um(p.y) + soma.1);
                        x <= 1e-6 || y <= 1e-6 || x >= cc - 1e-6 || y >= ll - 1e-6
                    });
                    let n = poli.len();
                    let area = (0..n)
                        .map(|i| poli[i].0 * poli[(i + 1) % n].1 - poli[(i + 1) % n].0 * poli[i].1)
                        .sum::<f64>()
                        .abs()
                        / 200.0;
                    fs.push(Feat {
                        nome: "recorte".into(),
                        poli,
                        circ: None,
                        z: fundo,
                        recorte: true,
                        borda,
                        area,
                        tipo: "Recorte",
                    })
                }
                _ => {}
            }
        }
        let (w, h) = if g { (ll, cc) } else { (cc, ll) };
        let rt = [(ox, oy), (ox + w, oy), (ox + w, oy + h), (ox, oy + h)];
        let r_de = |tp: &str| {
            tc.operacoes
                .iter()
                .filter(|o| o.peca == pc.numero && format!("{:?}", o.tipo) == tp)
                .map(|o| um(ferr(o.ferramenta).diametro) / 2.0)
                .fold(0.0, f64::max)
        };
        let r_cont = r_de("Contorno");
        let cantos: Vec<Vec<(P, f64)>> = fs
            .iter()
            .map(|f| {
                if f.poli.is_empty() {
                    vec![]
                } else {
                    convexos(&f.poli)
                }
            })
            .collect();
        // Caixa de cada feição: fora dela a distância com sinal é menor que `-tol`, e a célula não é dela.
        let caixas: Vec<[f64; 4]> = fs.iter().map(Feat::caixa).collect();
        for j in ((oy / s) as usize)..=(((oy + h) / s) as usize).min(sim.ny - 1) {
            for i in ((ox / s) as usize)..=(((ox + w) / s) as usize).min(sim.nx - 1) {
                let p = ((i as f64 + 0.5) * s, (j as f64 + 0.5) * s);
                let dr = sd(p, &rt);
                if dr < tol {
                    continue;
                }
                let z = f64::from(sim.h[j * sim.nx + i]);
                let (mut lo, mut hi) = (0.0f64, 0.0f64);
                let mut quem = String::new();
                let mut canto = false;
                let mut curto = None;
                let mut no_recorte = false;
                for (q, f) in fs.iter().enumerate() {
                    let [x0, y0, x1, y1] = caixas[q];
                    if p.0 < x0 - tol || p.0 > x1 + tol || p.1 < y0 - tol || p.1 > y1 + tol {
                        continue;
                    }
                    let d = f.sd(p);
                    if d > -tol {
                        lo = lo.min(f.z);
                    }
                    if f.recorte && d > -tol {
                        no_recorte = true;
                    }
                    if d > tol {
                        if f.recorte {
                            let small = corte.area_da_peca_pequena > 0
                                && f.area < f64::from(corte.area_da_peca_pequena);
                            let req = if f.borda {
                                false
                            } else if small {
                                true
                            } else {
                                d < 2.0 * r_cont - 0.1
                            };
                            if req && f.z < hi {
                                hi = f.z;
                                quem = f.nome.clone();
                                canto = cantos[q].iter().any(|(v, a)| {
                                    (p.0 - v.0).hypot(p.1 - v.1) <= r_cont / (a / 2.0).tan() + 0.1
                                });
                                curto = Some((q, r_cont));
                            }
                        } else if f.z < hi {
                            hi = f.z;
                            quem = f.nome.clone();
                            let r = r_de(f.tipo);
                            canto = cantos[q].iter().any(|(v, a)| {
                                // Sobre a borda da peça só a ponta aguda (abaixo de 80 graus) guarda o
                                // redondo da fresa: a boca de um rasgo reto tem de sair inteira.
                                let limite = if sd(*v, &rt) > 1e-3 {
                                    r / (a / 2.0).tan() + 0.1
                                } else if a.to_degrees() < 80.0 {
                                    0.8 * r
                                } else {
                                    0.0
                                };
                                (p.0 - v.0).hypot(p.1 - v.1) <= limite
                            });
                            curto = Some((q, r));
                        }
                    }
                }
                if !no_recorte {
                    dono[j * sim.nx + i] = k as u16 + 1;
                }
                if z < lo - 0.005 {
                    let dmin = fs.iter().map(|f| -f.sd(p)).fold(f64::MAX, f64::min).min(dr);
                    let raio_osso = r_cont.max(r_de("Rebaixo")).max(r_de("Rasgo"));
                    let cat = if alivio
                        && dmin < 0.42 * raio_osso
                        && fs.iter().zip(&cantos).any(|(_, c)| {
                            c.iter().any(|(v, _)| {
                                (p.0 - v.0).hypot(p.1 - v.1) < limite_do_osso(raio_osso)
                            })
                        }) {
                        "alivio (osso) na peca"
                    } else {
                        "CORTE NA PECA PRONTA"
                    };
                    let e = ach.m.entry(format!("{cat} | peca {}", pc.numero)).or_insert((0, format!("em {p:?} (peca de ({ox},{oy}) {w}x{h} girada {g}) z {z:.2} permitido {lo:.2}, a {dmin:.2} mm da borda/feicao")));
                    e.0 += 1;
                }
                if z > hi + 0.005 {
                    let k = if canto {
                        if alivio {
                            "resto no canto COM alivio"
                        } else {
                            "resto no canto (esperado)"
                        }
                    } else if curto.is_some_and(|(q, r)| resto_de_canto_curto(&fs[q], p, r)) {
                        "resto em canto redondo ou chanfrado (esperado)"
                    } else {
                        "SOBRA NAO CORTADA"
                    };
                    let dc = fs
                        .iter()
                        .zip(&cantos)
                        .flat_map(|(_, c)| c.iter().map(|(v, _)| (p.0 - v.0).hypot(p.1 - v.1)))
                        .fold(f64::MAX, f64::min);
                    let _ = dc;
                    ach.add(&format!("{k} | {quem} peca {}", pc.numero), format!("em {p:?} (peca de ({ox},{oy}) {w}x{h} girada {g}) z {z:.2} pedido {hi:.2}"));
                }
            }
        }
        dados.push((fs, cantos, r_cont, pc.numero.clone(), rt));
    }
    // sulco em volta de cada peça
    for (k, (fs, cantos, r, num, rt)) in dados.iter().enumerate() {
        let alc = 2.0 * r - 1.0;
        if alc <= 0.0 {
            continue;
        }
        let n = (alc / s) as i64;
        let (i0, i1) = (
            ((rt[0].0 - 2.0 * r) / s).max(0.0) as i64,
            ((rt[1].0 + 2.0 * r) / s) as i64,
        );
        let (j0, j1) = (
            ((rt[0].1 - 2.0 * r) / s).max(0.0) as i64,
            ((rt[2].1 + 2.0 * r) / s) as i64,
        );
        for j in j0..=j1.min(sim.ny as i64 - 1) {
            for i in i0..=i1.min(sim.nx as i64 - 1) {
                let id = j as usize * sim.nx + i as usize;
                if dono[id] != 0 {
                    continue;
                }
                let z = f64::from(sim.h[id]);
                if z <= fundo + 0.005 {
                    continue;
                }
                let mut perto = false;
                'o: for dj in -n..=n {
                    for di in -n..=n {
                        if ((di * di + dj * dj) as f64) * s * s > alc * alc {
                            continue;
                        }
                        let (a, b) = (i + di, j + dj);
                        if a < 0 || b < 0 || a >= sim.nx as i64 || b >= sim.ny as i64 {
                            continue;
                        }
                        if dono[b as usize * sim.nx + a as usize] == k as u16 + 1 {
                            perto = true;
                            break 'o;
                        }
                    }
                }
                if !perto {
                    continue;
                }
                let p = ((i as f64 + 0.5) * s, (j as f64 + 0.5) * s);
                // canto da região cortada: recorte interno já conferido; de borda, canto reentrante da peça
                if (sd(p, rt)).abs() < 0.05 || fs.iter().any(|f| f.recorte && f.sd(p).abs() < 0.05)
                {
                    continue;
                }
                if fs.iter().any(|f| f.recorte && !f.borda && f.sd(p) > -0.1) {
                    continue;
                }
                let canto = fs.iter().zip(cantos).any(|(f, c)| {
                    f.recorte
                        && c.iter()
                            .any(|(v, a)| (p.0 - v.0).hypot(p.1 - v.1) <= r / (a / 2.0).tan() + 0.5)
                });
                ach.add(
                    &format!(
                        "{} | contorno peca {num}",
                        if canto {
                            "resto no canto do entalhe"
                        } else {
                            "CONTORNO NAO CORTADO"
                        }
                    ),
                    format!("em {p:?} z {z:.2} pedido {fundo:.2} (peca {rt:?})"),
                );
            }
        }
    }
}

/// Defeitos que o simulador acusa. Tolerado: o resíduo previsto pela fórmula do canto (sem alívio),
/// o arco de raio diferente do da fresa (só informação), e o "osso" do alívio: o canto de um vértice
/// agudo pede que a fresa de raio `r` avance até `0,42 r` para dentro da peça vizinha (é o alívio).
pub fn defeitos(achados: &BTreeMap<String, (usize, String)>, alivio: bool) -> Vec<String> {
    achados
        .iter()
        .filter(|(k, _)| {
            let previsto = k.contains("(esperado)")
                || k.contains("(info)")
                || k.contains("alivio (osso)")
                || (!alivio && k.contains("resto no canto do entalhe"));
            !previsto
        })
        .map(|(k, (n, ex))| format!("{k} x{n}: {ex}"))
        .collect()
}

/// A trajetória sai e o simulador não acusa defeito nenhum.
pub fn exige_limpo(nome: &str, pr: &Projeto, p: &Perfil) {
    exige_limpo_com_celula(nome, pr, p, 0.25);
}

/// O mesmo com a grade de `celula` mm. O móvel inteiro ocupa várias chapas: com 0,5 mm o teste leva um
/// quarto do tempo, e as medidas exatas são dos casos de uma peça, com 0,25.
pub fn exige_limpo_com_celula(nome: &str, pr: &Projeto, p: &Perfil, celula: f64) {
    let t = fabricacao::trajetoria::trajetorias_do_projeto(pr, p);
    assert!(
        !t.chapas.is_empty(),
        "{nome}: a trajetória não saiu: {:?}",
        erros(&t)
    );
    let achados = provar(nome, pr, p, celula);
    let d = defeitos(&achados, p.usinagem.alivio_de_canto.is_some());
    assert!(d.is_empty(), "{nome}: o simulador acusou {d:#?}");
}
