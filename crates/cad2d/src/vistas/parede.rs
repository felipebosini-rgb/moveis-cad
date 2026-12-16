//! A geometria das paredes na planta: o retângulo de cada parede (eixo e faixa das faces), as
//! junções em canto (esquadria) e em T (encosto), as aberturas como vãos e a divisão da parede
//! em peças entre os vãos.
//!
//! # Convenção (a mesma do pacote `quantitativos` e do IFC)
//!
//! `u` é a direção do eixo (do início para o fim) e `n = (-u.y, u.x)` a normal à esquerda. As
//! duas faces ficam em `f[0] < f[1]` ao longo de `n`: `centro` dá `-e/2` e `+e/2`; `esquerdo`
//! (o eixo é a face esquerda, a parede cresce para a direita) dá `-e` e `0`; `direito` dá `0` e
//! `+e`. Um ponto da parede é `inicio + u s + n f`.
//!
//! # Junções
//!
//! Só as paredes do **mesmo nível** se juntam (parede de outro nível não se encosta nesta).
//! Duas pontas a até [`TOLERANCIA_DE_JUNCAO`] uma da outra formam um **canto** (esquadria: cada
//! face encontra a face do mesmo lado da outra parede); uma ponta sobre o meio do eixo de outra
//! parede forma um **T** (a ponta termina na face da outra parede que está do seu lado). Mais de
//! uma candidata na mesma ponta: vale a primeira por `Id` (as outras sobrepõem-se e o contorno da
//! união resolve). Esquadria que passa de 20 espessuras (ângulo agudo demais) ou que consome a
//! parede curta fica sem ajuste, com aviso.

use std::collections::HashMap;

use modelo::{
    Abertura, Ambiente, COORDENADA_MAXIMA, Fase, Id, IdQualquer, LadoReferencia, Nivel, Parede,
    Projeto,
};

use super::geo::{Grade, P, TOL, cruz, dist, dot, mul, ponto_a_segmento, soma, sub};
use super::planta::nivel_de_planta_da_parede;
use super::{AvisoDaVista, CodigoDeAviso, LimitesDaVista};

/// Distância, em mm, até a qual duas pontas (ou uma ponta e um eixo) se juntam.
pub const TOLERANCIA_DE_JUNCAO: f64 = 1.0;

/// Uma parede com corpo na planta.
#[derive(Clone, Debug)]
pub(crate) struct ParedeGeo {
    pub id: Id<Parede>,
    pub ambiente: Id<Ambiente>,
    pub inicio: P,
    pub u: P,
    pub n: P,
    pub comprimento: f64,
    pub espessura: f64,
    pub altura: f64,
    /// Cota do piso do nível da parede (0 nas vistas de um nível; a cota absoluta no corte do
    /// prédio, formato 22).
    pub cota_base: f64,
    /// As duas faces ao longo de `n`, `f[0] < f[1]` (ou iguais, sem corpo).
    pub f: [f64; 2],
    /// Onde cada face começa e termina ao longo do eixo (o padrão é `0` e `comprimento`; a junção
    /// desloca).
    pub s_ini: [f64; 2],
    pub s_fim: [f64; 2],
    pub fase: Fase,
    pub lado_referencia: LadoReferencia,
}

impl ParedeGeo {
    /// O ponto `inicio + u s + n f`.
    pub(crate) fn ponto(&self, s: f64, f: f64) -> P {
        soma(self.inicio, soma(mul(self.u, s), mul(self.n, f)))
    }

    /// O lado `+n` é o lado de referência da parede (convenção das aberturas: `esquerdo` e
    /// `centro` valem `+n`; `direito`, `-n`).
    pub(crate) fn referencia_positiva(&self) -> bool {
        !matches!(self.lado_referencia, LadoReferencia::Direito)
    }
}

/// A parede de comprimento zero (as pontas no mesmo ponto, com medidas finitas): sem corpo, mas a planta
/// marca a ponta dela para ela ser selecionada e apagada (S8 do PR 139).
pub(crate) fn e_de_comprimento_zero(p: &Parede) -> bool {
    defeito(p) == Some("tem comprimento zero")
}

/// Por que uma parede não tem corpo (ou não serve).
fn defeito(p: &Parede) -> Option<&'static str> {
    let numeros = [
        p.inicio.x,
        p.inicio.y,
        p.fim.x,
        p.fim.y,
        p.espessura,
        p.altura,
    ];
    if !numeros.iter().all(|v| v.is_finite()) {
        return Some("tem número que não é finito (NaN ou infinito)");
    }
    if [p.inicio.x, p.inicio.y, p.fim.x, p.fim.y]
        .iter()
        .any(|v| v.abs() > COORDENADA_MAXIMA)
        || p.espessura > COORDENADA_MAXIMA
        || p.altura > COORDENADA_MAXIMA
    {
        return Some("tem medida acima de 1.000 km");
    }
    if (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y) <= TOL {
        return Some("tem comprimento zero");
    }
    if p.espessura <= TOL {
        return Some("tem espessura zero");
    }
    None
}

/// O nível de uma parede: o do ambiente dela (`None` = o nível implícito).
fn nivel_da_parede(projeto: &Projeto, p: &Parede) -> Option<Option<Id<Nivel>>> {
    if p.nivel.is_some() {
        Some(p.nivel)
    } else {
        projeto.obter(p.ambiente).map(|a| a.nivel)
    }
}

/// A parede entra na planta ou no corte do nível pedido (S3). Com nível, vale o nível de planta
/// (sem nível próprio nem de ambiente, o nível mais baixo). Sem nível pedido, só as paredes sem nível.
pub(crate) fn parede_do_nivel(projeto: &Projeto, p: &Parede, nivel: Option<Id<Nivel>>) -> bool {
    match nivel {
        Some(_) => nivel_de_planta_da_parede(projeto, p) == nivel,
        None => nivel_da_parede(projeto, p) == Some(None),
    }
}

/// As paredes de todos os níveis, para o corte do prédio (formato 22). Cada nível sai pelo seu
/// escopo de planta (uma parede de ambiente sem nível conta como do nível mais baixo, S3), e cada
/// parede leva a cota do piso do nível dela em `cota_base`. Sem níveis, as do nível implícito.
pub(crate) fn paredes_do_predio(
    projeto: &Projeto,
    limites: &LimitesDaVista,
    avisos: &mut Vec<AvisoDaVista>,
) -> Vec<ParedeGeo> {
    let niveis: Vec<Option<Id<Nivel>>> = if projeto.niveis().is_empty() {
        vec![None]
    } else {
        projeto.niveis().iter().map(|(id, _)| Some(id)).collect()
    };
    let mut v = Vec::new();
    for nivel in niveis {
        let cota = nivel
            .and_then(|id| projeto.obter(id))
            .map_or(0.0, |n| n.elevacao);
        for mut g in paredes_do_nivel(projeto, nivel, None, limites, avisos) {
            g.cota_base = cota;
            v.push(g);
        }
    }
    v
}

/// As paredes do nível com corpo, em ordem de `Id`, já com as junções. `desenhadas` diz de que
/// ambientes se desenha (as outras só entram para a junção); `None` = todas as do nível.
///
/// Parede sem corpo ou com número ruim sai com aviso (só se for desenhada). O teto de paredes
/// vale para o nível: passando dele, ficam as primeiras (em ordem de `Id`) e o aviso diz.
pub(crate) fn paredes_do_nivel(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    desenhadas: Option<&[Id<Ambiente>]>,
    limites: &LimitesDaVista,
    avisos: &mut Vec<AvisoDaVista>,
) -> Vec<ParedeGeo> {
    let mut v: Vec<ParedeGeo> = Vec::new();
    let mut cortadas = 0usize;
    for (id, p) in projeto.paredes().iter() {
        if !parede_do_nivel(projeto, p, nivel) {
            continue;
        }
        let desenhada = desenhadas.is_none_or(|d| d.contains(&p.ambiente));
        if let Some(motivo) = defeito(p) {
            if desenhada {
                avisos.push(AvisoDaVista {
                    codigo: if motivo.starts_with("tem número") || motivo.contains("1.000") {
                        CodigoDeAviso::NumeroNaoFinito
                    } else {
                        CodigoDeAviso::ParedeSemCorpo
                    },
                    objeto: Some(IdQualquer::de(id)),
                    mensagem: format!("Parede {motivo}; ficou de fora da vista."),
                });
            }
            continue;
        }
        if v.len() >= limites.max_paredes {
            cortadas += 1;
            continue;
        }
        let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
        let c = dx.hypot(dy);
        let u = (dx / c, dy / c);
        let e = p.espessura;
        let f = match p.lado_referencia {
            LadoReferencia::Centro => [-e / 2.0, e / 2.0],
            LadoReferencia::Esquerdo => [-e, 0.0],
            LadoReferencia::Direito => [0.0, e],
        };
        v.push(ParedeGeo {
            id,
            ambiente: p.ambiente,
            inicio: (p.inicio.x, p.inicio.y),
            u,
            n: (-u.1, u.0),
            comprimento: c,
            espessura: e,
            altura: p.altura,
            cota_base: 0.0,
            f,
            s_ini: [0.0, 0.0],
            s_fim: [c, c],
            fase: p.fase,
            lado_referencia: p.lado_referencia,
        });
    }
    if cortadas > 0 {
        avisos.push(AvisoDaVista {
            codigo: CodigoDeAviso::LimiteDeObjetos,
            objeto: None,
            mensagem: format!(
                "O nível tem mais de {} paredes; {cortadas} ficaram de fora da vista.",
                limites.max_paredes
            ),
        });
    }
    juntar(&mut v, avisos);
    v
}

/// Uma ponta de parede: `(índice da parede, ponta final?)`.
type Ponta = (usize, bool);

enum Juncao {
    /// Esquadria com a ponta `outra` de outra parede.
    Canto { outra: Ponta },
    /// Encosto no meio do eixo da parede `outra`.
    T { outra: usize },
}

/// Acha, para cada ponta de parede, a junção (a primeira por índice) e aplica os deslocamentos.
fn juntar(v: &mut [ParedeGeo], avisos: &mut Vec<AvisoDaVista>) {
    if v.len() < 2 {
        return;
    }
    let caixas: Vec<[f64; 4]> = v
        .iter()
        .map(|g| {
            let f = g.ponto(g.comprimento, 0.0);
            [
                g.inicio.0.min(f.0),
                g.inicio.1.min(f.1),
                g.inicio.0.max(f.0),
                g.inicio.1.max(f.1),
            ]
        })
        .collect();
    let grade = Grade::nova(&caixas, 2000.0);
    let mut cand: Vec<u32> = Vec::new();
    // As alterações são calculadas sobre a geometria original (antes de qualquer deslocamento).
    let mut novas: Vec<(usize, bool, [f64; 2])> = Vec::new();
    for i in 0..v.len() {
        for fim in [false, true] {
            let e = if fim {
                v[i].ponto(v[i].comprimento, 0.0)
            } else {
                v[i].inicio
            };
            let caixa = [e.0, e.1, e.0, e.1];
            grade.candidatos(&caixa, TOLERANCIA_DE_JUNCAO, &mut cand);
            let mut escolhida: Option<Juncao> = None;
            for &j in &cand {
                let j = j as usize;
                if j == i {
                    continue;
                }
                let o = &v[j];
                let (ini, fimo) = (o.inicio, o.ponto(o.comprimento, 0.0));
                if dist(e, ini) <= TOLERANCIA_DE_JUNCAO || dist(e, fimo) <= TOLERANCIA_DE_JUNCAO {
                    let outra_fim = dist(e, fimo) < dist(e, ini);
                    // Ponta contra ponta no mesmo eixo (continuação) não muda nada.
                    if cruz(v[i].u, o.u).abs() > 1e-6 {
                        escolhida = Some(Juncao::Canto {
                            outra: (j, outra_fim),
                        });
                        break;
                    }
                    continue;
                }
                let (d, t) = ponto_a_segmento(e, ini, fimo);
                if d <= TOLERANCIA_DE_JUNCAO
                    && t * o.comprimento > TOLERANCIA_DE_JUNCAO
                    && (1.0 - t) * o.comprimento > TOLERANCIA_DE_JUNCAO
                    && escolhida.is_none()
                {
                    escolhida = Some(Juncao::T { outra: j });
                    // Continua: um canto (ponta com ponta) tem prioridade sobre o T.
                }
            }
            let Some(j) = escolhida else { continue };
            let desloc = match j {
                Juncao::Canto { outra } => esquadria(&v[i], fim, &v[outra.0], outra.1),
                Juncao::T { outra } => encosto(&v[i], fim, &v[outra]),
            };
            match desloc {
                Some(s) => novas.push((i, fim, s)),
                None => avisos.push(AvisoDaVista {
                    codigo: CodigoDeAviso::JuncaoAguda,
                    objeto: Some(IdQualquer::de(v[i].id)),
                    mensagem: "Junção de ângulo agudo demais (ou paralela): a ponta da parede \
                               ficou sem ajuste."
                        .to_owned(),
                }),
            }
        }
    }
    for (i, fim, s) in novas {
        let g = &mut v[i];
        let (antes_ini, antes_fim) = (g.s_ini, g.s_fim);
        if fim {
            g.s_fim = s;
        } else {
            g.s_ini = s;
        }
        // Parede curta demais para a junção: volta ao que era.
        if (0..2).any(|k| g.s_fim[k] - g.s_ini[k] <= TOL) {
            g.s_ini = antes_ini;
            g.s_fim = antes_fim;
            avisos.push(AvisoDaVista {
                codigo: CodigoDeAviso::JuncaoAguda,
                objeto: Some(IdQualquer::de(g.id)),
                mensagem: "Parede curta demais para a junção: a ponta ficou sem ajuste.".to_owned(),
            });
        }
    }
}

/// O lado (0 = face de menor `f`, 1 = a outra) da parede `g` que fica à esquerda ou à direita da
/// direção `d` que sai da junção para dentro da parede.
fn face_do_lado(fim: bool, esquerda: bool) -> usize {
    // Início: `d = u`, a esquerda é `+n` (face 1). Fim: `d = -u`, a esquerda é `-n` (face 0).
    match (fim, esquerda) {
        (false, true) | (true, false) => 1,
        (false, false) | (true, true) => 0,
    }
}

/// Os `s` novos (por face) da ponta `fim` de `a` numa esquadria com a ponta `b_fim` de `b`.
fn esquadria(a: &ParedeGeo, fim: bool, b: &ParedeGeo, b_fim: bool) -> Option<[f64; 2]> {
    let ponto_a = if fim {
        a.ponto(a.comprimento, 0.0)
    } else {
        a.inicio
    };
    let ponto_b = if b_fim {
        b.ponto(b.comprimento, 0.0)
    } else {
        b.inicio
    };
    let da = if fim { mul(a.u, -1.0) } else { a.u };
    let db = if b_fim { mul(b.u, -1.0) } else { b.u };
    let den = cruz(da, db);
    if den.abs() <= 1e-6 {
        return None;
    }
    let limite = 20.0 * a.espessura.max(b.espessura);
    let mut s = if fim { a.s_fim } else { a.s_ini };
    for (k, sk) in s.iter_mut().enumerate() {
        // A face `k` de `a` está à esquerda (ou à direita) de `da`; ela encontra a face de `b`
        // do lado oposto em relação a `db`.
        let esquerda = face_do_lado(fim, true) == k;
        let face_b = face_do_lado(b_fim, !esquerda);
        let p = soma(ponto_a, mul(a.n, a.f[k]));
        let r = soma(ponto_b, mul(b.n, b.f[face_b]));
        let t = cruz(sub(r, p), db) / den;
        if !t.is_finite() || t.abs() > limite {
            return None;
        }
        *sk = if fim { a.comprimento - t } else { t };
    }
    Some(s)
}

/// Os `s` novos da ponta `fim` de `a` encostando na face de `b` que está do lado de `a`.
fn encosto(a: &ParedeGeo, fim: bool, b: &ParedeGeo) -> Option<[f64; 2]> {
    let da = if fim { mul(a.u, -1.0) } else { a.u };
    let sentido = dot(da, b.n);
    if sentido.abs() <= 1e-6 {
        return None;
    }
    let face_b = usize::from(sentido > 0.0);
    let ponto_a = if fim {
        a.ponto(a.comprimento, 0.0)
    } else {
        a.inicio
    };
    let limite = 20.0 * a.espessura.max(b.espessura);
    let mut s = if fim { a.s_fim } else { a.s_ini };
    for (k, sk) in s.iter_mut().enumerate() {
        let p = soma(ponto_a, mul(a.n, a.f[k]));
        let t = (dot(sub(b.inicio, p), b.n) + b.f[face_b]) / sentido;
        if !t.is_finite() || t.abs() > limite {
            return None;
        }
        *sk = if fim { a.comprimento - t } else { t };
    }
    Some(s)
}

/// Uma abertura com o trecho que ocupa no eixo da parede.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Vao<'a> {
    pub id: Id<Abertura>,
    pub abertura: &'a Abertura,
    /// `[s0, s1]` ao longo do eixo, já recortado ao comprimento da parede.
    pub s0: f64,
    pub s1: f64,
    /// Topo do vão (peitoril + altura, recortado à altura da parede) e a base.
    pub base: f64,
    pub topo: f64,
}

/// As aberturas de cada parede, em ordem de posição (e de `Id` no empate). Abertura com número
/// ruim ou sem trecho dentro da parede sai com aviso.
pub(crate) fn vaos_por_parede<'a>(
    projeto: &'a Projeto,
    paredes: &[&ParedeGeo],
    avisos: &mut Vec<AvisoDaVista>,
) -> HashMap<Id<Parede>, Vec<Vao<'a>>> {
    let indice: HashMap<Id<Parede>, usize> =
        paredes.iter().enumerate().map(|(i, g)| (g.id, i)).collect();
    let mut mapa: HashMap<Id<Parede>, Vec<Vao<'a>>> = HashMap::new();
    for (id, ab) in projeto.aberturas().iter() {
        let Some(&i) = indice.get(&ab.parede) else {
            continue; // parede fora da vista (outro nível ou sem corpo)
        };
        let g = &paredes[i];
        let numeros = [ab.posicao, ab.largura, ab.altura, ab.peitoril];
        if !numeros.iter().all(|v| v.is_finite()) {
            avisos.push(AvisoDaVista {
                codigo: CodigoDeAviso::NumeroNaoFinito,
                objeto: Some(IdQualquer::de(id)),
                mensagem: "Abertura com número que não é finito; ficou de fora da vista."
                    .to_owned(),
            });
            continue;
        }
        let s0 = ab.posicao.max(0.0);
        let s1 = (ab.posicao + ab.largura).min(g.comprimento);
        if s1 - s0 <= TOL {
            avisos.push(AvisoDaVista {
                codigo: CodigoDeAviso::AberturaSemTrecho,
                objeto: Some(IdQualquer::de(id)),
                mensagem: "Abertura sem trecho dentro da parede; ficou de fora da vista."
                    .to_owned(),
            });
            continue;
        }
        let base = ab.peitoril.max(0.0);
        let topo = (ab.peitoril + ab.altura).min(g.altura);
        mapa.entry(ab.parede).or_default().push(Vao {
            id,
            abertura: ab,
            s0,
            s1,
            base,
            topo,
        });
    }
    for lista in mapa.values_mut() {
        lista.sort_by(|a, b| a.s0.total_cmp(&b.s0).then(a.id.cmp(&b.id)));
    }
    mapa
}

/// Os intervalos do eixo ocupados por aberturas que furam a parede inteira (a vista em planta
/// corta a parede em qualquer altura): uniões de `[s0, s1]` ordenadas.
pub(crate) fn intervalos_dos_vaos(vaos: &[Vao<'_>]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = Vec::new();
    for vao in vaos {
        match v.last_mut() {
            Some(u) if vao.s0 <= u.1 + TOL => u.1 = u.1.max(vao.s1),
            _ => v.push((vao.s0, vao.s1)),
        }
    }
    v
}

/// As peças da parede entre os vãos, como polígonos anti-horários na planta. A primeira peça
/// começa na ponta da parede (com a junção) e a última acaba na outra ponta.
pub(crate) fn pecas_da_parede(g: &ParedeGeo, vaos: &[(f64, f64)]) -> Vec<Vec<P>> {
    let mut limites: Vec<(Option<f64>, Option<f64>)> = Vec::new();
    let mut a: Option<f64> = None;
    for &(s0, s1) in vaos {
        limites.push((a, Some(s0)));
        a = Some(s1);
    }
    limites.push((a, None));
    let mut pecas = Vec::new();
    for (a, b) in limites {
        let mut lo = [0.0; 2];
        let mut hi = [0.0; 2];
        for k in 0..2 {
            lo[k] = a.map_or(g.s_ini[k], |a| a.max(g.s_ini[k]));
            hi[k] = b.map_or(g.s_fim[k], |b| b.min(g.s_fim[k]));
        }
        // Uma face sem extensão deixa um triângulo; as duas, nada.
        if (0..2).all(|k| hi[k] - lo[k] <= TOL) {
            continue;
        }
        let pts = vec![
            g.ponto(lo[0], g.f[0]),
            g.ponto(hi[0].max(lo[0]), g.f[0]),
            g.ponto(hi[1].max(lo[1]), g.f[1]),
            g.ponto(lo[1], g.f[1]),
        ];
        pecas.push(pts);
    }
    pecas
}
