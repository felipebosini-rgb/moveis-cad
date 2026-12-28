//! O encaixe do móvel no canto das paredes (F2b-2, §3.1 e §3.2). Função **pura**, sem `Projeto`:
//! quem chama põe as paredes do ambiente e a caixa das chapas do móvel em números, e aqui se acha
//! o canto, a posição do móvel encostado nele e os avisos. A sessão ([`crate::Sessao`]) só junta
//! os dados e grava o resultado.
//!
//! # Convenção
//!
//! Cada parede tem o eixo do início ao fim, a direção unitária `d` e a normal à esquerda
//! `n = (-d.y, d.x)`. O lado de referência diz onde fica a espessura em relação ao eixo, em
//! offsets ao longo de `n`: `Esquerdo` `[-e, 0]`, `Centro` `[-e/2, e/2]`, `Direito` `[0, e]`.
//!
//! Num canto, `u` é a direção da parede **a partir do canto** e `n` é a normal **para dentro**: o
//! lado da parede que fica no ângulo de 90° entre as duas (o cômodo), não o de 270°.
//!
//! # Móvel no canto
//!
//! No móvel, X é a largura, Y a profundidade (frente em Y mínimo, fundo em Y máximo) e Z sobe.
//! Na atribuição em que a parede `F` é "do fundo", a frente do móvel (`-Y`) aponta para a normal
//! para dentro de `F`, e X completa o sistema destro (X × Y = Z). O lado que encosta na outra
//! parede (`S`, "do lado") é `xmin` quando `u` de `F` é `+X` do móvel; senão `xmax`.
//!
//! # Ordem
//!
//! A lista vem com o encaixe em que o móvel já está primeiro, e depois em ordem de distância do centro
//! do móvel ao ponto do canto. Os dois encaixes de um mesmo canto (o fundo numa parede ou na outra)
//! têm o mesmo ponto, então o desempate não pode ser a ordem das paredes no projeto: ela sai dos ids,
//! que mudam de um projeto para outro. A chave, na ordem:
//!
//! 0. o deslocamento até o encaixe. Só conta com o giro igual a zero, e até a metade da menor medida da
//!    caixa (no L e no U, da caixa inteira): um móvel já encaixado, ou que saiu só alguns milímetros,
//!    fica no próprio canto. Num cômodo tão raso que o encaixe da parede para onde o fundo já aponta
//!    caia dentro desse limite, ele vem primeiro, mesmo com outra parede mais perto do centro;
//! 1. a distância do centro ao ponto do canto;
//! 2. o fundo já está nesta parede: 0 se o giro é 0 e a aresta de trás do móvel está a no máximo metade
//!    da profundidade da caixa da face da parede; 1 senão;
//! 3. a distância do centro à parede do fundo (a parede mais perto do móvel, medida pelo centro);
//! 4. o giro (menos giro primeiro, para a parede para onde o móvel já aponta);
//! 5. o lado do encosto (`XMin` antes de `XMax`);
//! 6. e 7. o ponto do canto, em x e em y;
//! 8. a posição fixa do encaixe (`Encaixe::ordem`), só para a ordem ser total.
//!
//! # Avisos
//!
//! Cada encaixe avisa, sem impedir: o trecho mais comprido que a parede em que encosta; a asa que não
//! encosta na oposta; "atravessa uma parede", quando um trecho cruza uma parede que não é a do fundo,
//! a do lado, nem uma que já deu aviso de comprimento ou de falta (para um defeito não sair duas
//! vezes); e as portas e janelas que o trecho cobre.
//!
//! Limites conhecidos: um ambiente sem parede própria usa as paredes do projeto inteiro, inclusive as
//! de outro pavimento; e o arremate na ponta livre do trecho que para (o B do L) não entra na conta,
//! porque o arremate só existe no lado do encosto e no lado de fora, em X.

use modelo::{Abertura, Id, Lado, LadoReferencia, Parede, TipoAbertura, Transformacao};

use crate::encaixe_ao_lado::atravessa_parede;

/// Distância, em mm, até a qual duas pontas de eixo são o mesmo ponto.
pub const TOLERANCIA_DE_PONTA_MM: f64 = 1.0;
/// Quanto o ângulo entre as duas paredes pode fugir de 90°, em graus.
pub const TOLERANCIA_DE_ANGULO_GRAUS: f64 = 0.5;
/// Folga, em mm, que os avisos de medida toleram antes de falar.
pub(crate) const TOLERANCIA_DE_AVISO_MM: f64 = 0.5;

type P = [f64; 2];

/// A caixa das chapas do móvel em planta, no sistema do móvel (`x` = largura, `y` = profundidade),
/// e os trechos com a faixa das chapas de cada um.
#[derive(Clone, Debug, PartialEq)]
pub struct CaixaDoMovel {
    /// `(xmin, xmax)` da união das chapas, em mm.
    pub x: (f64, f64),
    /// `(ymin, ymax)` da união das chapas, em mm.
    pub y: (f64, f64),
    /// Cada trecho, na ordem da receita.
    pub trechos: Vec<TrechoDoMovel>,
    /// Num L, a virada do canto: `Esquerda` só encosta em `xmin`, `Direita` só em `xmax`. Reto e
    /// U: `None` (encostam nos dois lados).
    pub virada_do_l: Option<Lado>,
    /// `(zmin, zmax)` da união das chapas, no sistema do móvel, em mm (a base e o topo). Com a
    /// altura da posição, dá a faixa de altura que o móvel ocupa (para as aberturas).
    pub z: (f64, f64),
    /// `(esquerda, direita)`: a folga, em mm, que o arremate lateral deixa entre a face de fora
    /// do móvel (contando o tamponamento) e a parede do lado. Só vale no lado que encosta na
    /// parede (`xmin` ou `xmax`); a parede do fundo não muda. Zero onde não há arremate efetivo.
    pub folga_lateral: (f64, f64),
}

/// Um trecho no sistema do móvel: a letra (`"A"`), a faixa das chapas dele em X e em Y, e se ele
/// **para** no canto (encosta na parede do lado) ou **passa** (corre ao longo da parede do fundo).
/// No L, o trecho que para tem a profundidade em X e a largura em Y, afastado do que passa pela
/// profundidade mais a régua; no U, as asas são assim e a que não encosta fica do outro lado.
#[derive(Clone, Debug, PartialEq)]
pub struct TrechoDoMovel {
    pub letra: String,
    /// `(xmin, xmax)` das chapas do trecho, em mm.
    pub x: (f64, f64),
    /// `(ymin, ymax)` das chapas do trecho, em mm.
    pub y: (f64, f64),
    pub para_no_canto: bool,
}

/// Lado do móvel que encosta na parede do lado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadoDoMovel {
    XMin,
    XMax,
}

/// Um encaixe possível: o móvel numa atribuição de canto, com a posição e os avisos.
#[derive(Clone, Debug, PartialEq)]
pub struct Encaixe {
    /// Índice do canto na lista de [`cantos_de_parede`].
    pub canto: usize,
    pub parede_do_fundo: Id<Parede>,
    pub parede_do_lado: Id<Parede>,
    pub lado: LadoDoMovel,
    /// O ponto do canto (interseção das faces de dentro das duas paredes).
    pub ponto: P,
    /// A posição nova do móvel (`Movel::posicao`): rotação só em Z, translação com a altura de
    /// antes.
    pub posicao: Transformacao,
    /// Distância, em mm, do centro atual do móvel (em planta) ao ponto do canto.
    pub distancia: f64,
    /// A posição fixa do encaixe na volta pelos cantos (`canto × 2 + lado do fundo`). Não depende
    /// de onde o móvel está, então "Próximo canto" percorre a lista inteira sempre na mesma ordem.
    pub ordem: usize,
    /// Avisos que não impedem o encaixe (trecho mais comprido que a parede em que encosta, asa que
    /// não encosta na parede oposta, trecho que cobre uma porta ou uma janela da parede).
    pub avisos: Vec<String>,
}

/// Um lado de canto: a parede, a direção dela a partir do canto (`u`) e a normal para dentro (`n`).
#[derive(Clone, Debug, PartialEq)]
pub struct LadoDoCanto {
    pub parede: Id<Parede>,
    /// A posição da parede na lista que deu o canto (a ordem do projeto).
    pub ordem: usize,
    pub u: P,
    pub n: P,
    /// O comprimento do eixo da parede, em mm.
    pub comprimento: f64,
}

/// Um canto de parede: o ponto (as faces de dentro se cruzam aqui) e as duas paredes.
#[derive(Clone, Debug, PartialEq)]
pub struct CantoDeParede {
    pub ponto: P,
    pub lados: [LadoDoCanto; 2],
}

/// Eixo de uma parede no plano: início, fim, direção, normal à esquerda, comprimento e faces
/// (offsets ao longo da normal à esquerda).
pub(crate) struct Eixo {
    pub(crate) inicio: P,
    pub(crate) fim: P,
    pub(crate) d: P,
    pub(crate) n: P,
    pub(crate) comprimento: f64,
    pub(crate) faces: [f64; 2],
}

pub(crate) fn eixo(p: &Parede) -> Option<Eixo> {
    let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
    let c = (dx * dx + dy * dy).sqrt();
    if !c.is_finite() || c <= 1e-9 {
        return None;
    }
    let d = [dx / c, dy / c];
    let e = p.espessura;
    let faces = match p.lado_referencia {
        LadoReferencia::Centro => [-e / 2.0, e / 2.0],
        LadoReferencia::Esquerdo => [-e, 0.0],
        LadoReferencia::Direito => [0.0, e],
    };
    Some(Eixo {
        inicio: [p.inicio.x, p.inicio.y],
        fim: [p.fim.x, p.fim.y],
        d,
        n: [-d[1], d[0]],
        comprimento: c,
        faces,
    })
}

pub(crate) fn produto(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub(crate) fn distancia(a: P, b: P) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Quanto o produto escalar de duas direções unitárias pode valer e ainda ser "perpendicular".
pub(crate) fn limite_de_perpendicular() -> f64 {
    TOLERANCIA_DE_ANGULO_GRAUS.to_radians().sin()
}

/// Os cantos de 90° entre as paredes: duas paredes com uma ponta de eixo em comum (a
/// [`TOLERANCIA_DE_PONTA_MM`]) e um ângulo reto (a [`TOLERANCIA_DE_ANGULO_GRAUS`]). A ordem é a
/// dos pares `(i, j)` com `i < j` na lista de paredes.
pub fn cantos_de_parede(paredes: &[(Id<Parede>, &Parede)]) -> Vec<CantoDeParede> {
    let eixos: Vec<Option<Eixo>> = paredes.iter().map(|(_, p)| eixo(p)).collect();
    let mut saida = Vec::new();
    for i in 0..paredes.len() {
        for j in i + 1..paredes.len() {
            let (Some(a), Some(b)) = (&eixos[i], &eixos[j]) else {
                continue;
            };
            let Some((ka, kb)) = ponta_comum(a, b) else {
                continue;
            };
            // A partir do canto: a ponta do início segue `d`; a do fim, `-d`.
            let u_a = if ka == 0 { a.d } else { [-a.d[0], -a.d[1]] };
            let u_b = if kb == 0 { b.d } else { [-b.d[0], -b.d[1]] };
            if produto(u_a, u_b).abs() > limite_de_perpendicular() {
                continue;
            }
            let (sinal_a, face_a) = lado_de_dentro(a, u_b);
            let (sinal_b, face_b) = lado_de_dentro(b, u_a);
            saida.push(CantoDeParede {
                ponto: intersecao(a, face_a, b, face_b),
                lados: [
                    LadoDoCanto {
                        parede: paredes[i].0,
                        ordem: i,
                        u: u_a,
                        n: [sinal_a * a.n[0], sinal_a * a.n[1]],
                        comprimento: a.comprimento,
                    },
                    LadoDoCanto {
                        parede: paredes[j].0,
                        ordem: j,
                        u: u_b,
                        n: [sinal_b * b.n[0], sinal_b * b.n[1]],
                        comprimento: b.comprimento,
                    },
                ],
            });
        }
    }
    saida
}

/// As pontas (0 = início, 1 = fim) de `a` e `b` que coincidem, se houver.
fn ponta_comum(a: &Eixo, b: &Eixo) -> Option<(usize, usize)> {
    for (ka, pa) in [a.inicio, a.fim].into_iter().enumerate() {
        for (kb, pb) in [b.inicio, b.fim].into_iter().enumerate() {
            if distancia(pa, pb) <= TOLERANCIA_DE_PONTA_MM {
                return Some((ka, kb));
            }
        }
    }
    None
}

/// O sinal da normal (+1 ou -1) que aponta para o lado da parede onde está `outra` (o cômodo), e
/// a face de dentro: o offset, ao longo da normal à esquerda, que fica desse lado.
fn lado_de_dentro(parede: &Eixo, direcao_da_outra: P) -> (f64, f64) {
    if produto(parede.n, direcao_da_outra) >= 0.0 {
        (1.0, parede.faces[1])
    } else {
        (-1.0, parede.faces[0])
    }
}

/// O cruzamento das duas faces de dentro: `n_a · p = α` e `n_b · p = β`, pela regra de Cramer.
/// Exato mesmo que as normais não sejam perfeitamente perpendiculares.
fn intersecao(a: &Eixo, face_a: f64, b: &Eixo, face_b: f64) -> P {
    let alfa = produto(a.n, a.inicio) + face_a;
    let beta = produto(b.n, b.inicio) + face_b;
    let det = a.n[0] * b.n[1] - a.n[1] * b.n[0];
    [
        (alfa * b.n[1] - beta * a.n[1]) / det,
        (a.n[0] * beta - b.n[0] * alfa) / det,
    ]
}

/// Todos os encaixes possíveis do móvel nos cantos de `paredes`: primeiro o em que o móvel já está,
/// depois em ordem de distância do centro atual do móvel ao ponto do canto. Os empates seguem a chave
/// de [`ChaveDeOrdem`] (ver `# Ordem` no topo do módulo): nenhum critério depende da ordem das paredes
/// na lista.
///
/// `posicao_atual` é a posição do móvel agora: o centro de planta sai dela, e a altura (Z) do
/// encaixe é a dela.
pub fn encaixes_no_canto(
    paredes: &[(Id<Parede>, &Parede)],
    caixa: &CaixaDoMovel,
    posicao_atual: &Transformacao,
) -> Vec<Encaixe> {
    encaixes_no_canto_com_aberturas(paredes, &[], caixa, posicao_atual)
}

/// Como [`encaixes_no_canto`], com as aberturas (portas e janelas) das paredes: um trecho que cobre
/// uma porta, ou uma janela com o peitoril abaixo do topo do móvel, na parede em que encosta, gera
/// um aviso no encaixe (sem impedi-lo).
pub fn encaixes_no_canto_com_aberturas(
    paredes: &[(Id<Parede>, &Parede)],
    aberturas: &[&Abertura],
    caixa: &CaixaDoMovel,
    posicao_atual: &Transformacao,
) -> Vec<Encaixe> {
    let eixos: Vec<Option<Eixo>> = paredes.iter().map(|(_, p)| eixo(p)).collect();
    let meio = posicao_atual.aplicar([
        (caixa.x.0 + caixa.x.1) / 2.0,
        (caixa.y.0 + caixa.y.1) / 2.0,
        0.0,
    ]);
    let centro = [meio[0], meio[1]];
    // A direção do fundo do móvel hoje (o Y dele no mundo): o giro de cada encaixe é medido contra ela.
    let fundo_atual = [posicao_atual.rotacao[0][1], posicao_atual.rotacao[1][1]];
    let mut saida: Vec<(ChaveDeOrdem, Encaixe)> = Vec::new();
    let cantos = cantos_de_parede(paredes);
    for (indice, canto) in cantos.iter().enumerate() {
        for fundo in 0..2 {
            let do_fundo = &canto.lados[fundo];
            let do_lado = &canto.lados[1 - fundo];
            // Eixos do móvel no mundo: Y aponta contra a normal do fundo (para fora da sala); X
            // fecha o sistema destro com Z.
            let yw = [-do_fundo.n[0], -do_fundo.n[1]];
            let xw = [yw[1], -yw[0]];
            let lado = if produto(xw, do_fundo.u) > 0.0 {
                LadoDoMovel::XMin
            } else {
                LadoDoMovel::XMax
            };
            let so_este = match caixa.virada_do_l {
                Some(Lado::Esquerda) => Some(LadoDoMovel::XMin),
                Some(Lado::Direita) => Some(LadoDoMovel::XMax),
                None => None,
            };
            if so_este.is_some_and(|s| s != lado) {
                continue;
            }
            // O canto da caixa (lado do encosto, ymax, o fundo) vai ao ponto do canto.
            // A folga do arremate afasta o móvel da parede do lado (o canto da caixa vai para
            // dentro da folga, no sentido do móvel).
            let xl = match lado {
                LadoDoMovel::XMin => caixa.x.0 - caixa.folga_lateral.0,
                LadoDoMovel::XMax => caixa.x.1 + caixa.folga_lateral.1,
            };
            let yl = caixa.y.1;
            let rx = xw[0] * xl + yw[0] * yl;
            let ry = xw[1] * xl + yw[1] * yl;
            let posicao = Transformacao {
                translacao: [
                    canto.ponto[0] - rx,
                    canto.ponto[1] - ry,
                    posicao_atual.translacao[2],
                ],
                rotacao: [[xw[0], yw[0], 0.0], [xw[1], yw[1], 0.0], [0.0, 0.0, 1.0]],
            };
            let distancia_ao_centro = distancia(centro, canto.ponto);
            let ordem = indice * 2 + fundo;
            let giro = micro(1.0 - produto(fundo_atual, yw));
            let chave: ChaveDeOrdem = (
                deslocamento_do_encaixe(posicao_atual, &posicao, caixa, giro),
                micro(distancia_ao_centro),
                fundo_ja_nesta_parede(posicao_atual, &posicao, caixa, giro),
                micro(distancia_ao_segmento(
                    centro,
                    canto.ponto,
                    do_fundo.u,
                    do_fundo.comprimento,
                )),
                giro,
                match lado {
                    LadoDoMovel::XMin => 0,
                    LadoDoMovel::XMax => 1,
                },
                micro(canto.ponto[0]),
                micro(canto.ponto[1]),
                ordem,
            );
            let vizinhanca = Vizinhanca {
                paredes,
                eixos: &eixos,
                cantos: &cantos,
                aberturas,
            };
            let avisos = avisos_do_encaixe(&vizinhanca, caixa, canto, fundo, lado, &posicao);
            saida.push((
                chave,
                Encaixe {
                    canto: indice,
                    parede_do_fundo: do_fundo.parede,
                    parede_do_lado: do_lado.parede,
                    lado,
                    ponto: canto.ponto,
                    posicao,
                    distancia: distancia_ao_centro,
                    ordem,
                    avisos,
                },
            ));
        }
    }
    saida.sort_by_key(|(chave, _)| *chave);
    saida.into_iter().map(|(_, e)| e).collect()
}

/// A chave de ordenação da lista de encaixes, comparada campo a campo, em inteiros (milionésimos de mm
/// para as medidas):
///
/// 0. o deslocamento do móvel até o encaixe (ver [`deslocamento_do_encaixe`]): só conta quando o móvel
///    já tem a rotação do encaixe e está a no máximo metade da menor medida da caixa. Assim, o móvel já
///    encaixado é o primeiro, e o que saiu alguns milímetros volta ao mesmo canto, com o mesmo fundo;
/// 1. distância do centro ao ponto do canto;
/// 2. o fundo já está nesta parede (ver [`fundo_ja_nesta_parede`]): 0 ou 1. Sem ele, a distância do
///    centro decidiria a parede de um móvel que já está encostado, e ele giraria;
/// 3. distância do centro à parede do fundo, até o comprimento dela. É do centro, e não do meio do
///    fundo: o móvel recém-inserido, em (0, 0), tem de ir à parede de baixo (280 mm do centro), e não à
///    da esquerda (400 mm);
/// 4. giro (`1 − produto(fundo_atual, yw)`, menos giro primeiro);
/// 5. lado do encosto (`XMin` = 0, `XMax` = 1);
/// 6. e 7. o ponto do canto, em x e em y;
/// 8. a posição fixa do encaixe (`Encaixe::ordem`), só para a ordem ser total.
type ChaveDeOrdem = (i64, i64, i64, i64, i64, u8, i64, i64, usize);

/// Um valor em mm, em inteiros de um milionésimo de mm: a comparação não sofre com o ruído do ponto
/// flutuante.
fn micro(mm: f64) -> i64 {
    (mm * 1e6).round() as i64
}

/// O campo 0 da chave, em milionésimos de mm: o deslocamento do móvel até o encaixe, quando o móvel já
/// tem a rotação do encaixe (`giro`, o campo 4, é 0) e o encaixe está a no máximo metade da menor
/// medida da caixa. Senão, `i64::MAX`. Assim, o móvel já encaixado é o primeiro, e o que saiu alguns
/// milímetros volta ao mesmo canto, com o mesmo fundo.
fn deslocamento_do_encaixe(
    atual: &Transformacao,
    encaixe: &Transformacao,
    movel: &CaixaDoMovel,
    giro: i64,
) -> i64 {
    if giro != 0 {
        return i64::MAX;
    }
    let menor = (movel.x.1 - movel.x.0).min(movel.y.1 - movel.y.0);
    let d = distancia(
        [atual.translacao[0], atual.translacao[1]],
        [encaixe.translacao[0], encaixe.translacao[1]],
    );
    if micro(d) <= micro(menor / 2.0) {
        micro(d)
    } else {
        i64::MAX
    }
}

/// O campo 2 da chave, 0 ou 1: 0 se o móvel já tem o giro do encaixe (o campo 4 é 0) e a aresta de
/// trás dele está a no máximo metade da profundidade da caixa da face da parede, ou seja, o fundo já
/// está nesta parede. Senão, 1. A distância é medida em milionésimos de mm, como o resto da chave.
fn fundo_ja_nesta_parede(
    atual: &Transformacao,
    encaixe: &Transformacao,
    movel: &CaixaDoMovel,
    giro: i64,
) -> i64 {
    if giro != 0 {
        return 1;
    }
    let yw = [encaixe.rotacao[0][1], encaixe.rotacao[1][1]];
    let diferenca = produto(
        [
            atual.translacao[0] - encaixe.translacao[0],
            atual.translacao[1] - encaixe.translacao[1],
        ],
        yw,
    );
    if micro(diferenca.abs()) <= micro((movel.y.1 - movel.y.0) / 2.0) {
        0
    } else {
        1
    }
}

/// A distância, em mm, do ponto `p` ao segmento que sai de `a` na direção unitária `u`, com
/// `comprimento`: a projeção de `p` fica limitada a `[0, comprimento]`.
fn distancia_ao_segmento(p: P, a: P, u: P, comprimento: f64) -> f64 {
    let s = produto([p[0] - a[0], p[1] - a[1]], u).clamp(0.0, comprimento);
    distancia(p, [a[0] + u[0] * s, a[1] + u[1] * s])
}

/// O que o encaixe enxerga do ambiente: as paredes com os eixos e os cantos já achados, e as
/// aberturas (portas e janelas) das paredes.
pub(crate) struct Vizinhanca<'a> {
    pub(crate) paredes: &'a [(Id<Parede>, &'a Parede)],
    pub(crate) eixos: &'a [Option<Eixo>],
    pub(crate) cantos: &'a [CantoDeParede],
    pub(crate) aberturas: &'a [&'a Abertura],
}

/// Os avisos de um encaixe (sem impedi-lo). Cada trecho é conferido contra a parede em que ele
/// **encosta**, pelo comprimento a partir do canto até a ponta dele, contra o comprimento útil da
/// parede (até o outro canto dela, faces de dentro):
///
/// - o trecho que passa corre ao longo da parede do fundo (medido em X);
/// - o que para encosta na parede do lado (medido em Y, a partir do canto);
/// - no U, a asa do outro lado não encosta no canto: confere-se contra a parede oposta, e a folga
///   entre ela e a asa também sai como aviso.
///
/// Depois delas, uma vez só, "atravessa uma parede" se algum trecho cruza uma parede que não está
/// nas exclusões (ver [`atravessa_parede`]). Por último, o trecho que cobre uma porta, ou uma janela
/// com o peitoril abaixo do topo do móvel, na parede em que encosta (ver [`avisos_das_aberturas`]).
fn avisos_do_encaixe(
    v: &Vizinhanca<'_>,
    caixa: &CaixaDoMovel,
    canto: &CantoDeParede,
    fundo: usize,
    lado: LadoDoMovel,
    posicao: &Transformacao,
) -> Vec<String> {
    let mut avisos = Vec::new();
    let oposta = if caixa.trechos.len() == 3 {
        asa_da_oposta(v.paredes, v.eixos, caixa, canto, fundo)
    } else {
        None
    };
    let encostes = encostes_do_encaixe(caixa, lado, canto, fundo, oposta);
    // Paredes que "atravessa uma parede" não conta: a do fundo e a do lado (já encostam), as que
    // formam canto com a parede de um trecho que deu "é mais comprido", e a oposta, se a asa falta.
    let mut excluidas = vec![canto.lados[fundo].parede, canto.lados[1 - fundo].parede];
    for (t, comprimento, parede) in &encostes {
        let util = comprimento_util(*parede, v.paredes, v.eixos, v.cantos);
        if *comprimento > util + TOLERANCIA_DE_AVISO_MM {
            avisos.push(format!(
                "trecho {} ({} mm) é mais comprido que a parede em que encosta ({} mm)",
                t.letra,
                arredondado(*comprimento),
                arredondado(util)
            ));
            excluidas.extend(paredes_que_formam_canto_com(v.cantos, *parede));
        }
    }
    if let Some((sobra, parede)) = oposta {
        let frase = if sobra >= 0.0 {
            format!("sobra de {} mm", arredondado(sobra))
        } else {
            format!("falta de {} mm", arredondado(-sobra))
        };
        if sobra.abs() > TOLERANCIA_DE_AVISO_MM {
            avisos.push(format!("a outra asa não encosta na parede oposta: {frase}"));
        }
        if sobra < -TOLERANCIA_DE_AVISO_MM {
            excluidas.push(parede);
        }
    }
    // Atravessa: algum trecho (a faixa dele, com o arremate de fora se chega à ponta do móvel) cruza
    // uma parede da lista que não está excluída, acima da base do móvel.
    let base = posicao.translacao[2] + caixa.z.0;
    let atravessa = caixa.trechos.iter().any(|t| {
        let x = faixa_x_com_arremate_de_fora(t, caixa, lado);
        atravessa_parede(v, x, t.y, posicao, base, &excluidas)
    });
    if atravessa {
        avisos.push("atravessa uma parede".to_string());
    }
    avisos.extend(avisos_das_aberturas(v, caixa, &encostes, posicao));
    avisos
}

/// A faixa de X de um trecho que entra no aviso "atravessa uma parede": a dele, com a folga do
/// arremate de fora quando ele chega à ponta do móvel do lado oposto ao encosto (`XMin` soma
/// `folga_lateral.1` no `xmax`; `XMax` subtrai `folga_lateral.0` no `xmin`).
fn faixa_x_com_arremate_de_fora(
    t: &TrechoDoMovel,
    caixa: &CaixaDoMovel,
    lado: LadoDoMovel,
) -> (f64, f64) {
    match lado {
        LadoDoMovel::XMin if (t.x.1 - caixa.x.1).abs() <= TOLERANCIA_DE_PONTA_MM => {
            (t.x.0, t.x.1 + caixa.folga_lateral.1)
        }
        LadoDoMovel::XMax if (t.x.0 - caixa.x.0).abs() <= TOLERANCIA_DE_PONTA_MM => {
            (t.x.0 - caixa.folga_lateral.0, t.x.1)
        }
        _ => t.x,
    }
}

/// As paredes que formam canto com `parede` (a outra ponta de cada canto em que ela está).
fn paredes_que_formam_canto_com(cantos: &[CantoDeParede], parede: Id<Parede>) -> Vec<Id<Parede>> {
    let mut saida = Vec::new();
    for canto in cantos
        .iter()
        .filter(|c| c.lados.iter().any(|l| l.parede == parede))
    {
        saida.extend(
            canto
                .lados
                .iter()
                .map(|l| l.parede)
                .filter(|p| *p != parede),
        );
    }
    saida
}

/// Cada trecho com a parede em que ele encosta e o comprimento dele contra ela. O trecho que passa
/// encosta na parede do fundo; o que para, na do lado se chega a ela, senão na oposta (a asa do U).
fn encostes_do_encaixe<'c>(
    caixa: &'c CaixaDoMovel,
    lado: LadoDoMovel,
    canto: &CantoDeParede,
    fundo: usize,
    oposta: Option<(f64, Id<Parede>)>,
) -> Vec<(&'c TrechoDoMovel, f64, Id<Parede>)> {
    let do_fundo = &canto.lados[fundo];
    let do_lado = &canto.lados[1 - fundo];
    let mut saida = Vec::new();
    for t in &caixa.trechos {
        let (comprimento, parede) = if !t.para_no_canto {
            // A ponta conta a largura do trecho mais a folga do lado que encosta na parede.
            let ponta = match lado {
                LadoDoMovel::XMin => t.x.1 - caixa.x.0 + caixa.folga_lateral.0,
                LadoDoMovel::XMax => caixa.x.1 + caixa.folga_lateral.1 - t.x.0,
            };
            (ponta, Some(do_fundo.parede))
        } else if toca_a_parede_do_lado(t, caixa, lado) {
            (caixa.y.1 - t.y.0, Some(do_lado.parede))
        } else {
            (caixa.y.1 - t.y.0, oposta.map(|(_, parede)| parede))
        };
        if let Some(parede) = parede {
            saida.push((t, comprimento, parede));
        }
    }
    saida
}

/// Os avisos das aberturas: um trecho que cobre uma porta, ou uma janela com o peitoril abaixo do
/// topo do móvel, na parede em que ele encosta. Cobre quando a faixa do trecho na parede (ao longo
/// do eixo) e a da abertura se cruzam, e a altura do móvel e a da abertura também. Vão sem folha
/// não entra. Só avisa; o encaixe não é impedido.
pub(crate) fn avisos_das_aberturas(
    v: &Vizinhanca<'_>,
    caixa: &CaixaDoMovel,
    encostes: &[(&TrechoDoMovel, f64, Id<Parede>)],
    posicao: &Transformacao,
) -> Vec<String> {
    let base = posicao.translacao[2] + caixa.z.0;
    let topo = posicao.translacao[2] + caixa.z.1;
    let mut avisos = Vec::new();
    for (t, _, parede) in encostes {
        let Some(indice) = v.paredes.iter().position(|(id, _)| id == parede) else {
            continue;
        };
        let Some(e) = v.eixos[indice].as_ref() else {
            continue;
        };
        let (lo, hi) = faixa_do_trecho_na_parede(t, posicao, e);
        for ab in v.aberturas.iter().filter(|a| a.parede == *parede) {
            if ab.tipo == TipoAbertura::Vao {
                continue;
            }
            let (a0, a1) = (ab.posicao, ab.posicao + ab.largura);
            let cruza_em_x = hi.min(a1) - lo.max(a0) > TOLERANCIA_DE_AVISO_MM;
            let cruza_em_z =
                topo.min(ab.peitoril + ab.altura) - base.max(ab.peitoril) > TOLERANCIA_DE_AVISO_MM;
            if !(cruza_em_x && cruza_em_z) {
                continue;
            }
            let onde = format!(
                "da parede de {} a {}",
                ponto_em_mm(e.inicio),
                ponto_em_mm(e.fim)
            );
            avisos.push(match ab.tipo {
                TipoAbertura::Janela => format!(
                    "trecho {} cobre a janela {onde}, com peitoril de {} mm, abaixo do topo do \
                     móvel ({} mm)",
                    t.letra,
                    arredondado(ab.peitoril),
                    arredondado(topo)
                ),
                _ => format!(
                    "trecho {} cobre a porta {onde}, de {} a {} mm do início",
                    t.letra,
                    arredondado(a0),
                    arredondado(a1)
                ),
            });
        }
    }
    avisos
}

/// A faixa, ao longo do eixo da parede, que as chapas do trecho ocupam no mundo (os cantos da
/// caixa do trecho, levados pela posição do móvel).
fn faixa_do_trecho_na_parede(t: &TrechoDoMovel, posicao: &Transformacao, e: &Eixo) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for x in [t.x.0, t.x.1] {
        for y in [t.y.0, t.y.1] {
            let w = posicao.aplicar([x, y, 0.0]);
            let s = produto([w[0] - e.inicio[0], w[1] - e.inicio[1]], e.d);
            lo = lo.min(s);
            hi = hi.max(s);
        }
    }
    (lo, hi)
}

/// Um ponto em mm, arredondado, como `(x, y)`.
fn ponto_em_mm(p: P) -> String {
    format!("({}, {})", arredondado(p[0]), arredondado(p[1]))
}

/// Se o trecho chega ao lado do móvel que encosta na parede do lado (o `xmin` ou o `xmax` do
/// canto).
fn toca_a_parede_do_lado(t: &TrechoDoMovel, caixa: &CaixaDoMovel, lado: LadoDoMovel) -> bool {
    match lado {
        LadoDoMovel::XMin => (t.x.0 - caixa.x.0).abs() <= TOLERANCIA_DE_PONTA_MM,
        LadoDoMovel::XMax => (t.x.1 - caixa.x.1).abs() <= TOLERANCIA_DE_PONTA_MM,
    }
}

/// O comprimento útil de uma parede: a distância entre os dois cantos dela (faces de dentro); com
/// um canto só, a distância dele até a ponta mais longe do eixo; sem canto, o eixo inteiro.
fn comprimento_util(
    parede: Id<Parede>,
    paredes: &[(Id<Parede>, &Parede)],
    eixos: &[Option<Eixo>],
    cantos: &[CantoDeParede],
) -> f64 {
    let Some(indice) = paredes.iter().position(|(id, _)| *id == parede) else {
        return f64::INFINITY;
    };
    let Some(e) = eixos[indice].as_ref() else {
        return f64::INFINITY;
    };
    let pontos: Vec<P> = cantos
        .iter()
        .filter(|c| c.lados.iter().any(|l| l.parede == parede))
        .map(|c| c.ponto)
        .collect();
    match pontos.as_slice() {
        [] => e.comprimento,
        [c] => [e.inicio, e.fim]
            .into_iter()
            .map(|p| produto([p[0] - c[0], p[1] - c[1]], e.d).abs())
            .fold(0.0, f64::max),
        _ => {
            let mut maior = 0.0_f64;
            for (i, a) in pontos.iter().enumerate() {
                for b in &pontos[i + 1..] {
                    maior = maior.max(distancia(*a, *b));
                }
            }
            maior
        }
    }
}

/// No U: a folga entre a asa do outro lado (a ponta de `X` oposta ao canto) e a parede paralela
/// ao lado do encosto que a fecha, com o id dela. `None` se não há parede paralela do outro lado.
/// Positiva é sobra, negativa é falta.
fn asa_da_oposta(
    paredes: &[(Id<Parede>, &Parede)],
    eixos: &[Option<Eixo>],
    caixa: &CaixaDoMovel,
    canto: &CantoDeParede,
    fundo: usize,
) -> Option<(f64, Id<Parede>)> {
    let do_fundo = &canto.lados[fundo];
    let do_lado = &canto.lados[1 - fundo];
    let uf = do_fundo.u;
    let us = do_lado.u;
    let p = canto.ponto;
    // A asa termina a `largura` do móvel do canto, ao longo de `uf`.
    let largura = caixa.x.1 - caixa.x.0;
    // O corpo do móvel vai de 0 a `profundidade` ao longo de `us` (a normal do fundo, para dentro).
    let profundidade = caixa.y.1 - caixa.y.0;
    let mut melhor: Option<(f64, Id<Parede>)> = None;
    for (indice, (id, _)) in paredes.iter().enumerate() {
        if *id == do_fundo.parede || *id == do_lado.parede {
            continue;
        }
        let Some(e) = eixos[indice].as_ref() else {
            continue;
        };
        // Paralela ao lado do encosto (a mesma direção, ou a oposta).
        if (e.d[0] * us[1] - e.d[1] * us[0]).abs() > limite_de_perpendicular() {
            continue;
        }
        // Só conta a parede que a profundidade do móvel alcança.
        let c0 = produto([e.inicio[0] - p[0], e.inicio[1] - p[1]], us);
        let c1 = produto([e.fim[0] - p[0], e.fim[1] - p[1]], us);
        let (lo, hi) = (c0.min(c1), c0.max(c1));
        if hi.min(profundidade) - lo.max(0.0) <= 0.0 {
            continue;
        }
        // A face dela mais perto do canto, ao longo de `uf`: é a que encara o móvel.
        let perto = e
            .faces
            .map(|f| {
                let ponto = [e.inicio[0] + e.n[0] * f, e.inicio[1] + e.n[1] * f];
                produto([ponto[0] - p[0], ponto[1] - p[1]], uf)
            })
            .into_iter()
            .fold(f64::INFINITY, f64::min);
        if perto > 0.0 && melhor.is_none_or(|(m, _)| perto < m) {
            melhor = Some((perto, *id));
        }
    }
    melhor.map(|(perto, id)| (perto - largura, id))
}

pub(crate) fn arredondado(v: f64) -> i64 {
    v.round() as i64
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Fase, PontoPlanta};

    fn parede(a: (f64, f64), b: (f64, f64), lado: LadoReferencia) -> (Id<Parede>, Parede) {
        (
            Id::novo(),
            Parede {
                ambiente: Id::novo(),
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: lado,
                fase: Fase::default(),
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            },
        )
    }

    fn refs(v: &[(Id<Parede>, Parede)]) -> Vec<(Id<Parede>, &Parede)> {
        v.iter().map(|(id, p)| (*id, p)).collect()
    }

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn trecho(letra: &str, x: (f64, f64), y: (f64, f64), para: bool) -> TrechoDoMovel {
        TrechoDoMovel {
            letra: letra.into(),
            x,
            y,
            para_no_canto: para,
        }
    }

    fn caixa(x: (f64, f64), y: (f64, f64)) -> CaixaDoMovel {
        CaixaDoMovel {
            x,
            y,
            trechos: vec![trecho("A", x, y, false)],
            virada_do_l: None,
            z: (0.0, 720.0),
            folga_lateral: (0.0, 0.0),
        }
    }

    /// Os quatro cantos interiores do cômodo 3000 × 2500 (x em [0, 3000], y em [0, 2500]).
    fn quinas() -> [P; 4] {
        [[0.0, 0.0], [3000.0, 0.0], [3000.0, 2500.0], [0.0, 2500.0]]
    }

    fn e_uma_quina(p: P) -> bool {
        quinas()
            .iter()
            .any(|q| perto(q[0], p[0]) && perto(q[1], p[1]))
    }

    #[test]
    fn faces_de_cada_lado_de_referencia() {
        assert_eq!(
            eixo(&parede((0.0, 0.0), (1000.0, 0.0), LadoReferencia::Esquerdo).1)
                .unwrap()
                .faces,
            [-150.0, 0.0]
        );
        assert_eq!(
            eixo(&parede((0.0, 0.0), (1000.0, 0.0), LadoReferencia::Centro).1)
                .unwrap()
                .faces,
            [-75.0, 75.0]
        );
        assert_eq!(
            eixo(&parede((0.0, 0.0), (1000.0, 0.0), LadoReferencia::Direito).1)
                .unwrap()
                .faces,
            [0.0, 150.0]
        );
    }

    #[test]
    fn cantos_do_comodo_com_os_tres_lados_de_referencia() {
        // Eixos na face de dentro (Esquerdo na parede de baixo e na da direita e de cima; Direito na
        // da esquerda): a sala é x em [0, 3000], y em [0, 2500].
        let baixo = parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo);
        let direita = parede((3000.0, 0.0), (3000.0, 2500.0), LadoReferencia::Esquerdo);
        let cima = parede((3000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo);
        let esquerda = parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito);
        let v = [baixo, direita, cima, esquerda];
        let cantos = cantos_de_parede(&refs(&v));
        assert_eq!(cantos.len(), 4, "um canto por quina do cômodo");
        for c in &cantos {
            assert!(e_uma_quina(c.ponto), "{:?} não é quina do cômodo", c.ponto);
            apontam_para_dentro(c);
        }
        // O canto (0,0): a de baixo aponta para cima (+y) e a da esquerda para a direita (+x).
        let c = cantos
            .iter()
            .find(|c| perto(c.ponto[0], 0.0) && perto(c.ponto[1], 0.0))
            .unwrap();
        let normais: Vec<P> = c.lados.iter().map(|l| l.n).collect();
        assert!(
            normais.iter().any(|n| perto(n[0], 0.0) && perto(n[1], 1.0)),
            "{normais:?}"
        );
        assert!(
            normais.iter().any(|n| perto(n[0], 1.0) && perto(n[1], 0.0)),
            "{normais:?}"
        );
    }

    #[test]
    fn cantos_com_centro_e_eixos_fora_da_sala() {
        // Todas Centro: eixos a 75 mm da face de dentro. A sala continua em [0,3000]×[0,2500].
        let v = [
            parede((-75.0, -75.0), (3075.0, -75.0), LadoReferencia::Centro),
            parede((3075.0, -75.0), (3075.0, 2575.0), LadoReferencia::Centro),
            parede((3075.0, 2575.0), (-75.0, 2575.0), LadoReferencia::Centro),
            parede((-75.0, 2575.0), (-75.0, -75.0), LadoReferencia::Centro),
        ];
        let cantos = cantos_de_parede(&refs(&v));
        assert_eq!(cantos.len(), 4);
        for c in &cantos {
            assert!(e_uma_quina(c.ponto), "{:?}", c.ponto);
            apontam_para_dentro(c);
        }
    }

    /// As normais para dentro apontam para o centro da sala (1500, 1250), a partir do canto.
    fn apontam_para_dentro(c: &CantoDeParede) {
        for lado in &c.lados {
            let para_o_centro = [1500.0 - c.ponto[0], 1250.0 - c.ponto[1]];
            assert!(
                produto(lado.n, para_o_centro) > 0.0,
                "normal {:?} no canto {:?}",
                lado.n,
                c.ponto
            );
        }
    }

    #[test]
    fn parede_que_nao_forma_canto_nao_conta() {
        // Duas paredes retas (180°) e uma que não toca em nenhuma ponta.
        let v = [
            parede((0.0, 0.0), (1000.0, 0.0), LadoReferencia::Centro),
            parede((1000.0, 0.0), (2000.0, 0.0), LadoReferencia::Centro),
            parede((5000.0, 5000.0), (5000.0, 6000.0), LadoReferencia::Centro),
        ];
        assert!(cantos_de_parede(&refs(&v)).is_empty());
    }

    #[test]
    fn canto_com_ponta_a_dois_mm_nao_conta() {
        let v = [
            parede((0.0, 0.0), (1000.0, 0.0), LadoReferencia::Centro),
            parede((2.0, 0.0), (2.0, 1000.0), LadoReferencia::Centro),
        ];
        assert!(cantos_de_parede(&refs(&v)).is_empty());
    }

    #[test]
    fn um_movel_de_um_trecho_encaixa_nos_dois_lados_do_canto() {
        // Sala 3000 × 2500 com os eixos na face de dentro. Móvel 800 × 560 (um trecho).
        let v = [
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
        ];
        let p = refs(&v);
        let atual = Transformacao::translacao(1500.0, 1200.0, 100.0);
        let e = encaixes_no_canto(&p, &caixa((0.0, 800.0), (0.0, 560.0)), &atual);
        assert_eq!(e.len(), 2, "uma atribuição por parede do canto");
        for encaixe in &e {
            assert!(perto(encaixe.ponto[0], 0.0) && perto(encaixe.ponto[1], 0.0));
            assert!(
                perto(encaixe.posicao.translacao[2], 100.0),
                "a altura não muda"
            );
        }
        // Atribuição A (fundo = parede de baixo): rotação de 180°, o canto (800, 560) do móvel vai
        // a (0,0) e a caixa fica em x em [0, 800], y em [0, 560].
        let de_baixo = e.iter().find(|x| x.parede_do_fundo == p[0].0).unwrap();
        assert_eq!(de_baixo.lado, LadoDoMovel::XMax);
        let r = de_baixo.posicao.rotacao;
        assert!(perto(r[0][0], -1.0) && perto(r[1][1], -1.0) && perto(r[0][1], 0.0));
        assert!(perto(de_baixo.posicao.translacao[0], 800.0));
        assert!(perto(de_baixo.posicao.translacao[1], 560.0));
        // Atribuição B (fundo = parede da esquerda): rotação de +90°.
        let da_esquerda = e.iter().find(|x| x.parede_do_fundo == p[1].0).unwrap();
        assert_eq!(da_esquerda.lado, LadoDoMovel::XMin);
        let r = da_esquerda.posicao.rotacao;
        assert!(perto(r[0][0], 0.0) && perto(r[1][0], 1.0) && perto(r[0][1], -1.0));
        assert!(perto(da_esquerda.posicao.translacao[0], 560.0));
        assert!(perto(da_esquerda.posicao.translacao[1], 0.0));
        // Os dois encaixes têm o mesmo ponto de canto. O centro (1900, 1480) fica a 1480 mm da de
        // baixo e a 1900 mm da da esquerda: a de baixo, para onde o fundo mais perto aponta, vem
        // primeiro, qualquer que seja a ordem das paredes.
        assert_eq!(e[0].parede_do_fundo, p[0].0);
    }

    #[test]
    fn virada_do_l_so_deixa_encostar_no_lado_certo() {
        let v = [
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
        ];
        let p = refs(&v);
        let atual = Transformacao::identidade();
        let mut c = caixa((0.0, 1500.0), (0.0, 600.0));
        c.trechos = vec![
            trecho("A", (0.0, 1500.0), (0.0, 600.0), false),
            trecho("B", (0.0, 600.0), (-450.0, 50.0), true),
        ];
        c.virada_do_l = Some(Lado::Esquerda);
        let e = encaixes_no_canto(&p, &c, &atual);
        assert!(
            !e.is_empty() && e.iter().all(|x| x.lado == LadoDoMovel::XMin),
            "{e:?}"
        );
        c.virada_do_l = Some(Lado::Direita);
        let e = encaixes_no_canto(&p, &c, &atual);
        assert!(
            !e.is_empty() && e.iter().all(|x| x.lado == LadoDoMovel::XMax),
            "{e:?}"
        );
    }

    #[test]
    fn trecho_mais_comprido_que_a_parede_gera_aviso_so_na_parede_curta() {
        // Parede de baixo com 1200 mm de eixo; a da esquerda, 2500 mm.
        let v = [
            parede((0.0, 0.0), (1200.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
        ];
        let p = refs(&v);
        let mut c = caixa((0.0, 1500.0), (0.0, 560.0));
        c.trechos = vec![trecho("A", (0.0, 1500.0), (0.0, 560.0), false)];
        let e = encaixes_no_canto(&p, &c, &Transformacao::identidade());
        let de_baixo = e.iter().find(|x| x.parede_do_fundo == p[0].0).unwrap();
        assert_eq!(de_baixo.avisos.len(), 1, "{:?}", de_baixo.avisos);
        assert!(
            de_baixo.avisos[0].contains("trecho A (1500 mm)"),
            "{:?}",
            de_baixo.avisos
        );
        let da_esquerda = e.iter().find(|x| x.parede_do_fundo == p[1].0).unwrap();
        assert!(da_esquerda.avisos.is_empty(), "{:?}", da_esquerda.avisos);
    }

    #[test]
    fn u_avisa_a_sobra_da_asa_na_parede_oposta() {
        // Sala 3000 de largura. U de 1800 (3 trechos), B no fundo (parede de baixo) e as asas nas
        // paredes da esquerda e da direita. A parede da direita (x = 3000) é a oposta à asa da
        // esquerda: sobra 3000 − 1800 = 1200 mm.
        let v = [
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
            parede((3000.0, 0.0), (3000.0, 2500.0), LadoReferencia::Esquerdo),
        ];
        let p = refs(&v);
        let mut c = caixa((0.0, 1800.0), (0.0, 600.0));
        // Asas (A e C) para no lado do canto e no do outro lado, com 1000 de largura em Y e a
        // profundidade de 600 mais a régua de 50 afastadas do fundo; B passa ao longo do fundo.
        c.trechos = vec![
            trecho("A", (0.0, 600.0), (-1050.0, -50.0), true),
            trecho("B", (0.0, 1800.0), (0.0, 600.0), false),
            trecho("C", (1200.0, 1800.0), (-1050.0, -50.0), true),
        ];
        let e = encaixes_no_canto(&p, &c, &Transformacao::identidade());
        let no_canto_da_origem = e
            .iter()
            .find(|x| x.parede_do_fundo == p[0].0 && perto(x.ponto[0], 0.0))
            .unwrap();
        let frase = no_canto_da_origem
            .avisos
            .iter()
            .find(|a| a.contains("asa"))
            .unwrap();
        assert!(frase.contains("sobra de 1200 mm"), "{frase}");
    }

    #[test]
    fn trecho_que_para_e_conferido_contra_a_parede_do_lado_e_nao_a_do_fundo() {
        // Fundo de 3000 (embaixo) e parede do lado de 900 (à esquerda). O L: A (1500) passa ao
        // longo do fundo; B (1000 de largura, 560 de profundidade, régua 50) para no lado xmax e
        // vai até 1610 mm a partir do canto, na direção da parede do lado. Ela tem 900: aviso.
        let v = [
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 900.0), LadoReferencia::Direito),
        ];
        let p = refs(&v);
        let mut c = caixa((0.0, 1500.0), (0.0, 600.0));
        c.trechos = vec![
            trecho("A", (0.0, 1500.0), (0.0, 600.0), false),
            trecho("B", (900.0, 1500.0), (-1010.0, -10.0), true),
        ];
        c.virada_do_l = Some(Lado::Direita);
        let e = encaixes_no_canto(&p, &c, &Transformacao::identidade());
        let de_baixo = e.iter().find(|x| x.parede_do_fundo == p[0].0).unwrap();
        assert_eq!(
            de_baixo.avisos,
            vec!["trecho B (1610 mm) é mais comprido que a parede em que encosta (900 mm)"]
        );
        // Com a parede do lado de 2500, o mesmo L não avisa.
        let v = [
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
        ];
        let p = refs(&v);
        let e = encaixes_no_canto(&p, &c, &Transformacao::identidade());
        let de_baixo = e.iter().find(|x| x.parede_do_fundo == p[0].0).unwrap();
        assert!(de_baixo.avisos.is_empty(), "{:?}", de_baixo.avisos);
    }

    #[test]
    fn a_ordem_fixa_nao_depende_da_posicao_do_movel() {
        let v = [
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
        ];
        let p = refs(&v);
        let c = caixa((0.0, 800.0), (0.0, 560.0));
        let longe = Transformacao::translacao(2500.0, 2000.0, 0.0);
        let perto_do_canto = Transformacao::translacao(100.0, 100.0, 0.0);
        let mut a = encaixes_no_canto(&p, &c, &longe);
        let mut b = encaixes_no_canto(&p, &c, &perto_do_canto);
        a.sort_by_key(|e| e.ordem);
        b.sort_by_key(|e| e.ordem);
        let ordens_a: Vec<_> = a
            .iter()
            .map(|e| (e.parede_do_fundo, e.parede_do_lado))
            .collect();
        let ordens_b: Vec<_> = b
            .iter()
            .map(|e| (e.parede_do_fundo, e.parede_do_lado))
            .collect();
        assert_eq!(ordens_a, ordens_b);
        assert_eq!(a.iter().map(|e| e.ordem).collect::<Vec<_>>(), vec![0, 1]);
    }

    /// Uma abertura da parede dada, com o peitoril e a altura (portas: peitoril zero).
    fn abertura(
        parede: Id<Parede>,
        tipo: TipoAbertura,
        posicao: f64,
        largura: f64,
        peitoril: f64,
        altura: f64,
    ) -> Abertura {
        Abertura {
            parede,
            tipo,
            posicao,
            largura,
            altura,
            peitoril,
            sentido: None,
            fase: modelo::Fase::Existente,
            etiquetas: vec![],
            detalhe: None,
        }
    }

    /// Um balcão de um trecho (800 × 560, 720 de altura) no canto de baixo à esquerda: o trecho
    /// encosta na parede de baixo (y = 0, do fundo) e na da esquerda (x = 0, do lado). Devolve o
    /// encaixe em que a parede de baixo é a do fundo.
    fn balcao_no_canto_de_baixo(v: &[(Id<Parede>, Parede)], aberturas: &[&Abertura]) -> Encaixe {
        let p = refs(v);
        let mut c = caixa((0.0, 800.0), (0.0, 560.0));
        c.trechos = vec![trecho("A", (0.0, 800.0), (0.0, 560.0), false)];
        let e = encaixes_no_canto_com_aberturas(&p, aberturas, &c, &Transformacao::identidade());
        e.into_iter()
            .find(|x| x.parede_do_fundo == p[0].0)
            .expect("o canto de baixo à esquerda")
    }

    /// As duas paredes do canto de baixo à esquerda (a de baixo, do fundo, e a da esquerda).
    fn paredes_do_canto() -> [(Id<Parede>, Parede); 2] {
        [
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
        ]
    }

    #[test]
    fn trecho_que_cobre_a_porta_da_parede_do_fundo_avisa() {
        let v = paredes_do_canto();
        // A porta vai de 300 a 1100 mm do início da parede de baixo: o balcão (0 a 800) cobre.
        let porta = abertura(v[0].0, TipoAbertura::Porta, 300.0, 800.0, 0.0, 2100.0);
        let e = balcao_no_canto_de_baixo(&v, &[&porta]);
        let aviso = e
            .avisos
            .iter()
            .find(|a| a.contains("cobre a porta"))
            .unwrap_or_else(|| panic!("{:?}", e.avisos));
        assert_eq!(
            aviso,
            "trecho A cobre a porta da parede de (0, 0) a (3000, 0), de 300 a 1100 mm do início"
        );
    }

    #[test]
    fn porta_fora_do_trecho_ou_em_parede_que_nao_encosta_nao_avisa() {
        let v = paredes_do_canto();
        // De 1500 a 2300: longe do balcão (0 a 800), que fica no canto.
        let longe = abertura(v[0].0, TipoAbertura::Porta, 1500.0, 800.0, 0.0, 2100.0);
        assert!(
            balcao_no_canto_de_baixo(&v, &[&longe]).avisos.is_empty(),
            "a porta longe não cobre"
        );
        // Na parede da esquerda, que é a do lado: o trecho que passa não encosta nela.
        let do_lado = abertura(v[1].0, TipoAbertura::Porta, 0.0, 800.0, 0.0, 2100.0);
        assert!(
            balcao_no_canto_de_baixo(&v, &[&do_lado]).avisos.is_empty(),
            "a porta da parede que não é a do fundo não entra"
        );
        // Vão sem folha não é porta nem janela.
        let vao = abertura(v[0].0, TipoAbertura::Vao, 300.0, 800.0, 0.0, 2100.0);
        assert!(balcao_no_canto_de_baixo(&v, &[&vao]).avisos.is_empty());
    }

    #[test]
    fn janela_com_peitoril_abaixo_do_topo_do_movel_avisa() {
        let v = paredes_do_canto();
        // Peitoril de 600 com o topo do balcão a 720: a janela começa dentro da altura do móvel.
        let janela = abertura(v[0].0, TipoAbertura::Janela, 100.0, 600.0, 600.0, 900.0);
        let e = balcao_no_canto_de_baixo(&v, &[&janela]);
        let aviso = e
            .avisos
            .iter()
            .find(|a| a.contains("cobre a janela"))
            .unwrap_or_else(|| panic!("{:?}", e.avisos));
        assert_eq!(
            aviso,
            "trecho A cobre a janela da parede de (0, 0) a (3000, 0), com peitoril de 600 mm, \
             abaixo do topo do móvel (720 mm)"
        );
    }

    #[test]
    fn janela_com_peitoril_acima_do_topo_do_movel_nao_avisa() {
        let v = paredes_do_canto();
        // Peitoril de 1000, acima do topo do balcão (720): a janela fica livre.
        let janela = abertura(v[0].0, TipoAbertura::Janela, 100.0, 600.0, 1000.0, 900.0);
        let e = balcao_no_canto_de_baixo(&v, &[&janela]);
        assert!(e.avisos.is_empty(), "{:?}", e.avisos);
    }

    /// As quatro paredes da sala 3000 × 2500 (interior em x ∈ [0, 3000], y ∈ [0, 2500]), com os
    /// eixos na face de dentro: a de baixo (`[0]`), a da direita (`[1]`), a de cima (`[2]`) e a da
    /// esquerda (`[3]`).
    fn paredes_da_sala() -> Vec<(Id<Parede>, Parede)> {
        vec![
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((3000.0, 0.0), (3000.0, 2500.0), LadoReferencia::Esquerdo),
            parede((3000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
        ]
    }

    /// A sala com uma divisória de (1500, 2500) a (1500, 1000), de 150 de espessura: `Esquerdo`
    /// ocupa x de 1350 a 1500, e `Direito`, de 1500 a 1650. `ajuste` muda a parede (fase, altura).
    fn com_divisoria(
        lado: LadoReferencia,
        ajuste: impl FnOnce(&mut Parede),
    ) -> Vec<(Id<Parede>, Parede)> {
        let mut v = paredes_da_sala();
        let mut divisoria = parede((1500.0, 2500.0), (1500.0, 1000.0), lado);
        ajuste(&mut divisoria.1);
        v.push(divisoria);
        v
    }

    /// A sala com uma parede solta de `inicio` a `fim` (`Esquerdo`), que não forma canto com nada.
    fn com_parede_solta(inicio: (f64, f64), fim: (f64, f64)) -> Vec<(Id<Parede>, Parede)> {
        let mut v = paredes_da_sala();
        v.push(parede(inicio, fim, LadoReferencia::Esquerdo));
        v
    }

    /// As 24 ordens das quatro paredes de `paredes_da_sala` (permutações de índices).
    fn ordens_das_paredes() -> Vec<Vec<usize>> {
        fn permutar(restantes: &[usize], feitas: &mut Vec<usize>, saida: &mut Vec<Vec<usize>>) {
            if restantes.is_empty() {
                saida.push(feitas.clone());
                return;
            }
            for (k, &i) in restantes.iter().enumerate() {
                let mut sobram = restantes.to_vec();
                sobram.remove(k);
                feitas.push(i);
                permutar(&sobram, feitas, saida);
                feitas.pop();
            }
        }
        let mut saida = Vec::new();
        permutar(&[0, 1, 2, 3], &mut Vec::new(), &mut saida);
        assert_eq!(saida.len(), 24);
        saida
    }

    /// O primeiro encaixe da lista quando as paredes são dadas na ordem `ordem` (índices de `v`).
    fn primeiro_na_ordem(
        v: &[(Id<Parede>, Parede)],
        ordem: &[usize],
        movel: &CaixaDoMovel,
        atual: &Transformacao,
    ) -> Encaixe {
        let paredes: Vec<(Id<Parede>, &Parede)> =
            ordem.iter().map(|&i| (v[i].0, &v[i].1)).collect();
        encaixes_no_canto(&paredes, movel, atual)
            .into_iter()
            .next()
            .expect("há encaixe")
    }

    /// O encaixe do canto `ponto` com `fundo` como parede do fundo, na lista de `v`.
    fn encaixe_do_canto(
        v: &[(Id<Parede>, Parede)],
        movel: &CaixaDoMovel,
        atual: &Transformacao,
        ponto: P,
        fundo: Id<Parede>,
    ) -> Encaixe {
        let paredes = refs(v);
        encaixes_no_canto(&paredes, movel, atual)
            .into_iter()
            .find(|e| e.parede_do_fundo == fundo && mesmo_ponto(e.ponto, ponto))
            .expect("o canto com esse fundo")
    }

    fn mesmo_ponto(a: P, b: P) -> bool {
        perto(a[0], b[0]) && perto(a[1], b[1])
    }

    /// O (x, y) da translação de uma posição.
    fn no_plano(t: &Transformacao) -> P {
        [t.translacao[0], t.translacao[1]]
    }

    /// A direção do fundo do móvel no mundo: o Y dele (coluna 1 da rotação).
    fn direcao_do_fundo(e: &Encaixe) -> P {
        [e.posicao.rotacao[0][1], e.posicao.rotacao[1][1]]
    }

    #[test]
    fn encaixe_no_canto_vai_a_parede_mais_perto_do_centro_em_qualquer_ordem() {
        let v = paredes_da_sala();
        let (cima, esquerda) = (v[2].0, v[3].0);
        let balcao = caixa((0.0, 800.0), (0.0, 560.0));
        // Centro (500, 2180): a de cima fica a 320 mm, a da esquerda a 500 mm.
        let em_cima = Transformacao::translacao(100.0, 1900.0, 0.0);
        // Centro (500, 1680): a da esquerda fica a 500 mm, a de cima a 820 mm.
        let na_esquerda = Transformacao::translacao(100.0, 1400.0, 0.0);
        // Centro (800, 1980): a de cima fica a 520 mm, a da esquerda a 800 mm.
        let no_meio = Transformacao::translacao(400.0, 1700.0, 0.0);
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &balcao, &em_cima);
            assert_eq!(e.parede_do_fundo, cima, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(e.ponto, [0.0, 2500.0]),
                "ordem {ordem:?}: {:?}",
                e.ponto
            );
            assert!(
                mesmo_ponto(direcao_do_fundo(&e), [0.0, 1.0]),
                "ordem {ordem:?}"
            );
            assert!(
                mesmo_ponto(no_plano(&e.posicao), [0.0, 1940.0]),
                "ordem {ordem:?}: {:?}",
                e.posicao.translacao
            );

            let e = primeiro_na_ordem(&v, &ordem, &balcao, &na_esquerda);
            assert_eq!(e.parede_do_fundo, esquerda, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(e.ponto, [0.0, 2500.0]),
                "ordem {ordem:?}: {:?}",
                e.ponto
            );
            assert!(
                mesmo_ponto(direcao_do_fundo(&e), [-1.0, 0.0]),
                "ordem {ordem:?}"
            );
            assert!(
                mesmo_ponto(no_plano(&e.posicao), [560.0, 1700.0]),
                "ordem {ordem:?}: {:?}",
                e.posicao.translacao
            );

            let e = primeiro_na_ordem(&v, &ordem, &balcao, &no_meio);
            assert_eq!(e.parede_do_fundo, cima, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(e.ponto, [0.0, 2500.0]),
                "ordem {ordem:?}: {:?}",
                e.ponto
            );
        }
    }

    #[test]
    fn encaixe_recem_inserido_vai_a_parede_de_baixo_em_qualquer_ordem() {
        // O balcão recém-inserido nasce em (0, 0), sem giro, encostado na parede de baixo: o canto é
        // o de baixo à esquerda, com o fundo na de baixo. Pelo centro (400, 280), a de baixo fica a
        // 280 mm e a da esquerda a 400.
        let v = paredes_da_sala();
        let baixo = v[0].0;
        let balcao = caixa((0.0, 800.0), (0.0, 560.0));
        let nascido = Transformacao::identidade();
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &balcao, &nascido);
            assert_eq!(e.parede_do_fundo, baixo, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(e.ponto, [0.0, 0.0]),
                "ordem {ordem:?}: {:?}",
                e.ponto
            );
            assert!(
                mesmo_ponto(no_plano(&e.posicao), [800.0, 560.0]),
                "ordem {ordem:?}: {:?}",
                e.posicao.translacao
            );
            assert!(
                mesmo_ponto(direcao_do_fundo(&e), [0.0, -1.0]),
                "ordem {ordem:?}"
            );
        }
    }

    #[test]
    fn encaixe_no_canto_empatado_vai_a_parede_para_onde_o_fundo_ja_aponta() {
        let v = paredes_da_sala();
        let (cima, esquerda) = (v[2].0, v[3].0);
        let balcao = caixa((0.0, 800.0), (0.0, 560.0));
        // Centro (600, 1900): a 600 mm da de cima e a 600 mm da da esquerda. Empate.
        let parado = Transformacao::translacao(200.0, 1620.0, 0.0);
        // O mesmo centro com o móvel girado 90° (o fundo aponta para −X): a da esquerda.
        let girado = Transformacao {
            translacao: [880.0, 1500.0, 0.0],
            rotacao: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        };
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &balcao, &parado);
            assert_eq!(e.parede_do_fundo, cima, "ordem {ordem:?}");
            let e = primeiro_na_ordem(&v, &ordem, &balcao, &girado);
            assert_eq!(e.parede_do_fundo, esquerda, "ordem {ordem:?}");
        }
    }

    #[test]
    fn encaixe_no_canto_tudo_empatado_escolhe_o_fundo_de_cima_e_o_lado_xmin() {
        let v = paredes_da_sala();
        let cima = v[2].0;
        let balcao = caixa((0.0, 800.0), (0.0, 560.0));
        // Centro (1500, 1250): a 1952 mm de todos os cantos, e a 1250 mm da de cima e da de baixo.
        // A de cima ganha pelo giro (a de baixo pediria 180°). Entre os dois cantos de cima, o da
        // esquerda ganha pelo lado XMin.
        let atual = Transformacao::translacao(1100.0, 970.0, 0.0);
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &balcao, &atual);
            assert_eq!(e.parede_do_fundo, cima, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(e.ponto, [0.0, 2500.0]),
                "ordem {ordem:?}: {:?}",
                e.ponto
            );
            assert_eq!(e.lado, LadoDoMovel::XMin, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(no_plano(&e.posicao), [0.0, 1940.0]),
                "ordem {ordem:?}"
            );
        }
    }

    #[test]
    fn so_o_ponto_em_y_decide_entre_os_fundos_que_empatam() {
        // Os dois cantos, (0, 0) e (0, 3000), têm o fundo a 1500 mm do centro (1400, 1500), com o
        // mesmo giro e ambos XMin. Vence o de menor y: o canto (0, 0), fundo na de y = 0.
        let v = vec![
            parede((0.0, 0.0), (2000.0, 0.0), LadoReferencia::Direito),
            parede((0.0, 0.0), (0.0, -100.0), LadoReferencia::Esquerdo),
            parede((0.0, 3000.0), (2000.0, 3000.0), LadoReferencia::Direito),
            parede((0.0, 3000.0), (0.0, 2900.0), LadoReferencia::Esquerdo),
        ];
        // Girado 90°: centro (1680 − 280, 1100 + 400) = (1400, 1500).
        let girado = Transformacao {
            translacao: [1680.0, 1100.0, 0.0],
            rotacao: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        };
        let balcao = caixa((0.0, 800.0), (0.0, 560.0));
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &balcao, &girado);
            assert_eq!(e.parede_do_fundo, v[0].0, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(e.ponto, [0.0, 0.0]),
                "ordem {ordem:?}: {:?}",
                e.ponto
            );
        }
    }

    #[test]
    fn so_o_ponto_em_x_decide_entre_os_fundos_que_empatam() {
        // O transposto do caso de y: os cantos (0, 0) e (3000, 0), com o fundo a 1500 mm do centro
        // (1500, 1400), o mesmo giro, e o lado do encosto em cada um. Vence o de menor x, o canto
        // (0, 0), com o fundo na parede de x = 0.
        let v = vec![
            parede((0.0, 0.0), (0.0, 2000.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (-100.0, 0.0), LadoReferencia::Direito),
            parede((3000.0, 0.0), (3000.0, 2000.0), LadoReferencia::Esquerdo),
            parede((3000.0, 0.0), (2900.0, 0.0), LadoReferencia::Direito),
        ];
        let parado = Transformacao::translacao(1100.0, 1120.0, 0.0);
        let balcao = caixa((0.0, 800.0), (0.0, 560.0));
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &balcao, &parado);
            assert_eq!(e.parede_do_fundo, v[0].0, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(e.ponto, [0.0, 0.0]),
                "ordem {ordem:?}: {:?}",
                e.ponto
            );
        }
    }

    #[test]
    fn movel_que_saiu_alguns_milimetros_volta_ao_mesmo_canto() {
        // Caixa de 400 × 600 (a profundidade subiu de 560 para 600 depois do encaixe), na posição
        // (0, 1940): o primeiro é o canto (0, 2500), com o fundo na de cima, em (0, 1900).
        let v = paredes_da_sala();
        let cima = v[2].0;
        let movel = caixa((0.0, 400.0), (0.0, 600.0));
        let atual = Transformacao::translacao(0.0, 1940.0, 0.0);
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &movel, &atual);
            assert_eq!(e.parede_do_fundo, cima, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(e.ponto, [0.0, 2500.0]),
                "ordem {ordem:?}: {:?}",
                e.ponto
            );
            assert!(
                mesmo_ponto(no_plano(&e.posicao), [0.0, 1900.0]),
                "ordem {ordem:?}: {:?}",
                e.posicao.translacao
            );
        }
    }

    #[test]
    fn deslocamento_do_encaixe_vai_ate_a_metade_da_menor_medida() {
        // Caixa de 400 × 560: a metade da menor medida são 200 mm.
        let movel = caixa((0.0, 400.0), (0.0, 560.0));
        let encaixe = Transformacao::translacao(0.0, 1940.0, 0.0);
        // A 200 mm, o campo conta em milionésimos de mm: 200 × 1e6.
        assert_eq!(
            deslocamento_do_encaixe(
                &Transformacao::translacao(200.0, 1940.0, 0.0),
                &encaixe,
                &movel,
                0
            ),
            200_000_000
        );
        // A 201 mm já não conta.
        assert_eq!(
            deslocamento_do_encaixe(
                &Transformacao::translacao(201.0, 1940.0, 0.0),
                &encaixe,
                &movel,
                0
            ),
            i64::MAX
        );
        // Com giro (a rotação não é a do encaixe), nunca conta.
        assert_eq!(
            deslocamento_do_encaixe(
                &Transformacao::translacao(0.0, 1940.0, 0.0),
                &encaixe,
                &movel,
                1
            ),
            i64::MAX
        );
    }

    #[test]
    fn movel_deslocado_200_mm_em_x_continua_no_encaixe_de_cima() {
        let v = paredes_da_sala();
        let cima = v[2].0;
        let movel = caixa((0.0, 400.0), (0.0, 560.0));
        let atual = Transformacao::translacao(200.0, 1940.0, 0.0);
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &movel, &atual);
            assert_eq!(e.parede_do_fundo, cima, "ordem {ordem:?}");
            assert!(
                mesmo_ponto(no_plano(&e.posicao), [0.0, 1940.0]),
                "ordem {ordem:?}: {:?}",
                e.posicao.translacao
            );
        }
    }

    /// As paredes do cômodo em L de contorno (0, 0), (4000, 0), (4000, 900), (900, 900), (900, 4000)
    /// e (0, 4000), de 150 para fora, com o eixo na face de dentro (todas `Esquerdo`).
    fn comodo_em_l() -> Vec<(Id<Parede>, Parede)> {
        use LadoReferencia::Esquerdo;
        vec![
            parede((0.0, 0.0), (4000.0, 0.0), Esquerdo),
            parede((4000.0, 0.0), (4000.0, 900.0), Esquerdo),
            parede((4000.0, 900.0), (900.0, 900.0), Esquerdo),
            parede((900.0, 900.0), (900.0, 4000.0), Esquerdo),
            parede((900.0, 4000.0), (0.0, 4000.0), Esquerdo),
            parede((0.0, 4000.0), (0.0, 0.0), Esquerdo),
        ]
    }

    /// Se as duas posições são a mesma (translação e rotação, com a tolerância de 1e-6).
    fn mesma_posicao(a: &Transformacao, b: &Transformacao) -> bool {
        a.translacao
            .iter()
            .zip(b.translacao.iter())
            .all(|(x, y)| perto(*x, *y))
            && a.rotacao
                .iter()
                .flatten()
                .zip(b.rotacao.iter().flatten())
                .all(|(x, y)| perto(*x, *y))
    }

    #[test]
    fn encaixe_ja_feito_e_o_primeiro_da_lista_qualquer_que_seja_a_ordem() {
        // Um móvel já encaixado não sai do lugar: partindo de cada um dos 8 encaixes da sala, o
        // primeiro da lista é ele mesmo. Com 400 (mais estreito que o fundo, o caso do defeito), 800
        // e 3200 de largura.
        for largura in [400.0, 800.0, 3200.0] {
            let movel = caixa((0.0, largura), (0.0, 560.0));
            for ordem in ordens_das_paredes() {
                let v = paredes_da_sala();
                let paredes: Vec<(Id<Parede>, &Parede)> =
                    ordem.iter().map(|&i| (v[i].0, &v[i].1)).collect();
                let todos = encaixes_no_canto(&paredes, &movel, &Transformacao::identidade());
                assert_eq!(todos.len(), 8, "largura {largura}, ordem {ordem:?}");
                for feito in &todos {
                    let lista = encaixes_no_canto(&paredes, &movel, &feito.posicao);
                    let primeiro = &lista[0];
                    assert!(
                        primeiro.parede_do_fundo == feito.parede_do_fundo
                            && mesma_posicao(&primeiro.posicao, &feito.posicao),
                        "largura {largura}, ordem {ordem:?}: partindo de {:?}, o primeiro foi {:?}",
                        feito.posicao.translacao,
                        primeiro.posicao.translacao
                    );
                }
            }
        }
        // No cômodo em L, com o balcão de 1600 no canto (0, 0): cada fundo, partindo dele, fica.
        let l = comodo_em_l();
        let paredes = refs(&l);
        let movel = caixa((0.0, 1600.0), (0.0, 560.0));
        let no_canto = encaixes_no_canto(&paredes, &movel, &Transformacao::identidade())
            .into_iter()
            .filter(|e| mesmo_ponto(e.ponto, [0.0, 0.0]))
            .collect::<Vec<_>>();
        assert_eq!(no_canto.len(), 2, "{no_canto:?}");
        for feito in &no_canto {
            let lista = encaixes_no_canto(&paredes, &movel, &feito.posicao);
            assert!(
                lista[0].parede_do_fundo == feito.parede_do_fundo
                    && mesma_posicao(&lista[0].posicao, &feito.posicao),
                "L: partindo de {:?}, o primeiro foi {:?}",
                feito.posicao.translacao,
                lista[0].posicao.translacao
            );
        }
    }

    #[test]
    fn divisoria_em_t_avisa_so_quando_o_trecho_entra_nela() {
        // A divisória ocupa x de 1350 a 1500: o balcão de 1350 só encosta nela.
        let v = com_divisoria(LadoReferencia::Esquerdo, |_| {});
        let cima = v[2].0;
        let parado = Transformacao::identidade();
        let no_canto =
            |movel: &CaixaDoMovel| encaixe_do_canto(&v, movel, &parado, [0.0, 2500.0], cima).avisos;
        assert!(no_canto(&caixa((0.0, 1350.0), (0.0, 560.0))).is_empty());
        assert_eq!(
            no_canto(&caixa((0.0, 1400.0), (0.0, 560.0))),
            vec!["atravessa uma parede"]
        );
        // De 1350, com 30 mm de arremate de fora (o lado oposto à parede do lado): entra 30 mm.
        let mut com_folga = caixa((0.0, 1350.0), (0.0, 560.0));
        com_folga.folga_lateral = (0.0, 30.0);
        assert_eq!(no_canto(&com_folga), vec!["atravessa uma parede"]);
        // O mesmo canto com o fundo na da esquerda: o móvel fica em x de 0 a 560, longe da divisória.
        let esquerda = v[3].0;
        let e = encaixe_do_canto(
            &v,
            &caixa((0.0, 1400.0), (0.0, 560.0)),
            &parado,
            [0.0, 2500.0],
            esquerda,
        );
        assert!(e.avisos.is_empty(), "{:?}", e.avisos);
    }

    #[test]
    fn divisoria_em_t_no_espelho_do_canto_da_direita() {
        // A divisória ocupa x de 1500 a 1650. O canto (3000, 2500), de lado XMax, com a de cima como
        // fundo: o balcão de 1350 vai de 1650 a 3000 e só encosta nela.
        let v = com_divisoria(LadoReferencia::Direito, |_| {});
        let cima = v[2].0;
        let parado = Transformacao::identidade();
        let no_canto = |movel: &CaixaDoMovel| {
            encaixe_do_canto(&v, movel, &parado, [3000.0, 2500.0], cima).avisos
        };
        assert!(no_canto(&caixa((0.0, 1350.0), (0.0, 560.0))).is_empty());
        assert_eq!(
            no_canto(&caixa((0.0, 1400.0), (0.0, 560.0))),
            vec!["atravessa uma parede"]
        );
        // De 1350, com 30 mm de arremate de fora (o da esquerda, no XMax): entra 30 mm.
        let mut com_folga = caixa((0.0, 1350.0), (0.0, 560.0));
        com_folga.folga_lateral = (30.0, 0.0);
        assert_eq!(no_canto(&com_folga), vec!["atravessa uma parede"]);
    }

    #[test]
    fn trecho_comprido_e_a_divisoria_saem_cada_um_uma_vez() {
        let parado = Transformacao::identidade();
        // Um trecho de 3200 no fundo de cima: 200 mm além da parede de 3000. As paredes que formam
        // canto com ela (a da direita e a da esquerda) não dão de novo.
        let longo = caixa((0.0, 3200.0), (0.0, 560.0));
        let v = paredes_da_sala();
        let e = encaixe_do_canto(&v, &longo, &parado, [0.0, 2500.0], v[2].0);
        assert_eq!(
            e.avisos,
            vec!["trecho A (3200 mm) é mais comprido que a parede em que encosta (3000 mm)"]
        );
        // Com a divisória: as duas frases, nessa ordem, e a divisória não repete a do comprimento.
        let v = com_divisoria(LadoReferencia::Esquerdo, |_| {});
        let e = encaixe_do_canto(&v, &longo, &parado, [0.0, 2500.0], v[2].0);
        assert_eq!(
            e.avisos,
            vec![
                "trecho A (3200 mm) é mais comprido que a parede em que encosta (3000 mm)",
                "atravessa uma parede",
            ]
        );
    }

    #[test]
    fn divisoria_demolida_ou_mureta_abaixo_da_base_do_movel_nao_avisa() {
        let parado = Transformacao::identidade();
        let movel = caixa((0.0, 1400.0), (0.0, 560.0));
        let avisos_com = |v: &[(Id<Parede>, Parede)], atual: &Transformacao| {
            encaixe_do_canto(v, &movel, atual, [0.0, 2500.0], v[2].0).avisos
        };
        // Demolida: some da obra e não conta.
        let demolida = com_divisoria(LadoReferencia::Esquerdo, |p| p.fase = Fase::Demolir);
        assert!(avisos_com(&demolida, &parado).is_empty());
        // Mureta de 1000 com o móvel em z = 1500 (suspenso sobre ela): a parede acaba abaixo da base.
        let mureta = com_divisoria(LadoReferencia::Esquerdo, |p| p.altura = 1000.0);
        let suspenso = Transformacao::translacao(0.0, 0.0, 1500.0);
        assert!(avisos_com(&mureta, &suspenso).is_empty());
        // No piso, a mesma mureta cruza o móvel.
        assert_eq!(avisos_com(&mureta, &parado), vec!["atravessa uma parede"]);
    }

    #[test]
    fn parede_solta_so_avisa_quando_entra_no_trecho_de_um_l() {
        // L com a virada à esquerda: A (x de 0 a 2000, y de 1440 a 2000) passa ao longo da de cima, e
        // B (x de 0 a 560, y de 0 a 1440) para na da esquerda. No canto (0, 2500), com a de cima
        // como fundo, o móvel ocupa y de 500 a 2500.
        let mut l = caixa((0.0, 2000.0), (0.0, 2000.0));
        l.trechos = vec![
            trecho("A", (0.0, 2000.0), (1440.0, 2000.0), false),
            trecho("B", (0.0, 560.0), (0.0, 1440.0), true),
        ];
        l.virada_do_l = Some(Lado::Esquerda);
        let parado = Transformacao::identidade();
        // De (1000, 1500) a (1000, 1000): dentro da caixa, mas fora dos trechos.
        let fora = com_parede_solta((1000.0, 1500.0), (1000.0, 1000.0));
        assert!(
            encaixe_do_canto(&fora, &l, &parado, [0.0, 2500.0], fora[2].0)
                .avisos
                .is_empty()
        );
        // De (1000, 2100) a (1000, 1000): cruza o trecho A.
        let cruza = com_parede_solta((1000.0, 2100.0), (1000.0, 1000.0));
        assert_eq!(
            encaixe_do_canto(&cruza, &l, &parado, [0.0, 2500.0], cruza[2].0).avisos,
            vec!["atravessa uma parede"]
        );
    }

    #[test]
    fn u_com_falta_na_parede_oposta_nao_avisa_atravessa_pela_mesma_parede() {
        // A parede da direita vai só de y = 300 a 2500, para não formar canto com a de baixo: assim
        // só a exclusão da oposta (pela falta) impede o "atravessa". U de 3200 no fundo de baixo: a
        // asa do lado (C) encosta na da esquerda, e a oposta (A) cai na da direita, 200 mm além dela.
        let v = vec![
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((3000.0, 300.0), (3000.0, 2500.0), LadoReferencia::Esquerdo),
            parede((3000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
        ];
        let mut u = caixa((0.0, 3200.0), (0.0, 600.0));
        u.trechos = vec![
            trecho("A", (0.0, 600.0), (-1050.0, -50.0), true),
            trecho("B", (0.0, 3200.0), (0.0, 600.0), false),
            trecho("C", (2600.0, 3200.0), (-1050.0, -50.0), true),
        ];
        let e = encaixe_do_canto(&v, &u, &Transformacao::identidade(), [0.0, 0.0], v[0].0);
        assert_eq!(
            e.avisos,
            vec![
                "trecho B (3200 mm) é mais comprido que a parede em que encosta (3000 mm)",
                "a outra asa não encosta na parede oposta: falta de 200 mm",
            ]
        );
    }

    #[test]
    fn divisoria_em_t_com_pontas_em_comum_so_avisa_o_comprimento() {
        // A parede de baixo em duas partes, com a ponta em comum, e a divisória no meio. Todas
        // `Centro` de 150: a face de dentro do canto (0, 0) fica em (75, 75), e a da divisória em
        // x = 1425, então a parede de baixo tem 1350 mm úteis.
        let v = vec![
            parede((0.0, 0.0), (1500.0, 0.0), LadoReferencia::Centro),
            parede((1500.0, 0.0), (3000.0, 0.0), LadoReferencia::Centro),
            parede((1500.0, 0.0), (1500.0, 2000.0), LadoReferencia::Centro),
            parede((0.0, 0.0), (0.0, 2000.0), LadoReferencia::Centro),
        ];
        let p = refs(&v);
        let avisos_de = |comprimento: f64| {
            encaixes_no_canto(
                &p,
                &caixa((0.0, comprimento), (0.0, 560.0)),
                &Transformacao::identidade(),
            )
            .into_iter()
            .find(|e| e.parede_do_fundo == v[0].0 && mesmo_ponto(e.ponto, [75.0, 75.0]))
            .expect("o canto de baixo à esquerda")
            .avisos
        };
        assert!(avisos_de(1350.0).is_empty(), "{:?}", avisos_de(1350.0));
        // De 1500: só a frase do comprimento; a divisória, que faz canto com a parede de baixo, não
        // conta de novo em "atravessa".
        let de_1500 = avisos_de(1500.0);
        assert_eq!(de_1500.len(), 1, "{de_1500:?}");
        assert!(
            de_1500[0].contains("é mais comprido que a parede em que encosta (1350 mm)"),
            "{de_1500:?}"
        );
    }

    #[test]
    fn parede_que_continua_reta_com_outra_espessura_so_atravessa_se_a_outra_entra() {
        // Parede de baixo de 150 (0 a 1500) e a seguinte, na mesma reta, de 100 ou de 200 (1500 a
        // 3000). Com 100, a face de cima dela (50 mm) fica abaixo da face do móvel (75 mm): não entra.
        // Com 200, entra 25 mm.
        let avisos_com = |espessura: f64| {
            let mut v = vec![
                parede((0.0, 0.0), (1500.0, 0.0), LadoReferencia::Centro),
                parede((1500.0, 0.0), (3000.0, 0.0), LadoReferencia::Centro),
                parede((0.0, 0.0), (0.0, 2000.0), LadoReferencia::Centro),
            ];
            v[1].1.espessura = espessura;
            let p = refs(&v);
            encaixes_no_canto(
                &p,
                &caixa((0.0, 2000.0), (0.0, 560.0)),
                &Transformacao::identidade(),
            )
            .into_iter()
            .find(|e| e.parede_do_fundo == v[0].0 && mesmo_ponto(e.ponto, [75.0, 75.0]))
            .expect("o canto de baixo à esquerda")
            .avisos
        };
        let de_100 = avisos_com(100.0);
        assert!(
            de_100.iter().all(|a| !a.contains("atravessa")),
            "{de_100:?}"
        );
        let de_200 = avisos_com(200.0);
        assert!(
            de_200.iter().any(|a| a == "atravessa uma parede"),
            "{de_200:?}"
        );
    }

    #[test]
    fn quina_do_comodo_em_l_nao_avisa_atravessa_pelas_paredes_dela() {
        // As quinas para fora do cômodo em L (as convexas, de 90° por dentro): nenhum encaixe delas
        // tem "atravessa uma parede". A reflexa (900, 900), de 270° por dentro, fica de fora desse
        // laço, mas tem encaixe: o do móvel sai na cruz das faces de fora das duas paredes que se
        // encontram ali, (1050, 1050), que está na espessura delas (150 mm), fora do cômodo.
        let l = comodo_em_l();
        let paredes = refs(&l);
        let movel = caixa((0.0, 800.0), (0.0, 560.0));
        for quina in [
            [0.0, 0.0],
            [4000.0, 0.0],
            [4000.0, 900.0],
            [900.0, 4000.0],
            [0.0, 4000.0],
        ] {
            let nela: Vec<Encaixe> =
                encaixes_no_canto(&paredes, &movel, &Transformacao::identidade())
                    .into_iter()
                    .filter(|e| mesmo_ponto(e.ponto, quina))
                    .collect();
            assert!(!nela.is_empty(), "{quina:?}: nenhum encaixe na quina");
            for e in &nela {
                assert!(
                    e.avisos.iter().all(|a| !a.contains("atravessa")),
                    "{quina:?}: {:?}",
                    e.avisos
                );
            }
        }
        // Os dois encaixes do canto (1050, 1050), o da cruz das faces de fora das paredes que se
        // encontram na reflexa (900, 900): nenhum deles avisa "atravessa uma parede".
        let na_cruz: Vec<Encaixe> =
            encaixes_no_canto(&paredes, &movel, &Transformacao::identidade())
                .into_iter()
                .filter(|e| mesmo_ponto(e.ponto, [1050.0, 1050.0]))
                .collect();
        assert_eq!(na_cruz.len(), 2, "os dois encaixes da cruz (1050, 1050)");
        for e in &na_cruz {
            assert!(
                e.avisos.iter().all(|a| !a.contains("atravessa")),
                "(1050, 1050): {:?}",
                e.avisos
            );
        }
    }

    #[test]
    fn fundo_ja_nesta_parede_vale_zero_so_ate_metade_da_profundidade_e_com_o_giro_igual() {
        // Caixa de 800 × 560, sem giro: com a aresta de trás a 280 mm da face, o fundo já está nesta
        // parede; a 281 mm, não. O sinal não importa, e um giro diferente de 0 dá 1 mesmo a 0 mm.
        let movel = caixa((0.0, 800.0), (0.0, 560.0));
        let encaixe = Transformacao::identidade();
        let a = |y: f64| Transformacao::translacao(0.0, y, 0.0);
        assert_eq!(fundo_ja_nesta_parede(&a(280.0), &encaixe, &movel, 0), 0);
        assert_eq!(fundo_ja_nesta_parede(&a(-280.0), &encaixe, &movel, 0), 0);
        assert_eq!(fundo_ja_nesta_parede(&a(281.0), &encaixe, &movel, 0), 1);
        assert_eq!(fundo_ja_nesta_parede(&a(0.0), &encaixe, &movel, 1), 1);
    }

    #[test]
    fn balcao_girado_que_alargou_vai_ao_canto_de_baixo_sem_girar_em_qualquer_ordem() {
        // Balcão de 800 encaixado no canto (0, 0) pelo XMax, com o fundo na parede de baixo e girado
        // 180°, em (800, 560). Alargado para 1200, ele ocupa x de −400 a 800. O certo é o mesmo canto,
        // com o fundo na de baixo, sem girar: em (1200, 560), de x 0 a 1200.
        let v = paredes_da_sala();
        let movel = caixa((0.0, 1200.0), (0.0, 560.0));
        let atual = Transformacao {
            translacao: [800.0, 560.0, 0.0],
            rotacao: [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
        };
        let baixo = v[0].0;
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &movel, &atual);
            let eixo_y = direcao_do_fundo(&e);
            assert!(
                e.parede_do_fundo == baixo
                    && mesmo_ponto(e.ponto, [0.0, 0.0])
                    && perto(e.posicao.translacao[0], 1200.0)
                    && perto(e.posicao.translacao[1], 560.0)
                    && perto(eixo_y[0], 0.0)
                    && perto(eixo_y[1], -1.0),
                "ordem {ordem:?}: canto {:?}, posição {:?}, fundo {eixo_y:?}",
                e.ponto,
                e.posicao.translacao
            );
        }
    }

    #[test]
    fn balcao_de_400_ja_encaixado_no_canto_de_cima_fica_em_qualquer_ordem() {
        // Balcão de 400 no canto (0, 2500), com o fundo na parede de cima e em (0, 1940): ele já está
        // encaixado, e o primeiro da lista é ele mesmo, qualquer que seja a ordem das paredes.
        let v = paredes_da_sala();
        let movel = caixa((0.0, 400.0), (0.0, 560.0));
        let atual = Transformacao::translacao(0.0, 1940.0, 0.0);
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &movel, &atual);
            assert!(
                e.parede_do_fundo == v[2].0
                    && mesmo_ponto(e.ponto, [0.0, 2500.0])
                    && e.lado == LadoDoMovel::XMin
                    && mesma_posicao(&e.posicao, &atual),
                "ordem {ordem:?}: {:?}",
                e.posicao.translacao
            );
        }
    }

    #[test]
    fn o_lado_decide_entre_os_dois_encaixes_do_mesmo_canto_quando_parede_e_giro_empatam() {
        // Móvel girado 45°: o centro (400, 280) do móvel cai em (600, 1900), a 600 mm da parede de
        // cima e a 600 da da esquerda. Os dois encaixes são do canto (0, 2500), com o mesmo giro:
        // só o lado decide. O certo é o fundo na de cima e o lado XMin, em todas as ordens.
        let v = paredes_da_sala();
        let movel = caixa((0.0, 800.0), (0.0, 560.0));
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let atual = Transformacao {
            translacao: [
                600.0 - 400.0 * s + 280.0 * s,
                1900.0 - 400.0 * s - 280.0 * s,
                0.0,
            ],
            rotacao: [[s, -s, 0.0], [s, s, 0.0], [0.0, 0.0, 1.0]],
        };
        let no_canto = encaixes_no_canto(&refs(&v), &movel, &atual)
            .into_iter()
            .filter(|e| mesmo_ponto(e.ponto, [0.0, 2500.0]))
            .count();
        assert_eq!(no_canto, 2, "os dois encaixes do canto de cima à esquerda");
        for ordem in ordens_das_paredes() {
            let e = primeiro_na_ordem(&v, &ordem, &movel, &atual);
            assert!(
                e.parede_do_fundo == v[2].0
                    && mesmo_ponto(e.ponto, [0.0, 2500.0])
                    && e.lado == LadoDoMovel::XMin,
                "ordem {ordem:?}: canto {:?}, lado {:?}",
                e.ponto,
                e.lado
            );
        }
    }

    #[test]
    fn u_com_sobra_nao_avisa_atravessa() {
        // O U de 1800 do aviso de sobra: a asa oposta fica 1200 mm antes da parede da direita.
        let v = vec![
            parede((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
            parede((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
            parede((3000.0, 0.0), (3000.0, 2500.0), LadoReferencia::Esquerdo),
        ];
        let p = refs(&v);
        let mut u = caixa((0.0, 1800.0), (0.0, 600.0));
        u.trechos = vec![
            trecho("A", (0.0, 600.0), (-1050.0, -50.0), true),
            trecho("B", (0.0, 1800.0), (0.0, 600.0), false),
            trecho("C", (1200.0, 1800.0), (-1050.0, -50.0), true),
        ];
        let e = encaixes_no_canto(&p, &u, &Transformacao::identidade())
            .into_iter()
            .find(|x| x.parede_do_fundo == v[0].0 && mesmo_ponto(x.ponto, [0.0, 0.0]))
            .expect("o canto de baixo à esquerda");
        assert!(
            e.avisos.iter().any(|a| a.contains("sobra de 1200 mm")),
            "{:?}",
            e.avisos
        );
        assert!(
            e.avisos.iter().all(|a| !a.contains("atravessa")),
            "{:?}",
            e.avisos
        );
    }
}
