//! Arquivo do projeto do Axiordos Arq: gravar e abrir o pacote, salvamento automático
//! (recuperação), trava de edição e conversão entre versões do formato.
//!
//! Especificação: `docs/especificacoes/2026-12-04-modelo-do-projeto.md`, seção "Arquivo do
//! projeto".
//!
//! # Camadas
//!
//! - [`Pacote`] ⇄ lista de [`Entrada`]s (nome → bytes): funções puras, em memória
//!   ([`Pacote::para_entradas`], [`Pacote::de_entradas`]). Versões antigas são convertidas
//!   em cadeia sobre o JSON ([`conversao`]) antes de o modelo ler.
//! - [`Conteiner`]: junta as entradas num arquivo só. **Etapa 1: só o trait** (os testes
//!   usam um contêiner trivial); a etapa 2 implementa o ZIP.
//! - [`Documento`]: o projeto aberto, com trava ([`TravaAlheia`], [`Aviso`]), gravação sem
//!   risco ([`PassoGravacao`]) e recuperação ([`SituacaoRecuperacao`]).
//!
//! Arquivos ao lado do projeto `obra.axarq`: `obra.axarq.trava`, `obra.axarq.recuperacao`
//! (a pasta da recuperação é configurável), `obra.axarq.bak`, e temporários
//! `.obra.axarq.<id>.tmp` só durante a gravação.
//!
//! Erros e situações são tipos com dados ([`Erro`], [`ErroPacote`]): a interface escreve o
//! texto.
//!
//! **JSON e `f64`:** a dependência `serde_json` do espaço de trabalho tem a *feature*
//! `float_roundtrip`, necessária para todo `f64` voltar igual (ver `modelo`).
#![forbid(unsafe_code)]

mod ambiente;
mod conteiner_zip;
pub mod conversao;
mod crc32;
mod data;
mod documento;
mod erro;
mod pacote;
mod recuperacao;
mod recursos;
mod trava;

pub use ambiente::{Identidade, Relogio, RelogioSistema};
pub use conteiner_zip::ConteinerZip;
pub use crc32::crc32;
pub use data::DataHora;
pub use documento::{Aberto, Abertura, Configuracao, Documento, EXTENSAO};
pub use erro::{
    Erro, ErroPacote, MotivoEntradaNaoSuportada, MotivoNaoProjeto, Operacao, PassoGravacao,
};
pub use pacote::{
    Conteiner, Destino, Entrada, Limites, Manifesto, NOME_FORMATO, NOME_MANIFESTO, NOME_MINIATURA,
    NOME_PROJETO, Origem, PASTA_DESENHOS, PASTA_RECURSOS, Pacote, montar_entradas, validar_nome,
};
pub use recuperacao::{
    FORMATO_RECUPERACAO, ProblemaRecuperacao, SituacaoRecuperacao, VERSAO_RECUPERACAO,
    caminho_da_recuperacao, caminho_da_recuperacao_sem_arquivo, listar_recuperacoes_sem_arquivo,
};
pub use recursos::{
    MAX_EXTENSAO, TAMANHO_HASH, hash_sha256, nome_do_recurso, procurar_recurso, recurso_de_bytes,
};
pub use trava::{Aviso, DadosTrava, TravaAlheia, caminho_da_trava};
