//! Reconhecimento de cômodos (ciclos mínimos do grafo planar de paredes) e níveis
//! (regras COM-01 a COM-05).

use std::collections::{BTreeMap, HashMap, HashSet};

use modelo::PontoPlanta;

use crate::aberturas::parse_dimensao_abertura;
use crate::comparador::area_poligono;
use crate::indice::{Caixa2D, GradeEspacial};
use crate::normalizacao::sem_acento_maiusculo;
use crate::paredes::distancia_ponto_segmento;
use crate::perfil::PerfilDeReconhecimento;
use crate::preparo::{DesenhoPreparado, TextoExtraido};
use crate::tipos::{
    Aviso, Certeza, CodigoAviso, CodigoDeMotivo, ComodoProposto, NivelProposto, Origem,
    OrigemValor, ParedeProposta, ReferenciaEntidade,
};

const TOL_VERTICE_MM: f64 = 25.0;
/// N5: até onde a ponta de uma parede que cai dentro de outra (pilar, parede grossa) é estendida até
/// encontrar uma terceira parede. Nos reais, a ponta do painel de 80 mm fica 90 mm antes do eixo da
/// parede de baixo, dentro do pilar de 350 mm.
const ALCANCE_PONTA_L_MM: f64 = 120.0;
/// Folga além da ponta da outra parede em que o encontro ainda conta (a junta do #6 cai a 25 mm).
const FOLGA_JUNTA_L_MM: f64 = TOL_VERTICE_MM + 2.0;
const AREA_COMODO_MIN_M2: f64 = 1.0;
const AREA_COMODO_MAX_M2: f64 = 2000.0;

/// Resultado do reconhecimento de cômodos e níveis (etapa D2).
pub struct ResultadoComodos {
    pub comodos: Vec<ComodoProposto>,
    pub niveis: Vec<NivelProposto>,
    pub avisos: Vec<Aviso>,
}

/// Executa COM-01 a COM-05 sobre as paredes unificadas e textos do desenho preparado.
pub fn reconhecer_comodos(
    desenho: &DesenhoPreparado,
    paredes: &[ParedeProposta],
    perfil: &PerfilDeReconhecimento,
) -> ResultadoComodos {
    let mut avisos = Vec::new();
    if paredes.len() < 3 {
        return ResultadoComodos {
            comodos: Vec::new(),
            niveis: vec![nivel_terreo_padrao(perfil)],
            avisos,
        };
    }

    // COM-01: constrói grafo planar de eixos e extrai faces internas recuadas por esp/2
    let paredes_em_l = estender_pontas_em_l(paredes);
    let faces = extrair_faces_internas(&paredes_em_l);

    let mut comodos = Vec::new();
    let mut contador_sem_nome = 0usize;

    for face in faces {
        let area_m2 = area_poligono(&face.contorno) / 1e6;
        if !(AREA_COMODO_MIN_M2..=AREA_COMODO_MAX_M2).contains(&area_m2) {
            continue;
        }

        // Coleta textos cujo ponto cai dentro do contorno interno do cômodo
        let textos_internos: Vec<&TextoExtraido> = desenho
            .textos
            .iter()
            .filter(|t| ponto_dentro_poligono(t.posicao, &face.contorno))
            .collect();

        let centroide = centroide_poligono(&face.contorno);
        let mut nomes_cand: Vec<(f64, &TextoExtraido)> = Vec::new();
        let mut area_escrita: Option<(f64, &TextoExtraido)> = None;
        let mut niveis_piso_txt: Vec<(f64, &TextoExtraido)> = Vec::new();
        let mut pe_direito_txt: Option<(f64, &TextoExtraido)> = None;

        for t in &textos_internos {
            if let Some(a_m2) = parse_area_m2(&t.texto) {
                area_escrita = Some((a_m2, t));
                continue;
            }
            if let Some(nv_mm) = parse_nivel_mm(&t.texto) {
                niveis_piso_txt.push((nv_mm, t));
                continue;
            }
            if let Some(pd_mm) = parse_pe_direito_mm(&t.texto) {
                pe_direito_txt = Some((pd_mm, t));
                continue;
            }
            if eh_texto_nome_comodo(&t.texto) {
                let d = (t.posicao.x - centroide.x).hypot(t.posicao.y - centroide.y);
                nomes_cand.push((d, t));
            }
        }

        let mut motivos = Vec::new();
        let mut refs = face.refs;

        // COM-02: escolhe nome do cômodo
        nomes_cand.sort_by(|a, b| {
            contar_letras(&b.1.texto)
                .cmp(&contar_letras(&a.1.texto))
                .then_with(|| a.0.total_cmp(&b.0))
                .then_with(|| a.1.texto.cmp(&b.1.texto))
        });
        let nome = match nomes_cand.len() {
            0 => {
                contador_sem_nome += 1;
                motivos.push(CodigoDeMotivo::SemNome);
                format!("Cômodo {contador_sem_nome}")
            }
            1 => {
                refs.push(nomes_cand[0].1.referencia.clone());
                nomes_cand[0].1.texto.clone()
            }
            _ => {
                motivos.push(CodigoDeMotivo::NomesConcorrentes);
                refs.push(nomes_cand[0].1.referencia.clone());
                nomes_cand[0].1.texto.clone()
            }
        };

        // COM-03: confere área escrita (tolerância: max(0,05 m², 1%))
        if let Some((a_txt, t_area)) = area_escrita {
            refs.push(t_area.referencia.clone());
            let dif = (a_txt - area_m2).abs();
            let tol_area = 0.05_f64.max(area_m2 * 0.01);
            if dif > tol_area {
                avisos.push(Aviso {
                    codigo: CodigoAviso::AreaEscritaDiferente,
                    mensagem: format!(
                        "área escrita ({a_txt:.2} m²) difere da calculada ({area_m2:.2} m²)"
                    ),
                    contagem: Some(1),
                    comprimento_total_mm: None,
                });
            }
        }

        let mut origem_dos_valores = BTreeMap::new();
        origem_dos_valores.insert("area_m2".to_string(), OrigemValor::Geometria);

        // COM-04: nível de piso e pé-direito
        let nivel_piso = if !niveis_piso_txt.is_empty() {
            if niveis_piso_txt.len() > 1 {
                let primeiro = niveis_piso_txt[0].0;
                if niveis_piso_txt
                    .iter()
                    .any(|(v, _)| (v - primeiro).abs() > 5.0)
                {
                    avisos.push(Aviso {
                        codigo: CodigoAviso::NivelMultiploNoComodo,
                        mensagem: "cômodo possui mais de uma indicação de nível divergente"
                            .to_string(),
                        contagem: Some(niveis_piso_txt.len()),
                        comprimento_total_mm: None,
                    });
                }
            }
            let (nv, t_nv) = niveis_piso_txt[0];
            refs.push(t_nv.referencia.clone());
            origem_dos_valores.insert(
                "nivel_piso".to_string(),
                if t_nv.de_atributo_bloco {
                    OrigemValor::AtributoDeBloco
                } else {
                    OrigemValor::TextoDoDwg
                },
            );
            Some(nv)
        } else {
            None
        };

        let pe_direito = if let Some((pd, t_pd)) = pe_direito_txt {
            refs.push(t_pd.referencia.clone());
            origem_dos_valores.insert(
                "pe_direito".to_string(),
                if t_pd.de_atributo_bloco {
                    OrigemValor::AtributoDeBloco
                } else {
                    OrigemValor::TextoDoDwg
                },
            );
            Some(pd)
        } else {
            None
        };

        if desenho.unidade_incerta {
            motivos.push(CodigoDeMotivo::UnidadeIncerta);
        }
        if face.alguma_parede_incerta {
            motivos.push(CodigoDeMotivo::ParedesIncertas);
        }

        refs.sort();
        refs.dedup();
        motivos.sort();
        motivos.dedup();

        let certeza = if motivos.is_empty() {
            Certeza::Certo
        } else {
            Certeza::Duvida
        };

        comodos.push(ComodoProposto {
            nome,
            contorno: face.contorno,
            area_m2,
            nivel_piso,
            pe_direito,
            origem: Origem {
                entidades: refs,
                regra: "COM-01".to_string(),
            },
            certeza,
            motivos,
            origem_dos_valores,
        });
    }

    // Ordenação determinística dos cômodos por centroide
    comodos.sort_by(|a, b| {
        let ca = centroide_poligono(&a.contorno);
        let cb = centroide_poligono(&b.contorno);
        ca.x.total_cmp(&cb.x)
            .then_with(|| ca.y.total_cmp(&cb.y))
            .then_with(|| a.nome.cmp(&b.nome))
    });

    // Nível de piso próprio do cômodo não vira o nível do pavimento (COM-05): fica na proposta
    // como pendência.
    let com_nivel_proprio = comodos.iter().filter(|c| c.nivel_piso.is_some()).count();
    if com_nivel_proprio > 0 {
        avisos.push(Aviso {
            codigo: CodigoAviso::NivelDePisoNaoPromovido,
            mensagem:
                "cômodo com nível de piso próprio; o nível do pavimento não recebe esse valor"
                    .to_string(),
            contagem: Some(com_nivel_proprio),
            comprimento_total_mm: None,
        });
    }

    // COM-05: nível único "Térreo" com cota 0 e pé-direito do perfil, ambos marcados como do perfil.
    ResultadoComodos {
        comodos,
        niveis: vec![nivel_terreo_padrao(perfil)],
        avisos,
    }
}

fn nivel_terreo_padrao(perfil: &PerfilDeReconhecimento) -> NivelProposto {
    let origens = BTreeMap::from([
        ("cota".to_string(), OrigemValor::Perfil),
        ("pe_direito".to_string(), OrigemValor::Perfil),
    ]);
    NivelProposto {
        nome: "Térreo".to_string(),
        cota: 0.0,
        pe_direito: perfil.pe_direito_mm,
        origem: Origem {
            entidades: Vec::new(),
            regra: "COM-05".to_string(),
        },
        certeza: Certeza::Certo,
        motivos: Vec::new(),
        origem_dos_valores: origens,
    }
}

struct FaceInterna {
    contorno: Vec<PontoPlanta>,
    refs: Vec<ReferenciaEntidade>,
    alguma_parede_incerta: bool,
}

#[derive(Clone, Debug)]
struct HalfEdge {
    de: usize,
    para: usize,
    angulo: f64,
    espessura: f64,
    parede_idx: usize,
    gemea: usize,
}

/// N5: junta em L com a ponta dentro de outra parede (ou pilar). Quando a ponta de uma parede cai
/// dentro da faixa de outra parede e o prolongamento dela encontra uma terceira parede a até
/// `ALCANCE_PONTA_L_MM`, o encontro vira o ponto comum: a ponta vai até ele, e a parede encontrada
/// também se estende até ele se o encontro cair logo além da sua ponta (até `FOLGA_JUNTA_L_MM`).
/// Sem isso a junta fica presa na ponta e as faces não fecham. Só o grafo do COM-01 muda; a
/// geometria da proposta fica como está.
fn estender_pontas_em_l(paredes: &[ParedeProposta]) -> Vec<ParedeProposta> {
    let n = paredes.len();
    let mut grade = GradeEspacial::nova(1000.0);
    for (i, p) in paredes.iter().enumerate() {
        grade.inserir(
            i,
            Caixa2D::de_segmento(p.inicio.x, p.inicio.y, p.fim.x, p.fim.y),
        );
    }
    let mut candidatas = Vec::new();
    // (parede, ponta do fim?, novo ponto)
    let mut ajustes: Vec<(usize, bool, PontoPlanta)> = Vec::new();

    for i in 0..n {
        let a = paredes[i].inicio;
        let b = paredes[i].fim;
        let len_i = (b.x - a.x).hypot(b.y - a.y);
        if len_i < 1.0 {
            continue;
        }
        let (ux, uy) = ((b.x - a.x) / len_i, (b.y - a.y) / len_i);
        for (no_fim, ponta, sentido) in [(true, b, 1.0), (false, a, -1.0)] {
            let (dx, dy) = (sentido * ux, sentido * uy);
            grade.consultar(
                Caixa2D::de_segmento(
                    ponta.x - ALCANCE_PONTA_L_MM,
                    ponta.y - ALCANCE_PONTA_L_MM,
                    ponta.x + ALCANCE_PONTA_L_MM,
                    ponta.y + ALCANCE_PONTA_L_MM,
                )
                .expandir(TOL_VERTICE_MM),
                &mut candidatas,
            );

            // A ponta tem de cair dentro de outra parede (pilar ou parede grossa).
            let dentro_de_outra = candidatas.iter().any(|&j| {
                j != i
                    && distancia_ponto_segmento(ponta, paredes[j].inicio, paredes[j].fim)
                        <= 0.5 * paredes[j].espessura
            });
            if !dentro_de_outra {
                continue;
            }

            // Encontro do prolongamento com a parede k, o mais perto e à frente da ponta.
            let mut melhor: Option<(f64, usize, f64, PontoPlanta)> = None;
            for &k in &candidatas {
                if k == i {
                    continue;
                }
                let ak = paredes[k].inicio;
                let bk = paredes[k].fim;
                let len_k = (bk.x - ak.x).hypot(bk.y - ak.y);
                if len_k < 1.0 {
                    continue;
                }
                let (vx, vy) = ((bk.x - ak.x) / len_k, (bk.y - ak.y) / len_k);
                let det = dx * vy - dy * vx;
                if det.abs() < 1e-4 {
                    continue;
                }
                // X = ponta + t·(dx,dy) = ak + s·(vx,vy)
                let (rx, ry) = (ak.x - ponta.x, ak.y - ponta.y);
                let t = (rx * vy - ry * vx) / det;
                let s = (rx * dy - ry * dx) / det;
                if t <= TOL_VERTICE_MM
                    || t > ALCANCE_PONTA_L_MM
                    || s < -FOLGA_JUNTA_L_MM
                    || s > len_k + FOLGA_JUNTA_L_MM
                {
                    continue;
                }
                if melhor.is_none_or(|(m, ..)| t < m) {
                    let x = PontoPlanta::novo(ponta.x + dx * t, ponta.y + dy * t);
                    melhor = Some((t, k, s, x));
                }
            }
            if let Some((_, k, s, x)) = melhor {
                ajustes.push((i, no_fim, x));
                // A outra parede chega até o encontro quando ele cai logo além da ponta dela.
                let len_k = (paredes[k].fim.x - paredes[k].inicio.x)
                    .hypot(paredes[k].fim.y - paredes[k].inicio.y);
                if s < 0.0 {
                    ajustes.push((k, false, x));
                } else if s > len_k {
                    ajustes.push((k, true, x));
                }
            }
        }
    }

    let mut saida = paredes.to_vec();
    for (i, no_fim, x) in ajustes {
        if no_fim {
            saida[i].fim = x;
        } else {
            saida[i].inicio = x;
        }
    }
    saida
}

/// Constrói o grafo planar dos eixos das paredes, extrai as faces mínimas (CCW) e recua cada
/// aresta para dentro pela metade da espessura da parede.
fn extrair_faces_internas(paredes: &[ParedeProposta]) -> Vec<FaceInterna> {
    let n = paredes.len();
    // 1. Para cada parede, coleta todos os pontos de divisão (pontas + interseções com outras paredes)
    let mut divisoes: Vec<Vec<f64>> = vec![vec![0.0]; n];
    for i in 0..n {
        let len =
            (paredes[i].fim.x - paredes[i].inicio.x).hypot(paredes[i].fim.y - paredes[i].inicio.y);
        divisoes[i].push(len);
    }

    // Índice espacial das paredes: só as paredes com caixa perto são comparadas (M6).
    let mut grade = GradeEspacial::nova(1000.0);
    for (i, p) in paredes.iter().enumerate() {
        grade.inserir(
            i,
            Caixa2D::de_segmento(p.inicio.x, p.inicio.y, p.fim.x, p.fim.y),
        );
    }
    let mut candidatas = Vec::new();

    for i in 0..n {
        let ai = paredes[i].inicio;
        let bi = paredes[i].fim;
        let len_i = (bi.x - ai.x).hypot(bi.y - ai.y);
        if len_i < 1.0 {
            continue;
        }
        let uix = (bi.x - ai.x) / len_i;
        let uiy = (bi.y - ai.y) / len_i;

        grade.consultar(
            Caixa2D::de_segmento(ai.x, ai.y, bi.x, bi.y).expandir(TOL_VERTICE_MM),
            &mut candidatas,
        );
        for &j in &candidatas {
            if j <= i {
                continue;
            }
            let aj = paredes[j].inicio;
            let bj = paredes[j].fim;
            let len_j = (bj.x - aj.x).hypot(bj.y - aj.y);
            if len_j < 1.0 {
                continue;
            }
            let ujx = (bj.x - aj.x) / len_j;
            let ujy = (bj.y - aj.y) / len_j;

            let det = uix * ujy - uiy * ujx;
            if det.abs() < 1e-4 {
                continue;
            }
            let rx = aj.x - ai.x;
            let ry = aj.y - ai.y;
            let ti = (rx * ujy - ry * ujx) / det;
            let tj = (rx * uiy - ry * uix) / det;

            if ti >= -TOL_VERTICE_MM
                && ti <= len_i + TOL_VERTICE_MM
                && tj >= -TOL_VERTICE_MM
                && tj <= len_j + TOL_VERTICE_MM
            {
                divisoes[i].push(ti.clamp(0.0, len_i));
                divisoes[j].push(tj.clamp(0.0, len_j));
            }
        }
    }

    // 2. Cria vértices únicos (mesclando dentro de TOL_VERTICE_MM) e arestas elementares. Um
    // vértice é reaproveitado pelo primeiro criado dentro da tolerância; a busca vai só às células
    // vizinhas de um mapa por célula de TOL_VERTICE_MM (M6).
    let mut vertices: Vec<PontoPlanta> = Vec::new();
    let mut celulas_vertice: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let celula = |p: PontoPlanta| {
        (
            (p.x / TOL_VERTICE_MM).floor() as i64,
            (p.y / TOL_VERTICE_MM).floor() as i64,
        )
    };
    let mut obter_vertice = |p: PontoPlanta| -> usize {
        let (cx, cy) = celula(p);
        let mut melhor: Option<usize> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &idx in celulas_vertice
                    .get(&(cx + dx, cy + dy))
                    .into_iter()
                    .flatten()
                {
                    let v = vertices[idx];
                    if (v.x - p.x).hypot(v.y - p.y) <= TOL_VERTICE_MM + 1e-6
                        && melhor.is_none_or(|m| idx < m)
                    {
                        melhor = Some(idx);
                    }
                }
            }
        }
        if let Some(idx) = melhor {
            return idx;
        }
        let idx = vertices.len();
        vertices.push(p);
        celulas_vertice.entry((cx, cy)).or_default().push(idx);
        idx
    };

    let mut arestas_raw: Vec<(usize, usize, f64, usize)> = Vec::new();
    // Pares de vértices já ligados por uma aresta (sem laço sobre as arestas).
    let mut pares_ligados: HashSet<(usize, usize)> = HashSet::new();
    for i in 0..n {
        let ai = paredes[i].inicio;
        let bi = paredes[i].fim;
        let len_i = (bi.x - ai.x).hypot(bi.y - ai.y);
        if len_i < 1.0 {
            continue;
        }
        let uix = (bi.x - ai.x) / len_i;
        let uiy = (bi.y - ai.y) / len_i;

        divisoes[i].sort_by(|a, b| a.total_cmp(b));
        let mut pts_t: Vec<f64> = Vec::new();
        for &t in &divisoes[i] {
            if pts_t.last().is_none_or(|&ult| (t - ult).abs() > 1.0) {
                pts_t.push(t);
            }
        }
        for w in pts_t.windows(2) {
            let p1 = PontoPlanta::novo(ai.x + uix * w[0], ai.y + uiy * w[0]);
            let p2 = PontoPlanta::novo(ai.x + uix * w[1], ai.y + uiy * w[1]);
            let u = obter_vertice(p1);
            let v = obter_vertice(p2);
            if u != v {
                // Evita aresta duplicada entre os mesmos vértices
                if pares_ligados.insert((u.min(v), u.max(v))) {
                    arestas_raw.push((u, v, paredes[i].espessura, i));
                }
            }
        }
    }

    // 3. Remove arestas pendentes (vértices de grau <= 1) até não sobrar nenhuma. O resultado é o
    // mesmo de remover em laços sucessivos: só cai com uma fila e as incidências (M6).
    let mut grau = vec![0usize; vertices.len()];
    let mut incidencia: Vec<Vec<usize>> = vec![Vec::new(); vertices.len()];
    for (idx, &(u, v, _, _)) in arestas_raw.iter().enumerate() {
        grau[u] += 1;
        grau[v] += 1;
        incidencia[u].push(idx);
        incidencia[v].push(idx);
    }
    let mut ativas = vec![true; arestas_raw.len()];
    let mut pilha: Vec<usize> = (0..vertices.len()).filter(|&v| grau[v] <= 1).collect();
    while let Some(v) = pilha.pop() {
        for &e in &incidencia[v] {
            if !ativas[e] {
                continue;
            }
            ativas[e] = false;
            let (a, b, _, _) = arestas_raw[e];
            grau[a] = grau[a].saturating_sub(1);
            grau[b] = grau[b].saturating_sub(1);
            let outro = if a == v { b } else { a };
            if grau[outro] <= 1 {
                pilha.push(outro);
            }
        }
    }

    // 4. Monta estrutura de half-edges
    let mut half_edges: Vec<HalfEdge> = Vec::new();
    let mut saidas: Vec<Vec<usize>> = vec![Vec::new(); vertices.len()];

    for (idx, &(u, v, esp, parede_idx)) in arestas_raw.iter().enumerate() {
        if !ativas[idx] {
            continue;
        }
        let pu = vertices[u];
        let pv = vertices[v];
        let ang_uv = (pv.y - pu.y)
            .atan2(pv.x - pu.x)
            .rem_euclid(std::f64::consts::TAU);
        let ang_vu = (pu.y - pv.y)
            .atan2(pu.x - pv.x)
            .rem_euclid(std::f64::consts::TAU);
        let he_uv = half_edges.len();
        let he_vu = he_uv + 1;
        half_edges.push(HalfEdge {
            de: u,
            para: v,
            angulo: ang_uv,
            espessura: esp,
            parede_idx,
            gemea: he_vu,
        });
        half_edges.push(HalfEdge {
            de: v,
            para: u,
            angulo: ang_vu,
            espessura: esp,
            parede_idx,
            gemea: he_uv,
        });
        saidas[u].push(he_uv);
        saidas[v].push(he_vu);
    }

    for lista in &mut saidas {
        lista.sort_by(|&a, &b| half_edges[a].angulo.total_cmp(&half_edges[b].angulo));
    }

    // 5. Percorre todos os ciclos de faces mínimas
    let mut visitada = vec![false; half_edges.len()];
    let mut faces = Vec::new();

    for inicio_he in 0..half_edges.len() {
        if visitada[inicio_he] {
            continue;
        }
        let mut ciclo_hes: Vec<usize> = Vec::new();
        let mut atual = inicio_he;
        let mut fechou = false;

        for _ in 0..=half_edges.len() {
            if visitada[atual] {
                fechou = atual == inicio_he && ciclo_hes.len() >= 3;
                break;
            }
            visitada[atual] = true;
            ciclo_hes.push(atual);

            let v = half_edges[atual].para;
            let gemea = half_edges[atual].gemea;
            let lista = &saidas[v];
            let Some(pos) = lista.iter().position(|&h| h == gemea) else {
                break;
            };
            let prox_pos = (pos + lista.len() - 1) % lista.len();
            atual = lista[prox_pos];
        }

        if !fechou {
            continue;
        }

        let poly_eixos: Vec<PontoPlanta> = ciclo_hes
            .iter()
            .map(|&he| vertices[half_edges[he].de])
            .collect();
        // Apenas faces CCW (área assinada > 0) são cômodos internos; a face externa tem área < 0
        if area_assinada(&poly_eixos) <= 1e-3 {
            continue;
        }

        // Recua cada aresta do ciclo para dentro pela metade da espessura da parede
        let contorno = recuar_contorno_interno(&ciclo_hes, &half_edges, &vertices);
        if contorno.len() < 3 || area_assinada(&contorno) <= 1e-3 {
            continue;
        }

        let mut refs = Vec::new();
        let mut alguma_parede_incerta = false;
        for &he in &ciclo_hes {
            let p = &paredes[half_edges[he].parede_idx];
            if p.certeza == Certeza::Duvida {
                alguma_parede_incerta = true;
            }
            refs.extend(p.origem.entidades.iter().cloned());
        }
        refs.sort();
        refs.dedup();

        faces.push(FaceInterna {
            contorno,
            refs,
            alguma_parede_incerta,
        });
    }

    faces
}

/// Recua cada aresta de uma face CCW para a esquerda por `espessura / 2` e calcula as interseções
/// consecutivas para formar o contorno interno limpo do cômodo.
fn recuar_contorno_interno(
    ciclo_hes: &[usize],
    half_edges: &[HalfEdge],
    vertices: &[PontoPlanta],
) -> Vec<PontoPlanta> {
    // Primeiro agrupa arestas consecutivas colineares de mesma espessura
    #[derive(Clone, Copy)]
    struct RetaDeslocada {
        p: PontoPlanta,
        ux: f64,
        uy: f64,
    }

    let mut retas: Vec<RetaDeslocada> = Vec::new();
    for &he in ciclo_hes {
        let a = vertices[half_edges[he].de];
        let b = vertices[half_edges[he].para];
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let len = dx.hypot(dy);
        if len < 1.0 {
            continue;
        }
        let ux = dx / len;
        let uy = dy / len;
        let nx = -uy;
        let ny = ux;
        let meia = half_edges[he].espessura * 0.5;
        let p_desl = PontoPlanta::novo(a.x + nx * meia, a.y + ny * meia);

        if let Some(ult) = retas.last() {
            let cross = (ult.ux * uy - ult.uy * ux).abs();
            let dist = ((p_desl.x - ult.p.x) * (-ult.uy) + (p_desl.y - ult.p.y) * ult.ux).abs();
            if cross < 1e-3 && dist < 5.0 {
                continue;
            }
        }
        retas.push(RetaDeslocada { p: p_desl, ux, uy });
    }

    // Verifica se a última e a primeira também são colineares
    if retas.len() >= 2 {
        let prim = retas[0];
        let ult = *retas.last().expect("nao vazio");
        let cross = (ult.ux * prim.uy - ult.uy * prim.ux).abs();
        let dist = ((prim.p.x - ult.p.x) * (-ult.uy) + (prim.p.y - ult.p.y) * ult.ux).abs();
        if cross < 1e-3 && dist < 5.0 {
            retas.pop();
        }
    }

    if retas.len() < 3 {
        return Vec::new();
    }

    let mut contorno = Vec::with_capacity(retas.len());
    for i in 0..retas.len() {
        let r1 = retas[i];
        let r2 = retas[(i + 1) % retas.len()];
        let det = r1.ux * r2.uy - r1.uy * r2.ux;
        if det.abs() < 1e-6 {
            contorno.push(r2.p);
        } else {
            let rx = r2.p.x - r1.p.x;
            let ry = r2.p.y - r1.p.y;
            let t = (rx * r2.uy - ry * r2.ux) / det;
            contorno.push(PontoPlanta::novo(r1.p.x + r1.ux * t, r1.p.y + r1.uy * t));
        }
    }
    contorno
}

fn area_assinada(pts: &[PontoPlanta]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        s += a.x * b.y - b.x * a.y;
    }
    0.5 * s
}

fn centroide_poligono(pts: &[PontoPlanta]) -> PontoPlanta {
    if pts.is_empty() {
        return PontoPlanta::novo(0.0, 0.0);
    }
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut a2 = 0.0;
    for i in 0..pts.len() {
        let p = pts[i];
        let q = pts[(i + 1) % pts.len()];
        let cross = p.x * q.y - q.x * p.y;
        a2 += cross;
        cx += (p.x + q.x) * cross;
        cy += (p.y + q.y) * cross;
    }
    if a2.abs() < 1e-6 {
        let n = pts.len() as f64;
        return PontoPlanta::novo(
            pts.iter().map(|p| p.x).sum::<f64>() / n,
            pts.iter().map(|p| p.y).sum::<f64>() / n,
        );
    }
    PontoPlanta::novo(cx / (3.0 * a2), cy / (3.0 * a2))
}

fn ponto_dentro_poligono(p: PontoPlanta, poly: &[PontoPlanta]) -> bool {
    let mut dentro = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a.y > p.y) != (b.y > p.y) {
            let x_int = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x_int {
                dentro = !dentro;
            }
        }
    }
    dentro
}

/// Faz parse de textos de área como `12,00 m²`, `10.97m2`, `A=15,30 m²`.
pub fn parse_area_m2(texto: &str) -> Option<f64> {
    let up = sem_acento_maiusculo(texto);
    if !up.contains("M2") && !up.contains("M²") {
        return None;
    }
    let pos_m = up.find("M2").or_else(|| up.find("M²"))?;
    let antes = up[..pos_m].trim().replace(',', ".");
    let num_str = antes
        .rsplit(|c: char| !c.is_ascii_digit() && c != '.')
        .next()?;
    let val = num_str.parse::<f64>().ok()?;
    if (0.5..=5000.0).contains(&val) {
        Some(val)
    } else {
        None
    }
}

/// Faz parse de textos de nível como `N.A. +0,15`, `NA -0.05`, `NIVEL +0,20`.
pub fn parse_nivel_mm(texto: &str) -> Option<f64> {
    let up = sem_acento_maiusculo(texto);
    let eh_nivel = up.contains("N.A.")
        || up.contains("N.A")
        || up.starts_with("NA ")
        || up.contains("NIVEL")
        || up.starts_with("N=")
        || up.starts_with("N ");
    if !eh_nivel && !eh_sinal_com_valor(&up) {
        return None;
    }
    let norm = up.replace(',', ".");
    let mut sinal = 1.0_f64;
    let mut buf = String::new();
    let mut lendo = false;
    for ch in norm.chars() {
        if !lendo {
            if ch == '-' {
                sinal = -1.0;
            } else if ch == '+' {
                sinal = 1.0;
            } else if ch.is_ascii_digit() {
                buf.push(ch);
                lendo = true;
            }
        } else if ch.is_ascii_digit() || (ch == '.' && !buf.contains('.')) {
            buf.push(ch);
        } else {
            break;
        }
    }
    let val = buf.parse::<f64>().ok()? * sinal;
    // Valores típicos de nível em planta arquitetônica estão em metros (ex.: +0,15 m = 150 mm)
    if val.abs() < 50.0 {
        Some(val * 1000.0)
    } else {
        Some(val)
    }
}

/// Faz parse de textos de pé-direito como `PD 2,90`, `P.D. 2.80`, `PE DIREITO 3,00`, `H=2,80`.
pub fn parse_pe_direito_mm(texto: &str) -> Option<f64> {
    let up = sem_acento_maiusculo(texto);
    let eh_pd = up.contains("P.D.")
        || up.contains("P.D")
        || up.starts_with("PD ")
        || up.starts_with("PD=")
        || up.contains("PE DIREITO")
        || up.starts_with("H=");
    if !eh_pd {
        return None;
    }
    let norm = up.replace(',', ".");
    let mut buf = String::new();
    let mut lendo = false;
    for ch in norm.chars() {
        if !lendo {
            if ch.is_ascii_digit() {
                buf.push(ch);
                lendo = true;
            }
        } else if ch.is_ascii_digit() || (ch == '.' && !buf.contains('.')) {
            buf.push(ch);
        } else {
            break;
        }
    }
    let val = buf.parse::<f64>().ok()?;
    let mm = if val < 20.0 {
        val * 1000.0
    } else if val < 600.0 {
        val * 10.0
    } else {
        val
    };
    if (1800.0..=12000.0).contains(&mm) {
        Some(mm)
    } else {
        None
    }
}

/// Decide se um texto dentro do cômodo é candidato plausível a nome de ambiente.
/// COM-04: o pé-direito do cômodo vai para a altura das paredes que o cercam (as que têm a face
/// no contorno do cômodo). Paredes com pés-direitos divergentes ficam com o maior, com o motivo
/// `PeDireitoDivergente` e em dúvida.
pub fn propagar_pe_direito_paredes(comodos: &[ComodoProposto], paredes: &mut [ParedeProposta]) {
    const TOL_FACE_MM: f64 = 10.0;
    const TOL_DIVERGENCIA_MM: f64 = 1.0;
    for parede in paredes.iter_mut() {
        let meio = PontoPlanta {
            x: 0.5 * (parede.inicio.x + parede.fim.x),
            y: 0.5 * (parede.inicio.y + parede.fim.y),
        };
        let meia = parede.espessura / 2.0;
        let mut valores: Vec<(f64, OrigemValor)> = Vec::new();
        for c in comodos {
            let Some(pd) = c.pe_direito else {
                continue;
            };
            if ponto_dentro_poligono(meio, &c.contorno) {
                continue;
            }
            let d = distancia_ao_contorno(meio, &c.contorno);
            if (d - meia).abs() <= TOL_FACE_MM {
                let origem = c
                    .origem_dos_valores
                    .get("pe_direito")
                    .copied()
                    .unwrap_or(OrigemValor::TextoDoDwg);
                valores.push((pd, origem));
            }
        }
        let Some(maior) = valores.iter().cloned().max_by(|a, b| a.0.total_cmp(&b.0)) else {
            continue;
        };
        let menor = valores.iter().map(|v| v.0).fold(f64::INFINITY, f64::min);
        parede.altura = maior.0;
        parede
            .origem_dos_valores
            .insert("altura".to_string(), maior.1);
        if maior.0 - menor > TOL_DIVERGENCIA_MM {
            if !parede
                .motivos
                .contains(&CodigoDeMotivo::PeDireitoDivergente)
            {
                parede.motivos.push(CodigoDeMotivo::PeDireitoDivergente);
            }
            parede.certeza = Certeza::Duvida;
        }
    }
}

/// Distância de `p` ao contorno (polígono fechado) de um cômodo.
fn distancia_ao_contorno(p: PontoPlanta, contorno: &[PontoPlanta]) -> f64 {
    let n = contorno.len();
    (0..n)
        .map(|i| distancia_ponto_segmento(p, contorno[i], contorno[(i + 1) % n]))
        .fold(f64::INFINITY, f64::min)
}

/// COM-04: `+0,15` ou `-0,15` sozinhos (sinal obrigatório, valor numérico).
fn eh_sinal_com_valor(texto: &str) -> bool {
    let limpo = texto.trim();
    let Some(resto) = limpo.strip_prefix(['+', '-']) else {
        return false;
    };
    resto.chars().any(|c| c.is_ascii_digit())
        && resto
            .chars()
            .all(|c| c.is_ascii_digit() || c == ',' || c == '.')
}

/// Quantidade de letras de um texto (COM-02: o nome é o texto com mais letras).
fn contar_letras(texto: &str) -> usize {
    texto.chars().filter(|c| c.is_alphabetic()).count()
}

fn eh_texto_nome_comodo(texto: &str) -> bool {
    let limpo = texto.trim();
    if limpo.len() < 2 || limpo.len() > 60 {
        return false;
    }
    if parse_dimensao_abertura(limpo).is_some() {
        return false;
    }
    // Precisa ter ao menos uma letra
    limpo.chars().any(|c| c.is_alphabetic())
}

#[allow(dead_code)]
fn _usa_dist() {
    let _ = distancia_ponto_segmento;
}

#[cfg(test)]
mod testes_n5 {
    use std::collections::BTreeMap;

    use modelo::{Fase, LadoReferencia, PontoPlanta};

    use super::*;
    use crate::tipos::Origem;

    fn parede(x0: f64, y0: f64, x1: f64, y1: f64, e: f64) -> ParedeProposta {
        ParedeProposta {
            inicio: PontoPlanta::novo(x0, y0),
            fim: PontoPlanta::novo(x1, y1),
            espessura: e,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            origem: Origem {
                entidades: Vec::new(),
                regra: "PAR-01".to_string(),
            },
            certeza: Certeza::Certo,
            motivos: Vec::new(),
            origem_dos_valores: BTreeMap::new(),
        }
    }

    /// N5: as paredes do #6 real em volta do cômodo de 11,5 m² (eixos e espessuras como o
    /// reconhecimento deixou, sem vão). A parede de 80 mm termina dentro do pilar de 350 mm, 90 mm
    /// antes do eixo da parede de baixo. Sem a junta em L estendida, o cômodo não fecha.
    #[test]
    fn n5_faces_do_6_real_fecham_o_comodo_de_11_5_m2() {
        let paredes = vec![
            parede(646.5, 4254.0, 646.5, 6254.0, 60.0),
            parede(646.5, -746.0, 646.5, 1254.0, 60.0),
            parede(646.8, 2820.3, 646.8, 7690.3, 80.0),
            parede(646.8, -2179.7, 646.8, 2690.3, 80.0),
            parede(671.8, 2580.3, 671.8, 2880.3, 350.0),
            parede(671.8, 2580.3, 3796.8, 2580.3, 100.0),
            parede(671.8, -7369.7, 671.9, -2119.7, 350.0),
            parede(671.8, -2269.7, 3796.8, -2269.7, 100.0),
            parede(2246.8, -2269.7, 2246.8, -319.7, 100.0),
            parede(2246.8, -319.7, 3796.8, -319.7, 100.0),
            parede(3796.8, -2269.7, 3796.8, 2580.3, 100.0),
        ];
        let faces = extrair_faces_internas(&estender_pontas_em_l(&paredes));
        let areas: Vec<f64> = faces
            .iter()
            .map(|f| area_poligono(&f.contorno) / 1e6)
            .collect();
        assert!(
            areas.iter().any(|a| (a - 11.51).abs() < 0.05),
            "áreas: {areas:?}"
        );
    }
}
