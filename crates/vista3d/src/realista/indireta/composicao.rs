//! A **composição** dos canais da luz indireta numa imagem. É uma função pequena e isolada de
//! propósito: a decisão de como somar o céu e o rebatimento à luz direta da fase A **foi tomada
//! pelo Felipe** (o céu da fase A sai com a câmera parada; entram `ceu_visivel` e `indireta`), e
//! trocá-la é mexer só aqui.
//!
//! # O problema (medido na revisão do PR 39)
//!
//! A luz de ambiente da fase A (SH de irradiância × `intensidade_ceu` × `ao_multibounce`, mais a
//! cubemap especular) **não tem oclusão** além do GTAO de tela, e `intensidade_ceu` (0,35 na
//! cozinha) é a compensação de a fase A **não ter iluminação global**. Somar a indireta traçada a
//! esse ambiente conta duas vezes a luz que entra no cômodo: na cozinha às 10 h, o ambiente da fase
//! A é de 3,5 a 5,3 vezes o céu que o ponto de fato vê (azulejo sob o armário 953 contra 270
//! cd/m², parede 1865 contra 499, piso 2125 contra 400) e de 2,3 a 5,6 vezes a indireta.
//!
//! # A fórmula
//!
//! Com `direta_sem_ambiente` = a luz direta da fase A **sem o termo de ambiente** (sol com as
//! sombras, luzes artificiais, emissão; **sem nenhum dos dois termos de ambiente** da fase A: o SH
//! difuso com `ao_multibounce` **e** a cubemap especular pré-filtrada com `oclusao_especular`, ambos
//! × `intensidade_ceu`):
//!
//! ```text
//! em movimento (câmera andando):  imagem = direta_sem_ambiente + ambiente_da_fase_a    (a fase A, como hoje)
//! luz indireta (câmera parada):   imagem = direta_sem_ambiente + ceu_visivel + indireta
//! ```
//!
//! `ceu_visivel` é o céu que o ponto visível recebe direto, **com oclusão** e **físico** (sem
//! `intensidade_ceu`); `indireta` é o rebatimento (ver [`super::caminho`]). Os dois substituem o
//! ambiente da fase A, que é a aproximação de ambos.
//!
//! Neste PR (B1) a fórmula vale para a imagem de inspeção da CPU
//! ([`Acumulador::imagem_soma`](super::acumulador::Acumulador::imagem_soma), com a "direta" que a
//! CPU calcula) e para a especificação; a fase A na GPU só muda no B2.

use super::vetor::{V, somar};

/// Como os canais se combinam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModoDaComposicao {
    /// Câmera em movimento: a fase A, com o ambiente dela.
    EmMovimento,
    /// Câmera parada com a luz indireta ligada: o ambiente da fase A sai e entram `ceu_visivel` e
    /// `indireta`.
    ComLuzIndireta,
}

/// Os canais de um pixel (cd/m², sem exposição).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanaisDoPixel {
    /// A luz direta **sem o termo de ambiente** (sol, luzes, emissão).
    pub direta_sem_ambiente: V,
    /// O ambiente da fase A, os **dois** termos: SH × `intensidade_ceu` × `ao_multibounce` (difuso)
    /// e cubemap especular × `intensidade_ceu` × `oclusao_especular`. Só o modo
    /// [`EmMovimento`](ModoDaComposicao::EmMovimento) o usa.
    pub ambiente_da_fase_a: V,
    /// O céu que o ponto visível recebe direto, com oclusão (canal da luz indireta).
    pub ceu_visivel: V,
    /// O rebatimento (canal da luz indireta).
    pub indireta: V,
}

/// A cor final de um pixel (ver o [módulo](self)).
pub fn compor(modo: ModoDaComposicao, c: &CanaisDoPixel) -> V {
    match modo {
        ModoDaComposicao::EmMovimento => somar(c.direta_sem_ambiente, c.ambiente_da_fase_a),
        ModoDaComposicao::ComLuzIndireta => {
            somar(somar(c.direta_sem_ambiente, c.ceu_visivel), c.indireta)
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_composicao_troca_o_ambiente_da_fase_a_por_ceu_visivel_mais_indireta() {
        let c = CanaisDoPixel {
            direta_sem_ambiente: [1.0, 2.0, 3.0],
            ambiente_da_fase_a: [100.0, 200.0, 300.0],
            ceu_visivel: [10.0, 20.0, 30.0],
            indireta: [0.5, 0.25, 0.125],
        };
        assert_eq!(
            compor(ModoDaComposicao::EmMovimento, &c),
            [101.0, 202.0, 303.0],
            "em movimento é a fase A: direta + ambiente, sem os canais da indireta"
        );
        assert_eq!(
            compor(ModoDaComposicao::ComLuzIndireta, &c),
            [11.5, 22.25, 33.125],
            "com a indireta o ambiente da fase A não entra (senão o céu conta duas vezes)"
        );
    }
}
