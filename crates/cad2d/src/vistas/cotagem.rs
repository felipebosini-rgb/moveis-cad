//! Cotas automáticas das vistas (B2): cada cota nasce **ligada** a pontos de objetos do projeto
//! (`modelo::LigacaoObjeto`), então [`religar_cotas`](super::religar_cotas) a leva junto quando
//! a parede ou o móvel muda, e regerar a vista dá os mesmos números.
//!
//! # O que é cotado
//!
//! - **Planta, parede:** do lado de **fora** da fachada, três camadas (afastamentos crescentes):
//!   *detalhe* (a cadeia de vãos: trecho de parede, largura do vão, trecho...), *intermediário*
//!   (o comprimento interno da parede, de canto a canto das faces de dentro, e, numa fachada de
//!   várias paredes alinhadas, o comprimento externo de cada uma) e *total* (o comprimento
//!   externo da parede, ou da fachada toda). A espessura vai ao meio da parede, atravessando-a.
//! - **Planta, móvel:** largura (ao longo da frente) e profundidade (do lado direito).
//! - **Elevação:** em cima, a cadeia de vãos e o comprimento; à esquerda, soleira, altura e
//!   verga de cada vão e a altura da parede; embaixo, a largura de cada móvel; à direita, a
//!   altura de cada móvel.
//! - **Detalhe do móvel:** largura e altura da frontal, profundidade da superior, profundidade e
//!   altura da lateral.
//! - **Corte:** a largura de cada parede cortada, o comprimento do plano e o pé-direito. As cotas
//!   do corte **não são ligadas**: os pontos dela são interseções do plano com o objeto, não
//!   pontos do objeto.
//!
//! # Sem sobreposição
//!
//! As cotas de uma mesma linha de referência e lado são empilhadas por [`empilhar`]: por classe
//! (detalhe, intermediário, total) e, dentro da classe, em subcamadas tais que dois trechos que se
//! sobrepõem nunca ficam na mesma linha. Trechos que só se encostam (a cadeia) dividem a linha.

use std::collections::{HashMap, HashSet};

use modelo::{
    Abertura, Ambiente, Cota, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, Id,
    IdQualquer, LigacaoObjeto, Movel, Parede, Projeto, ReferenciaObjeto, TipoCota, Uuid, Vetor3D,
};

use super::avaliador::{Avaliador, ProjecaoDaVista};
use super::construtor::Construtor;
use super::geo::{
    Grade, P, TOL, caixa_dos_pontos, caixas_se_tocam, cruz, dist, dot, mul, soma, sub,
};
use super::movel::{CaixaDoMovel, gira_so_em_z};
use super::parede::{ParedeGeo, TOLERANCIA_DE_JUNCAO, Vao, intervalos_dos_vaos};
use super::vertical::Olhar;

/// Distância, em mm de papel, da linha de referência até a primeira cota.
const RECUO: f64 = 7.0;
/// Distância, em mm de papel, entre duas cotas empilhadas.
const PASSO: f64 = 7.0;

/// A camada de afastamento de uma cota empilhada: quanto mais ao fundo da lista, mais longe da
/// linha de referência.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Classe {
    Detalhe,
    Intermediario,
    Total,
}

/// Como a cota mede.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sentido {
    /// Linear, distância horizontal (rotação 0).
    Horizontal,
    /// Linear, distância vertical (rotação 90).
    Vertical,
    /// Alinhada: a distância entre os dois pontos.
    Alinhada,
}

/// Uma ponta de cota: o ponto no desenho e o ponto do objeto que ela segue (se segue).
#[derive(Clone, Copy, Debug)]
struct Extremo {
    p: P,
    lig: Option<LigacaoObjeto>,
}

/// Uma cota a empilhar.
#[derive(Clone, Debug)]
struct Candidata {
    a: Extremo,
    b: Extremo,
    classe: Classe,
    sentido: Sentido,
    base: Uuid,
    papel: String,
    /// Texto que substitui a medida quando o valor é "A DEFINIR" (X4). `None` escreve a medida.
    texto: Option<&'static str>,
}

/// Texto da cota de um valor ainda "A DEFINIR" (veio do padrão do escritório e não foi confirmado).
const TEXTO_A_DEFINIR: &str = "A DEFINIR";

/// A linha de referência de uma pilha: um ponto dela, a direção (unitária) e a normal (unitária)
/// para o lado em que as cotas se empilham.
#[derive(Clone, Copy, Debug)]
struct Referencia {
    origem: P,
    dir: P,
    normal: P,
}

fn v3(p: P) -> Vetor3D {
    Vetor3D::novo(p.0, p.1, 0.0)
}

/// A cota (sem bloco) entre `a` e `b`, com a linha de cota passando por `linha`.
fn montar(a: Extremo, b: Extremo, linha: P, sentido: Sentido) -> Cota {
    let mut c = Cota {
        tipo: match sentido {
            Sentido::Alinhada => TipoCota::Alinhada,
            _ => TipoCota::Linear,
        },
        rotacao: if sentido == Sentido::Vertical {
            90.0
        } else {
            0.0
        },
        ponto13: v3(a.p),
        ponto14: v3(b.p),
        ponto_definicao: v3(linha),
        ..Cota::default()
    };
    c.ligacoes[0].objeto = a.lig;
    c.ligacoes[1].objeto = b.lig;
    c
}

/// Quanto a cota mede (para descartar a de comprimento nulo).
fn medida(a: P, b: P, sentido: Sentido) -> f64 {
    match sentido {
        Sentido::Horizontal => (b.0 - a.0).abs(),
        Sentido::Vertical => (b.1 - a.1).abs(),
        Sentido::Alinhada => dist(a, b),
    }
}

/// Empilha as cotas na linha de referência e as acrescenta ao documento. Devolve quantas.
fn empilhar(c: &mut Construtor<'_>, r: &Referencia, candidatas: &[Candidata]) -> usize {
    let esc = c.p.escala_valida();
    let (recuo, passo) = (RECUO * esc, PASSO * esc);
    let t = |p: P| dot(sub(p, r.origem), r.dir);
    let mut vivas: Vec<usize> = (0..candidatas.len())
        .filter(|&i| {
            let k = &candidatas[i];
            medida(k.a.p, k.b.p, k.sentido) > TOL
        })
        .collect();
    let intervalo = |i: usize| {
        let k = &candidatas[i];
        let (x, y) = (t(k.a.p), t(k.b.p));
        (x.min(y), x.max(y))
    };
    vivas.sort_by(|&i, &j| {
        let (a, b) = (intervalo(i), intervalo(j));
        candidatas[i]
            .classe
            .cmp(&candidatas[j].classe)
            .then(a.0.total_cmp(&b.0))
            .then(a.1.total_cmp(&b.1))
            .then(i.cmp(&j))
    });
    let mut camada_de: Vec<(usize, usize)> = Vec::with_capacity(vivas.len());
    let mut base_da_classe = 0usize;
    let mut k = 0usize;
    while k < vivas.len() {
        let classe = candidatas[vivas[k]].classe;
        let mut fins: Vec<f64> = Vec::new();
        while k < vivas.len() && candidatas[vivas[k]].classe == classe {
            let i = vivas[k];
            let (lo, hi) = intervalo(i);
            let sub_camada = match fins.iter().position(|&f| f <= lo + TOL) {
                Some(s) => {
                    fins[s] = hi;
                    s
                }
                None => {
                    fins.push(hi);
                    fins.len() - 1
                }
            };
            camada_de.push((i, base_da_classe + sub_camada));
            k += 1;
        }
        base_da_classe += fins.len();
    }
    // Emite na ordem das candidatas (a ordem de geração), não na da pilha.
    camada_de.sort_unstable();
    let mut feitas = 0usize;
    for (i, camada) in camada_de {
        let k = &candidatas[i];
        let meio = ((k.a.p.0 + k.b.p.0) / 2.0, (k.a.p.1 + k.b.p.1) / 2.0);
        let pe = soma(r.origem, mul(r.dir, dot(sub(meio, r.origem), r.dir)));
        let afastamento = recuo + camada as f64 * passo;
        let linha = soma(pe, mul(r.normal, afastamento));
        let mut cota = montar(k.a, k.b, linha, k.sentido);
        if let Some(texto) = k.texto {
            cota.texto = texto.to_owned();
        }
        if c.cota(k.base, &k.papel, 0, cota) {
            feitas += 1;
        }
    }
    feitas
}

// ---------------------------------------------------------------------------------------
// Atalhos para as ligações
// ---------------------------------------------------------------------------------------

fn lig_parede(id: Id<Parede>, fim: bool, face: u8, topo: bool) -> LigacaoObjeto {
    LigacaoObjeto {
        objeto: IdQualquer::de(id),
        referencia: ReferenciaObjeto::Parede { fim, face, topo },
        vista: 0,
    }
}

fn lig_abertura(id: Id<Abertura>, fim: bool, face: u8, topo: bool) -> LigacaoObjeto {
    LigacaoObjeto {
        objeto: IdQualquer::de(id),
        referencia: ReferenciaObjeto::Abertura { fim, face, topo },
        vista: 0,
    }
}

fn lig_movel(id: Id<Movel>, canto: [bool; 3], vista: u8) -> LigacaoObjeto {
    LigacaoObjeto {
        objeto: IdQualquer::de(id),
        referencia: ReferenciaObjeto::Movel {
            x_max: canto[0],
            y_max: canto[1],
            z_max: canto[2],
        },
        vista,
    }
}

/// O extremo ligado: o ponto sai do avaliador, pela projeção da vista.
fn extremo(av: &mut Avaliador<'_>, proj: &ProjecaoDaVista, lig: LigacaoObjeto) -> Option<Extremo> {
    let p = av.no_desenho(proj, &lig)?;
    Some(Extremo { p, lig: Some(lig) })
}

fn candidata(
    a: Extremo,
    b: Extremo,
    classe: Classe,
    sentido: Sentido,
    base: Uuid,
    papel: String,
) -> Candidata {
    Candidata {
        a,
        b,
        classe,
        sentido,
        base,
        papel,
        texto: None,
    }
}

/// Marca a cota como "A DEFINIR" quando o valor que ela mede ainda não foi confirmado (X4).
fn a_definir(mut cand: Candidata, marcado: bool) -> Candidata {
    if marcado {
        cand.texto = Some(TEXTO_A_DEFINIR);
    }
    cand
}

// ---------------------------------------------------------------------------------------
// Planta
// ---------------------------------------------------------------------------------------

/// Um conjunto de paredes alinhadas que se encostam pelas pontas e têm as mesmas faces: a
/// fachada que se cota de uma vez.
struct Fachada {
    /// Índices (em `paredes`), na ordem em que aparecem ao longo de `dir`.
    idx: Vec<usize>,
    dir: P,
    n: P,
    /// As posições das duas faces ao longo de `n` (`lo < hi`).
    lo: f64,
    hi: f64,
}

fn caixa_da_parede(g: &ParedeGeo) -> [f64; 4] {
    caixa_dos_pontos(&[
        g.ponto(g.s_ini[0], g.f[0]),
        g.ponto(g.s_fim[0], g.f[0]),
        g.ponto(g.s_fim[1], g.f[1]),
        g.ponto(g.s_ini[1], g.f[1]),
    ])
}

/// As posições das duas faces de `g` ao longo de `n` (unitária, paralela ou antiparalela a `g.n`).
fn faces_ao_longo(g: &ParedeGeo, n: P) -> (f64, f64) {
    let sinal = if dot(g.n, n) >= 0.0 { 1.0 } else { -1.0 };
    let base = dot(g.inicio, n);
    let (a, b) = (base + sinal * g.f[0], base + sinal * g.f[1]);
    (a.min(b), a.max(b))
}

fn achar(pai: &mut [usize], mut i: usize) -> usize {
    while pai[i] != i {
        pai[i] = pai[pai[i]];
        i = pai[i];
    }
    i
}

fn fachadas(paredes: &[&ParedeGeo]) -> Vec<Fachada> {
    let n = paredes.len();
    let mut pai: Vec<usize> = (0..n).collect();
    // Pontas por célula de 2 mm, para achar quem encosta sem comparar todos com todos.
    let celula = |p: P| ((p.0 / 2.0).floor() as i64, (p.1 / 2.0).floor() as i64);
    let mut mapa: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let pontas = |g: &ParedeGeo| [g.inicio, g.ponto(g.comprimento, 0.0)];
    for (i, g) in paredes.iter().enumerate() {
        for p in pontas(g) {
            mapa.entry(celula(p)).or_default().push(i);
        }
    }
    for (i, g) in paredes.iter().enumerate() {
        let nu = (-g.u.1, g.u.0);
        let (lo_i, hi_i) = faces_ao_longo(g, nu);
        for p in pontas(g) {
            let (cx, cy) = celula(p);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let Some(v) = mapa.get(&(cx + dx, cy + dy)) else {
                        continue;
                    };
                    for &j in v {
                        if j <= i {
                            continue;
                        }
                        let h = paredes[j];
                        let encosta = pontas(h)
                            .iter()
                            .any(|&q| dist(p, q) <= TOLERANCIA_DE_JUNCAO);
                        if !encosta || cruz(g.u, h.u).abs() > 1e-6 || g.fase != h.fase {
                            continue;
                        }
                        let (lo_j, hi_j) = faces_ao_longo(h, nu);
                        if (lo_i - lo_j).abs() > TOLERANCIA_DE_JUNCAO
                            || (hi_i - hi_j).abs() > TOLERANCIA_DE_JUNCAO
                        {
                            continue;
                        }
                        let (ri, rj) = (achar(&mut pai, i), achar(&mut pai, j));
                        if ri != rj {
                            // A raiz é sempre a de menor índice (menor `Id`, pela ordem das paredes).
                            let (a, b) = (ri.min(rj), ri.max(rj));
                            pai[b] = a;
                        }
                    }
                }
            }
        }
    }
    let mut grupos: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let r = achar(&mut pai, i);
        grupos.entry(r).or_default().push(i);
    }
    let mut raizes: Vec<usize> = grupos.keys().copied().collect();
    raizes.sort_unstable();
    raizes
        .into_iter()
        .map(|r| {
            let mut idx = grupos.remove(&r).unwrap_or_default();
            let dir = paredes[r].u;
            let normal = (-dir.1, dir.0);
            let t = |i: usize| {
                let g = paredes[i];
                dot(soma(g.inicio, mul(g.u, g.comprimento / 2.0)), dir)
            };
            idx.sort_by(|&a, &b| t(a).total_cmp(&t(b)).then(a.cmp(&b)));
            let (lo, hi) = faces_ao_longo(paredes[r], normal);
            Fachada {
                idx,
                dir,
                n: normal,
                lo,
                hi,
            }
        })
        .collect()
}

/// Cota a planta: as paredes desenhadas, os móveis do escopo. Devolve quantas cotas ficaram.
pub(crate) fn cotas_da_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    paredes: &[&ParedeGeo],
    vaos: &HashMap<Id<Parede>, Vec<Vao<'_>>>,
    ambientes: &HashSet<Id<Ambiente>>,
) -> usize {
    if !c.p.cotas {
        return 0;
    }
    let parametros = c.p;
    let esc = parametros.escala_valida();
    let mut av = Avaliador::novo(projeto, parametros);
    let planta = ProjecaoDaVista::Planta;

    // Para escolher o lado de fora: as caixas das paredes e o centro delas.
    let caixas: Vec<[f64; 4]> = paredes.iter().map(|g| caixa_da_parede(g)).collect();
    let grade = Grade::nova(&caixas, 2000.0);
    let centro = {
        let (mut sx, mut sy) = (0.0, 0.0);
        for b in &caixas {
            sx += (b[0] + b[2]) / 2.0;
            sy += (b[1] + b[3]) / 2.0;
        }
        let k = caixas.len().max(1) as f64;
        (sx / k, sy / k)
    };

    for f in fachadas(paredes) {
        let (n, dir) = (f.n, f.dir);
        let (t_lo, t_hi) = f
            .idx
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |a, &i| {
                let g = paredes[i];
                let (p, q) = (dot(g.inicio, dir), dot(g.ponto(g.comprimento, 0.0), dir));
                (a.0.min(p.min(q)), a.1.max(p.max(q)))
            });
        // O lado de fora é o que tem menos paredes logo ao lado; no empate, o que se afasta do
        // centro das paredes.
        let alcance = (RECUO + 2.0 * PASSO) * esc;
        let mut candidatos: Vec<u32> = Vec::new();
        let mut contar = |sinal: f64| -> usize {
            let pos = if sinal > 0.0 { f.hi } else { f.lo };
            let quina = |t: f64, q: f64| soma(mul(dir, t), mul(n, q));
            let pts = [
                quina(t_lo + 1.0, pos + sinal),
                quina(t_hi - 1.0, pos + sinal),
                quina(t_hi - 1.0, pos + sinal * alcance),
                quina(t_lo + 1.0, pos + sinal * alcance),
            ];
            let sonda = caixa_dos_pontos(&pts);
            grade.candidatos(&sonda, 0.0, &mut candidatos);
            candidatos
                .iter()
                .filter(|&&j| {
                    let j = j as usize;
                    !f.idx.contains(&j) && caixas_se_tocam(&sonda, &caixas[j], 0.0)
                })
                .count()
        };
        let (mais, menos) = (contar(1.0), contar(-1.0));
        let meio = dot(
            sub(
                soma(mul(dir, (t_lo + t_hi) / 2.0), mul(n, (f.lo + f.hi) / 2.0)),
                centro,
            ),
            n,
        );
        let fora = match mais.cmp(&menos) {
            std::cmp::Ordering::Less => 1.0,
            std::cmp::Ordering::Greater => -1.0,
            std::cmp::Ordering::Equal if meio < 0.0 => -1.0,
            std::cmp::Ordering::Equal => 1.0,
        };
        let pos_fora = if fora > 0.0 { f.hi } else { f.lo };
        let referencia = Referencia {
            origem: mul(n, pos_fora),
            dir,
            normal: mul(n, fora),
        };

        let varias = f.idx.len() > 1;
        let mut candidatas: Vec<Candidata> = Vec::new();
        let (mut lo_da_fachada, mut hi_da_fachada): (Option<Extremo>, Option<Extremo>) =
            (None, None);
        let mut base_da_fachada: Option<Uuid> = None;
        for (ordem, &i) in f.idx.iter().enumerate() {
            let g = paredes[i];
            let frente = dot(g.u, dir) >= 0.0;
            // Ponta de menor `t` e de maior `t` (`fim` é a ponta final do eixo).
            let (fim_lo, fim_hi) = if frente { (false, true) } else { (true, false) };
            // Qual face da parede cai do lado de fora.
            let (a0, a1) = {
                let sinal = if dot(g.n, n) >= 0.0 { 1.0 } else { -1.0 };
                let b = dot(g.inicio, n);
                (b + sinal * g.f[0], b + sinal * g.f[1])
            };
            let face_fora = u8::from((a1 - pos_fora).abs() < (a0 - pos_fora).abs());
            let face_dentro = 1 - face_fora;
            let lista = vaos.get(&g.id).map(Vec::as_slice).unwrap_or(&[]);

            let canto = |av: &mut Avaliador<'_>, fim: bool, face: u8| {
                extremo(av, &planta, lig_parede(g.id, fim, face, false))
            };
            let (Some(c_lo), Some(c_hi)) = (
                canto(&mut av, fim_lo, face_fora),
                canto(&mut av, fim_hi, face_fora),
            ) else {
                continue;
            };
            if ordem == 0 {
                lo_da_fachada = Some(c_lo);
                base_da_fachada = Some(g.id.uuid());
            }
            hi_da_fachada = Some(c_hi);

            // Detalhe: a cadeia de vãos na face de fora.
            if !lista.is_empty() {
                let mut nos: Vec<Extremo> = vec![c_lo];
                let ordenados: Vec<&Vao<'_>> = if frente {
                    lista.iter().collect()
                } else {
                    lista.iter().rev().collect()
                };
                for v in ordenados {
                    // Borda de menor `t` e de maior `t` do vão.
                    for fim in [fim_lo, fim_hi] {
                        // `fim` aqui diz a ponta da parede; a borda do vão é a de mesmo lado.
                        if let Some(e) =
                            extremo(&mut av, &planta, lig_abertura(v.id, fim, face_fora, false))
                        {
                            nos.push(e);
                        }
                    }
                }
                nos.push(c_hi);
                for (k, par) in nos.windows(2).enumerate() {
                    if dot(sub(par[1].p, par[0].p), dir) <= TOL {
                        continue;
                    }
                    candidatas.push(candidata(
                        par[0],
                        par[1],
                        Classe::Detalhe,
                        Sentido::Alinhada,
                        g.id.uuid(),
                        format!("cota.vao.{k}"),
                    ));
                }
            }
            // Comprimento externo: o da parede (ou o total, se ela está sozinha).
            candidatas.push(candidata(
                c_lo,
                c_hi,
                if varias {
                    Classe::Intermediario
                } else {
                    Classe::Total
                },
                Sentido::Alinhada,
                g.id.uuid(),
                "cota.externo".to_owned(),
            ));
            // Comprimento interno: de canto a canto da face de dentro.
            if let (Some(d_lo), Some(d_hi)) = (
                canto(&mut av, fim_lo, face_dentro),
                canto(&mut av, fim_hi, face_dentro),
            ) {
                candidatas.push(candidata(
                    d_lo,
                    d_hi,
                    Classe::Intermediario,
                    Sentido::Alinhada,
                    g.id.uuid(),
                    "cota.interno".to_owned(),
                ));
            }
            espessura_da_parede(c, &mut av, g, lista, esc);
        }
        if varias
            && let (Some(a), Some(b), Some(base)) = (lo_da_fachada, hi_da_fachada, base_da_fachada)
        {
            candidatas.push(candidata(
                a,
                b,
                Classe::Total,
                Sentido::Alinhada,
                base,
                "cota.fachada".to_owned(),
            ));
        }
        empilhar(c, &referencia, &candidatas);
    }
    cotas_dos_moveis_na_planta(c, &mut av, projeto, ambientes, esc);
    c.fechar_cotas()
}

/// A espessura: uma cota atravessando a parede no meio dela (se o meio não cai num vão).
fn espessura_da_parede(
    c: &mut Construtor<'_>,
    av: &mut Avaliador<'_>,
    g: &ParedeGeo,
    vaos: &[Vao<'_>],
    esc: f64,
) {
    let meio = g.comprimento / 2.0;
    if intervalos_dos_vaos(vaos)
        .iter()
        .any(|&(a, b)| meio >= a - TOL && meio <= b + TOL)
    {
        return;
    }
    let lig = |face| LigacaoObjeto {
        objeto: IdQualquer::de(g.id),
        referencia: ReferenciaObjeto::ParedeNoMeio { face },
        vista: 0,
    };
    let (Some(a), Some(b)) = (
        extremo(av, &ProjecaoDaVista::Planta, lig(0)),
        extremo(av, &ProjecaoDaVista::Planta, lig(1)),
    ) else {
        return;
    };
    if dist(a.p, b.p) <= TOL {
        return;
    }
    let ponto_medio = ((a.p.0 + b.p.0) / 2.0, (a.p.1 + b.p.1) / 2.0);
    let linha = soma(ponto_medio, mul(g.u, 4.0 * esc));
    c.cota(
        g.id.uuid(),
        "cota.espessura",
        0,
        montar(a, b, linha, Sentido::Alinhada),
    );
}

/// Largura (na frente) e profundidade (do lado direito) de cada móvel do escopo.
fn cotas_dos_moveis_na_planta(
    c: &mut Construtor<'_>,
    av: &mut Avaliador<'_>,
    projeto: &Projeto,
    ambientes: &HashSet<Id<Ambiente>>,
    esc: f64,
) {
    let planta = ProjecaoDaVista::Planta;
    let limite = modelo::COORDENADA_MAXIMA;
    let mut feitos = 0usize;
    for (id, m) in projeto.moveis().iter() {
        if !ambientes.contains(&m.ambiente) {
            continue;
        }
        if feitos >= c.p.limites.max_moveis {
            break;
        }
        if !m.posicao.e_finita() || !gira_so_em_z(&m.posicao) {
            continue;
        }
        let ext = |av: &mut Avaliador<'_>, x: bool, y: bool| {
            extremo(av, &planta, lig_movel(id, [x, y, false], 0))
        };
        let (Some(a), Some(b), Some(d)) = (
            ext(av, false, false),
            ext(av, true, false),
            ext(av, true, true),
        ) else {
            continue;
        };
        if [a.p, b.p, d.p]
            .iter()
            .any(|p| p.0.abs() > limite || p.1.abs() > limite)
        {
            continue;
        }
        feitos += 1;
        let frente = super::movel::frente_na_planta(&m.posicao);
        let direita = {
            let v = m.posicao.aplicar_vetor([1.0, 0.0, 0.0]);
            let n = v[0].hypot(v[1]);
            if n > 1e-12 {
                (v[0] / n, v[1] / n)
            } else {
                (1.0, 0.0)
            }
        };
        let recuo = RECUO * esc;
        let meio = |p: P, q: P| ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
        c.cota(
            id.uuid(),
            "cota.largura",
            0,
            montar(
                a,
                b,
                soma(meio(a.p, b.p), mul(frente, recuo)),
                Sentido::Alinhada,
            ),
        );
        c.cota(
            id.uuid(),
            "cota.profundidade",
            0,
            montar(
                b,
                d,
                soma(meio(b.p, d.p), mul(direita, recuo)),
                Sentido::Alinhada,
            ),
        );
    }
}

// ---------------------------------------------------------------------------------------
// Elevação
// ---------------------------------------------------------------------------------------

/// Os oito cantos da caixa do móvel no desenho: o canto (bits x, y, z) e onde ele cai.
fn cantos_no_desenho(
    av: &mut Avaliador<'_>,
    proj: &ProjecaoDaVista,
    id: Id<Movel>,
    vista: u8,
) -> Vec<(Extremo, [bool; 3])> {
    (0..8u8)
        .filter_map(|k| {
            let canto = [k & 1 != 0, k & 2 != 0, k & 4 != 0];
            extremo(av, proj, lig_movel(id, canto, vista)).map(|e| (e, canto))
        })
        .collect()
}

/// Entre os cantos que têm `eixo` (0 = x do desenho, 1 = y) no valor extremo, o de menor e o de
/// maior valor no outro eixo.
fn par_no_extremo(
    cantos: &[(Extremo, [bool; 3])],
    eixo: usize,
    maximo: bool,
) -> Option<(Extremo, Extremo)> {
    let v = |e: &Extremo| if eixo == 0 { e.p.0 } else { e.p.1 };
    let alvo = cantos.iter().map(|c| v(&c.0)).fold(
        if maximo {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        },
        |a, b| {
            if maximo { a.max(b) } else { a.min(b) }
        },
    );
    let outro = |e: &Extremo| if eixo == 0 { e.p.1 } else { e.p.0 };
    let no_alvo: Vec<&(Extremo, [bool; 3])> = cantos
        .iter()
        .filter(|c| (v(&c.0) - alvo).abs() <= 1e-6)
        .collect();
    let menor = no_alvo
        .iter()
        .min_by(|a, b| outro(&a.0).total_cmp(&outro(&b.0)))?;
    let maior = no_alvo
        .iter()
        .max_by(|a, b| outro(&a.0).total_cmp(&outro(&b.0)))?;
    Some((menor.0, maior.0))
}

/// Cota a elevação de uma parede.
pub(crate) fn cotas_da_elevacao(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    g: &ParedeGeo,
    vaos: &[Vao<'_>],
    olhar: Olhar,
    moveis: &[Id<Movel>],
) -> usize {
    if !c.p.cotas {
        return 0;
    }
    let parametros = c.p;
    let mut av = Avaliador::novo(projeto, parametros);
    let proj = ProjecaoDaVista::Elevacao {
        parede: g.id,
        olhar,
    };
    let base = g.id.uuid();
    let ponta = |av: &mut Avaliador<'_>, fim: bool, topo: bool| {
        extremo(av, &proj, lig_parede(g.id, fim, 2, topo))
    };
    // A ponta da parede que cai à esquerda do desenho.
    let fim_na_esquerda = olhar == Olhar::ParaDireita;

    // Em cima: a cadeia de vãos e o comprimento.
    let em_cima = Referencia {
        origem: (0.0, g.altura),
        dir: (1.0, 0.0),
        normal: (0.0, 1.0),
    };
    let mut candidatas: Vec<Candidata> = Vec::new();
    if let (Some(esq), Some(dir)) = (
        ponta(&mut av, fim_na_esquerda, true),
        ponta(&mut av, !fim_na_esquerda, true),
    ) {
        if !vaos.is_empty() {
            let mut nos: Vec<Extremo> = vec![esq];
            for v in vaos {
                for fim in [false, true] {
                    if let Some(e) = extremo(&mut av, &proj, lig_abertura(v.id, fim, 2, true)) {
                        nos.push(e);
                    }
                }
            }
            nos.push(dir);
            nos.sort_by(|a, b| a.p.0.total_cmp(&b.p.0));
            for (k, par) in nos.windows(2).enumerate() {
                candidatas.push(candidata(
                    par[0],
                    par[1],
                    Classe::Detalhe,
                    Sentido::Horizontal,
                    base,
                    format!("cota.vao.{k}"),
                ));
            }
        }
        candidatas.push(candidata(
            esq,
            dir,
            Classe::Total,
            Sentido::Horizontal,
            base,
            "cota.comprimento".to_owned(),
        ));
    }
    empilhar(c, &em_cima, &candidatas);

    // À esquerda: soleira, altura e verga de cada vão, e a altura da parede.
    let a_esquerda = Referencia {
        origem: (0.0, 0.0),
        dir: (0.0, 1.0),
        normal: (-1.0, 0.0),
    };
    let mut candidatas: Vec<Candidata> = Vec::new();
    if let (Some(pe), Some(topo)) = (
        ponta(&mut av, fim_na_esquerda, false),
        ponta(&mut av, fim_na_esquerda, true),
    ) {
        for v in vaos {
            // A borda do vão mais perto da esquerda do desenho.
            let fim_esq = olhar == Olhar::ParaDireita;
            let aresta = |av: &mut Avaliador<'_>, topo: bool| {
                extremo(av, &proj, lig_abertura(v.id, fim_esq, 2, topo))
            };
            let (Some(base_v), Some(topo_v)) = (aresta(&mut av, false), aresta(&mut av, true))
            else {
                continue;
            };
            // X4: soleira pelo peitoril, altura e verga pela altura do vão (a verga também depende dela).
            let peitoril_a_def =
                projeto.campo_a_definir(&v.abertura.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL);
            let altura_a_def =
                projeto.campo_a_definir(&v.abertura.etiquetas, ETIQUETA_A_DEFINIR_ALTURA);
            for (papel, a, b, marcado) in [
                ("soleira", pe, base_v, peitoril_a_def),
                ("altura", base_v, topo_v, altura_a_def),
                ("verga", topo_v, topo, altura_a_def),
            ] {
                candidatas.push(a_definir(
                    candidata(
                        a,
                        b,
                        Classe::Detalhe,
                        Sentido::Vertical,
                        v.id.uuid(),
                        format!("cota.{papel}"),
                    ),
                    marcado,
                ));
            }
        }
        // X4: a altura da parede é "A DEFINIR" quando veio do padrão e ainda não foi confirmada.
        let altura_parede_a_def = projeto
            .paredes()
            .obter(g.id)
            .is_some_and(|w| projeto.campo_a_definir(&w.etiquetas, ETIQUETA_A_DEFINIR_ALTURA));
        candidatas.push(a_definir(
            candidata(
                pe,
                topo,
                Classe::Total,
                Sentido::Vertical,
                base,
                "cota.altura".to_owned(),
            ),
            altura_parede_a_def,
        ));
    }
    empilhar(c, &a_esquerda, &candidatas);

    // Os móveis: largura embaixo, altura à direita.
    let embaixo = Referencia {
        origem: (0.0, 0.0),
        dir: (1.0, 0.0),
        normal: (0.0, -1.0),
    };
    let a_direita = Referencia {
        origem: (g.comprimento, 0.0),
        dir: (0.0, 1.0),
        normal: (1.0, 0.0),
    };
    let (mut largura, mut altura) = (Vec::new(), Vec::new());
    for &m in moveis {
        let cantos = cantos_no_desenho(&mut av, &proj, m, 0);
        if cantos.is_empty() {
            continue;
        }
        if let Some((a, b)) = par_no_extremo(&cantos, 1, false) {
            largura.push(candidata(
                a,
                b,
                Classe::Detalhe,
                Sentido::Horizontal,
                m.uuid(),
                "cota.largura".to_owned(),
            ));
        }
        if let Some((a, b)) = par_no_extremo(&cantos, 0, true) {
            altura.push(candidata(
                a,
                b,
                Classe::Detalhe,
                Sentido::Vertical,
                m.uuid(),
                "cota.altura".to_owned(),
            ));
        }
    }
    empilhar(c, &embaixo, &largura);
    empilhar(c, &a_direita, &altura);
    c.fechar_cotas()
}

// ---------------------------------------------------------------------------------------
// Corte
// ---------------------------------------------------------------------------------------

/// Cota o corte: a largura de cada parede cortada (`pecas`, em `h`), o comprimento do plano e o
/// pé-direito. Sem ligação ao projeto (ver o módulo).
pub(crate) fn cotas_do_corte(
    c: &mut Construtor<'_>,
    base: Uuid,
    comprimento: f64,
    altura: f64,
    pecas: &[(f64, f64)],
    pe_direito_a_definir: bool,
) -> usize {
    if !c.p.cotas {
        return 0;
    }
    let solto = |p: P| Extremo { p, lig: None };
    let em_cima = Referencia {
        origem: (0.0, altura),
        dir: (1.0, 0.0),
        normal: (0.0, 1.0),
    };
    let mut candidatas: Vec<Candidata> = pecas
        .iter()
        .enumerate()
        .map(|(k, &(x0, x1))| {
            candidata(
                solto((x0, altura)),
                solto((x1, altura)),
                Classe::Detalhe,
                Sentido::Horizontal,
                base,
                format!("cota.parede.{k}"),
            )
        })
        .collect();
    candidatas.push(candidata(
        solto((0.0, altura)),
        solto((comprimento, altura)),
        Classe::Total,
        Sentido::Horizontal,
        base,
        "cota.plano".to_owned(),
    ));
    empilhar(c, &em_cima, &candidatas);
    let a_esquerda = Referencia {
        origem: (0.0, 0.0),
        dir: (0.0, 1.0),
        normal: (-1.0, 0.0),
    };
    let pe = vec![a_definir(
        candidata(
            solto((0.0, 0.0)),
            solto((0.0, altura)),
            Classe::Total,
            Sentido::Vertical,
            base,
            "cota.pe_direito".to_owned(),
        ),
        pe_direito_a_definir,
    )];
    empilhar(c, &a_esquerda, &pe);
    c.fechar_cotas()
}

// ---------------------------------------------------------------------------------------
// Detalhe do móvel
// ---------------------------------------------------------------------------------------

/// Cota as três vistas do detalhe: largura e altura na frontal, profundidade na superior,
/// profundidade e altura na lateral. As vistas estão em `vertical::gerar_detalhe_do_movel`.
pub(crate) fn cotas_do_detalhe(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    movel: Id<Movel>,
    caixa: &CaixaDoMovel,
    folga: f64,
) -> usize {
    if !c.p.cotas {
        return 0;
    }
    let parametros = c.p;
    let mut av = Avaliador::novo(projeto, parametros);
    let proj = ProjecaoDaVista::Detalhe;
    let (w, d, h) = (
        caixa.max[0] - caixa.min[0],
        caixa.max[1] - caixa.min[1],
        caixa.max[2] - caixa.min[2],
    );
    let base = movel.uuid();
    let horizontal = |origem: P| Referencia {
        origem,
        dir: (1.0, 0.0),
        normal: (0.0, 1.0),
    };
    let vertical = |origem: P, lado: f64| Referencia {
        origem,
        dir: (0.0, 1.0),
        normal: (lado, 0.0),
    };
    // (vista, referência, papel, eixo, máximo, sentido): o par de cantos no extremo.
    let planos: [(u8, Referencia, &str, usize, bool, Sentido); 5] = [
        (
            0,
            horizontal((0.0, h)),
            "largura",
            1,
            true,
            Sentido::Horizontal,
        ),
        (
            0,
            vertical((0.0, 0.0), -1.0),
            "altura",
            0,
            false,
            Sentido::Vertical,
        ),
        (
            1,
            vertical((0.0, -folga - d), -1.0),
            "profundidade",
            0,
            false,
            Sentido::Vertical,
        ),
        (
            2,
            horizontal((w + folga, h)),
            "profundidade",
            1,
            true,
            Sentido::Horizontal,
        ),
        (
            2,
            vertical((w + folga + d, 0.0), 1.0),
            "altura",
            0,
            true,
            Sentido::Vertical,
        ),
    ];
    for (k, (vista, referencia, papel, eixo, maximo, sentido)) in planos.into_iter().enumerate() {
        let cantos = cantos_no_desenho(&mut av, &proj, movel, vista);
        let Some((a, b)) = par_no_extremo(&cantos, eixo, maximo) else {
            continue;
        };
        let cand = candidata(
            a,
            b,
            Classe::Total,
            sentido,
            base,
            format!("cota.{papel}.{vista}.{k}"),
        );
        empilhar(c, &referencia, &[cand]);
    }
    c.fechar_cotas()
}
