//! Núcleo de chapas e ferragens.
//!
//! Especificação: `docs/especificacoes/2026-12-04-nucleo-de-chapas.md`. Funções puras, sem
//! leitura de disco e sem interface: `gerar` (receita e catálogo do projeto entram; chapas,
//! ferragens e usinagens saem), `aplicar_ferragem` (móvel livre) e `verificar` (projeto
//! entra, lista de achados sai). Os tipos gravados moram no pacote [`modelo`].
#![forbid(unsafe_code)]

pub mod verificacao;

/// Versão do motor de caixa. Sobe sempre que uma mudança no programa puder alterar as
/// chapas, ferragens ou usinagens geradas para uma mesma receita. É gravada em
/// `Receita::motor`; nada é recalculado sozinho quando ela muda.
pub const VERSAO_MOTOR: u32 = 1;
