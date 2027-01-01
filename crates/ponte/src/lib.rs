//! Ponte: confere o projeto do arquiteto contra os móveis e lista as diferenças. Sem tela e sem
//! leitura de disco.
//!
//! [`conferir`] recebe o projeto, a função que devolve o índice de blocos de cada remessa ativa e a
//! tolerância (de 0 a 1000 mm). Devolve as diferenças na ordem fixa: medida, posição, vão no
//! conjunto, falta fazer, a mais e sem bloco; dentro de cada tipo, pela ordem das tabelas. Cada
//! diferença leva uma impressão (SHA-256 dos valores e do que identifica a linha) e a justificativa
//! que a cobre, se houver.
//!
//! O item (blocos ligados a móveis) é medido nos eixos do primeiro móvel com caixa: largura é X,
//! profundidade é Y, altura é Z. A caixa do móvel é a união das chapas que contam na caixa
//! ([`caixa_externa`]): porta e tamponamento entram; puxador, bancada visual e arremate não. Os
//! números são milímetros em `f64`; arredonda-se só o resultado, ao micrômetro.
//!
//! Limites:
//! - O vão é conferido só na largura (X) do item, sem olhar a profundidade: um móvel atrás que
//!   cubra o trecho em X esconde o vão da frente.
//! - Móvel em L conta pela caixa inteira; o braço do L não é conferido à parte.
//! - Buraco entre blocos de até 0,1 mm não conta (ruído de arquivo). Fatia de até 0,1 mm, ou de até
//!   a tolerância, também não conta.
//! - Folga de até 0,1 mm entre blocos é tratada como ruído. Com tolerância menor que 0,1 mm, um
//!   buraco desses nos dois lados pode aparecer como vão.
//! - Os pontos dos blocos vão à obra só pelo encaixe da remessa: o índice está no sistema do
//!   arquivo original; o deslocamento da remessa vale só para a malha guardada.
//! - Dois vãos do mesmo item com o mesmo par de móveis e a mesma largura têm a mesma impressão, e
//!   justificar um cobre o outro.
//! - Trocar o primeiro móvel do item (o que dá os eixos) muda a impressão das linhas medidas.
//! - Coordenada de item acima de 1e9 mm, ou não finita, não mede: o item avisa `ForaDoAlcance`.

mod caixa;
mod conferir;
mod eixos;
mod impressao;
mod justificativa;
mod medir;
mod vao;

pub use caixa::{Caixa, caixa_externa};
pub use conferir::conferir;
pub use impressao::VERSAO_DA_IMPRESSAO_DA_DIFERENCA;

use modelo::{
    AlvoDaJustificativa, Id, ItemDaPonte, JustificativaDaPonte, Medida, Movel, Remessa,
    TipoDeDiferenca,
};

/// O resultado da conferência: a tolerância usada, as diferenças e os avisos.
#[derive(Clone, Debug, PartialEq)]
pub struct Conferencia {
    /// A tolerância usada, de 0 a 1000 mm.
    pub tolerancia: Medida,
    /// As diferenças que passam da tolerância, na ordem fixa do pacote.
    pub diferencas: Vec<Diferenca>,
    /// O que impediu de medir algo, sem repetir e em ordem.
    pub avisos: Vec<Aviso>,
}

/// Uma diferença entre o projeto do arquiteto e os móveis.
#[derive(Clone, Debug, PartialEq)]
pub struct Diferenca {
    /// De quem é a diferença: um item, um móvel ou um bloco.
    pub alvo: AlvoDaJustificativa,
    /// Qual diferença é.
    pub tipo: TipoDeDiferenca,
    /// Os números da diferença (já arredondados ao micrômetro).
    pub valores: Valores,
    /// A impressão da linha (SHA-256 em hexadecimal minúsculo).
    pub impressao: String,
    /// A justificativa que vale para esta linha, se há.
    pub justificativa: Option<Id<JustificativaDaPonte>>,
    /// Se a justificativa existe mas a impressão mudou: a linha reabre para conferir.
    pub mudou_depois_da_justificativa: bool,
}

/// Os números de uma diferença, em milímetros (já arredondados ao micrômetro).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Valores {
    /// Medida de um eixo: o lado do projeto, o lado dos móveis e a diferença (móveis menos projeto).
    Medida {
        projeto_mm: f64,
        moveis_mm: f64,
        diferenca_mm: f64,
    },
    /// Posição de um eixo: o deslocamento dos móveis em relação aos blocos.
    Posicao { diferenca_mm: f64 },
    /// Vão no conjunto: a largura e os dois móveis (o da esquerda e o da direita).
    Vao {
        largura_mm: f64,
        moveis: [Id<Movel>; 2],
    },
    /// Sem números: falta fazer, a mais e sem bloco.
    Vazio,
}

/// Um motivo, além das diferenças, de não ter medido algo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Aviso {
    /// A remessa não tem encaixe: os blocos dela não entram na medida.
    SemEncaixe(Id<Remessa>),
    /// A remessa não tem o índice de blocos lido (ou um bloco dela está fora do índice).
    SemIndice(Id<Remessa>),
    /// O móvel não tem chapa que conte na caixa: fica fora da união.
    MovelSemChapa(Id<Movel>),
    /// Uma coordenada do item, já na obra, não é finita ou passa de 1e9 mm; ou um bloco não tem
    /// ponto de contorno. O item não mede.
    ForaDoAlcance(Id<ItemDaPonte>),
}

/// O que a conferência não consegue fazer com a entrada dada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDaPonte {
    /// A tolerância não está entre 0 e 1000 mm.
    ToleranciaForaDaFaixa,
}

impl std::fmt::Display for ErroDaPonte {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDaPonte::ToleranciaForaDaFaixa => {
                write!(
                    f,
                    "a tolerância da conferência precisa estar entre 0 e 1000 mm"
                )
            }
        }
    }
}

impl std::error::Error for ErroDaPonte {}
