//! Cena para o motor de render externo (prova de conceito do Cycles, fase C do render).
//!
//! O motor externo (`axiordos-render`, em C++, em `render-cycles/`) é um **programa separado**:
//! recebe um arquivo de cena em JSON ([`CenaRender`]) e um modelo `.glb` com a geometria e os
//! materiais, e grava uma imagem. Este pacote só produz esses dois arquivos; não abre janela,
//! não usa GPU e não sabe nada do Cycles.
//!
//! # Espaço dos dados
//!
//! A cena do programa é em milímetros com Z para cima ([`vista3d`]). Os arquivos de saída
//! seguem o **glTF**: metros, Y para cima. A conversão é `(x, y, z) mm -> (x, z, -y) / 1000`
//! ([`para_gltf`]) e vale para a geometria do `.glb` e para câmera e sol do JSON, que são
//! escritos no mesmo espaço do `.glb`.
//!
//! # Partes
//!
//! - [`glb`]: escritor de `.glb` (triângulos soltos com material PBR, sem normais: o motor
//!   sombreia por face, como a vista 3D).
//! - [`cena`]: o JSON da cena ([`CenaRender`]) e a conversão da câmera.
//! - [`lateralidade`]: cenas mínimas de prova: caixa vermelha à direita e azul à esquerda (a imagem
//!   não sai espelhada) e céu vazio olhando para o sol ou para o lado oposto (o céu gira junto com o sol).
//! - [`cozinha`]: a cozinha de teste do render (a cozinha de exemplo do editor, com piso e
//!   duas paredes), usada na prova de conceito e nos testes.
#![forbid(unsafe_code)]

pub mod cena;
pub mod cozinha;
pub mod glb;
pub mod lateralidade;

pub use cena::{Camera, CenaRender, Ceu, Saida, Sol, VERSAO_DA_CENA, para_gltf, para_gltf_direcao};
pub use cozinha::{Cozinha, cozinha_de_teste};
pub use glb::{MaterialRender, PecaRender, escrever_glb};
pub use lateralidade::{cena_de_ceu, cena_de_lateralidade};
