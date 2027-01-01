//! A foto final (Cycles): a vista aberta vai para o programa de render, que é um processo separado do
//! Axiordos Arq. Este módulo não tem tela: exporta a cena para uma pasta da rodada, chama o programa,
//! acompanha o andamento, deixa cancelar e só grava a foto no destino quando ela está inteira e do tamanho
//! pedido: o PNG, ou o JPG da foto 360° (`panorama`), com o `.html` dela junto quando há título.
//!
//! - [`processo`]: [`processo::localizar`], [`processo::tirar_foto`] e as peças que a tela usa.
//! - [`pagina`]: a página `.html` da foto 360°, que sai junto com o JPG.
//! - [`pasta`]: a pasta temporária de cada foto, com a trava do sistema e a limpeza de sobras.
//!
//! O programa recebe `<cena>.json --saida <foto.png> --threads N --andamento --sair-com-o-pai --silencioso`
//! (o contrato é o de `render-cycles/`).

pub mod pagina;
pub mod pasta;
pub mod processo;
#[cfg(test)]
mod testes;
#[cfg(test)]
mod testes_pagina;
