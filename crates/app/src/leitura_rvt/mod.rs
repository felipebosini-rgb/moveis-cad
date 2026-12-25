//! A leitura de um projeto do Revit (`.rvt`) em **outro processo**: o programa chama a si mesmo, sem janela,
//! só para ler o arquivo. Se a leitura esgotar a memória, travar ou cair, cai o filho, e o projeto aberto
//! fica igual. Só existe com a chave `rvt` do pacote. O desenho e os limites estão em
//! `docs/leitor-rvt-processo.md`.
//!
//! - [`desviar`]: a primeira coisa do `main`. Reconhece o argumento interno e faz o papel do filho.
//! - [`EmCurso`]: o que a tela usa. Lê numa thread de trabalho, e o tique da janela pergunta por
//!   [`EmCurso::passo`]. Cancelar (ou soltar o `EmCurso`) mata o filho na hora. Ao fechar o programa, [`EmCurso::encerrar`].
//! - [`ler`]: a mesma leitura, sem thread, para quem já está numa thread de trabalho e quer seguir com a
//!   conversão nela.
//! - [`limpar_sobras`]: apaga, ao abrir o programa, a pasta temporária que uma queda antiga deixou.
//!
//! O módulo não fala com o Slint nem com o resto do programa. O `unsafe` fica todo no `teto`.

#![deny(unsafe_code)]

pub mod filho;
pub mod fundo;
pub mod mensagem;
pub mod pai;
pub mod pasta;
#[cfg(test)]
mod testes;
pub mod teto;

pub use filho::desviar;
pub use fundo::{EmCurso, Evento};
pub use pai::{Detalhe, Falha, ler};
pub use pasta::limpar_sobras;
