//! Trilho da porta de correr: furos de parafuso ou rasgos (canal) na **face interna** da peça
//! de cima ou da de baixo do vão, ao longo do eixo do trilho.
//!
//! As distâncias vêm da regra ([`RegraTrilho`]) e são **proposta do programador, a conferir
//! com a ficha técnica do fabricante**.
//!
//! - `a` = a peça que recebe o trilho (tampo, travessa, divisória deitada ou base: deitada),
//!   `b` = a folha de índice 0, a do plano de **trás**. A folha só serve de referência: o
//!   eixo do plano 0 é o meio da espessura dela em Y, e os outros planos ficam a
//!   `distancia_entre_planos` um do outro para a frente. Só a peça `a` recebe usinagem.
//! - A `faixa` é o trecho do eixo X que o trilho ocupa (a largura livre do vão menos o
//!   `comprimento_desconto`); sem ela vale a parte de X que as duas chapas têm em comum.
//! - `posicao` não é usada: o trilho não desliza nem desvia de colisão (limitação documentada).
//! - **Parafusos**: furos de face no meio da largura do trilho (o meio dos planos), do centro
//!   do furo da ponta à ponta do trilho a `distancia_pontas`; a quantidade é a mínima, com no
//!   mínimo dois furos, para que o passo entre dois furos não passe de `espacamento_maximo`;
//!   trilho curto demais para dois furos recebe um só, no meio.
//! - **Canal**: um rasgo por plano, no eixo de cada plano, de uma ponta à outra do trilho.

use modelo::{FixacaoTrilho, Medida, OrigemUsinagem, Ponto2, RegraTrilho, Usinagem};

use crate::geometria::{ChapaNoEspaco, Eixo};
use crate::medidas::{arredondar, distribuir, metade};
use crate::regras::juncao::{face_para, furo, plano, ponto};
use crate::regras::{Calculo, ErroRegra};

/// Eixo (em Y) de cada plano de correr, do 0 (o de trás, maior Y) ao último, a partir do eixo do
/// plano 0.
fn eixos(r: &RegraTrilho, eixo_do_plano_0: Medida) -> Vec<Medida> {
    (0..i32::from(r.planos))
        .map(|p| eixo_do_plano_0 - r.distancia_entre_planos * p)
        .collect()
}

/// Quantos furos de parafuso num trilho de `comprimento` (ver o [módulo](self)).
pub fn quantidade_de_parafusos(
    comprimento: Medida,
    distancia_pontas: Medida,
    espacamento_maximo: Medida,
) -> u8 {
    let util = comprimento - distancia_pontas * 2;
    if util <= Medida::ZERO {
        return 1;
    }
    if espacamento_maximo <= Medida::ZERO {
        return 2;
    }
    let (u, e) = (i64::from(util.um()), i64::from(espacamento_maximo.um()));
    let intervalos = (u + e - 1) / e;
    u8::try_from(intervalos + 1).unwrap_or(u8::MAX).max(2)
}

pub(crate) fn trilho(
    r: &RegraTrilho,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    faixa: Option<(Medida, Medida)>,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let (ca, cb) = (a.caixa(), b.caixa());
    if a.orientacao.z.eixo != Eixo::Z {
        return Err(ErroRegra::GeometriaInvalida(
            "o trilho vai numa peça deitada (tampo, base ou divisória horizontal)",
        ));
    }
    let (x0, x1) = faixa.unwrap_or((
        ca.min_em(Eixo::X).max(cb.min_em(Eixo::X)),
        ca.max_em(Eixo::X).min(cb.max_em(Eixo::X)),
    ));
    if x1 <= x0 {
        return Err(ErroRegra::SemContato);
    }
    let face = face_para(a, Eixo::Z, &cb)?;
    let z_face = plano(a, face);
    let face_da_chapa = a.face_com_normal(face);
    let y0 = metade(cb.min_em(Eixo::Y) + cb.max_em(Eixo::Y));
    let planos = eixos(r, y0);
    let comprimento = x1 - x0;
    let usinagens = match r.fixacao {
        FixacaoTrilho::Parafusos {
            diametro,
            profundidade,
            distancia_pontas,
            espacamento_maximo,
        } => {
            let meio_y = arredondar(metade(
                planos.first().copied().unwrap_or(y0) + planos.last().copied().unwrap_or(y0),
            ));
            let n = quantidade_de_parafusos(comprimento, distancia_pontas, espacamento_maximo);
            let posicoes = distribuir(comprimento, n, distancia_pontas);
            if posicoes.is_empty() {
                return Err(ErroRegra::SemFuros);
            }
            posicoes
                .into_iter()
                .map(|p| {
                    let u = furo(
                        a,
                        face,
                        ponto([(Eixo::X, x0 + p), (Eixo::Y, meio_y), (Eixo::Z, z_face)]),
                        diametro,
                        profundidade,
                        false,
                        origem,
                    );
                    (0, u)
                })
                .collect::<Vec<_>>()
        }
        FixacaoTrilho::Canal {
            largura,
            profundidade,
        } => planos
            .iter()
            .map(|y| {
                let (xa, ya) = a.coordenadas_na_face(
                    face_da_chapa,
                    ponto([(Eixo::X, x0), (Eixo::Y, *y), (Eixo::Z, z_face)]),
                );
                let (xb, yb) = a.coordenadas_na_face(
                    face_da_chapa,
                    ponto([(Eixo::X, x1), (Eixo::Y, *y), (Eixo::Z, z_face)]),
                );
                let (de, ate) = if (xa, ya) <= (xb, yb) {
                    (Ponto2::novo(xa, ya), Ponto2::novo(xb, yb))
                } else {
                    (Ponto2::novo(xb, yb), Ponto2::novo(xa, ya))
                };
                (
                    0,
                    Usinagem::Rasgo {
                        face: face_da_chapa,
                        de,
                        ate,
                        largura,
                        profundidade,
                        origem,
                    },
                )
            })
            .collect(),
    };
    Ok(Calculo {
        usinagens,
        eixo: Eixo::X,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::medidas::mm;

    #[test]
    fn quantidade_de_parafusos_pelo_espacamento() {
        // 1000 mm, pontas a 50: 900 de útil, no máximo a cada 400: 3 intervalos, 4 furos.
        assert_eq!(quantidade_de_parafusos(mm(1000), mm(50), mm(400)), 4);
        // Útil exato em 2 intervalos.
        assert_eq!(quantidade_de_parafusos(mm(900), mm(50), mm(400)), 3);
        // Curto: dois furos nas pontas; muito curto: um só.
        assert_eq!(quantidade_de_parafusos(mm(300), mm(50), mm(400)), 2);
        assert_eq!(quantidade_de_parafusos(mm(80), mm(50), mm(400)), 1);
        // Espaçamento zero não divide por zero.
        assert_eq!(quantidade_de_parafusos(mm(1000), mm(50), mm(0)), 2);
    }
}
