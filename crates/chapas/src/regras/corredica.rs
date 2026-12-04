//! Corrediça telescópica: furos na lateral da caixa e na lateral da gaveta, na mesma linha.

use modelo::{Medida, OrigemUsinagem, RegraCorredicaTelescopica};

use crate::geometria::{ChapaNoEspaco, Eixo};
use crate::regras::juncao::{face_para, furo, plano, ponto};
use crate::regras::{ALTURA_LINHA_CORREDICA, Calculo, ErroRegra, PASSOS_ENTRE_FUROS_CORREDICA};

/// Limite de furos numa corrediça (proteção contra passo zero ou medidas absurdas).
const MAX_FUROS: usize = 64;

/// Comprimento nominal: o maior da faixa (de `comprimento_minimo` a `comprimento_maximo`, de
/// `incremento` em `incremento`) que cabe em `profundidade_interna − folga_traseira`.
pub fn comprimento_nominal(
    r: &RegraCorredicaTelescopica,
    profundidade_interna: Medida,
) -> Option<Medida> {
    let cabe = profundidade_interna - r.folga_traseira;
    if r.incremento <= Medida::ZERO {
        return (r.comprimento_minimo <= cabe).then_some(r.comprimento_minimo);
    }
    let mut atual = r.comprimento_minimo;
    let mut melhor = None;
    while atual <= r.comprimento_maximo && atual <= cabe {
        melhor = Some(atual);
        atual += r.incremento;
    }
    melhor
}

/// `a` = lateral da caixa (ou divisória), `b` = lateral da gaveta; as duas paralelas e de
/// frente uma para a outra. Furos a partir de `posicao` (37 da frente da lateral da gaveta) e
/// depois a cada 4 passos enquanto couberem até `distancia_linha_furos` do fim; linha a
/// `afastamento` (22,5) da borda de baixo da lateral da gaveta.
pub(crate) fn corredica(
    r: &RegraCorredicaTelescopica,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
    afastamento: Option<Medida>,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let k = a.orientacao.z.eixo;
    if b.orientacao.z.eixo != k {
        return Err(ErroRegra::GeometriaInvalida(
            "a corrediça une a lateral da caixa e a da gaveta, paralelas",
        ));
    }
    let (ca, cb) = (a.caixa(), b.caixa());
    let face_a = face_para(a, k, &cb)?;
    let face_b = face_para(b, k, &ca)?;
    let u = b.orientacao.x.eixo;
    let v = Eixo::terceiro(k, u).ok_or(ErroRegra::GeometriaInvalida(
        "a lateral da gaveta precisa correr na profundidade",
    ))?;
    let altura = cb.min_em(v) + afastamento.unwrap_or(ALTURA_LINHA_CORREDICA);
    let passo = r.passo * PASSOS_ENTRE_FUROS_CORREDICA;
    let limite = cb.max_em(u) - r.distancia_linha_furos;
    let (pa, pb) = (plano(a, face_a), plano(b, face_b));
    let mut usinagens = Vec::new();
    let mut pos = cb.min_em(u) + posicao;
    while pos <= limite && usinagens.len() < MAX_FUROS * 2 {
        let furo_em = |peca, face, pl| {
            furo(
                peca,
                face,
                ponto([(k, pl), (u, pos), (v, altura)]),
                r.diametro_furo,
                r.profundidade_furo,
                false,
                origem,
            )
        };
        usinagens.push((0, furo_em(a, face_a, pa)));
        usinagens.push((1, furo_em(b, face_b, pb)));
        if passo <= Medida::ZERO {
            break;
        }
        pos += passo;
    }
    if usinagens.is_empty() {
        return Err(ErroRegra::SemFuros);
    }
    Ok(Calculo { usinagens, eixo: u })
}
