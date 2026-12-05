//! Chapa: a única fonte para lista de corte, DXF da peça e orçamento.

use serde::{Deserialize, Serialize};

use crate::apresentacao::Etiqueta;
use crate::catalogo::Material;
use crate::chave::{Chave, Origem, Papel};
use crate::geometria::Transformacao;
use crate::id::Id;
use crate::medida::{Medida, Ponto3};
use crate::movel::{Movel, numero_zero};
use crate::usinagem::{Borda, Dimensoes, Face, Usinagem};

/// Sentido do veio do material na chapa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Veio {
    /// Veio ao longo do comprimento (eixo X local).
    Comprimento,
    /// Veio ao longo da largura (eixo Y local).
    Largura,
    /// Material sem veio, ou a peça pode girar no plano de corte.
    Indiferente,
}

/// Fita de cada uma das quatro bordas (material do tipo fita, ou `None` sem fita).
/// A posição de cada borda está em [`Borda`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fitas {
    pub c1: Option<Id<Material>>,
    pub c2: Option<Id<Material>>,
    pub l1: Option<Id<Material>>,
    pub l2: Option<Id<Material>>,
}

impl Fitas {
    /// Todas as bordas com a mesma fita.
    pub const fn todas(fita: Option<Id<Material>>) -> Self {
        Fitas {
            c1: fita,
            c2: fita,
            l1: fita,
            l2: fita,
        }
    }

    /// A fita de uma borda.
    pub const fn obter(&self, borda: Borda) -> Option<Id<Material>> {
        match borda {
            Borda::C1 => self.c1,
            Borda::C2 => self.c2,
            Borda::L1 => self.l1,
            Borda::L2 => self.l2,
        }
    }

    /// Troca a fita de uma borda.
    pub fn definir(&mut self, borda: Borda, fita: Option<Id<Material>>) {
        match borda {
            Borda::C1 => self.c1 = fita,
            Borda::C2 => self.c2 = fita,
            Borda::L1 => self.l1 = fita,
            Borda::L2 => self.l2 = fita,
        }
    }

    /// As quatro bordas na ordem C1, C2, L1, L2.
    pub fn iter(&self) -> impl Iterator<Item = (Borda, Option<Id<Material>>)> + '_ {
        Borda::TODAS.into_iter().map(|b| (b, self.obter(b)))
    }
}

/// Uma chapa de um móvel.
///
/// As medidas são a **medida final**, com fita; a medida de corte é calculada na saída,
/// descontando a fita conforme o padrão construtivo. O sistema local da chapa e das suas
/// usinagens está descrito no módulo [`usinagem`](crate::usinagem).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chapa {
    pub movel: Id<Movel>,
    /// Nome dado pelo usuário; `None` usa o nome do papel.
    pub nome: Option<String>,
    pub origem: Origem,
    pub papel: Papel,
    pub comprimento: Medida,
    pub largura: Medida,
    pub espessura: Medida,
    /// Material do tipo chapa.
    pub material: Id<Material>,
    pub veio: Veio,
    pub fitas: Fitas,
    pub usinagens: Vec<Usinagem>,
    /// Posição da chapa dentro do móvel: leva o sistema local da chapa para o do móvel.
    pub posicao: Transformacao,
    pub etiquetas: Vec<Id<Etiqueta>>,
    /// Número fixo da peça dentro do móvel (1, 2, 3...), a última parte do número da etiqueta
    /// (`C-03-12`: ambiente, móvel, peça). Vem do contador
    /// [`Movel::proximo_numero_peca`](crate::Movel::proximo_numero_peca), que só cresce: o
    /// número **nunca é reaproveitado**, nem quando a chapa é removida, e é único dentro do
    /// móvel. Acrescentar, remover ou recalcular chapas não muda o número das outras.
    ///
    /// A transação dá o número a toda chapa nova ([`Projeto::transacao`](crate::Projeto::transacao)),
    /// e uma chapa trocada por [`Tx::substituir`](crate::Tx::substituir) com `numero == 0`
    /// mantém o que tinha. `0` = ainda sem número (arquivo antigo);
    /// [`Tx::numerar_pendentes`](crate::Tx::numerar_pendentes) dá o número. Ausente no JSON vale
    /// `0`, e `0` não é gravado.
    #[serde(default, skip_serializing_if = "numero_zero")]
    pub numero: u32,
}

impl Chapa {
    /// Comprimento, largura e espessura.
    pub const fn dimensoes(&self) -> Dimensoes {
        Dimensoes {
            comprimento: self.comprimento,
            largura: self.largura,
            espessura: self.espessura,
        }
    }

    /// A chave estável, se a chapa foi gerada pela receita.
    pub fn chave(&self) -> Option<&Chave> {
        self.origem.chave()
    }

    /// Nome para a etiqueta e a lista de corte: o dado pelo usuário ou o do papel.
    pub fn nome_exibido(&self) -> &str {
        self.nome
            .as_deref()
            .unwrap_or_else(|| self.papel.descricao())
    }

    /// Tamanho de uma face desta chapa (ver [`Face::tamanho`]).
    pub const fn tamanho_face(&self, face: Face) -> (Medida, Medida) {
        face.tamanho(self.dimensoes())
    }

    /// Ponto local desta chapa para um ponto de face (ver [`Face::ponto_local`]).
    pub fn ponto_local(&self, face: Face, x: Medida, y: Medida, profundidade: Medida) -> Ponto3 {
        face.ponto_local(self.dimensoes(), x, y, profundidade)
    }
}
