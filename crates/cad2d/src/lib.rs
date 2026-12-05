//! CAD 2D: o documento do desenho e a leitura e gravação de DXF.
//!
//! - [`documento`]: os tipos do documento (definidos no `modelo`, no módulo `desenho2d`, para
//!   o `Desenho2D` do projeto usar o mesmo tipo) e as operações sobre ele: busca por nome,
//!   limites, ligações de cota, texto simples do MTEXT e os ganchos das etapas seguintes.
//! - [`dxf`]: leitura (R12 a R2018) e gravação (R2000) de DXF em texto, sobre bytes.
//! - [`auditoria`]: `auditar` (só olha) e `consertar` (referências que não fecham).
//!
//! O pacote não usa o sistema de arquivos além dos utilitários de caminho de [`dxf`], e compila
//! para `wasm32-unknown-unknown`.
#![forbid(unsafe_code)]

pub mod auditoria;
pub mod documento;
pub mod dxf;
pub mod fonte;
pub mod setas;

pub use dxf::{
    ErroDxf, Gravacao, Leitura, OpcoesLeitura, Sobrescrever, gravar_dxf, gravar_dxf_arquivo,
    gravar_dxf_com, ler_dxf, ler_dxf_com,
};
