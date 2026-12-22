//! Registro por diferença do desenho 2D (etapa 4A).
//!
//! O [`Registro`](crate::Registro) de uma transação guardava, para cada objeto alterado, o objeto
//! inteiro antes e depois. Para o [`Desenho2D`](crate::Desenho2D) isso custa o desenho todo duas
//! vezes por passo (com 100 mil linhas, 133 MB por passo na memória e 58 MB no diário de
//! recuperação). Agora a alteração de um desenho que continua existindo é uma
//! [`AlteracaoDesenho`]: o que mudou nos campos, nas tabelas e nas listas de entidades, por `Id`
//! e posição, com desfazer e refazer exatos.
//!
//! - `lista`: a diferença de duas listas ([`DiferencaLista`]), que serve a qualquer lista de
//!   elementos com chave;
//! - `documento`: a diferença do documento e do desenho ([`DiferencaDocumento`],
//!   [`AlteracaoDesenho`]).
//!
//! Inserir e remover um desenho inteiro continuam sendo a [`Entrada`](crate::Entrada) com o
//! desenho completo de um lado só; os registros antigos (diário e arquivos já gravados, com o
//! desenho inteiro antes e depois) continuam sendo lidos e aplicados.

mod documento;
mod lista;
mod livre;

#[cfg(test)]
mod testes;

pub use documento::{AlteracaoDesenho, DeltaBloco, DeltaFolha, DiferencaDocumento};
pub use lista::{Alterado, DiferencaLista, Elemento, Inserido, Removido, Troca};
pub use livre::{AlteracaoModeloLivre, Celula, SecaoInteira};
