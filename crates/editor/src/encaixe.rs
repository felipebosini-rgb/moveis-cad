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

use modelo::{Abertura, Id, Lado, LadoReferencia, Parede, TipoAbertura, Transformacao};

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

/// Todos os encaixes possíveis do móvel nos cantos de `paredes`, em ordem de distância do centro
/// atual do móvel ao ponto do canto (empate: a ordem das paredes na lista).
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
    // Chave de ordenação: distância (em nm), ordem da parede do fundo, canto e atribuição.
    let mut saida: Vec<((i64, usize, usize, usize), Encaixe)> = Vec::new();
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
            let vizinhanca = Vizinhanca {
                paredes,
                eixos: &eixos,
                cantos: &cantos,
                aberturas,
            };
            let avisos = avisos_do_encaixe(&vizinhanca, caixa, canto, fundo, lado, &posicao);
            saida.push((
                (
                    (distancia_ao_centro * 1e6).round() as i64,
                    do_fundo.ordem,
                    indice,
                    fundo,
                ),
                Encaixe {
                    canto: indice,
                    parede_do_fundo: do_fundo.parede,
                    parede_do_lado: do_lado.parede,
                    lado,
                    ponto: canto.ponto,
                    posicao,
                    distancia: distancia_ao_centro,
                    ordem: indice * 2 + fundo,
                    avisos,
                },
            ));
        }
    }
    saida.sort_by_key(|(chave, _)| *chave);
    saida.into_iter().map(|(_, e)| e).collect()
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
/// Por último, o trecho que cobre uma porta, ou uma janela com o peitoril abaixo do topo do móvel,
/// na parede em que encosta (ver [`avisos_das_aberturas`]).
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
    for (t, comprimento, parede) in &encostes {
        let util = comprimento_util(*parede, v.paredes, v.eixos, v.cantos);
        if *comprimento > util + TOLERANCIA_DE_AVISO_MM {
            avisos.push(format!(
                "trecho {} ({} mm) é mais comprido que a parede em que encosta ({} mm)",
                t.letra,
                arredondado(*comprimento),
                arredondado(util)
            ));
        }
    }
    if let Some((sobra, _)) = oposta {
        let frase = if sobra >= 0.0 {
            format!("sobra de {} mm", arredondado(sobra))
        } else {
            format!("falta de {} mm", arredondado(-sobra))
        };
        if sobra.abs() > TOLERANCIA_DE_AVISO_MM {
            avisos.push(format!("a outra asa não encosta na parede oposta: {frase}"));
        }
    }
    avisos.extend(avisos_das_aberturas(v, caixa, &encostes, posicao));
    avisos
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
        // A mais perto do centro (1500, 1200) vem primeiro? Os dois cantos são o mesmo: a ordem é
        // a das paredes (a de baixo é a primeira).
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
}
