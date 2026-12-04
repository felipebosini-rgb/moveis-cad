//! Padrão construtivo: o jeito de montar da empresa, copiado para cada receita.

use serde::{Deserialize, Serialize};

use crate::catalogo::ItemFerragem;
use crate::id::Id;
use crate::medida::Medida;
use crate::receita::Base;

/// Padrão construtivo da empresa. A receita guarda uma cópia: mudar o padrão da empresa não
/// altera móvel antigo, e cada valor pode ser trocado num móvel só.
///
/// O [`Default`] traz os valores iniciais da tabela "Padrão construtivo" do documento do
/// núcleo de chapas. A maioria é proposta da direção (valores de fábrica do programa), não
/// decisão do dono do produto; a largura da travessa, a distância do puxador e as
/// profundidades usadas pelos itens são propostas do programador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadraoConstrutivo {
    /// Junção da caixa (decisão do Felipe: minifix + cavilha).
    pub juncao: JuncaoCaixa,
    /// Itens do catálogo usados por padrão. `None` = o motor não coloca essa ferragem e a
    /// verificação avisa.
    pub itens: ItensPadrao,
    /// Fixação do fundo (decisão do Felipe: encaixado em rasgo).
    pub fundo: Fundo,
    pub montagem: Montagem,
    pub folgas: Folgas,
    /// Recuo da prateleira a partir da frente (proposta: 20 mm).
    pub recuo_prateleira: Medida,
    /// Base padrão (proposta: pés de 100 mm com rodapé de encaixe).
    pub base: Base,
    /// Largura das travessas do tampo (proposta do programador: 80 mm).
    pub largura_travessa: Medida,
    pub fita: RegraFita,
    pub limites: Limites,
    pub puxador: PosicaoPuxador,
}

impl Default for PadraoConstrutivo {
    fn default() -> Self {
        PadraoConstrutivo {
            juncao: JuncaoCaixa::MinifixCavilha,
            itens: ItensPadrao::default(),
            fundo: Fundo::Rasgo {
                recuo: Medida::de_decimos(180),
                profundidade: Medida::de_decimos(80),
                folga_largura: Medida::de_decimos(5),
            },
            montagem: Montagem::LateraisInteiras,
            folgas: Folgas::default(),
            recuo_prateleira: Medida::de_decimos(200),
            base: Base::Pes {
                altura: Medida::de_decimos(1000),
            },
            largura_travessa: Medida::de_decimos(800),
            fita: RegraFita::default(),
            limites: Limites::default(),
            puxador: PosicaoPuxador::default(),
        }
    }
}

/// Como as peças da caixa se unem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JuncaoCaixa {
    MinifixCavilha,
    Cavilha,
    Parafuso,
}

/// Itens do catálogo do projeto usados por padrão pelo motor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ItensPadrao {
    pub minifix: Option<Id<ItemFerragem>>,
    pub cavilha: Option<Id<ItemFerragem>>,
    pub parafuso: Option<Id<ItemFerragem>>,
    pub suporte_prateleira: Option<Id<ItemFerragem>>,
}

/// Fixação do fundo da caixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Fundo {
    /// Encaixado em rasgo nas laterais, base e tampo. O rasgo tem a largura (espessura) do
    /// fundo mais `folga_largura`, a `profundidade` dada, e fica a `recuo` da traseira.
    /// Contínuo, gerado pela receita, sem ferragem.
    Rasgo {
        recuo: Medida,
        profundidade: Medida,
        folga_largura: Medida,
    },
    /// Pregado ou parafusado por trás.
    Sobreposto,
}

/// Como a caixa é montada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Montagem {
    /// Laterais inteiras, base e tampo entre elas.
    LateraisInteiras,
}

/// Folgas das frentes (propostas: 3 mm entre portas, 1,5 mm em cada borda externa, 3 mm entre
/// frentes de gaveta).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Folgas {
    pub entre_portas: Medida,
    pub borda_externa: Medida,
    pub entre_gavetas: Medida,
}

impl Default for Folgas {
    fn default() -> Self {
        Folgas {
            entre_portas: Medida::de_decimos(30),
            borda_externa: Medida::de_decimos(15),
            entre_gavetas: Medida::de_decimos(30),
        }
    }
}

/// Quais bordas levam fita. A tradução de "frente" e "traseira" para C1, C2, L1 e L2 depende
/// de como o motor orienta cada peça e é feita pelo pacote `chapas`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BordasComFita {
    Nenhuma,
    /// Só a borda que fica para a frente do móvel.
    SoFrente,
    /// Todas menos a borda que fica para a traseira (três bordas).
    TodasMenosTraseira,
    /// As quatro bordas.
    Todas,
}

/// Regra de fita por papel (proposta: frentes nas 4 bordas, caixa só na borda da frente,
/// lateral à vista em 3 bordas; fita de 1 mm ou mais desconta da medida de corte).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraFita {
    pub frentes: BordasComFita,
    pub caixa: BordasComFita,
    pub lateral_a_vista: BordasComFita,
    /// A espessura da fita é descontada da medida de corte quando for maior ou igual a este
    /// valor. `None` = nunca desconta.
    pub desconta_a_partir_de: Option<Medida>,
}

impl Default for RegraFita {
    fn default() -> Self {
        RegraFita {
            frentes: BordasComFita::Todas,
            caixa: BordasComFita::SoFrente,
            lateral_a_vista: BordasComFita::TodasMenosTraseira,
            desconta_a_partir_de: Some(Medida::de_decimos(10)),
        }
    }
}

/// Vão livre máximo de prateleira para uma espessura de chapa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VaoMaximoPrateleira {
    pub espessura: Medida,
    pub vao_maximo: Medida,
}

/// Limites das verificações de fabricação.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Limites {
    /// Furo mais perto da borda que isto é aviso (proposta: 8 mm).
    pub distancia_minima_furo_borda: Medida,
    /// Vão máximo de prateleira por espessura (proposta: 900 mm em 15 mm, 1000 mm em 18 mm).
    /// Para uma espessura fora da lista vale a maior espessura listada que não passa dela.
    pub vao_maximo_prateleira: Vec<VaoMaximoPrateleira>,
    /// Porta mais larga que isto é aviso (proposta: 600 mm).
    pub largura_maxima_porta: Medida,
    /// Menor medida que o fornecedor de corte corta. `None` enquanto o fornecedor não for
    /// consultado (pendência do Felipe).
    pub medida_minima_peca: Option<Medida>,
}

impl Default for Limites {
    fn default() -> Self {
        Limites {
            distancia_minima_furo_borda: Medida::de_decimos(80),
            vao_maximo_prateleira: vec![
                VaoMaximoPrateleira {
                    espessura: Medida::de_decimos(150),
                    vao_maximo: Medida::de_decimos(9000),
                },
                VaoMaximoPrateleira {
                    espessura: Medida::de_decimos(180),
                    vao_maximo: Medida::de_decimos(10000),
                },
            ],
            largura_maxima_porta: Medida::de_decimos(6000),
            medida_minima_peca: None,
        }
    }
}

impl Limites {
    /// Vão máximo de prateleira para a espessura: o da maior espessura listada que não passa
    /// de `espessura`. `None` se a espessura for menor que todas as listadas.
    pub fn vao_maximo_para(&self, espessura: Medida) -> Option<Medida> {
        self.vao_maximo_prateleira
            .iter()
            .filter(|v| v.espessura <= espessura)
            .max_by_key(|v| v.espessura)
            .map(|v| v.vao_maximo)
    }
}

/// Posição do puxador na porta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PuxadorPorta {
    /// No canto oposto ao das dobradiças.
    CantoOpostoADobradica,
}

/// Posição do puxador na frente de gaveta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PuxadorGaveta {
    /// Centralizado na frente.
    Centralizado,
}

/// Posição padrão do puxador.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PosicaoPuxador {
    pub porta: PuxadorPorta,
    pub gaveta: PuxadorGaveta,
    /// Na porta, distância do eixo do puxador às bordas do canto (proposta do programador:
    /// 50 mm).
    pub distancia_da_borda: Medida,
}

impl Default for PosicaoPuxador {
    fn default() -> Self {
        PosicaoPuxador {
            porta: PuxadorPorta::CantoOpostoADobradica,
            gaveta: PuxadorGaveta::Centralizado,
            distancia_da_borda: Medida::de_decimos(500),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vao_maximo_por_espessura() {
        let l = Limites::default();
        assert_eq!(
            l.vao_maximo_para(Medida::de_decimos(150)),
            Some(Medida::de_decimos(9000))
        );
        assert_eq!(
            l.vao_maximo_para(Medida::de_decimos(160)),
            Some(Medida::de_decimos(9000))
        );
        assert_eq!(
            l.vao_maximo_para(Medida::de_decimos(250)),
            Some(Medida::de_decimos(10000))
        );
        assert_eq!(l.vao_maximo_para(Medida::de_decimos(60)), None);
    }
}
