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
//! - [`projeto`]: a foto final do projeto aberto (um `CenaVista`): `.glb`, JSON e texturas.
//! - [`prova_textura`]: a cena de prova da orientação das texturas.
//! - [`seis_direcoes`]: a cena de prova de 360° com um cubo em cada direção (+X, -X, +Y, -Y, +Z, -Z).
//! - `camera_da_foto` (interno): confere a câmera da foto, com o modo de foto 360° (`panorama`).
//! - `texturas` (interno): os PNG de cor, rugosidade e relevo de cada textura.
#![forbid(unsafe_code)]

mod camera_da_foto;
pub mod cena;
pub mod cozinha;
pub mod fotometria;
pub mod glb;
pub mod lampadas;
pub mod lateralidade;
pub mod luz;
pub mod noite;
pub mod projeto;
pub mod prova_textura;
pub mod seis_direcoes;
mod texturas;

pub use cena::{
    Camera, CenaRender, Ceu, ProjecaoDaCamera, Saida, Sol, VERSAO_DA_CENA, para_gltf,
    para_gltf_direcao,
};
pub use cozinha::{
    Cozinha, cena_do_projeto_de_exemplo, com_espelho_da_foto_360, com_teto_da_foto_360,
    cozinha_de_teste,
};
pub use fotometria::{
    LuzDeProva, VarianteDoVidro, cena_de_fotometria, cena_de_fotometria_luzes,
    cena_de_fotometria_vidro,
};
pub use glb::{MaterialRender, PecaRender, TexturasDoMaterial, escrever_glb, gravar_glb};
pub use lateralidade::{cena_de_ceu, cena_de_lateralidade};
pub use noite::cena_de_noite;
pub use projeto::{
    ErroDaFoto, FotoExportada, LIMITE_DE_PECAS, LIMITE_DE_TRIANGULOS, OpcoesDaFoto,
    exportar_para_pasta,
};
pub use prova_textura::cena_de_texturas;
pub use seis_direcoes::cena_das_seis_direcoes;
