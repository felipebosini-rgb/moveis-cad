//! Ferragem de canto no vão livre (porta de canto, F-PR1): os furos da ferragem nas peças do
//! vão, sem ferragem de junção nenhuma.
//!
//! - **Base e tampo** (`FixacaoDeCanto::BaseETampo`): as chapas são a base e o tampo do vão, nesta
//!   ordem (ou só a base, quando o vão não tem tampo inteiro: o planejador avisa). A base recebe
//!   os furos na face de cima e o tampo na de baixo. `posicao` é o X do primeiro furo, e os
//!   `furos` seguem em linha com `distancia_entre_furos`.
//! - **Lateral da abertura** (`FixacaoDeCanto::LateralDaAbertura`): uma chapa, a lateral do lado
//!   da abertura. A face usada é a que olha para o vão (`faixa` é o X do vão: a lateral que
//!   encosta no X menor usa a face de maior X, e a do X maior usa a de menor X). `posicao` é o Z
//!   do primeiro furo, e os furos seguem para cima.
//!
//! Em ambos, `afastamento` é o Y dos furos (a profundidade já resolvida pelo planejador, da frente
//! ou do fundo do vão).

use modelo::{FixacaoDeCanto, Medida, OrigemUsinagem, RegraFerragemDeCanto};

use crate::geometria::{ChapaNoEspaco, Direcao, Eixo};
use crate::regras::juncao::{furo, plano, ponto};
use crate::regras::{Calculo, ErroRegra};

pub(crate) fn ferragem_de_canto(
    r: &RegraFerragemDeCanto,
    pecas: &[ChapaNoEspaco],
    posicao: Medida,
    afastamento: Option<Medida>,
    faixa: Option<(Medida, Medida)>,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let y = afastamento.ok_or(ErroRegra::GeometriaInvalida(
        "a ferragem de canto precisa da profundidade dos furos",
    ))?;
    let passo = r.distancia_entre_furos;
    let furos = i32::from(r.furos);
    match r.fixacao {
        FixacaoDeCanto::BaseETampo => {
            if pecas.is_empty() || pecas.len() > 2 {
                return Err(ErroRegra::QuantidadeDeChapas {
                    esperada: 2,
                    recebida: pecas.len(),
                });
            }
            let mut usinagens = Vec::new();
            for (i, peca) in pecas.iter().enumerate() {
                // Base: face de cima; tampo: face de baixo.
                let face = if i == 0 {
                    Direcao::MAIS_Z
                } else {
                    Direcao::MENOS_Z
                };
                let z = plano(peca, face);
                for k in 0..furos {
                    let x = posicao + passo * k;
                    usinagens.push((
                        i,
                        furo(
                            peca,
                            face,
                            ponto([(Eixo::X, x), (Eixo::Y, y), (Eixo::Z, z)]),
                            r.diametro_furo,
                            r.profundidade_furo,
                            false,
                            origem,
                        ),
                    ));
                }
            }
            Ok(Calculo {
                usinagens,
                eixo: Eixo::X,
            })
        }
        FixacaoDeCanto::LateralDaAbertura => {
            let [lateral] = pecas else {
                return Err(ErroRegra::QuantidadeDeChapas {
                    esperada: 1,
                    recebida: pecas.len(),
                });
            };
            let (x0, x1) = faixa.ok_or(ErroRegra::GeometriaInvalida(
                "a ferragem de canto precisa do vão para escolher a face da lateral",
            ))?;
            // A face da lateral que olha para o vão: a de maior X se a lateral está do lado de
            // menor X do vão, a de menor X caso contrário.
            let caixa = lateral.caixa();
            let de_maior_x =
                (caixa.max_em(Eixo::X) - x0).abs() <= (caixa.min_em(Eixo::X) - x1).abs();
            let face = Direcao::nova(Eixo::X, de_maior_x);
            let x = plano(lateral, face);
            let usinagens = (0..furos)
                .map(|k| {
                    let z = posicao + passo * k;
                    (
                        0,
                        furo(
                            lateral,
                            face,
                            ponto([(Eixo::X, x), (Eixo::Y, y), (Eixo::Z, z)]),
                            r.diametro_furo,
                            r.profundidade_furo,
                            false,
                            origem,
                        ),
                    )
                })
                .collect();
            Ok(Calculo {
                usinagens,
                eixo: Eixo::Z,
            })
        }
    }
}
