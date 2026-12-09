//! Intenções de ferragem: o que a construção pede ao passo das ferragens (quais chapas unir
//! e com qual item). As posições só são decididas depois dos ajustes de chapa, pela geometria
//! final.

use modelo::{Chave, Id, ItemFerragem, Medida, Sobreposicao};

/// De que lado ficam as dobradiças de uma porta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LadoDobradica {
    Esquerda,
    Direita,
    /// Basculante: dobradiças em cima.
    Cima,
}

/// Onde o puxador vai na frente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AlvoPuxador {
    /// Centralizado (frente de gaveta).
    Centro,
    /// No canto oposto ao das dobradiças; embaixo no móvel suspenso (aéreo), em cima nos
    /// outros (proposta do programador).
    Porta {
        dobradica: LadoDobradica,
        em_baixo: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Intencao {
    /// Junção da caixa conforme `PadraoConstrutivo::juncao`: `b` chega pela borda à face de `a`.
    Juncao { a: Chave, b: Chave },
    Dobradica {
        lateral: Chave,
        porta: Chave,
        item: Id<ItemFerragem>,
        sobreposicao: Sobreposicao,
    },
    /// Pistão da frente basculante: um por lateral.
    Pistao {
        lateral: Chave,
        frente: Chave,
        item: Id<ItemFerragem>,
    },
    Corredica {
        lateral: Chave,
        gaveta: Chave,
        item: Id<ItemFerragem>,
        /// Comprimento nominal escolhido pelo gaveteiro (o da lateral da gaveta).
        comprimento: Medida,
        /// Profundidade interna em que o gaveteiro escolheu a corrediça (da frente da caixa,
        /// ou de trás da frente embutida, até a face do fundo): a troca de item recalcula o
        /// comprimento nominal sobre ela.
        profundidade: Medida,
    },
    Suporte {
        lateral: Chave,
        prateleira: Chave,
        item: Id<ItemFerragem>,
        /// Coluna do fundo (senão, da frente).
        fundo: bool,
        /// Altura do vão: os furos não saem dela.
        faixa: (Medida, Medida),
    },
    Puxador {
        frente: Chave,
        item: Id<ItemFerragem>,
        alvo: AlvoPuxador,
    },
    /// Uma metade do trilho da porta de correr: a que fica na `peca` (a de cima do vão, ou a
    /// de baixo), com o eixo de referência na `folha` 0. `x` é o trecho de X que o trilho
    /// ocupa; `indice` 0 = superior, 1 = inferior (compõe a chave da ferragem).
    Trilho {
        peca: Chave,
        folha: Chave,
        item: Id<ItemFerragem>,
        x: (Medida, Medida),
        indice: u16,
    },
    /// As roldanas de uma folha da porta de correr (sem usinagem).
    Roldana {
        folha: Chave,
        item: Id<ItemFerragem>,
    },
    /// O cabideiro de um vão livre: o tubo (com `x`, o trecho de X dele) preso por um suporte
    /// em cada lateral do vão (`esq` e `dir`, a primeira peça de cada lado). `y_centro` e
    /// `z_eixo` são as coordenadas dos furos do suporte. `vao` é o nó do vão (para a pendência).
    Cabideiro {
        vao: u32,
        tubo: Id<ItemFerragem>,
        suporte: Option<Id<ItemFerragem>>,
        esq: Chave,
        dir: Chave,
        x: (Medida, Medida),
        y_centro: Medida,
        z_eixo: Medida,
    },
}

impl Intencao {
    /// Prioridade no desvio de colisão (menor = mais forte): junção da caixa, dobradiça,
    /// pistão, corrediça, suporte de prateleira, trilho, roldanas, puxador, cabideiro.
    pub(crate) const fn prioridade(&self) -> u8 {
        match self {
            Intencao::Juncao { .. } => 0,
            Intencao::Dobradica { .. } => 1,
            Intencao::Pistao { .. } => 2,
            Intencao::Corredica { .. } => 3,
            Intencao::Suporte { .. } => 4,
            Intencao::Trilho { .. } => 5,
            Intencao::Roldana { .. } => 6,
            Intencao::Puxador { .. } => 7,
            Intencao::Cabideiro { .. } => 8,
        }
    }
}
