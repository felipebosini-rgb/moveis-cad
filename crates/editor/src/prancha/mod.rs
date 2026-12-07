//! A lógica da aba **Prancha** do CAD 2D (etapa 6C), sem janela e sem GPU: a prancha ativa, a
//! ferramenta, janelas de vista (pôr, mover, redimensionar, travar, apagar), entrar numa vista para
//! desenhar nela, tabelas de penas da empresa, exportar o PDF e imprimir pelo PDF.
//!
//! # Partes
//!
//! - [`janela`]: a geometria pura da janela no papel (retângulo, alças, mover, redimensionar,
//!   tamanho inicial, conversão papel <-> vista, o ponto 6 da revisão do 6A).
//! - [`operacoes`]: tudo o que **muda o projeto**: pranchas, vistas nomeadas, janelas e carimbo.
//!   **Uma operação = um passo do desfazer único**; a recusa volta como `Err(texto)` sem rastro no
//!   histórico.
//! - [`tabelas`]: as tabelas de penas da empresa (texto JSON entra e sai; o disco é do `app`).
//! - [`carimbo_empresa`]: o carimbo da empresa (bloco importado de um DXF, guardado como DXF + JSON; as
//!   pranchas **novas** nascem com ele; o disco é do `app`).
//! - [`saida`]: gerar os PDFs e os DXF, preparar a impressão e montar o comando de abrir o leitor.
//! - [`desenho2d`]: a prancha montada e o quadro viram as camadas do renderizador 2D (recorte das
//!   janelas, penas, alças, retângulo do arrasto, a vista aberta).
//! - [`estado`]: [`EstadoDaPrancha`], que junta as peças para a tela: mouse, teclado, zoom, enquadrar,
//!   a prancha montada com cache, o quadro por cima, entrar e sair da vista.
//!
//! # Como a tela (parte 2) usa isto
//!
//! 1. A [`Sessao`](crate::Sessao) guarda um [`EstadoDaPrancha`]. Para ler:
//!    [`Sessao::prancha`](crate::Sessao::prancha). Para agir:
//!    [`Sessao::prancha_com`](crate::Sessao::prancha_com), que empresta o estado e o
//!    [`Mundo`](crate::planta::Mundo) (projeto + histórico) e registra o que foi aplicado (arquivo,
//!    alterado, cena 3D).
//! 2. A cada quadro: [`EstadoDaPrancha::definir_tamanho`], [`EstadoDaPrancha::montar`] (o que
//!    desenhar: `MontadaDaPrancha.exibicao` com a tabela de penas) e [`EstadoDaPrancha::quadro`]
//!    (o que desenhar por cima: janelas, alças, seleção, prévia do comando).
//! 3. Mouse e teclado: [`EstadoDaPrancha::mover_mouse`], [`botao_baixo`](EstadoDaPrancha::botao_baixo),
//!    [`botao_cima`](EstadoDaPrancha::botao_cima), [`duplo_clique`](EstadoDaPrancha::duplo_clique),
//!    [`roda`](EstadoDaPrancha::roda), [`tecla`](EstadoDaPrancha::tecla),
//!    [`linha_enter`](EstadoDaPrancha::linha_enter) e [`acionar`](EstadoDaPrancha::acionar) (os
//!    comandos da etapa 5, no papel e dentro da vista).
//! 4. Painéis: [`operacoes::linhas_das_pranchas`], [`operacoes::linhas_das_vistas`],
//!    [`operacoes::janelas_da_prancha`], e as operações (`criar_prancha`, `mudar_formato`,
//!    `definir_campo_do_carimbo`, `escolher_tabela_de_penas`, `criar_vista_do_seletor`,
//!    `mudar_escala_da_vista`, `apagar_vista`, `trocar_vista_da_janela`...).
//! 5. Penas: [`EstadoDaPrancha::editar_tabelas`], [`carregar_tabelas`](EstadoDaPrancha::carregar_tabelas)
//!    e [`tomar_tabelas_para_gravar`](EstadoDaPrancha::tomar_tabelas_para_gravar).
//! 6. Exportar e imprimir: [`EstadoDaPrancha::exportar`] e [`EstadoDaPrancha::imprimir`] devolvem
//!    bytes e avisos; quem grava e abre o leitor é o `app` (diálogo `rfd` e `std::process::Command`).
//!
//! # Papel e vista
//!
//! Sem vista aberta, a [`Planta`](crate::planta::Planta) da prancha desenha **no papel** (mm de
//! papel, `AlvoDaEdicao::Papel`). Com [`EstadoDaPrancha::entrar_na_vista`] (duplo clique na janela,
//! como o MSPACE do AutoCAD), desenha **na vista** (`AlvoDaEdicao::Vista`): coordenadas do modelo,
//! guardadas no desenho livre da vista; as linhas geradas ficam só de leitura e capturam. Esc ou
//! duplo clique fora da janela sai.

pub mod carimbo_empresa;
pub mod desenho2d;
pub mod estado;
pub mod janela;
pub mod operacoes;
pub mod saida;
pub mod tabelas;

pub use estado::{
    AlcaDaJanela, DentroDaVista, EstadoDaPrancha, FerramentaDaPrancha, MontadaDaPrancha,
    PIXELS_POR_MM_A_100, QuadroDaPrancha, TOLERANCIA_DA_ALCA_PX,
};
pub use janela::{Canto, Retangulo, TransformacaoDaVista};
pub use operacoes::{CarimboAplicado, EscopoDoCarimbo, InfoDaJanela};
pub use saida::{
    ArquivoGerado, AvisoDaSaida, ComandoDeAbrir, ComoSai, Impressao, PedidoDeExportacao, Quais,
    SaidaDeDxfs, SaidaDePdfs, SistemaDeAbrir,
};
pub use tabelas::{GerenciadorDeTabelas, LinhaDaTabela, RelatorioDaImportacao, TipoDeTabela};
