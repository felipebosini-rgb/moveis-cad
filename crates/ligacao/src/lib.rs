//! Ligação com sistemas externos. Hoje o pacote tem só o contrato do protocolo 1 com o
//! marceneiro.app e a leitura do link `axiordos://`: não abre conexão de rede, não tem tela e
//! não usa código `unsafe`. A rede entra depois, em outro pacote ou em outra etapa.
//!
//! - [`endereco`]: o link `axiordos://` (servidor e código) e a conferência de cada parte.
//! - [`protocolo`]: os pedidos e as respostas trocados com o servidor, lidos com limite de tamanho,
//!   conferência de formato e limpeza de texto antes de chegar à pessoa.
//!
//! O código do link e a sessão valem como senha: nunca aparecem em `Debug`, `Display` nem em erro.

#![deny(unsafe_code)]

pub mod endereco;
pub mod protocolo;
