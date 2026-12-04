//! Junção borda-face pela geometria, e os utilitários que as regras usam para pôr um furo
//! numa chapa a partir de um ponto do móvel.

use modelo::{Medida, OrigemUsinagem, Usinagem};

use crate::geometria::{Aabb, ChapaNoEspaco, Direcao, Eixo, sinal_centros};
use crate::regras::ErroRegra;

/// Contato de uma borda da chapa B ("a que chega") com a face da chapa A ("a que recebe").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JuncaoBordaFace {
    /// Normal da face de contato de A, apontando de A para B.
    pub normal: Direcao,
    /// Coordenada do plano de contato no eixo da normal.
    pub plano: Medida,
    /// Eixo ao longo do qual corre a junção (a linha das ferragens).
    pub eixo_comprimento: Eixo,
    /// Começo e fim da área de contato no eixo da junção.
    pub inicio: Medida,
    pub fim: Medida,
    /// Eixo da espessura de B.
    pub eixo_espessura: Eixo,
    /// Faixa da espessura de B que encosta em A.
    pub espessura: (Medida, Medida),
}

impl JuncaoBordaFace {
    /// Comprimento da área de contato ao longo da junção.
    pub fn comprimento(&self) -> Medida {
        self.fim - self.inicio
    }
}

/// Acha o contato borda-face entre A e B: as caixas encostam num plano (sem se atravessar) e
/// se sobrepõem com área positiva nos outros dois eixos; a face de A no plano é uma das faces
/// largas e a de B é uma borda.
pub fn juncao_borda_face(
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
) -> Result<JuncaoBordaFace, ErroRegra> {
    let (ca, cb) = (a.caixa(), b.caixa());
    if ca.se_atravessam(&cb) {
        return Err(ErroRegra::GeometriaInvalida(
            "as chapas se atravessam em vez de encostar",
        ));
    }
    let normal = Eixo::TODOS
        .into_iter()
        .find_map(|k| {
            let normal = if ca.max_em(k) == cb.min_em(k) {
                Direcao::nova(k, true)
            } else if ca.min_em(k) == cb.max_em(k) {
                Direcao::nova(k, false)
            } else {
                return None;
            };
            let sobrepoem = Eixo::TODOS
                .into_iter()
                .filter(|e| *e != k)
                .all(|e| ca.max_em(e).min(cb.max_em(e)) > ca.min_em(e).max(cb.min_em(e)));
            sobrepoem.then_some(normal)
        })
        .ok_or(ErroRegra::SemContato)?;
    let k = normal.eixo;
    let a_face = a.orientacao.z.eixo == k;
    let b_face = b.orientacao.z.eixo == k;
    match (a_face, b_face) {
        (true, false) => {}
        (false, true) => return Err(ErroRegra::PapeisTrocados),
        (true, true) => return Err(ErroRegra::ContatoFaceFace),
        (false, false) => return Err(ErroRegra::ContatoBordaBorda),
    }
    let t = b.orientacao.z.eixo;
    let u = Eixo::terceiro(k, t).ok_or(ErroRegra::GeometriaInvalida(
        "a chapa que chega está paralela à outra",
    ))?;
    let plano = if normal.positivo {
        ca.max_em(k)
    } else {
        ca.min_em(k)
    };
    Ok(JuncaoBordaFace {
        normal,
        plano,
        eixo_comprimento: u,
        inicio: ca.min_em(u).max(cb.min_em(u)),
        fim: ca.max_em(u).min(cb.max_em(u)),
        eixo_espessura: t,
        espessura: (
            ca.min_em(t).max(cb.min_em(t)),
            ca.max_em(t).min(cb.max_em(t)),
        ),
    })
}

/// Monta um ponto do móvel a partir de três pares (eixo, valor).
pub(crate) fn ponto(pares: [(Eixo, Medida); 3]) -> [Medida; 3] {
    let mut p = [Medida::ZERO; 3];
    for (e, v) in pares {
        p[e.indice()] = v;
    }
    p
}

/// A face larga (ou borda) de `peca` no eixo `eixo` voltada para o centro de `alvo`. No
/// empate, a face principal se ela estiver nesse eixo.
pub(crate) fn face_para(
    peca: &ChapaNoEspaco,
    eixo: Eixo,
    alvo: &Aabb,
) -> Result<Direcao, ErroRegra> {
    match sinal_centros(alvo, &peca.caixa(), eixo) {
        1 => Ok(Direcao::nova(eixo, true)),
        -1 => Ok(Direcao::nova(eixo, false)),
        _ if peca.orientacao.z.eixo == eixo => Ok(peca.orientacao.z),
        _ => Err(ErroRegra::GeometriaInvalida(
            "não há como decidir de que lado da chapa fica o furo",
        )),
    }
}

/// Coordenada do plano da face de `peca` com normal `d`.
pub(crate) fn plano(peca: &ChapaNoEspaco, d: Direcao) -> Medida {
    let c = peca.caixa();
    if d.positivo {
        c.max_em(d.eixo)
    } else {
        c.min_em(d.eixo)
    }
}

/// Furo na face de `peca` cuja normal para fora é `normal_saida`, com centro no ponto `p` do
/// móvel (projetado na face).
pub(crate) fn furo(
    peca: &ChapaNoEspaco,
    normal_saida: Direcao,
    p: [Medida; 3],
    diametro: Medida,
    profundidade: Medida,
    passante: bool,
    origem: OrigemUsinagem,
) -> Usinagem {
    let face = peca.face_com_normal(normal_saida);
    let (x, y) = peca.coordenadas_na_face(face, p);
    Usinagem::Furo {
        face,
        x,
        y,
        diametro,
        profundidade,
        passante,
        escareado: false,
        origem,
    }
}

/// O mesmo furo, com a marca de escareado dada (a usinagem que não é furo fica igual).
pub(crate) fn com_escareado(mut u: Usinagem, valor: bool) -> Usinagem {
    if let Usinagem::Furo { escareado, .. } = &mut u {
        *escareado = valor;
    }
    u
}
