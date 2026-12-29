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
//! - **Corte:** a largura de cada parede (a inteira, em cadeia por andar), o vão livre entre elas, o
//!   total de fora a fora e o pé-direito. As cotas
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
    Abertura, Ambiente, Cobertura, Comodo, Cota, ETIQUETA_A_DEFINIR_ALTURA,
    ETIQUETA_A_DEFINIR_PEITORIL, Forro, Id, IdQualquer, Laje, LigacaoObjeto, Medida, Movel, Nivel,
    Parede, PontoPlanta, Projeto, ReferenciaObjeto, TipoCota, Uuid, VariavelCota, Vetor3D,
};

use super::avaliador::{Avaliador, ProjecaoDaVista};
use super::construtor::Construtor;
use super::geo::{P, TOL, caixa_dos_pontos, cruz, dist, dot, mul, soma, sub};
use super::movel::{CaixaDoMovel, gira_so_em_z};
use super::parede::{ParedeGeo, TOLERANCIA_DE_JUNCAO, Vao, intervalos_dos_vaos};
use super::vertical::Olhar;

/// Distância, em mm de papel, da linha de referência até a primeira cota.
pub(super) const RECUO: f64 = 7.0;
/// Distância, em mm de papel, entre duas cotas empilhadas.
pub(super) const PASSO: f64 = 7.0;
/// Como as cotas se empilham a partir da linha de referência (mm de papel).
#[derive(Clone, Copy, Debug)]
pub(super) struct Afastamento {
    /// Distância da linha de referência até a primeira faixa.
    recuo: f64,
    /// Distância entre duas faixas.
    passo: f64,
    /// `true`: cada classe (detalhe, intermediário, total) tem a sua faixa mesmo sem cota nela, então
    /// a linha de cada classe fica no mesmo afastamento. `false`: as faixas são compactadas.
    fixo: bool,
}

/// Afastamento das vistas em geral (elevação, corte, detalhe e móveis).
pub(super) const AFASTAMENTO_GERAL: Afastamento = Afastamento {
    recuo: RECUO,
    passo: PASSO,
    fixo: false,
};

/// Planta de arquitetura (D7): as três linhas externas de parede ficam a 8 (detalhe), 16
/// (intermediário) e 24 mm (total) de papel das faces.
const AFASTAMENTO_PLANTA: Afastamento = Afastamento {
    recuo: 8.0,
    passo: 8.0,
    fixo: true,
};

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
pub(super) enum Sentido {
    /// Linear, distância horizontal (rotação 0).
    Horizontal,
    /// Linear, distância vertical (rotação 90).
    Vertical,
    /// Alinhada: a distância entre os dois pontos.
    Alinhada,
}

/// Uma ponta de cota: o ponto no desenho e o ponto do objeto que ela segue (se segue).
#[derive(Clone, Copy, Debug)]
pub(super) struct Extremo {
    pub(super) p: P,
    pub(super) lig: Option<LigacaoObjeto>,
}

/// Uma cota a empilhar.
#[derive(Clone, Debug)]
pub(super) struct Candidata {
    pub(super) a: Extremo,
    pub(super) b: Extremo,
    pub(super) classe: Classe,
    pub(super) sentido: Sentido,
    pub(super) base: Uuid,
    pub(super) papel: String,
    /// Texto que substitui a medida quando o valor é "A DEFINIR" (X4). `None` escreve a medida.
    pub(super) texto: Option<&'static str>,
    /// Casas decimais fixas da cota (M1b, marcenaria). `None` = as do estilo, como hoje; `Some(n)`
    /// grava a variável 271 (DIMDEC) na própria cota.
    pub(super) casas: Option<u8>,
}

/// Texto da cota de um valor ainda "A DEFINIR" (veio do padrão do escritório e não foi confirmado).
const TEXTO_A_DEFINIR: &str = "A DEFINIR";

/// A linha de referência de uma pilha: um ponto dela, a direção (unitária) e a normal (unitária)
/// para o lado em que as cotas se empilham.
#[derive(Clone, Copy, Debug)]
pub(super) struct Referencia {
    pub(super) origem: P,
    pub(super) dir: P,
    pub(super) normal: P,
}

fn v3(p: P) -> Vetor3D {
    Vetor3D::novo(p.0, p.1, 0.0)
}

/// A cota (sem bloco) entre `a` e `b`, com a linha de cota passando por `linha`.
pub(super) fn montar(a: Extremo, b: Extremo, linha: P, sentido: Sentido) -> Cota {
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
pub(super) fn medida(a: P, b: P, sentido: Sentido) -> f64 {
    match sentido {
        Sentido::Horizontal => (b.0 - a.0).abs(),
        Sentido::Vertical => (b.1 - a.1).abs(),
        Sentido::Alinhada => dist(a, b),
    }
}

/// Empilha as cotas na linha de referência e as acrescenta ao documento. Devolve quantas.
pub(super) fn empilhar(
    c: &mut Construtor<'_>,
    r: &Referencia,
    candidatas: &[Candidata],
    afastamento: Afastamento,
) -> usize {
    let esc = c.p.escala_valida();
    let (recuo, passo) = (afastamento.recuo * esc, afastamento.passo * esc);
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
    // Sub-camadas de cada classe (cotas que se sobrepõem nunca ficam na mesma faixa). Classe
    // compactada: a faixa seguinte começa logo depois. Classe fixa: cada uma tem faixa própria
    // (ao menos uma), na ordem detalhe, intermediário, total.
    let classes = [Classe::Detalhe, Classe::Intermediario, Classe::Total];
    let mut camada_de: Vec<(usize, usize)> = Vec::with_capacity(vivas.len());
    let mut base_da_classe = 0usize;
    for classe in classes {
        let mut fins: Vec<f64> = Vec::new();
        for &i in vivas.iter().filter(|&&i| candidatas[i].classe == classe) {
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
        }
        if afastamento.fixo {
            base_da_classe += fins.len().max(1);
        } else {
            base_da_classe += fins.len();
        }
    }
    // Emite na ordem das candidatas (a ordem de geração), não na da pilha.
    camada_de.sort_unstable();
    let mut feitas = 0usize;
    for (i, camada) in camada_de {
        let k = &candidatas[i];
        let meio = ((k.a.p.0 + k.b.p.0) / 2.0, (k.a.p.1 + k.b.p.1) / 2.0);
        let pe = soma(r.origem, mul(r.dir, dot(sub(meio, r.origem), r.dir)));
        let distancia = recuo + camada as f64 * passo;
        let linha = soma(pe, mul(r.normal, distancia));
        let cota = cota_da_candidata(k, linha);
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
pub(super) fn extremo(
    av: &mut Avaliador<'_>,
    proj: &ProjecaoDaVista,
    lig: LigacaoObjeto,
) -> Option<Extremo> {
    let p = av.no_desenho(proj, &lig)?;
    Some(Extremo { p, lig: Some(lig) })
}

pub(super) fn candidata(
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
        casas: None,
    }
}

/// A cota de uma candidata na linha `linha`: o texto marcado como "A DEFINIR", ou as casas fixas.
pub(super) fn cota_da_candidata(k: &Candidata, linha: P) -> Cota {
    let mut cota = montar(k.a, k.b, linha, k.sentido);
    if let Some(texto) = k.texto {
        cota.texto = texto.to_owned();
    }
    if let Some(n) = k.casas {
        cota.ajustes.push(VariavelCota {
            codigo: 271,
            valor: n.to_string(),
        });
        // 278 = "44": a vírgula é o separador decimal desta cota (só a da marcenaria, que tem `casas`).
        cota.ajustes.push(VariavelCota {
            codigo: 278,
            valor: "44".to_owned(),
        });
    }
    cota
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

/// Uma ponta de parede que fecha o cômodo: a parede, a face do lado do cômodo e a ponta (`fim`).
struct ParedeDaBorda {
    id: Id<Parede>,
    face: u8,
    fim: bool,
}

// A ponta escolhida tem de estar no canto do cômodo (`parede_da_borda`): sem canto, sem cota.

/// O retângulo `[xmin, ymin, xmax, ymax]` do contorno, se o contorno tem quatro vértices nos cantos
/// de um retângulo alinhado aos eixos. Outro contorno não tem cota interna (nada inventado).
fn retangulo_do_contorno(contorno: &[PontoPlanta]) -> Option<[f64; 4]> {
    if contorno.len() != 4 {
        return None;
    }
    let xs: Vec<f64> = contorno.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = contorno.iter().map(|p| p.y).collect();
    let (xmin, xmax) = (
        xs.iter().copied().fold(f64::INFINITY, f64::min),
        xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let (ymin, ymax) = (
        ys.iter().copied().fold(f64::INFINITY, f64::min),
        ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    if xmax - xmin <= TOL || ymax - ymin <= TOL {
        return None;
    }
    let canto = |p: &PontoPlanta| {
        ((p.x - xmin).abs() < TOL || (p.x - xmax).abs() < TOL)
            && ((p.y - ymin).abs() < TOL || (p.y - ymax).abs() < TOL)
    };
    contorno
        .iter()
        .all(canto)
        .then_some([xmin, ymin, xmax, ymax])
}

/// A parede que fecha o cômodo na borda `borda` do eixo `eixo` (0: X; 1: Y), no trecho `cruzado`
/// do outro eixo. `lado` (+1 ou -1) diz para que lado do eixo fica o cômodo: a face da parede desse
/// lado é a que se liga. A ponta é a mais perto de `ref_outro` (a outra borda do cômodo). Empate: a
/// parede mais perto da borda e, depois, a de menor `Id`.
fn parede_da_borda(
    paredes: &[&ParedeGeo],
    eixo: usize,
    borda: f64,
    cruzado: f64,
    lado: f64,
    ref_outro: f64,
) -> Option<ParedeDaBorda> {
    let outro = 1 - eixo;
    let coord = |p: P, e: usize| if e == 0 { p.0 } else { p.1 };
    let mut melhor: Option<(f64, Id<Parede>, ParedeDaBorda)> = None;
    for g in paredes {
        // A parede tem de correr no sentido do outro eixo (não tem componente no eixo da cota).
        if coord(g.u, eixo).abs() > 1e-9 {
            continue;
        }
        let fim_p = g.ponto(g.comprimento, 0.0);
        let (c0, c1) = (coord(g.inicio, outro), coord(fim_p, outro));
        if cruzado < c0.min(c1) - TOL || cruzado > c0.max(c1) + TOL {
            continue;
        }
        let pos = coord(g.inicio, eixo);
        let dist = (pos - borda).abs();
        if dist > g.espessura / 2.0 + 2.0 {
            continue;
        }
        let meio = g.comprimento / 2.0;
        let Some(face) =
            (0..2usize).find(|&k| (coord(g.ponto(meio, g.f[k]), eixo) - pos) * lado > 0.0)
        else {
            continue;
        };
        let fim = (c1 - ref_outro).abs() < (c0 - ref_outro).abs();
        // A ponta tem de estar no canto do cômodo (até meia espessura). Parede que passa do canto
        // (a parede da cozinha vai além dela) não serve: a ponta dela não é o canto.
        let ponta = if fim { c1 } else { c0 };
        if (ponta - ref_outro).abs() > g.espessura / 2.0 + 2.0 {
            continue;
        }
        let cand = (
            dist,
            g.id,
            ParedeDaBorda {
                id: g.id,
                face: face as u8,
                fim,
            },
        );
        let menor = match &melhor {
            None => true,
            Some(m) => cand.0.total_cmp(&m.0).then(cand.1.cmp(&m.1)).is_lt(),
        };
        if menor {
            melhor = Some(cand);
        }
    }
    melhor.map(|(_, _, p)| p)
}

/// A ligação de uma ponta de cota à ponta da parede (com a junção de canto e a face escolhida).
fn lig_ponta_da_parede(p: &ParedeDaBorda) -> LigacaoObjeto {
    LigacaoObjeto {
        objeto: IdQualquer::de(p.id),
        referencia: ReferenciaObjeto::Parede {
            fim: p.fim,
            face: p.face,
            topo: false,
        },
        vista: 0,
    }
}

/// Cotas internas de cada cômodo retangular do escopo (D7): a largura e o comprimento, uma vez cada,
/// de canto a canto, pelas pontas das paredes que fecham o cômodo. Cada cota liga-se a essas
/// pontas, então muda junto com a parede. Cômodo que não é retângulo fechado por paredes do
/// escopo não ganha cota.
fn cotas_dos_comodos_na_planta(
    c: &mut Construtor<'_>,
    av: &mut Avaliador<'_>,
    projeto: &Projeto,
    paredes: &[&ParedeGeo],
    ambientes: &HashSet<Id<Ambiente>>,
) -> usize {
    let esc = c.p.escala_valida();
    let planta = ProjecaoDaVista::Planta;
    let mut comodos: Vec<(Id<Comodo>, &Comodo)> = projeto
        .comodos()
        .iter()
        .filter(|(_, co)| co.ambiente.is_some_and(|a| ambientes.contains(&a)))
        .collect();
    comodos.sort_by_key(|(id, _)| *id);
    let mut feitas = 0usize;
    for (id, comodo) in comodos {
        let Some([xmin, ymin, xmax, ymax]) = retangulo_do_contorno(&comodo.contorno) else {
            continue;
        };
        let (cx, cy) = ((xmin + xmax) / 2.0, (ymin + ymax) / 2.0);
        // R9: a cota de vão livre que não sai é dita (antes ficava sem aviso nem pendência): ou as
        // paredes não batem com o contorno do cômodo (parede movida sem nova detecção), ou a
        // medida é nula.
        let mut sem_cota: Vec<&str> = Vec::new();
        // Largura: entre a parede da esquerda e a da direita, pelas pontas de baixo.
        let esquerda = parede_da_borda(paredes, 0, xmin, cy, 1.0, ymin);
        let direita = parede_da_borda(paredes, 0, xmax, cy, -1.0, ymin);
        let largura = match (esquerda, direita) {
            (Some(e), Some(d)) => match (
                extremo(av, &planta, lig_ponta_da_parede(&e)),
                extremo(av, &planta, lig_ponta_da_parede(&d)),
            ) {
                (Some(a), Some(b)) if medida(a.p, b.p, Sentido::Horizontal) > TOL => {
                    let linha = ((a.p.0 + b.p.0) / 2.0, ymin + 12.0 * esc);
                    let cota = montar(a, b, linha, Sentido::Horizontal);
                    c.cota(id.uuid(), "cota.comodo.largura", 0, cota)
                        .then_some(())
                }
                _ => None,
            },
            _ => None,
        };
        match largura {
            Some(()) => feitas += 1,
            None => sem_cota.push("largura"),
        }
        // Comprimento: entre a parede de baixo e a de cima, pelas pontas da esquerda.
        let baixo = parede_da_borda(paredes, 1, ymin, cx, 1.0, xmin);
        let cima = parede_da_borda(paredes, 1, ymax, cx, -1.0, xmin);
        let comprimento = match (baixo, cima) {
            (Some(bx), Some(cm)) => match (
                extremo(av, &planta, lig_ponta_da_parede(&bx)),
                extremo(av, &planta, lig_ponta_da_parede(&cm)),
            ) {
                (Some(a), Some(b)) if medida(a.p, b.p, Sentido::Vertical) > TOL => {
                    let linha = (xmin + 12.0 * esc, (a.p.1 + b.p.1) / 2.0);
                    let cota = montar(a, b, linha, Sentido::Vertical);
                    c.cota(id.uuid(), "cota.comodo.comprimento", 0, cota)
                        .then_some(())
                }
                _ => None,
            },
            _ => None,
        };
        match comprimento {
            Some(()) => feitas += 1,
            None => sem_cota.push("comprimento"),
        }
        for medida_que_falta in sem_cota {
            c.aviso(
                crate::vistas::CodigoDeAviso::CotaNaoGerada,
                Some(IdQualquer::de(id)),
                format!(
                    "Cômodo \"{}\": a cota de {medida_que_falta} de vão livre não saiu (as paredes não batem com o contorno do cômodo; detecte o cômodo de novo).",
                    comodo.nome
                ),
            );
        }
    }
    feitas
}

/// Quantas paredes (os eixos) o raio que sai de `origem` na direção `dir` atravessa à frente. Paredes
/// paralelas ao raio não contam. Usado para saber se uma face dá para o lado de fora (S3).
///
/// A contagem é a regra de par e ímpar: a parede conta quando as pontas ficam de lados opostos da
/// reta do raio, com a ponta que cai sobre a reta contada como do lado negativo. Essa conta não
/// depende do sentido em que a parede foi desenhada (T4 da 3ª revisão do PR 142: a junção de duas
/// paredes sobre o raio contava 0 ou 2 vezes, conforme o sentido, e a face saía para dentro).
fn paredes_cruzadas_pelo_raio(origem: P, dir: P, paredes: &[&ParedeGeo]) -> usize {
    paredes
        .iter()
        .filter(|g| {
            let a = g.inicio;
            let b = g.ponto(g.comprimento, 0.0);
            let (ca, cb) = (cruz(dir, sub(a, origem)), cruz(dir, sub(b, origem)));
            if (ca > 0.0) == (cb > 0.0) {
                return false;
            }
            // Ponto em que a parede corta a reta do raio; conta só se ele está à frente da origem.
            let s = ca / (ca - cb);
            let corte = soma(a, mul(sub(b, a), s));
            dot(dir, sub(corte, origem)) > 1e-9
        })
        .count()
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

    // Centro das paredes (pelas caixas): só para a face que não tem lado de fora decidido pela
    // paridade (parede interna ou solta).
    let centro = {
        let (mut sx, mut sy) = (0.0, 0.0);
        for g in paredes {
            let b = caixa_dos_pontos(&[g.inicio, g.ponto(g.comprimento, 0.0)]);
            sx += (b[0] + b[2]) / 2.0;
            sy += (b[1] + b[3]) / 2.0;
        }
        let k = paredes.len().max(1) as f64;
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
        // O lado de fora é o que um raio que sai da face, logo além dela, atravessa um número par de
        // paredes (S3 da 2ª revisão do PR 142: o centro das paredes errava em planta em L e em U, e a
        // cota da reentrância saía dentro da casa). Se só um lado tem número par, é o de fora. Se
        // os dois são iguais (parede interna, ou parede solta), vale a regra do centro, como antes.
        let meio_t = (t_lo + t_hi) / 2.0;
        let cruzadas_mais =
            paredes_cruzadas_pelo_raio(soma(mul(dir, meio_t), mul(n, f.hi + 1.0)), n, paredes);
        let cruzadas_menos = paredes_cruzadas_pelo_raio(
            soma(mul(dir, meio_t), mul(n, f.lo - 1.0)),
            mul(n, -1.0),
            paredes,
        );
        let fora = match (cruzadas_mais % 2, cruzadas_menos % 2) {
            (0, 1) => 1.0,
            (1, 0) => -1.0,
            _ => {
                let meio = dot(
                    sub(soma(mul(dir, meio_t), mul(n, (f.lo + f.hi) / 2.0)), centro),
                    n,
                );
                if meio < 0.0 { -1.0 } else { 1.0 }
            }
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
            // Comprimento interno: de canto a canto da face de dentro. R3 (revisão PR 142): com duas
            // ou mais paredes ele sai das faixas da fachada (a 2ª linha tem só medidas externas); a
            // medida interna fica com a cota de vão livre do cômodo. Parede sozinha: como antes.
            if let (Some(d_lo), Some(d_hi)) = (
                canto(&mut av, fim_lo, face_dentro),
                canto(&mut av, fim_hi, face_dentro),
            ) && !varias
            {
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
        empilhar(c, &referencia, &candidatas, AFASTAMENTO_PLANTA);
    }
    cotas_dos_comodos_na_planta(c, &mut av, projeto, paredes, ambientes);
    // A planta sem móveis (planta baixa do caderno, D7 item 3) não cota os móveis.
    if c.p.moveis {
        cotas_dos_moveis_na_planta(c, &mut av, projeto, ambientes, esc);
    }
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
    // As pontas e as origens das pilhas ficam nas bordas da face vista (com as junções); o eixo
    // (face 2) só serve aos vãos, que não mudam com a face.
    let face = super::vertical::face_vista(olhar);
    let (x0, x1) = super::vertical::bordas_da_elevacao(g, olhar);
    let ponta = |av: &mut Avaliador<'_>, fim: bool, topo: bool| {
        extremo(av, &proj, lig_parede(g.id, fim, face, topo))
    };
    // A ponta da parede que cai à esquerda do desenho.
    let fim_na_esquerda = olhar == Olhar::ParaDireita;

    // Em cima: a cadeia de vãos e o comprimento.
    let em_cima = Referencia {
        origem: (x0, g.altura),
        dir: (1.0, 0.0),
        normal: (0.0, 1.0),
    };
    let mut candidatas: Vec<Candidata> = Vec::new();
    if let (Some(esq), Some(dir)) = (
        ponta(&mut av, fim_na_esquerda, true),
        ponta(&mut av, !fim_na_esquerda, true),
    ) {
        if !vaos.is_empty() {
            // A borda da face que cai estritamente dentro de um vão não entra na cadeia: o vão já
            // a corta (a porta junto do canto dá 3025 e 900, não 3025, 825 e 75).
            let mut nos: Vec<Extremo> = Vec::new();
            let mut intervalos: Vec<(f64, f64)> = Vec::new();
            for v in vaos {
                let ext: Vec<Extremo> = [false, true]
                    .into_iter()
                    .filter_map(|fim| extremo(&mut av, &proj, lig_abertura(v.id, fim, 2, true)))
                    .collect();
                if let [a, b] = ext.as_slice() {
                    intervalos.push((a.p.0.min(b.p.0), a.p.0.max(b.p.0)));
                }
                nos.extend(ext);
            }
            let dentro_de_vao =
                |x: f64| intervalos.iter().any(|&(a, b)| x > a + TOL && x < b - TOL);
            for borda in [esq, dir] {
                if !dentro_de_vao(borda.p.0) {
                    nos.push(borda);
                }
            }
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
    empilhar(c, &em_cima, &candidatas, AFASTAMENTO_GERAL);

    // À esquerda: soleira, altura e verga de cada vão, e a altura da parede.
    let a_esquerda = Referencia {
        origem: (x0, 0.0),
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
    empilhar(c, &a_esquerda, &candidatas, AFASTAMENTO_GERAL);

    // Os móveis: largura embaixo, altura à direita.
    let embaixo = Referencia {
        origem: (x0, 0.0),
        dir: (1.0, 0.0),
        normal: (0.0, -1.0),
    };
    let a_direita = Referencia {
        origem: (x1, 0.0),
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
    empilhar(c, &embaixo, &largura, AFASTAMENTO_GERAL);
    empilhar(c, &a_direita, &altura, AFASTAMENTO_GERAL);
    c.fechar_cotas()
}

// ---------------------------------------------------------------------------------------
// Corte
// ---------------------------------------------------------------------------------------

/// Cota o corte, uma cadeia por andar. A cadeia 0 é a do andar mais alto, a mais perto do desenho; a
/// cadeia `n` sobe `n` passos e tem a largura de cada faixa de parede (em `h`, a parede inteira) e o vão livre entre duas faixas
/// dela; fica na fileira `n`, com a origem da linha subida `n` passos (`AFASTAMENTO_GERAL.passo`
/// vezes a escala). O total de fora a fora de todas as cadeias sai na fileira depois da última, e só
/// existe se alguma cadeia tem duas faixas ou mais, ou se as pontas das cadeias diferem. Com uma
/// cadeia só, as cotas e as linhas ficam como eram. A linha de corte não entra (ela só sobra). O
/// pé-direito total do corte por nível sai na pilha da esquerda (`cotas_de_altura_do_corte`), não
/// aqui (R4 da revisão do PR 143). Sem ligação ao projeto (ver o módulo).
pub(crate) fn cotas_do_corte(
    c: &mut Construtor<'_>,
    base: Uuid,
    altura: f64,
    cadeias: &[Vec<(f64, f64)>],
) -> usize {
    if !c.p.cotas {
        return 0;
    }
    let solto = |p: P| Extremo { p, lig: None };
    let passo = AFASTAMENTO_GERAL.passo * c.p.escala_valida();
    let em_linha = |n: usize| Referencia {
        origem: (0.0, altura + n as f64 * passo),
        dir: (1.0, 0.0),
        normal: (0.0, 1.0),
    };
    for (n, pecas) in cadeias.iter().enumerate() {
        let papel = if n == 0 {
            String::new()
        } else {
            format!("andar{n}.")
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
                    format!("cota.{papel}parede.{k}"),
                )
            })
            .collect();
        // O vão livre: do fim de uma faixa ao começo da próxima.
        for (k, par) in pecas.windows(2).enumerate() {
            candidatas.push(candidata(
                solto((par[0].1, altura)),
                solto((par[1].0, altura)),
                Classe::Detalhe,
                Sentido::Horizontal,
                base,
                format!("cota.{papel}vao.{k}"),
            ));
        }
        empilhar(c, &em_linha(n), &candidatas, AFASTAMENTO_GERAL);
    }
    // O total: do menor começo ao maior fim de todas as cadeias, na fileira depois da última.
    let menor = cadeias
        .iter()
        .filter_map(|ch| ch.first())
        .map(|f| f.0)
        .fold(f64::INFINITY, f64::min);
    let maior = cadeias
        .iter()
        .filter_map(|ch| ch.last())
        .map(|f| f.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let com_vaos = cadeias.iter().any(|ch| ch.len() >= 2);
    let pontas_diferem = cadeias.iter().any(|ch| {
        ch.first().is_some_and(|f| (f.0 - menor).abs() > TOL)
            || ch.last().is_some_and(|l| (l.1 - maior).abs() > TOL)
    });
    if com_vaos || pontas_diferem {
        let total = candidata(
            solto((menor, altura)),
            solto((maior, altura)),
            Classe::Total,
            Sentido::Horizontal,
            base,
            "cota.total".to_owned(),
        );
        empilhar(c, &em_linha(cadeias.len()), &[total], AFASTAMENTO_GERAL);
    }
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
    cotas_do_detalhe_com_projecao(
        c,
        projeto,
        movel,
        caixa,
        folga,
        ProjecaoDaVista::Detalhe,
        None,
    )
}

/// As 5 cotas gerais do detalhe, numa projeção dada (o `Detalhe`, ou a externa de marcenaria, que
/// põe as mesmas cotas nos mesmos lugares). `casas`: a função que dá as casas de cada cota pela
/// medida dela (M1b: `cadeia::casas_da_cadeia`); `None` = como hoje, sem variável de casas.
pub(crate) fn cotas_do_detalhe_com_projecao(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    movel: Id<Movel>,
    caixa: &CaixaDoMovel,
    folga: f64,
    proj: ProjecaoDaVista,
    casas: Option<fn(&[Medida]) -> u8>,
) -> usize {
    if !c.p.cotas {
        return 0;
    }
    let parametros = c.p;
    let mut av = Avaliador::novo(projeto, parametros);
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
        let mut cand = candidata(
            a,
            b,
            Classe::Total,
            sentido,
            base,
            format!("cota.{papel}.{vista}.{k}"),
        );
        // Casas pela medida desta cota (a da própria cota, não a do desenho inteiro).
        cand.casas = casas.and_then(|f| {
            let m = Medida::de_mm(medida(a.p, b.p, sentido))?;
            Some(f(&[m]))
        });
        empilhar(c, &referencia, &[cand], AFASTAMENTO_GERAL);
    }
    c.fechar_cotas()
}

/// Uma abertura cortada pelo plano, para as cotas de peitoril e verga do corte (item 2 do formato 22).
pub(crate) struct AberturaNoCorte {
    pub id: Id<Abertura>,
    /// Cotas (no desenho do corte) do piso e do topo da parede onde a abertura está.
    pub piso_z: f64,
    pub topo_z: f64,
    /// S1 (revisão 2 do PR 143): peitoril ou altura da abertura "A DEFINIR". A cota sai com o texto,
    /// como na elevação, e nunca com o número do perfil.
    pub peitoril_a_definir: bool,
    pub verga_a_definir: bool,
}

/// Um nível do corte, para o símbolo de nível e a cota de pé-direito (item 2 do formato 22).
pub(crate) struct NivelNoCorte {
    pub id: Id<Nivel>,
    pub nome: String,
    /// Cota do piso no desenho do corte, e cota absoluta (mm) para o símbolo.
    pub piso_z: f64,
    pub cota_absoluta: f64,
    /// A cota do piso ou o pé-direito falta no perfil: "A DEFINIR" no lugar do valor.
    pub a_definir_cota: bool,
    pub a_definir_pe: bool,
}

/// Um objeto de nível cortado (forro, laje): a cota dele mede a partir do piso do nível `nivel`.
pub(crate) struct NoNivel<T> {
    pub id: Id<T>,
    pub nivel: Id<Nivel>,
}

/// Uma cobertura cortada. `a_definir`: alguma água não tem caimento, então a cumeeira é "A DEFINIR".
pub(crate) struct CoberturaNoCorte {
    pub id: Id<Cobertura>,
    pub nivel: Id<Nivel>,
    pub a_definir: bool,
}

/// Os objetos de altura do corte (item 2 do formato 22), todos já cortados pelo plano.
#[derive(Default)]
pub(crate) struct AlturasDoCorte {
    pub aberturas: Vec<AberturaNoCorte>,
    pub niveis: Vec<NivelNoCorte>,
    pub forros: Vec<NoNivel<Forro>>,
    pub lajes: Vec<NoNivel<Laje>>,
    pub coberturas: Vec<CoberturaNoCorte>,
    /// Pé-direito total do corte por nível: (alto do corte, "A DEFINIR"). `None` no corte do prédio,
    /// que tem o pé-direito de cada nível à direita (R4 da revisão do PR 143).
    pub pe_direito_total: Option<(f64, bool)>,
}

/// Ligação de um objeto de nível (nível, laje, forro, cobertura) a uma ponta do corte.
fn lig_de_nivel<T: modelo::Objeto>(id: Id<T>, referencia: ReferenciaObjeto) -> LigacaoObjeto {
    LigacaoObjeto {
        objeto: IdQualquer::de(id),
        referencia,
        vista: 0,
    }
}

/// Uma cota vertical entre duas pontas ligadas (ou `None` se alguma ponta não sai no desenho).
fn cota_de_altura(
    av: &mut Avaliador<'_>,
    projecao: &ProjecaoDaVista,
    a: LigacaoObjeto,
    b: LigacaoObjeto,
    base: Uuid,
    papel: String,
    classe: Classe,
) -> Option<Candidata> {
    let a = extremo(av, projecao, a)?;
    let b = extremo(av, projecao, b)?;
    Some(candidata(a, b, classe, Sentido::Vertical, base, papel))
}

/// As cotas de altura do corte: peitoril e verga das aberturas cortadas, forro e laje do lado
/// esquerdo, e para cada nível o símbolo com a cota absoluta do piso e a cota do pé-direito, e a
/// cumeeira das coberturas, do lado direito. Cada ponta que segue um objeto é ligada a ele pelo
/// avaliador (o piso e o topo de um nível, a face de um forro ou de uma laje, a cumeeira de uma
/// cobertura), então a cota anda com o modelo quando ele muda. As cotas entram no `Construtor` e
/// são contadas no fechamento das cotas do corte.
pub(crate) fn cotas_de_altura_do_corte(
    c: &mut Construtor<'_>,
    base: Uuid,
    av: &mut Avaliador<'_>,
    projecao: &ProjecaoDaVista,
    comprimento: f64,
    alturas: &AlturasDoCorte,
) {
    let escala = c.p.escala_valida();
    // Do lado esquerdo, uma só pilha (peitoril, verga, forro e laje): as que se cruzam nunca ficam na
    // mesma faixa.
    let mut esquerda: Vec<Candidata> = Vec::new();
    for ab in &alturas.aberturas {
        let canto = |fim_topo: bool| LigacaoObjeto {
            objeto: IdQualquer::de(ab.id),
            referencia: ReferenciaObjeto::Abertura {
                fim: false,
                face: 0,
                topo: fim_topo,
            },
            vista: 0,
        };
        let Some(p_base) = av.no_desenho(projecao, &canto(false)) else {
            continue;
        };
        let Some(p_topo) = av.no_desenho(projecao, &canto(true)) else {
            continue;
        };
        // Peitoril e verga: a cota fica no canto inicial da abertura (sobre a linha do canto ligado).
        let x = p_base.0;
        esquerda.push(a_definir(
            candidata(
                Extremo {
                    p: (x, ab.piso_z),
                    lig: None,
                },
                Extremo {
                    p: p_base,
                    lig: Some(canto(false)),
                },
                Classe::Detalhe,
                Sentido::Vertical,
                base,
                format!("cota.peitoril.{}", ab.id.uuid()),
            ),
            ab.peitoril_a_definir,
        ));
        esquerda.push(a_definir(
            candidata(
                Extremo {
                    p: p_topo,
                    lig: Some(canto(true)),
                },
                Extremo {
                    p: (x, ab.topo_z),
                    lig: None,
                },
                Classe::Detalhe,
                Sentido::Vertical,
                base,
                format!("cota.verga.{}", ab.id.uuid()),
            ),
            ab.verga_a_definir,
        ));
    }
    for f in &alturas.forros {
        let piso = lig_de_nivel(
            f.nivel,
            ReferenciaObjeto::Nivel {
                topo: false,
                fim: false,
            },
        );
        let alto = lig_de_nivel(
            f.id,
            ReferenciaObjeto::Forro {
                topo: false,
                fim: false,
            },
        );
        esquerda.extend(cota_de_altura(
            av,
            projecao,
            piso,
            alto,
            base,
            format!("cota.forro.{}", f.id.uuid()),
            Classe::Intermediario,
        ));
    }
    for l in &alturas.lajes {
        let piso = lig_de_nivel(
            l.nivel,
            ReferenciaObjeto::Nivel {
                topo: false,
                fim: false,
            },
        );
        let alto = lig_de_nivel(
            l.id,
            ReferenciaObjeto::Laje {
                topo: true,
                fim: false,
            },
        );
        esquerda.extend(cota_de_altura(
            av,
            projecao,
            piso,
            alto,
            base,
            format!("cota.laje.{}", l.id.uuid()),
            Classe::Intermediario,
        ));
    }
    // O pé-direito total do corte por nível (0 ao alto do corte) é a cota mais externa da mesma pilha.
    if let Some((alto, a_definir_pe_total)) = alturas.pe_direito_total {
        let pe = candidata(
            Extremo {
                p: (0.0, 0.0),
                lig: None,
            },
            Extremo {
                p: (0.0, alto),
                lig: None,
            },
            Classe::Total,
            Sentido::Vertical,
            base,
            "cota.pe_direito".to_owned(),
        );
        esquerda.push(a_definir(pe, a_definir_pe_total));
    }
    // R6 (revisão do PR 143): o mesmo intervalo (z0, z1) escrito duas vezes (peitoris iguais de duas
    // janelas, forros da mesma altura no mesmo piso) é a mesma medida. Fica a primeira; a pilha não
    // repete a cota em faixas diferentes. S2 (revisão 2): a que fica leva o "A DEFINIR" de qualquer
    // uma das iguais, para a marca não sumir junto com a cota descartada.
    let mut sem_repeticao: Vec<Candidata> = Vec::new();
    for k in esquerda {
        let (lo, hi) = (k.a.p.1.min(k.b.p.1), k.a.p.1.max(k.b.p.1));
        let igual = sem_repeticao.iter_mut().find(|q| {
            let (ql, qh) = (q.a.p.1.min(q.b.p.1), q.a.p.1.max(q.b.p.1));
            (ql - lo).abs() <= TOL && (qh - hi).abs() <= TOL
        });
        match igual {
            Some(q) => q.texto = q.texto.or(k.texto),
            None => sem_repeticao.push(k),
        }
    }
    let esquerda = sem_repeticao;
    let a_esquerda = Referencia {
        origem: (0.0, 0.0),
        dir: (0.0, 1.0),
        normal: (-1.0, 0.0),
    };
    empilhar(c, &a_esquerda, &esquerda, AFASTAMENTO_GERAL);

    // Do lado direito: o pé-direito de cada nível (com o símbolo, nome e cota absoluta do piso, junto
    // ao piso) e a cumeeira de cada cobertura, medida do piso do nível dela.
    let a_direita = Referencia {
        origem: (comprimento, 0.0),
        dir: (0.0, 1.0),
        normal: (1.0, 0.0),
    };
    let mut direita: Vec<Candidata> = Vec::new();
    for (k, n) in alturas.niveis.iter().enumerate() {
        let texto_cota = if n.a_definir_cota {
            "A DEFINIR".to_owned()
        } else {
            super::arquitetura::formatar_cota_nivel(n.cota_absoluta)
        };
        let id_t = c.id(base, "nivel.texto", k as u32);
        c.texto(
            id_t,
            (-6.0 * escala, n.piso_z + 1.5 * escala),
            2.5 * escala,
            &format!("{} ({texto_cota})", n.nome),
            0.0,
            (2, 0),
        );
        let piso = lig_de_nivel(
            n.id,
            ReferenciaObjeto::Nivel {
                topo: false,
                fim: true,
            },
        );
        let topo = lig_de_nivel(
            n.id,
            ReferenciaObjeto::Nivel {
                topo: true,
                fim: true,
            },
        );
        direita.extend(
            cota_de_altura(
                av,
                projecao,
                piso,
                topo,
                base,
                format!("cota.pe_direito.{k}"),
                Classe::Total,
            )
            .map(|cand| a_definir(cand, n.a_definir_pe)),
        );
    }
    for cob in &alturas.coberturas {
        let piso = lig_de_nivel(
            cob.nivel,
            ReferenciaObjeto::Nivel {
                topo: false,
                fim: true,
            },
        );
        let cumeeira = lig_de_nivel(
            cob.id,
            ReferenciaObjeto::Cobertura {
                topo: true,
                fim: true,
            },
        );
        direita.extend(
            cota_de_altura(
                av,
                projecao,
                piso,
                cumeeira,
                base,
                format!("cota.cumeeira.{}", cob.id.uuid()),
                Classe::Total,
            )
            .map(|cand| a_definir(cand, cob.a_definir)),
        );
    }
    empilhar(c, &a_direita, &direita, AFASTAMENTO_GERAL);
}
