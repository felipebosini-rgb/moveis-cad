//! Motor de caixa: a receita vira chapas, ferragens e usinagens, sempre na mesma ordem.
//!
//! # Ordem do cálculo (fixa)
//!
//! 1. A receita gera as chapas da caixa, do interior e das frentes, cada uma com sua chave
//!    estável ([`construcao`], [`caixa`], [`interior`], [`frentes`], [`gaveteiro`]).
//! 2. Os ajustes manuais de chapa são reaplicados ([`ajustes`]).
//! 3. As ferragens são colocadas pelas regras, com desvio de colisão: junções da caixa,
//!    dobradiças, corrediças, suportes de prateleira, puxadores ([`ferragens`]).
//! 4. Os ajustes manuais de ferragem são reaplicados.
//! 5. Cada ferragem gera as suas usinagens nas chapas que une (origem `Ferragem(id)`); o
//!    rasgo do fundo vem da receita (origem `Receita`, [`usinagens`]).
//! 6. As usinagens manuais (`UsinagemExtra`) são acrescentadas com origem `Manual`.
//!
//! Por fim, a peça que não sai da chapa inteira do material (a conta do `CH001`) vira a
//! pendência [`MaiorQueAChapa`](CodigoPendencia::MaiorQueAChapa).
//!
//! (O passo 7, verificações de fabricação, é do módulo `verificacao`.)
//!
//! # Determinismo
//!
//! [`gerar`] é pura. A mesma chave mantém o mesmo identificador (mapas de chaves existentes
//! na [`Entrada`]); os identificadores novos são pedidos à [`FonteIds`] na ordem das chaves
//! (chapas, depois ferragens). A saída vem ordenada por chave.

pub mod ajustes;
pub mod arranjo;
pub mod caixa;
pub mod chaves;
pub mod construcao;
pub mod ferragens;
pub mod frentes;
pub mod gaveteiro;
mod intencao;
pub mod interior;
pub mod orientacoes;
pub mod usinagens;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use modelo::{
    Ajuste, Alvo, Chapa, Chave, ChaveFerragem, FerragemAplicada, Id, Material, Medida, Movel,
    Origem, OrigemUsinagem, Receita, Uuid,
};
use serde::{Deserialize, Serialize};

use crate::catalogo::Catalogo;
use crate::geometria::ChapaNoEspaco;
use crate::ids::FonteIds;
use crate::pendencia::{CodigoPendencia, Pendencia};
use crate::regras;

pub use chaves::{TipoFerragem, chave_ferragem};

/// O que o motor recebe.
pub struct Entrada<'a> {
    pub movel: Id<Movel>,
    pub receita: &'a Receita,
    /// Os ajustes do móvel, na ordem gravada (os índices de órfãos se referem a ela).
    pub ajustes: &'a [Ajuste],
    /// Materiais e itens de ferragem do projeto.
    pub catalogo: &'a dyn Catalogo,
    /// Chapas que já existem: a mesma chave mantém o mesmo identificador.
    pub chapas_existentes: &'a BTreeMap<Chave, Id<Chapa>>,
    /// Ferragens que já existem: a mesma chave mantém o mesmo identificador.
    pub ferragens_existentes: &'a BTreeMap<ChaveFerragem, Id<FerragemAplicada>>,
}

/// Uma chapa gerada, com o identificador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChapaGerada {
    pub id: Id<Chapa>,
    pub chapa: Chapa,
}

/// Uma ferragem gerada, com o identificador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FerragemGerada {
    pub id: Id<FerragemAplicada>,
    pub ferragem: FerragemAplicada,
}

/// O resultado do motor: chapas e ferragens completas, em ordem de chave; os índices dos
/// ajustes órfãos; e o que o motor não resolveu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geracao {
    pub chapas: Vec<ChapaGerada>,
    pub ferragens: Vec<FerragemGerada>,
    /// Índices (em `Entrada::ajustes`) dos ajustes cujo alvo a receita não gera. Ficam
    /// guardados no móvel e voltam a valer se a peça reaparecer.
    pub ajustes_orfaos: Vec<usize>,
    pub pendencias: Vec<Pendencia>,
}

/// As chaves que a receita gera antes dos ajustes (serve para achar ajuste órfão). É o mesmo
/// tipo que a verificação recebe da [`PrevisaoDeChaves`](crate::verificacao::PrevisaoDeChaves).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChavesPrevistas {
    pub chapas: BTreeSet<Chave>,
    pub ferragens: BTreeSet<ChaveFerragem>,
}

impl ChavesPrevistas {
    /// Se o alvo do ajuste existe entre as chaves previstas.
    pub fn contem(&self, alvo: &Alvo) -> bool {
        match alvo {
            Alvo::Chapa(c) => self.chapas.contains(c),
            Alvo::Ferragem(c) => self.ferragens.contains(c),
        }
    }
}

/// Erro que impede a geração inteira (o resto vira [`Pendencia`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroGeracao {
    /// Um material da caixa não está no catálogo do projeto.
    MaterialAusente {
        campo: &'static str,
        material: Id<Material>,
    },
    /// Um material da caixa não é do tipo chapa.
    MaterialNaoEChapa {
        campo: &'static str,
        material: Id<Material>,
    },
    /// Espessura zero, negativa ou fora do múltiplo de 0,1 mm.
    EspessuraInvalida {
        campo: &'static str,
        espessura: Medida,
    },
}

impl fmt::Display for ErroGeracao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroGeracao::MaterialAusente { campo, material } => write!(
                f,
                "o material {material} de {campo} não está no catálogo do projeto"
            ),
            ErroGeracao::MaterialNaoEChapa { campo, material } => {
                write!(f, "o material {material} de {campo} não é uma chapa")
            }
            ErroGeracao::EspessuraInvalida { campo, espessura } => write!(
                f,
                "a espessura {espessura} do material de {campo} precisa ser positiva e múltiplo de 0,1 mm"
            ),
        }
    }
}

impl std::error::Error for ErroGeracao {}

/// Geometria de cada peça; peça fora de 90° não deveria acontecer (relata e tira).
fn geometrias(
    pecas: &BTreeMap<Chave, construcao::Peca>,
    pend: &mut Vec<Pendencia>,
) -> BTreeMap<Chave, ChapaNoEspaco> {
    let mut g = BTreeMap::new();
    for (k, p) in pecas {
        match ChapaNoEspaco::de_chapa(&p.chapa) {
            Ok(geo) => {
                g.insert(k.clone(), geo);
            }
            Err(e) => pend.push(Pendencia::nova(
                CodigoPendencia::RegraNaoServe,
                Some(k.clone()),
                e.to_string(),
            )),
        }
    }
    g
}

/// Passo 3 sobre as peças dadas.
fn planejar_com<'a>(
    receita: &'a Receita,
    catalogo: &'a dyn Catalogo,
    intencoes: &[intencao::Intencao],
    geos: &'a BTreeMap<Chave, ChapaNoEspaco>,
) -> ferragens::Planejador<'a> {
    let mut p = ferragens::Planejador {
        catalogo,
        padrao: &receita.padrao,
        geos,
        ocupacao: usinagens::rasgos(receita, geos),
        planos: Vec::new(),
        pendencias: Vec::new(),
    };
    p.planejar(intencoes);
    p
}

fn previstas_de(c: &construcao::Construcao<'_>) -> ChavesPrevistas {
    let mut descarte = Vec::new();
    let geos = geometrias(&c.pecas, &mut descarte);
    let p = planejar_com(c.receita, c.catalogo, &c.intencoes, &geos);
    ChavesPrevistas {
        chapas: c.pecas.keys().cloned().collect(),
        ferragens: p.planos.iter().map(|p| p.chave.clone()).collect(),
    }
}

/// As chaves de chapa e de ferragem que a receita gera **antes dos ajustes**. Um ajuste cujo
/// alvo não está aqui é órfão.
pub fn chaves_previstas(
    receita: &Receita,
    catalogo: &dyn Catalogo,
) -> Result<ChavesPrevistas, ErroGeracao> {
    let c = construcao::construir(Id::de_uuid(Uuid::nil()), receita, catalogo)?;
    Ok(previstas_de(&c))
}

/// A previsão de chaves das verificações feita pelo motor: [`chaves_previstas`] com o catálogo
/// gravado no projeto (as cópias dos materiais e itens de ferragem). Receita que o motor não
/// consegue gerar (material ausente, espessura inválida) dá `None`, e o ajuste órfão não é
/// avaliado nesse móvel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrevisaoDoMotor;

impl crate::verificacao::PrevisaoDeChaves for PrevisaoDoMotor {
    fn prever(&self, projeto: &modelo::Projeto, movel: &Movel) -> Option<ChavesPrevistas> {
        let receita = movel.receita.as_ref()?;
        chaves_previstas(receita, projeto).ok()
    }
}

/// O motor de caixa (ver a [ordem do cálculo](self)).
pub fn gerar(entrada: &Entrada<'_>, ids: &mut dyn FonteIds) -> Result<Geracao, ErroGeracao> {
    let base = construcao::construir(entrada.movel, entrada.receita, entrada.catalogo)?;
    let previstas = previstas_de(&base);
    let ajustes_orfaos: Vec<usize> = entrada
        .ajustes
        .iter()
        .enumerate()
        .filter(|(_, a)| !previstas.contem(&a.alvo))
        .map(|(i, _)| i)
        .collect();

    let mut pendencias = base.pendencias.clone();
    let mut pecas = base.pecas.clone();

    // 2. Ajustes de chapa.
    ajustes::chapas(
        &mut pecas,
        entrada.ajustes,
        entrada.catalogo,
        &mut pendencias,
    );
    let geos = geometrias(&pecas, &mut pendencias);

    // 3. Ferragens pelas regras.
    let planejador = planejar_com(entrada.receita, entrada.catalogo, &base.intencoes, &geos);
    pendencias.extend(planejador.pendencias);
    let mut planos = planejador.planos;

    // 4. Ajustes de ferragem.
    ajustes::ferragens(
        &mut planos,
        entrada.ajustes,
        entrada.catalogo,
        &mut pendencias,
    );
    planos.sort_by(|a, b| a.chave.cmp(&b.chave));
    planos.dedup_by(|b, a| a.chave == b.chave);

    // Identificadores: a mesma chave mantém o mesmo; os novos em ordem de chave.
    let ids_chapa: BTreeMap<Chave, Id<Chapa>> = pecas
        .keys()
        .map(|k| {
            let id = entrada
                .chapas_existentes
                .get(k)
                .copied()
                .unwrap_or_else(|| Id::de_uuid(ids.novo_uuid()));
            (k.clone(), id)
        })
        .collect();
    let ids_ferragem: Vec<Id<FerragemAplicada>> = planos
        .iter()
        .map(|p| {
            entrada
                .ferragens_existentes
                .get(&p.chave)
                .copied()
                .unwrap_or_else(|| Id::de_uuid(ids.novo_uuid()))
        })
        .collect();

    // 5. Usinagens: rasgo do fundo, depois as das ferragens.
    for (k, us) in usinagens::rasgos(entrada.receita, &geos) {
        if let Some(p) = pecas.get_mut(&k) {
            p.chapa.usinagens.extend(us);
        }
    }
    let mut ferragens_saida = Vec::new();
    for (plano, id) in planos.iter().zip(ids_ferragem) {
        let pecas_geo: Option<Vec<ChapaNoEspaco>> =
            plano.chapas.iter().map(|c| geos.get(c).copied()).collect();
        let chapas_ids: Option<Vec<Id<Chapa>>> = plano
            .chapas
            .iter()
            .map(|c| ids_chapa.get(c).copied())
            .collect();
        let (Some(pecas_geo), Some(chapas_ids)) = (pecas_geo, chapas_ids) else {
            continue;
        };
        match entrada.catalogo.item(plano.item) {
            None => pendencias.push(Pendencia::nova(
                CodigoPendencia::ItemAusente,
                Some(plano.chave.clone()),
                "o item da ferragem não está no catálogo do projeto".to_string(),
            )),
            Some(item) => match regras::calcular(
                &item.regra,
                &pecas_geo,
                plano.posicao,
                plano.afastamento,
                plano.faixa,
                OrigemUsinagem::Ferragem(id),
            ) {
                Ok(calc) => {
                    for (i, u) in calc.usinagens {
                        if let Some(p) = plano.chapas.get(i).and_then(|k| pecas.get_mut(k)) {
                            p.chapa.usinagens.push(u);
                        }
                    }
                }
                Err(e) => pendencias.push(Pendencia::nova(
                    CodigoPendencia::RegraNaoServe,
                    Some(plano.chave.clone()),
                    format!("a regra \"{}\" não pôde ser aplicada: {e}", item.nome),
                )),
            },
        }
        ferragens_saida.push(FerragemGerada {
            id,
            ferragem: FerragemAplicada {
                movel: entrada.movel,
                item: plano.item,
                origem: Origem::Gerada {
                    chave: plano.chave.clone(),
                },
                chapas: chapas_ids,
                posicao: plano.posicao,
                afastamento: plano.afastamento,
                comprimento_nominal: plano.comprimento_nominal,
                etiquetas: Vec::new(),
            },
        });
    }

    // 6. Usinagens manuais.
    ajustes::usinagens_extras(&mut pecas, entrada.ajustes);

    // Peça que não sai da chapa inteira (a mesma conta do `CH001`): a receita pede o
    // impossível (uma gaveta de 2 m de altura, um vão maior que a chapa); relata.
    let buscar = |id: Id<Material>| entrada.catalogo.material(id);
    for (k, p) in &pecas {
        if crate::verificacao::pecas::maior_que_a_chapa_inteira(
            &buscar,
            &entrada.receita.padrao,
            &p.chapa,
        ) {
            pendencias.push(Pendencia::nova(
                CodigoPendencia::MaiorQueAChapa,
                Some(k.clone()),
                format!(
                    "a peça de {} × {} não sai da chapa inteira do material (contando o veio \
                     e o refilo); reduza o móvel ou divida o vão",
                    p.chapa.comprimento, p.chapa.largura
                ),
            ));
        }
    }

    let chapas = pecas
        .into_iter()
        .filter_map(|(k, p)| {
            ids_chapa.get(&k).map(|id| ChapaGerada {
                id: *id,
                chapa: p.chapa,
            })
        })
        .collect();
    Ok(Geracao {
        chapas,
        ferragens: ferragens_saida,
        ajustes_orfaos,
        pendencias,
    })
}
