//! Receita do móvel paramétrico (motor de caixa única configurável).

use serde::{Deserialize, Serialize};

use crate::catalogo::{ItemFerragem, Material};
use crate::id::Id;
use crate::medida::Medida;
use crate::padrao::PadraoConstrutivo;

/// Quantos níveis a árvore de vãos de uma receita pode ter (o vão da raiz conta 1). A
/// validação recusa mais que isto com [`Erro::VaosProfundosDemais`](crate::Erro::VaosProfundosDemais).
///
/// Dezesseis níveis de divisão é muito mais do que um móvel real usa; o limite existe para que
/// todo projeto aceito pela transação também abra do arquivo (o leitor de JSON recusa
/// aninhamento acima de 128 níveis, e cada nível de vão gasta 5) e para manter as descidas
/// recursivas pela árvore curtas.
pub const PROFUNDIDADE_MAXIMA_VAOS: usize = 16;

/// Receita de um móvel: a caixa, o interior e as frentes, com a cópia do padrão construtivo.
///
/// **Nós.** Cada vão do interior, cada item de vão e cada frente recebe um número de nó tirado
/// de `proximo_no`, que só cresce: número de nó nunca é reaproveitado no móvel. A transação
/// exige números únicos e menores que `proximo_no`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Receita {
    /// Versão do motor que gerou as chapas gravadas.
    pub motor: u32,
    pub caixa: Caixa,
    pub interior: Vao,
    pub frentes: Vec<Frente>,
    /// Cópia do padrão da empresa no momento da criação.
    pub padrao: PadraoConstrutivo,
    /// Próximo número de nó livre.
    pub proximo_no: u32,
}

impl Receita {
    /// Todos os números de nó usados (vãos, itens e frentes), na ordem em que aparecem.
    pub fn nos(&self) -> Vec<u32> {
        let mut nos = Vec::new();
        self.interior.coletar_nos(&mut nos);
        nos.extend(self.frentes.iter().map(|f| f.no));
        nos
    }

    /// Números de nó dos vãos (os que uma frente pode cobrir).
    pub fn nos_de_vao(&self) -> Vec<u32> {
        let mut nos = Vec::new();
        self.interior.coletar_nos_de_vao(&mut nos);
        nos
    }
}

/// A caixa do móvel. A espessura de cada chapa vem do material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Caixa {
    pub largura: Medida,
    /// Sem os pés ou o rodapé.
    pub altura: Medida,
    /// Sem a porta.
    pub profundidade: Medida,
    /// Material do tipo chapa das peças da caixa.
    pub material_caixa: Id<Material>,
    /// Material do tipo chapa do fundo.
    pub material_fundo: Id<Material>,
    /// Material do tipo chapa das frentes.
    pub material_frente: Id<Material>,
    /// Fita (material do tipo fita) que o motor aplica nas peças da caixa.
    pub material_fita_caixa: Option<Id<Material>>,
    /// Fita (material do tipo fita) que o motor aplica nas frentes.
    pub material_fita_frente: Option<Id<Material>>,
    pub tampo: Tampo,
    pub base: Base,
    /// Esquerda, direita: define fita e tamponamento.
    pub lateral_a_vista: [bool; 2],
}

/// Como a caixa fecha em cima.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Tampo {
    /// Tampo inteiro.
    Inteiro,
    /// Travessas frontal e traseira, para receber tampo de pedra ou MDF por cima.
    Travessas { largura: Medida },
    /// Sem tampo.
    Nenhum,
}

/// Como a caixa apoia embaixo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Base {
    /// Pés reguláveis, com rodapé de encaixe na frente, recuado `recuo_rodape` da frente da
    /// caixa (a altura do rodapé é a dos pés).
    Pes {
        altura: Medida,
        recuo_rodape: Medida,
    },
    /// Rodapé de chapa recuado da frente.
    Rodape { altura: Medida, recuo: Medida },
    /// Direto no chão.
    Chao,
    /// Preso na parede (aéreo).
    Suspenso,
}

/// Um vão do interior: livre (com itens) ou dividido em partes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vao {
    pub no: u32,
    pub conteudo: Conteudo,
}

impl Vao {
    fn coletar_nos(&self, nos: &mut Vec<u32>) {
        nos.push(self.no);
        match &self.conteudo {
            Conteudo::Livre(itens) => nos.extend(itens.iter().map(Item::no)),
            Conteudo::Dividido { partes, .. } => {
                for parte in partes {
                    parte.vao.coletar_nos(nos);
                }
            }
        }
    }

    fn coletar_nos_de_vao(&self, nos: &mut Vec<u32>) {
        nos.push(self.no);
        if let Conteudo::Dividido { partes, .. } = &self.conteudo {
            for parte in partes {
                parte.vao.coletar_nos_de_vao(nos);
            }
        }
    }

    /// Quantos níveis de vão há a partir deste (este conta 1; um vão dividido soma o nível
    /// da parte mais funda). Ver
    /// [`PROFUNDIDADE_MAXIMA_VAOS`](crate::PROFUNDIDADE_MAXIMA_VAOS).
    pub fn profundidade(&self) -> usize {
        match &self.conteudo {
            Conteudo::Livre(_) => 1,
            Conteudo::Dividido { partes, .. } => {
                1 + partes
                    .iter()
                    .map(|p| p.vao.profundidade())
                    .max()
                    .unwrap_or(0)
            }
        }
    }
}

/// Uma parte de um vão dividido: o tamanho dela e o vão que ela forma.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parte {
    pub tamanho: Tamanho,
    pub vao: Vao,
}

impl Parte {
    pub fn nova(tamanho: Tamanho, vao: Vao) -> Self {
        Parte { tamanho, vao }
    }
}

/// O que há dentro de um vão.
///
/// No JSON: `{"tipo": "livre", "valor": [...]}` ou
/// `{"tipo": "dividido", "valor": {"sentido": ..., "partes": [{"tamanho": ..., "vao": ...}]}}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum Conteudo {
    Livre(Vec<Item>),
    /// Partes na ordem: da esquerda para a direita (vertical) ou de cima para baixo
    /// (horizontal). A sobra do arredondamento vai para a última parte.
    Dividido {
        sentido: Sentido,
        partes: Vec<Parte>,
    },
}

/// Sentido da divisão de um vão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sentido {
    /// Divisórias verticais: as partes ficam lado a lado, ao longo da largura.
    Vertical,
    /// Divisões horizontais: as partes ficam empilhadas, ao longo da altura.
    Horizontal,
}

/// Tamanho de uma parte: fixo, ou uma proporção da sobra (peso relativo entre as partes
/// proporcionais).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum Tamanho {
    Fixo(Medida),
    Proporcao(u16),
}

/// Item colocado num vão livre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Item {
    /// Prateleira fixa; `altura` é a posição da face de cima, a partir do fundo do vão.
    PrateleiraFixa { no: u32, altura: Tamanho },
    /// Prateleiras reguláveis distribuídas por igual; `recuo` a partir da frente.
    PrateleirasRegulaveis {
        no: u32,
        quantidade: u8,
        recuo: Medida,
    },
    /// Gaveteiro; frentes de cima para baixo, a sobra vai para a última. `puxador` vai
    /// centralizado em cada frente de gaveta (`None` = sem puxador, a não ser que a frente que
    /// cobre exatamente este vão traga um).
    Gaveteiro {
        no: u32,
        frentes: Vec<Tamanho>,
        corredica: Id<ItemFerragem>,
        puxador: Option<Id<ItemFerragem>>,
    },
}

impl Item {
    /// Número de nó do item.
    pub const fn no(&self) -> u32 {
        match self {
            Item::PrateleiraFixa { no, .. }
            | Item::PrateleirasRegulaveis { no, .. }
            | Item::Gaveteiro { no, .. } => *no,
        }
    }
}

/// Uma frente que cobre um ou mais vãos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frente {
    pub no: u32,
    /// Nós de vão cobertos por esta frente (precisam existir no interior).
    pub cobre: Vec<u32>,
    pub tipo: TipoFrente,
    pub sobreposicao: Sobreposicao,
    pub dobradica: Option<Id<ItemFerragem>>,
    pub puxador: Option<Id<ItemFerragem>>,
    /// Pistão a gás (articulador) da frente basculante: um em cada lateral. Só a frente
    /// basculante usa; ausente no JSON vale `None`, e `None` não é gravado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pistao: Option<Id<ItemFerragem>>,
}

/// Lado de uma porta, definido pelo lado das dobradiças (visto de frente).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoPorta {
    Esquerda,
    Direita,
}

/// Tipo de frente.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum TipoFrente {
    /// Porta de abrir, com as dobradiças do lado indicado.
    Porta {
        lado: LadoPorta,
    },
    ParDePortas,
    Basculante,
    Fixa,
    /// Vão aberto, sem frente.
    Aberto,
}

/// Como a frente fica em relação à caixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sobreposicao {
    Total,
    Meia,
    Embutida,
}
