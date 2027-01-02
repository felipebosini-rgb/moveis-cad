//! Fabricação: do projeto (chapas, usinagens, ferragens) para o que sai da serra e da máquina.
//!
//! Produto genérico para vários fornecedores de corte e vários tipos de CNC: tudo que varia
//! é campo do [`Perfil`]. OpenCutList + DXF genérico é só o perfil padrão que vem pronto
//! ([`perfis_de_fabrica`]).
//!
//! - [`perfil`]: o perfil de saída (JSON versionado), validação e nomes de camada.
//! - [`maquina`]: o cadastro da máquina CNC (mesa, ferramentas, troca automática) dentro do perfil.
//! - [`peca`]: a peça de fabricação (medida de corte, fitas, usinagens em coordenadas de
//!   corte, número) e as ferragens por ambiente.
//! - [`verificacao`]: as travas `FB001`..`FB019`, `FB025` e `FB026`, e as `CH` do pacote `chapas`, num relatório só.
//! - [`lista`]: `lista.csv` do perfil e `orcamento.csv` (contrato com o Marcenaria App).
//! - [`resumo`]: `resumo.txt` com perfil, motor, avisos aceitos e SHA-256 dos arquivos.
//! - [`dxf`]: escritor de DXF R12 por peça (contorno, furos, rasgos, rebaixos em camadas do perfil).
//! - [`conferidor`]: lê o G-code como a máquina leria e prova que ele faz a trajetória (não gera nada).
//! - [`etiquetas`]: `etiquetas.pdf` (uma por peça física, croqui, Code 128), com PDF e Code 128
//!   escritos pelo pacote (módulos internos `pdf` e `code128`).
//! - [`plano_corte`]: plano de corte (dois cálculos, fica o de menos chapas) e o `plano.pdf` (módulo interno `plano_pdf`).
//! - [`segundo_plano`] (interno): o segundo cálculo do plano de corte com `bin-packing`, que só fica se gastar menos chapas.
//! - [`conferencia_do_plano`]: confere o plano de corte pronto, sem usar o código que o calculou.
//! - [`nesting`] (interno): arranjo livre das peças na chapa, com a fresa de contorno e a folga.
//! - [`perfis_da_empresa`]: catálogo de perfis (de fábrica + da empresa, em disco).
//! - [`sessao_de_exportacao`]: a lógica da tela de exportação.
//! - [`exportar`]: roda as travas, gera os arquivos e grava a pasta sem sobrescrever.
//! - [`gcode`]: o programa G-code de cada chapa, no dialeto do cadastro da máquina (ponto de partida, não validado).
//! - [`saida_gcode`]: junta trajetória, gerador e conferidor: os programas do projeto, um por chapa.
//! - [`caminho_da_fresa`]: a cena da janela "Caminho da fresa" (peças, cortes, tempo), sem interface.
//! - [`arquivo_de_maquina`]: o arquivo `.axmaq`, o cadastro de uma CNC para instalar em outro computador.
//! - [`arquivo_de_perfil`]: o arquivo `.axperfil`, o perfil inteiro (com a máquina) para levar a outra empresa ou central.
//! - [`maquina_no_perfil`]: importar o `.axmaq` para um perfil da empresa e salvar a máquina de volta.

pub mod arquivo_de_maquina;
pub mod arquivo_de_perfil;
pub mod caminho_da_fresa;
pub(crate) mod code128;
pub mod conferencia_do_plano;
pub mod conferidor;
pub mod dxf;
pub mod etiquetas;
pub mod exportar;
pub mod gcode;
pub mod lista;
pub mod maquina;
pub mod maquina_no_perfil;
pub(crate) mod nesting;
pub(crate) mod pdf;
pub mod peca;
pub mod perfil;
pub mod perfis_da_empresa;
pub mod plano_corte;
pub(crate) mod plano_dxf;
pub(crate) mod plano_pdf;
pub mod resumo;
pub mod saida_gcode;
pub(crate) mod segundo_plano;
pub mod sessao_de_exportacao;
pub mod trajetoria;
pub mod verificacao;
pub mod versao_do_desenho;

#[cfg(test)]
mod testes_comuns;

pub use arquivo_de_maquina::{ArquivoDeMaquina, ErroDoArquivo, ler_arquivo_de_maquina};
pub use arquivo_de_perfil::{
    ErroDoArquivoDePerfil, PerfilDoArquivo, arquivo_do_perfil, ler_arquivo_de_perfil,
};
pub use dxf::{DxfDaPeca, SaidaDxf};
pub use exportar::{
    ErroExportacao, Exportacao, chave_do_aviso, exportar, gravar_pasta, sanear_nome,
    verificar_exportacao,
};
pub use lista::{
    FIM_DE_LINHA, escrever_lista, escrever_orcamento, linhas_para_colar, primeiras_linhas,
};
pub use maquina::{ConfigMaquina, EixoDaMesa, Ferramenta, Mesa, TipoFerramenta, UsoDaFresa, ZeroZ};
pub use peca::{
    BordaInclinada, FerragemAgregada, FitaDaBorda, FitasDaPeca, PecaFabricacao,
    ferragens_do_projeto, letra_do_ambiente, limite_de_desconto, medida_de_corte, numero_da_peca,
    pecas_do_projeto, usinagem_em_coordenadas_de_corte,
};
pub use perfil::{
    CamposDaEtiqueta, ConfigEtiquetas, ConfigNesting, ConfigPlano, ErroPerfil, FichaDaMaquina,
    FormatoEtiqueta, MomentoDaUsinagem, NumeroDoGrupo, Perfil, PrimeiroLado, SituacaoDoTeste,
    SobraEm, TextosDaLista, VERSAO_FORMATO_PERFIL, Variaveis, perfis_de_fabrica, renderizar_camada,
    renderizar_camada_para, validar_nome_de_camada,
};
pub use plano_corte::{
    ChapaDoPlano, ErroPlano, NestingUsado, PecaPosicionada, Plano, ResumoDoMaterial, planejar,
};
pub use resumo::{DadosDoResumo, FerragemQueFura, escrever_resumo, sha256_do_perfil, sha256_hex};
pub use saida_gcode::{SaidaGcode, gcode_do_projeto};
pub use verificacao::{Nivel, Saidas, Verificacao, saidas_bloqueadas, verificar, verificar_chapas};
pub use versao_do_desenho::{VersaoDoMovel, lista_de_versoes, versoes_do_desenho};

/// **Só para testes.** O escritor de DXF sem as travas: nada aqui confere `FB004`, `FB005`,
/// `FB009`, `FB013` ou `FB014`. O código de produção usa [`exportar`], que as roda antes de
/// gerar qualquer arquivo. Escondido da documentação de propósito.
#[doc(hidden)]
pub mod para_testes {
    use crate::dxf::{DxfDaPeca, SaidaDxf};
    use crate::etiquetas::gerar_etiquetas;
    use crate::peca::PecaFabricacao;
    use crate::perfil::Perfil;

    /// DXF de uma peça, sem travas. Só para testes.
    pub fn dxf_da_peca(perfil: &Perfil, peca: &PecaFabricacao) -> Result<DxfDaPeca, String> {
        crate::dxf::dxf_da_peca(perfil, peca)
    }

    /// O `etiquetas.pdf` de uma lista de peças, sem travas (`material` dá o texto do material
    /// de cada peça). Só para testes.
    pub fn etiquetas_pdf(
        perfil: &Perfil,
        obra: &str,
        pecas: &[PecaFabricacao],
        material: &dyn Fn(&PecaFabricacao) -> String,
        furacao_liberada: bool,
    ) -> Vec<u8> {
        tentar_etiquetas_pdf(perfil, obra, pecas, material, furacao_liberada)
            .expect("etiquetas devem caber")
    }

    /// Como [`etiquetas_pdf`], mas devolve o erro quando algo não cabe na etiqueta. Só para
    /// testes.
    pub fn tentar_etiquetas_pdf(
        perfil: &Perfil,
        obra: &str,
        pecas: &[PecaFabricacao],
        material: &dyn Fn(&PecaFabricacao) -> String,
        furacao_liberada: bool,
    ) -> Result<Vec<u8>, String> {
        gerar_etiquetas(obra, perfil, pecas, material, furacao_liberada)
    }

    /// Os `dxf/...` de uma lista de peças, sem travas. Só para testes.
    pub fn gerar_dxf(perfil: &Perfil, pecas: &[PecaFabricacao]) -> Result<SaidaDxf, String> {
        crate::dxf::gerar_dxf(perfil, pecas)
    }
}
