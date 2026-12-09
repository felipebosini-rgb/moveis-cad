//! Regras de furação: cada modelo de regra é uma função que "enxerga a junção".
//!
//! A regra recebe as chapas já posicionadas no espaço do móvel ([`ChapaNoEspaco`]), a
//! posição da ferragem ao longo da junção e o afastamento, e devolve as usinagens de cada
//! chapa. A área ou linha de contato é calculada pela geometria (caixas alinhadas aos eixos).
//! **A mesma função serve ao motor de caixa e ao móvel livre** ([`calcular`]). Os números
//! vêm do item de catálogo ([`RegraFuracao`]): regra é dado, não código.
//!
//! # Chapas, posição e afastamento por modelo
//!
//! A ordem das chapas é a de [`FerragemAplicada::chapas`](modelo::FerragemAplicada): a
//! primeira recebe o furo de face, a segunda chega a ela.
//!
//! | Modelo | Chapas | `posicao` (ao longo de) | `afastamento` (`None` = valor da regra) |
//! | --- | --- | --- | --- |
//! | Minifix, cavilha, parafuso | [lateral, peça que chega pela borda] | a linha de contato, desde o começo da área de contato (menor coordenada) | minifix: centro do tambor até a borda de contato (34) |
//! | Dobradiça de caneco | [lateral, porta] | a altura da porta, desde a ponta de menor coordenada | centro do caneco até a borda da porta (22,5) |
//! | Corrediça telescópica | [lateral da caixa, lateral da gaveta] | o comprimento da lateral da gaveta, desde a frente: primeiro furo (37) | altura da linha de furos desde a borda de baixo da lateral da gaveta (22,5, proposta) |
//! | Suporte de prateleira | [lateral, prateleira] | a profundidade, desde a frente da lateral: a coluna de furos | não usa |
//! | Pistão (basculante) | [lateral, frente] | a altura da frente, desde a ponta de menor coordenada: centro das duas fixações | não usa |
//! | Puxador | \[frente\] | o lado maior da frente, desde a borda de origem: centro do puxador | posição no lado menor (meio) |
//! | Trilho (porta de correr) | [peça de cima ou de baixo, folha 0] | não usa (a `faixa` é o trecho de X do trilho) | não usa |
//! | Sem usinagem (roldanas) | \[folha\] | não usa | não usa |
//! | Dobradiça de ligação (porta de canto) | [folha de P, folha de S] | altura da folha de S, desde a ponta de menor coordenada | não usa |
//! | Ferragem de canto | [base, tampo] ou [lateral da abertura] | X do primeiro furo (base e tampo) ou Z do primeiro furo (lateral) | Y dos furos (profundidade do vão) |
//! | Tubo do cabideiro | [lateral, lateral] (vão) | não usa (a `faixa` é o trecho de X do tubo) | não usa; não fura nada |
//! | Suporte do cabideiro | \[lateral ou divisória\] | a altura do eixo do tubo (Z) | a coordenada Y do centro dos furos; a `faixa` é o trecho de X do vão |

mod cabideiro;
mod caixa;
pub mod colisao;
mod corredica;
mod dobradica;
mod ferragem_de_canto;
pub mod juncao;
mod ligacao;
mod pistao;
mod puxador;
mod suporte;
mod trilho;

use std::fmt;

use modelo::{Medida, OrigemUsinagem, RegraFuracao, Usinagem};

use crate::geometria::{ChapaNoEspaco, Eixo};
use crate::medidas::mm;

pub use juncao::{JuncaoBordaFace, juncao_borda_face};

/// Passo do Sistema 32: o deslize do desvio de colisão.
pub const PASSO_SISTEMA_32: Medida = mm(32);

/// Resultado de uma regra: as usinagens de cada chapa (índice na lista de chapas recebida) e
/// o eixo do móvel ao longo do qual corre a `posicao` (para o ajuste "deslocar").
#[derive(Clone, Debug, PartialEq)]
pub struct Calculo {
    pub usinagens: Vec<(usize, Usinagem)>,
    pub eixo: Eixo,
}

/// Por que a regra não pôde ser aplicada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroRegra {
    /// A regra pede outra quantidade de chapas.
    QuantidadeDeChapas { esperada: usize, recebida: usize },
    /// As chapas não se encostam.
    SemContato,
    /// As chapas se encostam face com face; a regra pede borda com face.
    ContatoFaceFace,
    /// As chapas se encostam borda com borda; a regra pede borda com face.
    ContatoBordaBorda,
    /// A primeira chapa chega pela borda à face da segunda: a ordem está trocada.
    PapeisTrocados,
    /// A posição das chapas não serve a este modelo de regra.
    GeometriaInvalida(&'static str),
    /// A regra não tem profundidade de tambor para esta espessura.
    EspessuraNaoServe { espessura: Medida },
    /// O furo principal cai fora da peça.
    ForaDaPeca,
    /// Nenhum furo coube.
    SemFuros,
}

impl fmt::Display for ErroRegra {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroRegra::QuantidadeDeChapas { esperada, recebida } => {
                write!(f, "a regra une {esperada} chapa(s), mas recebeu {recebida}")
            }
            ErroRegra::SemContato => f.write_str("as chapas não se encostam"),
            ErroRegra::ContatoFaceFace => {
                f.write_str("as chapas se encostam face com face; a regra pede borda com face")
            }
            ErroRegra::ContatoBordaBorda => {
                f.write_str("as chapas se encostam borda com borda; a regra pede borda com face")
            }
            ErroRegra::PapeisTrocados => f.write_str(
                "a primeira chapa chega pela borda à face da segunda; troque a ordem das chapas",
            ),
            ErroRegra::GeometriaInvalida(m) => f.write_str(m),
            ErroRegra::EspessuraNaoServe { espessura } => {
                write!(f, "a regra não serve à espessura de {espessura}")
            }
            ErroRegra::ForaDaPeca => f.write_str("o furo principal cai fora da peça"),
            ErroRegra::SemFuros => f.write_str("nenhum furo coube na peça"),
        }
    }
}

impl std::error::Error for ErroRegra {}

/// Nome do modelo de regra (o mesmo do JSON).
pub fn nome_do_modelo(regra: &RegraFuracao) -> &'static str {
    match regra {
        RegraFuracao::Minifix(_) => "minifix",
        RegraFuracao::Cavilha(_) => "cavilha",
        RegraFuracao::ParafusoMontagem(_) => "parafuso_montagem",
        RegraFuracao::DobradicaCaneco(_) => "dobradica_caneco",
        RegraFuracao::CorredicaTelescopica(_) => "corredica_telescopica",
        RegraFuracao::SuportePrateleira(_) => "suporte_prateleira",
        RegraFuracao::Puxador(_) => "puxador",
        RegraFuracao::Pistao(_) => "pistao",
        RegraFuracao::Trilho(_) => "trilho",
        RegraFuracao::SemUsinagem => "sem_usinagem",
        RegraFuracao::DobradicaDeLigacao(_) => "dobradica_de_ligacao",
        RegraFuracao::FerragemDeCanto(_) => "ferragem_de_canto",
        RegraFuracao::TuboCabideiro(_) => "tubo_cabideiro",
        RegraFuracao::SuporteCabideiro(_) => "suporte_cabideiro",
    }
}

/// Quantas chapas o modelo de regra une. A ferragem de canto é a exceção: ela aceita a base e o
/// tampo (duas) ou a lateral da abertura (uma), e confere isso em [`calcular`].
pub const fn chapas_do_modelo(regra: &RegraFuracao) -> usize {
    match regra {
        RegraFuracao::Puxador(_)
        | RegraFuracao::SemUsinagem
        | RegraFuracao::SuporteCabideiro(_) => 1,
        RegraFuracao::FerragemDeCanto(r) => match r.fixacao {
            modelo::FixacaoDeCanto::BaseETampo => 2,
            modelo::FixacaoDeCanto::LateralDaAbertura => 1,
        },
        _ => 2,
    }
}

/// Aplica a regra às chapas. `faixa` limita, no suporte de prateleira, a altura em que os
/// furos podem cair (o vão); `None` usa a lateral inteira. `origem` vai em cada usinagem.
pub fn calcular(
    regra: &RegraFuracao,
    pecas: &[ChapaNoEspaco],
    posicao: Medida,
    afastamento: Option<Medida>,
    faixa: Option<(Medida, Medida)>,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    // A ferragem de canto confere a quantidade de chapas por fixação (ver `ferragem_de_canto`).
    let esperada = chapas_do_modelo(regra);
    if !matches!(regra, RegraFuracao::FerragemDeCanto(_)) && pecas.len() != esperada {
        return Err(ErroRegra::QuantidadeDeChapas {
            esperada,
            recebida: pecas.len(),
        });
    }
    let duas = || match pecas {
        [a, b] => Ok((a, b)),
        _ => Err(ErroRegra::QuantidadeDeChapas {
            esperada: 2,
            recebida: pecas.len(),
        }),
    };
    match regra {
        RegraFuracao::Minifix(r) => {
            let (a, b) = duas()?;
            caixa::minifix(r, a, b, posicao, afastamento, origem)
        }
        RegraFuracao::Cavilha(r) => {
            let (a, b) = duas()?;
            caixa::cavilha(r, a, b, posicao, origem)
        }
        RegraFuracao::ParafusoMontagem(r) => {
            let (a, b) = duas()?;
            caixa::parafuso(r, a, b, posicao, origem)
        }
        RegraFuracao::DobradicaCaneco(r) => {
            let (a, b) = duas()?;
            dobradica::dobradica(r, a, b, posicao, afastamento, origem)
        }
        RegraFuracao::CorredicaTelescopica(r) => {
            let (a, b) = duas()?;
            corredica::corredica(r, a, b, posicao, afastamento, origem)
        }
        RegraFuracao::SuportePrateleira(r) => {
            let (a, b) = duas()?;
            suporte::suporte(r, a, b, posicao, faixa, origem)
        }
        RegraFuracao::Pistao(r) => {
            let (a, b) = duas()?;
            pistao::pistao(r, a, b, posicao, origem)
        }
        RegraFuracao::Trilho(r) => {
            let (a, b) = duas()?;
            trilho::trilho(r, a, b, faixa, origem)
        }
        RegraFuracao::SemUsinagem => Ok(Calculo {
            usinagens: Vec::new(),
            eixo: Eixo::X,
        }),
        RegraFuracao::DobradicaDeLigacao(r) => {
            let (a, b) = duas()?;
            ligacao::dobradica_de_ligacao(r, a, b, posicao, origem)
        }
        RegraFuracao::FerragemDeCanto(r) => {
            ferragem_de_canto::ferragem_de_canto(r, pecas, posicao, afastamento, faixa, origem)
        }
        // O tubo do cabideiro não fura nada: a conta é só a das chapas que ele une.
        RegraFuracao::TuboCabideiro(_) => Ok(Calculo {
            usinagens: Vec::new(),
            eixo: Eixo::X,
        }),
        RegraFuracao::SuporteCabideiro(r) => match pecas {
            [a] => {
                let y = afastamento.ok_or(ErroRegra::GeometriaInvalida(
                    "o suporte do cabideiro precisa da altura dos furos (Y)",
                ))?;
                let vao_x = faixa.ok_or(ErroRegra::GeometriaInvalida(
                    "o suporte do cabideiro precisa do trecho de X do vão",
                ))?;
                cabideiro::suporte(r, a, posicao, y, vao_x, origem)
            }
            _ => Err(ErroRegra::QuantidadeDeChapas {
                esperada: 1,
                recebida: pecas.len(),
            }),
        },
        RegraFuracao::Puxador(r) => match pecas {
            [b] => Ok(puxador::puxador(r, b, posicao, afastamento, origem)),
            _ => Err(ErroRegra::QuantidadeDeChapas {
                esperada: 1,
                recebida: pecas.len(),
            }),
        },
    }
}

pub use corredica::{comprimento_nominal, comprimento_oferecido};
pub use trilho::quantidade_de_parafusos;
