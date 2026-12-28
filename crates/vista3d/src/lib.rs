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
//! - `exemplos` (feature de mesmo nome, ligada por padrão no pacote): cenas de exemplo (a cozinha de
//!   teste do render realista). O app e o editor não a ligam.
//! - [`simplificacao`]: simplificação de malhas pesadas por erro quadrático e níveis de detalhe.
//! - [`maquete`]: o estilo Maquete (variantes, degraus de tom, grupos da silhueta).
//! - [`desenho2d`]: o [`Renderizador2D`](desenho2d::Renderizador2D) da planta, da elevação, do corte e
//!   do detalhe (segmentos com espessura em pixels, triângulos, suavização, textura do Slint).
//! - [`gpu`]: o [`Renderizador`] wgpu: sombreado, sombreado com arestas, raio X, só arestas,
//!   Maquete, contorno de seleção, a imagem de id e as miniaturas.
//!
//! O pacote não sabe nada do sistema operacional nem de janelas: recebe `wgpu::Device` e
//! `wgpu::Queue` prontos (do Slint, no programa; de um dispositivo sem janela, nos testes).
#![forbid(unsafe_code)]

pub mod abertura;
pub mod blocos;
pub mod camera;
pub mod cena;
pub mod corte;
pub mod desenho;
pub mod desenho2d;
#[cfg(feature = "exemplos")]
pub mod exemplos;
pub mod exportacao;
pub mod gpu;
mod leitura;
pub mod limite_de_malha;
pub mod maquete;
pub mod matematica;
pub mod miniatura;
pub mod montagem;
mod obra;
pub use obra::acrescentar_pisos_e_forros;
pub mod quarentena;
pub mod realista;
pub mod reforma;
pub mod simplificacao;

pub use camera::{CameraVista, Raio, camera_isometrica, camera_isometrica_para, projetar_com};
pub use cena::{
    ANGULO_ARESTA_GRAUS, Aparencia, CenaVista, CenasImportadas, ChaveCena, ChavesDasTexturas,
    EixoLocal, FerragemDesenhadaNaCena, FerragemNaCena, IdAparencia, IdMalhaBase,
    ImagensDoCatalogo, InstanciaDeMalha, MalhaDoModeloLivre, MalhaMundo, MalhasDoModeloLivre,
    ObjetoVista, PapelIa, ParteImportada, PartesEmQuarentena, PartesOcultas, PecaDoObjeto,
    RUGOSIDADE_PADRAO_CHAPA, RUGOSIDADE_PADRAO_DECORACAO, ReferenciaObjeto, TipoIa, VeioAparencia,
    VersaoDoRecurso, caixa_da_decoracao, caixa_p99_no_espaco_da_vista, impressao_confere,
    impressao_da_parte, partes_da_importada, partes_em_quarentena_validas, partes_ocultas_validas,
    rotacao_do_eixo_para_cima,
};
pub use corte::PlanoDeCorte;
pub use gpu::{
    COR_DO_CONTORNO_DE_SELECAO, ImagemCor, ImagemId, MemoriaGeometriaGpu, ModoVista, OpcoesDesenho,
    Renderizador,
};
pub use limite_de_malha::{
    EntradaDoTeto, ExcessoDeMalha, ForaDoDesenho, PecaForaDoDesenho, escolher_fora_do_desenho,
};
pub use maquete::{FUNDO_MAQUETE, FUNDO_MINIATURA, PaletaMaquete, VarianteMaquete};
pub use matematica::{Caixa3, Mat4, V3};
pub use modelo::Projecao;
pub use montagem::{Destaque3d, Linha3d};
pub use quarentena::{
    COR_CAIXA_QUARENTENA, CaixaDeQuarentena, LADO_CAIXA_PADRAO_MM, acertar_caixa_de_quarentena,
    caixas_de_quarentena, linha_tracejada, linhas_da_caixa_tracejada, linhas_de_quarentena,
};
pub use realista::{
    Ceu, MemoriaRealista, OpcoesRealista, OpcoesSol, OrigemDoSol, QualidadeRealista,
    memoria_estimada, memoria_estimada_com_texturas,
};
pub use wgpu;
