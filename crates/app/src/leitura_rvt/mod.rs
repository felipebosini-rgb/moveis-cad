//! A leitura de um projeto do Revit (`.rvt`) em **outro processo**: o programa chama a si mesmo, sem janela,
//! só para ler o arquivo. Se a leitura esgotar a memória, travar ou cair, cai o filho, e o projeto aberto
//! fica igual. Só existe com a chave `rvt` do pacote. O desenho e os limites estão em
//! `docs/leitor-rvt-processo.md`.
//!
//! - [`desviar`]: a primeira coisa do `main`. Reconhece o argumento interno e faz o papel do filho.
//! - [`EmCurso`]: o que a tela usa. Lê numa thread de trabalho, e o tique da janela pergunta por
//!   [`EmCurso::passo`]. Cancelar (ou soltar o `EmCurso`) mata o filho na hora. Ao fechar o programa, [`EmCurso::encerrar_em`].
//! - [`versao`]: as versões do Revit que o programa aceita e o quanto se confia em cada uma.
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
pub mod testes;
pub mod teto;
pub mod versao;

pub use filho::desviar;
pub use fundo::{ESPERA_AO_FECHAR, EmCurso, Evento};
pub use pai::Falha;
pub use pasta::limpar_sobras;
pub use versao::{Versao, versao};
