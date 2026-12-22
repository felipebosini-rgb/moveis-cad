//! Representação visual e seleção de blocos e partes em quarentena na vista 3D.
//!
//! Blocos inteiros em quarentena (`ObjetoMalha::quarentena.is_some()`) e partes em quarentena
//! **nunca** têm triângulos enviados à [`CenaVista`](crate::CenaVista), aos blocos da GPU ou à BVH.
//! Em seu lugar, aparecem como **caixas laranja tracejadas** (linhas de anotação [`Linha3d`]),
//! selecionáveis pelo raio da câmera com a mesma [`ReferenciaObjeto::Decoracao`].

use std::collections::HashMap;

use modelo::{Id, ImpressaoDaParte, ObjetoMalha, ParteDaMalha, Projeto, Transformacao};

use crate::camera::Raio;
use crate::cena::ReferenciaObjeto;
use crate::matematica::{Caixa3, V3, distancia, subtrair};
use crate::montagem::Linha3d;

/// Cor laranja das caixas tracejadas de quarentena na vista 3D (RGBA sRGB).
pub const COR_CAIXA_QUARENTENA: [u8; 4] = [235, 115, 20, 255];

/// Lado padrão (mm) usado quando o bloco em quarentena não tem caixa P99 nem impressão gravada.
pub const LADO_CAIXA_PADRAO_MM: f64 = 300.0;

/// Lado mínimo (mm) garantido em cada eixo para uma caixa degenerada permanecer visível e clicável.
const LADO_MINIMO_VISIVEL_MM: f64 = 10.0;

/// Comprimento base do traço (mm) na caixa tracejada.
const TRACO_MM: f64 = 40.0;
/// Comprimento base do espaço (mm) entre traços.
const ESPACO_MM: f64 = 25.0;
/// Máximo de traços por aresta (evita milhares de segmentos em caixas gigantes).
const MAX_TRACOS_POR_ARESTA: usize = 32;

/// As 12 arestas de um paralelepípedo definido pelos 8 cantos em ordem binária:
/// bit 0 = X (0=min, 1=max), bit 1 = Y, bit 2 = Z.
const ARESTAS_CAIXA: [(usize, usize); 12] = [
    // Base (z = min)
    (0, 1),
    (1, 3),
    (3, 2),
    (2, 0),
    // Topo (z = max)
    (4, 5),
    (5, 7),
    (7, 6),
    (6, 4),
    // Verticais
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// Caixa de um bloco inteiro ou parte isolada em quarentena no espaço do mundo (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct CaixaDeQuarentena {
    /// Sempre [`ReferenciaObjeto::Decoracao`], permitindo selecionar o bloco pela caixa.
    pub referencia: ReferenciaObjeto,
    /// `None` para bloco inteiro em quarentena; `Some(parte)` para parte isolada.
    pub parte: Option<ParteDaMalha>,
    /// Os 8 cantos da caixa já transformados pela posição do objeto no mundo (mm).
    pub cantos: [V3; 8],
    /// Caixa envolvente alinhada aos eixos no espaço do mundo (mm).
    pub caixa: Caixa3,
}

/// Constrói as caixas de quarentena de todos os blocos (e partes) isolados no projeto.
///
/// Para bloco inteiro em quarentena, a prioridade de tamanho (em mm, no espaço local do bloco) é:
/// 1. Caixa P99 do laudo (`caixa_p99_de(id)`), quando finita e válida;
/// 2. União das caixas gravadas nas impressões do objeto;
/// 3. Cubo padrão de [`LADO_CAIXA_PADRAO_MM`] (300 mm) apoiado em `z = 0`.
///
/// Para blocos ativos com `partes_em_quarentena`, cada parte recebe a caixa da sua impressão.
pub fn caixas_de_quarentena(
    projeto: &Projeto,
    caixa_p99_de: impl Fn(Id<ObjetoMalha>) -> Option<[f64; 6]>,
) -> Vec<CaixaDeQuarentena> {
    let mut saida = Vec::new();
    for (id_malha, objeto) in projeto.malhas().iter() {
        let referencia = ReferenciaObjeto::Decoracao { malha: id_malha };
        // A caixa vai no mundo: a posição do objeto com a cota do piso do ambiente dele.
        let na_obra = projeto.posicao_da_malha_na_obra(objeto);
        if objeto.em_quarentena() {
            let local = caixa_local_do_bloco(objeto, caixa_p99_de(id_malha));
            saida.push(montar_caixa(referencia, None, local, &na_obra));
        } else if !objeto.partes_em_quarentena.is_empty() {
            let impressoes: HashMap<ParteDaMalha, &ImpressaoDaParte> = objeto
                .impressoes_das_partes_em_quarentena
                .iter()
                .map(|i| (i.parte, i))
                .collect();
            for &parte in &objeto.partes_em_quarentena {
                if let Some(local) = impressoes
                    .get(&parte)
                    .and_then(|imp| imp.caixa)
                    .and_then(caixa_de_decimos_mm)
                {
                    saida.push(montar_caixa(referencia, Some(parte), local, &na_obra));
                }
            }
        }
    }
    saida
}

/// Gera todos os segmentos de linha tracejada laranja para desenhar `caixas` como anotações 3D.
pub fn linhas_de_quarentena(caixas: &[CaixaDeQuarentena]) -> Vec<Linha3d> {
    let mut linhas = Vec::new();
    for c in caixas {
        linhas.extend(linhas_da_caixa_tracejada(&c.cantos, COR_CAIXA_QUARENTENA));
    }
    linhas
}

/// Gera os segmentos tracejados das 12 arestas de uma caixa definida pelos 8 cantos no mundo.
pub fn linhas_da_caixa_tracejada(cantos: &[V3; 8], cor: [u8; 4]) -> Vec<Linha3d> {
    let mut linhas = Vec::new();
    for &(i, j) in &ARESTAS_CAIXA {
        adicionar_aresta_tracejada(cantos[i], cantos[j], cor, &mut linhas);
    }
    linhas
}

/// Uma linha tracejada de `a` até `b` (os mesmos traços das arestas da caixa tracejada).
pub fn linha_tracejada(a: V3, b: V3, cor: [u8; 4]) -> Vec<Linha3d> {
    let mut linhas = Vec::new();
    adicionar_aresta_tracejada(a, b, cor, &mut linhas);
    linhas
}

/// Testa interseção de um raio da câmera contra as caixas de quarentena, retornando a referência
/// da caixa mais próxima atingida (`t >= 0`).
pub fn acertar_caixa_de_quarentena(
    raio: Raio,
    caixas: &[CaixaDeQuarentena],
) -> Option<ReferenciaObjeto> {
    let mut melhor: Option<(f64, ReferenciaObjeto)> = None;
    for c in caixas {
        if let Some(t) = intersecao_raio_caixa(raio, &c.caixa)
            && melhor.is_none_or(|(mt, _)| t < mt)
        {
            melhor = Some((t, c.referencia));
        }
    }
    melhor.map(|(_, r)| r)
}

fn caixa_local_do_bloco(objeto: &ObjetoMalha, caixa_p99: Option<[f64; 6]>) -> ([f64; 3], [f64; 3]) {
    if let Some(c) = caixa_p99.and_then(validar_caixa_mm) {
        return garantir_lado_minimo(c);
    }
    if let Some(c) = uniao_caixas_impressoes(&objeto.impressoes_das_partes_em_quarentena)
        .or_else(|| uniao_caixas_impressoes(&objeto.impressoes_das_partes))
    {
        return garantir_lado_minimo(c);
    }
    let metade = LADO_CAIXA_PADRAO_MM * 0.5;
    (
        [-metade, -metade, 0.0],
        [metade, metade, LADO_CAIXA_PADRAO_MM],
    )
}

fn validar_caixa_mm(c: [f64; 6]) -> Option<([f64; 3], [f64; 3])> {
    if !c.iter().all(|v| v.is_finite()) {
        return None;
    }
    if c[3] < c[0] || c[4] < c[1] || c[5] < c[2] {
        return None;
    }
    Some(([c[0], c[1], c[2]], [c[3], c[4], c[5]]))
}

fn caixa_de_decimos_mm(c: [i64; 6]) -> Option<([f64; 3], [f64; 3])> {
    validar_caixa_mm([
        c[0] as f64 * 0.1,
        c[1] as f64 * 0.1,
        c[2] as f64 * 0.1,
        c[3] as f64 * 0.1,
        c[4] as f64 * 0.1,
        c[5] as f64 * 0.1,
    ])
}

fn uniao_caixas_impressoes(impressoes: &[ImpressaoDaParte]) -> Option<([f64; 3], [f64; 3])> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut achou = false;
    for imp in impressoes {
        if let Some((cmin, cmax)) = imp.caixa.and_then(caixa_de_decimos_mm) {
            achou = true;
            for k in 0..3 {
                min[k] = min[k].min(cmin[k]);
                max[k] = max[k].max(cmax[k]);
            }
        }
    }
    achou.then_some((min, max))
}

fn garantir_lado_minimo((mut min, mut max): ([f64; 3], [f64; 3])) -> ([f64; 3], [f64; 3]) {
    for k in 0..3 {
        if max[k] - min[k] < LADO_MINIMO_VISIVEL_MM {
            let centro = 0.5 * (min[k] + max[k]);
            min[k] = centro - LADO_MINIMO_VISIVEL_MM * 0.5;
            max[k] = centro + LADO_MINIMO_VISIVEL_MM * 0.5;
        }
    }
    (min, max)
}

fn montar_caixa(
    referencia: ReferenciaObjeto,
    parte: Option<ParteDaMalha>,
    (min, max): ([f64; 3], [f64; 3]),
    posicao: &Transformacao,
) -> CaixaDeQuarentena {
    let mut cantos = [[0.0; 3]; 8];
    for (idx, canto) in cantos.iter_mut().enumerate() {
        let p = [
            if idx & 1 == 0 { min[0] } else { max[0] },
            if idx & 2 == 0 { min[1] } else { max[1] },
            if idx & 4 == 0 { min[2] } else { max[2] },
        ];
        *canto = posicao.aplicar(p);
    }
    let caixa = Caixa3::de_pontos(cantos.iter().copied());
    CaixaDeQuarentena {
        referencia,
        parte,
        cantos,
        caixa,
    }
}

fn adicionar_aresta_tracejada(a: V3, b: V3, cor: [u8; 4], out: &mut Vec<Linha3d>) {
    let compr = distancia(a, b);
    if !compr.is_finite() || compr <= 1e-6 {
        return;
    }
    let passo_base = TRACO_MM + ESPACO_MM;
    let (traco, passo) = if compr < passo_base * 1.5 {
        // Aresta curta: divide em 2 traços claros com espaço no meio.
        (compr * 0.35, compr * 0.65)
    } else if compr / passo_base > MAX_TRACOS_POR_ARESTA as f64 {
        let passo = compr / MAX_TRACOS_POR_ARESTA as f64;
        (passo * (TRACO_MM / passo_base), passo)
    } else {
        (TRACO_MM, passo_base)
    };

    let delta = subtrair(b, a);
    let mut s = 0.0;
    while s < compr {
        let t0 = (s / compr).clamp(0.0, 1.0);
        let t1 = ((s + traco) / compr).clamp(0.0, 1.0);
        if t1 > t0 + 1e-9 {
            let p0 = [
                a[0] + delta[0] * t0,
                a[1] + delta[1] * t0,
                a[2] + delta[2] * t0,
            ];
            let p1 = [
                a[0] + delta[0] * t1,
                a[1] + delta[1] * t1,
                a[2] + delta[2] * t1,
            ];
            out.push(Linha3d { a: p0, b: p1, cor });
        }
        s += passo;
    }
}

fn intersecao_raio_caixa(raio: Raio, caixa: &Caixa3) -> Option<f64> {
    if caixa.e_vazia() {
        return None;
    }
    let mut tmin = f64::NEG_INFINITY;
    let mut tmax = f64::INFINITY;
    for k in 0..3 {
        let o = raio.origem[k];
        let d = raio.direcao[k];
        if d.abs() < 1e-12 {
            if o < caixa.min[k] || o > caixa.max[k] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (caixa.min[k] - o) * inv;
            let mut t2 = (caixa.max[k] - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmax < 0.0 {
        return None;
    }
    Some(tmin.max(0.0))
}
