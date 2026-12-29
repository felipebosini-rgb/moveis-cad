//! Criação das paredes e dos cômodos a partir do traço: uma transação só.
//!
//! Regras (ver também `retificar` e `rede`):
//! - Ambiente: o da parede em que o traço encostou, senão `Onde::ambiente`, senão o primeiro do
//!   nível por ordem; só serve um ambiente cujo nível efetivo é o nível do traço. Sem nenhum, cria
//!   "Ambiente N" (primeiro N livre). Projeto sem nível cria "Térreo" na mesma transação.
//! - A linha desenhada é a face interna. Traço fechado: a parede cresce para fora do contorno. Traço
//!   aberto com as duas pontas em paredes existentes (e a 100 mm ou mais uma da outra, ou a menos
//!   disso, como divisória): `Centro`. Outro traço aberto: `Esquerdo`.
//! - Sobreposição: um trecho só é coberto por uma parede colinear se as duas pontas dele estão a até
//!   1 mm do eixo dela (o corpo não conta). A ponta de uma sobra que começa ou termina numa ponta de
//!   parede existente é a coordenada dessa ponta, exata. Sobra que continua uma parede colinear herda
//!   o lado do corpo (invertido se o sentido for oposto) e a espessura, e não entra na troca de lado.
//! - Depois de inserir, os contornos do ambiente são detectados de novo. Parede do croqui (ou criada
//!   agora) que é face de cômodo novo, não é `Centro`, não limitava cômodo antes e não foi herdada,
//!   passa a crescer para fora (troca de lado: o eixo não anda, portas e pontos acompanham).
//! - Cômodos: contorno novo sem cômodo vira "Cômodo N". Cômodo que equivalia a um contorno que sumiu
//!   fica com o maior pedaço, se não tem piso, forro ou ponto próprio fora dele; senão fica como está
//!   e um aviso é dado. Contorno novo que se sobrepõe a cômodo desenhado à mão (vértice dentro a mais
//!   de 1 mm da borda, arestas que se cruzam no meio, ou ponto interno de um no outro) não vira cômodo.
//! - "Não fechou" só sai se a transação não gerou contorno novo; traço fechado avisa sempre.

use std::collections::BTreeSet;

use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, Erro, Fase, Id, LadoPorta, LadoReferencia,
    MedidaTravada, Nivel, Parede, Ponto, PontoPlanta, Projeto, Registro, VistaProjeto,
    area_com_sinal, area_poligono, poligono_contido_em, ponto_no_poligono,
};

use crate::rede::{ParedeDaRede, Rede};
use crate::retificar::retificar;
use crate::traco::{MAX_PONTOS_DE_ENTRADA, cantos};

/// Espessura, altura e fase das paredes novas. `altura: None` vale o pé-direito do ambiente (ou do
/// nível, ou o padrão de 2700 mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pincel {
    pub espessura: f64,
    pub altura: Option<f64>,
    pub fase: Fase,
}

impl Default for Pincel {
    fn default() -> Self {
        Self {
            espessura: 150.0,
            altura: None,
            fase: Fase::Existente,
        }
    }
}

/// Onde o traço cai, quando o toque não diz: ambiente e nível escolhidos pela pessoa.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Onde {
    pub ambiente: Option<Id<Ambiente>>,
    pub nivel: Option<Id<Nivel>>,
}

/// O que a criação fez: as paredes novas, os cômodos novos e os avisos (em português).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feito {
    pub paredes: Vec<Id<Parede>>,
    pub comodos: Vec<Id<Comodo>>,
    pub avisos: Vec<String>,
}

/// Distância, em mm, para um ponto encostar numa face ou num eixo na conta dos contornos.
const TOLERANCIA_DA_FACE: f64 = 1.0;
/// Comprimento mínimo de uma parede nova (mm); abaixo disso é ruído do traço.
const COMPRIMENTO_MINIMO_NOVO: f64 = 1.0;
/// Tolerância para uma trava estar sobre uma aresta do contorno novo (mm).
const TOLERANCIA_DA_ARESTA: f64 = 0.5;
/// Sobra que começa ou termina a até isto de uma ponta de parede existente grava a ponta exata.
const TOLERANCIA_DO_ENCOSTO_NO_NO: f64 = TOLERANCIA_DA_FACE + 1e-6;
/// Colinear: o ângulo entre o segmento e a parede (radianos).
const TOLERANCIA_COLINEAR: f64 = 1e-4;
/// Duas pontas a até isto de um eixo ou de uma distância são "a mesma" para o aviso de esquadro.
const AVISO_DE_ESQUADRO_GRAUS: f64 = 0.1;
/// Duas pontas de traço aberto a 100 mm ou mais uma da outra, presas a paredes, não fecham.
const DISTANCIA_QUE_NAO_FECHA: f64 = 100.0;
/// Folga mínima e máxima entre duas pontas de paredes existentes para contar como causa de não fechar.
const FOLGA_MINIMA_DA_CAUSA: f64 = 0.001;
const PE_DIREITO_PADRAO: f64 = 2700.0;

const MSG_FALHA: &str = "Não foi possível criar as paredes. Refaça o traço.";
const MSG_A_MAO: &str =
    "Já existe um cômodo desenhado à mão nesse lugar. Só as paredes foram criadas.";
const MSG_NAO_FECHOU: &str = "As paredes foram criadas, mas o cômodo não fechou";

/// A causa do cômodo não ter fechado, em português (o fim da frase do aviso).
pub(crate) fn texto_da_causa(outro_ambiente: bool, folga: bool) -> &'static str {
    if outro_ambiente {
        "há paredes de outro ambiente no contorno."
    } else if folga {
        "há uma folga entre duas paredes que já existiam."
    } else {
        "confira os cantos."
    }
}

/// O erro do modelo vira esta frase: nada de UUID, nome de tipo ou detalhe técnico na tela (§4f).
pub(crate) fn texto_do_erro(_: &Erro) -> String {
    MSG_FALHA.to_string()
}

/// Segmento que vira parede: as pontas e, se continua uma parede colinear, o lado e a espessura dela.
type SegmentoNovo = (PontoPlanta, PontoPlanta, Option<(LadoReferencia, f64)>);

fn nivel_terreo() -> Nivel {
    Nivel {
        nome: "Térreo".into(),
        elevacao: 0.0,
        pe_direito: PE_DIREITO_PADRAO,
        ordem: 0,
        etiquetas: Vec::new(),
    }
}

fn ambiente_com(nome: String, ordem: u32, nivel: Id<Nivel>, pe_direito: f64) -> Ambiente {
    Ambiente {
        nome,
        pe_direito,
        ordem,
        nivel: Some(nivel),
        etiquetas: Vec::new(),
        codigo: 0,
    }
}

/// Projeto novo com o nível "Térreo" (elevação 0, pé-direito 2700) e o "Ambiente 1" ligado a ele.
pub fn projeto_novo(nome: &str) -> (Projeto, Id<Ambiente>, Id<Nivel>) {
    let mut projeto = Projeto::novo(nome);
    let nivel = Id::novo();
    let ambiente = Id::novo();
    // A transação só insere objetos novos, sem referência a nada que possa faltar: não falha.
    let _ = projeto.transacao("Novo projeto", |tx| {
        tx.inserir_com_id(nivel, nivel_terreo())?;
        tx.inserir_com_id(
            ambiente,
            ambiente_com("Ambiente 1".into(), 0, nivel, PE_DIREITO_PADRAO),
        )?;
        Ok(())
    });
    (projeto, ambiente, nivel)
}

fn distancia(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn cruz(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn produto(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

/// Contornos iguais como conjuntos de pontos (cada um contido no outro).
fn contornos_equivalentes(a: &[PontoPlanta], b: &[PontoPlanta]) -> bool {
    poligono_contido_em(a, b) && poligono_contido_em(b, a)
}

/// Distância de `p` à borda do contorno (o menor segmento).
fn distancia_a_borda(p: PontoPlanta, c: &[PontoPlanta]) -> f64 {
    let k = c.len();
    (0..k)
        .map(|i| distancia_ao_segmento(p, c[i], c[(i + 1) % k]))
        .fold(f64::INFINITY, f64::min)
}

/// Um vértice de `a` está dentro de `b` a mais de `margem` da borda (encostar não conta). A margem é o
/// encaixe do traço: a borda de um cômodo à mão não é sobreposta por um vértice a até essa distância.
fn vertice_dentro(a: &[PontoPlanta], b: &[PontoPlanta], margem: f64) -> bool {
    a.iter()
        .any(|&p| ponto_no_poligono(p, b) && distancia_a_borda(p, b) > margem)
}

/// Duas arestas (uma de cada contorno) se cruzam no meio: o cruzamento fica a mais de `margem` das pontas.
fn arestas_cruzam_no_meio(a: &[PontoPlanta], b: &[PontoPlanta], margem: f64) -> bool {
    let (ka, kb) = (a.len(), b.len());
    for i in 0..ka {
        let (p, q) = (a[i], a[(i + 1) % ka]);
        for j in 0..kb {
            let (r, s) = (b[j], b[(j + 1) % kb]);
            let d1 = cruz((q.x - p.x, q.y - p.y), (r.x - p.x, r.y - p.y));
            let d2 = cruz((q.x - p.x, q.y - p.y), (s.x - p.x, s.y - p.y));
            let d3 = cruz((s.x - r.x, s.y - r.y), (p.x - r.x, p.y - r.y));
            let d4 = cruz((s.x - r.x, s.y - r.y), (q.x - r.x, q.y - r.y));
            if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
                let t = d3 / (d3 - d4);
                let x = PontoPlanta::novo(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y));
                let longe = [p, q, r, s].iter().all(|&e| distancia(x, e) > margem);
                if longe {
                    return true;
                }
            }
        }
    }
    false
}

/// Ponto interno do contorno: a linha horizontal na metade entre dois Y distintos seguidos de
/// vértices; o meio do intervalo interno mais largo dessa linha.
fn ponto_interno(c: &[PontoPlanta]) -> Option<PontoPlanta> {
    let mut ys: Vec<f64> = c.iter().map(|p| p.y).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let k = c.len();
    let mut melhor: Option<(f64, PontoPlanta)> = None;
    for w in ys.windows(2) {
        let y = (w[0] + w[1]) / 2.0;
        let mut xs: Vec<f64> = Vec::new();
        for i in 0..k {
            let (p, q) = (c[i], c[(i + 1) % k]);
            if (p.y - y) * (q.y - y) < 0.0 {
                xs.push(p.x + (y - p.y) * (q.x - p.x) / (q.y - p.y));
            }
        }
        xs.sort_by(f64::total_cmp);
        for par in xs.as_chunks::<2>().0 {
            let largura = par[1] - par[0];
            if largura > 0.0 && melhor.is_none_or(|(ml, _)| largura > ml) {
                melhor = Some((largura, PontoPlanta::novo((par[0] + par[1]) / 2.0, y)));
            }
        }
    }
    melhor.map(|(_, p)| p)
}

/// O ponto interno de `a` está dentro de `b`, a mais de `margem` da borda.
fn ponto_interno_dentro(a: &[PontoPlanta], b: &[PontoPlanta], margem: f64) -> bool {
    ponto_interno(a).is_some_and(|p| ponto_no_poligono(p, b) && distancia_a_borda(p, b) > margem)
}

/// Acima disso de células, a grade de `grade_sobreposta` não é montada (custo limitado).
const MAX_CELULAS_DA_GRADE: usize = 10_000;

/// Grade dos X e dos Y distintos dos vértices dos dois contornos: há sobreposição se o centro de alguma
/// célula está dentro dos DOIS contornos, a mais de `margem / 2` da borda de cada um. Passou de
/// `MAX_CELULAS_DA_GRADE` células: o teste é pulado (devolve `false`).
fn grade_sobreposta(a: &[PontoPlanta], b: &[PontoPlanta], margem: f64) -> bool {
    let mut xs: Vec<f64> = a.iter().chain(b).map(|p| p.x).collect();
    let mut ys: Vec<f64> = a.iter().chain(b).map(|p| p.y).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|p, q| (*p - *q).abs() < 1e-9);
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|p, q| (*p - *q).abs() < 1e-9);
    if xs.len() < 2 || ys.len() < 2 || (xs.len() - 1) * (ys.len() - 1) > MAX_CELULAS_DA_GRADE {
        return false;
    }
    let meia = margem / 2.0;
    for wx in xs.windows(2) {
        for wy in ys.windows(2) {
            let centro = PontoPlanta::novo((wx[0] + wx[1]) / 2.0, (wy[0] + wy[1]) / 2.0);
            if ponto_no_poligono(centro, a)
                && ponto_no_poligono(centro, b)
                && distancia_a_borda(centro, a) > meia
                && distancia_a_borda(centro, b) > meia
            {
                return true;
            }
        }
    }
    false
}

/// Dois contornos se sobrepõem (§4b): um vértice de um está dentro do outro a mais de `margem` da
/// borda, ou as arestas se cruzam no meio, ou o ponto interno de um está no outro, ou a grade acha
/// um centro de célula dentro dos dois (`grade_sobreposta`). Encostar não conta.
fn caem_sobre(a: &[PontoPlanta], b: &[PontoPlanta], margem: f64) -> bool {
    vertice_dentro(a, b, margem)
        || vertice_dentro(b, a, margem)
        || arestas_cruzam_no_meio(a, b, margem)
        || ponto_interno_dentro(a, b, margem)
        || ponto_interno_dentro(b, a, margem)
        || grade_sobreposta(a, b, margem)
}

fn lado_oposto(lado: LadoReferencia) -> LadoReferencia {
    match lado {
        LadoReferencia::Esquerdo => LadoReferencia::Direito,
        LadoReferencia::Direito => LadoReferencia::Esquerdo,
        LadoReferencia::Centro => LadoReferencia::Centro,
    }
}

/// Para cada aresta do contorno que fica numa face da parede e sobrepõe o eixo dela, diz de que
/// lado está a sala: `true` se à esquerda do sentido início→fim. O contorno é anti-horário, então
/// a sala fica à esquerda de cada aresta; a aresta que segue o sentido da parede põe a sala à
/// esquerda dela.
fn lados_da_sala(parede: &Parede, contorno: &[PontoPlanta]) -> Vec<bool> {
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    let comprimento = dx.hypot(dy);
    if comprimento <= 1e-9 {
        return Vec::new();
    }
    let u = (dx / comprimento, dy / comprimento);
    let n = (-u.1, u.0);
    let e = parede.espessura;
    let (lo, hi) = match parede.lado_referencia {
        LadoReferencia::Esquerdo => (-e, 0.0),
        LadoReferencia::Direito => (0.0, e),
        LadoReferencia::Centro => (-e / 2.0, e / 2.0),
    };
    let mut lados = Vec::new();
    let k = contorno.len();
    for i in 0..k {
        let (a, b) = (contorno[i], contorno[(i + 1) % k]);
        let (ex, ey) = (b.x - a.x, b.y - a.y);
        let le = ex.hypot(ey);
        if le <= 1e-9 {
            continue;
        }
        let dir = (ex / le, ey / le);
        if cruz(dir, u).abs() > 1e-6 {
            continue;
        }
        let rel_a = (a.x - parede.inicio.x, a.y - parede.inicio.y);
        let rel_b = (b.x - parede.inicio.x, b.y - parede.inicio.y);
        let off = rel_a.0 * n.0 + rel_a.1 * n.1;
        if (off - lo).abs() > TOLERANCIA_DA_FACE && (off - hi).abs() > TOLERANCIA_DA_FACE {
            continue;
        }
        let sa = rel_a.0 * u.0 + rel_a.1 * u.1;
        let sb = rel_b.0 * u.0 + rel_b.1 * u.1;
        let (smin, smax) = (sa.min(sb), sa.max(sb));
        if smax.min(comprimento) - smin.max(0.0) <= TOLERANCIA_DA_FACE {
            continue;
        }
        lados.push(dir.0 * u.0 + dir.1 * u.1 > 0.0);
    }
    lados
}

/// A parede faz face com algum dos contornos (é parede de cômodo antigo).
fn faz_face_com(parede: &Parede, contornos: &[Vec<PontoPlanta>]) -> bool {
    contornos
        .iter()
        .any(|c| !lados_da_sala(parede, c).is_empty())
}

/// Parede que troca de lado. O eixo não anda (a linha desenhada continua sendo a face do cômodo);
/// só o corpo passa para o outro lado dele. Portas e pontos da parede acompanham a troca.
#[derive(Clone, Debug, PartialEq)]
struct Troca {
    parede: Id<Parede>,
    para: LadoReferencia,
}

/// Quais paredes candidatas trocam de lado, e para onde o corpo vai.
///
/// - Parede que já limitava cômodo antes nunca muda.
/// - Parede de Esquerdo/Direito com a sala nova do lado do corpo (ela ficaria dentro do cômodo)
///   troca de lado.
/// - Parede `Centro` criada agora, com a sala nova de um lado só, é parede de fechamento (não
///   divisória): ganha o lado para fora da sala. Divisória entre duas salas novas fica `Centro`.
fn planejar_trocas(
    vista: VistaProjeto<'_>,
    candidatas: &BTreeSet<Id<Parede>>,
    criadas: &BTreeSet<Id<Parede>>,
    antes: &[Vec<PontoPlanta>],
    novos: &[Vec<PontoPlanta>],
) -> Vec<Troca> {
    let mut trocas = Vec::new();
    for id in candidatas {
        let Some(w) = vista.obter(*id) else { continue };
        if faz_face_com(w, antes) {
            continue;
        }
        let lados: Vec<bool> = novos.iter().flat_map(|c| lados_da_sala(w, c)).collect();
        let Some(&sala_a_esquerda) = lados.first() else {
            continue;
        };
        if lados.iter().any(|&l| l != sala_a_esquerda) {
            // Sala nova dos dois lados: divisória (ou parede entre duas salas), fica como está.
            continue;
        }
        let para = match w.lado_referencia {
            LadoReferencia::Centro => {
                if !criadas.contains(id) {
                    continue;
                }
                // A sala fica à esquerda: o corpo vai à direita (Esquerdo), e vice-versa.
                if sala_a_esquerda {
                    LadoReferencia::Esquerdo
                } else {
                    LadoReferencia::Direito
                }
            }
            lado => {
                let corpo_a_esquerda = lado == LadoReferencia::Direito;
                if sala_a_esquerda != corpo_a_esquerda {
                    continue;
                }
                lado_oposto(lado)
            }
        };
        trocas.push(Troca { parede: *id, para });
    }
    trocas
}

fn segmento_na_borda(de: PontoPlanta, ate: PontoPlanta, contorno: &[PontoPlanta]) -> bool {
    let k = contorno.len();
    (0..k).any(|i| {
        let (a, b) = (contorno[i], contorno[(i + 1) % k]);
        distancia_ao_segmento(de, a, b) <= TOLERANCIA_DA_ARESTA
            && distancia_ao_segmento(ate, a, b) <= TOLERANCIA_DA_ARESTA
    })
}

fn distancia_ao_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let comp2 = dx * dx + dy * dy;
    if comp2 <= 0.0 {
        return distancia(p, a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / comp2).clamp(0.0, 1.0);
    distancia(p, PontoPlanta::novo(a.x + t * dx, a.y + t * dy))
}

/// Distância da ponta ao eixo da parede (módulo), em mm. Cobertura e herança medem só pelo eixo.
fn distancia_ao_eixo_da_parede(w: &ParedeDaRede, p: PontoPlanta) -> f64 {
    let n = w.normal();
    ((p.x - w.inicio.x) * n.0 + (p.y - w.inicio.y) * n.1).abs()
}

/// O segmento `a`-`b` (de `len` mm) é paralelo à parede `w` e as duas pontas estão a até 1 mm do
/// eixo dela (o corpo não conta: é só o eixo que cobre).
fn colinear_no_eixo(w: &ParedeDaRede, a: PontoPlanta, b: PontoPlanta, len: f64) -> bool {
    let u = ((b.x - a.x) / len, (b.y - a.y) / len);
    cruz(u, w.direcao).abs() <= TOLERANCIA_COLINEAR
        && distancia_ao_eixo_da_parede(w, a) <= TOLERANCIA_DA_FACE
        && distancia_ao_eixo_da_parede(w, b) <= TOLERANCIA_DA_FACE
}

/// O que uma parede cobre de um segmento: o intervalo, em mm a partir de `a`, e, se a ponta do
/// intervalo é uma ponta da parede, a coordenada exata dela (a sobra que para ali a grava exata).
#[derive(Clone, Copy, Debug)]
struct Cobertura {
    lo: f64,
    hi: f64,
    ponto_lo: Option<PontoPlanta>,
    ponto_hi: Option<PontoPlanta>,
}

/// Trecho que a parede `w` cobre do segmento `a`-`b`: o que cai no comprimento da parede, com 1 mm
/// de folga nas pontas. Só vale se as duas pontas desse trecho estão a até 1 mm do eixo (B3, §2).
fn cobertura(w: &ParedeDaRede, a: PontoPlanta, b: PontoPlanta, len: f64) -> Option<Cobertura> {
    let u = ((b.x - a.x) / len, (b.y - a.y) / len);
    if cruz(u, w.direcao).abs() > TOLERANCIA_COLINEAR {
        return None;
    }
    let ds = produto(u, w.direcao);
    if ds.abs() < 0.5 {
        return None;
    }
    let s0 = (a.x - w.inicio.x) * w.direcao.0 + (a.y - w.inicio.y) * w.direcao.1;
    let ta = (-TOLERANCIA_DA_FACE - s0) / ds;
    let tb = (w.comprimento + TOLERANCIA_DA_FACE - s0) / ds;
    let (lo, hi) = (ta.min(tb).max(0.0), ta.max(tb).min(len));
    if hi - lo <= 0.0 {
        return None;
    }
    let no_eixo = |t: f64| {
        let p = PontoPlanta::novo(a.x + u.0 * t, a.y + u.1 * t);
        distancia_ao_eixo_da_parede(w, p) <= TOLERANCIA_DA_FACE
    };
    if !no_eixo(lo) || !no_eixo(hi) {
        return None;
    }
    // A ponta do intervalo cai numa ponta da parede (s = −1 mm ou s = L + 1 mm): a coordenada é a dela.
    let exato = |t: f64| {
        let sp = s0 + ds * t;
        if (sp + TOLERANCIA_DA_FACE).abs() < 1e-6 {
            Some(w.inicio)
        } else if (sp - (w.comprimento + TOLERANCIA_DA_FACE)).abs() < 1e-6 {
            Some(w.fim)
        } else {
            None
        }
    };
    Some(Cobertura {
        lo,
        hi,
        ponto_lo: exato(lo),
        ponto_hi: exato(hi),
    })
}

/// Toco: pedaço de menos de 100 mm que sai do fim de uma parede coberta até a ponta livre de um traço
/// aberto. Não vira parede: a ponta prende no nó da parede.
const TOCO_MAXIMO: f64 = 100.0;

/// Pedaços de `a`-`b` que não são parede ainda, em pontos. Sobra de até 1 mm some. A ponta de uma
/// sobra que começa ou termina numa ponta de parede existente é a coordenada dessa ponta, vinda da
/// própria cobertura (não de busca por raio). `livre_ini` e `livre_fim`: a ponta de `a` (ou de `b`) é
/// livre (traço aberto que não encosta em nada). Um toco de menos de 100 mm que sai do fim de uma
/// parede coberta até a ponta livre some.
fn sobras(
    rede: &Rede,
    a: PontoPlanta,
    b: PontoPlanta,
    livre_ini: bool,
    livre_fim: bool,
) -> Vec<(PontoPlanta, PontoPlanta)> {
    let len = distancia(a, b);
    if len <= 0.0 {
        return Vec::new();
    }
    let u = ((b.x - a.x) / len, (b.y - a.y) / len);
    let ponto_em = |t: f64| PontoPlanta::novo(a.x + u.0 * t, a.y + u.1 * t);
    let mut cobertos: Vec<Cobertura> = rede
        .paredes()
        .iter()
        .filter_map(|w| cobertura(w, a, b, len))
        .collect();
    cobertos.sort_by(|x, y| x.lo.total_cmp(&y.lo));
    // (s do início, ponto exato do início, s do fim, ponto exato do fim)
    let mut pedacos: Vec<(f64, Option<PontoPlanta>, f64, Option<PontoPlanta>)> = Vec::new();
    let mut cursor = 0.0f64;
    let mut cursor_ponto: Option<PontoPlanta> = None;
    for c in cobertos {
        if c.lo > cursor {
            pedacos.push((cursor, cursor_ponto, c.lo, c.ponto_lo));
        }
        if c.hi > cursor {
            cursor = c.hi;
            cursor_ponto = c.ponto_hi;
        }
    }
    if cursor < len {
        pedacos.push((cursor, cursor_ponto, len, None));
    }
    pedacos
        .into_iter()
        .filter(|(s, ps, e, pe)| {
            let comprimento = e - s;
            if comprimento <= COMPRIMENTO_MINIMO_NOVO {
                return false;
            }
            // Toco: a ponta livre é o começo (s = 0) ou o fim (e = len) do segmento, e o outro lado
            // do pedaço está numa ponta de parede coberta.
            let toco_no_inicio = livre_ini && *s == 0.0 && pe.is_some();
            let toco_no_fim = livre_fim && (*e - len).abs() < 1e-9 && ps.is_some();
            !((toco_no_inicio || toco_no_fim) && comprimento < TOCO_MAXIMO)
        })
        .map(|(s, ps, e, pe)| {
            (
                ps.unwrap_or_else(|| ponto_em(s)),
                pe.unwrap_or_else(|| ponto_em(e)),
            )
        })
        .collect()
}

/// Lado e espessura herdados de uma parede colinear que a sobra continua (uma das pontas é a ponta
/// dela, e as duas pontas da sobra estão no eixo). O lado é invertido se o sentido da sobra for o
/// contrário ao da parede.
fn herda(rede: &Rede, a: PontoPlanta, b: PontoPlanta) -> Option<(LadoReferencia, f64)> {
    let len = distancia(a, b);
    if len <= 0.0 {
        return None;
    }
    let u = ((b.x - a.x) / len, (b.y - a.y) / len);
    rede.paredes().iter().find_map(|w| {
        let continua = [a, b].iter().any(|p| *p == w.inicio || *p == w.fim);
        if !continua || !colinear_no_eixo(w, a, b, len) {
            return None;
        }
        let lado = if produto(u, w.direcao) > 0.0 {
            w.lado
        } else {
            lado_oposto(w.lado)
        };
        Some((lado, w.espessura))
    })
}

/// Toque de uma ponta do traço: o nó a até `encaixe`, ou o ponto da parede a até `encaixe`.
fn toque(rede: &Rede, p: PontoPlanta, encaixe: f64) -> Option<PontoPlanta> {
    rede.no_perto(p, encaixe)
        .map(|i| rede.nos()[i].ponto)
        .or_else(|| rede.parede_perto(p, encaixe).map(|(_, _, proj)| proj))
}

/// Distância entre os segmentos `a`-`b` e `c`-`d`: zero se eles se cruzam.
fn distancia_entre_segmentos(
    a: PontoPlanta,
    b: PontoPlanta,
    c: PontoPlanta,
    d: PontoPlanta,
) -> f64 {
    let (d1, d2) = (
        cruz((b.x - a.x, b.y - a.y), (c.x - a.x, c.y - a.y)),
        cruz((b.x - a.x, b.y - a.y), (d.x - a.x, d.y - a.y)),
    );
    let (d3, d4) = (
        cruz((d.x - c.x, d.y - c.y), (a.x - c.x, a.y - c.y)),
        cruz((d.x - c.x, d.y - c.y), (b.x - c.x, b.y - c.y)),
    );
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    [
        distancia_ao_segmento(a, c, d),
        distancia_ao_segmento(b, c, d),
        distancia_ao_segmento(c, a, b),
        distancia_ao_segmento(d, a, b),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

/// Por que um traço fechado (ou aberto com as pontas presas) não fechou um cômodo: `(outro
/// ambiente, folga)`. Paredes de outro ambiente encostadas em qualquer trecho do traço (não só nas
/// pontas), ou pontas de paredes existentes com folga entre 0,001 e 1 mm perto do traço.
fn causas_de_nao_fechar(
    rede: &Rede,
    pontos: &[PontoPlanta],
    fechado: bool,
    ambiente: Id<Ambiente>,
    encaixe: f64,
) -> (bool, bool) {
    let mut trechos: Vec<(PontoPlanta, PontoPlanta)> =
        pontos.windows(2).map(|w| (w[0], w[1])).collect();
    if fechado && let (Some(&ultimo), Some(&primeiro)) = (pontos.last(), pontos.first()) {
        trechos.push((ultimo, primeiro));
    }
    let outro = rede
        .paredes()
        .iter()
        .filter(|w| w.ambiente != ambiente)
        .any(|w| {
            trechos
                .iter()
                .any(|&(a, b)| distancia_entre_segmentos(w.inicio, w.fim, a, b) <= encaixe)
        });
    let perto = |p: PontoPlanta| pontos.iter().any(|&q| distancia(p, q) <= encaixe);
    let mut pontas: Vec<(usize, PontoPlanta)> = Vec::new();
    for (i, w) in rede.paredes().iter().enumerate() {
        pontas.push((i, w.inicio));
        pontas.push((i, w.fim));
    }
    let folga = pontas.iter().enumerate().any(|(k, &(i, p))| {
        pontas[k + 1..].iter().any(|&(j, q)| {
            let d = distancia(p, q);
            i != j
                && d > FOLGA_MINIMA_DA_CAUSA
                && d <= TOLERANCIA_DO_ENCOSTO_NO_NO
                && perto(p)
                && perto(q)
        })
    });
    (outro, folga)
}

/// Cria as paredes do traço (e os cômodos que ele fecha ou divide) numa transação só.
///
/// `traco` são os pontos crus da caneta, em mm; `tolerancia` (mm) é a da simplificação e
/// `encaixe` (mm) a distância para uma ponta prender num nó ou num eixo. `do_croqui` são as paredes
/// criadas por este croqui, as que podem trocar de lado. Recusa em português, sem mudar nada, quando
/// o traço não serve.
pub fn criar_paredes(
    projeto: &mut Projeto,
    traco: &[PontoPlanta],
    tolerancia: f64,
    encaixe: f64,
    onde: Onde,
    pincel: &Pincel,
    do_croqui: &BTreeSet<Id<Parede>>,
) -> Result<(Feito, Registro), String> {
    if traco.is_empty() {
        return Err("O traço está vazio.".into());
    }
    if traco.len() > MAX_PONTOS_DE_ENTRADA {
        return Err(
            "O traço tem pontos demais (mais de 20 mil). Desenhe com menos detalhe.".into(),
        );
    }
    if traco.iter().any(|p| !p.e_finito()) {
        return Err("O traço tem uma coordenada inválida.".into());
    }
    if !tolerancia.is_finite() || tolerancia <= 0.0 {
        return Err("A tolerância do traço precisa ser maior que zero.".into());
    }
    if !encaixe.is_finite() || encaixe < 0.0 {
        return Err("A distância de encaixe é inválida.".into());
    }
    if !pincel.espessura.is_finite() || pincel.espessura <= 0.0 {
        return Err("A espessura da parede precisa ser maior que zero.".into());
    }
    if let Some(h) = pincel.altura
        && (!h.is_finite() || h <= 0.0)
    {
        return Err("A altura da parede precisa ser maior que zero.".into());
    }
    // Encaixe mínimo (A2): o tremor chega a 60% da tolerância em cada ponta, então duas pontas que
    // deviam coincidir podem ficar a 1,2 x a tolerância. Abaixo de 1,5 x a tolerância, nada encaixa.
    let encaixe = encaixe.max(1.5 * tolerancia);

    // Nível, ambiente, rede e a geometria do traço, lidos antes de qualquer mudança.
    let (
        nivel,
        criar_terreo,
        nivel_base,
        rede,
        ambiente,
        criar_ambiente,
        nome_ambiente,
        ordem_ambiente,
        altura,
        pontos,
        fechado,
        lado_aberto,
        lados_fechado,
        ambas_presas,
        ignorados,
    ) = {
        let vista = projeto.vista();
        let nivel_mais_baixo = vista.nivel_mais_baixo();
        let (nivel, criar_terreo) =
            if let Some(n) = onde.nivel.filter(|n| vista.obter(*n).is_some()) {
                (n, false)
            } else if let Some(n) = onde
                .ambiente
                .and_then(|a| vista.obter(a))
                .and_then(|a| a.nivel.or(nivel_mais_baixo))
                .filter(|n| vista.obter(*n).is_some())
            {
                (n, false)
            } else if let Some(n) = nivel_mais_baixo {
                (n, false)
            } else {
                (Id::novo(), true)
            };
        let nivel_base = if criar_terreo {
            Some(nivel)
        } else {
            nivel_mais_baixo
        };
        // Sem nível no projeto, as paredes sem nível são do "Térreo" que nasce agora.
        let rede = if criar_terreo {
            Rede::do_nivel_com_mais_baixo(projeto, nivel, Some(nivel))
        } else {
            Rede::do_nivel(projeto, nivel)
        };
        let vista = projeto.vista();

        let primeiro = traco[0];
        let ultimo = traco[traco.len() - 1];
        let nunca_fecha = match (
            toque(&rede, primeiro, encaixe),
            toque(&rede, ultimo, encaixe),
        ) {
            (Some(a), Some(b)) => distancia(a, b) >= DISTANCIA_QUE_NAO_FECHA,
            _ => false,
        };
        let t = cantos(traco, tolerancia, nunca_fecha);
        let r = retificar(&t, &rede, encaixe, tolerancia, (1.0, 0.0))?;
        let pontos = r.pontos;
        let fechado = r.fechado;

        // Ambiente: o da parede em que o traço encostou, senão o escolhido, senão o primeiro do
        // nível. Só serve um ambiente cujo nível efetivo é o do traço.
        let efetivo = |a: &Ambiente| a.nivel.or(nivel_base);
        let no_nivel =
            |id: Id<Ambiente>| vista.obter(id).is_some_and(|a| efetivo(a) == Some(nivel));
        let encostado = pontos.iter().find_map(|&p| {
            rede.parede_perto(p, encaixe)
                .and_then(|(id, _, _)| rede.parede(id))
                .map(|w| w.ambiente)
        });
        let existente = encostado
            .filter(|a| no_nivel(*a))
            .or_else(|| onde.ambiente.filter(|a| no_nivel(*a)))
            .or_else(|| {
                vista
                    .ambientes()
                    .iter()
                    .filter(|(_, a)| efetivo(a) == Some(nivel))
                    .min_by(|(ia, a), (ib, b)| a.ordem.cmp(&b.ordem).then(ia.cmp(ib)))
                    .map(|(id, _)| id)
            });
        let (ambiente, criar_ambiente, nome_ambiente, ordem_ambiente) = match existente {
            Some(a) => (a, false, String::new(), 0),
            None => {
                let nomes: BTreeSet<&str> = vista
                    .ambientes()
                    .iter()
                    .map(|(_, a)| a.nome.as_str())
                    .collect();
                let n = (1..)
                    .find(|n| !nomes.contains(format!("Ambiente {n}").as_str()))
                    .unwrap_or(1);
                let ordem = vista
                    .ambientes()
                    .iter()
                    .map(|(_, a)| a.ordem.saturating_add(1))
                    .max()
                    .unwrap_or(0);
                (Id::novo(), true, format!("Ambiente {n}"), ordem)
            }
        };

        let pe_do_ambiente = vista
            .obter(ambiente)
            .map(|a| a.pe_direito)
            .filter(|p| *p > 0.0);
        let pe_do_nivel = vista
            .obter(nivel)
            .map(|n| n.pe_direito)
            .filter(|p| *p > 0.0);
        let altura = pincel
            .altura
            .or(pe_do_ambiente)
            .or(pe_do_nivel)
            .unwrap_or(PE_DIREITO_PADRAO);

        // Lado: fechado pela orientação (anti-horário: sala à esquerda, parede para fora à direita);
        // aberto entre duas paredes existentes: divisória.
        let lado_fechado = if area_com_sinal(&pontos) > 0.0 {
            LadoReferencia::Esquerdo
        } else {
            LadoReferencia::Direito
        };
        // As pontas são as RETIFICADAS: a ponta crua pode ter um rabinho que não encosta na parede.
        let ambas_presas = toque(&rede, pontos[0], encaixe).is_some()
            && toque(&rede, pontos[pontos.len() - 1], encaixe).is_some();
        let lado_aberto = if ambas_presas {
            LadoReferencia::Centro
        } else {
            LadoReferencia::Esquerdo
        };
        (
            nivel,
            criar_terreo,
            nivel_base,
            rede,
            ambiente,
            criar_ambiente,
            nome_ambiente,
            ordem_ambiente,
            altura,
            pontos,
            fechado,
            lado_aberto,
            lado_fechado,
            ambas_presas,
            r.ignorados,
        )
    };

    // Segmentos novos: o que não é parede ainda, com o que é continuação de parede colinear.
    let m = pontos.len();
    // Pontas livres de traço aberto (não encostam em nó nem parede): só elas viram toco (ver `sobras`).
    let livre_ini = !fechado && toque(&rede, pontos[0], encaixe).is_none();
    let livre_fim = !fechado && toque(&rede, pontos[m - 1], encaixe).is_none();
    let mut segmentos: Vec<SegmentoNovo> = Vec::new();
    for i in 0..(if fechado { m } else { m - 1 }) {
        let (a, b) = (pontos[i], pontos[(i + 1) % m]);
        if distancia(a, b) <= COMPRIMENTO_MINIMO_NOVO {
            continue;
        }
        for (p0, p1) in sobras(&rede, a, b, livre_ini && i == 0, livre_fim && i + 2 == m) {
            if distancia(p0, p1) <= COMPRIMENTO_MINIMO_NOVO {
                continue;
            }
            let herdado = herda(&rede, p0, p1);
            segmentos.push((p0, p1, herdado));
        }
    }
    if segmentos.is_empty() {
        return Err("Esse traço já existe como parede: nada a criar.".into());
    }

    let lado = if fechado { lados_fechado } else { lado_aberto };
    let nivel_do_ambiente = if criar_ambiente {
        Some(nivel)
    } else {
        projeto
            .vista()
            .obter(ambiente)
            .and_then(|a| a.nivel.or(nivel_base))
    };
    let nivel_da_parede = if nivel_do_ambiente == Some(nivel) {
        None
    } else {
        Some(nivel)
    };
    let contornos_antes = if projeto.vista().obter(ambiente).is_some() {
        projeto.detectar_contornos_de_ambiente(ambiente)
    } else {
        Vec::new()
    };
    // Ambiente novo nasce com o pé-direito do nível, quando ele é maior que zero (§4d).
    let pe_ambiente_novo = projeto
        .vista()
        .obter(nivel)
        .map(|n| n.pe_direito)
        .filter(|p| *p > 0.0)
        .unwrap_or(PE_DIREITO_PADRAO);
    let nome = if fechado {
        "Desenhar cômodo"
    } else {
        "Desenhar parede"
    };

    let (feito, registro) = projeto
        .transacao(nome, |tx| {
            if criar_terreo {
                tx.inserir_com_id(nivel, nivel_terreo())?;
            }
            if criar_ambiente {
                tx.inserir_com_id(
                    ambiente,
                    ambiente_com(nome_ambiente.clone(), ordem_ambiente, nivel, pe_ambiente_novo),
                )?;
            }

            let mut criadas: Vec<Id<Parede>> = Vec::new();
            let mut herdadas: BTreeSet<Id<Parede>> = BTreeSet::new();
            for (a, b, herdado) in &segmentos {
                let (lado_da_sobra, espessura) = match herdado {
                    Some((l, e)) => (*l, *e),
                    None => (lado, pincel.espessura),
                };
                let parede = Parede {
                    ambiente,
                    nivel: nivel_da_parede,
                    inicio: *a,
                    fim: *b,
                    espessura,
                    altura,
                    lado_referencia: lado_da_sobra,
                    fase: pincel.fase,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                };
                let id = tx.inserir(parede);
                if herdado.is_some() {
                    herdadas.insert(id);
                }
                criadas.push(id);
            }

            let mut avisos: Vec<String> = Vec::new();
            let c1 = tx.projeto().detectar_contornos_de_ambiente(ambiente);
            let novos_c1: Vec<Vec<PontoPlanta>> = c1
                .iter()
                .filter(|c| !contornos_antes.iter().any(|a| contornos_equivalentes(a, c)))
                .cloned()
                .collect();

            // Paredes que podem trocar de lado: as do croqui (do ambiente) e as criadas agora, menos
            // as herdadas (que seguem a parede colinear e ficam retas).
            let candidatas: BTreeSet<Id<Parede>> = do_croqui
                .iter()
                .copied()
                .chain(criadas.iter().copied())
                .filter(|id| !herdadas.contains(id))
                .filter(|id| tx.obter(*id).is_some_and(|p| p.ambiente == ambiente))
                .collect();
            let criadas_set: BTreeSet<Id<Parede>> = criadas.iter().copied().collect();
            let trocas = planejar_trocas(
                tx.projeto(),
                &candidatas,
                &criadas_set,
                &contornos_antes,
                &novos_c1,
            );
            for t in &trocas {
                let anterior = tx.obter(t.parede).map(|p| p.lado_referencia);
                tx.alterar(t.parede, |p: &mut Parede| p.lado_referencia = t.para)?;
                if anterior.is_some_and(|l| l != LadoReferencia::Centro) {
                    // A porta e o ponto que apontavam para a referência passam a apontar para a
                    // mesma face: o batente fica no mesmo lugar da planta.
                    let aberturas: Vec<Id<Abertura>> = tx
                        .projeto()
                        .aberturas()
                        .iter()
                        .filter(|(_, a)| a.parede == t.parede && a.sentido.is_some())
                        .map(|(id, _)| id)
                        .collect();
                    for id in aberturas {
                        tx.alterar(id, |a: &mut Abertura| {
                            if let Some(s) = a.sentido.as_mut() {
                                s.abre_para_referencia = !s.abre_para_referencia;
                                s.dobradica = match s.dobradica {
                                    LadoPorta::Esquerda => LadoPorta::Direita,
                                    LadoPorta::Direita => LadoPorta::Esquerda,
                                };
                            }
                        })?;
                    }
                    let pontos_da_parede: Vec<Id<Ponto>> = tx
                        .projeto()
                        .pontos()
                        .iter()
                        .filter(|(_, p)| {
                            matches!(p.apoio, ApoioDoPonto::Parede { parede, .. } if parede == t.parede)
                        })
                        .map(|(id, _)| id)
                        .collect();
                    for id in pontos_da_parede {
                        tx.alterar(id, |p: &mut Ponto| {
                            if let ApoioDoPonto::Parede {
                                lado_referencia, ..
                            } = &mut p.apoio
                            {
                                *lado_referencia = !*lado_referencia;
                            }
                        })?;
                    }
                }
            }

            // Contornos depois da troca.
            let c2 = tx.projeto().detectar_contornos_de_ambiente(ambiente);
            let perdidos: Vec<Vec<PontoPlanta>> = contornos_antes
                .iter()
                .filter(|a| !c2.iter().any(|c| contornos_equivalentes(a, c)))
                .cloned()
                .collect();

            let comodos_do_ambiente: Vec<(Id<Comodo>, Comodo)> = tx
                .projeto()
                .comodos()
                .iter()
                .filter(|(_, c)| c.ambiente == Some(ambiente) && c.nivel == nivel)
                .map(|(id, c)| (id, c.clone()))
                .collect();
            // Pedaços que não viram cômodo (porque o cômodo antigo ficou como estava).
            let mut nao_viram: Vec<Vec<PontoPlanta>> = Vec::new();
            for (cid, comodo) in &comodos_do_ambiente {
                let Some(antigo) = perdidos
                    .iter()
                    .find(|o| contornos_equivalentes(&comodo.contorno, o))
                else {
                    continue;
                };
                let pedacos: Vec<Vec<PontoPlanta>> = c2
                    .iter()
                    .filter(|c| poligono_contido_em(c, antigo))
                    .cloned()
                    .collect();
                if pedacos.is_empty() {
                    continue;
                }
                let maior = pedacos
                    .iter()
                    .max_by(|a, b| area_poligono(a).total_cmp(&area_poligono(b)))
                    .cloned()
                    .unwrap_or_default();
                let regiao_propria = tx
                    .projeto()
                    .pisos()
                    .iter()
                    .any(|(_, p)| p.comodo == *cid && p.contorno.is_some())
                    || tx
                        .projeto()
                        .forros()
                        .iter()
                        .any(|(_, f)| f.comodo == *cid && f.contorno.is_some());
                let ponto_fora = tx.projeto().pontos().iter().any(|(_, p)| match &p.apoio {
                    ApoioDoPonto::Piso { comodo, ponto } | ApoioDoPonto::Forro { comodo, ponto }
                        if comodo == cid =>
                    {
                        !ponto_no_poligono(*ponto, &maior)
                    }
                    _ => false,
                });
                if regiao_propria || ponto_fora {
                    avisos.push(format!(
                        "A parede nova partiu o cômodo \"{}\", que tem piso, forro ou ponto próprio fora do pedaço maior. Ele ficou como estava.",
                        comodo.nome
                    ));
                    nao_viram.extend(pedacos);
                    continue;
                }
                let travadas: Vec<MedidaTravada> = comodo
                    .medidas_travadas
                    .iter()
                    .copied()
                    .filter(|t| segmento_na_borda(t.de, t.ate, &maior))
                    .collect();
                tx.alterar(*cid, |c: &mut Comodo| {
                    c.contorno = maior.clone();
                    c.medidas_travadas = travadas;
                })?;
            }

            // Cômodos desenhados à mão do nível (sem ambiente, ou que não batem com a detecção).
            let comodos_do_nivel: Vec<Comodo> = tx
                .projeto()
                .comodos()
                .iter()
                .filter(|(_, c)| c.nivel == nivel)
                .map(|(_, c)| c.clone())
                .collect();
            let mut contornos_do_nivel: Vec<Vec<PontoPlanta>> = Vec::new();
            let mut desenhados_a_mao: Vec<Vec<PontoPlanta>> = Vec::new();
            for c in &comodos_do_nivel {
                contornos_do_nivel.push(c.contorno.clone());
                let detectado = c.ambiente.is_some_and(|a| {
                    tx.projeto()
                        .detectar_contornos_de_ambiente(a)
                        .iter()
                        .any(|k| contornos_equivalentes(&c.contorno, k))
                });
                if !detectado {
                    desenhados_a_mao.push(c.contorno.clone());
                }
            }
            let mut nomes: BTreeSet<String> = comodos_do_nivel
                .iter()
                .map(|c| c.nome.clone())
                .collect();

            // Cômodos novos: contorno que não existia antes e ainda não tem cômodo no nível.
            let mut indice = 1usize;
            let mut criados_comodos: Vec<Id<Comodo>> = Vec::new();
            let mut a_mao_avisado = false;
            for contorno in &c2 {
                if contornos_antes
                    .iter()
                    .any(|a| contornos_equivalentes(a, contorno))
                    || nao_viram.iter().any(|v| contornos_equivalentes(v, contorno))
                    || contornos_do_nivel
                        .iter()
                        .any(|c| contornos_equivalentes(c, contorno))
                {
                    continue;
                }
                if desenhados_a_mao
                    .iter()
                    .any(|m| caem_sobre(m, contorno, encaixe))
                {
                    a_mao_avisado = true;
                    continue;
                }
                let nome = loop {
                    let candidato = format!("Cômodo {indice}");
                    indice += 1;
                    if nomes.insert(candidato.clone()) {
                        break candidato;
                    }
                };
                let id = tx.inserir(Comodo {
                    nome,
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: contorno.clone(),
                    pe_direito: None,
                    etiquetas: Vec::new(),
                    medidas_travadas: Vec::new(),
                });
                criados_comodos.push(id);
            }
            if a_mao_avisado {
                avisos.push(MSG_A_MAO.to_string());
            }

            // Algum contorno final sem equivalente antes: o cômodo fechou (ou ao menos gerou contorno).
            let gerou_contorno = c2
                .iter()
                .any(|c| !contornos_antes.iter().any(|a| contornos_equivalentes(a, c)));
            Ok((criadas, criados_comodos, avisos, gerou_contorno))
        })
        .map_err(|e: Erro| texto_do_erro(&e))
        .map(|(resultado, registro)| {
            let (paredes, comodos, avisos, gerou) = resultado;
            (
                (
                    Feito {
                        paredes,
                        comodos,
                        avisos,
                    },
                    gerou,
                ),
                registro,
            )
        })?;
    let (mut feito, gerou_contorno) = feito;

    for d in &ignorados {
        if d.graus > AVISO_DE_ESQUADRO_GRAUS {
            let graus = format!("{:.1}", d.graus).replace('.', ",");
            feito.avisos.push(format!(
                "Uma parede ficou {graus}° fora do esquadro, porque liga dois pontos que já existiam."
            ));
        }
    }
    // "Não fechou" só sai se não gerou contorno. Traço fechado avisa sempre; aberto, só com a causa.
    if !gerou_contorno {
        let (outro, folga) = causas_de_nao_fechar(&rede, &pontos, fechado, ambiente, encaixe);
        if fechado || (ambas_presas && (outro || folga)) {
            let fim = texto_da_causa(outro, folga);
            feito.avisos.push(format!("{MSG_NAO_FECHOU}: {fim}"));
        }
    }

    Ok((feito, registro))
}

#[cfg(test)]
mod testes_unitarios {
    use super::*;

    #[test]
    fn projeto_novo_tem_terreo_e_ambiente_ligado() {
        let (p, amb, niv) = projeto_novo("Teste");
        let vista = p.vista();
        assert_eq!(vista.obter(niv).map(|n| n.nome.as_str()), Some("Térreo"));
        assert_eq!(vista.obter(amb).and_then(|a| a.nivel), Some(niv));
    }

    #[test]
    fn texto_da_causa_escolhe_a_primeira_causa() {
        assert_eq!(
            texto_da_causa(true, true),
            "há paredes de outro ambiente no contorno."
        );
        assert_eq!(
            texto_da_causa(false, true),
            "há uma folga entre duas paredes que já existiam."
        );
        assert_eq!(texto_da_causa(false, false), "confira os cantos.");
    }

    #[test]
    fn texto_do_erro_nao_mostra_id_nem_nome_de_tipo() {
        let e = Erro::IdRepetido {
            objeto: modelo::IdQualquer::de(Id::<Parede>::novo()),
        };
        let t = texto_do_erro(&e);
        assert_eq!(t, "Não foi possível criar as paredes. Refaça o traço.");
        assert!(!t.contains('-'), "tem cara de UUID: {t}");
        assert!(!t.contains("Parede") && !t.contains("já existe"), "{t}");
    }

    #[test]
    fn lado_oposto_troca_esquerdo_e_direito_e_mantem_o_centro() {
        assert_eq!(
            lado_oposto(LadoReferencia::Esquerdo),
            LadoReferencia::Direito
        );
        assert_eq!(
            lado_oposto(LadoReferencia::Direito),
            LadoReferencia::Esquerdo
        );
        assert_eq!(lado_oposto(LadoReferencia::Centro), LadoReferencia::Centro);
    }
}
