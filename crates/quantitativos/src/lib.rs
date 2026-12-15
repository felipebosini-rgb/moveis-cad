//! Quantitativos de arquitetura (Modo Arquitetura, etapa 3): quadros de áreas, acabamentos,
//! paredes, esquadrias e reforma, calculados do modelo a cada exportação, nunca digitados nem
//! gravados no projeto.
//!
//! Nada é fixo para um escritório: tudo que varia é campo do [`PerfilQuantitativos`].
//!
//! - [`perfil`]: o perfil (JSON versionado), a validação e os perfis de fábrica.
//! - [`associacao`]: associação geométrica de abertura a cômodo (funções puras).
//! - [`calculo`]: os seis quadros e os avisos `QT001`..`QT008`, em `f64`.
//! - [`tabela`]: os quadros arredondados (inteiros em unidades de 10^-casas) com as colunas do
//!   perfil e as linhas de subtotal e total, que somam os valores já arredondados.
//! - [`csv`]: escrita dos quadros em CSV (separador, BOM, vírgula decimal, CRLF, aspas e
//!   proteção de fórmula, tudo do perfil).
//! - [`xlsx`]: planilha `.xlsx` com uma aba por quadro ligado e a aba de avisos.
//! - [`resumo`]: `resumo.txt` com perfil, contagens, avisos e SHA-256 dos arquivos.
//! - [`exportar`]: [`exportar`](exportar::exportar) valida o perfil e gera os arquivos em
//!   memória; [`gravar_pasta`](exportar::gravar_pasta) grava sem sobrescrever.
//!
//! Uso típico:
//!
//! ```no_run
//! use quantitativos::{exportar, gravar_pasta, perfis_de_fabrica};
//! # fn exemplo(projeto: &modelo::Projeto) -> Result<(), Box<dyn std::error::Error>> {
//! let perfil = perfis_de_fabrica().remove(0);
//! let exportacao = exportar(projeto, &perfil)?;
//! for aviso in &exportacao.quantitativos.avisos {
//!     println!("{aviso}");
//! }
//! let pasta = gravar_pasta(std::path::Path::new("saida"), "Casa Silva", &perfil, "2026-12-04", &exportacao)?;
//! println!("gravado em {}", pasta.display());
//! # Ok(())
//! # }
//! ```
//!
//! Especificação: `docs/especificacoes/2026-12-04-quantitativos.md`.
#![forbid(unsafe_code)]

pub mod associacao;
pub mod calculo;
pub mod csv;
pub mod exportar;
pub mod perfil;
pub mod resumo;
pub mod tabela;
pub mod xlsx;

#[cfg(test)]
mod testes_comuns;
#[cfg(test)]
mod testes_segunda_revisao;

pub use associacao::{EixoDeParede, SENO_MAXIMO_PARALELISMO, largura_recebida, trecho_da_abertura};
pub use calculo::{
    AvisoQuantitativo, LinhaAcabamento, LinhaArea, LinhaEsquadria, LinhaParede, LinhaReforma,
    LinhaResumoAcabamento, Quantitativos, Unidade, arredondar_unidades, calcular,
    codigos_das_aberturas,
};
pub use csv::{FIM_DE_LINHA, escapar_campo, escrever_csv, formatar_unidades, proteger_formula};
pub use exportar::{
    ErroExportacao, ExportacaoQuantitativos, NOME_DO_RESUMO, NOME_DO_XLSX, TAMANHO_MAXIMO_DA_PASTA,
    exportar, gravar_pasta, nome_do_csv, sanear_nome,
};
pub use perfil::{
    AlturaParedeAcabamento, Campo, Codificacao, Coluna, ColunasDoQuadro, ConfigArquivo,
    ConfigNumeros, ConfigPlanilha, ConfigQuadros, DescontoVaos, ErroPerfil, Identificacao,
    PerfilQuantitativos, Quadro, Regras, SaidasLigadas, SeparadorColunas, SeparadorDecimal,
    Servico, ServicosReforma, Textos, TipoRevestimento, VERSAO_FORMATO_PERFIL_QUANTITATIVOS,
    perfis_de_fabrica,
};
pub use resumo::{escrever_resumo, sha256_do_perfil, sha256_hex};
pub use tabela::{Celula, LinhaTabela, Tabela, tabela_do_quadro, tabelas};
pub use xlsx::{Aba, ErroXlsx, nome_da_aba};
