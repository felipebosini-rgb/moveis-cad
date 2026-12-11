//! A **luz indireta** (fase B do render Realista): o rebatimento da luz calculado por caminhos de
//! luz. A especificação é `docs/especificacoes/2026-12-05-render-luz-indireta.md`.
//!
//! Este é o **B1**: a BVH e o caminho de luz de **referência na CPU**, sem tela. A CPU faz o
//! trabalho de duas maneiras: é a **referência** com que os testes (e o compute da GPU, no B2)
//! se comparam, e é a **reserva** real para máquinas sem compute e para o servidor sem placa.
//!
//! # Partes
//!
//! - [`bvh`]: a BVH com a biblioteca `obvhs`, o layout plano para a GPU, a travessia da CPU sobre
//!   esse layout e a reconstrução cancelável numa thread.
//! - [`ambiente`]: o sol, o céu (tabela equirretangular) e as luzes artificiais, das opções da
//!   fase A e nas mesmas unidades.
//! - [`amostragem`]: o sorteio por hash de `(pixel, amostra, rebatimento, dimensão)` e as
//!   transformações para direções.
//! - [`caminho`]: o caminho de luz (raio da câmera, rebatimentos, raios de sombra, roleta russa).
//! - [`composicao`]: como os canais (direta, `ceu_visivel`, `indireta`) viram uma imagem, e o que
//!   vira do ambiente da fase A (decisão tomada pelo Felipe: sai com a câmera parada).
//! - [`cor_media`]: a cor média linear das texturas, o material do rebatimento (B3b).
//! - [`acumulador`]: a acumulação progressiva em várias threads, com cancelamento, e a gravação de
//!   PNG.
//! - [`gpu`]: o mesmo caminho de luz em **compute WGSL** (B2): envio da BVH, acumulador e passadas.
//! - [`medidor`]: o custo do passe de compute medido pela GPU (`TIMESTAMP_QUERY`), lido sem bloquear (B3a).
//! - [`orcamento`]: quantas passadas cabem no quadro, a mistura com a fase A e o diagnóstico (B3a).

pub mod acumulador;
pub mod ambiente;
pub mod amostragem;
pub mod bvh;
pub mod caminho;
pub mod composicao;
pub mod cor_media;
pub mod gpu;
pub mod medidor;
pub mod orcamento;
mod vetor;

#[cfg(test)]
mod testes;

pub use acumulador::{Acumulador, acumular, gravar_png, imagem_para_rgb8};
pub use ambiente::{FontesDeLuz, LARGURA_DO_CEU, SolPlano, TabelaDoCeu};
pub use bvh::{
    Acerto, BvhPlana, ErroBvh, EstatisticasBvh, MaterialPlano, NoBvh, OpcoesBvh, PILHA_MAXIMA,
    QualidadeBvh, ReconstrutorDaBvh, TrianguloBvh, materiais_da_cena, montar, montar_cancelavel,
    montar_cancelavel_sem_objetos, montar_sem_objetos,
};
pub use caminho::{AmostraDoPixel, ContextoDoCaminho, GeradorDeRaios, OpcoesCaminho};
pub use composicao::{CanaisDoPixel, ModoDaComposicao, compor};

pub use gpu::{
    ContadoresObjetoGpu, LeituraContadoresObjeto, PASSADAS_ENTRE_LEITURAS_FUSIVEL,
    U32_POR_OBJETO_INVALIDAS,
};
