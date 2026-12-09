//! Motor de caixa: a receita vira chapas, ferragens e usinagens, sempre na mesma ordem.
//!
//! # Ordem do cálculo (fixa)
//!
//! 1. A receita gera as chapas da caixa, do interior e das frentes, cada uma com sua chave
//!    estável ([`construcao`], [`caixa`], [`interior`], [`frentes`], [`gaveteiro`]). Com canto
//!    aberto compatível (F2c), entre a construção de todos os trechos e a junção das peças, a
//!    prateleira do trecho que passa vira prateleira de canto e o trecho que para tem reforço no
//!    lugar da lateral da ponta ([`canto`]).
//! 2. Os ajustes manuais de chapa são reaplicados ([`ajustes`]).
//! 3. As ferragens são colocadas pelas regras, com desvio de colisão: junções da caixa,
//!    dobradiças, pistões, corrediças, suportes de prateleira, trilhos e roldanas das portas de
//!    correr, puxadores ([`ferragens`]).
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
pub mod arremate;
pub mod caixa;
pub mod canto;
pub mod chaves;
pub mod conflitos;
pub mod construcao;
pub mod correr;
pub mod diagonal;
pub mod ferragens;
pub mod frentes;
pub mod gaveteiro;
mod intencao;
pub mod interior;
pub mod orientacoes;
pub mod tamponamento;
pub mod usinagens;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use modelo::{
    Ajuste, Alvo, Chapa, Chave, ChaveFerragem, FerragemAplicada, Id, Material, Medida, Movel,
    Origem, OrigemUsinagem, Receita, Transformacao, Uuid,
};
use serde::{Deserialize, Serialize};

use crate::catalogo::Catalogo;
use crate::geometria::ChapaNoEspaco;
use crate::ids::FonteIds;
use crate::pendencia::{CodigoPendencia, Pendencia};
use crate::regras;

pub use chaves::{TipoFerragem, chave_ferragem};
pub use interior::GeometriaDoVao;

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

/// O que a receita gera, para achar ajuste órfão (`CH017`) e o que falta no projeto (`CH020`,
/// `CH023`). É o mesmo tipo que a verificação recebe da
/// [`PrevisaoDeChaves`](crate::verificacao::PrevisaoDeChaves), e o motor usa a mesma previsão
/// para os órfãos que devolve.
///
/// - `chapas`: as chaves que a receita gera **antes** dos ajustes (uma chapa suprimida por
///   ajuste continua aqui, para que os outros ajustes dela não fiquem órfãos).
/// - `ferragens`: as chaves que as regras colocam sobre as chapas **depois** dos ajustes de
///   chapa (uma base com a profundidade fixada em 380 tem 2 minifix, não 3) e antes dos
///   ajustes de ferragem.
/// - `suprimidas`: as chapas suprimidas por ajuste. O ajuste de ferragem que une uma delas não
///   é órfão (a ferragem volta se a chapa voltar).
/// - `juncoes`: as junções estruturais da caixa (a chapa que recebe, a que chega) que a
///   receita prevê entre chapas que existem depois dos ajustes de chapa: lateral com base,
///   tampo ou travessa, divisória, prateleira fixa. Toda uma precisa de ao menos uma ferragem
///   de junção (`CH020`).
/// - `pendencias`: o que a geração não resolveu. Na [`PrevisaoDoMotor`], as de [`gerar`]
///   inteiro (as mesmas que o recálculo relataria); em [`chaves_previstas`], as dos passos 1
///   a 3. A verificação transforma as de "não foi gerado" em erro (`CH026`).
/// - `erro_geracao`: o motor não gera o móvel (o [`ErroGeracao`] em texto); os demais campos
///   ficam vazios. A verificação dá `CH026` no móvel.
/// - `recalculo_muda`: se recalcular o móvel agora mudaria o projeto (o que
///   [`comparar_movel`](crate::comparar_movel) mostraria, fora a versão do motor). `None`
///   quando não foi avaliado ([`chaves_previstas`] não olha o projeto). A verificação dá
///   `CH027` quando é `Some(true)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChavesPrevistas {
    pub chapas: BTreeSet<Chave>,
    pub ferragens: BTreeSet<ChaveFerragem>,
    pub suprimidas: BTreeSet<Chave>,
    pub juncoes: BTreeSet<(Chave, Chave)>,
    pub pendencias: Vec<Pendencia>,
    pub recalculo_muda: Option<bool>,
    pub erro_geracao: Option<String>,
}

impl ChavesPrevistas {
    /// Se o alvo do ajuste existe entre as chaves previstas (ver o tipo).
    pub fn contem(&self, alvo: &Alvo) -> bool {
        match alvo {
            Alvo::Chapa(c) => self.chapas.contains(c),
            Alvo::Ferragem(c) => {
                self.ferragens.contains(c)
                    || std::iter::once(&c.chapas.primeira)
                        .chain(c.chapas.segunda.as_ref())
                        .any(|k| self.suprimidas.contains(k))
            }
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
    /// O erro de um trecho de um móvel com mais de um trecho (L ou U): diz qual trecho falhou. Só
    /// aparece com mais de um trecho; com um trecho o erro é o de sempre.
    NoTrecho {
        trecho: usize,
        erro: Box<ErroGeracao>,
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
            ErroGeracao::NoTrecho { trecho, erro } => {
                write!(f, "trecho {}: {erro}", modelo::nome_do_trecho(*trecho))
            }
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

/// Os passos 1 a 3 (receita, ajustes de chapa, ferragens pelas regras), comuns a [`gerar`] e
/// a [`chaves_previstas`]: a previsão de chaves sai daqui nos dois casos.
struct Etapas {
    /// Chaves geradas pela receita antes dos ajustes.
    antes: BTreeSet<Chave>,
    /// As peças depois dos ajustes de chapa.
    pecas: BTreeMap<Chave, construcao::Peca>,
    geos: BTreeMap<Chave, ChapaNoEspaco>,
    planos: Vec<ferragens::Plano>,
    juncoes: BTreeSet<(Chave, Chave)>,
    pendencias: Vec<Pendencia>,
    /// Giro final das peças do canto diagonal (onda 3, 2.6), que substitui o do trecho.
    giros: BTreeMap<Chave, Transformacao>,
}

impl Etapas {
    fn previstas(&self) -> ChavesPrevistas {
        ChavesPrevistas {
            chapas: self.antes.clone(),
            ferragens: self.planos.iter().map(|p| p.chave.clone()).collect(),
            suprimidas: self
                .antes
                .iter()
                .filter(|k| !self.pecas.contains_key(*k))
                .cloned()
                .collect(),
            juncoes: self.juncoes.clone(),
            pendencias: self.pendencias.clone(),
            recalculo_muda: None,
            erro_geracao: None,
        }
    }
}

fn etapas(
    movel: Id<Movel>,
    receita: &Receita,
    ajustes: &[Ajuste],
    catalogo: &dyn Catalogo,
) -> Result<Etapas, ErroGeracao> {
    // 1. Receita.
    let base = construcao::construir(movel, receita, catalogo)?;
    let mut pendencias = base.pendencias;
    let antes: BTreeSet<Chave> = base.pecas.keys().cloned().collect();
    let mut pecas = base.pecas;
    let giros = base.giros;

    // 2. Ajustes de chapa.
    ajustes::chapas(&mut pecas, ajustes, catalogo, &mut pendencias);
    let geos = geometrias(&pecas, &mut pendencias);

    // 3. Ferragens pelas regras, sobre a geometria final das chapas.
    let mut planejador = ferragens::Planejador {
        catalogo,
        padrao: &receita.padrao,
        geos: &geos,
        ocupacao: usinagens::rasgos(receita, &geos),
        planos: Vec::new(),
        pendencias: Vec::new(),
    };
    planejador.planejar(&base.intencoes);
    let planos = planejador.planos;
    pendencias.extend(planejador.pendencias);
    let juncoes = base
        .intencoes
        .iter()
        .filter_map(|i| match i {
            intencao::Intencao::Juncao { a, b }
                if pecas.contains_key(a) && pecas.contains_key(b) =>
            {
                Some((a.clone(), b.clone()))
            }
            _ => None,
        })
        .collect();
    Ok(Etapas {
        antes,
        pecas,
        geos,
        planos,
        juncoes,
        pendencias,
        giros,
    })
}

/// A geometria de todos os vãos da receita (de todos os trechos), como o motor os calcula, em
/// ordem de trecho e de número de nó. Só o passo 1 do cálculo (nenhuma ferragem é planejada).
/// Os vãos de dentro de uma divisão que o motor não consegue posicionar (ela não cabe, por
/// exemplo) **não** aparecem, e o próprio vão dividido sim: o motor relata a pendência em
/// [`gerar`].
pub fn geometria_dos_vaos(
    receita: &Receita,
    catalogo: &dyn Catalogo,
) -> Result<Vec<GeometriaDoVao>, ErroGeracao> {
    let mut vaos = construcao::construir(Id::de_uuid(Uuid::nil()), receita, catalogo)?.vaos;
    vaos.sort_by_key(|v| (v.trecho, v.no));
    Ok(vaos)
}

/// O que a receita gera, com os ajustes dados (ver [`ChavesPrevistas`]). Um ajuste cujo alvo
/// não está aqui é órfão.
pub fn chaves_previstas(
    receita: &Receita,
    ajustes: &[Ajuste],
    catalogo: &dyn Catalogo,
) -> Result<ChavesPrevistas, ErroGeracao> {
    Ok(etapas(Id::de_uuid(Uuid::nil()), receita, ajustes, catalogo)?.previstas())
}

/// A previsão das verificações feita pelo motor: uma geração só ([`gerar`] com os ajustes do
/// móvel, o catálogo gravado no projeto e os identificadores que já existem) dá as chaves
/// previstas, as pendências e se o recálculo mudaria o projeto (ver [`ChavesPrevistas`]).
/// Receita que o motor não consegue gerar (material ausente, espessura inválida) dá a previsão
/// com o [`ErroGeracao`] em `erro_geracao`, que a verificação transforma em erro (`CH026`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrevisaoDoMotor;

/// A instância usada pelo contexto padrão da verificação.
pub(crate) static PREVISAO_DO_MOTOR: PrevisaoDoMotor = PrevisaoDoMotor;

impl crate::verificacao::PrevisaoDeChaves for PrevisaoDoMotor {
    fn prever(
        &self,
        projeto: &modelo::Projeto,
        id: Id<Movel>,
        movel: &Movel,
    ) -> Option<ChavesPrevistas> {
        let receita = movel.receita.as_ref()?;
        let (chapas_existentes, ferragens_existentes) = crate::aplicacao::existentes(projeto, id);
        // Os identificadores novos só saem para chaves que não existem, e aí o recálculo já
        // muda o projeto: a fonte não influi no resultado.
        let geracao = gerar_com_previsao(
            &Entrada {
                movel: id,
                receita,
                ajustes: &movel.ajustes,
                catalogo: projeto,
                chapas_existentes: &chapas_existentes,
                ferragens_existentes: &ferragens_existentes,
            },
            &mut crate::ids::IdsSequenciais::novo(0),
        );
        let (ger, mut previstas) = match geracao {
            Ok(g) => g,
            Err(e) => {
                return Some(ChavesPrevistas {
                    erro_geracao: Some(e.to_string()),
                    ..ChavesPrevistas::default()
                });
            }
        };
        previstas.recalculo_muda = Some(crate::aplicacao::recalculo_muda(
            projeto,
            id,
            &ger,
            (&chapas_existentes, &ferragens_existentes),
        ));
        Some(previstas)
    }
}

/// O motor de caixa (ver a [ordem do cálculo](self)).
pub fn gerar(entrada: &Entrada<'_>, ids: &mut dyn FonteIds) -> Result<Geracao, ErroGeracao> {
    gerar_com_previsao(entrada, ids).map(|(g, _)| g)
}

/// [`gerar`] e as chaves previstas da mesma geração (as mesmas etapas), com todas as
/// pendências dela.
pub(crate) fn gerar_com_previsao(
    entrada: &Entrada<'_>,
    ids: &mut dyn FonteIds,
) -> Result<(Geracao, ChavesPrevistas), ErroGeracao> {
    let et = etapas(
        entrada.movel,
        entrada.receita,
        entrada.ajustes,
        entrada.catalogo,
    )?;
    let mut previstas = et.previstas();
    let ajustes_orfaos: Vec<usize> = entrada
        .ajustes
        .iter()
        .enumerate()
        .filter(|(_, a)| !previstas.contem(&a.alvo))
        .map(|(i, _)| i)
        .collect();
    let Etapas {
        mut pecas,
        geos,
        mut planos,
        mut pendencias,
        giros,
        ..
    } = et;

    // 4. Ajustes de ferragem.
    ajustes::ferragens(
        &mut planos,
        entrada.ajustes,
        entrada.catalogo,
        &mut pendencias,
    );
    planos.sort_by(|a, b| a.chave.cmp(&b.chave));
    // O `dedup_by` descarta sem aviso a ferragem de chave repetida: a chave tem de ser única
    // (o índice do vão ou da peça a diferencia; ver `chaves`).
    debug_assert!(
        planos.windows(2).all(|p| p[0].chave != p[1].chave),
        "chave de ferragem repetida: o dedup descartaria uma ferragem"
    );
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
        // A ferragem cuja regra não se aplica não é gravada (sairia sem furo): o motor relata a
        // pendência e a verificação acusa a ferragem prevista que falta (`CH023`).
        let Some(item) = entrada.catalogo.item(plano.item) else {
            pendencias.push(Pendencia::nova(
                CodigoPendencia::FerragemNaoAplicada,
                Some(plano.chave.clone()),
                "o item da ferragem não está no catálogo do projeto; ela não foi colocada"
                    .to_string(),
            ));
            continue;
        };
        match regras::calcular(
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
            Err(e) => {
                pendencias.push(Pendencia::nova(
                    CodigoPendencia::FerragemNaoAplicada,
                    Some(plano.chave.clone()),
                    format!(
                        "a regra \"{}\" não pôde ser aplicada: {e}; a ferragem não foi colocada",
                        item.nome
                    ),
                ));
                continue;
            }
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

    // Cada trecho saiu reto: o canto gira e posiciona as peças dele no fim (F2a). A peça do canto
    // diagonal leva o giro dela (onda 3, 2.6), que já tem a transformação do trecho dentro.
    let transformacoes = canto::transformacoes(entrada.receita);
    for (k, p) in &mut pecas {
        if let Some(giro) = giros.get(k) {
            p.chapa.posicao = giro.compor(&p.chapa.posicao);
            continue;
        }
        let do_trecho = transformacoes
            .get(usize::from(k.trecho))
            .copied()
            .unwrap_or_else(Transformacao::identidade);
        p.chapa.posicao = canto::posicionar(&do_trecho, &p.chapa.posicao);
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
    previstas.pendencias.clone_from(&pendencias);
    Ok((
        Geracao {
            chapas,
            ferragens: ferragens_saida,
            ajustes_orfaos,
            pendencias,
        },
        previstas,
    ))
}
