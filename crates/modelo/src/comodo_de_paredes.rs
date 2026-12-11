//! Detecção automática de contornos fechados de cômodos a partir dos segmentos de parede.
//!
//! O processo recebe segmentos `(inicio, fim)` na planta (em mm) e devolve os contornos
//! simples (em sentido anti-horário, sem vértices colineares redundantes) das regiões
//! fechadas mínimas:
//!
//! 1. Descarta segmentos inválidos ou de comprimento zero (`<= TOLERANCIA_POLIGONO`).
//! 2. Translada todas as coordenadas para a origem do primeiro segmento (preserva precisão
//!    numérica em coordenadas grandes como UTM em mm).
//! 3. Planariza o conjunto de segmentos: divide qualquer segmento onde outro encoste (em T)
//!    ou cruze (em X), gerando arestas elementares sem interseções no interior.
//! 4. Junta vértices próximos dentro de [`TOLERANCIA_POLIGONO`] e remove arestas duplicadas
//!    (incluindo paredes sobrepostas).
//! 5. Poda iterativamente vértices de grau 1 (paredes soltas / pontas abertas).
//! 6. Constrói meias-arestas dirigidas ordenadas por ângulo em cada vértice e percorre as
//!    faces mínimas à esquerda.
//! 7. Descarta a face externa (área com sinal `<= 0`), simplifica vértices colineares e
//!    confere cada polígono com [`poligono_simples`].

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::geometria::{
    COORDENADA_MAXIMA, PontoPlanta, TOLERANCIA_POLIGONO, area_com_sinal, orientacao,
    poligono_simples, ponto_a_segmento,
};

fn segmento_valido(a: PontoPlanta, b: PontoPlanta) -> bool {
    a.e_finito()
        && b.e_finito()
        && a.x.abs() <= COORDENADA_MAXIMA
        && a.y.abs() <= COORDENADA_MAXIMA
        && b.x.abs() <= COORDENADA_MAXIMA
        && b.y.abs() <= COORDENADA_MAXIMA
        && (b.x - a.x).hypot(b.y - a.y) > TOLERANCIA_POLIGONO
}

fn caixa_segmento(a: PontoPlanta, b: PontoPlanta) -> [f64; 4] {
    [
        a.x.min(b.x) - TOLERANCIA_POLIGONO,
        a.y.min(b.y) - TOLERANCIA_POLIGONO,
        a.x.max(b.x) + TOLERANCIA_POLIGONO,
        a.y.max(b.y) + TOLERANCIA_POLIGONO,
    ]
}

fn caixas_se_tocam(c1: [f64; 4], c2: [f64; 4]) -> bool {
    !(c1[2] < c2[0] || c2[2] < c1[0] || c1[3] < c2[1] || c2[3] < c1[1])
}

fn projetar_no_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let comp2 = dx * dx + dy * dy;
    if comp2 == 0.0 {
        return 0.0;
    }
    (((p.x - a.x) * dx + (p.y - a.y) * dy) / comp2).clamp(0.0, 1.0)
}

fn ponto_no_segmento(a: PontoPlanta, b: PontoPlanta, t: f64) -> PontoPlanta {
    PontoPlanta::novo(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y))
}

/// Divide todos os segmentos nos pontos de encontro (em T) e cruzamento (em X) com os demais.
fn planarizar(segmentos: &[(PontoPlanta, PontoPlanta)]) -> Vec<(PontoPlanta, PontoPlanta)> {
    let caixas: Vec<[f64; 4]> = segmentos
        .iter()
        .map(|&(a, b)| caixa_segmento(a, b))
        .collect();
    let mut saida = Vec::with_capacity(segmentos.len());

    for (i, &(a, b)) in segmentos.iter().enumerate() {
        let comp = (b.x - a.x).hypot(b.y - a.y);
        let mut ts = vec![0.0_f64, 1.0_f64];

        for (j, &(c, d)) in segmentos.iter().enumerate() {
            if i == j || !caixas_se_tocam(caixas[i], caixas[j]) {
                continue;
            }
            if ponto_a_segmento(c, a, b) <= TOLERANCIA_POLIGONO {
                ts.push(projetar_no_segmento(c, a, b));
            }
            if ponto_a_segmento(d, a, b) <= TOLERANCIA_POLIGONO {
                ts.push(projetar_no_segmento(d, a, b));
            }
            let (o1, o2) = (orientacao(a, b, c), orientacao(a, b, d));
            let (o3, o4) = (orientacao(c, d, a), orientacao(c, d, b));
            if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
                let denom = (b.x - a.x) * (d.y - c.y) - (b.y - a.y) * (d.x - c.x);
                if denom.abs() > 0.0 {
                    let num = (c.x - a.x) * (d.y - c.y) - (c.y - a.y) * (d.x - c.x);
                    let t = (num / denom).clamp(0.0, 1.0);
                    if t.is_finite() {
                        ts.push(t);
                    }
                }
            }
        }

        ts.sort_by(f64::total_cmp);
        let mut pontos_t = vec![0.0_f64];
        for &t in &ts {
            let ultimo = *pontos_t.last().unwrap();
            if (t - ultimo) * comp > TOLERANCIA_POLIGONO {
                pontos_t.push(t);
            }
        }
        // Garante que a extremidade final é exatamente 1.0 (absorvendo eventual último ponto muito perto).
        let qtd = pontos_t.len();
        if let Some(ultimo) = pontos_t.last_mut() {
            if (1.0 - *ultimo) * comp <= TOLERANCIA_POLIGONO && qtd >= 2 {
                *ultimo = 1.0;
            } else if *ultimo < 1.0 {
                pontos_t.push(1.0);
            }
        }

        for par in pontos_t.windows(2) {
            let p0 = ponto_no_segmento(a, b, par[0]);
            let p1 = ponto_no_segmento(a, b, par[1]);
            if (p1.x - p0.x).hypot(p1.y - p0.y) > TOLERANCIA_POLIGONO {
                saida.push((p0, p1));
            }
        }
    }

    saida
}

struct TabelaVertices {
    pontos: Vec<PontoPlanta>,
    grade: BTreeMap<(i64, i64), Vec<usize>>,
}

impl TabelaVertices {
    fn nova() -> Self {
        Self {
            pontos: Vec::new(),
            grade: BTreeMap::new(),
        }
    }

    fn celula(p: PontoPlanta) -> (i64, i64) {
        (p.x.round() as i64, p.y.round() as i64)
    }

    fn internar(&mut self, p: PontoPlanta) -> usize {
        let (cx, cy) = Self::celula(p);
        let mut melhor: Option<(usize, f64)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(indices) = self.grade.get(&(cx + dx, cy + dy)) {
                    for &idx in indices {
                        let q = self.pontos[idx];
                        let dist = (q.x - p.x).hypot(q.y - p.y);
                        if dist <= TOLERANCIA_POLIGONO && melhor.is_none_or(|(_, md)| dist < md) {
                            melhor = Some((idx, dist));
                        }
                    }
                }
            }
        }
        if let Some((idx, _)) = melhor {
            return idx;
        }
        let idx = self.pontos.len();
        self.pontos.push(p);
        self.grade.entry((cx, cy)).or_default().push(idx);
        idx
    }
}

/// Remove vértices colineares intermediários de um polígono fechado, avaliando sequencialmente
/// contra o último vértice mantido para não colapsar curvas poligonalizadas.
fn simplificar_colineares(mut pts: Vec<PontoPlanta>) -> Vec<PontoPlanta> {
    loop {
        let n = pts.len();
        if n < 3 {
            return pts;
        }
        let mut removido = false;
        let mut proximo: Vec<PontoPlanta> = Vec::with_capacity(n);
        for i in 0..n {
            let anterior = proximo.last().copied().unwrap_or(pts[n - 1]);
            let atual = pts[i];
            let seguinte = if i + 1 < n {
                pts[i + 1]
            } else {
                proximo.first().copied().unwrap_or(pts[0])
            };
            if ponto_a_segmento(atual, anterior, seguinte) <= TOLERANCIA_POLIGONO {
                removido = true;
            } else {
                proximo.push(atual);
            }
        }
        pts = proximo;
        if !removido {
            return pts;
        }
    }
}

fn rotacionar_para_menor_vertice(pts: &mut [PontoPlanta]) {
    if let Some((idx, _)) = pts
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)))
    {
        pts.rotate_left(idx);
    }
}

/// Detecta os contornos fechados mínimos (cômodos) delimitados pelos segmentos de parede
/// `(inicio, fim)` na planta (em mm).
///
/// - Ignora segmentos inválidos ou de comprimento `<= TOLERANCIA_POLIGONO`.
/// - Trata encontros em T, cruzamentos em X e segmentos sobrepostos.
/// - Poda pontas soltas (paredes que não fecham circuito).
/// - Devolve cada contorno no sentido anti-horário, sem vértices colineares redundantes e
///   validado por [`poligono_simples`], em ordem determinística.
pub fn detectar_contornos_de_paredes(
    segmentos: &[(PontoPlanta, PontoPlanta)],
) -> Vec<Vec<PontoPlanta>> {
    let validos: Vec<(PontoPlanta, PontoPlanta)> = segmentos
        .iter()
        .copied()
        .filter(|&(a, b)| segmento_valido(a, b))
        .collect();
    if validos.is_empty() {
        return Vec::new();
    }

    let origem = validos[0].0;
    let relativos: Vec<(PontoPlanta, PontoPlanta)> = validos
        .into_iter()
        .map(|(a, b)| {
            (
                PontoPlanta::novo(a.x - origem.x, a.y - origem.y),
                PontoPlanta::novo(b.x - origem.x, b.y - origem.y),
            )
        })
        .collect();

    let elem = planarizar(&relativos);
    let mut tabela = TabelaVertices::nova();
    let mut arestas_unicas: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (a, b) in elem {
        let u = tabela.internar(a);
        let v = tabela.internar(b);
        if u != v {
            arestas_unicas.insert((u.min(v), u.max(v)));
        }
    }

    let num_vertices = tabela.pontos.len();
    if num_vertices < 3 || arestas_unicas.len() < 3 {
        return Vec::new();
    }

    // Poda iterativa de vértices com grau <= 1 (pontas soltas).
    let mut adj: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); num_vertices];
    for &(u, v) in &arestas_unicas {
        adj[u].insert(v);
        adj[v].insert(u);
    }
    let mut fila: VecDeque<usize> = (0..num_vertices).filter(|&u| adj[u].len() <= 1).collect();
    while let Some(u) = fila.pop_front() {
        if adj[u].len() == 1 {
            let v = *adj[u].iter().next().unwrap();
            adj[u].clear();
            adj[v].remove(&u);
            if adj[v].len() <= 1 {
                fila.push_back(v);
            }
        }
    }

    // Recolhe arestas sobreviventes e cria meias-arestas dirigidas.
    let mut de: Vec<usize> = Vec::new();
    let mut para: Vec<usize> = Vec::new();
    let mut saidas: Vec<Vec<usize>> = vec![Vec::new(); num_vertices];

    for (u, vizinhos) in adj.iter().enumerate() {
        for &v in vizinhos {
            if u < v {
                let e0 = de.len();
                de.push(u);
                para.push(v);
                saidas[u].push(e0);

                let e1 = de.len();
                de.push(v);
                para.push(u);
                saidas[v].push(e1);
            }
        }
    }

    let total_meias = de.len();
    if total_meias < 6 {
        return Vec::new();
    }

    // Ordena as meias-arestas de saída de cada vértice pelo ângulo em ordem crescente.
    let mut pos_em_saida = vec![0usize; total_meias];
    for (u, lista) in saidas.iter_mut().enumerate() {
        let pu = tabela.pontos[u];
        lista.sort_by(|&ea, &eb| {
            let pa = tabela.pontos[para[ea]];
            let pb = tabela.pontos[para[eb]];
            let ang_a = (pa.y - pu.y).atan2(pa.x - pu.x);
            let ang_b = (pb.y - pu.y).atan2(pb.x - pu.x);
            ang_a.total_cmp(&ang_b)
        });
        for (idx, &e) in lista.iter().enumerate() {
            pos_em_saida[e] = idx;
        }
    }

    let mut visitada = vec![false; total_meias];
    let mut contornos: Vec<(Vec<PontoPlanta>, f64)> = Vec::new();

    for inicio in 0..total_meias {
        if visitada[inicio] {
            continue;
        }
        let mut ciclo_vertices: Vec<usize> = Vec::new();
        let mut atual = inicio;
        let mut fechou = false;

        for _ in 0..=total_meias {
            if visitada[atual] {
                fechou = atual == inicio;
                break;
            }
            visitada[atual] = true;
            ciclo_vertices.push(de[atual]);

            let v = para[atual];
            let rev = atual ^ 1;
            let lista = &saidas[v];
            let deg = lista.len();
            if deg == 0 {
                break;
            }
            let idx_rev = pos_em_saida[rev];
            atual = lista[(idx_rev + deg - 1) % deg];
        }

        if !fechou || ciclo_vertices.len() < 3 {
            continue;
        }

        let rel_pts: Vec<PontoPlanta> = ciclo_vertices
            .into_iter()
            .map(|u| tabela.pontos[u])
            .collect();
        let simplificado = simplificar_colineares(rel_pts);
        if simplificado.len() < 3 {
            continue;
        }

        // Descarta a face externa (sentido horário: área com sinal <= 0).
        let area = area_com_sinal(&simplificado);
        if !(area.is_finite() && area > 0.0) {
            continue;
        }

        let mut abs_pts: Vec<PontoPlanta> = simplificado
            .into_iter()
            .map(|p| PontoPlanta::novo(p.x + origem.x, p.y + origem.y))
            .collect();

        if poligono_simples(&abs_pts).is_err() {
            continue;
        }

        rotacionar_para_menor_vertice(&mut abs_pts);
        contornos.push((abs_pts, area));
    }

    contornos.sort_by(|(pa, aa), (pb, ab)| {
        pa[0]
            .x
            .total_cmp(&pb[0].x)
            .then_with(|| pa[0].y.total_cmp(&pb[0].y))
            .then_with(|| aa.total_cmp(ab))
    });

    contornos.into_iter().map(|(pts, _)| pts).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::geometria::{area_poligono, poligono_contido_em};

    fn p(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    #[test]
    fn retangulo_simples_vira_um_comodo() {
        let paredes = vec![
            (p(0.0, 0.0), p(4000.0, 0.0)),
            (p(4000.0, 0.0), p(4000.0, 3000.0)),
            (p(4000.0, 3000.0), p(0.0, 3000.0)),
            (p(0.0, 3000.0), p(0.0, 0.0)),
        ];
        let cs = detectar_contornos_de_paredes(&paredes);
        assert_eq!(cs.len(), 1);
        assert!((area_poligono(&cs[0]) - 12_000_000.0).abs() < 1e-3);
        assert!(poligono_simples(&cs[0]).is_ok());
    }

    #[test]
    fn dois_comodos_com_parede_divisoria_e_encontro_em_t() {
        // Retângulo externo 6000x3000 (paredes inteiras em cima e embaixo) e divisória em x=2500.
        let paredes = vec![
            (p(0.0, 0.0), p(6000.0, 0.0)),
            (p(6000.0, 0.0), p(6000.0, 3000.0)),
            (p(6000.0, 3000.0), p(0.0, 3000.0)),
            (p(0.0, 3000.0), p(0.0, 0.0)),
            (p(2500.0, 0.0), p(2500.0, 3000.0)),
        ];
        let cs = detectar_contornos_de_paredes(&paredes);
        assert_eq!(cs.len(), 2, "{cs:?}");
        let mut areas: Vec<f64> = cs.iter().map(|c| area_poligono(c)).collect();
        areas.sort_by(f64::total_cmp);
        assert!((areas[0] - 7_500_000.0).abs() < 1e-3);
        assert!((areas[1] - 10_500_000.0).abs() < 1e-3);
    }

    #[test]
    fn poda_pontas_soltas_e_aceita_comodo_em_l() {
        let paredes = vec![
            // L fechado: (0,0)-(4000,0)-(4000,1500)-(2000,1500)-(2000,3000)-(0,3000)
            (p(0.0, 0.0), p(4000.0, 0.0)),
            (p(4000.0, 0.0), p(4000.0, 1500.0)),
            (p(4000.0, 1500.0), p(2000.0, 1500.0)),
            (p(2000.0, 1500.0), p(2000.0, 3000.0)),
            (p(2000.0, 3000.0), p(0.0, 3000.0)),
            (p(0.0, 3000.0), p(0.0, 0.0)),
            // Ponta solta interna e externa que devem ser podadas
            (p(1000.0, 0.0), p(1000.0, 1000.0)),
            (p(1000.0, 1000.0), p(1500.0, 1000.0)),
            (p(4000.0, 0.0), p(5500.0, 0.0)),
        ];
        let cs = detectar_contornos_de_paredes(&paredes);
        assert_eq!(cs.len(), 1, "{cs:?}");
        assert_eq!(cs[0].len(), 6);
        assert!((area_poligono(&cs[0]) - 9_000_000.0).abs() < 1e-3);
    }

    #[test]
    fn cruzamento_em_x_forma_quatro_comodos() {
        let paredes = vec![
            // Moldura externa 4000x4000
            (p(0.0, 0.0), p(4000.0, 0.0)),
            (p(4000.0, 0.0), p(4000.0, 4000.0)),
            (p(4000.0, 4000.0), p(0.0, 4000.0)),
            (p(0.0, 4000.0), p(0.0, 0.0)),
            // Cruz no meio sem nó explícito no centro (2000, 2000)
            (p(2000.0, 0.0), p(2000.0, 4000.0)),
            (p(0.0, 2000.0), p(4000.0, 2000.0)),
        ];
        let cs = detectar_contornos_de_paredes(&paredes);
        assert_eq!(cs.len(), 4, "{cs:?}");
        for c in &cs {
            assert!((area_poligono(c) - 4_000_000.0).abs() < 1e-3);
        }
    }

    #[test]
    fn parede_aberta_nao_gera_comodo_e_duplicadas_nao_duplicam() {
        let abertas = vec![
            (p(0.0, 0.0), p(3000.0, 0.0)),
            (p(3000.0, 0.0), p(3000.0, 2000.0)),
            (p(3000.0, 2000.0), p(0.0, 2000.0)),
        ];
        assert!(detectar_contornos_de_paredes(&abertas).is_empty());

        let com_duplicata = vec![
            (p(0.0, 0.0), p(3000.0, 0.0)),
            (p(3000.0, 0.0), p(0.0, 0.0)),
            (p(3000.0, 0.0), p(3000.0, 2000.0)),
            (p(3000.0, 2000.0), p(0.0, 2000.0)),
            (p(0.0, 2000.0), p(0.0, 0.0)),
        ];
        let cs = detectar_contornos_de_paredes(&com_duplicata);
        assert_eq!(cs.len(), 1);
    }

    #[test]
    fn coordenadas_utm_grandes_mantem_precisao() {
        let (x0, y0) = (3.5e8, 7.5e8);
        let paredes = vec![
            (p(x0, y0), p(x0 + 4000.0, y0)),
            (p(x0 + 4000.0, y0), p(x0 + 4000.0, y0 + 3000.0)),
            (p(x0 + 4000.0, y0 + 3000.0), p(x0, y0 + 3000.0)),
            (p(x0, y0 + 3000.0), p(x0, y0)),
        ];
        let cs = detectar_contornos_de_paredes(&paredes);
        assert_eq!(cs.len(), 1);
        assert!((area_poligono(&cs[0]) - 12_000_000.0).abs() < 1e-2);
        let piso_interno = vec![
            p(x0 + 500.0, y0 + 500.0),
            p(x0 + 3500.0, y0 + 500.0),
            p(x0 + 3500.0, y0 + 2500.0),
            p(x0 + 500.0, y0 + 2500.0),
        ];
        assert!(poligono_contido_em(&piso_interno, &cs[0]));
    }
}
