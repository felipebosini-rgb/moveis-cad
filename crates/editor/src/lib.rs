//! Estado da sessão de edição do Axiordos Arq, **sem tela e sem GPU**: totalmente testável.
//!
//! # Partes
//!
//! - [`camera`]: órbita, deslocar, aproximar, vistas prontas, perspectiva/paralela, enquadrar.
//! - [`mouse`]: esquemas SketchUp / Promob / AutoCAD (botões, modificadores e roda → ações de
//!   câmera), com as fontes documentadas.
//! - [`configuracao`]: configuração do usuário (serde), com a "primeira abertura".
//! - [`selecao`]: regra de hierarquia (móvel → chapa), contexto, Esc e caixa de seleção.
//! - [`edicao_movel`]: a elevação frontal 2D do móvel selecionado, em que o clique escolhe a
//!   chapa (só seleção e realce, ligada à seleção do 3D).
//! - [`fita`]: atração (snap) e comando da fita métrica, com medida digitada.
//! - [`medida`]: leitura de "1200", "1200mm", "1,2m" em milímetros.
//! - [`abas`]: abas Planta e 3D, e o estado dividido.
//! - [`bandejas`]: o que as bandejas da direita mostram (móvel selecionado, chapas, estrutura).
//! - [`movel`]: editar um móvel paramétrico pelos painéis (medidas, materiais, vãos, frentes) e
//!   o que o painel mostra dele; inserir um móvel de um ponto de partida do catálogo.
//! - [`peca`]: o painel da peça (profundidade, recuos, material, ajustes da peça) e as contas
//!   que gravam o que se digita como ajustes do móvel.
//! - [`limites`]: o mínimo e o máximo das medidas da caixa (50 mm e o tamanho da chapa).
//! - [`importacao`]: ler um modelo 3D e sugerir as chapas (a tela de importação), sem mudar
//!   o projeto até a confirmação.
//! - [`recurso_arquivo`]: como um modelo importado e os seus externos viram um recurso só
//!   para o pacote `arquivo` (e o hash SHA-256 dele).
//! - [`planta`]: a lógica da tela Planta do CAD 2D (vista, modos, seleção, linha de comando,
//!   comandos de desenho e edição, PAREDE e ABERTURA), sem janela e sem GPU; desde a etapa 5D-1 também
//!   o seletor de vista (`planta::seletor`) e o conversor do quadro em primitivas do renderizador 2D
//!   (`planta::desenho2d`).
//! - [`sessao`]: junta tudo em torno de um [`modelo::Projeto`].
//! - [`exemplo`]: projeto de demonstração.
//!
//! Nada aqui sabe de janela, de GPU, do sistema operacional **nem do pacote `arquivo`**: o
//! arquivo chega como `Projeto` e bytes de recursos, e sai como uma fila de `Registro`s
//! aplicados ([`Sessao::tomar_registros`]) mais os bytes dos recursos importados; a
//! configuração chega como texto.
#![forbid(unsafe_code)]

pub mod abas;
pub mod bandejas;
pub mod biblioteca_empresa;
pub mod blocos_do_arquiteto;
pub mod caixa_de_medidas;
pub mod chapa_livre;
/// O formato da biblioteca da empresa (`biblioteca`), reexportado para a interface, que o usa sem depender dele
/// direto (o editor já depende dele).
pub use biblioteca;
pub mod camera;
pub mod configuracao;
mod conta;
pub mod correr;
pub mod corte_ajustavel;
pub mod edicao_movel;
pub mod encaixe;
pub mod encaixe_ao_lado;
/// A conta do encaixe da referência do arquiteto na obra (pura, sem sessão).
pub mod encaixe_da_referencia;
pub mod escolha;
pub mod exemplo;
pub mod faxina;
pub mod fita;
pub mod foto_360;
pub mod gaveteiro;
pub mod importacao;
pub(crate) mod indice_da_malha;
/// O índice de blocos do arquivo do arquiteto (a conta, sem tela e sem gravação).
pub mod indice_do_arquiteto;
pub mod inferencia;
pub mod leitura_de_modelo;
pub use chapas::limites;
pub use chapas::modulos_em_texto;
pub mod materiais_do_acervo;
pub mod medida;
pub mod mouse;
pub mod movel;
pub(crate) mod original_recebido;
pub mod painel_da_escolha;
pub mod peca;
pub mod pedido_de_corte;
pub mod peso;
pub mod plano_de_desenho;
pub mod planta;
pub mod portas_na_vista;
pub mod prancha;
pub mod recurso_arquivo;
pub mod referencia_planta;
pub mod selecao;
pub mod sessao;
pub use sessao::COR_DO_BLOCO_MARCADO;
pub use sessao::arquiteto::DadosDaRemessa;
pub use sessao::{ArcoDoCorte, SetaDoCorte, SituacaoDaSeta};
pub use sessao::{Balde, MaterialParaPintar};
pub mod simplificacao_bloco;
mod vaos_largos;
pub mod virar_chapa;

pub use abas::{Aba, AreaDeVistas};
pub use camera::{Camera, TipoProjecao, VistaPronta};
pub use configuracao::{Configuracao, DadosDoEscritorio, ModoDeTrabalho};
pub use correr::{
    CorrerRef, FolhaNoPainel, ItemDoPainel, PainelDasPortasDeCorrer, ResultadoDoCorrer,
    ler_largura_da_folha,
};
pub use corte_ajustavel::{CorteAjustavel, DirecaoDoCorte};
pub use faxina::{
    ErroFaxina, EstimativaDaFaxina, ParteQueNaoConferiu, PlanoDaFaxina, RelatorioDaFaxina,
    SnapshotDaFaxina, aplicar_plano_faxina, calcular_plano_faxina, caminho_copia_seguranca,
    estimar_faxina, estimar_faxina_com_regras, executar_faxina, executar_faxina_acompanhada,
    executar_faxina_com_regras, preparar_snapshot_faxina,
};
pub use fita::{ErroFita, Fita, Medicao, Snap, TipoSnap, ponto_no_plano_horizontal};
pub use gaveteiro::{
    CampoDoGaveteiro, GaveteiroRef, MaterialDaGaveta, MaterialDaGavetaNoPainel, MedidaDoGaveteiro,
    MedidasDaGaveta, PainelDoGaveteiro, QualSobrescrita, ResultadoDoGaveteiro,
};
pub use importacao::{
    AVISO_FALHA_EXAME, ComoEntra, DecisaoObrigatoria, EstadoDeSaude, IdentidadeDaParte, Importacao,
    LimitesDeEspessura, LinhaDaArvore, PreviaDoModelo, RespostaDeDecisao, ResultadoDaImportacao,
    Sugestao, UNIDADES,
};
#[cfg(feature = "ifc_leitura")]
pub use leitor_ifc::{
    AvisoIfc, Comparacao, Conversao, ObjetoAConferir, ReferenciaLida, ResumoAplicacao,
    SuspeitaDoRevit, TipoObjeto,
};
pub use medida::{ErroMedida, ler_medida, ler_posicao};
pub use mouse::{AcaoCamera, Botoes, EsquemaMouse, Modificadores};
pub use movel::{
    AlteracaoDeFrente, CampoDoCabideiro, EdicaoDoMovel, ErroEdicao, FamiliaDePartida,
    NaturezaDeAjuste, PapelDaFita, PapelDoMaterial, ParametrosDoMovel, PedidoDeInsercao,
    PontoDePartida, ResultadoDaEdicao,
};
pub use peca::{
    AjusteNaLista, AjusteOrfao, CampoDaPeca, Comum, MedidasEmY, PainelDaPeca, PecaDoPainel,
    PedidoDoPainel, ResultadoDaPeca,
};
pub use peso::{
    FaixaDePeso, LIMITE_INICIAL_LISTA, PedidoDeReducaoTexturas, PesoDoBloco, PesoDoProjeto,
    PesoDosMoveis, ResultadoReducaoTexturas, TETO_TOTAL_TRIANGULOS, VersaoReduzida,
    peso_do_projeto,
};
pub use planta::InstalacoesNaPlanta;
pub use selecao::{Contexto, Item, ModoSelecao, Retangulo, Selecao};
pub use sessao::PainelDoCorte;
pub use sessao::eletrodutos::{AvisoDaEletrica, ResumoDaSugestao, avisos_da_eletrica};
pub use sessao::modulos::{ModulosInseridos, OfertaDeInsercao};
pub use sessao::{
    AchadoDoPainel, Alvo, ArquivosDoRecurso, AvisoAoAbrir, AvisosFerragens3dNaTela,
    CalculoCorrecaoBloco, CamposADefinir, ComodoParaRevestimento, CopiasNoProjeto, DadosDeForro,
    DadosDeLaje, DadosDeNivel, DadosDePilar, DadosDePiso, DadosDePonto, DadosDeViga,
    ElegibilidadeRevestimento, EntradaCorrecaoBloco, ErroDecoracao, ErroEdicaoLivre, ErroImportar,
    ErroModeloLivre, ErroQuarentena, EstadoDoArremate, EstadoDoTamponamento,
    FOLGA_PADRAO_DO_ARREMATE_MM, FRASE_AVANCO_FORA_DA_FAIXA, Ferramenta, ItemBlocoComProblema,
    LEITURAS_SEGUIDAS_FUSIVEL, LIMIAR_AMOSTRAS_FUSIVEL, LIMIAR_PERCENTUAL_FUSIVEL,
    LIMITE_DE_POSICAO_MM, LaudoPendente, LimitesDeDecoracao, LugarDoPonto, LuminariaDaCena,
    ObjetoDoAcervoPreparado, PASSO_DE_GIRO_DECORACAO_GRAUS, PIXELS_POR_PASSO_DE_ZOOM,
    POTENCIA_LUMINARIA_PADRAO_LM, PainelDoCabideiro, PedidoDeImportacao, PropriedadesDaAbertura,
    PropriedadesDaParede, PropriedadesDoPonto, PuloDeModelo, ResultadoCorrecaoBloco,
    ResumoDosCodigos, SaidaCorrecaoBloco, Sessao, SuspeitoDoRender, TEMPERATURA_LUMINARIA_PADRAO_K,
    TEXTO_CONFIRMACAO_LIBERAR, TarefaDeExame, buscar_recurso_por_impressao_de_geometria,
    deduplicar_recurso_por_geometria, estourou_limiar_fusivel,
};
pub use sessao::{
    AlvoDaAtualizacao, EnsaioDaAtualizacao, FerragemAtualizada, FerragemDeFora, MotivoDeFora,
    MovelAtualizado,
};
pub use sessao::{
    CadernoDosMoveisPronto, DadosDoProjeto, LinhaAConferir, LinhaADefinir, LinhaDaPrevia,
    MovelParaOCaderno, PassoConferido, PreviaDoCaderno, PreviaDoCadernoDosMoveis, TipoAConferir,
    TrabalhoDoCadernoDosMoveis, aviso_de_versao_anterior, objeto_citado,
};
pub use sessao::{CampoDeCompletar, PedidoDeCompletar, ResultadoDeCompletar, SituacaoDoCampo};
#[cfg(feature = "ifc_leitura")]
pub use sessao::{ler_ifc, ler_ifc_do_disco, ler_ifc_do_revit, novos_a_conferir};
pub use sessao::{ler_letras, ler_potencia, letras_do_tipo, tipo_tem_potencia};
pub use simplificacao_bloco::{
    LIMIAR_FRACAO_DO_PEDIDO, MENSAGEM_QUASE_NAO_ALIVIA, NivelDeReducao, PedidoDeSimplificacao,
    PreviaDeSimplificacao, ResultadoSimplificacao, TarefaDeSimplificacao, VersaoSimplificada,
    calcular_previa_simplificacao, formatar_erro_mm, montar_cena_vista_de_previa,
};
pub use vaos_largos::{VaoLargo, vaos_largos};
