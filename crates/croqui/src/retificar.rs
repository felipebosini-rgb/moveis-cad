//! Retificação: cada segmento do traço vai para uma das 8 direções (de 45 em 45°) relativas à
//! direção de referência, os cantos são ajustados com as direções como restrições, e as pontas
//! presas ficam em nós ou sobre eixos de paredes existentes.
//!
//! Passos (ver também `criar`):
//! 1. Referência: a da parede em que o começo (senão o fim) encostou; se ela está a menos de 1° da
//!    dominante da rede (módulo 90°), vale a dominante; sem encosto, a dominante; sem paredes,
//!    `direcao_padrao`.
//! 2. Cada segmento vai para a direção mais próxima: múltiplo de 90° relativo à referência se o
//!    desvio é de até 27°, senão a diagonal. Segmentos seguidos de mesma direção se juntam; idas e
//!    voltas somem com o canto da ponta (repete até estabilizar, também no fechado). Canto arredondado
//!    e ganchinho (§3): diagonal curto que cumpra uma regra de `limpar_curvas` some antes dos pinos.
//!    Trecho a 0° ou 90° nunca some.
//! 3. Pinos. Cada canto guarda um ponto exato opcional e uma lista de retas de parede (uma por par
//!    canto/parede; um canto em quina fica na interseção). Traço aberto: a ponta com nó a até
//!    `encaixe` prende no nó; senão, parede a até `encaixe` (corpo) prende na reta do eixo, e a
//!    projeção no eixo vira o nó perto dela (até `encaixe`), se houver. Se a projeção cai numa ponta
//!    da parede, prende no nó dessa ponta (exceto se o trecho é quase paralelo à parede: menos de 5°).
//!    Canto a até `encaixe` de um nó prende no nó. Todo segmento (inclusive o primeiro e o último do
//!    aberto) a menos de 1° de uma parede, com as pontas no corpo dela e sobreposição de 100 mm ou
//!    mais, põe as duas pontas na reta do eixo; a direção só é dispensada se as duas pontas ficam
//!    sobre o eixo (0,001 mm).
//! 4. Ajuste por `linear::ajustar`: os cantos desenhados são o ponto de partida; linhas, nesta
//!    ordem: nós, retas, direções, e por último o alinhamento da ponta livre (D1: o último segmento
//!    termina na linha `d · x = d · q` de um nó `q` perto). Direção em conflito é ignorada, e o
//!    segmento fica com o ângulo natural (vai para `Retificado::ignorados`).
//! 5. Se uma ponta presa numa reta saiu da parede, o pino vira o nó da ponta mais próxima e o ajuste
//!    é refeito; no máximo 4 voltas.
//! 6. Se tudo é paralelo aos eixos X/Y: a coordenada fixada por nó ou por parede paralela ao eixo
//!    recebe o valor exato; as outras coordenadas iguais (1e-6) viram uma só e arredondam para 1 mm.
//!    Reta inclinada: a ponta fica exata sobre o eixo, sem arredondar.
//! 7. Recusas: menos de 2 cantos, mais de 200 cantos (antes de fundir), segmento com menos de 100 mm
//!    ou mais de 100 000 mm, segmento invertido, canto que andou demais, contorno fechado que se cruza.

use modelo::{Id, Parede, PontoPlanta, poligono_simples};

use crate::linear::{Linha, ajustar};
use crate::rede::{ParedeDaRede, Rede};
use crate::traco::Traco;

/// Desvio máximo, em graus, para um segmento virar múltiplo de 90° (senão vai para a diagonal).
const DESVIO_DO_EIXO_MAX: f64 = 27.0;
/// Comprimento mínimo e máximo de um trecho (mm).
const TRECHO_MINIMO: f64 = 100.0;
const TRECHO_MAXIMO: f64 = 100_000.0;
/// Tolerância das pontas presas e das direções, em mm (na linha normalizada).
const TOLERANCIA_DA_PONTA: f64 = 1e-6;
const TOLERANCIA_DA_DIRECAO: f64 = 1e-3;
/// Coordenadas a até isto uma da outra são "iguais" no arredondamento dos eixos.
const COORDENADA_IGUAL: f64 = 1e-6;
/// Cantos demais para retificar: a recusa vem antes de fundir e de ajustar.
pub const MAX_CANTOS: usize = 200;
/// Ponta presa a parede quase paralela (menos de 5°) prende no ponto projetado, não na reta.
const PARALELA_DA_PONTA_GRAUS: f64 = 5.0;
/// Segmento a menos de 1° de uma parede, com esta sobreposição (mm), põe as pontas na reta dela.
const PARALELA_DO_SEGMENTO_GRAUS: f64 = 1.0;
const SOBREPOSICAO_MINIMA: f64 = 100.0;
/// Folga, em graus, para a referência vir da dominante em vez da parede encostada.
const REFERENCIA_DA_DOMINANTE_GRAUS: f64 = 1.0;
/// Voltas de ajuste para trocar pino que saiu da parede.
const VOLTAS_DE_PINO: usize = 4;
const MSG_NAO_ENDIREITA: &str =
    "Não deu para endireitar esse traço sem mudar o desenho. Desenhe em partes menores.";

/// Segmento que não pôde seguir a direção escolhida (conflito com um ponto preso): o índice do
/// segmento (`i` liga `pontos[i]` a `pontos[i + 1]`, e no fechado o último liga ao primeiro) e o
/// desvio, em graus, entre o segmento final e a direção escolhida.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desvio {
    pub segmento: usize,
    pub graus: f64,
}

/// Resultado: os cantos já retificados, se o traço fecha, e os segmentos que ficaram fora do esquadro.
#[derive(Clone, Debug, PartialEq)]
pub struct Retificado {
    pub pontos: Vec<PontoPlanta>,
    pub fechado: bool,
    pub ignorados: Vec<Desvio>,
}

/// Reta do eixo de uma parede: `normal · x = alvo`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reta {
    parede: Id<Parede>,
    normal: (f64, f64),
    alvo: f64,
}

/// O que um pino da ponta ou de um canto pode ser: um ponto exato, ou uma reta de parede.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pino {
    /// Ponto exato: nó, ou projeção numa parede quase paralela.
    Ponto(PontoPlanta),
    /// Sobre a reta do eixo de uma parede.
    Reta(Reta),
}

/// Um canto guarda um ponto exato opcional e uma lista de retas de parede: uma por par canto/parede.
/// Um canto em quina (sobre duas paredes não paralelas) fica na interseção das duas retas.
#[derive(Clone, Debug, PartialEq)]
struct Canto {
    p: PontoPlanta,
    ponto: Option<PontoPlanta>,
    retas: Vec<Reta>,
}

impl Canto {
    fn novo(p: PontoPlanta) -> Self {
        Self {
            p,
            ponto: None,
            retas: Vec::new(),
        }
    }

    /// Pendura o pino: ponto exato tem prioridade sobre o que já estava; reta só entra uma vez por parede.
    fn pinar(&mut self, pino: Pino) {
        match pino {
            Pino::Ponto(q) => self.ponto = Some(q),
            Pino::Reta(r) => {
                if !self.retas.iter().any(|x| x.parede == r.parede) {
                    self.retas.push(r);
                }
            }
        }
    }

    fn preso(&self) -> bool {
        self.ponto.is_some() || !self.retas.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Segmento {
    /// Direção, em múltiplos de 45° relativos à referência (0 a 7).
    k: usize,
    /// Comprimento desenhado do trecho (depois das junções), para o aviso de encurtamento.
    comprimento: f64,
}

/// De onde veio cada linha do ajuste (para saber quais direções ficaram de fora).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Origem {
    Pino,
    Direcao(usize),
    Alinhamento,
}

fn vetor_do_k(theta: f64, k: usize) -> (f64, f64) {
    let a = theta + (k as f64) * std::f64::consts::FRAC_PI_4;
    (a.cos(), a.sin())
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

fn graus_de(v: (f64, f64)) -> f64 {
    v.1.atan2(v.0).to_degrees()
}

/// Diferença entre dois ângulos em graus, módulo 90° (0 a 45).
fn diferenca_90(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(90.0);
    d.min(90.0 - d)
}

/// Parede (da rede) cuja reta o segmento segue: a menos de 1° dela, com as pontas a até `encaixe`
/// do corpo dela (medidas só na normal) e sobreposição ao longo do eixo de 100 mm ou mais. A de
/// menor distância; empate: a de menor `Id` (a rede já vem em ordem de `Id`).
fn parede_do_segmento(
    rede: &Rede,
    a: PontoPlanta,
    b: PontoPlanta,
    d: (f64, f64),
    encaixe: f64,
) -> Option<&ParedeDaRede> {
    let limiar = PARALELA_DO_SEGMENTO_GRAUS.to_radians().sin();
    let mut melhor: Option<(f64, f64, &ParedeDaRede)> = None;
    for w in rede.paredes() {
        if cruz(d, w.direcao).abs() > limiar {
            continue;
        }
        let (lo, hi) = w.faixa_do_corpo();
        let normal = w.normal();
        // Distância da ponta à faixa do corpo SÓ NA NORMAL (zero dentro dela). Não entra o quanto a
        // ponta sai do comprimento da parede: um lado de 5000 que acompanha uma parede de 3000 tem uma
        // ponta 2000 além do fim, e mesmo assim é o mesmo alinhamento (A3). A cobertura ao longo do
        // eixo é conferida pela sobreposição abaixo.
        let fora = |p: PontoPlanta| {
            let rel = (p.x - w.inicio.x, p.y - w.inicio.y);
            let v = rel.0 * normal.0 + rel.1 * normal.1;
            (lo - v).max(v - hi).max(0.0)
        };
        let (fa, fb) = (fora(a), fora(b));
        if fa > encaixe || fb > encaixe {
            continue;
        }
        let sa = (a.x - w.inicio.x) * w.direcao.0 + (a.y - w.inicio.y) * w.direcao.1;
        let sb = (b.x - w.inicio.x) * w.direcao.0 + (b.y - w.inicio.y) * w.direcao.1;
        let sobreposicao = sa.max(sb).min(w.comprimento) - sa.min(sb).max(0.0);
        if sobreposicao < SOBREPOSICAO_MINIMA {
            continue;
        }
        // Menor distância ao corpo; empate: a menor soma das distâncias ao eixo; depois, o `Id`
        // (a rede já vem em ordem, e só troca com `<`).
        let dist = fa + fb;
        let eixo = ((a.x - w.inicio.x) * normal.0 + (a.y - w.inicio.y) * normal.1).abs()
            + ((b.x - w.inicio.x) * normal.0 + (b.y - w.inicio.y) * normal.1).abs();
        let melhor_e_esta = match melhor {
            None => true,
            Some((md, me, _)) => dist < md || (dist == md && eixo < me),
        };
        if melhor_e_esta {
            melhor = Some((dist, eixo, w));
        }
    }
    melhor.map(|(_, _, w)| w)
}

/// Pino de um canto sobre a reta do eixo de `w`. A projeção do canto no eixo decide: se há nó a até
/// `encaixe` da projeção, o pino é esse nó; senão, a reta.
fn pino_na_reta(proj: PontoPlanta, w: &ParedeDaRede, rede: &Rede, encaixe: f64) -> Pino {
    if let Some(i) = rede.no_perto(proj, encaixe) {
        return Pino::Ponto(rede.nos()[i].ponto);
    }
    let normal = w.normal();
    Pino::Reta(Reta {
        parede: w.id,
        normal,
        alvo: normal.0 * w.inicio.x + normal.1 * w.inicio.y,
    })
}

/// Pino de uma ponta de traço aberto. Nó a até `encaixe` primeiro; senão parede a até `encaixe`
/// (corpo). Projeção que cai numa ponta da parede prende no nó dela; parede quase paralela ao
/// segmento prende no ponto projetado; o resto prende na reta do eixo (com a regra do nó na projeção).
/// `outra` é a outra ponta do trecho: na ponta da parede com trecho quase paralelo, ela diz para que
/// lado o traço segue. Se segue para dentro da parede, não há pino (o alinhamento da parede cuida);
/// se se afasta, a ponta prende no nó dessa ponta da parede.
fn pino_da_ponta(
    p: PontoPlanta,
    outra: PontoPlanta,
    d_seg: (f64, f64),
    rede: &Rede,
    encaixe: f64,
) -> Option<Pino> {
    if let Some(i) = rede.no_perto(p, encaixe) {
        return Some(Pino::Ponto(rede.nos()[i].ponto));
    }
    let (id, s, proj) = rede.parede_perto(p, encaixe)?;
    let w = rede.parede(id)?;
    if s <= 0.0 || s >= w.comprimento {
        let fim = s >= w.comprimento;
        // Trecho quase paralelo à parede (menos de 5°): a ponta não prende no nó dela, senão um traço
        // que corre ao longo da parede é puxado para a ponta dela (§2: o lado novo fica onde foi desenhado).
        if cruz(d_seg, w.direcao).abs() < PARALELA_DA_PONTA_GRAUS.to_radians().sin() {
            let s_outra =
                (outra.x - w.inicio.x) * w.direcao.0 + (outra.y - w.inicio.y) * w.direcao.1;
            let para_dentro = if fim {
                s_outra < w.comprimento
            } else {
                s_outra > 0.0
            };
            if para_dentro {
                return None;
            }
        }
        // Projeção numa ponta da parede (ou trecho que se afasta dela): prende no nó dela.
        let no = rede.no_da_ponta(id, fim)?;
        return Some(Pino::Ponto(rede.nos()[no].ponto));
    }
    if cruz(d_seg, w.direcao).abs() < PARALELA_DA_PONTA_GRAUS.to_radians().sin() {
        return Some(Pino::Ponto(proj));
    }
    Some(pino_na_reta(proj, w, rede, encaixe))
}

/// Ângulo de referência, em radianos (ver a documentação do módulo).
fn referencia(traco: &Traco, rede: &Rede, encaixe: f64, direcao_padrao: (f64, f64)) -> f64 {
    let c = &traco.cantos;
    let encostou = |p: PontoPlanta| {
        rede.parede_perto(p, encaixe)
            .and_then(|(id, _, _)| rede.parede(id))
            .map(|w| w.direcao)
    };
    let dominante = rede.direcao_dominante();
    let direcao = encostou(c[0])
        .or_else(|| {
            if traco.fechado {
                None
            } else {
                encostou(c[c.len() - 1])
            }
        })
        .map(|d| match dominante {
            Some(dom)
                if diferenca_90(graus_de(d), graus_de(dom)) < REFERENCIA_DA_DOMINANTE_GRAUS =>
            {
                dom
            }
            _ => d,
        })
        .or(dominante)
        .unwrap_or(direcao_padrao);
    let (dx, dy) = if direcao.0.hypot(direcao.1) > 0.0 {
        direcao
    } else {
        (1.0, 0.0)
    };
    dy.atan2(dx)
}

/// Direção (0 a 7) mais próxima do segmento de `a` a `b`, relativa a `theta`.
fn direcao_do_segmento(a: PontoPlanta, b: PontoPlanta, theta: f64) -> usize {
    let angulo = (b.y - a.y).atan2(b.x - a.x);
    let rel = (angulo - theta).to_degrees();
    // Desvio para o eixo mais próximo (múltiplo de 90°).
    let eixo = (rel / 90.0).round() * 90.0;
    let k = if (rel - eixo).abs() <= DESVIO_DO_EIXO_MAX {
        (eixo / 45.0).round() as i64
    } else {
        // Diagonal mais próxima (múltiplo de 90° mais 45°).
        let diagonal = ((rel - 45.0) / 90.0).round() * 90.0 + 45.0;
        (diagonal / 45.0).round() as i64
    };
    k.rem_euclid(8) as usize
}

/// Junta segmentos seguidos de mesma direção e desfaz idas e voltas, até estabilizar.
fn fundir(canto: &mut Vec<Canto>, segs: &mut Vec<Segmento>, fechado: bool) {
    loop {
        let m = canto.len();
        let n = segs.len();
        if (fechado && m <= 3) || (!fechado && m <= 2) {
            return;
        }
        let pares = if fechado { n } else { n.saturating_sub(1) };
        let achado = (0..pares).find(|&t| {
            let u = (t + 1) % n;
            segs[t].k == segs[u].k || segs[u].k == (segs[t].k + 4) % 8
        });
        let Some(t) = achado else {
            return;
        };
        let u = (t + 1) % n;
        let r = (t + 1) % m;
        let depois = (r + 1) % m;
        let mesmo = segs[t].k == segs[u].k;
        let k = if mesmo || segs[t].comprimento >= segs[u].comprimento {
            segs[t].k
        } else {
            segs[u].k
        };
        let comprimento = distancia(canto[t].p, canto[depois].p);
        segs[t] = Segmento { k, comprimento };
        canto.remove(r);
        segs.remove(u);
    }
}

/// Arredonda para o mm as coordenadas agrupadas (1e-6). Grupo com valor fixo (nó, ou parede
/// paralela ao eixo) recebe o valor exato; grupo com ponta inclinada fica na média (sem arredondar).
fn arredondar_eixo(valores: &mut [f64], fixos: &[Option<f64>], inclinado: &[bool]) {
    let mut ordem: Vec<usize> = (0..valores.len()).collect();
    ordem.sort_by(|&a, &b| valores[a].total_cmp(&valores[b]));
    let mut inicio = 0;
    while inicio < ordem.len() {
        let mut fim = inicio + 1;
        while fim < ordem.len()
            && (valores[ordem[fim]] - valores[ordem[fim - 1]]).abs() <= COORDENADA_IGUAL
        {
            fim += 1;
        }
        let grupo = &ordem[inicio..fim];
        let media = grupo.iter().map(|&i| valores[i]).sum::<f64>() / grupo.len() as f64;
        let alvo = if let Some(v) = grupo.iter().find_map(|&i| fixos[i]) {
            v
        } else if grupo.iter().any(|&i| inclinado[i]) {
            media
        } else {
            media.round()
        };
        for &i in grupo {
            valores[i] = alvo;
        }
        inicio = fim;
    }
}

/// Monta as linhas do ajuste, nesta ordem: pinos de nó, pinos de reta, direções e alinhamento.
fn montar_linhas(
    cantos: &[Canto],
    com_direcao: &[bool],
    dirs: &[(f64, f64)],
    alinha: &[(usize, (f64, f64), f64)],
) -> (Vec<Linha>, Vec<Origem>) {
    let m = cantos.len();
    let dim = 2 * m;
    let mut linhas = Vec::new();
    let mut origens = Vec::new();
    for (i, c) in cantos.iter().enumerate() {
        if let Some(q) = c.ponto {
            for (eixo, alvo) in [(0usize, q.x), (1, q.y)] {
                let mut coef = vec![0.0; dim];
                coef[2 * i + eixo] = 1.0;
                linhas.push(Linha {
                    coef,
                    alvo,
                    tolerancia: TOLERANCIA_DA_PONTA,
                });
                origens.push(Origem::Pino);
            }
        }
    }
    // Retas: uma linha por par canto/parede (um canto com duas retas não paralelas fica na quina).
    for (i, c) in cantos.iter().enumerate() {
        for r in &c.retas {
            let mut coef = vec![0.0; dim];
            coef[2 * i] = r.normal.0;
            coef[2 * i + 1] = r.normal.1;
            linhas.push(Linha {
                coef,
                alvo: r.alvo,
                tolerancia: TOLERANCIA_DA_PONTA,
            });
            origens.push(Origem::Pino);
        }
    }
    for (t, &com) in com_direcao.iter().enumerate() {
        if !com {
            continue;
        }
        let (a, b) = (t, (t + 1) % m);
        let (dx, dy) = dirs[t];
        // Normal da direção: n · (b − a) = 0 é ficar na direção.
        let normal = (-dy, dx);
        let mut coef = vec![0.0; dim];
        coef[2 * b] += normal.0;
        coef[2 * b + 1] += normal.1;
        coef[2 * a] -= normal.0;
        coef[2 * a + 1] -= normal.1;
        linhas.push(Linha {
            coef,
            alvo: 0.0,
            tolerancia: TOLERANCIA_DA_DIRECAO,
        });
        origens.push(Origem::Direcao(t));
    }
    for &(i, d, alvo) in alinha {
        let mut coef = vec![0.0; dim];
        coef[2 * i] = d.0;
        coef[2 * i + 1] = d.1;
        linhas.push(Linha {
            coef,
            alvo,
            tolerancia: TOLERANCIA_DA_PONTA,
        });
        origens.push(Origem::Alinhamento);
    }
    (linhas, origens)
}

/// Pino de reta que saiu da parede (s < 0 ou s > comprimento) passa a ser o nó da ponta mais
/// próxima. Só vale para as pontas do traço aberto (`pontas`): um canto preso à reta de um segmento
/// do meio (B2) pode passar do fim da parede sem sair da reta, e trocá-lo pelo nó arrasta o segmento
/// inteiro. Devolve se algum mudou.
fn trocar_pinos_fora(
    cantos: &mut [Canto],
    x: &[f64],
    rede: &Rede,
    pontas: &[usize],
    do_segmento: &[(usize, Id<Parede>)],
) -> bool {
    let mut trocou = false;
    for (i, c) in cantos.iter_mut().enumerate() {
        if !pontas.contains(&i) {
            continue;
        }
        // Retas de paredes em que a ponta saiu do comprimento: a ponta vai para o nó dessa parede.
        // Reta que veio do segmento sobre a parede (`do_segmento`) não troca: o trecho que passa do
        // fim da parede é uma sobra a criar (A3), e trocar pelo nó apagaria a sobra.
        let mut saidas: Vec<(Id<Parede>, usize)> = Vec::new();
        for r in &c.retas {
            if do_segmento.contains(&(i, r.parede)) {
                continue;
            }
            let Some(w) = rede.parede(r.parede) else {
                continue;
            };
            let s =
                (x[2 * i] - w.inicio.x) * w.direcao.0 + (x[2 * i + 1] - w.inicio.y) * w.direcao.1;
            if (s < 0.0 || s > w.comprimento)
                && let Some(no) = rede.no_da_ponta(r.parede, s > w.comprimento)
            {
                saidas.push((r.parede, no));
            }
        }
        for (parede, no) in saidas {
            c.retas.retain(|r| r.parede != parede);
            c.ponto = Some(rede.nos()[no].ponto);
            trocou = true;
        }
    }
    trocou
}

/// Desvio, em graus, da direção do segmento final de `a` a `b` em relação à direção `d` (linhas,
/// então módulo 180° e sempre entre 0 e 90).
fn desvio_da_direcao(a: PontoPlanta, b: PontoPlanta, d: (f64, f64)) -> f64 {
    let angulo = (b.y - a.y).atan2(b.x - a.x);
    let alvo = d.1.atan2(d.0);
    let dif = (angulo - alvo).rem_euclid(std::f64::consts::PI);
    dif.min(std::f64::consts::PI - dif).to_degrees()
}

/// Tolerância, em mm, para as duas pontas do trecho estarem sobre o eixo de uma parede: só então a
/// direção do trecho deixa de ser restrição (§1).
const TOLERANCIA_DA_RETA_DA_DIRECAO: f64 = 0.001;

/// Distância, em mm, de um ponto ao eixo de uma parede (o módulo, sem sinal).
fn distancia_ao_eixo(w: &ParedeDaRede, p: PontoPlanta) -> f64 {
    let n = w.normal();
    ((p.x - w.inicio.x) * n.0 + (p.y - w.inicio.y) * n.1).abs()
}

/// O canto está sobre o eixo de `w`: se tem ponto exato, ele está a até 0,001 mm do eixo; senão, a
/// reta de `w` está entre os pinos do canto.
fn sobre_o_eixo(c: &Canto, w: &ParedeDaRede) -> bool {
    match c.ponto {
        Some(q) => distancia_ao_eixo(w, q) <= TOLERANCIA_DA_RETA_DA_DIRECAO,
        None => c.retas.iter().any(|r| r.parede == w.id),
    }
}

/// O que fazer com um trecho diagonal curto (§3 de `correcoes2-pr3`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Acao {
    /// Vizinhos perpendiculares: o trecho some e os dois cantos viram a quina `C`.
    Quina,
    /// Vizinhos de mesma direção: o trecho some e os dois cantos viram o ponto médio.
    Meio,
    /// Ganchinho na ponta do traço aberto. `no_fim`: é o último trecho. `toca`: a ponta livre
    /// encosta em nó ou parede (então some o canto vizinho; senão, some a ponta).
    Gancho { no_fim: bool, toca: bool },
}

/// Limites de §3, em mm.
struct Limites {
    curva: f64,
    gancho: f64,
    desvio: f64,
}

fn encosta_em_algo(rede: &Rede, p: PontoPlanta, encaixe: f64) -> bool {
    rede.no_perto(p, encaixe).is_some() || rede.parede_perto(p, encaixe).is_some()
}

/// O canto guardado (ver `Traco`) mais LONGE da ponta `ponta` que encosta em nó ou parede, se houver.
fn mais_longe_que_encosta(
    guardados: &[PontoPlanta],
    ponta: PontoPlanta,
    rede: &Rede,
    encaixe: f64,
) -> Option<PontoPlanta> {
    guardados
        .iter()
        .copied()
        .filter(|d| encosta_em_algo(rede, *d, encaixe))
        .max_by(|a, b| distancia(*a, ponta).total_cmp(&distancia(*b, ponta)))
}

/// A ação do trecho `t`, se ele é um diagonal curto que cumpre uma regra de §3. Trecho a 0° ou 90°
/// nunca some. Fechado exige 5 ou mais trechos.
#[allow(clippy::too_many_arguments)]
fn acao_da_curva(
    cantos: &[Canto],
    segs: &[Segmento],
    t: usize,
    fechado: bool,
    theta: f64,
    rede: &Rede,
    encaixe: f64,
    limites: &Limites,
) -> Option<Acao> {
    let (m, n) = (cantos.len(), segs.len());
    if segs[t].k.is_multiple_of(2) || (fechado && n < 5) {
        return None;
    }
    let l = segs[t].comprimento;
    if !fechado && (t == 0 || t == n - 1) {
        // Ganchinho: primeiro ou último trecho do traço aberto, com um vizinho.
        if n < 2 {
            return None;
        }
        let vizinho = if t == 0 { 1 } else { n - 2 };
        if l > limites.gancho || l > 0.25 * segs[vizinho].comprimento {
            return None;
        }
        let no_fim = t == n - 1;
        let livre = if no_fim { cantos[m - 1].p } else { cantos[0].p };
        return Some(Acao::Gancho {
            no_fim,
            toca: encosta_em_algo(rede, livre, encaixe),
        });
    }
    let (ip, inx) = if fechado {
        ((t + n - 1) % n, (t + 1) % n)
    } else {
        (t - 1, t + 1)
    };
    if l > limites.curva || l > 0.5 * segs[ip].comprimento.min(segs[inx].comprimento) {
        return None;
    }
    let (a, b) = (cantos[t].p, cantos[(t + 1) % m].p);
    let dir_t = vetor_do_k(theta, segs[t].k);
    // Chanfro que já existe como parede: fica.
    if parede_do_segmento(rede, a, b, dir_t, encaixe).is_some() {
        return None;
    }
    // Diferença entre os vizinhos: 2 ou 6 é perpendicular; 0 é mesma direção; 4 é oposto (não mexe).
    match (segs[inx].k + 8 - segs[ip].k) % 8 {
        2 | 6 => Some(Acao::Quina),
        0 => {
            let d = vetor_do_k(theta, segs[ip].k);
            let normal = (-d.1, d.0);
            (produto(normal, (b.x - a.x, b.y - a.y)).abs() <= limites.desvio).then_some(Acao::Meio)
        }
        _ => None,
    }
}

/// Ponto que substitui a ponta `p` de um ganchinho sem encosto, com `v` o canto vizinho e `a` o canto
/// seguinte (a reta é a de `a` a `v`). Devolve a projeção de `p` nessa reta e se ela fica além de `v`,
/// do lado oposto a `a` (gancho para a frente: o ponto novo mantém o comprimento). Se ela cai antes de
/// `v` (gancho para trás), quem fica é `v`. Sem comprimento na reta, `None`.
fn ponta_projetada(p: PontoPlanta, a: PontoPlanta, v: PontoPlanta) -> Option<(PontoPlanta, bool)> {
    let (dx, dy) = (v.x - a.x, v.y - a.y);
    let comp = dx.hypot(dy);
    if comp <= 0.0 || !comp.is_finite() {
        return None;
    }
    let d = (dx / comp, dy / comp);
    let tq = d.0 * (p.x - a.x) + d.1 * (p.y - a.y);
    let q = PontoPlanta::novo(a.x + d.0 * tq, a.y + d.1 * tq);
    Some((q, tq > comp))
}

/// Aplica a ação do trecho `t` e recalcula os comprimentos dos trechos. Em traço fechado, o trecho
/// vai para a posição 0 antes (a volta é a mesma).
fn aplicar_acao(
    cantos: &mut Vec<Canto>,
    segs: &mut Vec<Segmento>,
    t: usize,
    acao: Acao,
    fechado: bool,
    theta: f64,
) {
    if fechado {
        cantos.rotate_left(t);
        segs.rotate_left(t);
    }
    let t = if fechado { 0 } else { t };
    let (m, n) = (cantos.len(), segs.len());
    match acao {
        Acao::Quina => {
            let ip = if fechado { n - 1 } else { t - 1 };
            let d = vetor_do_k(theta, segs[ip].k);
            let (a, b) = (cantos[t].p, cantos[t + 1].p);
            let dot = produto(d, (b.x - a.x, b.y - a.y));
            cantos[t].p = PontoPlanta::novo(a.x + d.0 * dot, a.y + d.1 * dot);
            cantos.remove(t + 1);
            segs.remove(t);
        }
        Acao::Meio => {
            let (a, b) = (cantos[t].p, cantos[t + 1].p);
            cantos[t].p = PontoPlanta::novo((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            cantos.remove(t + 1);
            segs.remove(t);
        }
        Acao::Gancho { no_fim, toca } => {
            if !no_fim {
                // Começo: com encosto, some o canto vizinho (a ponta fica no nó). Sem encosto, a ponta P
                // e o vizinho V viram um ponto só, a projeção de P na reta de A a V (A2 de correcoes4).
                if toca {
                    cantos.remove(1);
                    segs.remove(0);
                } else {
                    match ponta_projetada(cantos[0].p, cantos[2].p, cantos[1].p) {
                        Some((q, true)) => {
                            cantos[0].p = q;
                            cantos.remove(1);
                        }
                        _ => {
                            cantos.remove(0);
                        }
                    }
                    segs.remove(0);
                }
            } else if toca {
                cantos.remove(m - 2);
                segs.remove(n - 1);
            } else {
                match ponta_projetada(cantos[m - 1].p, cantos[m - 3].p, cantos[m - 2].p) {
                    Some((q, true)) => {
                        cantos[m - 2].p = q;
                        cantos.remove(m - 1);
                    }
                    _ => {
                        cantos.remove(m - 1);
                    }
                }
                segs.remove(n - 1);
            }
        }
    }
    for t in 0..segs.len() {
        let u = (t + 1) % cantos.len();
        segs[t].comprimento = distancia(cantos[t].p, cantos[u].p);
    }
}

/// Canto arredondado e ganchinho (§3). A caneta não faz canto vivo: a curva vira trechinhos
/// diagonais. Enquanto algum diagonal curto cumprir uma regra, o mais curto (empate: menor índice)
/// some, os cantos se juntam, e `fundir` roda de novo. Cada passo tira um trecho: termina.
fn limpar_curvas(
    cantos: &mut Vec<Canto>,
    segs: &mut Vec<Segmento>,
    fechado: bool,
    theta: f64,
    rede: &Rede,
    encaixe: f64,
    tolerancia: f64,
) {
    let limites = Limites {
        curva: 250f64.max(6.0 * tolerancia),
        gancho: 150f64.max(3.0 * tolerancia),
        desvio: 100f64.max(3.0 * tolerancia),
    };
    loop {
        let mut escolhido: Option<(f64, usize, Acao)> = None;
        for t in 0..segs.len() {
            if let Some(acao) =
                acao_da_curva(cantos, segs, t, fechado, theta, rede, encaixe, &limites)
            {
                let l = segs[t].comprimento;
                if escolhido.is_none_or(|(ml, _, _)| l < ml) {
                    escolhido = Some((l, t, acao));
                }
            }
        }
        let Some((_, t, acao)) = escolhido else {
            return;
        };
        aplicar_acao(cantos, segs, t, acao, fechado, theta);
        fundir(cantos, segs, fechado);
    }
}

/// Retifica o traço contra a rede das paredes do nível. Ver a documentação do módulo.
pub fn retificar(
    traco: &Traco,
    rede: &Rede,
    encaixe: f64,
    tolerancia: f64,
    direcao_padrao: (f64, f64),
) -> Result<Retificado, String> {
    if !encaixe.is_finite() || encaixe < 0.0 {
        return Err("A distância de encaixe é inválida.".into());
    }
    if !tolerancia.is_finite() || tolerancia <= 0.0 {
        return Err("A tolerância do traço precisa ser maior que zero.".into());
    }
    if traco.cantos.len() < 2 {
        return Err("O traço tem menos de 2 cantos: desenhe um traço maior.".into());
    }
    if traco.cantos.len() > MAX_CANTOS {
        return Err("O traço tem cantos demais. Desenhe com menos detalhe.".into());
    }
    if traco.cantos.iter().any(|p| !p.e_finito()) {
        return Err("O traço tem uma coordenada inválida.".into());
    }
    let fechado = traco.fechado && traco.cantos.len() >= 3;
    let m0 = traco.cantos.len();

    // Referência, segmentos e junções.
    let theta = referencia(traco, rede, encaixe, direcao_padrao);
    let nseg0 = if fechado { m0 } else { m0 - 1 };
    let mut segs: Vec<Segmento> = (0..nseg0)
        .map(|i| {
            let (a, b) = (traco.cantos[i], traco.cantos[(i + 1) % m0]);
            Segmento {
                k: direcao_do_segmento(a, b, theta),
                comprimento: distancia(a, b),
            }
        })
        .collect();
    let mut cantos: Vec<Canto> = traco.cantos.iter().map(|&p| Canto::novo(p)).collect();
    fundir(&mut cantos, &mut segs, fechado);
    // §3: canto arredondado e ganchinho, antes dos pinos. O limite de "canto andou demais" é medido
    // depois desta limpeza.
    limpar_curvas(
        &mut cantos,
        &mut segs,
        fechado,
        theta,
        rede,
        encaixe,
        tolerancia,
    );
    // Ganchinho de menos de 100 mm: `cantos` junta o canto verdadeiro com a ponta e guarda, por ponta, os
    // cantos vizinhos a menos de 100 mm (ver `Traco`). Se a ponta não encosta em nada, ela passa a ser o
    // canto guardado mais longe dela que encosta num nó ou parede. Vale antes dos pinos e das distâncias.
    if !fechado {
        let ultimo = cantos.len() - 1;
        if !encosta_em_algo(rede, cantos[0].p, encaixe)
            && let Some(d) =
                mais_longe_que_encosta(&traco.descartado_inicio, cantos[0].p, rede, encaixe)
        {
            cantos[0].p = d;
        }
        if !encosta_em_algo(rede, cantos[ultimo].p, encaixe)
            && let Some(d) =
                mais_longe_que_encosta(&traco.descartado_fim, cantos[ultimo].p, rede, encaixe)
        {
            cantos[ultimo].p = d;
        }
    }
    let m = cantos.len();
    let n = segs.len();
    let dirs: Vec<(f64, f64)> = segs.iter().map(|s| vetor_do_k(theta, s.k)).collect();
    let distancias_desenhadas: Vec<f64> = (0..n)
        .map(|t| distancia(cantos[t].p, cantos[(t + 1) % m].p))
        .collect();

    // 3. Pinos. Pontas do traço aberto primeiro.
    if !fechado {
        if let Some(p) = pino_da_ponta(cantos[0].p, cantos[1].p, dirs[0], rede, encaixe) {
            cantos[0].pinar(p);
        }
        if let Some(p) = pino_da_ponta(cantos[m - 1].p, cantos[m - 2].p, dirs[n - 1], rede, encaixe)
        {
            cantos[m - 1].pinar(p);
        }
    }
    for (i, c) in cantos.iter_mut().enumerate() {
        if !fechado && (i == 0 || i == m - 1) {
            continue;
        }
        if c.ponto.is_none()
            && let Some(j) = rede.no_perto(c.p, encaixe)
        {
            c.ponto = Some(rede.nos()[j].ponto);
        }
    }
    // Segmento sobre a parede (§1): as duas pontas vão para a reta do eixo (ou para o nó que cai na
    // projeção). A direção só é dispensada se as duas pontas ficam sobre o eixo.
    let mut com_direcao = vec![true; n];
    // Retas que este passo pôs nos cantos (canto, parede): ficam fora da troca de pino que sai da parede.
    let mut do_segmento: Vec<(usize, Id<Parede>)> = Vec::new();
    for t in 0..n {
        let (a, b) = (t, (t + 1) % m);
        let Some(w) = parede_do_segmento(rede, cantos[a].p, cantos[b].p, dirs[t], encaixe) else {
            continue;
        };
        let normal = w.normal();
        let reta = Reta {
            parede: w.id,
            normal,
            alvo: normal.0 * w.inicio.x + normal.1 * w.inicio.y,
        };
        for c in [a, b] {
            let ja_tinha = cantos[c].retas.iter().any(|r| r.parede == w.id);
            if cantos[c].ponto.is_some() {
                cantos[c].pinar(Pino::Reta(reta));
            } else {
                let s = (cantos[c].p.x - w.inicio.x) * w.direcao.0
                    + (cantos[c].p.y - w.inicio.y) * w.direcao.1;
                cantos[c].pinar(pino_na_reta(w.ponto_em(s), w, rede, encaixe));
            }
            if !ja_tinha && cantos[c].retas.iter().any(|r| r.parede == w.id) {
                do_segmento.push((c, w.id));
            }
        }
        com_direcao[t] = !(sobre_o_eixo(&cantos[a], w) && sobre_o_eixo(&cantos[b], w));
    }

    // 4. Alinhamento da ponta livre (D1): a ponta sem pino, com o trecho dela, termina na linha
    // `d · x = d · q` de um nó `q` perto. Vale para o começo e para o fim do traço aberto.
    let mut alinha: Vec<(usize, (f64, f64), f64)> = Vec::new();
    if !fechado {
        for (i, t) in [(0usize, 0usize), (m - 1, n - 1)] {
            if cantos[i].preso() {
                continue;
            }
            let d = dirs[t];
            let p = cantos[i].p;
            let mut melhor: Option<(f64, f64)> = None;
            for no in rede.nos() {
                let dif = (d.0 * (p.x - no.ponto.x) + d.1 * (p.y - no.ponto.y)).abs();
                if dif <= encaixe && melhor.is_none_or(|(md, _)| dif < md) {
                    melhor = Some((dif, d.0 * no.ponto.x + d.1 * no.ponto.y));
                }
            }
            if let Some((_, alvo)) = melhor {
                alinha.push((i, d, alvo));
            }
        }
    }

    // 5. Ajuste, com trocas de pino que saíram da parede (até 4 voltas).
    let x0: Vec<f64> = cantos.iter().flat_map(|c| [c.p.x, c.p.y]).collect();
    let pontas_abertas: Vec<usize> = if fechado { Vec::new() } else { vec![0, m - 1] };
    let mut voltas = 0;
    let (aj, origens) = loop {
        let (linhas, origens) = montar_linhas(&cantos, &com_direcao, &dirs, &alinha);
        let aj = ajustar(&x0, &linhas);
        if voltas >= VOLTAS_DE_PINO
            || !trocar_pinos_fora(&mut cantos, &aj.x, rede, &pontas_abertas, &do_segmento)
        {
            break (aj, origens);
        }
        voltas += 1;
    };
    let mut pontos: Vec<PontoPlanta> =
        aj.x.as_chunks::<2>()
            .0
            .iter()
            .map(|c| PontoPlanta::novo(c[0], c[1]))
            .collect();
    // O ajuste já cumpre as retas (a quina fica na interseção): só o ponto exato é gravado exato.
    for (i, c) in cantos.iter().enumerate() {
        if let Some(q) = c.ponto {
            pontos[i] = q;
        }
    }

    // 6. Eixos X/Y (S3).
    let alinhado = dirs
        .iter()
        .all(|&(dx, dy)| dx.abs() < 1e-9 || dy.abs() < 1e-9);
    if alinhado {
        let mut fixo_x: Vec<Option<f64>> = vec![None; m];
        let mut fixo_y: Vec<Option<f64>> = vec![None; m];
        let mut inclinado = vec![false; m];
        for (i, c) in cantos.iter().enumerate() {
            if let Some(q) = c.ponto {
                fixo_x[i] = Some(q.x);
                fixo_y[i] = Some(q.y);
            }
            for r in &c.retas {
                if r.normal.1.abs() < 1e-9 {
                    // Parede vertical: o x é o da parede.
                    fixo_x[i].get_or_insert(r.alvo / r.normal.0);
                } else if r.normal.0.abs() < 1e-9 {
                    // Parede horizontal: o y é o da parede.
                    fixo_y[i].get_or_insert(r.alvo / r.normal.1);
                } else {
                    inclinado[i] = true;
                }
            }
        }
        let mut xs: Vec<f64> = pontos.iter().map(|p| p.x).collect();
        let mut ys: Vec<f64> = pontos.iter().map(|p| p.y).collect();
        arredondar_eixo(&mut xs, &fixo_x, &inclinado);
        arredondar_eixo(&mut ys, &fixo_y, &inclinado);
        pontos = xs
            .into_iter()
            .zip(ys)
            .map(|(x, y)| PontoPlanta::novo(x, y))
            .collect();
    }

    // 7. Recusas.
    if pontos.iter().any(|p| !p.e_finito()) {
        return Err("A retificação deu uma coordenada inválida. Refaça o traço.".into());
    }
    for t in 0..n {
        let (a, b) = (t, (t + 1) % m);
        let comp = distancia(pontos[a], pontos[b]);
        if comp > TRECHO_MAXIMO {
            return Err("Um trecho do traço ficou com mais de 100 m. Refaça o traço menor.".into());
        }
        if comp < TRECHO_MINIMO {
            return Err("Traço curto demais: a parede precisa ter pelo menos 100 mm.".into());
        }
        let novo = (pontos[b].x - pontos[a].x, pontos[b].y - pontos[a].y);
        let desenhado = (cantos[b].p.x - cantos[a].p.x, cantos[b].p.y - cantos[a].p.y);
        if produto(novo, desenhado) <= 0.0 {
            return Err(MSG_NAO_ENDIREITA.into());
        }
    }
    for i in 0..m {
        let andou = distancia(pontos[i], cantos[i].p);
        let mut vizinhos: Vec<f64> = Vec::new();
        if fechado {
            vizinhos.push(distancias_desenhadas[(i + n - 1) % n]);
            vizinhos.push(distancias_desenhadas[i % n]);
        } else {
            if i > 0 {
                vizinhos.push(distancias_desenhadas[i - 1]);
            }
            if i < n {
                vizinhos.push(distancias_desenhadas[i]);
            }
        }
        let maior = vizinhos.into_iter().fold(0.0, f64::max);
        if andou > (3.0 * encaixe).max(0.6 * maior) {
            return Err(MSG_NAO_ENDIREITA.into());
        }
    }
    if fechado && poligono_simples(&pontos).is_err() {
        return Err("O contorno desenhado se cruza sozinho. Refaça o traço sem cruzar.".into());
    }

    let mut ignorados = Vec::new();
    for c in &aj.conflitos {
        if let Some(Origem::Direcao(t)) = origens.get(c.linha).copied() {
            let (a, b) = (t, (t + 1) % m);
            ignorados.push(Desvio {
                segmento: t,
                graus: desvio_da_direcao(pontos[a], pontos[b], dirs[t]),
            });
        }
    }
    Ok(Retificado {
        pontos,
        fechado,
        ignorados,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::rede::ParedeDaRede;
    use modelo::{Ambiente, LadoReferencia};

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn traco(cantos: &[PontoPlanta], fechado: bool) -> Traco {
        Traco {
            cantos: cantos.to_vec(),
            fechado,
            descartado_inicio: Vec::new(),
            descartado_fim: Vec::new(),
        }
    }

    fn parede_de(n: u128, a: PontoPlanta, b: PontoPlanta) -> ParedeDaRede {
        let comprimento = (b.x - a.x).hypot(b.y - a.y);
        ParedeDaRede {
            id: Id::<Parede>::de_uuid(modelo::Uuid::from_u128(n)),
            ambiente: Id::<Ambiente>::de_uuid(modelo::Uuid::from_u128(999)),
            inicio: a,
            fim: b,
            comprimento,
            direcao: ((b.x - a.x) / comprimento, (b.y - a.y) / comprimento),
            espessura: 150.0,
            lado: LadoReferencia::Centro,
        }
    }

    /// Tremor de semente fixa, em mm, de no máximo 2 mm.
    fn tremores(n: usize) -> Vec<(f64, f64)> {
        let mut semente: u64 = 7;
        let mut prox = move || {
            semente = semente
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            ((semente >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 4.0
        };
        (0..n).map(|_| (prox(), prox())).collect()
    }

    fn iguais_ou_alinhados(p: PontoPlanta, q: PontoPlanta) -> bool {
        p.x == q.x || p.y == q.y
    }

    fn ret(t: &Traco, rede: &Rede, encaixe: f64) -> Result<Retificado, String> {
        retificar(t, rede, encaixe, 5.0, (1.0, 0.0))
    }

    #[test]
    fn retangulo_com_tremor_sai_com_angulos_retos_exatos() {
        let base = [
            pt(0.0, 0.0),
            pt(4000.0, 0.0),
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
        ];
        let tr = tremores(4);
        let cantos: Vec<PontoPlanta> = base
            .iter()
            .zip(&tr)
            .map(|(p, (dx, dy))| pt(p.x + dx, p.y + dy))
            .collect();
        let r = ret(&traco(&cantos, true), &Rede::default(), 15.0).unwrap();
        assert!(r.fechado);
        assert_eq!(r.pontos.len(), 4);
        for i in 0..4 {
            assert!(
                iguais_ou_alinhados(r.pontos[i], r.pontos[(i + 1) % 4]),
                "aresta {i} não é reta: {:?}",
                r.pontos
            );
        }
        assert_eq!(r.pontos[1].x.fract(), 0.0);
        assert_eq!(r.pontos[2].y.fract(), 0.0);
        assert!((r.pontos[1].x - 4000.0).abs() <= 1.0);
        assert!((r.pontos[2].y - 3000.0).abs() <= 1.0);
    }

    #[test]
    fn ponta_presa_num_no_fica_exata_e_o_resto_se_ajusta() {
        // Parede existente de (0,0) a (4000,0); o traço começa a 3 mm do nó (4000, 0).
        let rede = Rede::montar(vec![parede_de(1, pt(0.0, 0.0), pt(4000.0, 0.0))]);
        let cantos = [pt(4003.0, 2.0), pt(4010.0, 2500.0)];
        let r = ret(&traco(&cantos, false), &rede, 5.0).unwrap();
        assert_eq!(r.pontos[0], pt(4000.0, 0.0), "presa exatamente no nó");
        assert!(!r.fechado);
    }

    #[test]
    fn ponta_presa_sobre_eixo_fica_na_reta_do_eixo() {
        let rede = Rede::montar(vec![parede_de(1, pt(0.0, 0.0), pt(4000.0, 0.0))]);
        let cantos = [pt(1500.0, 3.0), pt(1500.0, 2500.0)];
        let r = ret(&traco(&cantos, false), &rede, 5.0).unwrap();
        assert!(
            r.pontos[0].y.abs() <= 1e-6,
            "sobre o eixo: {:?}",
            r.pontos[0]
        );
        assert!((r.pontos[0].x - 1500.0).abs() < 1e-6);
    }

    #[test]
    fn ponta_a_100_mm_do_no_sai_vertical_do_no() {
        // Parede (0,0)-(4000,0). O traço começa a 100 mm do nó (4000, 0): com encaixe de 100,5 mm
        // a ponta prende no nó, e o traço sai dele na vertical.
        let rede = Rede::montar(vec![parede_de(1, pt(0.0, 0.0), pt(4000.0, 0.0))]);
        let r = ret(
            &traco(&[pt(3900.0, 5.0), pt(4300.0, 2700.0)], false),
            &rede,
            100.5,
        )
        .unwrap();
        assert_eq!(r.pontos[0], pt(4000.0, 0.0), "sai do nó");
        assert_eq!(r.pontos[1].x, 4000.0, "vertical: {:?}", r.pontos);
    }

    #[test]
    fn ponta_presa_que_sai_da_parede_troca_para_o_no() {
        // A parede A (0,0)-(4000,0) e a B (4050,2000)-(4050,2500). O traço começa sobre A, perto do
        // fim dela, e termina no nó de B. Como o trecho é vertical, o começo teria de ir para x = 4050,
        // fora de A: o pino vira o nó (4000,0), e o trecho fica inclinado para o nó de B.
        let rede = Rede::montar(vec![
            parede_de(1, pt(0.0, 0.0), pt(4000.0, 0.0)),
            parede_de(2, pt(4050.0, 2000.0), pt(4050.0, 2500.0)),
        ]);
        let r = ret(
            &traco(&[pt(3990.0, 20.0), pt(4060.0, 2000.0)], false),
            &rede,
            15.0,
        )
        .unwrap();
        assert_eq!(r.pontos[0], pt(4000.0, 0.0), "saiu da parede, prende no nó");
        assert_eq!(r.pontos[1], pt(4050.0, 2000.0), "nó de B");
        assert!(
            r.ignorados.iter().any(|d| d.segmento == 0 && d.graus > 1.0),
            "a vertical ficou sem direção: {:?}",
            r.ignorados
        );
    }

    #[test]
    fn ponta_livre_alinha_com_no_existente_e_fecha_o_retangulo() {
        // Parede vertical (0,0)-(0,3000): o nó (0,0). O traço desenha três lados de um retângulo e
        // termina perto da vertical do primeiro canto: o último lado cai exatamente em x = 0.
        let rede = Rede::montar(vec![parede_de(1, pt(0.0, 0.0), pt(0.0, 3000.0))]);
        let r = ret(
            &traco(
                &[
                    pt(3.0, -4.0),
                    pt(4000.0, 2.0),
                    pt(4000.0, 3000.0),
                    pt(6.0, 3010.0),
                ],
                false,
            ),
            &rede,
            10.0,
        )
        .unwrap();
        assert_eq!(r.pontos[0], pt(0.0, 0.0));
        assert_eq!(r.pontos[3].x, 0.0, "{:?}", r.pontos);
        assert_eq!(r.pontos[3].y, 3000.0);
    }

    #[test]
    fn ponta_livre_do_comeco_alinha_com_no_existente() {
        // Parede vertical (0,0)-(0,1000): nós em x = 0. O traço começa a 40 mm do nó, fora do corpo e
        // do encaixe (50 mm): a ponta livre vai para x = 0, com a direção do primeiro trecho (horizontal).
        let rede = Rede::montar(vec![parede_de(1, pt(0.0, 0.0), pt(0.0, 1000.0))]);
        let r = ret(
            &traco(&[pt(40.0, 2000.0), pt(2000.0, 2003.0)], false),
            &rede,
            50.0,
        )
        .unwrap();
        assert_eq!(
            r.pontos[0].x, 0.0,
            "começo alinha com x do nó: {:?}",
            r.pontos
        );
        assert_eq!(
            r.pontos[0].y, r.pontos[1].y,
            "trecho horizontal: {:?}",
            r.pontos
        );
    }

    #[test]
    fn divisoria_entre_duas_paredes_sai_com_coordenada_inteira() {
        // Duas paredes horizontais (y = 0 e y = 3000). A divisória desenhada em x = 2500,37 prende
        // nas duas: x vira 2500 (1 mm), y fica exato sobre as paredes.
        let rede = Rede::montar(vec![
            parede_de(1, pt(0.0, 0.0), pt(5000.0, 0.0)),
            parede_de(2, pt(0.0, 3000.0), pt(5000.0, 3000.0)),
        ]);
        let r = ret(
            &traco(&[pt(2500.37, -5.0), pt(2500.37, 3005.0)], false),
            &rede,
            15.0,
        )
        .unwrap();
        assert_eq!(r.pontos[0], pt(2500.0, 0.0));
        assert_eq!(r.pontos[1], pt(2500.0, 3000.0));
    }

    #[test]
    fn ponta_presa_em_parede_inclinada_fica_exata_sem_arredondar() {
        // Parede a 30°: a ponta sobre o eixo não é arredondada.
        let a = 30.0f64.to_radians();
        let ponto = |u: f64, v: f64| pt(u * a.cos() - v * a.sin(), u * a.sin() + v * a.cos());
        let rede = Rede::montar(vec![parede_de(1, ponto(0.0, 0.0), ponto(4000.0, 0.0))]);
        let r = ret(
            &traco(&[ponto(1500.3, 4.0), ponto(1500.3, 2500.0)], false),
            &rede,
            15.0,
        )
        .unwrap();
        let w = &rede.paredes()[0];
        let s =
            (r.pontos[0].x - w.inicio.x) * w.direcao.0 + (r.pontos[0].y - w.inicio.y) * w.direcao.1;
        let d = (r.pontos[0].x - w.inicio.x) * w.normal().0
            + (r.pontos[0].y - w.inicio.y) * w.normal().1;
        assert!(d.abs() < 1e-9, "fora do eixo: {d}");
        assert!((s - 1500.0).abs() < 10.0);
        assert!(
            r.pontos[0].x.fract() != 0.0,
            "arredondou: {:?}",
            r.pontos[0]
        );
    }

    #[test]
    fn diagonal_de_45_graus_fica_diagonal() {
        let cantos = [pt(0.0, 0.0), pt(2000.0, 2000.0)];
        let r = ret(&traco(&cantos, false), &Rede::default(), 10.0).unwrap();
        assert!((r.pontos[1].x - 2000.0).abs() < 1e-6);
        assert!((r.pontos[1].y - 2000.0).abs() < 1e-6);
    }

    #[test]
    fn idas_e_voltas_somem_o_canto_da_ponta() {
        // Vai 2 m para a direita, volta 1 m (um espigão de ida e volta), e segue para cima.
        let cantos = [
            pt(0.0, 0.0),
            pt(2000.0, 0.0),
            pt(1000.0, 0.0),
            pt(1000.0, 2000.0),
        ];
        let r = ret(&traco(&cantos, false), &Rede::default(), 10.0).unwrap();
        assert_eq!(r.pontos.len(), 3, "{:?}", r.pontos);
    }

    #[test]
    fn mesma_direcao_seguida_vira_um_trecho() {
        let cantos = [
            pt(0.0, 0.0),
            pt(1000.0, 0.0),
            pt(2000.0, 1.0),
            pt(3000.0, 0.0),
        ];
        let r = ret(&traco(&cantos, false), &Rede::default(), 10.0).unwrap();
        assert_eq!(r.pontos.len(), 2);
    }

    #[test]
    fn casa_girada_30_graus_usa_a_parede_como_referencia() {
        let a = (30.0f64).to_radians();
        let ponto = |u: f64, v: f64| pt(u * a.cos() - v * a.sin(), u * a.sin() + v * a.cos());
        let rede = Rede::montar(vec![parede_de(1, ponto(0.0, 0.0), ponto(4000.0, 0.0))]);
        // Retângulo girado de 30 graus, desenhado a 1 mm do eixo da parede no começo.
        let cantos = [
            ponto(1.0, 1.0),
            ponto(3000.0, 1.0),
            ponto(3000.0, 2000.0),
            ponto(1.0, 2000.0),
        ];
        let r = ret(&traco(&cantos, true), &rede, 5.0).unwrap();
        let d = (r.pontos[1].y - r.pontos[0].y).atan2(r.pontos[1].x - r.pontos[0].x);
        assert!(
            (d.to_degrees() - 30.0).abs() < 0.01,
            "ângulo {}",
            d.to_degrees()
        );
    }

    #[test]
    fn referencia_dominante_vence_quando_a_encostada_esta_a_menos_de_1_grau() {
        // Encostada: parede a 0,5° (a menos de 1° da dominante). Dominante: a parede de 0° é a mais
        // comprida. A referência é a dominante, então o traço sai exatamente na horizontal.
        let a = 0.5f64.to_radians();
        let pa = |u: f64| pt(u * a.cos(), u * a.sin());
        let rede = Rede::montar(vec![
            parede_de(1, pa(0.0), pa(2000.0)),
            parede_de(2, pt(0.0, 3000.0), pt(9000.0, 3000.0)),
        ]);
        // A ponta final fica a 300 mm do eixo da parede de 0,5° (fora do corpo de 75 mm e do encaixe),
        // para o trecho não ser pego pela reta dela (§1): o teste fica só com a escolha da referência.
        let inicio = pa(1000.0);
        let r = ret(
            &traco(&[inicio, pt(inicio.x + 2000.0, inicio.y + 300.0)], false),
            &rede,
            15.0,
        )
        .unwrap();
        let d = (r.pontos[1].y - r.pontos[0].y).atan2(r.pontos[1].x - r.pontos[0].x);
        assert!(d.to_degrees().abs() < 0.01, "ângulo {}", d.to_degrees());
    }

    #[test]
    fn referencia_encostada_a_mais_de_1_grau_nao_troca_pela_dominante() {
        // Encostada a 5°: fora da folga de 1° da dominante (0°), então a referência é a da parede.
        let a5 = 5.0f64.to_radians();
        let p5 = |u: f64| pt(u * a5.cos(), u * a5.sin());
        let rede = Rede::montar(vec![
            parede_de(1, p5(0.0), p5(2000.0)),
            parede_de(2, pt(0.0, 3000.0), pt(4000.0, 3000.0)),
        ]);
        let inicio = p5(1000.0);
        let r = ret(
            &traco(&[inicio, pt(inicio.x + 2000.0, inicio.y + 2.0)], false),
            &rede,
            15.0,
        )
        .unwrap();
        let d = (r.pontos[1].y - r.pontos[0].y).atan2(r.pontos[1].x - r.pontos[0].x);
        assert!(
            (d.to_degrees() - 5.0).abs() < 0.01,
            "ângulo {}",
            d.to_degrees()
        );
    }

    #[test]
    fn recusa_menos_de_dois_cantos() {
        let e = ret(&traco(&[pt(0.0, 0.0)], false), &Rede::default(), 5.0);
        assert!(e.is_err());
    }

    #[test]
    fn recusa_mais_de_200_cantos_antes_de_ajustar() {
        let cantos: Vec<PontoPlanta> = (0..201)
            .map(|i| pt(i as f64 * 500.0, (i % 2) as f64 * 900.0))
            .collect();
        let e = ret(&traco(&cantos, false), &Rede::default(), 5.0).unwrap_err();
        assert_eq!(e, "O traço tem cantos demais. Desenhe com menos detalhe.");
    }

    #[test]
    fn recusa_trecho_curto_sempre() {
        let e = ret(
            &traco(&[pt(0.0, 0.0), pt(60.0, 0.0)], false),
            &Rede::default(),
            5.0,
        )
        .unwrap_err();
        assert_eq!(
            e,
            "Traço curto demais: a parede precisa ter pelo menos 100 mm."
        );
    }

    #[test]
    fn recusa_trecho_que_encurta_abaixo_de_100_mm() {
        // Duas paredes com nós em (1000, 0) e (1060, 0). O traço vai de (1000, 0) a (1080, 0), 80 mm,
        // e com o encaixe de 60 mm as pontas se prendem nos nós: o trecho encolheria para 60 mm.
        let rede = Rede::montar(vec![
            parede_de(1, pt(1000.0, 0.0), pt(1000.0, -400.0)),
            parede_de(2, pt(1060.0, 0.0), pt(1060.0, 400.0)),
        ]);
        let cantos = [pt(1000.0, 0.0), pt(1080.0, 0.0)];
        let r = ret(&traco(&cantos, false), &rede, 60.0);
        assert!(r.is_err(), "{r:?}");
        // Sem as pontas presas (encaixe zero), o mesmo traço de 80 mm não passa do mínimo.
        assert!(ret(&traco(&cantos, false), &rede, 0.0).is_err());
    }

    #[test]
    fn recusa_contorno_que_se_cruza() {
        // Oito deitado: as arestas se cruzam.
        let cantos = [
            pt(0.0, 0.0),
            pt(3000.0, 3000.0),
            pt(3000.0, 0.0),
            pt(0.0, 3000.0),
        ];
        let r = ret(&traco(&cantos, true), &Rede::default(), 5.0);
        assert!(r.is_err());
    }

    #[test]
    fn recusa_coordenada_nao_finita_e_encaixe_invalido() {
        let r = ret(
            &traco(&[pt(0.0, 0.0), pt(f64::NAN, 1.0)], false),
            &Rede::default(),
            5.0,
        );
        assert!(r.is_err());
        let r2 = retificar(
            &traco(&[pt(0.0, 0.0), pt(1000.0, 0.0)], false),
            &Rede::default(),
            f64::NAN,
            5.0,
            (1.0, 0.0),
        );
        assert!(r2.is_err());
    }

    #[test]
    fn ganchinho_sem_encosto_para_a_frente_mantem_o_comprimento() {
        // Ganchinho diagonal (P a 60 x 80 de V, ~53° do eixo) sem encosto. P(40, 80) cai além de V(100, 0),
        // do lado oposto a A(3000, 0): a projeção de P na reta de A a V é (40, 0), e ela troca P e V.
        let (q, frente) = ponta_projetada(pt(40.0, 80.0), pt(3000.0, 0.0), pt(100.0, 0.0)).unwrap();
        assert!(frente);
        assert!((q.x - 40.0).abs() < 1e-9 && q.y.abs() < 1e-9, "{q:?}");
        // No traço inteiro, a parede começa em x = 40 (comprimento 2960, não 2900 de V a A).
        let r = ret(
            &traco(
                &[
                    pt(40.0, 80.0),
                    pt(100.0, 0.0),
                    pt(3000.0, 0.0),
                    pt(3000.0, 3000.0),
                ],
                false,
            ),
            &Rede::default(),
            15.0,
        )
        .unwrap();
        assert_eq!(r.pontos.len(), 3, "{:?}", r.pontos);
        assert!((r.pontos[0].x - 40.0).abs() <= 1.0, "{:?}", r.pontos);
    }

    #[test]
    fn ganchinho_sem_encosto_para_tras_fica_o_canto_vizinho() {
        // P(160, 80) cai entre V(100, 0) e A(3000, 0): gancho para trás, fica V.
        let (q, frente) =
            ponta_projetada(pt(160.0, 80.0), pt(3000.0, 0.0), pt(100.0, 0.0)).unwrap();
        assert!(!frente);
        assert!((q.x - 160.0).abs() < 1e-9 && q.y.abs() < 1e-9, "{q:?}");
        // No traço inteiro, a parede começa em V (x = 100).
        let r = ret(
            &traco(
                &[
                    pt(160.0, 80.0),
                    pt(100.0, 0.0),
                    pt(3000.0, 0.0),
                    pt(3000.0, 3000.0),
                ],
                false,
            ),
            &Rede::default(),
            15.0,
        )
        .unwrap();
        assert_eq!(r.pontos.len(), 3, "{:?}", r.pontos);
        assert!((r.pontos[0].x - 100.0).abs() <= 1.0, "{:?}", r.pontos);
    }

    #[test]
    fn ganchinho_sem_comprimento_na_reta_nao_projeta() {
        assert!(ponta_projetada(pt(1.0, 1.0), pt(5.0, 5.0), pt(5.0, 5.0)).is_none());
    }
}
