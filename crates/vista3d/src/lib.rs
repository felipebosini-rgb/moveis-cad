//! Vista 3D do Axiordos Arq: desenha a cena com wgpu **numa textura** (nunca abre janela) e
//! produz a imagem de id usada para selecionar objetos.
//!
//! # Partes
//!
//! - [`matematica`]: vetores e matrizes em `f64`, feitos à mão.
//! - [`camera`]: [`CameraVista`] (posição, alvo, projeção) com matrizes, raios e projeção.
//! - [`cena`]: a [`CenaVista`] montada a partir de um [`modelo::Projeto`] (chapas viram
//!   caixas; decorações importadas viram malhas), com um id numérico por objeto.
//! - [`montagem`]: vértices para a GPU, **relativos a uma origem perto da câmera** (conversão
//!   `f64` → `f32` relativa, para nada tremer em obra grande). Código puro, sem GPU.
//! - [`gpu`]: o [`Renderizador`] wgpu: sombreado, sombreado com arestas, raio X, só arestas,
//!   contorno de seleção e a imagem de id.
//!
//! O pacote não sabe nada do sistema operacional nem de janelas: recebe `wgpu::Device` e
//! `wgpu::Queue` prontos (do Slint, no programa; de um dispositivo sem janela, nos testes).
#![forbid(unsafe_code)]

pub mod camera;
pub mod cena;
pub mod gpu;
pub mod matematica;
pub mod montagem;

pub use camera::{CameraVista, Raio, projetar_com};
pub use cena::{
    ANGULO_ARESTA_GRAUS, CenaVista, CenasImportadas, MalhaMundo, ObjetoVista, ReferenciaObjeto,
    caixa_da_decoracao,
};
pub use gpu::{ImagemCor, ImagemId, ModoVista, OpcoesDesenho, Renderizador};
pub use matematica::{Caixa3, Mat4, V3};
pub use modelo::Projecao;
pub use montagem::Linha3d;
pub use wgpu;
