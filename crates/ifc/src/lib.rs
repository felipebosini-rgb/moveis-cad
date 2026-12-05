//! Exportação IFC4 própria do Axiordos Arq (Modo Arquitetura, etapa 7): níveis, paredes,
//! aberturas, cômodos, pisos, forros e móveis, escritos em STEP (ISO 10303-21) por código nosso,
//! sem biblioteca de terceiros nem kit pago.
//!
//! Só lê o projeto: não muda o modelo nem o `.axarq`. Tudo o que varia de um escritório para
//! outro é campo do [`PerfilIfc`].
//!
//! - [`perfil`]: o perfil (JSON versionado), a validação e os perfis de fábrica.
//! - [`step`]: a escrita do formato (texto, números, GUID).
//! - [`exportar`](mod@exportar): [`exportar`] gera `modelo.ifc` e `resumo.txt` em memória;
//!   [`gravar_pasta`] grava sem sobrescrever.
//!
//! ```no_run
//! use ifc::{exportar, gravar_pasta, perfis_de_fabrica};
//! # fn exemplo(projeto: &modelo::Projeto) -> Result<(), Box<dyn std::error::Error>> {
//! let perfil = perfis_de_fabrica().remove(0);
//! let exportacao = exportar(projeto, &perfil, 1_796_434_386)?;
//! for aviso in &exportacao.avisos {
//!     println!("{aviso}");
//! }
//! let pasta = gravar_pasta(std::path::Path::new("saida"), "Casa Silva", &perfil, &exportacao)?;
//! println!("gravado em {}", pasta.display());
//! # Ok(())
//! # }
//! ```
//!
//! Especificação: `docs/especificacoes/2026-12-05-exportacao-ifc4.md`.
#![forbid(unsafe_code)]

mod arquitetura;
mod construtor;
pub mod exportar;
mod moveis;
pub mod perfil;
pub mod step;

pub use construtor::{AvisoIfc, Contagens, NOME_DO_PROGRAMA};
pub use exportar::{ErroIfc, ExportacaoIfc, NOME_DO_IFC, NOME_DO_RESUMO, exportar, gravar_pasta};
pub use perfil::{
    Autoria, ErroLeituraPerfil, ErroPerfil, Identificacao, Incluir, MARCADORES, ModoMoveis, Nomes,
    PerfilIfc, VERSAO_FORMATO_PERFIL_IFC, perfis_de_fabrica,
};
pub use step::{bytes_do_guid, guid_ifc};
