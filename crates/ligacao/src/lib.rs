//! Ligação com sistemas externos. O pacote tem o contrato do protocolo 1 com o marceneiro.app, a
//! leitura do link `axiordos://` e, só no Windows, a prova de rede pelo WinHTTP. Nada disso tem
//! tela, e o programa ainda não usa a rede: a ligação entra depois, em outra etapa.
//!
//! - [`endereco`]: o link `axiordos://` (servidor e código) e a conferência de cada parte.
//! - [`protocolo`]: os pedidos e as respostas trocados com o servidor, lidos com limite de tamanho,
//!   conferência de formato e limpeza de texto antes de chegar à pessoa.
//! - [`winhttp`] (só Windows): envio HTTPS pelo cliente de internet do Windows, com certificado
//!   conferido, sem redirecionamento e com cancelamento. É o único módulo com `unsafe` de
//!   rede; cada bloco explica por que vale.
//! - [`cofre_windows`] (só Windows): cifra e decifra um dado pelo DPAPI do Windows.
//!
//! O código do link e a sessão valem como senha: nunca aparecem em `Debug`, `Display` nem em erro.

#![deny(unsafe_code)]

#[cfg(windows)]
pub mod cofre_windows;
pub mod endereco;
pub mod protocolo;
#[cfg(windows)]
pub mod winhttp;
