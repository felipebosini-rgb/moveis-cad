//! Acervo do Axiordos Arq: materiais com imagens (cor, relevo, rugosidade), céus HDR e objetos GLB.
//!
//! O acervo traz só material com licença **CC0-1.0** ou **Apache-2.0**, com origem e licença
//! registradas item por item no manifesto `acervo/acervo.json`. Os textos das licenças ficam em
//! `acervo/LICENCAS/`. As imagens (centenas de MB) não vão para o Git: vêm num ZIP anexado a uma
//! release do GitHub (ver `acervo/LEIA-ME.md`).
//!
//! O programa só **lê** o acervo, nunca escreve nele. A pasta fica ao lado do executável; em
//! depuração, a pasta `acervo/` do repositório também serve ([`procurar_pasta`]). Sem acervo, o
//! programa abre normalmente.
//!
//! - [`manifesto`]: tipos do `acervo.json`, limites e validação ([`ler_manifesto`], [`validar_manifesto`]).
//! - [`pasta`]: a pasta instalada ([`Acervo`]): conferência por tamanho ou sha256, leitura conferida.
//! - [`conjunto`]: os dois pacotes (principal e de objetos) como um só ([`Acervos`]).
//! - [`erro`]: [`ErroAcervo`] e [`Problema`], com mensagens em português.
//! - [`curadoria`] (feature `curadoria`): transforma originais em arquivos do acervo e gera o ZIP.
#![forbid(unsafe_code)]

pub mod conjunto;
pub mod erro;
pub mod manifesto;
pub mod pasta;

#[cfg(feature = "curadoria")]
pub mod curadoria;

pub use conjunto::{Acervos, EstadoDoPacote};
pub use erro::{ErroAcervo, Problema};
pub use manifesto::{
    ARQUIVO_MAXIMO_BYTES, ARQUIVOS_MAXIMOS, Apoio, ArquivoDoItem, Categoria, FORMATO,
    GLB_OBJETO_MAXIMO_BYTES, ITENS_MAXIMOS, Item, LICENCA_CC_BY, LICENCAS_PERMITIDAS,
    MANIFESTO_MAXIMO_BYTES, Manifesto, PREFIXO_VERSAO_EXTRA, Papel, Subcategoria, TETO_EXTRA_BYTES,
    TETO_OBJETOS_BYTES, TETO_TOTAL_BYTES, TipoDePacote, Valores, ler_manifesto, sha256_hex,
    textos_de_licenca_da_pasta, validar_manifesto,
};
pub use pasta::{Acervo, Conferencia, procurar_pasta, procurar_pasta_do};
