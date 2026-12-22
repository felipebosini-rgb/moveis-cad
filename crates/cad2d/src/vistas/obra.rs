//! Desenho 2D dos objetos de obra em planta (escadas e rampas) e em corte (lajes, coberturas
//! e escadas/rampas).

use modelo::{
    CaminhoDaEscada, EscadaResolvida, Id, LanceResolvido, Nivel, PerfilPilar, PontoPlanta, Projeto,
    TipoDeEscada, resolver_escada,
};

use super::construtor::{Construtor, Padrao, camadas};
use super::geo::{P, Poligono, TOL, ponto_a_segmento};
use super::rotulos::{Etiqueta, RotuloCandidato};

/// Altura padrão do plano de corte em planta para interromper a escada (mm).
const ALTURA_CORTE_ESCADA_MM: f64 = 1500.0;
pub(crate) const ESPESSURA_TELHADO_MM: f64 = 120.0;
/// Espessura do patamar da escada no corte: a mesma do 3D (`vista3d`, `ESPESSURA_PATAMAR_MM`).
const ESPESSURA_PATAMAR_CORTE_MM: f64 = 150.0;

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

/// MEN-B: as duas pontas caem sobre uma mesma aresta do contorno do patamar. Só então a aresta do lance
/// que encosta nele sai da planta (ela já está desenhada pelo patamar). Se o patamar é menor que a largura,
/// ou o canto é oblíquo, a aresta do lance sobra além da do patamar e tem de sair.
fn sobre_mesma_aresta(contorno: &[P], p: P, q: P) -> bool {
    let n = contorno.len();
    (0..n).any(|i| {
        let (a, b) = (contorno[i], contorno[(i + 1) % n]);
        ponto_a_segmento(p, a, b).0 <= TOL && ponto_a_segmento(q, a, b).0 <= TOL
    })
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

/// O ponto do eixo em que a escada passa da altura `altura` (acima de `cota_saida`), na conta dos
/// lances (A): cada lance sobe do próprio z de saída ao de chegada, e a linha de corte cai onde o
/// lance que cobre essa altura passa por ela. `None` se a escada não chega a essa altura.
fn ponto_na_altura(lances: &[LanceResolvido], cota_saida: f64, altura: f64) -> Option<(P, P, P)> {
    for lance in lances {
        let comp = lance.comprimento();
        let (z_lo, z_hi) = (lance.z_saida - cota_saida, lance.z_chegada - cota_saida);
        if comp <= TOL || z_hi - z_lo <= TOL || altura < z_lo || altura > z_hi {
            continue;
        }
        let (dx, dy) = (lance.fim.x - lance.inicio.x, lance.fim.y - lance.inicio.y);
        let u = (dx / comp, dy / comp);
        let n = (-u.1, u.0);
        let frac = (altura - z_lo) / (z_hi - z_lo);
        let d = frac * comp;
        return Some(((lance.inicio.x + u.0 * d, lance.inicio.y + u.1 * d), u, n));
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
        // A: a mesma conta de lances do 3D, do corte e do IFC.
        let resolvida: EscadaResolvida = resolver_escada(esc, n_saida.elevacao, n_chegada.elevacao);
        let meia_l = esc.largura / 2.0;
        let base = id.uuid();

        // Contorno de cada lance útil, e o do patamar (L e U). Sem patamar (volta quase completa,
        // ou reta), sai o desenho de sempre, com os trechos inteiros.
        let contornos: Vec<(PontoPlanta, PontoPlanta)> = match resolvida.patamar {
            Some(_) => resolvida.lances.iter().map(|l| (l.inicio, l.fim)).collect(),
            None => lista.clone(),
        };
        // MEN-5: a aresta do lance que encosta no patamar é a própria aresta do patamar (o contorno dele),
        // então o contorno do lance sai sem ela: a linha do limite aparece uma vez só. MEN-B: só sai quando
        // as duas pontas dela caem numa mesma aresta do patamar (`sobre_mesma_aresta`); senão, desenha-se como antes.
        let com_patamar = resolvida.patamar.is_some();
        let ultimo_contorno = contornos.len().saturating_sub(1);
        let contorno_patamar: Vec<P> = resolvida
            .patamar
            .as_ref()
            .map(|pt| pt.contorno.iter().map(|q| (q.x, q.y)).collect())
            .unwrap_or_default();
        // Por lance: a aresta do fim foi omitida (usada para pular o último degrau, que é a mesma linha).
        let mut fim_omitido = vec![false; contornos.len()];
        for (ti, &(a, b)) in contornos.iter().enumerate() {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let comp = dx.hypot(dy);
            if comp <= TOL {
                continue;
            }
            let nx = -dy / comp * meia_l;
            let ny = dx / comp * meia_l;
            // Os quatro cantos: P0 (começo, lado +), P1 (fim, lado +), P2 (fim, lado -), P3 (começo, lado -).
            let p0 = (a.x + nx, a.y + ny);
            let p1 = (b.x + nx, b.y + ny);
            let p2 = (b.x - nx, b.y - ny);
            let p3 = (a.x - nx, a.y - ny);
            let sem_inicio = com_patamar && ti > 0 && sobre_mesma_aresta(&contorno_patamar, p3, p0);
            let sem_fim = com_patamar
                && ti < ultimo_contorno
                && sobre_mesma_aresta(&contorno_patamar, p1, p2);
            fim_omitido[ti] = sem_fim;
            let ident = c.id(base, "escada.contorno", ti as u32);
            match (sem_inicio, sem_fim) {
                (false, false) => {
                    c.polilinha(ident, camadas::ESCADA, &[p0, p1, p2, p3], true);
                }
                // Sem a aresta do fim (P1-P2): a polilinha aberta começa em P2.
                (false, true) => {
                    c.polilinha(ident, camadas::ESCADA, &[p2, p3, p0, p1], false);
                }
                // Sem a aresta do começo (P3-P0).
                (true, false) => {
                    c.polilinha(ident, camadas::ESCADA, &[p0, p1, p2, p3], false);
                }
                (true, true) => {
                    c.linha(ident, camadas::ESCADA, p0, p1);
                    let ident2 = c.id(base, "escada.contorno", ti as u32 + 100);
                    c.linha(ident2, camadas::ESCADA, p2, p3);
                }
            }
        }
        if let Some(patamar) = &resolvida.patamar {
            let pts: Vec<P> = patamar.contorno.iter().map(|q| (q.x, q.y)).collect();
            let ident = c.id(base, "escada.patamar", 0);
            c.polilinha(ident, camadas::ESCADA, &pts, true);
        }

        // Degraus (apenas para Escada): uma linha por aresta de piso, em cada lance, e a linha de
        // corte a 1500 mm.
        if esc.tipo == TipoDeEscada::Escada {
            let mut k_global = 0u32;
            for (li, lance) in resolvida.lances.iter().enumerate() {
                let comp = lance.comprimento();
                if lance.pisos == 0 || lance.piso <= TOL || comp <= TOL {
                    continue;
                }
                let (ux, uy) = (
                    (lance.fim.x - lance.inicio.x) / comp,
                    (lance.fim.y - lance.inicio.y) / comp,
                );
                let (nx, ny) = (-uy, ux);
                // MEN-5: o último degrau deste lance é o limite do patamar, que o contorno do patamar já
                // desenha: a linha de degrau não se repete ali. MEN-B: só quando a aresta do fim saiu.
                let no_patamar = fim_omitido.get(li).copied().unwrap_or(false);
                for j in 1..=lance.pisos {
                    k_global += 1;
                    if no_patamar && j == lance.pisos {
                        continue;
                    }
                    let d = f64::from(j) * lance.piso;
                    let p = (lance.inicio.x + ux * d, lance.inicio.y + uy * d);
                    let p0 = (p.0 - nx * meia_l, p.1 - ny * meia_l);
                    let p1 = (p.0 + nx * meia_l, p.1 + ny * meia_l);
                    let ident = c.id(base, "escada.degrau", k_global);
                    c.linha(ident, camadas::ESCADA, p0, p1);
                }
            }
            let corte_a_altura = (desnivel > ALTURA_CORTE_ESCADA_MM)
                .then(|| {
                    ponto_na_altura(&resolvida.lances, n_saida.elevacao, ALTURA_CORTE_ESCADA_MM)
                })
                .flatten();
            if let Some((p, u, n)) = corte_a_altura {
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
    // S1 ou S6 (telhado sem esqueleto reto): não tem inclinação calculada, sai plano na base.
    if cob.telhado_sem_esqueleto() {
        return vec![(t0, 0.0), (t1, 0.0)];
    }
    // A geometria sai da cópia de desenho: a água A DEFINIR entra com a média (decisão de 21/12/2026).
    let desenho = cob.para_o_desenho();
    let d = (b.0 - a.0, b.1 - a.1);
    let regioes: Vec<(usize, Vec<PontoPlanta>)> = (0..desenho.aguas.len())
        .filter_map(|i| desenho.regiao_da_agua(i).map(|r| (i, r)))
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
                desenho.altura_da_agua_em(i, no_plano(u)).unwrap_or(0.0),
                desenho.altura_da_agua_em(i, no_plano(v)).unwrap_or(0.0),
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
    // A geometria sai da cópia de desenho: a água A DEFINIR entra com a média (decisão de 21/12/2026).
    let desenho = cob.para_o_desenho();
    let regioes: Vec<(usize, Vec<PontoPlanta>)> = (0..desenho.aguas.len())
        .filter_map(|i| desenho.regiao_da_agua(i).map(|r| (i, r)))
        .collect();
    // As quebras são as do contorno afastado (o beiral), que é onde a silhueta muda de plano.
    let mut quebras: Vec<f64> = cob.contorno_afastado().iter().map(|&p| proj(p)).collect();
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
                        if let Some(h) = desenho.altura_da_agua_em(i, ponto) {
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
        // O corte cruza o contorno de desenho (com o beiral: das águas, ou da laje sem água), não o cru.
        let pts: Vec<P> = cob
            .contorno_de_desenho()
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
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
        // triângulo até a cumeeira). O beiral já está nas regiões (R2), então não prolonga as pontas.
        let plana = cob.telhado_sem_esqueleto();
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
            // R2: o perfil já vem do contorno afastado (o beiral desce nas regiões), então não se
            // prolonga de novo: o corte segue o mesmo plano do 3D, até a borda do beiral.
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

        // S1 e S6: o aviso do contorno não convexo (ou da beira cortando) tem prioridade sobre o do caimento a definir.
        let aviso = if plana {
            // S1 mantém o texto de sempre; S6 (beira que corta o contorno) tem o seu.
            Some(if cob.contorno_nao_convexo_com_varias_aguas() {
                "CONTORNO NÃO CONVEXO: CONFERIR"
            } else {
                "BEIRA CORTA O CONTORNO: CONFERIR"
            })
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
        // BLOQ-1: sem guarda pela distância começo-fim. No U alinhado começo e fim caem no mesmo x, e
        // a escada inteira saía em branco. Cada lance decide sozinho (abaixo), inclusive o nulo.
        z_max = z_max.max(z1);

        // A: cada lance útil é projetado no plano, com a conta de lances (`resolver_escada`).
        let resolvida = resolver_escada(esc, n_saida.elevacao, n_chegada.elevacao);
        let t_do = |p: PontoPlanta| ((p.x - a.0) * ux + (p.y - a.1) * uy) / comp_ab;
        for (i, lance) in resolvida.lances.iter().enumerate() {
            let xl0 = h(t_do(lance.inicio));
            let xl1 = h(t_do(lance.fim));
            let zb = lance.z_saida - elevacao_do_corte;
            let ze = lance.z_chegada - elevacao_do_corte;
            let comp = lance.comprimento();
            let ind = i as u32;
            if comp <= TOL {
                continue;
            }
            // IMP-1: perfil ou vista de frente pela projeção. O avanço de cada piso no plano é
            // `|xl1 - xl0| / n`, e o piso real é `comp / n`: abaixo de 1/4, o lance está quase
            // perpendicular ao corte e sai de frente. Assim um desvio pequeno não apaga a largura.
            let avanco = (xl1 - xl0).abs();
            let de_frente = avanco < comp / 4.0;
            if !de_frente {
                // Lance que corre ao longo do corte: o perfil em degraus, com os pisos certos e o
                // último espelho chegando em `ze`, sem piso depois dele.
                let x_em = |s: f64| xl0 + (xl1 - xl0) * s;
                match esc.tipo {
                    TipoDeEscada::Escada => {
                        let mut pts = vec![(xl0, zb)];
                        if lance.pisos == 0 || comp <= TOL {
                            pts.push((xl1, zb));
                        } else {
                            let e = resolvida.espelho;
                            for k in 1..=lance.pisos {
                                let s0 = f64::from(k - 1) * lance.piso / comp;
                                let s1 = (f64::from(k) * lance.piso / comp).min(1.0);
                                let zk = zb + f64::from(k) * e;
                                pts.push((x_em(s0), zk));
                                pts.push((x_em(s1), zk));
                            }
                            pts.push((xl1, ze));
                        }
                        let id_e = c.id(id.uuid(), "escada.corte", ind);
                        c.polilinha(id_e, camadas::ESCADA, &pts, false);
                    }
                    TipoDeEscada::Rampa => {
                        let pts = vec![(xl0, zb), (xl1, ze), (xl1, ze - 150.0), (xl0, zb - 150.0)];
                        let id_e = c.id(id.uuid(), "escada.corte", ind);
                        c.polilinha(id_e, camadas::ESCADA, &pts, true);
                    }
                }
            } else {
                // Lance quase perpendicular ao plano: vista de frente, com a largura projetada da escada
                // (`largura * |sen|`) mais a do comprimento (`comp * |cos|`, que é `avanco`), e uma
                // linha horizontal por espelho.
                let (ul_x, ul_y) = (
                    (lance.fim.x - lance.inicio.x) / comp,
                    (lance.fim.y - lance.inicio.y) / comp,
                );
                let seno = cruz((ul_x, ul_y), (ux, uy)).abs();
                let meia_vista = (esc.largura * seno + avanco) / 2.0;
                let xc = (xl0 + xl1) / 2.0;
                let pts = vec![
                    (xc - meia_vista, zb),
                    (xc + meia_vista, zb),
                    (xc + meia_vista, ze),
                    (xc - meia_vista, ze),
                ];
                let id_e = c.id(id.uuid(), "escada.corte", ind);
                c.polilinha(id_e, camadas::ESCADA, &pts, true);
                if esc.tipo == TipoDeEscada::Escada && lance.pisos > 0 {
                    for k in 1..=lance.pisos + 1 {
                        let zk = (zb + f64::from(k) * resolvida.espelho).min(ze);
                        let id_l = c.id(id.uuid(), "escada.espelho", ind * 100 + k);
                        c.linha(
                            id_l,
                            camadas::ESCADA,
                            (xc - meia_vista, zk),
                            (xc + meia_vista, zk),
                        );
                    }
                }
            }
        }

        // Patamar (L e U): retângulo com a espessura do 3D, entre o menor e o maior x dos pontos dele.
        if let Some(patamar) = &resolvida.patamar {
            let xs: Vec<f64> = patamar.contorno.iter().map(|q| h(t_do(*q))).collect();
            let x0 = xs.iter().copied().fold(f64::INFINITY, f64::min);
            let x1 = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let zt = patamar.z - elevacao_do_corte;
            if x1 - x0 > TOL {
                let pts = vec![
                    (x0, zt - ESPESSURA_PATAMAR_CORTE_MM),
                    (x1, zt - ESPESSURA_PATAMAR_CORTE_MM),
                    (x1, zt),
                    (x0, zt),
                ];
                let id_p = c.id(id.uuid(), "escada.patamar", 0);
                c.polilinha(id_p, camadas::ESCADA, &pts, true);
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

#[cfg(test)]
mod testes_perfil_reentrante {
    use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta};

    use super::perfil_da_cobertura_no_corte;

    /// L no sentido anti-horário, com o reentrante em (4000, 4000), e uma água na aresta de baixo
    /// (0, 0) -> (10000, 0), beiral 600 mm, caimento 30%.
    fn cobertura_em_l() -> Cobertura {
        let contorno: Vec<PontoPlanta> = [
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 4_000.0),
            (4_000.0, 4_000.0),
            (4_000.0, 10_000.0),
            (0.0, 10_000.0),
        ]
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
        Cobertura {
            nivel: Id::<Nivel>::novo(),
            contorno,
            aguas: vec![Agua {
                aresta_baixa: (0, 1),
                caimento: Some(30.0),
            }],
            beiral: 600.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        }
    }

    /// Altura do perfil (pontos `(x, altura)` em ordem de x) na abscissa `x`, por interpolação
    /// linear entre as quebras. Fora do intervalo do perfil, zero.
    fn altura_em(perfil: &[(f64, f64)], x: f64) -> f64 {
        perfil
            .windows(2)
            .find(|w| x >= w[0].0 && x <= w[1].0)
            .map_or(0.0, |w| {
                let (x0, z0) = w[0];
                let (x1, z1) = w[1];
                if (x1 - x0).abs() < 1e-12 {
                    z1
                } else {
                    z0 + (z1 - z0) * (x - x0) / (x1 - x0)
                }
            })
    }

    /// Corte horizontal y = 7000 de x = -1000 a x = 11000 no L: a altura é 7000 x 30% = 2100 mm
    /// só entre x = 0 e x = 4000 (dentro da região da água), e zero no vão do L (x de 4000 a
    /// 11000). Amostras fora das quebras, em x = -950 + 100 k.
    #[test]
    fn corte_no_l_so_tem_altura_dentro_da_regiao() {
        let cob = cobertura_em_l();
        let (a, b) = ((-1_000.0, 7_000.0), (11_000.0, 7_000.0));
        let perfil_t = perfil_da_cobertura_no_corte(&cob, a, b, 0.0, 1.0);
        // Converte a fração do corte em x (o corte é horizontal, então x = a.x + t (b.x - a.x)).
        let perfil: Vec<(f64, f64)> = perfil_t
            .iter()
            .map(|&(t, z)| (a.0 + t * (b.0 - a.0), z))
            .collect();
        let mut dentro = 0;
        for k in 0..=120 {
            let x = -950.0 + 100.0 * f64::from(k);
            if x > 11_000.0 {
                break;
            }
            let z = altura_em(&perfil, x);
            if x > 0.0 && x < 4_000.0 {
                assert!((z - 2_100.0).abs() < 1e-6, "x = {x}: altura {z}");
                dentro += 1;
            } else {
                assert!(z.abs() < 1e-9, "x = {x}: altura {z} fora da região");
            }
        }
        assert!(dentro >= 40, "amostras dentro da região: {dentro}");
    }

    /// S6: a aresta de beiral (10000, 4000) -> (4000, 4000) corta o contorno (a coluna do L fica do
    /// lado de fora da reta). Telhado sem esqueleto: o corte sai plano, com altura zero em todo o
    /// perfil, e não sobe a água.
    #[test]
    fn corte_com_beira_cortando_o_contorno_sai_plano() {
        let mut cob = cobertura_em_l();
        cob.aguas[0].aresta_baixa = (2, 3);
        assert!(cob.beira_corta_o_contorno());
        let (a, b) = ((-1_000.0, 7_000.0), (11_000.0, 7_000.0));
        let perfil = perfil_da_cobertura_no_corte(&cob, a, b, 0.0, 1.0);
        assert!(!perfil.is_empty());
        for &(t, z) in &perfil {
            assert!(
                z.abs() < 1e-9,
                "t = {t}: altura {z} num telhado sem esqueleto"
            );
        }
    }
}

#[cfg(test)]
mod testes_agua_a_definir {
    use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta};

    use super::{perfil_da_cobertura_no_corte, silhueta_da_cobertura};

    /// Retângulo de 10 x 6 m com quatro águas: sul a 20% (aresta 0), leste a 30% (1), norte a 40% (2)
    /// e oeste A DEFINIR (3). Com os três definidos, a média é 30%, e é a que a água oeste usa.
    fn cobertura_com_a_definir() -> Cobertura {
        let contorno = vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(10_000.0, 0.0),
            PontoPlanta::novo(10_000.0, 6_000.0),
            PontoPlanta::novo(0.0, 6_000.0),
        ];
        let caimentos = [Some(20.0), Some(30.0), Some(40.0), None];
        Cobertura {
            nivel: Id::<Nivel>::novo(),
            contorno,
            aguas: caimentos
                .iter()
                .enumerate()
                .map(|(i, &caimento)| Agua {
                    aresta_baixa: (i, (i + 1) % 4),
                    caimento,
                })
                .collect(),
            beiral: 600.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        }
    }

    /// Altura do perfil (pontos `(t, altura)` em ordem de t) no parâmetro `t`, por interpolação linear.
    fn altura_em(perfil: &[(f64, f64)], t: f64) -> f64 {
        perfil
            .windows(2)
            .find(|w| t >= w[0].0 && t <= w[1].0)
            .map_or(0.0, |w| {
                let (t0, z0) = w[0];
                let (t1, z1) = w[1];
                if (t1 - t0).abs() < 1e-12 {
                    z1
                } else {
                    z0 + (z1 - z0) * (t - t0) / (t1 - t0)
                }
            })
    }

    /// Corte em y = 3000 de x = -1000 a x = 11000. No trecho da água oeste (de x = -600 até a divisa
    /// com a sul, em x = 2000) a altura é 30% da distância à aresta oeste: em x = 1000, 300 mm. Antes, a
    /// água A DEFINIR dava 0 nesse trecho (sem a média).
    #[test]
    fn corte_da_agua_a_definir_sobe_com_a_media_e_nao_fica_em_zero() {
        let cob = cobertura_com_a_definir();
        let (a, b) = ((-1_000.0, 3_000.0), (11_000.0, 3_000.0));
        let perfil = perfil_da_cobertura_no_corte(&cob, a, b, 0.0, 1.0);
        // t é a fração de a -> b: x = -1000 + 12000 t, então x = 1000 cai em t = 1/6.
        let z = altura_em(&perfil, 1.0 / 6.0);
        assert!(
            (z - 300.0).abs() < 1e-6,
            "altura da água A DEFINIR em x = 1000: {z}"
        );
    }

    /// Fachada (projeção sobre x): a silhueta em x = 1000 é a da água oeste, 300 mm, e não zero. A
    /// silhueta é linear entre as amostras desse trecho, então a interpolação é exata.
    #[test]
    fn silhueta_da_agua_a_definir_sobe_com_a_media() {
        let cob = cobertura_com_a_definir();
        let silhueta = silhueta_da_cobertura(&cob, (1.0, 0.0));
        // A silhueta é indexada por s (a abscissa), não por t: interpola-se no trecho que contém x = 1000.
        let z_em_1000 = silhueta
            .windows(2)
            .find(|w| 1_000.0 >= w[0].0 && 1_000.0 <= w[1].0)
            .map_or(f64::NAN, |w| {
                let ((s0, z0), (s1, z1)) = (w[0], w[1]);
                z0 + (z1 - z0) * (1_000.0 - s0) / (s1 - s0)
            });
        assert!(
            (z_em_1000 - 300.0).abs() < 1e-6,
            "silhueta da água A DEFINIR em x = 1000: {z_em_1000}"
        );
    }
}
