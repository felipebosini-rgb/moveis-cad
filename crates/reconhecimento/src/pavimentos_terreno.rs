//! Reconhecimento de pavimentos lado a lado (PAV-01) e terreno/lote (TER-01).

use modelo::PontoPlanta;

use crate::normalizacao::normalizar_identificador;
use crate::preparo::DesenhoPreparado;
use crate::tipos::{
    Certeza, CodigoDeMotivo, Origem, ParedeProposta, PavimentoProposto, TerrenoProposto,
};

const DIST_MESMA_ILHA_MM: f64 = 1000.0;
const GAP_MIN_PAVIMENTOS_MM: f64 = 5000.0;
const DIST_MAX_TITULO_PAV_MM: f64 = 3000.0;
const SOBREPOSICAO_MIN_PAV: f64 = 0.70;

const PALAVRAS_PAVIMENTO: &[&str] = &[
    "PLANTA",
    "PAVIMENTO",
    "TERREO",
    "SUPERIOR",
    "SUBSOLO",
    "COBERTURA",
    "MEZANINO",
];

const PALAVRAS_TERRENO: &[&str] = &["TERRENO", "LOTE", "DIVISA", "LIMITE", "ALINHAMENTO"];

#[derive(Clone, Copy, Debug)]
struct BBox {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl BBox {
    fn largura(self) -> f64 {
        (self.max_x - self.min_x).max(0.0)
    }
    fn altura(self) -> f64 {
        (self.max_y - self.min_y).max(0.0)
    }
    fn area(self) -> f64 {
        self.largura() * self.altura()
    }
    fn gap_para(self, outro: BBox) -> f64 {
        let gx = (outro.min_x - self.max_x)
            .max(self.min_x - outro.max_x)
            .max(0.0);
        let gy = (outro.min_y - self.max_y)
            .max(self.min_y - outro.max_y)
            .max(0.0);
        gx.hypot(gy)
    }
    fn contorno(self) -> Vec<PontoPlanta> {
        vec![
            PontoPlanta::novo(self.min_x, self.min_y),
            PontoPlanta::novo(self.max_x, self.min_y),
            PontoPlanta::novo(self.max_x, self.max_y),
            PontoPlanta::novo(self.min_x, self.max_y),
        ]
    }
}

fn dist_seg_seg(a1: PontoPlanta, a2: PontoPlanta, b1: PontoPlanta, b2: PontoPlanta) -> f64 {
    let pt_seg = |p: PontoPlanta, s1: PontoPlanta, s2: PontoPlanta| {
        let dx = s2.x - s1.x;
        let dy = s2.y - s1.y;
        let l2 = dx * dx + dy * dy;
        if l2 <= 1e-9 {
            return (p.x - s1.x).hypot(p.y - s1.y);
        }
        let t = (((p.x - s1.x) * dx + (p.y - s1.y) * dy) / l2).clamp(0.0, 1.0);
        (p.x - (s1.x + t * dx)).hypot(p.y - (s1.y + t * dy))
    };
    pt_seg(a1, b1, b2)
        .min(pt_seg(a2, b1, b2))
        .min(pt_seg(b1, a1, a2))
        .min(pt_seg(b2, a1, a2))
}

/// Agrupa paredes em ilhas (tocando ou a `<= 1000 mm`).
fn agrupar_ilhas(paredes: &[ParedeProposta]) -> Vec<(Vec<usize>, BBox)> {
    let n = paredes.len();
    let mut visitado = vec![false; n];
    let mut ilhas = Vec::new();

    for i in 0..n {
        if visitado[i] {
            continue;
        }
        visitado[i] = true;
        let mut fila = vec![i];
        let mut membros = Vec::new();
        while let Some(u) = fila.pop() {
            membros.push(u);
            for v in 0..n {
                if !visitado[v]
                    && dist_seg_seg(
                        paredes[u].inicio,
                        paredes[u].fim,
                        paredes[v].inicio,
                        paredes[v].fim,
                    ) <= DIST_MESMA_ILHA_MM
                {
                    visitado[v] = true;
                    fila.push(v);
                }
            }
        }
        membros.sort_unstable();
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &m in &membros {
            let p = &paredes[m];
            for pt in [p.inicio, p.fim] {
                min_x = min_x.min(pt.x);
                min_y = min_y.min(pt.y);
                max_x = max_x.max(pt.x);
                max_y = max_y.max(pt.y);
            }
        }
        ilhas.push((
            membros,
            BBox {
                min_x,
                min_y,
                max_x,
                max_y,
            },
        ));
    }
    ilhas
}

/// Sobreposição normalizada (IoU de retângulos) após alinhar o canto inferior esquerdo.
fn sobreposicao_alinhada(a: BBox, b: BBox) -> f64 {
    let iw = a.largura().min(b.largura());
    let ih = a.altura().min(b.altura());
    let inter = iw * ih;
    let uniao = a.area() + b.area() - inter;
    if uniao <= 1e-6 { 0.0 } else { inter / uniao }
}

/// Folga (mm) para aceitar um texto de nível um pouco fora da caixa da ilha.
const FOLGA_TEXTO_NIVEL_MM: f64 = 300.0;

/// I9: a elevação do pavimento vem dos textos de nível (COM-04) dentro da sua ilha. Só vale
/// quando todos os textos concordam; se houver mais de um valor, fica `None` (A DEFINIR).
fn elevacao_dos_textos(preparado: &DesenhoPreparado, bb: BBox) -> Option<f64> {
    let mut valores: Vec<f64> = preparado
        .textos
        .iter()
        .filter(|t| {
            t.posicao.x >= bb.min_x - FOLGA_TEXTO_NIVEL_MM
                && t.posicao.x <= bb.max_x + FOLGA_TEXTO_NIVEL_MM
                && t.posicao.y >= bb.min_y - FOLGA_TEXTO_NIVEL_MM
                && t.posicao.y <= bb.max_y + FOLGA_TEXTO_NIVEL_MM
        })
        .filter_map(|t| crate::comodos::parse_nivel_mm(&t.texto))
        .filter(|v| v.is_finite())
        .collect();
    valores.sort_by(f64::total_cmp);
    valores.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    match valores.as_slice() {
        [unico] => Some(*unico),
        _ => None,
    }
}

fn titulo_da_ilha(preparado: &DesenhoPreparado, bb: BBox) -> Option<String> {
    let mut melhor: Option<(f64, String)> = None;
    for t in &preparado.textos {
        let gx = (bb.min_x - t.posicao.x)
            .max(t.posicao.x - bb.max_x)
            .max(0.0);
        let gy = (bb.min_y - t.posicao.y)
            .max(t.posicao.y - bb.max_y)
            .max(0.0);
        if gx.hypot(gy) > DIST_MAX_TITULO_PAV_MM {
            continue;
        }
        let norm = normalizar_identificador(&t.texto);
        if PALAVRAS_PAVIMENTO.iter().any(|&kw| norm.contains(kw)) {
            let peso = t.altura;
            if melhor.as_ref().is_none_or(|m| peso > m.0) {
                melhor = Some((peso, t.texto.trim().to_owned()));
            }
        }
    }
    melhor.map(|m| m.1)
}

/// Reconhece pavimentos lado a lado (regra PAV-01).
pub fn reconhecer_pavimentos(
    preparado: &DesenhoPreparado,
    paredes: &[ParedeProposta],
) -> Vec<PavimentoProposto> {
    let ilhas = agrupar_ilhas(paredes);
    if ilhas.len() < 2 {
        return Vec::new();
    }

    // Verifica se há ilhas separadas por > 5 m com >= 70% de sobreposição após alinhamento.
    let mut qualificadas: Vec<usize> = Vec::new();
    for i in 0..ilhas.len() {
        let mut casa_com_alguma = false;
        for j in 0..ilhas.len() {
            if i == j {
                continue;
            }
            if ilhas[i].1.gap_para(ilhas[j].1) > GAP_MIN_PAVIMENTOS_MM
                && sobreposicao_alinhada(ilhas[i].1, ilhas[j].1) >= SOBREPOSICAO_MIN_PAV
            {
                casa_com_alguma = true;
                break;
            }
        }
        if casa_com_alguma {
            qualificadas.push(i);
        }
    }

    if qualificadas.len() < 2 {
        return Vec::new();
    }

    // Ordenação preliminar: esquerda->direita, depois cima->baixo.
    qualificadas.sort_by(|&a, &b| {
        ilhas[a]
            .1
            .min_x
            .total_cmp(&ilhas[b].1.min_x)
            .then(ilhas[b].1.min_y.total_cmp(&ilhas[a].1.min_y))
    });

    // Extrai nomes e atribui ordens (TERREO = 0, SUBSOLO < 0, demais 1, 2...).
    struct CandPav {
        ilha_idx: usize,
        nome: String,
        ordem: i32,
        elevacao: Option<f64>,
        bb: BBox,
    }

    let mut cands: Vec<CandPav> = Vec::new();
    let mut prox_acima = 1i32;
    let mut prox_subsolo = -1i32;
    let mut ja_tem_terreo = false;

    for (pos, &ilha_idx) in qualificadas.iter().enumerate() {
        let bb = ilhas[ilha_idx].1;
        let nome =
            titulo_da_ilha(preparado, bb).unwrap_or_else(|| format!("Pavimento {}", pos + 1));
        let norm = normalizar_identificador(&nome);
        // Ordem pelo nome; a elevação não é lida dos textos (vira "A DEFINIR" na tela), nem o
        // Térreo ganha 0 sem texto.
        let ordem = if norm.contains("TERREO") && !ja_tem_terreo {
            ja_tem_terreo = true;
            0
        } else if norm.contains("SUBSOLO") {
            let o = prox_subsolo;
            prox_subsolo -= 1;
            o
        } else {
            let o = prox_acima;
            prox_acima += 1;
            o
        };
        let elevacao = elevacao_dos_textos(preparado, bb);
        cands.push(CandPav {
            ilha_idx,
            nome,
            ordem,
            elevacao,
            bb,
        });
    }

    cands.sort_by_key(|c| c.ordem);
    let origem_ref = cands[0].bb;

    cands
        .into_iter()
        .map(|c| {
            let mut refs = Vec::new();
            for &pi in &ilhas[c.ilha_idx].0 {
                refs.extend(paredes[pi].origem.entidades.iter().cloned());
            }
            refs.sort();
            refs.dedup();
            PavimentoProposto {
                nome: c.nome,
                ordem: c.ordem,
                elevacao: c.elevacao,
                deslocamento_alinhamento: PontoPlanta::novo(
                    origem_ref.min_x - c.bb.min_x,
                    origem_ref.min_y - c.bb.min_y,
                ),
                contorno: c.bb.contorno(),
                origem: Origem {
                    entidades: refs,
                    regra: "PAV-01".into(),
                },
                // Ordem e elevação são confirmadas pelo usuário na tela (D6).
                certeza: Certeza::Duvida,
                motivos: vec![CodigoDeMotivo::PavimentoAConfirmar],
            }
        })
        .collect()
}

/// Reconhece o contorno do terreno/lote (regra TER-01).
pub fn reconhecer_terreno(
    preparado: &DesenhoPreparado,
    paredes: &[ParedeProposta],
) -> Option<TerrenoProposto> {
    if paredes.is_empty() {
        return None;
    }
    // BBox global de todas as paredes (ilhas).
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in paredes {
        for pt in [p.inicio, p.fim] {
            min_x = min_x.min(pt.x);
            min_y = min_y.min(pt.y);
            max_x = max_x.max(pt.x);
            max_y = max_y.max(pt.y);
        }
    }
    let cantos_paredes = [
        PontoPlanta::novo(min_x, min_y),
        PontoPlanta::novo(max_x, min_y),
        PontoPlanta::novo(max_x, max_y),
        PontoPlanta::novo(min_x, max_y),
    ];

    let mut melhor: Option<(f64, &crate::preparo::PolilinhaFechadaExtraida)> = None;
    for poli in &preparado.polilinhas_fechadas {
        let cam = normalizar_identificador(&poli.camada);
        if !PALAVRAS_TERRENO.iter().any(|&kw| cam.contains(kw)) {
            continue;
        }
        // Todos os cantos das paredes precisam estar dentro do polígono do terreno.
        if !cantos_paredes
            .iter()
            .all(|&pt| modelo::ponto_no_poligono(pt, &poli.pontos))
        {
            continue;
        }
        let area = crate::comparador::area_poligono(&poli.pontos);
        if melhor.as_ref().is_none_or(|m| area > m.0) {
            melhor = Some((area, poli));
        }
    }

    let (_, poli) = melhor?;
    // Textos de rua / confrontação próximos ao terreno (fora das paredes).
    let mut textos_confrontacao: Vec<(PontoPlanta, String)> = Vec::new();
    for t in &preparado.textos {
        let cam = normalizar_identificador(&t.camada);
        let norm_t = normalizar_identificador(&t.texto);
        let e_rua_ou_divisa = PALAVRAS_TERRENO.iter().any(|&kw| cam.contains(kw))
            || norm_t.contains("RUA")
            || norm_t.contains("AVENIDA")
            || norm_t.contains("LOTE")
            || norm_t.contains("DIVISA");
        if e_rua_ou_divisa {
            textos_confrontacao.push((t.posicao, t.texto.clone()));
        }
    }
    textos_confrontacao.sort_by(|a, b| {
        a.0.x
            .total_cmp(&b.0.x)
            .then(a.0.y.total_cmp(&b.0.y))
            .then(a.1.cmp(&b.1))
    });

    Some(TerrenoProposto {
        contorno: poli.pontos.clone(),
        textos_confrontacao,
        origem: Origem {
            entidades: vec![poli.referencia.clone()],
            regra: "TER-01".into(),
        },
        certeza: Certeza::Certo,
    })
}
