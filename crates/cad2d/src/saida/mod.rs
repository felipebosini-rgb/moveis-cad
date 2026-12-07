//! Saídas do CAD 2D: o que sai do programa para o papel e para outros programas.
//!
//! - [`pdf`]: a prancha montada ([`ExibicaoDaPrancha`](crate::prancha::ExibicaoDaPrancha)) em PDF
//!   vetorial, na escala e no tamanho exatos da folha, com as penas da tabela de penas aplicadas
//!   (etapa 6B, parte 2).
//!
//! - [`dxf`]: as pranchas em DXF R2000, cada uma um layout com as vistas nas janelas (VIEWPORT) e o
//!   carimbo como bloco com atributos (etapa 6D).
//!
//! Nenhuma saída usa o sistema de arquivos: recebem as primitivas já montadas e devolvem bytes,
//! e compilam para `wasm32-unknown-unknown`.

pub mod dxf;
pub mod pdf;
