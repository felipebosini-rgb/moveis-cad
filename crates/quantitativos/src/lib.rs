//! Quantitativos de arquitetura (Modo Arquitetura, etapa 3): quadros de áreas, acabamentos,
//! paredes, esquadrias e reforma, calculados do modelo a cada exportação, nunca digitados nem
//! gravados no projeto.
//!
//! Nada é fixo para um escritório: tudo que varia é campo do [`PerfilQuantitativos`].
//!
//! - [`perfil`]: o perfil (JSON versionado), a validação e os perfis de fábrica.
//! - [`associacao`]: associação geométrica de abertura a cômodo (funções puras).
//! - [`calculo`]: os seis quadros e os avisos `QT001`..`QT006`, em `f64`.
//!
//! Especificação: `docs/especificacoes/2026-12-04-quantitativos.md`.
#![forbid(unsafe_code)]

pub mod associacao;
pub mod calculo;
pub mod perfil;

#[cfg(test)]
mod testes_comuns;

pub use associacao::{EixoDeParede, SENO_MAXIMO_PARALELISMO, largura_recebida, trecho_da_abertura};
pub use calculo::{
    AvisoQuantitativo, LinhaAcabamento, LinhaArea, LinhaEsquadria, LinhaParede, LinhaReforma,
    LinhaResumoAcabamento, Quantitativos, Unidade, arredondar_unidades, calcular,
};
pub use perfil::{
    AlturaParedeAcabamento, Campo, Codificacao, Coluna, ColunasDoQuadro, ConfigArquivo,
    ConfigNumeros, ConfigQuadros, DescontoVaos, ErroPerfil, Identificacao, PerfilQuantitativos,
    Quadro, Regras, SaidasLigadas, SeparadorColunas, SeparadorDecimal, Textos, TipoRevestimento,
    VERSAO_FORMATO_PERFIL_QUANTITATIVOS, perfis_de_fabrica,
};
