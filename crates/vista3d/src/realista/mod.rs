//! O modo **Realista**: materiais físicos, sol com hora e sombra em cascata, céu (procedural ou
//! HDR), luz de ambiente do céu, oclusão de ambiente, exposição em EV e curva de tom AgX.
//! A especificação é `docs/especificacoes/2026-12-04-render-realista.md`.
//!
//! # Partes
//!
//! - [`sol`]: posição do sol (NOAA), direção manual, luz do sol em lux.
//! - [`ceu`], [`hdr`], [`ibl`]: céu de Preetham ou HDR, e a luz de ambiente (CPU).
//! - [`indireta`]: a luz indireta (fase B): BVH e caminho de luz de referência na CPU.
//! - [`luzes`]: luzes pontuais, spots e fitas de LED (lúmens, kelvin, agrupamento por região).
//! - [`compat`]: o modo de compatibilidade (GPUs fracas, drivers antigos, navegador).
//! - [`janela`]: a janela de um bloco dentro de uma imagem maior (exportação em blocos).
//! - [`cascatas`]: matrizes das sombras em cascata, estáveis.
//! - [`texturas`]: texturas geradas por código e fotos do catálogo, mipmaps, cache.
//! - [`tom`]: exposição e AgX.
//! - [`materiais`]: a tabela de aparências na GPU.
//! - [`opcoes`]: [`OpcoesRealista`] e as duas qualidades.
//! - [`memoria`]: a conta da memória de GPU.
//! - [`render`]: os passes (wgpu); o [`Renderizador`](crate::Renderizador) o usa no modo
//!   [`ModoVista::Realista`](crate::ModoVista::Realista).

pub mod cascatas;
pub mod ceu;
pub mod compat;
pub mod espelhos;
pub mod hdr;
pub mod ibl;
pub mod indireta;
pub mod janela;
pub mod luzes;
pub mod luzes_gpu;
pub mod materiais;
pub mod memoria;
pub mod opcoes;
pub mod render;
pub mod sol;
pub mod texturas;
pub mod tom;

pub use ceu::Ceu;
pub use compat::Capacidades;
pub use hdr::{ErroHdr, ImagemHdr, ler_hdr};
pub use indireta::orcamento::{DiagnosticoDaIndireta, OrigemDaMedida};
pub use janela::JanelaImagem;
pub use luzes::{Fluxo, Luz, TipoLuz};
pub use memoria::{
    ConteudoDaCena, MemoriaRealista, memoria_estimada, memoria_estimada_com_texturas,
    memoria_estimada_completa,
};
pub use opcoes::{
    AMOSTRAS_INDIRETA_MAXIMAS, ModoCompatibilidade, OpcoesRealista, QualidadeRealista,
    REBATIMENTOS_DA_PREVIA, RELEVO_DAS_FOTOS_PADRAO, ResolucaoDaIndireta,
};
pub use render::indireta_vista::{ComposicaoLida, EstadoDaIndireta};
pub use sol::{Data, LocalEHora, OpcoesSol, OrigemDoSol};
