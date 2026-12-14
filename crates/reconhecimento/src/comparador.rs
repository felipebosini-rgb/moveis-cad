//! Comparador de [`Proposta`] contra [`Gabarito`] e métricas agregadas (etapa D0).
//!
//! Regras de casamento:
//! - **Parede:** eixos paralelos (até 1°), distância entre eixos ≤ 20 mm, sobreposição ≥ 90% do
//!   menor, espessura com diferença ≤ 10 mm.
//! - **Abertura:** mesma parede casada, tipo igual, centro a ≤ 30 mm, largura com diferença ≤ 10 mm;
//!   sentido conta à parte.
//! - **Cômodo:** contornos com sobreposição de área ≥ 95% (interseção / união) e nome igual sem
//!   acento e sem caixa.

use std::fmt::Write as _;

use modelo::{LadoPorta, PontoPlanta, SentidoAbertura};

use crate::gabarito::{AberturaGabarito, ComodoGabarito, Gabarito, ParedeGabarito};
use crate::normalizacao::{normalizar_identificador, normalizar_nome_comodo};
use crate::tipos::{AberturaProposta, Certeza, ComodoProposto, ParedeProposta, Proposta};

/// Limites exatos definidos na especificação D0.
const TOL_ANGULO_GRAUS: f64 = 1.0;
const TOL_DIST_EIXO_MM: f64 = 20.0;
const MIN_SOBREPOSICAO_PAREDE: f64 = 0.90;
const TOL_ESPESSURA_MM: f64 = 10.0;
const TOL_CENTRO_ABERTURA_MM: f64 = 30.0;
const TOL_LARGURA_ABERTURA_MM: f64 = 10.0;
const MIN_IOU_COMODO: f64 = 0.95;

/// Métricas agregadas para um tipo de item (paredes, aberturas ou cômodos).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetricaTipo {
    pub gabarito: usize,
    pub propostos: usize,
    pub casados: usize,
    /// Itens marcados como [`Certeza::Duvida`] que casaram com o gabarito.
    pub duvidas_certas: usize,
    /// Itens marcados como [`Certeza::Certo`] que NÃO casaram com o gabarito (pior erro).
    pub certos_errados: usize,
}

impl MetricaTipo {
    /// Precisão = casados / propostos (100% se ambos são 0; 0% se propostos > 0 e casados == 0).
    pub fn precisao(&self) -> f64 {
        if self.propostos == 0 {
            if self.gabarito == 0 { 1.0 } else { 0.0 }
        } else {
            self.casados as f64 / self.propostos as f64
        }
    }

    /// Revocação = casados / gabarito (100% se ambos são 0; 0% se gabarito > 0 e casados == 0).
    pub fn revocacao(&self) -> f64 {
        if self.gabarito == 0 {
            if self.propostos == 0 { 1.0 } else { 0.0 }
        } else {
            self.casados as f64 / self.gabarito as f64
        }
    }

    /// Soma métricas de outro desenho (agregação).
    pub fn somar(&mut self, outro: &Self) {
        self.gabarito += outro.gabarito;
        self.propostos += outro.propostos;
        self.casados += outro.casados;
        self.duvidas_certas += outro.duvidas_certas;
        self.certos_errados += outro.certos_errados;
    }
}

/// Resultado completo da comparação de uma ou mais propostas contra seus gabaritos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultadoComparacao {
    pub paredes: MetricaTipo,
    pub aberturas: MetricaTipo,
    pub comodos: MetricaTipo,
    /// Escadas (D6): mesmo número de degraus e começo a até 50 mm do ponto do gabarito.
    pub escadas: MetricaTipo,
    /// Pontos de instalação (D6): mesmo tipo e a até 50 mm do ponto do gabarito.
    pub pontos: MetricaTipo,
    /// Pavimentos (D6): casam pelas paredes do gabarito (ou pelo nome e ordem, sem paredes).
    pub pavimentos: MetricaTipo,
    pub sentidos_avaliados: usize,
    pub sentidos_certos: usize,
}

impl ResultadoComparacao {
    /// Soma outro resultado (para acumular vários desenhos na ferramenta `medir`).
    pub fn somar(&mut self, outro: &Self) {
        self.paredes.somar(&outro.paredes);
        self.aberturas.somar(&outro.aberturas);
        self.comodos.somar(&outro.comodos);
        self.escadas.somar(&outro.escadas);
        self.pontos.somar(&outro.pontos);
        self.pavimentos.somar(&outro.pavimentos);
        self.sentidos_avaliados += outro.sentidos_avaliados;
        self.sentidos_certos += outro.sentidos_certos;
    }

    /// Total de itens `Certo` errados somando os três tipos.
    pub fn total_certos_errados(&self) -> usize {
        self.paredes.certos_errados + self.aberturas.certos_errados + self.comodos.certos_errados
    }

    /// Total de itens propostos somando os três tipos.
    pub fn total_propostos(&self) -> usize {
        self.paredes.propostos + self.aberturas.propostos + self.comodos.propostos
    }

    /// Fração de `Certo` errados sobre o total de itens propostos.
    pub fn taxa_certos_errados(&self) -> f64 {
        let total = self.total_propostos();
        if total == 0 {
            0.0
        } else {
            self.total_certos_errados() as f64 / total as f64
        }
    }
}

/// Compara uma [`Proposta`] com seu [`Gabarito`] aplicando exatamente as regras de casamento do D0.
pub fn comparar_proposta(proposta: &Proposta, gabarito: &Gabarito) -> ResultadoComparacao {
    let mut res = ResultadoComparacao::default();

    // 1. Paredes: gera candidatos que atendem todas as tolerâncias e casa 1-para-1 por melhor pontuação.
    let mut cand_paredes: Vec<(usize, usize, f64, bool)> = Vec::new();
    for (ip, p) in proposta.paredes.iter().enumerate() {
        for (ig, g) in gabarito.paredes.iter().enumerate() {
            if let Some((custo, invertida)) = avaliar_parede(p, g) {
                cand_paredes.push((ip, ig, custo, invertida));
            }
        }
    }
    cand_paredes.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));

    let mut parede_prop_para_gab: Vec<Option<(usize, bool)>> = vec![None; proposta.paredes.len()];
    let mut parede_gab_usada = vec![false; gabarito.paredes.len()];
    for (ip, ig, _, invertida) in cand_paredes {
        if parede_prop_para_gab[ip].is_none() && !parede_gab_usada[ig] {
            parede_prop_para_gab[ip] = Some((ig, invertida));
            parede_gab_usada[ig] = true;
        }
    }

    res.paredes.gabarito = gabarito.paredes.len();
    res.paredes.propostos = proposta.paredes.len();
    for (ip, p) in proposta.paredes.iter().enumerate() {
        if parede_prop_para_gab[ip].is_some() {
            res.paredes.casados += 1;
            if p.certeza == Certeza::Duvida {
                res.paredes.duvidas_certas += 1;
            }
        } else if p.certeza == Certeza::Certo {
            res.paredes.certos_errados += 1;
        }
    }

    // 2. Aberturas: mesma parede casada, mesmo tipo, centro ≤ 30 mm, largura ≤ 10 mm.
    let mut cand_aberturas: Vec<(usize, usize, f64, bool)> = Vec::new();
    for (ip, ap) in proposta.aberturas.iter().enumerate() {
        let Some(Some((ig_parede, invertida))) = parede_prop_para_gab.get(ap.parede) else {
            continue;
        };
        let parede_p = &proposta.paredes[ap.parede];
        for (ig, ag) in gabarito.aberturas.iter().enumerate() {
            if ag.parede != *ig_parede {
                continue;
            }
            let Some(parede_g) = gabarito.paredes.get(ag.parede) else {
                continue;
            };
            if let Some(custo) = avaliar_abertura(ap, parede_p, ag, parede_g) {
                cand_aberturas.push((ip, ig, custo, *invertida));
            }
        }
    }
    cand_aberturas.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));

    let mut ab_prop_casada: Vec<Option<(usize, bool)>> = vec![None; proposta.aberturas.len()];
    let mut ab_gab_usada = vec![false; gabarito.aberturas.len()];
    for (ip, ig, _, invertida) in cand_aberturas {
        if ab_prop_casada[ip].is_none() && !ab_gab_usada[ig] {
            ab_prop_casada[ip] = Some((ig, invertida));
            ab_gab_usada[ig] = true;
        }
    }

    res.aberturas.gabarito = gabarito.aberturas.len();
    res.aberturas.propostos = proposta.aberturas.len();
    for (ip, ap) in proposta.aberturas.iter().enumerate() {
        if let Some((ig, invertida)) = ab_prop_casada[ip] {
            res.aberturas.casados += 1;
            if ap.certeza == Certeza::Duvida {
                res.aberturas.duvidas_certas += 1;
            }
            let ag = &gabarito.aberturas[ig];
            if let Some(esperado) = ag.sentido {
                res.sentidos_avaliados += 1;
                let obtido = ap
                    .sentido
                    .map(|s| if invertida { inverter_sentido(s) } else { s });
                if obtido == Some(esperado) {
                    res.sentidos_certos += 1;
                }
            }
        } else if ap.certeza == Certeza::Certo {
            res.aberturas.certos_errados += 1;
        }
    }

    // 3. Cômodos: nome igual sem acento/caixa e IoU de área ≥ 95%.
    let mut cand_comodos: Vec<(usize, usize, f64)> = Vec::new();
    for (ip, cp) in proposta.comodos.iter().enumerate() {
        for (ig, cg) in gabarito.comodos.iter().enumerate() {
            if let Some(iou) = avaliar_comodo(cp, cg) {
                cand_comodos.push((ip, ig, 1.0 - iou));
            }
        }
    }
    cand_comodos.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));

    let mut com_prop_casado = vec![false; proposta.comodos.len()];
    let mut com_gab_usado = vec![false; gabarito.comodos.len()];
    for (ip, ig, _) in cand_comodos {
        if !com_prop_casado[ip] && !com_gab_usado[ig] {
            com_prop_casado[ip] = true;
            com_gab_usado[ig] = true;
        }
    }

    res.comodos.gabarito = gabarito.comodos.len();
    res.comodos.propostos = proposta.comodos.len();
    for (ip, cp) in proposta.comodos.iter().enumerate() {
        if com_prop_casado[ip] {
            res.comodos.casados += 1;
            if cp.certeza == Certeza::Duvida {
                res.comodos.duvidas_certas += 1;
            }
        } else if cp.certeza == Certeza::Certo {
            res.comodos.certos_errados += 1;
        }
    }

    // 4. Escadas (D6): mesmo número de degraus e começo a até 50 mm do ponto do gabarito. Sem
    // ponto no gabarito, a escada casa só pelos degraus.
    let mut cand_escadas: Vec<(usize, usize, f64)> = Vec::new();
    for (ie, e) in proposta.escadas.iter().enumerate() {
        let inicio = inicio_do_caminho(&e.caminho);
        for (ig, g) in gabarito.escadas.iter().enumerate() {
            if e.degraus != g.degraus {
                continue;
            }
            let dist = g.ponto.map_or(0.0, |pg| distancia(inicio, pg));
            if dist <= TOL_POSICAO_MM {
                cand_escadas.push((ie, ig, dist));
            }
        }
    }
    let escadas_casadas = casar_um_a_um(
        &cand_escadas,
        proposta.escadas.len(),
        gabarito.escadas.len(),
    );
    res.escadas = metrica_de_casamento(
        gabarito.escadas.len(),
        proposta.escadas.iter().map(|e| e.certeza),
        &escadas_casadas,
    );

    // 5. Pontos (D6): mesmo tipo e a até 50 mm do ponto do gabarito.
    let mut cand_pontos: Vec<(usize, usize, f64)> = Vec::new();
    for (ip, pp) in proposta.pontos.iter().enumerate() {
        for (ig, pg) in gabarito.pontos.iter().enumerate() {
            if pp.tipo != pg.tipo {
                continue;
            }
            let dist = distancia(pp.ponto, pg.ponto);
            if dist <= TOL_POSICAO_MM {
                cand_pontos.push((ip, ig, dist));
            }
        }
    }
    let pontos_casados = casar_um_a_um(&cand_pontos, proposta.pontos.len(), gabarito.pontos.len());
    res.pontos = metrica_de_casamento(
        gabarito.pontos.len(),
        proposta.pontos.iter().map(|p| p.certeza),
        &pontos_casados,
    );

    // 6. Pavimentos (D6). Com paredes no gabarito, casa quando as paredes do pavimento casam nos
    // dois sentidos (pelo menos 90%); as paredes de um pavimento são as da proposta cujo ponto
    // médio cai no contorno dele. Sem paredes no gabarito, casa pelo nome e pela ordem.
    let mut cand_pavimentos: Vec<(usize, usize, f64)> = Vec::new();
    for (ip, pp) in proposta.pavimentos.iter().enumerate() {
        let do_pavimento: Vec<&ParedeProposta> = proposta
            .paredes
            .iter()
            .filter(|p| {
                let meio =
                    PontoPlanta::novo(0.5 * (p.inicio.x + p.fim.x), 0.5 * (p.inicio.y + p.fim.y));
                modelo::ponto_no_poligono(meio, &pp.contorno)
            })
            .collect();
        for (ig, pg) in gabarito.pavimentos.iter().enumerate() {
            if pg.paredes.is_empty() {
                let mesmo_nome =
                    normalizar_identificador(&pp.nome) == normalizar_identificador(&pg.nome);
                if mesmo_nome && pp.ordem == pg.ordem {
                    cand_pavimentos.push((ip, ig, 0.0));
                }
                continue;
            }
            let gab_casadas = pg
                .paredes
                .iter()
                .filter(|g| do_pavimento.iter().any(|p| avaliar_parede(p, g).is_some()))
                .count();
            let prop_casadas = do_pavimento
                .iter()
                .filter(|p| pg.paredes.iter().any(|g| avaliar_parede(p, g).is_some()))
                .count();
            let revocacao = gab_casadas as f64 / pg.paredes.len() as f64;
            let precisao = if do_pavimento.is_empty() {
                0.0
            } else {
                prop_casadas as f64 / do_pavimento.len() as f64
            };
            if revocacao >= 0.9 && precisao >= 0.9 {
                cand_pavimentos.push((ip, ig, 1.0 - revocacao.min(precisao)));
            }
        }
    }
    let pavimentos_casados = casar_um_a_um(
        &cand_pavimentos,
        proposta.pavimentos.len(),
        gabarito.pavimentos.len(),
    );
    res.pavimentos = metrica_de_casamento(
        gabarito.pavimentos.len(),
        proposta.pavimentos.iter().map(|p| p.certeza),
        &pavimentos_casados,
    );

    res
}

/// Tolerância de posição (escada e ponto de instalação), em mm.
const TOL_POSICAO_MM: f64 = 50.0;

fn distancia(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Começo do caminho da escada (saída).
fn inicio_do_caminho(c: &modelo::CaminhoDaEscada) -> PontoPlanta {
    match c {
        modelo::CaminhoDaEscada::Reta { inicio, .. }
        | modelo::CaminhoDaEscada::EmL { inicio, .. }
        | modelo::CaminhoDaEscada::EmU { inicio, .. } => *inicio,
    }
}

/// Casamento 1 para 1 guloso por menor custo (empate: índices). Devolve, para cada item
/// proposto, o índice do item do gabarito casado.
fn casar_um_a_um(cands: &[(usize, usize, f64)], n_prop: usize, n_gab: usize) -> Vec<Option<usize>> {
    let mut ordenados = cands.to_vec();
    ordenados.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));
    let mut casado = vec![None; n_prop];
    let mut gab_usado = vec![false; n_gab];
    for (ip, ig, _) in ordenados {
        if casado[ip].is_none() && !gab_usado[ig] {
            casado[ip] = Some(ig);
            gab_usado[ig] = true;
        }
    }
    casado
}

fn metrica_de_casamento(
    n_gabarito: usize,
    certezas: impl Iterator<Item = Certeza>,
    casados: &[Option<usize>],
) -> MetricaTipo {
    let mut m = MetricaTipo {
        gabarito: n_gabarito,
        ..MetricaTipo::default()
    };
    for (i, certeza) in certezas.enumerate() {
        m.propostos += 1;
        if casados[i].is_some() {
            m.casados += 1;
            if certeza == Certeza::Duvida {
                m.duvidas_certas += 1;
            }
        } else if certeza == Certeza::Certo {
            m.certos_errados += 1;
        }
    }
    m
}

/// Formata exclusivamente a tabela agregada de contagens e porcentagens (sem nenhum nome de
/// arquivo, camada ou texto do desenho).
pub fn formatar_tabela_agregada(res: &ResultadoComparacao, total_arquivos: usize) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Desenhos avaliados: {total_arquivos}");
    let _ = writeln!(
        s,
        "{:<10} {:>6} {:>6} {:>6} {:>8} {:>9} {:>8} {:>9}",
        "Tipo", "Gab", "Prop", "Cas", "Prec%", "Revoc%", "DuvCerta", "CertErro"
    );
    for (rotulo, m) in [
        ("Paredes", &res.paredes),
        ("Aberturas", &res.aberturas),
        ("Cômodos", &res.comodos),
        ("Escadas", &res.escadas),
        ("Pontos", &res.pontos),
        ("Pavimentos", &res.pavimentos),
    ] {
        let _ = writeln!(
            s,
            "{:<10} {:>6} {:>6} {:>6} {:>7.1}% {:>8.1}% {:>8} {:>9}",
            rotulo,
            m.gabarito,
            m.propostos,
            m.casados,
            m.precisao() * 100.0,
            m.revocacao() * 100.0,
            m.duvidas_certas,
            m.certos_errados,
        );
    }
    if res.sentidos_avaliados > 0 {
        let pct = (res.sentidos_certos as f64 / res.sentidos_avaliados as f64) * 100.0;
        let _ = writeln!(
            s,
            "Sentidos de abertura: {}/{} ({:.1}%)",
            res.sentidos_certos, res.sentidos_avaliados, pct
        );
    }
    let _ = writeln!(
        s,
        "Certo errado total: {}/{} ({:.2}%)",
        res.total_certos_errados(),
        res.total_propostos(),
        res.taxa_certos_errados() * 100.0
    );
    s
}

/// Avalia se `p` casa com `g`. Devolve `Some((custo, eixo_invertido))` se passar em todos os limites.
fn avaliar_parede(p: &ParedeProposta, g: &ParedeGabarito) -> Option<(f64, bool)> {
    let dif_esp = (p.espessura - g.espessura).abs();
    if dif_esp > TOL_ESPESSURA_MM + 1e-9 {
        return None;
    }

    let (dx_p, dy_p) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
    let (dx_g, dy_g) = (g.fim.x - g.inicio.x, g.fim.y - g.inicio.y);
    let comp_p = dx_p.hypot(dy_p);
    let comp_g = dx_g.hypot(dy_g);
    if comp_p <= 1e-6 || comp_g <= 1e-6 {
        return None;
    }

    let (ux_p, uy_p) = (dx_p / comp_p, dy_p / comp_p);
    let (ux_g, uy_g) = (dx_g / comp_g, dy_g / comp_g);
    let dot = ux_p * ux_g + uy_p * uy_g;
    let angulo = dot.abs().clamp(0.0, 1.0).acos().to_degrees();
    if angulo > TOL_ANGULO_GRAUS + 1e-9 {
        return None;
    }
    let invertida = dot < 0.0;

    // Projeta os extremos de `p` no eixo de `g`.
    let proj = |pt: PontoPlanta| (pt.x - g.inicio.x) * ux_g + (pt.y - g.inicio.y) * uy_g;
    let (t0, t1) = (proj(p.inicio), proj(p.fim));
    let (p_min, p_max) = (t0.min(t1), t0.max(t1));
    let sobrep = (p_max.min(comp_g) - p_min.max(0.0)).max(0.0);
    let menor = comp_p.min(comp_g);
    if sobrep + 1e-9 < MIN_SOBREPOSICAO_PAREDE * menor {
        return None;
    }

    // Distância perpendicular do ponto médio do trecho sobreposto até o eixo de `g`.
    let t_med = 0.5 * (p_min.max(0.0) + p_max.min(comp_g));
    let frac = if (t1 - t0).abs() > 1e-9 {
        ((t_med - t0) / (t1 - t0)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let mx = p.inicio.x + dx_p * frac;
    let my = p.inicio.y + dy_p * frac;
    let dist_eixo = ((mx - g.inicio.x) * (-uy_g) + (my - g.inicio.y) * ux_g).abs();
    if dist_eixo > TOL_DIST_EIXO_MM + 1e-9 {
        return None;
    }

    let custo = dist_eixo + dif_esp + angulo * 5.0 + (1.0 - sobrep / menor) * 100.0;
    Some((custo, invertida))
}

/// Avalia se a abertura proposta casa com a do gabarito na mesma parede.
fn avaliar_abertura(
    ap: &AberturaProposta,
    parede_p: &ParedeProposta,
    ag: &AberturaGabarito,
    parede_g: &ParedeGabarito,
) -> Option<f64> {
    if ap.tipo != ag.tipo {
        return None;
    }
    let dif_larg = (ap.largura - ag.largura).abs();
    if dif_larg > TOL_LARGURA_ABERTURA_MM + 1e-9 {
        return None;
    }
    let cp = ponto_no_eixo(parede_p.inicio, parede_p.fim, ap.posicao + 0.5 * ap.largura)?;
    let cg = ponto_no_eixo(parede_g.inicio, parede_g.fim, ag.posicao + 0.5 * ag.largura)?;
    let dist = (cp.x - cg.x).hypot(cp.y - cg.y);
    if dist > TOL_CENTRO_ABERTURA_MM + 1e-9 {
        return None;
    }
    Some(dist + dif_larg)
}

fn ponto_no_eixo(inicio: PontoPlanta, fim: PontoPlanta, dist: f64) -> Option<PontoPlanta> {
    let (dx, dy) = (fim.x - inicio.x, fim.y - inicio.y);
    let comp = dx.hypot(dy);
    if comp <= 1e-6 {
        return None;
    }
    Some(PontoPlanta::novo(
        inicio.x + (dx / comp) * dist,
        inicio.y + (dy / comp) * dist,
    ))
}

fn inverter_sentido(s: SentidoAbertura) -> SentidoAbertura {
    SentidoAbertura {
        dobradica: match s.dobradica {
            LadoPorta::Esquerda => LadoPorta::Direita,
            LadoPorta::Direita => LadoPorta::Esquerda,
        },
        abre_para_referencia: !s.abre_para_referencia,
    }
}

/// Avalia se dois cômodos casam: nome igual (sem acento/caixa) e IoU ≥ 95%.
fn avaliar_comodo(cp: &ComodoProposto, cg: &ComodoGabarito) -> Option<f64> {
    if normalizar_nome_comodo(&cp.nome) != normalizar_nome_comodo(&cg.nome) {
        return None;
    }
    let iou = iou_poligonos(&cp.contorno, &cg.contorno);
    if iou + 1e-9 >= MIN_IOU_COMODO {
        Some(iou)
    } else {
        None
    }
}

/// Interseção sobre união (IoU) entre dois polígonos simples (inclusive côncavos, como em L/T/U).
pub fn iou_poligonos(a: &[PontoPlanta], b: &[PontoPlanta]) -> f64 {
    let area_a = area_poligono(a);
    let area_b = area_poligono(b);
    if area_a <= 1e-6 || area_b <= 1e-6 {
        return 0.0;
    }
    let tris_a = triangular_poligono(a);
    let tris_b = triangular_poligono(b);
    let mut inter = 0.0;
    for ta in &tris_a {
        for tb in &tris_b {
            inter += area_intersecao_triangulos(ta, tb);
        }
    }
    let uniao = (area_a + area_b - inter).max(1e-9);
    (inter / uniao).clamp(0.0, 1.0)
}

/// Área absoluta de um polígono simples em mm² (fórmula do cadarço).
pub fn area_poligono(pts: &[PontoPlanta]) -> f64 {
    area_com_sinal(pts).abs()
}

fn area_com_sinal(pts: &[PontoPlanta]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut soma = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        soma += a.x * b.y - b.x * a.y;
    }
    0.5 * soma
}

fn orientacao(a: PontoPlanta, b: PontoPlanta, c: PontoPlanta) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Triangulação por corte de orelhas (ear clipping) para polígonos simples em sentido anti-horário.
fn triangular_poligono(pts: &[PontoPlanta]) -> Vec<[PontoPlanta; 3]> {
    if pts.len() < 3 {
        return Vec::new();
    }
    let mut v: Vec<PontoPlanta> = Vec::with_capacity(pts.len());
    for &p in pts {
        if v.last().is_none_or(|u| (u.x - p.x).hypot(u.y - p.y) > 1e-6) {
            v.push(p);
        }
    }
    if v.len() >= 2
        && let (Some(a), Some(b)) = (v.first(), v.last())
        && (a.x - b.x).hypot(a.y - b.y) <= 1e-6
    {
        v.pop();
    }
    if v.len() < 3 {
        return Vec::new();
    }
    if area_com_sinal(&v) < 0.0 {
        v.reverse();
    }

    let mut tris = Vec::with_capacity(v.len().saturating_sub(2));
    let mut guarda = v.len() * v.len() + 10;
    while v.len() > 3 && guarda > 0 {
        guarda -= 1;
        let n = v.len();
        let mut cortou = false;
        for i in 0..n {
            let prev = v[(i + n - 1) % n];
            let curr = v[i];
            let next = v[(i + 1) % n];
            if orientacao(prev, curr, next) <= 1e-9 {
                continue;
            }
            let algum_dentro = (0..n).any(|j| {
                j != (i + n - 1) % n
                    && j != i
                    && j != (i + 1) % n
                    && ponto_em_triangulo(v[j], prev, curr, next)
            });
            if !algum_dentro {
                tris.push([prev, curr, next]);
                v.remove(i);
                cortou = true;
                break;
            }
        }
        if !cortou {
            break;
        }
    }
    if v.len() == 3 {
        tris.push([v[0], v[1], v[2]]);
    }
    tris
}

fn ponto_em_triangulo(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta, c: PontoPlanta) -> bool {
    let o1 = orientacao(a, b, p);
    let o2 = orientacao(b, c, p);
    let o3 = orientacao(c, a, p);
    o1 >= -1e-9 && o2 >= -1e-9 && o3 >= -1e-9
}

/// Área da interseção entre dois triângulos anti-horários via recorte de Sutherland-Hodgman.
fn area_intersecao_triangulos(t1: &[PontoPlanta; 3], t2: &[PontoPlanta; 3]) -> f64 {
    let mut poli = t1.to_vec();
    for i in 0..3 {
        let e0 = t2[i];
        let e1 = t2[(i + 1) % 3];
        poli = recortar_por_semi_plano(&poli, e0, e1);
        if poli.len() < 3 {
            return 0.0;
        }
    }
    area_poligono(&poli)
}

fn recortar_por_semi_plano(
    poli: &[PontoPlanta],
    e0: PontoPlanta,
    e1: PontoPlanta,
) -> Vec<PontoPlanta> {
    let mut saida = Vec::with_capacity(poli.len() + 1);
    if poli.is_empty() {
        return saida;
    }
    let dentro = |p: PontoPlanta| orientacao(e0, e1, p) >= -1e-9;
    let mut anterior = *poli.last().unwrap();
    let mut anterior_dentro = dentro(anterior);
    for &atual in poli {
        let atual_dentro = dentro(atual);
        if atual_dentro {
            if !anterior_dentro && let Some(inter) = intersecao_reta(anterior, atual, e0, e1) {
                saida.push(inter);
            }
            saida.push(atual);
        } else if anterior_dentro && let Some(inter) = intersecao_reta(anterior, atual, e0, e1) {
            saida.push(inter);
        }
        anterior = atual;
        anterior_dentro = atual_dentro;
    }
    saida
}

fn intersecao_reta(
    p0: PontoPlanta,
    p1: PontoPlanta,
    e0: PontoPlanta,
    e1: PontoPlanta,
) -> Option<PontoPlanta> {
    let (dx1, dy1) = (p1.x - p0.x, p1.y - p0.y);
    let (dx2, dy2) = (e1.x - e0.x, e1.y - e0.y);
    let denom = dx1 * dy2 - dy1 * dx2;
    if denom.abs() <= 1e-12 {
        return None;
    }
    let t = ((e0.x - p0.x) * dy2 - (e0.y - p0.y) * dx2) / denom;
    Some(PontoPlanta::novo(p0.x + t * dx1, p0.y + t * dy1))
}
