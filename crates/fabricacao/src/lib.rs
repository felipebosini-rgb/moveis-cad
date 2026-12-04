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
//! - [`lista`]: `lista.csv` do perfil e `orcamento.csv` (contrato com o Marcenaria App).
//! - [`resumo`]: `resumo.txt` com perfil, motor, avisos aceitos e SHA-256 dos arquivos.
//! - [`dxf`]: escritor de DXF R12 por peça (contorno, furos, rasgos, rebaixos em camadas do perfil).
//! - [`exportar`]: roda as travas, gera os arquivos e grava a pasta sem sobrescrever.

pub mod dxf;
pub mod exportar;
pub mod lista;
pub mod peca;
pub mod perfil;
pub mod resumo;
pub mod verificacao;

#[cfg(test)]
mod testes_comuns;

pub use dxf::{DxfDaPeca, SaidaDxf, dxf_da_peca, gerar_dxf};
pub use exportar::{
    ErroExportacao, Exportacao, chave_do_aviso, exportar, gravar_pasta, sanear_nome,
};
pub use lista::{FIM_DE_LINHA, escrever_lista, escrever_orcamento};
pub use peca::{
    FerragemAgregada, FitaDaBorda, FitasDaPeca, PecaFabricacao, ferragens_do_projeto,
    letra_do_ambiente, limite_de_desconto, medida_de_corte, numero_da_peca, pecas_do_projeto,
    usinagem_em_coordenadas_de_corte,
};
pub use perfil::{
    ErroPerfil, MomentoDaUsinagem, NumeroDoGrupo, Perfil, SobraEm, TextosDaLista,
    VERSAO_FORMATO_PERFIL, Variaveis, perfis_de_fabrica, renderizar_camada, renderizar_camada_para,
    validar_nome_de_camada,
};
pub use resumo::{DadosDoResumo, escrever_resumo, sha256_do_perfil, sha256_hex};
pub use verificacao::{Nivel, Saidas, Verificacao, saidas_bloqueadas, verificar, verificar_chapas};
