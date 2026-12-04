//! Puxador: furos passantes na frente, ao longo do lado maior.

use modelo::{Face, Medida, OrigemUsinagem, RegraPuxador, Usinagem};

use crate::geometria::ChapaNoEspaco;
use crate::medidas::{arredondar, metade};
use crate::regras::Calculo;

/// O puxador corre ao longo do lado maior da frente (empate: o comprimento). `posicao` =
/// centro no lado maior, `afastamento` = posição no lado menor (`None` = meio), ambos nas
/// coordenadas da face principal. Furos passantes; um só se `entre_furos` for zero.
pub(crate) fn puxador(
    r: &RegraPuxador,
    b: &ChapaNoEspaco,
    posicao: Medida,
    afastamento: Option<Medida>,
    origem: OrigemUsinagem,
) -> Calculo {
    let d = b.dimensoes;
    let longo_em_x = d.comprimento >= d.largura;
    let curto = if longo_em_x { d.largura } else { d.comprimento };
    let af = afastamento.unwrap_or_else(|| arredondar(metade(curto)));
    let centros = if r.entre_furos == Medida::ZERO {
        vec![posicao]
    } else {
        let m = metade(r.entre_furos);
        vec![posicao - m, posicao + m]
    };
    let usinagens = centros
        .into_iter()
        .map(|c| {
            let (x, y) = if longo_em_x { (c, af) } else { (af, c) };
            (
                0,
                Usinagem::Furo {
                    face: Face::Principal,
                    x,
                    y,
                    diametro: r.diametro,
                    profundidade: d.espessura,
                    passante: true,
                    escareado: false,
                    origem,
                },
            )
        })
        .collect();
    Calculo {
        usinagens,
        eixo: b.orientacao.local(if longo_em_x { 0 } else { 1 }).eixo,
    }
}
