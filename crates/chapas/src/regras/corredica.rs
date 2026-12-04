//! Corrediça telescópica: furos na lateral da caixa e na lateral da gaveta, na mesma linha.

use modelo::{Medida, OrigemUsinagem, RegraCorredicaTelescopica};

use crate::geometria::{ChapaNoEspaco, Eixo};
use crate::regras::juncao::{face_para, furo, plano, ponto};
use crate::regras::{Calculo, ErroRegra};

/// Limite de furos numa corrediça (proteção contra passo zero ou medidas absurdas).
const MAX_FUROS: usize = 64;

/// Comprimento nominal: o maior da faixa (de `comprimento_minimo` a `comprimento_maximo`, de
/// `incremento` em `incremento`) que cabe em `profundidade_interna − folga_traseira`.
///
/// Conta direta (sem laço): `mínimo + ⌊(limite − mínimo) / incremento⌋ · incremento`, com
/// `limite` = o menor entre o máximo e o que cabe. Assim um incremento minúsculo vindo do
/// cadastro não faz o programa girar bilhões de vezes. Incremento zero ou negativo (o modelo
/// recusa) vale só o comprimento mínimo.
pub fn comprimento_nominal(
    r: &RegraCorredicaTelescopica,
    profundidade_interna: Medida,
) -> Option<Medida> {
    let um = |m: Medida| i64::from(m.um());
    let cabe = um(profundidade_interna) - um(r.folga_traseira);
    let minimo = um(r.comprimento_minimo);
    let limite = cabe.min(um(r.comprimento_maximo));
    if minimo > limite {
        return None;
    }
    let incremento = um(r.incremento);
    if incremento <= 0 {
        return Some(r.comprimento_minimo);
    }
    let passos = (limite - minimo) / incremento;
    Some(crate::medidas::de_i64(minimo + passos * incremento))
}

/// Se `comprimento` é um dos comprimentos que a regra oferece (dentro da faixa e no passo do
/// incremento a partir do mínimo).
pub fn comprimento_oferecido(r: &RegraCorredicaTelescopica, comprimento: Medida) -> bool {
    let um = |m: Medida| i64::from(m.um());
    let (c, minimo, maximo, inc) = (
        um(comprimento),
        um(r.comprimento_minimo),
        um(r.comprimento_maximo),
        um(r.incremento),
    );
    if c < minimo || c > maximo {
        return false;
    }
    if inc <= 0 {
        c == minimo
    } else {
        (c - minimo) % inc == 0
    }
}

/// `a` = lateral da caixa (ou divisória), `b` = lateral da gaveta; as duas paralelas e de
/// frente uma para a outra. Furos a partir de `posicao` (37 da frente da lateral da gaveta) e
/// depois a cada `distancia_entre_furos` (128) enquanto couberem até `distancia_linha_furos`
/// do fim; linha a `afastamento` (ou `altura_linha_furos` da regra, 22,5) da borda de baixo
/// da lateral da gaveta.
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
    let altura = cb.min_em(v) + afastamento.unwrap_or(r.altura_linha_furos);
    let passo = r.distancia_entre_furos;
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
