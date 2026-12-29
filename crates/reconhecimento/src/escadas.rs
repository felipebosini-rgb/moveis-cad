//! Reconhecimento de escadas (regra ESC-01):
//! - ≥ 4 segmentos paralelos (≤ 0,5°), mesmo comprimento (±5 mm) em 600..=3000 mm,
//!   espaçamento igual (±5 mm) em 250..=320 mm;
//! - pista a <= 1000 mm: texto `SOBE`/`DESCE`/`S`/`D`, seta (polilinha/segmento transversal) ou
//!   linha de corte cruzando os degraus;
//! - 1 lance reto -> `CaminhoDaEscada::Reta`, `degraus = linhas + 1`, `largura = comprimento`,
//!   `Certeza::Duvida`, motivo `NivelDeChegadaDesconhecido` se não houver pavimento superior;
//! - 2 lances adjacentes com patamar -> `EmL` ou `EmU` com motivo `EscadaComPatamar`.

use std::collections::BTreeMap;

use modelo::{CaminhoDaEscada, PontoPlanta, TipoDeEscada};

use crate::normalizacao::normalizar_identificador;
use crate::perfil::{ClasseCamada, PerfilDeReconhecimento};
use crate::preparo::{DesenhoPreparado, SegmentoExtraido};
use crate::tipos::{
    Certeza, CodigoDeMotivo, EscadaProposta, Origem, OrigemValor, PavimentoProposto,
    ReferenciaEntidade,
};

const TOL_ANGULO_GRAUS: f64 = 0.5;
const TOL_COMP_MM: f64 = 5.0;
const TOL_PISO_MM: f64 = 5.0;
const LARGURA_MIN_MM: f64 = 600.0;
const LARGURA_MAX_MM: f64 = 3000.0;
const PISO_MIN_MM: f64 = 250.0;
const PISO_MAX_MM: f64 = 320.0;
const DIST_PISTA_MAX_MM: f64 = 1000.0;

#[derive(Clone, Debug)]
struct LanceDetectado {
    inicio: PontoPlanta,
    fim: PontoPlanta,
    dir: (f64, f64),
    largura: f64,
    linhas: usize,
    espacamento: f64,
    refs: Vec<ReferenciaEntidade>,
}

fn angulo_normalizado_graus(a: PontoPlanta, b: PontoPlanta) -> f64 {
    let mut ang = (b.y - a.y).atan2(b.x - a.x).to_degrees();
    while ang < 0.0 {
        ang += 180.0;
    }
    while ang >= 180.0 {
        ang -= 180.0;
    }
    ang
}

fn diff_angulo_graus(a: f64, b: f64) -> f64 {
    let d = (a - b).abs();
    d.min(180.0 - d)
}

fn ponto_medio(s: &SegmentoExtraido) -> PontoPlanta {
    PontoPlanta::novo(0.5 * (s.inicio.x + s.fim.x), 0.5 * (s.inicio.y + s.fim.y))
}

fn dist(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Candidatos de degrau com ângulo a até 1 grau de `ang_i`, pela volta em 180° também. Os três
/// trechos não se sobrepõem. A conferência exata (`diff_angulo_graus`) continua em
/// `DegrausParalelos::montar`.
fn candidatos_na_faixa(
    candidatos: &[(usize, f64, f64)],
    ang_i: f64,
) -> impl Iterator<Item = &(usize, f64, f64)> {
    let antes = candidatos.partition_point(|c| c.1 <= ang_i - 179.0);
    let ini_meio = candidatos.partition_point(|c| c.1 < ang_i - 1.0);
    let fim_meio = candidatos.partition_point(|c| c.1 <= ang_i + 1.0);
    let depois = candidatos.partition_point(|c| c.1 < ang_i + 179.0);
    candidatos[..antes]
        .iter()
        .chain(candidatos[ini_meio..fim_meio].iter())
        .chain(candidatos[depois..].iter())
}

/// Degraus paralelos a um ângulo de referência, na faixa de `candidatos_na_faixa`. `itens` são
/// `(proj_u, j, ang_j, comp_j, meio_j)`, com `proj_u` medido na direção de `ang_ref`, ordenados por
/// `proj_u` (`total_cmp`) e depois por `j`. O ponto médio vai junto para não buscar o segmento, que
/// está longe na memória, a cada comparação.
///
/// A lista serve a outro ângulo `ang_i` que esteja perto: ao girar a direção um ângulo pequeno `d`
/// (radianos), a projeção de um ponto a uma distância `R` da origem muda no máximo `R·d`, e a
/// distância entre duas projeções, no máximo `2·R·d`. Com `2·R·d` até 0,5 mm, a folga de 1 mm
/// ainda pega todos. A faixa de 1 grau cobre os 0,5 da regra mais esse `d`: com `d` de até 0,5
/// grau, por isso `serve_para` também exige `|ang_i - ang_ref| <= 0.4` (importa quando o raio é
/// pequeno).
struct DegrausParalelos {
    ang_ref: f64,
    raio_mm: f64,
    itens: Vec<(f64, usize, f64, f64, PontoPlanta)>,
}

impl DegrausParalelos {
    fn montar(
        segmentos: &[SegmentoExtraido],
        candidatos: &[(usize, f64, f64)],
        ang_ref: f64,
    ) -> Self {
        let rad = ang_ref.to_radians();
        let u = (rad.cos(), rad.sin()); // direção ao longo do degrau
        let mut itens: Vec<(f64, usize, f64, f64, PontoPlanta)> = Vec::new();
        let mut raio_mm = 0.0_f64;
        for &(j, ang_j, comp_j) in candidatos_na_faixa(candidatos, ang_ref) {
            let mj = ponto_medio(&segmentos[j]);
            let r = mj.x.hypot(mj.y);
            raio_mm = if r.is_finite() {
                raio_mm.max(r)
            } else {
                f64::INFINITY
            };
            let proj_u_j = mj.x * u.0 + mj.y * u.1;
            itens.push((proj_u_j, j, ang_j, comp_j, mj));
        }
        itens.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        Self {
            ang_ref,
            raio_mm,
            itens,
        }
    }

    /// `true` se a lista serve ao ângulo `ang_i` (ver a explicação na struct).
    fn serve_para(&self, ang_i: f64) -> bool {
        if ang_i.to_bits() == self.ang_ref.to_bits() {
            return true;
        }
        let d = (ang_i - self.ang_ref).abs();
        2.0 * self.raio_mm * d.to_radians() <= 0.5 && d <= 0.4
    }
}

/// Grupo do degrau `i`, na ordem de `itens`: `(j, proj_v_j, comp_j)`. Confere item a item, na
/// ordem do laço antigo: `usados`, o ângulo (`TOL_ANGULO_GRAUS`), o comprimento (`TOL_COMP_MM`) e,
/// por fim, a distância em `u` do ângulo de `i` (`<= 30 mm`). Só percorre o intervalo de `itens`
/// em volta de `i`, medido na direção de `ang_ref`, com folga de 31 mm. Projeção não finita devolve
/// vazio, como antes.
fn grupo_de_degraus(
    paralelos: &DegrausParalelos,
    segmentos: &[SegmentoExtraido],
    usados: &[bool],
    i: usize,
    ang_i: f64,
    comp_i: f64,
) -> Vec<(usize, f64, f64)> {
    let mut grupo = Vec::new();
    let mi = ponto_medio(&segmentos[i]);
    let rad_ref = paralelos.ang_ref.to_radians();
    let proj_ref_i = mi.x * rad_ref.cos() + mi.y * rad_ref.sin();
    if !proj_ref_i.is_finite() {
        return grupo;
    }
    let rad = ang_i.to_radians();
    let u = (rad.cos(), rad.sin()); // direção ao longo do degrau
    let v = (-rad.sin(), rad.cos()); // direção perpendicular (ao longo do lance)
    let proj_u_i = mi.x * u.0 + mi.y * u.1;
    let itens = &paralelos.itens;
    let ini = itens.partition_point(|it| it.0.total_cmp(&(proj_ref_i - 31.0)).is_lt());
    let fim = itens.partition_point(|it| it.0.total_cmp(&(proj_ref_i + 31.0)).is_le());
    for &(_, j, ang_j, comp_j, mj) in &itens[ini..fim] {
        if usados[j] {
            continue;
        }
        if diff_angulo_graus(ang_i, ang_j) > TOL_ANGULO_GRAUS {
            continue;
        }
        if (comp_i - comp_j).abs() > TOL_COMP_MM {
            continue;
        }
        let proj_u_j = mj.x * u.0 + mj.y * u.1;
        if (proj_u_j - proj_u_i).abs() <= 30.0 {
            let proj_v_j = mj.x * v.0 + mj.y * v.1;
            grupo.push((j, proj_v_j, comp_j));
        }
    }
    grupo
}

fn tem_pista_de_escada(
    preparado: &DesenhoPreparado,
    lance: &LanceDetectado,
    usados: &[bool],
) -> bool {
    let min_x = lance.inicio.x.min(lance.fim.x) - lance.largura * 0.5 - DIST_PISTA_MAX_MM;
    let max_x = lance.inicio.x.max(lance.fim.x) + lance.largura * 0.5 + DIST_PISTA_MAX_MM;
    let min_y = lance.inicio.y.min(lance.fim.y) - lance.largura * 0.5 - DIST_PISTA_MAX_MM;
    let max_y = lance.inicio.y.max(lance.fim.y) + lance.largura * 0.5 + DIST_PISTA_MAX_MM;

    // 1. Texto SOBE / DESCE / S / D / ESCADA próximo.
    for t in &preparado.textos {
        if t.posicao.x < min_x || t.posicao.x > max_x || t.posicao.y < min_y || t.posicao.y > max_y
        {
            continue;
        }
        let norm = normalizar_identificador(&t.texto);
        let palavras: Vec<&str> = norm
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect();
        if palavras
            .iter()
            .any(|p| matches!(*p, "SOBE" | "DESCE" | "S" | "D" | "ESCADA"))
        {
            return true;
        }
    }

    // 2. Linha de corte (inclinada sobre os degraus, cruza o eixo) ou seta (longitudinal, sobre o
    // eixo da escada). Não vale parede (a parede ao lado da escada não é pista) nem camada ignorada.
    let ang_degrau = angulo_normalizado_graus(
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(-lance.dir.1, lance.dir.0),
    );
    let ang_corrida = angulo_normalizado_graus(
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(lance.dir.0, lance.dir.1),
    );
    for (idx, seg) in preparado.segmentos.iter().enumerate() {
        if usados[idx]
            || matches!(seg.classe, ClasseCamada::Ignorar | ClasseCamada::Parede)
            || seg.comprimento() < 200.0
        {
            continue;
        }
        let ang = angulo_normalizado_graus(seg.inicio, seg.fim);
        // Linha de corte: não paralela aos degraus (> 15° de diferença) e cruzando o eixo.
        if diff_angulo_graus(ang, ang_degrau) > 15.0 && cruza_o_eixo_do_lance(seg, lance) {
            return true;
        }
        // Seta: paralela à corrida, sobre o eixo, cobrindo pelo menos metade do lance.
        if diff_angulo_graus(ang, ang_corrida) <= 15.0 && segue_o_eixo_do_lance(seg, lance) {
            return true;
        }
    }

    false
}

/// Se o segmento segue o eixo do lance: as pontas ficam dentro da largura da escada (com folga) e
/// a sobreposição com o lance é de pelo menos metade do comprimento dele.
fn segue_o_eixo_do_lance(seg: &SegmentoExtraido, lance: &LanceDetectado) -> bool {
    let (a, b) = (lance.inicio, lance.fim);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let comp = dx.hypot(dy);
    if comp <= 1e-9 {
        return false;
    }
    let (ux, uy) = (dx / comp, dy / comp);
    let ao_longo = |p: PontoPlanta| (p.x - a.x) * ux + (p.y - a.y) * uy;
    let atravessado = |p: PontoPlanta| ((p.x - a.x) * -uy + (p.y - a.y) * ux).abs();
    let meia_largura = lance.largura * 0.5 + TOLERANCIA_CORTE_MM;
    if atravessado(seg.inicio) > meia_largura || atravessado(seg.fim) > meia_largura {
        return false;
    }
    let (t1, t2) = (ao_longo(seg.inicio), ao_longo(seg.fim));
    let sobreposicao = (t1.max(t2).min(comp) - t1.min(t2).max(0.0)).max(0.0);
    sobreposicao >= 0.5 * comp
}

/// Tolerância (mm) além das pontas do eixo do lance para a linha de corte ainda contar como
/// cruzando os degraus.
const TOLERANCIA_CORTE_MM: f64 = 100.0;

/// Se o segmento cruza o eixo do lance dentro do comprimento dele (as pontas do segmento ficam de
/// lados opostos do eixo, e o cruzamento cai entre o início e o fim do lance).
fn cruza_o_eixo_do_lance(seg: &SegmentoExtraido, lance: &LanceDetectado) -> bool {
    let (a, b) = (lance.inicio, lance.fim);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let comp = dx.hypot(dy);
    if comp <= 1e-9 {
        return false;
    }
    // Lado do eixo de cada ponta (proporcional à distância com sinal).
    let lado = |p: PontoPlanta| (p.x - a.x) * dy - (p.y - a.y) * dx;
    let (s1, s2) = (lado(seg.inicio), lado(seg.fim));
    if s1 * s2 > 0.0 || (s1 - s2).abs() <= 1e-9 {
        return false;
    }
    let t = s1 / (s1 - s2);
    let cruzamento = PontoPlanta::novo(
        seg.inicio.x + t * (seg.fim.x - seg.inicio.x),
        seg.inicio.y + t * (seg.fim.y - seg.inicio.y),
    );
    let ao_longo = ((cruzamento.x - a.x) * dx + (cruzamento.y - a.y) * dy) / comp;
    (-TOLERANCIA_CORTE_MM..=comp + TOLERANCIA_CORTE_MM).contains(&ao_longo)
}

/// Reconhece escadas no desenho preparado (regra ESC-01).
/// Nível de saída e de chegada de uma escada, pela ilha (pavimento) em que o começo dela cai. A
/// chegada é o pavimento de ordem seguinte. Sem pavimento reconhecido (um único nível) a saída é
/// 0 e não há motivo. Terceiro valor: se a saída foi achada.
fn niveis_da_escada(
    pavimentos: &[PavimentoProposto],
    inicio: PontoPlanta,
) -> (usize, Option<usize>, bool) {
    if pavimentos.is_empty() {
        return (0, None, true);
    }
    let dentro = |p: &PavimentoProposto| {
        let min_x = p.contorno.iter().map(|q| q.x).fold(f64::INFINITY, f64::min);
        let max_x = p
            .contorno
            .iter()
            .map(|q| q.x)
            .fold(f64::NEG_INFINITY, f64::max);
        let min_y = p.contorno.iter().map(|q| q.y).fold(f64::INFINITY, f64::min);
        let max_y = p
            .contorno
            .iter()
            .map(|q| q.y)
            .fold(f64::NEG_INFINITY, f64::max);
        inicio.x >= min_x && inicio.x <= max_x && inicio.y >= min_y && inicio.y <= max_y
    };
    let Some(saida) = pavimentos.iter().position(dentro) else {
        return (0, None, false);
    };
    let ordem_chegada = pavimentos[saida].ordem + 1;
    let chegada = pavimentos.iter().position(|p| p.ordem == ordem_chegada);
    (saida, chegada, true)
}

fn motivos_de_nivel(nivel_chegada: Option<usize>, saida_achada: bool) -> Vec<CodigoDeMotivo> {
    let mut motivos = Vec::new();
    if !saida_achada {
        motivos.push(CodigoDeMotivo::NivelDeSaidaDesconhecido);
    }
    if nivel_chegada.is_none() {
        motivos.push(CodigoDeMotivo::NivelDeChegadaDesconhecido);
    }
    motivos
}

pub fn reconhecer_escadas(
    preparado: &DesenhoPreparado,
    pavimentos: &[PavimentoProposto],
    perfil: &PerfilDeReconhecimento,
) -> Vec<EscadaProposta> {
    let n = preparado.segmentos.len();
    let mut usados = vec![false; n];

    // Filtra candidatos de degrau: comprimento entre 600 e 3000 mm, não vindos de hachura.
    let mut candidatos: Vec<(usize, f64, f64)> = Vec::new();
    for (i, s) in preparado.segmentos.iter().enumerate() {
        if s.de_hachura || s.classe == ClasseCamada::Ignorar {
            continue;
        }
        let comp = s.comprimento();
        if (LARGURA_MIN_MM..=LARGURA_MAX_MM).contains(&comp) {
            let ang = angulo_normalizado_graus(s.inicio, s.fim);
            candidatos.push((i, ang, comp));
        }
    }
    // Ordenação determinística por ângulo, comprimento e coordenadas.
    candidatos.sort_by(|a, b| {
        a.1.total_cmp(&b.1)
            .then(a.2.total_cmp(&b.2))
            .then(a.0.cmp(&b.0))
    });

    let mut lances: Vec<LanceDetectado> = Vec::new();
    // Os candidatos vêm ordenados por ângulo: a lista de paralelos é reaproveitada enquanto
    // `serve_para` aceita o ângulo do degrau, e refeita só quando não serve mais.
    let mut paralelos: Option<DegrausParalelos> = None;

    for &(i, ang_i, comp_i) in &candidatos {
        if usados[i] {
            continue;
        }
        // Reúne os segmentos paralelos, de mesmo comprimento e alinhados na direção do degrau (±30 mm).
        let do_angulo = match paralelos.take() {
            Some(p) if p.serve_para(ang_i) => p,
            _ => DegrausParalelos::montar(&preparado.segmentos, &candidatos, ang_i),
        };
        let mut grupo =
            grupo_de_degraus(&do_angulo, &preparado.segmentos, &usados, i, ang_i, comp_i);
        paralelos = Some(do_angulo);
        if grupo.len() < 4 {
            continue;
        }
        grupo.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));

        // Procura a maior sequência contígua com espaçamento igual (±5 mm) em 250..=320 mm.
        let mut melhor_seq: Vec<usize> = Vec::new();
        let mut k = 0;
        while k + 1 < grupo.len() {
            let d0 = grupo[k + 1].1 - grupo[k].1;
            if !(PISO_MIN_MM..=PISO_MAX_MM).contains(&d0) {
                k += 1;
                continue;
            }
            let mut seq = vec![k, k + 1];
            let mut m = k + 1;
            while m + 1 < grupo.len() {
                let dm = grupo[m + 1].1 - grupo[m].1;
                if (dm - d0).abs() <= TOL_PISO_MM && (PISO_MIN_MM..=PISO_MAX_MM).contains(&dm) {
                    seq.push(m + 1);
                    m += 1;
                } else {
                    break;
                }
            }
            if seq.len() >= 4 && seq.len() > melhor_seq.len() {
                melhor_seq = seq;
            }
            k = m;
        }

        if melhor_seq.len() < 4 {
            continue;
        }

        let seg_indices: Vec<usize> = melhor_seq.iter().map(|&idx| grupo[idx].0).collect();
        let largura_media =
            melhor_seq.iter().map(|&idx| grupo[idx].2).sum::<f64>() / (melhor_seq.len() as f64);
        let espacamento = (grupo[*melhor_seq.last().unwrap()].1 - grupo[melhor_seq[0]].1)
            / ((melhor_seq.len() - 1) as f64);
        let p_ini = ponto_medio(&preparado.segmentos[*seg_indices.first().unwrap()]);
        let p_fim = ponto_medio(&preparado.segmentos[*seg_indices.last().unwrap()]);
        let len_lance = dist(p_ini, p_fim).max(1.0);
        let dir = (
            (p_fim.x - p_ini.x) / len_lance,
            (p_fim.y - p_ini.y) / len_lance,
        );

        let mut refs = Vec::new();
        for &si in &seg_indices {
            refs.extend(preparado.segmentos[si].refs.iter().cloned());
        }
        refs.sort();
        refs.dedup();

        let lance = LanceDetectado {
            inicio: p_ini,
            fim: p_fim,
            dir,
            largura: largura_media,
            linhas: seg_indices.len(),
            espacamento,
            refs,
        };

        // Marca temporariamente para não confundir degraus com pista transversal.
        for &si in &seg_indices {
            usados[si] = true;
        }
        if tem_pista_de_escada(preparado, &lance, &usados) {
            lances.push(lance);
        } else {
            for &si in &seg_indices {
                usados[si] = false;
            }
        }
    }

    // Emparelhar lances adjacentes em L ou em U (patamar <= 2000 mm).
    let mut lance_usado = vec![false; lances.len()];
    let mut saida: Vec<EscadaProposta> = Vec::new();

    for i in 0..lances.len() {
        if lance_usado[i] {
            continue;
        }
        let mut par: Option<usize> = None;
        for j in (i + 1)..lances.len() {
            if lance_usado[j] {
                continue;
            }
            if (lances[i].largura - lances[j].largura).abs() > 100.0 {
                continue;
            }
            let d_min = dist(lances[i].fim, lances[j].inicio)
                .min(dist(lances[i].fim, lances[j].fim))
                .min(dist(lances[i].inicio, lances[j].inicio))
                .min(dist(lances[i].inicio, lances[j].fim));
            if d_min <= 2000.0 {
                par = Some(j);
                break;
            }
        }

        let mut origem_vals = BTreeMap::new();
        origem_vals.insert("largura".into(), OrigemValor::Geometria);
        origem_vals.insert("degraus".into(), OrigemValor::Geometria);
        // O patamar não é medido: vem do perfil e sai marcado como do perfil (A DEFINIR).
        origem_vals.insert("patamar".into(), OrigemValor::Perfil);

        if let Some(j) = par {
            lance_usado[i] = true;
            lance_usado[j] = true;
            let a = &lances[i];
            let b = &lances[j];
            let dot = (a.dir.0 * b.dir.0 + a.dir.1 * b.dir.1).abs();
            let largura = 0.5 * (a.largura + b.largura);
            let degraus = (a.linhas + b.linhas + 2) as u32;
            let mut refs = a.refs.clone();
            refs.extend(b.refs.iter().cloned());
            refs.sort();
            refs.dedup();

            let caminho = if dot < 0.3 {
                // Lances aproximadamente ortogonais -> EmL.
                let canto =
                    PontoPlanta::novo(0.5 * (a.fim.x + b.inicio.x), 0.5 * (a.fim.y + b.inicio.y));
                CaminhoDaEscada::EmL {
                    inicio: a.inicio,
                    canto,
                    fim: b.fim,
                    patamar: perfil.patamar_escada_mm,
                }
            } else {
                // Lances paralelos -> EmU.
                CaminhoDaEscada::EmU {
                    inicio: a.inicio,
                    canto1: a.fim,
                    canto2: b.inicio,
                    fim: b.fim,
                    patamar: perfil.patamar_escada_mm,
                }
            };

            let (nivel_saida, nivel_chegada, saida_achada) = niveis_da_escada(pavimentos, a.inicio);
            let mut motivos = vec![CodigoDeMotivo::EscadaComPatamar];
            motivos.extend(motivos_de_nivel(nivel_chegada, saida_achada));
            saida.push(EscadaProposta {
                caminho,
                largura,
                degraus,
                tipo: TipoDeEscada::Escada,
                nivel_saida,
                nivel_chegada,
                origem: Origem {
                    entidades: refs,
                    regra: "ESC-01".into(),
                },
                certeza: Certeza::Duvida,
                motivos,
                origem_dos_valores: origem_vals,
            });
        } else {
            lance_usado[i] = true;
            let a = &lances[i];
            let (nivel_saida, nivel_chegada, saida_achada) = niveis_da_escada(pavimentos, a.inicio);
            let motivos = motivos_de_nivel(nivel_chegada, saida_achada);
            // Estende inicio/fim por meio piso para cobrir o primeiro e o último degrau.
            let meia = 0.5 * a.espacamento;
            let inicio =
                PontoPlanta::novo(a.inicio.x - a.dir.0 * meia, a.inicio.y - a.dir.1 * meia);
            let fim = PontoPlanta::novo(a.fim.x + a.dir.0 * meia, a.fim.y + a.dir.1 * meia);
            saida.push(EscadaProposta {
                caminho: CaminhoDaEscada::Reta { inicio, fim },
                largura: a.largura,
                degraus: (a.linhas + 1) as u32,
                tipo: TipoDeEscada::Escada,
                nivel_saida,
                nivel_chegada,
                origem: Origem {
                    entidades: a.refs.clone(),
                    regra: "ESC-01".into(),
                },
                certeza: Certeza::Duvida,
                motivos,
                origem_dos_valores: origem_vals,
            });
        }
    }

    saida.sort_by(|a, b| {
        let pa = match a.caminho {
            CaminhoDaEscada::Reta { inicio, .. }
            | CaminhoDaEscada::EmL { inicio, .. }
            | CaminhoDaEscada::EmU { inicio, .. } => inicio,
        };
        let pb = match b.caminho {
            CaminhoDaEscada::Reta { inicio, .. }
            | CaminhoDaEscada::EmL { inicio, .. }
            | CaminhoDaEscada::EmU { inicio, .. } => inicio,
        };
        pa.x.total_cmp(&pb.x).then(pa.y.total_cmp(&pb.y))
    });
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Gerador congruencial de semente fixa: o sorteio tem de sair igual em toda rodada.
    struct Sorteio(u64);

    impl Sorteio {
        fn prox(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }

        fn ate(&mut self, n: u64) -> u64 {
            self.prox() % n
        }
    }

    const ANGULOS_SORTEADOS: [f64; 9] = [0.0, 0.2, 0.5, 0.7, 45.0, 90.0, 179.4, 179.6, 179.9];

    /// Desenho de 60 segmentos. O ângulo sorteado ganha um desvio de até 4 × 1e-9 grau, e em um
    /// terço dos segmentos até 4 × 0,01 grau, para a lista ser reaproveitada com ângulo de bits
    /// diferentes. Comprimento de 800 a 820 mm (passos de 2 mm); pontos médios de 0 a 290 mm
    /// (passos de 10 mm). Um terço marcado como usado.
    fn desenho_sorteado(sorteio: &mut Sorteio) -> (Vec<SegmentoExtraido>, Vec<bool>) {
        let mut segmentos = Vec::new();
        let mut usados = Vec::new();
        for _ in 0..60 {
            let mut ang = ANGULOS_SORTEADOS[sorteio.ate(ANGULOS_SORTEADOS.len() as u64) as usize];
            ang += sorteio.ate(5) as f64 * 1e-9;
            if sorteio.ate(3) == 0 {
                ang += sorteio.ate(5) as f64 * 0.01;
            }
            let comp = (800 + 2 * sorteio.ate(11)) as f64;
            // A posição sorteada é a do ponto médio; início e fim saem dele, meio comprimento para
            // cada lado na direção do ângulo.
            let x = (10 * sorteio.ate(30)) as f64;
            let y = (10 * sorteio.ate(30)) as f64;
            let rad = ang.to_radians();
            let (dx, dy) = (0.5 * comp * rad.cos(), 0.5 * comp * rad.sin());
            segmentos.push(SegmentoExtraido {
                inicio: PontoPlanta::novo(x - dx, y - dy),
                fim: PontoPlanta::novo(x + dx, y + dy),
                camada: String::new(),
                classe: ClasseCamada::Desconhecida,
                refs: Vec::new(),
                de_hachura: false,
            });
            usados.push(sorteio.ate(3) == 0);
        }
        (segmentos, usados)
    }

    /// Laço de antes: compara o degrau `i` com todos os candidatos. Só para conferir
    /// `grupo_de_degraus`.
    fn grupo_comparando_tudo(
        segmentos: &[SegmentoExtraido],
        candidatos: &[(usize, f64, f64)],
        usados: &[bool],
        i: usize,
        ang_i: f64,
        comp_i: f64,
    ) -> Vec<(usize, f64, f64)> {
        let rad = ang_i.to_radians();
        let u = (rad.cos(), rad.sin());
        let v = (-rad.sin(), rad.cos());
        let mi = ponto_medio(&segmentos[i]);
        let proj_u_i = mi.x * u.0 + mi.y * u.1;
        let mut grupo = Vec::new();
        for &(j, ang_j, comp_j) in candidatos {
            if usados[j] {
                continue;
            }
            if diff_angulo_graus(ang_i, ang_j) > TOL_ANGULO_GRAUS {
                continue;
            }
            if (comp_i - comp_j).abs() > TOL_COMP_MM {
                continue;
            }
            let mj = ponto_medio(&segmentos[j]);
            let proj_u_j = mj.x * u.0 + mj.y * u.1;
            if (proj_u_j - proj_u_i).abs() <= 30.0 {
                let proj_v_j = mj.x * v.0 + mj.y * v.1;
                grupo.push((j, proj_v_j, comp_j));
            }
        }
        grupo
    }

    #[test]
    fn grupo_por_indice_e_igual_ao_grupo_que_compara_tudo() {
        let mut sorteio = Sorteio(20_261_229);
        let mut grupos_com_dois_ou_mais = 0usize;
        let mut grupos_que_cruzam_a_volta = 0usize;
        let mut reaproveitamentos_com_bits_diferentes = 0usize;
        for _ in 0..200 {
            let (segmentos, mut usados) = desenho_sorteado(&mut sorteio);
            let mut candidatos: Vec<(usize, f64, f64)> = segmentos
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    (
                        i,
                        angulo_normalizado_graus(s.inicio, s.fim),
                        s.comprimento(),
                    )
                })
                .collect();
            candidatos.sort_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then(a.2.total_cmp(&b.2))
                    .then(a.0.cmp(&b.0))
            });
            // Uma lista só, como no laço real: reaproveitada enquanto `serve_para` aceita.
            let mut paralelos: Option<DegrausParalelos> = None;
            for &(i, ang_i, comp_i) in &candidatos {
                if !usados[i] {
                    let do_angulo = match paralelos.take() {
                        Some(p) if p.serve_para(ang_i) => {
                            if p.ang_ref.to_bits() != ang_i.to_bits() {
                                reaproveitamentos_com_bits_diferentes += 1;
                            }
                            p
                        }
                        _ => DegrausParalelos::montar(&segmentos, &candidatos, ang_i),
                    };
                    let mut novo =
                        grupo_de_degraus(&do_angulo, &segmentos, &usados, i, ang_i, comp_i);
                    paralelos = Some(do_angulo);
                    let mut antigo =
                        grupo_comparando_tudo(&segmentos, &candidatos, &usados, i, ang_i, comp_i);
                    antigo.sort_by_key(|g| g.0);
                    novo.sort_by_key(|g| g.0);

                    assert_eq!(antigo.len(), novo.len(), "tamanho do grupo do degrau {i}");
                    for (a, b) in antigo.iter().zip(&novo) {
                        assert_eq!(a.0, b.0, "índice no grupo do degrau {i}");
                        assert_eq!(
                            a.1.to_bits(),
                            b.1.to_bits(),
                            "proj_v no grupo do degrau {i}"
                        );
                        assert_eq!(a.2.to_bits(), b.2.to_bits(), "comp no grupo do degrau {i}");
                    }
                    if antigo.len() >= 2 {
                        grupos_com_dois_ou_mais += 1;
                        // Algum item do outro lado da volta: diferença direta dos ângulos acima de 90°.
                        let cruza_a_volta = antigo.iter().any(|g| {
                            let ang_j =
                                angulo_normalizado_graus(segmentos[g.0].inicio, segmentos[g.0].fim);
                            (ang_i - ang_j).abs() > 90.0
                        });
                        if cruza_a_volta {
                            grupos_que_cruzam_a_volta += 1;
                        }
                    }
                }
                // Entre um degrau e outro, `usados` muda num segmento sorteado, como no laço real.
                let k = sorteio.ate(usados.len() as u64) as usize;
                usados[k] = !usados[k];
            }
        }
        assert!(
            grupos_com_dois_ou_mais >= 1000,
            "só {grupos_com_dois_ou_mais} grupos com 2 itens ou mais: o sorteio não exercitou o laço"
        );
        assert!(
            grupos_que_cruzam_a_volta >= 100,
            "só {grupos_que_cruzam_a_volta} grupos com item do outro lado da volta em 180°"
        );
        assert!(
            reaproveitamentos_com_bits_diferentes >= 500,
            "só {reaproveitamentos_com_bits_diferentes} reaproveitamentos com ângulo de bits diferentes"
        );
    }
}
