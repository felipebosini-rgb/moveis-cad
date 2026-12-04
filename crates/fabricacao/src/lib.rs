//! Fabricação: do projeto (chapas, usinagens, ferragens) para o que sai da serra e da máquina.
//!
//! Produto genérico para vários fornecedores de corte e vários tipos de CNC: tudo que varia
//! é campo do [`Perfil`]. OpenCutList + DXF genérico é só o perfil padrão que vem pronto
//! ([`perfis_de_fabrica`]).
//!
//! - [`perfil`]: o perfil de saída (JSON versionado), validação e nomes de camada.
//! - [`peca`]: a peça de fabricação (medida de corte, fitas, usinagens em coordenadas de
//!   corte, número) e as ferragens por ambiente.
//! - [`verificacao`]: as travas `FB001`..`FB012` e as `CH` do pacote `chapas` num relatório só.

pub mod peca;
pub mod perfil;
pub mod verificacao;

#[cfg(test)]
mod testes_comuns;

pub use peca::{
    FerragemAgregada, FitaDaBorda, FitasDaPeca, PecaFabricacao, ferragens_do_projeto,
    letra_do_ambiente, limite_de_desconto, medida_de_corte, numero_da_peca, pecas_do_projeto,
    usinagem_em_coordenadas_de_corte,
};
pub use perfil::{
    ErroPerfil, Perfil, VERSAO_FORMATO_PERFIL, Variaveis, perfis_de_fabrica, renderizar_camada,
};
pub use verificacao::{Nivel, Saidas, Verificacao, saidas_bloqueadas, verificar, verificar_chapas};
