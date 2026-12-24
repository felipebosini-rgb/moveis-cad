//! Catálogo da empresa do Axiordos Arq: chapas, fitas e ferragens, fora do projeto.
//!
//! Sem janela e sem GPU; o disco só entra por quem chama (aqui tudo é texto e bytes).
//!
//! - [`empresa`]: o [`CatalogoDaEmpresa`] e a gravação em JSON.
//! - [`ficha`]: as medidas da regra como a ficha técnica do fabricante as escreve, e a
//!   conferência de cada ferragem.
//! - [`planilha`]: a planilha Excel de três abas, importada inteira ou nenhuma, o modelo em
//!   branco e a exportação do catálogo atual.
//! - [`previa`]: o que a importação faria (novos, alterados, removidos), antes de gravar.
//! - `tabelas`: as tabelas da regra (profundidade do tambor e quantidades) como a tela as edita,
//!   em texto, e a conferência de cada linha.
//! - [`xlsx`]: o leitor e o escritor mínimos de `.xlsx` por baixo da planilha.
//!
//! Preço fica de fora: a coluna "código no Marcenaria App" casa cada item com o preço das
//! notas de compra.
#![forbid(unsafe_code)]

pub mod empresa;
pub mod ficha;
pub mod planilha;
pub mod previa;
mod tabelas;
pub mod xlsx;

pub use empresa::{CatalogoDaEmpresa, ErroCatalogo, SISTEMA_MARCENARIA_APP, VERSAO_DO_FORMATO};
pub use ficha::{
    MedidaDaFicha, MudancaDaFicha, fura, medidas_da_regra, mudancas_do_item, nova_conferencia,
    sujeito_da_quantidade,
};
pub use planilha::{ErroDeLinha, ErroPlanilha, PlanilhaLida, exportar, modelo_em_branco};
pub use previa::{LinhaDaPrevia, Previa, TipoDeItem};
pub use tabelas::{
    LinhaDeTabela, RascunhoDeTabela, TipoDeTabela, regra_com_tabelas, tabelas_da_regra,
};
