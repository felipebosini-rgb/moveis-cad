//! Desenho 2D dos objetos de obra em planta (escadas e rampas) e em corte (lajes, coberturas
//! e escadas/rampas).

use modelo::{CaminhoDaEscada, Id, Nivel, PerfilPilar, PontoPlanta, Projeto, TipoDeEscada};

use super::construtor::{Construtor, Padrao, camadas};
use super::geo::{P, Poligono, TOL};
use super::rotulos::{Etiqueta, RotuloCandidato};

/// Altura padrão do plano de corte em planta para interromper a escada (mm).
const ALTURA_CORTE_ESCADA_MM: f64 = 1500.0;
pub(crate) const ESPESSURA_TELHADO_MM: f64 = 120.0;

fn trechos(caminho: &CaminhoDaEscada) -> Vec<(PontoPlanta, PontoPlanta)> {
    match *caminho {
        CaminhoDaEscada::Reta { inicio, fim } => vec![(inicio, fim)],
        CaminhoDaEscada::EmL {
            inicio, canto, fim, ..
        } => vec![(inicio, canto), (canto, fim)],
        CaminhoDaEscada::EmU {
            inicio,
            canto1,
            canto2,
            fim,
            ..
        } => vec![(inicio, canto1), (canto1, canto2), (canto2, fim)],
    }
}

fn ponto_no_caminho(trechos: &[(PontoPlanta, PontoPlanta)], dist: f64) -> Option<(P, P, P)> {
    let mut restante = dist;
    for &(a, b) in trechos {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let comp = dx.hypot(dy);
        if comp <= TOL {
            continue;
        }
        let u = (dx / comp, dy / comp);
        let n = (-u.1, u.0);
        if restante <= comp + TOL {
            let t = (restante / comp).clamp(0.0, 1.0);
            return Some(((a.x + dx * t, a.y + dy * t), u, n));
        }
        restante -= comp;
    }
    None
}

/// Desenha todas as escadas e rampas que saem do `nivel` na planta: contorno, degraus,
/// linha de corte inclinada a 1500 mm e seta de subida.
pub(crate) fn desenhar_escadas_na_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    etiquetas: &mut Vec<Etiqueta>,
) {
    let Some(id_nivel) = nivel else {
        return;
    };
    let escala = c.p.escala_valida();
    let altura_texto = 2.5 * escala;

    for (id, esc) in projeto.escadas().iter() {
        if esc.nivel_saida != id_nivel {
            continue;
        }
        let (Some(n_saida), Some(n_chegada)) = (
            projeto.obter(esc.nivel_saida),
            projeto.obter(esc.nivel_chegada),
        ) else {
            continue;
        };
        let desnivel = n_chegada.elevacao - n_saida.elevacao;
        let lista = trechos(&esc.caminho);
        let comp_total: f64 = lista
            .iter()
            .map(|(a, b)| (b.x - a.x).hypot(b.y - a.y))
            .sum();
        if comp_total <= TOL || desnivel <= TOL {
            continue;
        }
        let meia_l = esc.largura / 2.0;
        let base = id.uuid();

        // Contornos laterais de cada trecho.
        for (ti, &(a, b)) in lista.iter().enumerate() {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let comp = dx.hypot(dy);
            if comp <= TOL {
                continue;
            }
            let nx = -dy / comp * meia_l;
            let ny = dx / comp * meia_l;
            let pts = vec![
                (a.x + nx, a.y + ny),
                (b.x + nx, b.y + ny),
                (b.x - nx, b.y - ny),
                (a.x - nx, a.y - ny),
            ];
            let ident = c.id(base, "escada.contorno", ti as u32);
            c.polilinha(ident, camadas::ESCADA, &pts, true);
        }

        // Degraus (apenas para Escada) + linha de corte a 1500 mm.
        if esc.tipo == TipoDeEscada::Escada {
            // B1: o degrau segue o piso calculado (comprimento útil / (degraus - 1)), medido só pelos
            // lances, sem o patamar. Os dois limites do patamar saem como linhas atravessando o lance.
            let degraus = esc.degraus.max(2) as usize;
            let piso = esc.caminho.comprimento_util() / ((degraus - 1) as f64);
            let uteis = esc.caminho.trechos_uteis();
            if piso > TOL {
                for k in 1..degraus {
                    let d = (k as f64) * piso;
                    if let Some((p, _u, n)) = ponto_no_caminho(&uteis, d) {
                        let p0 = (p.0 - n.0 * meia_l, p.1 - n.1 * meia_l);
                        let p1 = (p.0 + n.0 * meia_l, p.1 + n.1 * meia_l);
                        let ident = c.id(base, "escada.degrau", k as u32);
                        c.linha(ident, camadas::ESCADA, p0, p1);
                    }
                }
            }
            for (i, par) in uteis.windows(2).enumerate() {
                for (j, (ponto, lance)) in [(par[0].1, par[0]), (par[1].0, par[1])]
                    .into_iter()
                    .enumerate()
                {
                    let (dx, dy) = (lance.1.x - lance.0.x, lance.1.y - lance.0.y);
                    let comp = dx.hypot(dy);
                    if comp <= TOL {
                        continue;
                    }
                    let (nx, ny) = (-dy / comp * meia_l, dx / comp * meia_l);
                    let ident = c.id(base, "escada.patamar", (i * 2 + j) as u32);
                    c.linha(
                        ident,
                        camadas::ESCADA,
                        (ponto.x - nx, ponto.y - ny),
                        (ponto.x + nx, ponto.y + ny),
                    );
                }
            }
            if desnivel > ALTURA_CORTE_ESCADA_MM {
                let d_corte = comp_total * (ALTURA_CORTE_ESCADA_MM / desnivel);
                if let Some((p, u, n)) = ponto_no_caminho(&lista, d_corte) {
                    let inclinacao = 0.25 * meia_l;
                    let p0 = (
                        p.0 - n.0 * (meia_l + 60.0) - u.0 * inclinacao,
                        p.1 - n.1 * (meia_l + 60.0) - u.1 * inclinacao,
                    );
                    let p1 = (
                        p.0 + n.0 * (meia_l + 60.0) + u.0 * inclinacao,
                        p.1 + n.1 * (meia_l + 60.0) + u.1 * inclinacao,
                    );
                    let ident = c.id(base, "escada.corte", 0);
                    c.linha(ident, camadas::EIXO, p0, p1);
                }
            }
        }

        // Seta de subida ao longo do eixo + rótulo SOBE / RAMPA.
        let mut pts_eixo = Vec::with_capacity(lista.len() + 1);
        pts_eixo.push((lista[0].0.x, lista[0].0.y));
        for &(_, b) in &lista {
            pts_eixo.push((b.x, b.y));
        }
        let ident = c.id(base, "escada.eixo", 0);
        c.polilinha(ident, camadas::EIXO, &pts_eixo, false);

        if let Some(&(a, b)) = lista.last() {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let comp = dx.hypot(dy);
            if comp > TOL {
                let u = (dx / comp, dy / comp);
                let n = (-u.1, u.0);
                let tam = 140.0_f64.min(meia_l * 0.6);
                let ponta = (b.x, b.y);
                let e1 = (
                    ponta.0 - u.0 * tam + n.0 * (tam * 0.5),
                    ponta.1 - u.1 * tam + n.1 * (tam * 0.5),
                );
                let e2 = (
                    ponta.0 - u.0 * tam - n.0 * (tam * 0.5),
                    ponta.1 - u.1 * tam - n.1 * (tam * 0.5),
                );
                let i1 = c.id(base, "escada.seta", 0);
                c.linha(i1, camadas::ESCADA, ponta, e1);
                let i2 = c.id(base, "escada.seta", 1);
                c.linha(i2, camadas::ESCADA, ponta, e2);
            }
        }

        if let Some((meio, u, _n)) = ponto_no_caminho(&lista, comp_total * 0.35) {
            let ang = u.1.atan2(u.0).to_degrees();
            let rot = if ang > 90.0 {
                ang - 180.0
            } else if ang <= -90.0 {
                ang + 180.0
            } else {
                ang
            };
            let rotulo = match esc.tipo {
                TipoDeEscada::Escada => "SOBE",
                TipoDeEscada::Rampa => "RAMPA",
            };
            // D7: o rótulo SOBE/RAMPA é etiqueta (2,5 mm de papel, girada) e desvia de textos e cotas.
            etiquetas.push(Etiqueta {
                base,
                papel: "escada.rotulo",
                indice: 0,
                cand: RotuloCandidato {
                    ancora: meio,
                    texto: rotulo.to_owned(),
                    altura_modelo: altura_texto,
                    rotacao: rot,
                    reduzido: None,
                    quebra: Vec::new(),
                },
                vermelha: false,
            });
        }
    }
}

/// Tira de `intervalos` (parâmetros do corte) o trecho `[f0, f1]` do furo. Os pedaços que sobram
/// de cada intervalo ficam; os que ficam menores que a tolerância somem.
fn subtrair_intervalo(intervalos: &[(f64, f64)], f0: f64, f1: f64) -> Vec<(f64, f64)> {
    let mut sobra = Vec::new();
    for &(a0, a1) in intervalos {
        if f1 <= a0 || f0 >= a1 {
            sobra.push((a0, a1));
            continue;
        }
        if f0 > a0 {
            sobra.push((a0, f0));
        }
        if f1 < a1 {
            sobra.push((f1, a1));
        }
    }
    sobra.retain(|&(x0, x1)| (x1 - x0).abs() > TOL);
    sobra
}

fn cruz(u: (f64, f64), v: (f64, f64)) -> f64 {
    u.0 * v.1 - u.1 * v.0
}

/// Inclinação `dz/dx` do perfil numa das pontas: a do primeiro trecho (`inicio`) ou a do último.
/// `perfil` é `(x, altura)` em ordem crescente de `x`. Pula os pares de mesma abscissa (um degrau
/// bem na ponta). Zero se não há trecho com largura.
fn inclinacao_na_ponta(perfil: &[(f64, f64)], inicio: bool) -> f64 {
    let inclinacao = |par: &[(f64, f64)]| {
        let dx = par[1].0 - par[0].0;
        (dx.abs() > 1e-9).then(|| (par[1].1 - par[0].1) / dx)
    };
    if inicio {
        perfil.windows(2).find_map(inclinacao)
    } else {
        perfil.windows(2).rev().find_map(inclinacao)
    }
    .unwrap_or(0.0)
}

/// Beiral de uma ponta do corte: o perfil prolongado `beiral` mm para fora, com a inclinação dele
/// na ponta. Assim o beiral desce `beiral` vezes a inclinação do próprio perfil, sem olhar o
/// caimento da água: perpendicular à aresta de beiral desce `beiral` x caimento, e paralelo a ela
/// (empena de telhado de 2 águas) fica na horizontal.
pub(crate) fn perfil_com_beiral(perfil: &[(f64, f64)], beiral: f64) -> Vec<(f64, f64)> {
    let mut com_beiral = perfil.to_vec();
    if let (Some(&(x_ini, z_ini)), Some(&(x_fim, z_fim))) = (perfil.first(), perfil.last()) {
        let s_ini = inclinacao_na_ponta(perfil, true);
        let s_fim = inclinacao_na_ponta(perfil, false);
        com_beiral.insert(0, (x_ini - beiral, z_ini - beiral * s_ini));
        com_beiral.push((x_fim + beiral, z_fim + beiral * s_fim));
    }
    com_beiral
}

/// Perfil da cobertura ao longo do plano de corte `a -> b`, entre os parâmetros `t0` e `t1` (fração
/// de `a -> b`). Devolve `(t, altura)` em mm acima da base, do começo ao fim do corte. Os pontos são
/// os de quebra: onde o plano cruza uma aresta de região de água. Entre duas quebras a altura é
/// linear (é o plano da água), então o perfil é exato. Nas quebras pode haver um degrau (duas
/// águas de caimentos diferentes não se encontram).
pub(crate) fn perfil_da_cobertura_no_corte(
    cob: &modelo::Cobertura,
    a: P,
    b: P,
    t0: f64,
    t1: f64,
) -> Vec<(f64, f64)> {
    // S1: contorno não convexo com 2 ou mais águas não tem inclinação calculada: sai plano na base.
    if cob.contorno_nao_convexo_com_varias_aguas() {
        return vec![(t0, 0.0), (t1, 0.0)];
    }
    let d = (b.0 - a.0, b.1 - a.1);
    let regioes: Vec<(usize, Vec<PontoPlanta>)> = (0..cob.aguas.len())
        .filter_map(|i| cob.regiao_da_agua(i).map(|r| (i, r)))
        .collect();
    // Quebras: o corte cruza uma aresta de região (a + t d = p + s e, com s no segmento da aresta).
    let mut quebras = vec![t0, t1];
    for (_, reg) in &regioes {
        let n = reg.len();
        for k in 0..n {
            let (p, q) = (reg[k], reg[(k + 1) % n]);
            let e = (q.x - p.x, q.y - p.y);
            let den = cruz(d, e);
            if den.abs() < 1e-12 {
                continue;
            }
            let w = (p.x - a.0, p.y - a.1);
            let t = cruz(w, e) / den;
            let s = cruz(w, d) / den;
            if (-1e-9..=1.0 + 1e-9).contains(&s) && t > t0 && t < t1 {
                quebras.push(t);
            }
        }
    }
    quebras.sort_by(f64::total_cmp);
    quebras.dedup_by(|x, y| (*x - *y).abs() < 1e-9);

    let no_plano = |t: f64| PontoPlanta::novo(a.0 + t * d.0, a.1 + t * d.1);
    let mut pontos: Vec<(f64, f64)> = Vec::new();
    for par in quebras.windows(2) {
        let (u, v) = (par[0], par[1]);
        if v - u <= 1e-9 {
            continue;
        }
        // A água do trecho é a que contém o seu ponto médio.
        let meio = no_plano((u + v) * 0.5);
        let agua = regioes
            .iter()
            .find(|(_, reg)| modelo::ponto_no_poligono(meio, reg))
            .map(|(i, _)| *i);
        let (zu, zv) = match agua {
            Some(i) => (
                cob.altura_da_agua_em(i, no_plano(u)).unwrap_or(0.0),
                cob.altura_da_agua_em(i, no_plano(v)).unwrap_or(0.0),
            ),
            None => (0.0, 0.0),
        };
        pontos.push((u, zu));
        pontos.push((v, zv));
    }
    pontos.dedup_by(|x, y| (x.0 - y.0).abs() < 1e-9 && (x.1 - y.1).abs() < 1e-9);
    pontos
}

/// Silhueta da cobertura numa fachada: para cada abscissa `s` da vista (projeção sobre `u`), a
/// maior altura do telhado sobre a linha perpendicular a `u`, em mm acima da base. A maior altura
/// de uma região está numa aresta dela, então basta olhar onde a linha cruza as arestas das
/// regiões. Entre dois vértices de projeção a silhueta é amostrada em `SUBDIVISOES` trechos.
pub(crate) fn silhueta_da_cobertura(cob: &modelo::Cobertura, u: P) -> Vec<(f64, f64)> {
    const SUBDIVISOES: usize = 16;
    let proj = |p: PontoPlanta| p.x * u.0 + p.y * u.1;
    let regioes: Vec<(usize, Vec<PontoPlanta>)> = (0..cob.aguas.len())
        .filter_map(|i| cob.regiao_da_agua(i).map(|r| (i, r)))
        .collect();
    let mut quebras: Vec<f64> = cob.contorno.iter().map(|&p| proj(p)).collect();
    for (_, reg) in &regioes {
        quebras.extend(reg.iter().map(|&p| proj(p)));
    }
    quebras.sort_by(f64::total_cmp);
    quebras.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
    let mut amostras: Vec<f64> = Vec::new();
    for par in quebras.windows(2) {
        for k in 0..SUBDIVISOES {
            amostras.push(par[0] + (par[1] - par[0]) * k as f64 / SUBDIVISOES as f64);
        }
    }
    if let Some(&ultimo) = quebras.last() {
        amostras.push(ultimo);
    }
    amostras
        .into_iter()
        .map(|s| {
            // R2: a região já vem com o beiral, e o beiral desce abaixo da base (altura negativa). Por
            // isso a silhueta começa em -infinito, e só fica em 0 onde nenhuma região cobre a linha.
            let mut z = f64::NEG_INFINITY;
            for (i, reg) in &regioes {
                let i = *i;
                let n = reg.len();
                for k in 0..n {
                    let (p, q) = (reg[k], reg[(k + 1) % n]);
                    let (f0, f1) = (proj(p) - s, proj(q) - s);
                    let mut pontos_na_linha = Vec::new();
                    if f0 == 0.0 && f1 == 0.0 {
                        pontos_na_linha.extend([p, q]);
                    } else if (f0 <= 0.0 && f1 >= 0.0) || (f0 >= 0.0 && f1 <= 0.0) {
                        let t = f0 / (f0 - f1);
                        pontos_na_linha.push(PontoPlanta::novo(
                            p.x + t * (q.x - p.x),
                            p.y + t * (q.y - p.y),
                        ));
                    }
                    for ponto in pontos_na_linha {
                        if let Some(h) = cob.altura_da_agua_em(i, ponto) {
                            z = z.max(h);
                        }
                    }
                }
            }
            (s, if z.is_finite() { z } else { 0.0 })
        })
        .collect()
}

/// Desenha lajes (com hachura de concreto), coberturas e escadas/rampas no corte vertical.
/// Retorna a maior cota `z` desenhada para ajustar o teto das cotas do corte.
///
/// A5: o corte é de um nível (`nivel`), e as cotas são relativas ao piso dele, como as paredes.
/// No corte do prédio (`predio`, formato 22) o nível não filtra: lajes, pilares, vigas, coberturas
/// e escadas de todos os níveis entram, na cota absoluta (a cobertura sobe com a cota do nível dela).
/// Só saem as lajes e as coberturas desse nível, e só as escadas que ligam ao nível.
/// O que o corte mostra da obra: um nível (com o nível de referência) ou o prédio inteiro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AlcanceDoCorte {
    Nivel(Option<Id<Nivel>>),
    Predio,
}

/// Cota do piso do nível de um objeto no corte: a absoluta no corte do prédio. No corte de um nível o
/// piso dele é o zero, e as alturas do objeto são relativas a ele.
fn cota_do_nivel_no_corte(projeto: &Projeto, nivel: Id<Nivel>, predio: bool) -> f64 {
    if predio {
        projeto.obter(nivel).map_or(0.0, |n| n.elevacao)
    } else {
        0.0
    }
}

pub(crate) fn desenhar_obra_no_corte(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    alcance: AlcanceDoCorte,
    a: P,
    b: P,
    h: impl Fn(f64) -> f64,
    intervalos_no_poligono: impl Fn(P, P, &Poligono) -> Vec<(f64, f64)>,
) -> f64 {
    let (nivel, predio) = match alcance {
        AlcanceDoCorte::Nivel(n) => (n, false),
        AlcanceDoCorte::Predio => (None, true),
    };
    let mut z_max = 0.0_f64;
    let escala = c.p.escala_valida();
    let dx_ab = b.0 - a.0;
    let dy_ab = b.1 - a.1;
    let comp_ab = dx_ab.hypot(dy_ab);
    if comp_ab <= TOL {
        return z_max;
    }
    let ux = dx_ab / comp_ab;
    let uy = dy_ab / comp_ab;

    // 1. Lajes cortadas pelo plano (com hachura de concreto).
    for (id, laje) in projeto.lajes().iter() {
        if !predio && nivel != Some(laje.nivel) {
            continue;
        }
        let pts: Vec<P> = laje.contorno.iter().map(|p| (p.x, p.y)).collect();
        let Some(pol) = Poligono::novo(pts) else {
            continue;
        };
        let intervalos = intervalos_no_poligono(a, b, &pol);
        if intervalos.is_empty() {
            continue;
        }
        // B2: os furos da laje (caixas de escada, shafts) tiram o seu trecho do corte; o que sobra
        // sai em um pedaço por lado. T3: cada trecho do corte (um contorno em L dá mais de um) sai
        // com os seus furos.
        let mut pedacos: Vec<(f64, f64)> = Vec::new();
        for &(t0, t1) in &intervalos {
            let mut sobra = vec![(t0, t1)];
            for furo in &laje.aberturas {
                let pts: Vec<P> = furo.iter().map(|p| (p.x, p.y)).collect();
                let Some(pol_furo) = Poligono::novo(pts) else {
                    continue;
                };
                for (f0, f1) in intervalos_no_poligono(a, b, &pol_furo) {
                    sobra = subtrair_intervalo(&sobra, f0.min(f1), f0.max(f1));
                }
            }
            pedacos.extend(sobra);
        }
        let z_topo = cota_do_nivel_no_corte(projeto, laje.nivel, predio) + laje.elevacao_topo;
        let z_base = z_topo - laje.espessura;
        z_max = z_max.max(z_topo);

        for (k, &(p0, p1)) in pedacos.iter().enumerate() {
            let (x0, x1) = (h(p0).min(h(p1)), h(p0).max(h(p1)));
            let ret = vec![(x0, z_base), (x1, z_base), (x1, z_topo), (x0, z_topo)];
            let id_c = c.id(id.uuid(), "laje.corte", k as u32);
            c.polilinha(id_c, camadas::LAJE, &ret, true);
            let id_h = c.id(id.uuid(), "laje.hachura", k as u32);
            c.hachura(
                id_h,
                camadas::HACHURA,
                &[ret],
                Padrao::Concreto {
                    espacamento: 1.5 * escala,
                },
            );
        }
    }

    // 1b. M9: pilares e vigas do nível, cortados pelo plano. Cada um sai do piso até a sua altura,
    // com o contorno em planta (pilar circular aproximado por um polígono de 32 lados). Só o contorno
    // do corte: o material não entra no desenho.
    for (id, pilar) in projeto.pilares().iter() {
        if !predio && nivel != Some(pilar.nivel) {
            continue;
        }
        let contorno = contorno_do_pilar(&pilar.perfil);
        let Some(pol) = Poligono::novo(contorno) else {
            continue;
        };
        let z0 = cota_do_nivel_no_corte(projeto, pilar.nivel, predio) + pilar.elevacao_base;
        let z1 = z0 + pilar.altura;
        z_max = z_max.max(z1);
        for (k, (p0, p1)) in intervalos_no_poligono(a, b, &pol).into_iter().enumerate() {
            let (x0, x1) = (h(p0).min(h(p1)), h(p0).max(h(p1)));
            let ret = vec![(x0, z0), (x1, z0), (x1, z1), (x0, z1)];
            let id_p = c.id(id.uuid(), "pilar.corte", k as u32);
            c.polilinha(id_p, camadas::PILAR, &ret, true);
        }
    }
    for (id, viga) in projeto.vigas().iter() {
        if !predio && nivel != Some(viga.nivel) {
            continue;
        }
        let Some(contorno) = contorno_da_viga(viga.inicio, viga.fim, viga.largura) else {
            continue;
        };
        let Some(pol) = Poligono::novo(contorno) else {
            continue;
        };
        let z0 = cota_do_nivel_no_corte(projeto, viga.nivel, predio) + viga.elevacao_base;
        let z1 = z0 + viga.altura;
        z_max = z_max.max(z1);
        for (k, (p0, p1)) in intervalos_no_poligono(a, b, &pol).into_iter().enumerate() {
            let (x0, x1) = (h(p0).min(h(p1)), h(p0).max(h(p1)));
            let ret = vec![(x0, z0), (x1, z0), (x1, z1), (x0, z1)];
            let id_v = c.id(id.uuid(), "viga.corte", k as u32);
            c.polilinha(id_v, camadas::VIGA, &ret, true);
        }
    }

    // 2. Coberturas cortadas pelo plano.
    for (id, cob) in projeto.coberturas().iter() {
        if !predio && nivel != Some(cob.nivel) {
            continue;
        }
        let Some(nivel_cob) = projeto.obter(cob.nivel) else {
            continue;
        };
        let pts: Vec<P> = cob.contorno.iter().map(|p| (p.x, p.y)).collect();
        let Some(pol) = Poligono::novo(pts) else {
            continue;
        };
        let intervalos = intervalos_no_poligono(a, b, &pol);
        if intervalos.is_empty() {
            continue;
        }
        // Relativa ao piso do nível cortado: a base da cobertura é o pé-direito dele.
        // No prédio, a base da cobertura é a cota absoluta do piso do nível dela mais o pé-direito.
        let cota_do_nivel = if predio { nivel_cob.elevacao } else { 0.0 };
        let z_base = cota_do_nivel + nivel_cob.pe_direito;
        // R3: o perfil é o do plano cortado, com a altura de cada água no ponto (não há mais
        // triângulo até a cumeeira). O beiral prolonga as pontas na altura delas.
        let plana = cob.contorno_nao_convexo_com_varias_aguas();
        let tem_indefinido = cob.aguas.iter().any(|ag| ag.caimento.is_none());
        // T3: cada trecho do corte sai com o seu perfil e as suas pontas (um contorno em L dá mais de
        // um). O aviso sai uma vez, sobre o primeiro trecho desenhado.
        let mut aviso_em: Option<(f64, f64)> = None;
        for (k, &(t0, t1)) in intervalos.iter().enumerate() {
            let k = k as u32;
            let (x0, x1) = (h(t0).min(h(t1)), h(t0).max(h(t1)));
            let perfil = perfil_da_cobertura_no_corte(cob, a, b, t0, t1);
            let mut topo: Vec<(f64, f64)> = perfil.iter().map(|&(t, z)| (h(t), z)).collect();
            topo.sort_by(|p, q| p.0.total_cmp(&q.0));
            // T1: o beiral prolonga o perfil cortado na inclinação dele, não no caimento da água.
            let mut topo = perfil_com_beiral(&topo, cob.beiral);
            topo.dedup_by(|p, q| (p.0 - q.0).abs() < 1e-6 && (p.1 - q.1).abs() < 1e-6);
            let z_topo_max = topo.iter().map(|p| p.1).fold(0.0_f64, f64::max);
            if topo.is_empty() {
                continue;
            }
            if aviso_em.is_none() {
                aviso_em = Some(((x0 + x1) * 0.5, z_topo_max));
            }
            // S4: a faixa do telhado: a linha de baixo (o plano da água, sobre a base) e, por cima, a
            // mesma linha com a espessura. O desvão embaixo fica vazio.
            let mut faixa: Vec<(f64, f64)> = topo.iter().map(|&(x, z)| (x, z_base + z)).collect();
            faixa.extend(
                topo.iter()
                    .rev()
                    .map(|&(x, z)| (x, z_base + z + ESPESSURA_TELHADO_MM)),
            );
            z_max = z_max.max(z_base + z_topo_max + ESPESSURA_TELHADO_MM);
            let id_cob = c.id(id.uuid(), "cobertura.corte", k);
            c.polilinha(id_cob, camadas::COBERTURA, &faixa, true);

            if let Some(h_plat) = cob.platibanda {
                let z_plat = z_base + h_plat;
                z_max = z_max.max(z_plat);
                let p_esq = vec![
                    (x0, z_base),
                    (x0 + 150.0, z_base),
                    (x0 + 150.0, z_plat),
                    (x0, z_plat),
                ];
                let p_dir = vec![
                    (x1 - 150.0, z_base),
                    (x1, z_base),
                    (x1, z_plat),
                    (x1 - 150.0, z_plat),
                ];
                let i0 = c.id(id.uuid(), "cobertura.platibanda", 2 * k);
                c.polilinha(i0, camadas::COBERTURA, &p_esq, true);
                let i1 = c.id(id.uuid(), "cobertura.platibanda", 2 * k + 1);
                c.polilinha(i1, camadas::COBERTURA, &p_dir, true);
            }
        }

        // S1: o aviso do contorno não convexo tem prioridade sobre o do caimento a definir.
        let aviso = if plana {
            Some("CONTORNO NÃO CONVEXO: CONFERIR")
        } else if tem_indefinido {
            Some("CAIMENTO A DEFINIR")
        } else {
            None
        };
        if let (Some(texto), Some((xm, z_topo_max))) = (aviso, aviso_em) {
            let id_t = c.id(id.uuid(), "cobertura.indefinido", 0);
            c.texto_centrado(
                id_t,
                (
                    xm,
                    z_base + z_topo_max + ESPESSURA_TELHADO_MM + 3.0 * escala,
                ),
                2.5 * escala,
                texto,
                0.0,
            );
        }
    }

    // 3. Escadas e rampas projetadas sobre o plano de corte.
    let elevacao_do_corte = if predio {
        0.0
    } else {
        nivel
            .and_then(|n| projeto.obter(n))
            .map_or(0.0, |n| n.elevacao)
    };
    for (id, esc) in projeto.escadas().iter() {
        if !predio
            && (nivel.is_none()
                || (nivel != Some(esc.nivel_saida) && nivel != Some(esc.nivel_chegada)))
        {
            continue;
        }
        let (Some(n_saida), Some(n_chegada)) = (
            projeto.obter(esc.nivel_saida),
            projeto.obter(esc.nivel_chegada),
        ) else {
            continue;
        };
        let z0 = n_saida.elevacao - elevacao_do_corte;
        let z1 = n_chegada.elevacao - elevacao_do_corte;
        if z1 <= z0 + TOL {
            continue;
        }
        let lista = trechos(&esc.caminho);
        let p_ini = lista[0].0;
        let p_fim = lista[lista.len() - 1].1;
        let t_ini = ((p_ini.x - a.0) * ux + (p_ini.y - a.1) * uy) / comp_ab;
        let t_fim = ((p_fim.x - a.0) * ux + (p_fim.y - a.1) * uy) / comp_ab;
        let x_ini = h(t_ini);
        let x_fim = h(t_fim);
        if (x_fim - x_ini).abs() <= TOL {
            continue;
        }
        z_max = z_max.max(z1);

        match esc.tipo {
            TipoDeEscada::Escada => {
                let degraus = esc.degraus.max(2) as usize;
                let dx = (x_fim - x_ini) / (degraus as f64);
                let dz = (z1 - z0) / (degraus as f64);
                let mut pts = Vec::with_capacity(degraus * 2 + 2);
                pts.push((x_ini, z0));
                for k in 0..degraus {
                    let xk = x_ini + (k as f64) * dx;
                    let zk1 = z0 + ((k + 1) as f64) * dz;
                    pts.push((xk, zk1));
                    pts.push((xk + dx, zk1));
                }
                let id_e = c.id(id.uuid(), "escada.corte", 0);
                c.polilinha(id_e, camadas::ESCADA, &pts, false);
            }
            TipoDeEscada::Rampa => {
                let pts = vec![
                    (x_ini, z0),
                    (x_fim, z1),
                    (x_fim, z1 - 150.0),
                    (x_ini, z0 - 150.0),
                ];
                let id_e = c.id(id.uuid(), "escada.corte", 0);
                c.polilinha(id_e, camadas::ESCADA, &pts, true);
            }
        }
    }

    z_max
}

/// Contorno em planta do pilar: o retângulo girado de `angulo_graus`, ou o polígono de 32 lados do
/// círculo.
fn contorno_do_pilar(perfil: &PerfilPilar) -> Vec<P> {
    match *perfil {
        PerfilPilar::Retangular {
            centro,
            largura,
            profundidade,
            angulo_graus,
        } => {
            let (sin, cos) = angulo_graus.to_radians().sin_cos();
            let (meia_l, meia_p) = (largura / 2.0, profundidade / 2.0);
            [
                (-meia_l, -meia_p),
                (meia_l, -meia_p),
                (meia_l, meia_p),
                (-meia_l, meia_p),
            ]
            .iter()
            .map(|&(dx, dy)| {
                (
                    centro.x + dx * cos - dy * sin,
                    centro.y + dx * sin + dy * cos,
                )
            })
            .collect()
        }
        PerfilPilar::Circular { centro, raio } => (0..32)
            .map(|i| {
                let ang = f64::from(i) * std::f64::consts::TAU / 32.0;
                (centro.x + raio * ang.cos(), centro.y + raio * ang.sin())
            })
            .collect(),
    }
}

/// Contorno em planta da viga: o retângulo de `largura` sobre o eixo de `inicio` a `fim`. Nulo
/// (sem comprimento) não tem contorno.
fn contorno_da_viga(inicio: PontoPlanta, fim: PontoPlanta, largura: f64) -> Option<Vec<P>> {
    let (dx, dy) = (fim.x - inicio.x, fim.y - inicio.y);
    let comp = dx.hypot(dy);
    if comp <= TOL {
        return None;
    }
    let (nx, ny) = (-dy / comp * largura / 2.0, dx / comp * largura / 2.0);
    Some(vec![
        (inicio.x + nx, inicio.y + ny),
        (fim.x + nx, fim.y + ny),
        (fim.x - nx, fim.y - ny),
        (inicio.x - nx, inicio.y - ny),
    ])
}
