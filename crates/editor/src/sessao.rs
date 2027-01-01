//! A sessão de edição: tudo o que a tela precisa saber, sem tela e sem GPU.
//!
//! Guarda o [`Projeto`] e o seu [`Historico`], as cenas importadas, a câmera, a seleção, a
//! fita métrica, as linhas-guia, as abas e a configuração do usuário. A tela (pacote `app`)
//! traduz eventos do sistema para chamadas daqui e desenha o que a sessão diz.
//!
//! # Desfazer e refazer
//!
//! Só mudanças do projeto (importar decoração, por enquanto) entram no histórico; câmera,
//! seleção e fita não. As chamadas a `Historico::desfazer/refazer` ficam **todas** em
//! [`Sessao::passo_do_historico`], para adaptar a um retorno diferente num lugar só.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use acervo::Acervos;

use importador::recursos::RecursosEmMemoria;
use importador::{Acompanhamento, ErroImportacao, Formato};
use modelo::{Alteracao, Historico, Id, PadraoConstrutivo, Projeto, Recurso, Registro};
use vista3d::matematica::{Caixa3, somar as add_ou};
use vista3d::{
    CameraVista, CenaVista, ChaveCena, Linha3d, ModoVista, ReferenciaObjeto,
    acrescentar_pisos_e_forros,
};

use crate::abas::AreaDeVistas;
use crate::camera::{Camera, TipoProjecao, VistaPronta};
use crate::configuracao::Configuracao;
use crate::corte_ajustavel::CorteAjustavel;
use crate::edicao_movel::EdicaoDaElevacao;
use crate::edicao_movel::insercao::VaoNaElevacao;
use crate::fita::{
    ContextoSnap, ErroFita, Fita, Medicao, Snap, TOLERANCIA_PADRAO_PX, TipoSnap, achar_snap_em,
};
use crate::mouse::{AcaoCamera, Botoes, EsquemaMouse, Modificadores};
use crate::portas_na_vista;
use crate::recurso_arquivo::{
    EXTENSAO_PACOTE, desempacotar, empacotar, hash_sha256, tamanho_empacotado,
};
use crate::selecao::{
    Candidato, Contexto, Item, ModoSelecao, ParteProjetada, Retangulo, Selecao,
    selecionar_por_caixa,
};
use cad2d::vistas::{FrontalDeEdicao, ParametrosVista};

/// O detalhe do desenho 3D das ferragens para um modo da vista: a maquete usa o simplificado (sem
/// as ferragens internas e as peças pequenas, com cilindros mais leves); os outros, o completo.
fn detalhe_da_vista(modo: ModoVista) -> chapas::forma3d::Detalhe {
    match modo {
        ModoVista::Maquete { .. } => chapas::forma3d::Detalhe::Simplificado,
        _ => chapas::forma3d::Detalhe::Completo,
    }
}

/// A ferramenta ativa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ferramenta {
    Selecionar,
    FitaMetrica,
    /// Câmera: arrastar com o botão esquerdo gira a vista em volta do alvo.
    Orbitar,
    /// Câmera: arrastar com o botão esquerdo desloca a vista (panorâmica).
    Panoramica,
    /// Câmera: arrastar para cima aproxima, para baixo afasta.
    Zoom,
    /// Desenho no modo de edição do modelo livre (2B): a linha, em cliques (início e fim, o fim vira o início).
    Linha,
    /// Desenho no modo de edição: retângulo, por dois cantos opostos ou por medidas digitadas.
    Retangulo,
    /// Desenho no modo de edição: círculo, pelo centro e pelo raio (ou pelo raio digitado).
    Circulo,
    /// No modo de edição (2C, parte C): puxa uma face para fora ou para dentro do modelo. Clique na face e clique de
    /// novo (ou digite a distância e tecle Enter). Só existe dentro do modo, como as de desenho.
    Puxar,
    /// No modo de edição (2C, parte D): contorno paralelo da face (para dentro ou para fora), por clique ou digitado.
    /// Clique na face e clique de novo (ou digite a distância e tecle Enter). Só existe dentro do modo.
    Offset,
    /// No modo de edição (2D, parte C): move o que está escolhido, ou o que está sob o cursor, da partida à chegada.
    /// Só existe dentro do modo.
    Mover,
    /// No modo de edição (2D, parte E): gira o que está escolhido, em três cliques (centro, direção e ângulo).
    Girar,
    /// No modo de edição (2D, parte E): escala o que está escolhido, em três cliques (ponto fixo, referência e tamanho).
    Escala,
    /// Apaga arestas, faces ou componentes do modo de edição, por clique ou arrasto.
    Borracha,
    /// No modo de edição do modelo livre: pinta faces com o material do balde. Só existe dentro do modo.
    Pintar,
    /// Encaixa a referência do arquiteto na obra: clique no modelo e no lugar dele na obra, em dois pares.
    Encaixar,
}

/// Cor da caixa tracejada de um bloco isolado selecionado (ver `Sessao::anotacoes`): a cor de seleção
/// do resto do app (planta e prancha), que tem contraste sobre o fundo creme da vista (ver o teste),
/// e não é a laranja da caixa de quarentena.
pub const COR_CAIXA_QUARENTENA_SELECIONADA: [u8; 4] = crate::planta::desenho2d::AZUL_DA_SELECAO;

impl Ferramenta {
    /// Se é uma das ferramentas de câmera (o botão esquerdo move a vista, não seleciona).
    pub const fn e_de_camera(self) -> bool {
        matches!(
            self,
            Ferramenta::Orbitar | Ferramenta::Panoramica | Ferramenta::Zoom
        )
    }

    /// Se é uma ferramenta do modo de edição do modelo livre que desenha ou muda a geometria (linha, retângulo, círculo,
    /// borracha e puxar). Só existe dentro do modo: fora dele, `definir_ferramenta` não a aceita.
    pub const fn e_de_desenho(self) -> bool {
        matches!(
            self,
            Ferramenta::Linha
                | Ferramenta::Retangulo
                | Ferramenta::Circulo
                | Ferramenta::Borracha
                | Ferramenta::Puxar
                | Ferramenta::Offset
                | Ferramenta::Mover
                | Ferramenta::Girar
                | Ferramenta::Escala
                | Ferramenta::Pintar
        )
    }

    /// Se é Mover, Girar ou Escala: as três pegam o que está escolhido, marcam um ponto e gravam com o mesmo Ctrl.
    pub const fn e_de_transformacao(self) -> bool {
        matches!(
            self,
            Ferramenta::Mover | Ferramenta::Girar | Ferramenta::Escala
        )
    }
}

/// Pixels lógicos de arrasto vertical por passo de zoom, com a ferramenta Zoom.
pub const PIXELS_POR_PASSO_DE_ZOOM: f64 = 40.0;

/// Quanto uma medida da fita pode sair do eixo X (em Y ou em Z, em mm) e ainda valer como
/// largura horizontal de um vão.
const TOLERANCIA_DO_EIXO: f64 = 0.05;

mod a_conferir;
mod a_definir;
mod aparencia;
pub(crate) mod arquiteto;
mod atualizar_ferragens;
pub mod blocos_do_arquiteto;
mod cabideiro;
mod codigos_externos;
mod completar;
mod conferencia;
pub mod encaixar;
use crate::materiais_do_acervo;
pub use aparencia::{
    AplicacaoDoAcervo, ComodoParaRevestimento, ElegibilidadeRevestimento, MaterialDaSelecao,
};
pub use arremate::{EstadoDoArremate, FOLGA_PADRAO_DO_ARREMATE_MM};
pub use atualizar_ferragens::{
    AlvoDaAtualizacao, EnsaioDaAtualizacao, FerragemAtualizada, FerragemDeFora, MotivoDeFora,
    MovelAtualizado,
};
pub use cabideiro::PainelDoCabideiro;
pub use codigos_externos::ResumoDosCodigos;
pub use completar::{CampoDeCompletar, PedidoDeCompletar, ResultadoDeCompletar, SituacaoDoCampo};
pub use conferencia::CopiasNoProjeto;
pub use dados_do_projeto::DadosDoProjeto;
pub use decoracao::{Alvo, ErroDecoracao, LIMITE_DE_POSICAO_MM, PASSO_DE_GIRO_DECORACAO_GRAUS};
use fusivel::EstadoFusivelRender;
pub use fusivel::{
    LEITURAS_SEGUIDAS_FUSIVEL, LIMIAR_AMOSTRAS_FUSIVEL, LIMIAR_PERCENTUAL_FUSIVEL,
    SuspeitoDoRender, estourou_limiar_fusivel,
};
#[cfg(feature = "ifc_leitura")]
pub use ifc::{ler_ifc, ler_ifc_do_disco, ler_ifc_do_revit, novos_a_conferir};
pub use importar::{
    ObjetoDoAcervoPreparado, PedidoDeImportacao, buscar_recurso_por_impressao_de_geometria,
    deduplicar_recurso_por_geometria,
};
pub use modelo_livre::ErroModeloLivre;
pub(crate) use obra::nome_de_ambiente_sugerido;
pub use obra::{DadosDeForro, DadosDeNivel, DadosDePiso};
pub use obra_objetos::{
    DadosDeLaje, DadosDePilar, DadosDePonto, DadosDeViga, LugarDoPonto, PropriedadesDoPonto,
    ler_letras, ler_potencia, letras_do_tipo, tipo_tem_potencia,
};
use quarentena::PassoSessao;
pub use quarentena::{
    AchadoDoPainel, CalculoCorrecaoBloco, EntradaCorrecaoBloco, ErroQuarentena,
    ItemBlocoComProblema, LaudoPendente, LuminariaDaCena, POTENCIA_LUMINARIA_PADRAO_LM,
    ResultadoCorrecaoBloco, SaidaCorrecaoBloco, TEMPERATURA_LUMINARIA_PADRAO_K,
    TEXTO_CONFIRMACAO_LIBERAR, TarefaDeExame,
};
pub use tamponamento::{EstadoDoTamponamento, FRASE_AVANCO_FORA_DA_FAIXA};
mod ancora_da_camera;
mod arco_do_corte;
mod arquitetura;
mod arremate;
mod ceu;
mod chapa_livre;
mod contorno_do_corte;
mod correr;
mod corte_3d;
mod seta_do_corte;
pub use arco_do_corte::ArcoDoCorte;
pub use corte_3d::PainelDoCorte;
pub use seta_do_corte::{ArrastoAlcaCorte, SetaDoCorte, SituacaoDaSeta};
mod dados_do_projeto;
mod decoracao;
mod desenho_livre;
mod edicao_livre;
mod girar_escala_livre;
pub(crate) mod grupos_livres;
mod juntar_livre;
mod offset_livre;
mod pintar_livre;
mod puxar_livre;
mod realce_da_borda;
mod transformar_livre;
mod virar_chapa;
pub use desenho_livre::ErroDesenhoLivre;
pub use edicao_livre::ErroEdicaoLivre;
pub use pintar_livre::{Balde, MaterialParaPintar};
mod eletro;
pub mod eletrodutos;
pub(crate) use eletro::apagar_eletro_no_tx;
pub(crate) mod caixa_do_movel;
mod elevacao;
mod encostar;
mod foto_360;
pub use foto_360::{Foto360, PlanoDaFoto360};
mod fusivel;
mod gaveteiro;
#[cfg(feature = "ifc_leitura")]
mod ifc;
mod importar;
mod lista_de_blocos;
pub use lista_de_blocos::COR_DO_BLOCO_MARCADO;
mod modelo_livre;
pub(crate) mod modulos;
mod movel;
mod nascer_no_canto;
mod obra;
mod obra_objetos;
mod peca;
mod planta_modelo;
pub use planta_modelo::{CamposADefinir, PropriedadesDaAbertura, PropriedadesDaParede};
mod saidas;
mod vista_da_referencia;
mod vista_de_corte;
pub use a_conferir::{LinhaAConferir, PassoConferido, TipoAConferir, objeto_citado};
pub use a_definir::LinhaADefinir;
pub use saidas::aviso_de_versao_anterior;
pub use saidas::{
    CadernoDosMoveisPronto, LinhaDaPrevia, MovelParaOCaderno, PreviaDoCaderno,
    PreviaDoCadernoDosMoveis, TrabalhoDoCadernoDosMoveis,
};
pub use saidas::{perfis_de_ifc, perfis_de_quantitativos};
pub(crate) mod quarentena;
mod tamponamento;
mod trava_do_arquiteto;
pub use trava_do_arquiteto::TirarDoArquiteto;
mod vaos_largos;

/// Por que uma importação falhou.
#[derive(Debug)]
#[non_exhaustive]
pub enum ErroImportar {
    /// Não foi possível montar a lista de blocos do arquivo do arquiteto; o motivo diz por quê.
    IndiceDeBlocos(String),
    /// O arquivo não pôde ser lido como modelo 3D.
    Arquivo(ErroImportacao),
    /// O projeto recusou a mudança.
    Projeto(modelo::Erro),
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// A unidade pedida não é um número finito maior que zero.
    UnidadeInvalida,
    /// A troca de arquivo de um bloco só entra como bloco (decoração): não se troca por chapas livres.
    TrocaSoDeBloco,
    /// O bloco é o modelo do arquiteto (a referência da conferência): não se troca o arquivo dele.
    ModeloDoArquiteto,
    /// O arquivo (glTF, Collada) ou o formato dele já define a unidade: não se troca.
    UnidadeInformadaNoArquivo,
    /// Remover os pontos perdidos apagaria o bloco inteiro: a remoção não foi aplicada.
    PontosPerdidosApagariamOBloco,
    /// Não achou nenhum ponto perdido para remover (o nó sumiu com a limpeza da cena, ou a caixa
    /// não pega nada): a decisão não é marcada como aplicada, e nada mudou.
    PontosPerdidosNaoRemovidos,
    /// O conteúdo da decoração (o modelo e os externos que ele leu) passa do que o arquivo do
    /// projeto aceita por recurso.
    DecoracaoGrande {
        nome: String,
        tamanho: u64,
        limite: u64,
    },
    /// Somada às decorações que o projeto já tem, a nova passaria do que o arquivo do projeto
    /// aceita no total.
    DecoracoesPassamDoTotal {
        nome: String,
        tamanho: u64,
        presente: u64,
        limite: u64,
        /// Quanto de `presente` é de decorações importadas e desfeitas que o arquivo ainda
        /// retém (saem da memória do arquivo quando o projeto é salvo).
        retidas_sem_uso: u64,
    },
    /// O objeto do acervo não pôde ser lido (a pasta do acervo não confere: arquivo faltando,
    /// alterado ou o item não existe). A mensagem diz qual e por quê.
    Acervo(String),
    /// Há achados que pedem decisão da pessoa (`B06`, `B17` ou `B12`) antes de confirmar.
    DecisoesPendentes(usize),
    /// Falha ao gravar ou reler a versão limpa `.glb` do bloco.
    EscritaVersaoLimpa(String),
    /// O eletrodoméstico não pôde ser gerado ou não é um eletrodoméstico (a mensagem diz por quê).
    Eletrodomestico(String),
    /// O arquivo que a importação leu do disco não está mais no lugar, ou não abre: não dá para
    /// reler para trocar a unidade ou aplicar a decisão. Nada mudou.
    OriginalNaoAchado { nome: String },
    /// O arquivo que a importação leu do disco mudou depois (outro tamanho ou outro conteúdo).
    /// Nada mudou.
    OriginalMudou { nome: String },
}

impl ErroImportar {
    /// Quando a importação falhou porque o arquivo não abriu (erro de leitura, formato, tempo ou
    /// limite — exceto cancelamento), devolve o laudo `B18` pronto para exibição, sem gravar nada
    /// no projeto.
    pub fn laudo_b18(&self) -> Option<inspecao::Laudo> {
        let ErroImportar::Arquivo(erro) = self else {
            return None;
        };
        if matches!(erro, ErroImportacao::Cancelado) {
            return None;
        }
        let (codigo_motivo, motivo) = erro.motivo_para_laudo();
        Some(inspecao::Laudo::arquivo_nao_abre(
            &inspecao::RegrasDeInspecao::padrao(),
            motivo,
            format!("{codigo_motivo:?}"),
        ))
    }
}

/// O que o arquivo do projeto aceita guardar de decorações. O programa os define a partir dos
/// limites do pacote `arquivo` (o editor não o conhece); sem eles a sessão não recusa nada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitesDeDecoracao {
    /// Tamanho máximo do conteúdo gravado de uma decoração (modelo e externos), em bytes.
    pub por_decoracao: u64,
    /// Soma máxima do conteúdo gravado de todas as decorações que o projeto cita, em bytes.
    pub total: u64,
}

/// Bytes em MiB com uma casa, para as mensagens ("256,0 MiB").
fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0)).replace('.', ",")
}

impl std::fmt::Display for ErroImportar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroImportar::Arquivo(e) => e.fmt(f),
            ErroImportar::Projeto(e) => write!(f, "O projeto recusou a importação: {e}"),
            ErroImportar::SomenteLeitura => {
                f.write_str("O projeto está aberto só para leitura: não dá para importar.")
            }
            ErroImportar::IndiceDeBlocos(motivo) => {
                write!(f, "não foi possível listar os blocos do arquivo: {motivo}")
            }
            ErroImportar::UnidadeInvalida => {
                f.write_str("A unidade precisa ser um número maior que zero.")
            }
            ErroImportar::UnidadeInformadaNoArquivo => f.write_str(
                "A unidade já é definida pelo arquivo (ou pelo formato dele); ela não pode ser trocada.",
            ),
            ErroImportar::PontosPerdidosApagariamOBloco => f.write_str(
                "Remover os pontos perdidos apagaria o bloco inteiro: nada foi removido. Mantenha assim ou revise o bloco.",
            ),
            ErroImportar::PontosPerdidosNaoRemovidos => f.write_str(
                "Não foi possível remover os pontos perdidos: nenhum ponto foi achado no bloco. Nada mudou; a decisão continua pendente.",
            ),
            ErroImportar::DecoracaoGrande {
                nome,
                tamanho,
                limite,
            } => write!(
                f,
                "{nome} tem {} com os arquivos que ele usa; o arquivo do projeto aceita até {} por decoração.",
                mib(*tamanho),
                mib(*limite)
            ),
            ErroImportar::DecoracoesPassamDoTotal {
                nome,
                tamanho,
                presente,
                limite,
                retidas_sem_uso,
            } => {
                write!(
                    f,
                    "{nome} ({}) não cabe no arquivo do projeto: as decorações que ele já tem somam {} e o limite é {}.",
                    mib(*tamanho),
                    mib(*presente),
                    mib(*limite)
                )?;
                if *retidas_sem_uso > 0 {
                    write!(
                        f,
                        " {} são de decorações importadas e desfeitas: salve o projeto para liberar esse espaço.",
                        mib(*retidas_sem_uso)
                    )?;
                }
                Ok(())
            }
            ErroImportar::Acervo(texto) => f.write_str(texto),
            ErroImportar::ModeloDoArquiteto => {
                f.write_str(trava_do_arquiteto::TEXTO_DO_ARQUITETO)
            }
            ErroImportar::TrocaSoDeBloco => f.write_str(
                "Na troca de arquivo, o modelo entra como bloco (decoração): escolha \"Tudo como decoração\".",
            ),
            ErroImportar::DecisoesPendentes(1) => {
                f.write_str("Responda à decisão pendente em Saúde do bloco antes de importar.")
            }
            ErroImportar::DecisoesPendentes(n) => write!(
                f,
                "Responda às {n} decisões pendentes em Saúde do bloco antes de importar."
            ),
            ErroImportar::EscritaVersaoLimpa(mensagem) => {
                write!(f, "Não foi possível gerar a versão limpa do bloco: {mensagem}")
            }
            ErroImportar::Eletrodomestico(mensagem) => f.write_str(mensagem),
            ErroImportar::OriginalNaoAchado { nome } => write!(
                f,
                "Cancele e importe de novo: {nome} não foi achado ou não abre."
            ),
            ErroImportar::OriginalMudou { nome } => write!(
                f,
                "Cancele e importe de novo: {nome} mudou no disco."
            ),
        }
    }
}

impl std::error::Error for ErroImportar {}

/// Se o registro só insere materiais, itens de ferragem e recursos, e ao menos um material ou item de
/// ferragem: uma cópia do catálogo que ficou só na fila (fora do histórico). Os recursos são as imagens
/// da cópia do acervo, que entram no mesmo registro e saem com ela quando a ação é recusada. Uma cópia
/// trazida num passo que deu certo (ou fora de um passo) está no histórico e se desfaz como qualquer
/// edição; esta função só decide o que `desfazendo_copias_se_falhar` tira da fila.
fn e_copia_do_catalogo(registro: &Registro) -> bool {
    let mut tem_material_ou_ferragem = false;
    for alteracao in &registro.alteracoes {
        let (so_insercao, e_copia) = match alteracao {
            Alteracao::Materiais(e) => (e.antes.is_none() && e.depois.is_some(), true),
            Alteracao::ItensFerragem(e) => (e.antes.is_none() && e.depois.is_some(), true),
            Alteracao::Recursos(e) => (e.antes.is_none() && e.depois.is_some(), false),
            _ => return false,
        };
        if !so_insercao {
            return false;
        }
        tem_material_ou_ferragem |= e_copia;
    }
    tem_material_ou_ferragem
}

/// A extensão que o recurso tem no projeto quando o conteúdo é o arquivo principal.
fn extensao_do_formato(formato: Formato) -> &'static str {
    match formato {
        Formato::Glb => "glb",
        Formato::Gltf => "gltf",
        Formato::Obj => "obj",
        Formato::Collada => "dae",
        Formato::TresDs => "3ds",
        Formato::Fbx => "fbx",
        Formato::Skp => "skp",
        _ => "bin",
    }
}

/// Os bytes de um recurso importado: o arquivo principal e os externos que o importador leu
/// (`.bin` do glTF, `.mtl` do OBJ), por nome. **As texturas não entram**: o importador ainda
/// não lê imagens (não as pede a [`Recursos`]), então elas não são gravadas no projeto; quando a
/// vista passar a usá-las, o importador as pedirá e elas entrarão aqui sem mudar o formato. É o que o pacote `arquivo` precisa para gravar o
/// projeto sem perder a decoração.
///
/// O pacote `arquivo` guarda **um** conteúdo por recurso: [`conteudo_no_arquivo`](Self::conteudo_no_arquivo)
/// é o próprio arquivo principal quando não há externos, e um pacote
/// ([`crate::recurso_arquivo`]) com tudo quando há. O hash do recurso no projeto é o SHA-256
/// desse conteúdo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivosDoRecurso {
    /// Nome do arquivo principal, sem pasta (`casa.gltf`).
    pub nome_arquivo: String,
    /// Extensão que o recurso tem no projeto quando o conteúdo é o arquivo principal
    /// (`glb`, `obj`...).
    pub extensao_do_formato: String,
    pub principal: Arc<[u8]>,
    pub externos: BTreeMap<String, Vec<u8>>,
}

impl ArquivosDoRecurso {
    /// A extensão do recurso no pacote `arquivo`.
    pub fn extensao_no_arquivo(&self) -> &str {
        if self.externos.is_empty() {
            &self.extensao_do_formato
        } else {
            EXTENSAO_PACOTE
        }
    }

    /// O tamanho de [`conteudo_no_arquivo`](Self::conteudo_no_arquivo), sem montá-lo.
    pub fn tamanho_no_arquivo(&self) -> u64 {
        if self.externos.is_empty() {
            self.principal.len() as u64
        } else {
            tamanho_empacotado(&self.nome_arquivo, &self.principal, &self.externos)
        }
    }

    /// O conteúdo do recurso no pacote `arquivo` (o hash do recurso é o SHA-256 dele).
    pub fn conteudo_no_arquivo(&self) -> Cow<'_, [u8]> {
        if self.externos.is_empty() {
            Cow::Borrowed(&*self.principal)
        } else {
            Cow::Owned(empacotar(
                &self.nome_arquivo,
                &self.principal,
                &self.externos,
            ))
        }
    }

    /// A impressão digital do arquivo principal (nome, tamanho e SHA-256), sem os externos: é o que
    /// o bloco guarda em `arquivo_original`.
    pub fn arquivo_recebido(&self) -> modelo::ArquivoRecebido {
        modelo::ArquivoRecebido::novo(
            &self.nome_arquivo,
            self.principal.len() as u64,
            hash_sha256(&self.principal),
        )
    }
}

/// O nome de um recurso para a tela: o do arquivo original, sem a pasta.
fn nome_do_recurso(recurso: &Recurso) -> String {
    std::path::Path::new(&recurso.nome_original)
        .file_name()
        .map_or_else(
            || recurso.nome_original.clone(),
            |n| n.to_string_lossy().into(),
        )
}

/// O nome que a tela mostra para um modelo do projeto (barra de leitura, aviso de modelo ilegível ou pulado). Um
/// item da biblioteca da empresa traz o código no nome do arquivo (`biblioteca-da-empresa-<código>.glb`): a tela
/// mostra o nome do objeto que o usa (T5). Os outros, e um item sem objeto, mostram o nome do arquivo.
fn nome_para_a_tela(s: &Sessao, id: Id<Recurso>, recurso: &Recurso) -> String {
    if crate::biblioteca_empresa::id_do_item_pelo_arquivo(&recurso.nome_original).is_some()
        && let Some((_, malha)) = s.projeto.malhas().iter().find(|(_, m)| m.recurso == id)
    {
        return malha.nome.clone();
    }
    nome_do_recurso(recurso)
}

/// Controle para pular apenas o modelo 3D que está sendo lido na abertura do projeto, seguindo
/// para os demais modelos (ao contrário de [`Acompanhamento::cancelar`], que cancela tudo).
#[derive(Clone, Debug, Default)]
pub struct PuloDeModelo {
    atual: Arc<std::sync::Mutex<Option<Arc<std::sync::atomic::AtomicBool>>>>,
}

impl PuloDeModelo {
    pub fn novo() -> Self {
        Self::default()
    }

    /// Pede para pular o modelo atualmente em leitura (não faz nada se nenhum estiver lendo).
    pub fn pular_atual(&self) {
        if let Ok(guard) = self.atual.lock()
            && let Some(sinal) = guard.as_ref()
        {
            sinal.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// Se há um pedido ativo para pular o modelo atual.
    pub fn pulando_atual(&self) -> bool {
        self.atual
            .lock()
            .ok()
            .and_then(|g| {
                g.as_ref()
                    .map(|s| s.load(std::sync::atomic::Ordering::SeqCst))
            })
            .unwrap_or(false)
    }

    fn registrar(&self, sinal: Arc<std::sync::atomic::AtomicBool>) -> LimparPulo<'_> {
        if let Ok(mut guard) = self.atual.lock() {
            *guard = Some(sinal);
        }
        LimparPulo(self)
    }
}

struct LimparPulo<'a>(&'a PuloDeModelo);

impl Drop for LimparPulo<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.0.atual.lock() {
            *guard = None;
        }
    }
}

/// Dados de apresentação (não bloqueantes) dos avisos do desenho 3D das ferragens na tela.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AvisosFerragens3dNaTela {
    /// Resumo curto para a barra de status/mensagens (`""` quando não há avisos na cena).
    pub resumo_status: String,
    /// Cabeçalho do bloco de avisos no painel do móvel selecionado (`""` sem avisos no móvel).
    pub cabecalho_movel: String,
    /// Avisos das ferragens 3D filtrados para o móvel selecionado.
    pub avisos_do_movel: Vec<String>,
    /// Total de avisos das ferragens 3D na cena inteira.
    pub total_na_cena: usize,
}

/// Algo que não deu certo ao refazer a sessão a partir de um projeto aberto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AvisoAoAbrir {
    /// O conteúdo de uma decoração está no arquivo, mas não se deixou ler (modelo estragado ou
    /// de um formato que este programa não lê). O resto do projeto abre; a decoração não
    /// aparece na cena, mas o arquivo continua com os bytes dela e a tabela do projeto a cita:
    /// ela **é regravada como está**, sem perda.
    DecoracaoIlegivel { nome: String, motivo: String },
    /// A leitura desta decoração foi pulada pelo usuário ao abrir o projeto ("Pular este
    /// modelo"). Ela não aparece na cena agora, mas continua salva no arquivo.
    DecoracaoPulada { nome: String },
    /// A decoração esconde partes que viraram chapa na importação, mas a impressão gravada
    /// delas não bate com o que o importador produz hoje (o algoritmo ou os parâmetros mudaram
    /// desde então). Essas partes **não** são escondidas: a decoração pode estar mostrando uma
    /// peça duplicada sobre uma chapa.
    PartesOcultasNaoConferem { nome: String, quantidade: usize },
    /// A decoração tem partes em quarentena cuja impressão gravada não bate com o que o importador
    /// produz hoje. Por segurança, essas partes **continuam isoladas** e o programa avisa.
    PartesEmQuarentenaNaoConferem { nome: String, quantidade: usize },
    /// A decoração tinha partes listadas ao mesmo tempo em `partes_ocultas` e em
    /// `partes_em_quarentena`: prevalece a quarentena.
    PartesOcultasEEmQuarentena { nome: String, quantidade: usize },
    /// Lajes com espessura fora de 80 a 400 mm (um arquivo antigo, ou gravado por outra versão).
    /// O projeto abre normalmente; a espessura só muda com uma edição que respeite a faixa.
    LajeForaDaFaixa { nomes: Vec<String> },
    /// Coberturas com 2 ou mais águas sobre contorno não convexo (um arquivo antigo). O projeto abre;
    /// essas coberturas saem planas nas vistas, no 3D e no IFC, e o caderno pede conferência.
    CoberturaNaoConvexaComVariasAguas { nomes: Vec<String> },
    /// Coberturas com a beira de uma água cortando o contorno (S6, um arquivo antigo), que não são
    /// S1. O projeto abre; essas coberturas saem planas nas vistas, no 3D e no IFC.
    CoberturaComBeiraCortandoOContorno { nomes: Vec<String> },
    /// Modelo livre cuja geometria não abre (o projeto abre; o objeto não aparece na cena e não é apagado).
    ModeloLivreIlegivel { nome: String, motivo: String },
    /// Modelo livre cuja malha saiu incompleta (passa de um teto de desenho do núcleo): a vista não o mostra por
    /// inteiro. O objeto fica no projeto; nada é apagado.
    ModeloLivreMalhaIncompleta { nome: String },
    /// O índice de blocos de um projeto do arquiteto não se lê, ou não confere com a remessa que o cita. O projeto abre.
    IndiceDeBlocosIlegivel { nome: String, motivo: String },
}

impl std::fmt::Display for AvisoAoAbrir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AvisoAoAbrir::DecoracaoIlegivel { nome, motivo } => {
                write!(f, "Não foi possível ler a decoração {nome}: {motivo}")
            }
            AvisoAoAbrir::DecoracaoPulada { nome } => {
                write!(
                    f,
                    "A leitura da decoração {nome} foi pulada ao abrir: ela não aparece na cena, mas continua salva no arquivo."
                )
            }
            AvisoAoAbrir::PartesOcultasNaoConferem { nome, quantidade } => write!(
                f,
                "A decoração {nome} foi importada por uma versão que separava o modelo de outro jeito: {quantidade} {} dela não {} com o que o importador lê hoje e {} à mostra. Alguma peça pode estar duplicada sobre uma chapa; confira.",
                if *quantidade == 1 { "parte" } else { "partes" },
                if *quantidade == 1 {
                    "confere"
                } else {
                    "conferem"
                },
                if *quantidade == 1 { "ficou" } else { "ficaram" },
            ),
            AvisoAoAbrir::PartesEmQuarentenaNaoConferem { nome, quantidade } => write!(
                f,
                "A decoração {nome} tem {quantidade} {} em quarentena cuja impressão não confere com a leitura de hoje; por segurança, {} {} isolada{}.",
                if *quantidade == 1 { "parte" } else { "partes" },
                if *quantidade == 1 { "ela" } else { "elas" },
                if *quantidade == 1 {
                    "continua"
                } else {
                    "continuam"
                },
                if *quantidade == 1 { "" } else { "s" },
            ),
            AvisoAoAbrir::PartesOcultasEEmQuarentena { nome, quantidade } => write!(
                f,
                "A decoração {nome} tem {quantidade} {} marcada{} ao mesmo tempo como oculta e em quarentena; prevalece a quarentena.",
                if *quantidade == 1 { "parte" } else { "partes" },
                if *quantidade == 1 { "" } else { "s" },
            ),
            AvisoAoAbrir::LajeForaDaFaixa { nomes } => write!(
                f,
                "{} {} com espessura fora de {:.0} a {:.0} mm: {}. O projeto abriu normalmente; confira a espessura antes de usar.",
                nomes.len(),
                if nomes.len() == 1 { "laje" } else { "lajes" },
                modelo::ESPESSURA_LAJE_MIN_MM,
                modelo::ESPESSURA_LAJE_MAX_MM,
                nomes.join(", "),
            ),
            AvisoAoAbrir::CoberturaNaoConvexaComVariasAguas { nomes } => {
                let (sai, plana) = if nomes.len() == 1 {
                    ("sai", "plana")
                } else {
                    ("saem", "planas")
                };
                write!(
                    f,
                    "{} {} com contorno não convexo e várias águas: {}. O projeto abriu normalmente; {} {sai} {plana} nas vistas, no 3D e no IFC, sem inclinação. Divida em coberturas convexas.",
                    nomes.len(),
                    if nomes.len() == 1 {
                        "cobertura"
                    } else {
                        "coberturas"
                    },
                    nomes.join(", "),
                    if nomes.len() == 1 { "ela" } else { "elas" },
                )
            }
            AvisoAoAbrir::ModeloLivreIlegivel { nome, motivo } => {
                write!(
                    f,
                    "Não foi possível ler o modelo livre {nome}, que não aparece na vista: {motivo}. Nada foi apagado."
                )
            }
            AvisoAoAbrir::IndiceDeBlocosIlegivel { nome, motivo } => write!(
                f,
                "Não foi possível ler a lista de blocos do projeto do arquiteto {nome}: {motivo}"
            ),
            AvisoAoAbrir::ModeloLivreMalhaIncompleta { nome } => {
                write!(
                    f,
                    "O modelo livre {nome} passa do que a vista desenha: ela não mostra o objeto por inteiro. Nada foi apagado."
                )
            }
            AvisoAoAbrir::CoberturaComBeiraCortandoOContorno { nomes } => {
                let (sai, plana) = if nomes.len() == 1 {
                    ("sai", "plana")
                } else {
                    ("saem", "planas")
                };
                write!(
                    f,
                    "{} {} com a beira de uma água cortando o contorno: {}. O projeto abriu normalmente; {} {sai} {plana} nas vistas, no 3D e no IFC, sem inclinação. Escolha outra aresta de beiral ou divida a cobertura.",
                    nomes.len(),
                    if nomes.len() == 1 {
                        "cobertura"
                    } else {
                        "coberturas"
                    },
                    nomes.join(", "),
                    if nomes.len() == 1 { "ela" } else { "elas" },
                )
            }
        }
    }
}

/// Cota padrão (mm) do plano horizontal de corte da vista 3D: 1,50 m, como a planta 2D.
pub const ALTURA_CORTE_3D_PADRAO: f64 = 1500.0;

/// As caixas P99 por bloco, com a geração (versão do projeto, geração das caixas) em que foram calculadas.
type CaixasP99EmCache = ((u64, u64), BTreeMap<Id<modelo::ObjetoMalha>, [f64; 6]>);

/// A sessão de edição.
pub struct Sessao {
    projeto: Projeto,
    historico: Historico,
    importadas: BTreeMap<ChaveCena, Arc<importador::Cena>>,
    /// A impressão de geometria de cada malha limpa já medida (ver `importar::buscar_com_cache`).
    impressoes_de_geometria: importar::ImpressoesDeGeometria,
    /// Chave de cada imagem das decorações importadas e das fotos e mapas do catálogo, entre montagens da cena (o FNV não se refaz).
    chaves_das_texturas: std::cell::RefCell<vista3d::ChavesDasTexturas>,
    arquivos: BTreeMap<String, ArquivosDoRecurso>,
    /// Bytes JSON opacos dos laudos carregados do `.axarq` ou registrados na sessão
    /// (nome `<hash>-<mm>-v<versao>.json` → bytes).
    laudos: BTreeMap<String, Vec<u8>>,
    /// Backup interno de laudos removidos durante a faxina para que `desfazer()` restaure os
    /// laudos citados pelo projeto restaurado sem deixá-los como órfãos em `laudos`.
    laudos_preservados: BTreeMap<String, Vec<u8>>,
    /// Resultados de exame em segundo plano aguardando ação da pessoa (não alteram o projeto nem
    /// o histórico até a pessoa decidir).
    laudos_pendentes: BTreeMap<Id<modelo::ObjetoMalha>, LaudoPendente>,
    /// Cache de reimportação por SHA-256 do arquivo original: reaproveita a versão limpa e o
    /// laudo já calculados quando o mesmo arquivo é importado novamente.
    cache_reimportacao: BTreeMap<String, Arc<importar::CacheDeReimportacao>>,
    /// Estado transitório do fusível do render (Q7): suspeitos e ignorados nesta sessão.
    fusivel_render: EstadoFusivelRender,
    /// Luminárias criadas na sessão (ex.: botão "Pôr luminária aqui" de blocos com B14).
    luminarias: Vec<LuminariaDaCena>,
    /// Pilhas paralelas para intercalar ações de luminária e passos do `Historico` do projeto.
    passos_desfazer: Vec<PassoSessao>,
    passos_refazer: Vec<PassoSessao>,
    camera: Camera,
    /// A referência de perspectiva na face sob o cursor (ver `ancora_da_camera`). Em `Box`: a âncora tem
    /// medida e flags, e sem a caixa a `Sessao` passa do teto de tamanho de `tests/tamanho_da_sessao.rs`.
    ancora: Box<ancora_da_camera::AncoraDaCamera>,
    configuracao: Configuracao,
    selecao: Selecao,
    comodo_selecionado: Option<Id<modelo::Comodo>>,
    ferramenta: Ferramenta,
    /// Lados do próximo círculo desenhado no modo de edição (a tecla `32l` muda; fica até fechar o programa).
    lados_do_circulo: usize,
    /// O total do arquivo sem a geometria do modelo em edição, com a versão do projeto em que foi medido (B7).
    resto_do_arquivo_guardado: Option<(u64, u64)>,
    fita: Fita,
    guias: Vec<Medicao>,
    abas: AreaDeVistas,
    modo_vista: ModoVista,
    /// O corte 3D (direção, cota, lado e ângulo). Só vista: não entra no modelo.
    corte: CorteAjustavel,
    /// Arrasto da seta do corte em curso. Numa caixa: ele guarda o corte inteiro do começo, e a sessão tem teto de tamanho.
    arrasto_do_corte: Option<Box<seta_do_corte::ArrastoDoCorte>>,
    viewport: (f64, f64),
    escala: f64,
    /// A câmera inicial foi enquadrada com o tamanho padrão da vista (1000 × 700); no primeiro
    /// tamanho real, enquadra de novo.
    enquadrar_no_primeiro_tamanho: bool,
    /// A edição do móvel acabou de abrir (ou de trocar de móvel) com o tamanho antigo da vista,
    /// e a área vai mudar de tamanho (a tela se divide em elevação e 3D): enquadra de novo quando
    /// o tamanho mudar.
    reenquadrar_ao_mudar_o_tamanho: bool,
    /// A cena **da vista** (a isolada do móvel, com a edição aberta; senão, a do projeto).
    cena: Option<Arc<CenaVista>>,
    /// A cena do projeto inteiro (para o que não é vista: lugar de inserir, por exemplo).
    cena_completa: Option<Arc<CenaVista>>,
    /// Malhas dos modelos livres (cache: só se refaz quando a geometria muda; ver `modelo_livre.rs`).
    malhas_livres: BTreeMap<Id<modelo::ObjetoLivre>, modelo_livre::MalhaDeModeloLivre>,
    /// Modelos livres cuja geometria não abre, com o motivo (o aviso da abertura).
    falhas_livres: BTreeMap<Id<modelo::ObjetoLivre>, modelo_livre::FalhaDeModeloLivre>,
    /// Quantas tesselações de modelo livre a sessão fez (para os testes do cache).
    tesselacoes_livres: u64,
    /// I7: o que será demolido aparece no 3D só quando pedido (menu Exibir). Estado da sessão: não vai
    /// ao `.axarq` e não passa pelo desfazer.
    mostrar_a_demolir: bool,
    /// B2c2-b: se o modelo do arquiteto aparece no menu Exibir (padrão ligado). Estado da sessão: não vai
    /// ao arquivo nem ao desfazer (ver `vista_da_referencia.rs`).
    mostrar_modelo_do_arquiteto: bool,
    /// O painel "Modelo do arquiteto" aberto (ver `sessao/blocos_do_arquiteto.rs`). Estado da sessão: não
    /// vai ao arquivo nem ao desfazer.
    blocos_abertos: Option<Box<blocos_do_arquiteto::BlocosAbertos>>,
    /// O realce dos triângulos do bloco escolhido (ver `sessao/lista_de_blocos.rs`). Estado da sessão.
    destaques_do_bloco: Option<Box<lista_de_blocos::RealceDoBloco>>,
    /// As malhas do modelo do arquiteto que a cena da vista deixou de fora, como foi montada.
    fora_da_cena: BTreeSet<Id<modelo::ObjetoMalha>>,
    /// O aviso "No Realista o modelo do arquiteto não aparece." já saiu nesta sessão.
    aviso_do_realista_dado: bool,
    /// Avisos do desenho 3D das ferragens da última montagem de [`Sessao::cena_da_obra`] (ver
    /// [`Sessao::avisos_das_ferragens_3d`]).
    avisos_das_ferragens_3d: Vec<String>,
    /// Os mesmos avisos com o id do móvel dono de cada ferragem, para filtrar no painel do móvel.
    avisos_das_ferragens_3d_por_movel: Vec<chapas::forma3d::AvisoFerragem3d>,
    versao_cena: u64,
    /// O contorno do corte: o guardado, as contas e o arrasto leve (ver `contorno_do_corte.rs`).
    contorno_do_corte: Box<contorno_do_corte::EstadoDoContorno>,
    /// Identidade desta sessão, fixa desde a criação e única no processo (ver
    /// [`Sessao::identidade`]).
    identidade: u64,
    /// A câmera de antes de abrir a edição do móvel, para devolver ao sair.
    /// Numa `Box` para a `Sessao` caber no teto da pilha.
    camera_antes_da_edicao: Option<Box<Camera>>,
    mensagem: String,
    /// Registros aplicados ao projeto (transações, desfazer, refazer) que o programa ainda não
    /// entregou ao arquivo.
    registros_aplicados: Vec<Registro>,
    /// Sobe a cada registro aplicado; comparada com `versao_salva` diz se há alteração sem
    /// gravar.
    versao_do_projeto: u64,
    /// O encaixe da referência do arquiteto que está sendo feito (ver `sessao::encaixar`).
    encaixe_em_curso: Option<Box<encaixar::EncaixeEmCurso>>,
    /// A versão do projeto que a planta já viu: as mudanças feitas pela própria planta
    /// ([`Sessao::planta_com`]) a acompanham; as de fora (desfazer pela barra ou pelo 3D) não, até
    /// [`Sessao::sincronizar_planta`].
    versao_vista_pela_planta: u64,
    versao_salva: u64,
    somente_leitura: bool,
    /// O material do balde do Pintar (ver `pintar_livre.rs`). É da sessão: não vai para o arquivo.
    balde: pintar_livre::Balde,
    limites_de_decoracao: Option<LimitesDeDecoracao>,
    /// Bytes que o arquivo retém por hash de recurso (o que já recebeu, citado ou não).
    retidos_no_arquivo: BTreeMap<String, u64>,
    /// Fotos dos materiais (cor, e os mapas de relevo e rugosidade quando há), por recurso do projeto,
    /// para a cena e para o arquivo. Vêm do arquivo ao abrir ou do acervo ao trazer um material.
    /// **Nunca encolhe**, como `arquivos`: desfazer não as apaga.
    imagens: vista3d::ImagensDoCatalogo,
    /// O acervo instalado, se houver (ver [`Sessao::definir_acervo`]): a inserção de móvel copia as
    /// imagens dos materiais do acervo por ele.
    acervo: Option<Arc<Acervos>>,
    /// O padrão construtivo da empresa: de onde vêm, por enquanto, os limites de espessura
    /// de chapa da importação.
    padrao_da_empresa: PadraoConstrutivo,
    /// A tela Planta do CAD 2D (etapa 5C): estado e lógica, sem janela.
    planta: crate::planta::Planta,
    /// A aba Prancha do CAD 2D (etapa 6C): estado e lógica, sem janela.
    prancha: crate::prancha::EstadoDaPrancha,
    /// A edição do móvel (elevação frontal 2D com seleção ligada ao 3D), se aberta.
    edicao_movel: Option<EdicaoDaElevacao>,
    /// O modo de edição do modelo livre, aberto (ver `edicao_livre`). Numa `Box`: a `Sessao` é
    /// passada por valor, e o estado grande por valor estourava a pilha de 512 KiB do CI (ver
    /// `.github/workflows/ci.yml`, passo "Testes").
    edicao_livre: Option<Box<edicao_livre::EdicaoLivre>>,
    /// O realce da conversão em chapas: o objeto e as faces da linha escolhida na janela "Virar chapa" (ver
    /// `realcar_conversao`). Vale dentro e fora do modo de edição; some com a conversão e com o projeto que sai.
    realce_da_conversao: Option<(Id<modelo::ObjetoLivre>, BTreeSet<u32>)>,
    /// O realce da borda da chapa livre (ver `realcar_borda_da_chapa`): some ao mudar a seleção ou o projeto.
    realce_da_borda: Option<realce_da_borda::RealceDaBorda>,
    /// A frontal da edição já gerada, com a chave `(versão do projeto, móvel, frentes
    /// ocultas, trecho)`: gera-se uma vez por mudança, não por quadro nem por clique.
    frontal_em_cache: Option<(ChaveDaFrontal, Arc<FrontalDeEdicao>)>,
    /// Os vãos livres do trecho mostrado, como a elevação os desenha, com a chave `(versão do
    /// projeto, móvel, trecho)`.
    vaos_em_cache: Option<(ChaveDosVaos, Arc<Vec<VaoNaElevacao>>)>,
    /// Por que o motor não deu os vãos da chave (o móvel não gera): a frase, para as ferramentas
    /// da elevação dizerem por que pararam. Guardada com a chave, como os vãos.
    erro_dos_vaos: Option<(ChaveDosVaos, String)>,
    /// O móvel como a receita o gera sem ajustes (para o painel da peça), com a chave `(versão
    /// do projeto, móvel)`.
    calculado_em_cache: Option<(ChaveDoCalculado, Arc<crate::peca::CalculadoDoMovel>)>,
    /// O material copiado pelo painel da peça (a área de transferência da sessão, não a do
    /// sistema).
    material_copiado: Option<Id<modelo::Material>>,
    /// Os registros de um passo que está sendo montado por [`Sessao::passo_unico`]: já aplicados ao
    /// projeto, mas ainda fora do histórico (entram num passo só se a ação der certo). `None` fora dele.
    passo_em_montagem: Option<Vec<Registro>>,
    /// O bloco à espera de "Trocar por outro arquivo" (ver [`Sessao::pedir_troca`]). `None` fora desse
    /// pedido. Fica na sessão, e não na tela, para que só o próximo arquivo 3D escolhido o use.
    troca_de_bloco: Option<Id<modelo::ObjetoMalha>>,
    /// O painel do gaveteiro já montado, com a chave `(versão do projeto, móvel, item)`: o
    /// motor roda uma vez por mudança, não por quadro.
    gaveteiro_em_cache: Option<(ChaveDoGaveteiro, crate::gaveteiro::PainelDoGaveteiro)>,
    /// O painel das portas de correr já montado, com a chave `(versão do projeto, móvel,
    /// frente)`.
    correr_em_cache: Option<(ChaveDoGaveteiro, crate::correr::PainelDasPortasDeCorrer)>,
    /// Contador auxiliar para invalidar o cache de peso quando mudam cenas importadas, laudos ou arquivos.
    geracao_peso_aux: u64,
    /// Geração das caixas P99 da planta: sobe quando muda o que elas leem (cena importada carregada,
    /// laudo gravado ou pendente). A planta refaz a vista gerada quando ela muda.
    geracao_caixas: u64,
    /// Caixas P99 por geração `(versao_do_projeto, geracao_caixas)`: sem isso, cada quadro da planta
    /// desserializava os laudos de novo.
    caixas_p99_em_cache: Option<CaixasP99EmCache>,
    /// Quantas vezes as caixas P99 foram calculadas (para testar que não se recalculam a cada quadro).
    caixas_p99_calculos: u64,
    /// Cache de [`crate::peso::PesoDoProjeto`] por geração `(versao_do_projeto, geracao_peso_aux,
    /// se havia cena completa montada)`: o peso sem cena conta por nó e não desconta o que a montagem descarta
    /// (triângulo degenerado), então não pode valer depois que a cena é montada.
    #[allow(clippy::type_complexity)]
    peso_em_cache: std::sync::Mutex<Option<((u64, u64, bool), Arc<crate::peso::PesoDoProjeto>)>>,
    /// Arrasto de decoração em curso na vista 3D (AC5), ainda sem passo gravado no histórico.
    arrasto_decoracao: Option<decoracao::ArrastoDeDecoracao>,
    /// O índice de blocos de cada projeto do arquiteto que confere com a remessa, pelo hash do recurso.
    indices_de_blocos: BTreeMap<String, Arc<modelo::IndiceDeBlocos>>,
    /// Os índices de blocos das malhas grandes de até duas cenas, por identidade da cena (ver
    /// `indices_da_cena`, em `encaixar.rs`).
    indices_da_malha_em_cache: Vec<(
        std::sync::Weak<CenaVista>,
        Arc<crate::indice_da_malha::IndicesDaCena>,
    )>,
    /// Ligado só em volta da importação do projeto do arquiteto: não reaproveita recurso por geometria.
    importando_do_arquiteto: bool,
}

/// O que o painel do gaveteiro depende: a versão do projeto, o móvel e o item.
type ChaveDoGaveteiro = (u64, Id<modelo::Movel>, u32);

/// O que o calculado do móvel depende: a versão do projeto e o móvel.
type ChaveDoCalculado = (u64, Id<modelo::Movel>);

/// O que os vãos da elevação dependem: a versão do projeto, o móvel e o trecho escolhido.
type ChaveDosVaos = (u64, Id<modelo::Movel>, usize);

/// O que a frontal de edição depende: a versão do projeto, o móvel, as frentes ocultas e o
/// trecho escolhido.
type ChaveDaFrontal = (u64, Id<modelo::Movel>, bool, usize);

/// Os recursos que o projeto cita como imagem de um material (cor, relevo ou rugosidade): os que um
/// material cita por `textura` ou por `aparencia.mapas`. Não passam pelo importador ao abrir.
fn recursos_de_imagem_citados(projeto: &Projeto) -> BTreeSet<Id<Recurso>> {
    let mut citados = BTreeSet::new();
    for (_, m) in projeto.materiais().iter() {
        citados.extend(m.textura);
        if let Some(mapas) = m.aparencia.as_ref().and_then(|a| a.mapas.as_ref()) {
            citados.extend(mapas.relevo);
            citados.extend(mapas.rugosidade);
        }
    }
    citados
}

/// Dá desenho a toda prancha que veio sem (um arquivo montado por fora): **na hora de abrir**, antes
/// de existir histórico, para que abrir a aba Prancha não grave passo no desfazer nem marque o
/// projeto como alterado. Não entra no histórico; vai para o arquivo na próxima gravação.
fn completar_desenhos_das_pranchas(projeto: &mut Projeto) {
    let sem_desenho: Vec<Id<modelo::Prancha>> = projeto
        .vista()
        .pranchas_em_ordem()
        .into_iter()
        .map(|(id, _)| id)
        .filter(|&id| projeto.vista().desenho_da_prancha(id).is_none())
        .collect();
    for id in sem_desenho {
        // Falhar aqui deixa a prancha sem desenho: `EstadoDaPrancha::ativar` ainda cria na hora.
        let _ = projeto.transacao("Desenho da prancha", |tx| {
            tx.garantir_desenho_da_prancha(id)
        });
    }
}

/// Próxima identidade de sessão (ver [`Sessao::identidade`]).
static PROXIMA_IDENTIDADE: AtomicU64 = AtomicU64::new(1);

impl Sessao {
    /// Sessão sobre um projeto pronto (por exemplo, o que o pacote `arquivo` abrir).
    pub fn com_projeto(mut projeto: Projeto) -> Self {
        completar_desenhos_das_pranchas(&mut projeto);
        let mut s = Sessao {
            identidade: PROXIMA_IDENTIDADE.fetch_add(1, Ordering::Relaxed),
            projeto,
            historico: Historico::default(),
            importadas: BTreeMap::new(),
            impressoes_de_geometria: Default::default(),
            chaves_das_texturas: Default::default(),
            arquivos: BTreeMap::new(),
            laudos: BTreeMap::new(),
            laudos_preservados: BTreeMap::new(),
            laudos_pendentes: BTreeMap::new(),
            cache_reimportacao: BTreeMap::new(),
            fusivel_render: EstadoFusivelRender::default(),
            luminarias: Vec::new(),
            passos_desfazer: Vec::new(),
            passos_refazer: Vec::new(),
            camera: Camera::default(),
            ancora: Default::default(),
            configuracao: Configuracao::default(),
            selecao: Selecao::default(),
            comodo_selecionado: None,
            ferramenta: Ferramenta::Selecionar,
            lados_do_circulo: desenho_livre::LADOS_PADRAO_DO_CIRCULO,
            resto_do_arquivo_guardado: None,
            fita: Fita::default(),
            guias: Vec::new(),
            abas: AreaDeVistas::default(),
            modo_vista: ModoVista::default(),
            corte: CorteAjustavel::default(),
            arrasto_do_corte: None,
            viewport: (1000.0, 700.0),
            escala: 1.0,
            enquadrar_no_primeiro_tamanho: true,
            reenquadrar_ao_mudar_o_tamanho: false,
            cena: None,
            cena_completa: None,
            malhas_livres: BTreeMap::new(),
            falhas_livres: BTreeMap::new(),
            tesselacoes_livres: 0,
            mostrar_a_demolir: false,
            mostrar_modelo_do_arquiteto: true,
            blocos_abertos: None,
            destaques_do_bloco: None,
            fora_da_cena: BTreeSet::new(),
            aviso_do_realista_dado: false,
            avisos_das_ferragens_3d: Vec::new(),
            avisos_das_ferragens_3d_por_movel: Vec::new(),
            versao_cena: 0,
            contorno_do_corte: Box::default(),
            camera_antes_da_edicao: None,
            mensagem: String::new(),
            registros_aplicados: Vec::new(),
            versao_do_projeto: 0,
            encaixe_em_curso: None,
            versao_vista_pela_planta: 0,
            versao_salva: 0,
            somente_leitura: false,
            balde: pintar_livre::Balde::default(),
            limites_de_decoracao: None,
            retidos_no_arquivo: BTreeMap::new(),
            imagens: vista3d::ImagensDoCatalogo::new(),
            acervo: None,
            padrao_da_empresa: PadraoConstrutivo::default(),
            planta: crate::planta::Planta::nova(),
            prancha: crate::prancha::EstadoDaPrancha::novo(),
            edicao_movel: None,
            edicao_livre: None,
            realce_da_conversao: None,
            realce_da_borda: None,
            frontal_em_cache: None,
            vaos_em_cache: None,
            erro_dos_vaos: None,
            calculado_em_cache: None,
            gaveteiro_em_cache: None,
            correr_em_cache: None,
            material_copiado: None,
            passo_em_montagem: None,
            troca_de_bloco: None,
            indices_de_blocos: BTreeMap::new(),
            indices_da_malha_em_cache: Vec::new(),
            importando_do_arquiteto: false,
            geracao_peso_aux: 0,
            geracao_caixas: 0,
            caixas_p99_em_cache: None,
            caixas_p99_calculos: 0,
            peso_em_cache: std::sync::Mutex::new(None),
            arrasto_decoracao: None,
        };
        s.enquadrar_tudo();
        s
    }

    /// Sessão sobre um projeto lido de um arquivo: `recursos` são os conteúdos do pacote
    /// `arquivo` (nome `<hash>.<extensao>` → bytes). As decorações importadas voltam à cena;
    /// as que o arquivo não tem (o pacote já avisa) ficam de fora, e as que não se deixam ler
    /// vêm nos avisos.
    ///
    /// Sem prazo e sem cancelamento: serve aos testes e à recuperação vazia (sem recursos). A
    /// interface abre pela [`Sessao::de_arquivo_acompanhado`], que pode ser cancelada.
    /// Sem os laudos do arquivo: só para quem não tem um pacote lido (ver
    /// [`Sessao::de_arquivo_com_laudos`]).
    pub fn de_arquivo(
        projeto: Projeto,
        recursos: &BTreeMap<String, Vec<u8>>,
    ) -> (Self, Vec<AvisoAoAbrir>) {
        Self::de_arquivo_com_laudos(projeto, recursos, &BTreeMap::new())
    }

    /// Como [`Sessao::de_arquivo`], recebendo também os laudos lidos do pacote `.axarq`.
    pub fn de_arquivo_com_laudos(
        projeto: Projeto,
        recursos: &BTreeMap<String, Vec<u8>>,
        laudos: &BTreeMap<String, Vec<u8>>,
    ) -> (Self, Vec<AvisoAoAbrir>) {
        Self::de_arquivo_com_laudos_acompanhado(
            projeto,
            recursos,
            laudos,
            &Acompanhamento::default(),
        )
        .expect("sem Acompanhamento que cancele, a abertura sempre termina")
    }

    /// Como [`Sessao::de_arquivo`], com progresso e cancelamento (a abertura em segundo plano). O
    /// rótulo do acompanhamento diz "Lendo modelo k de n: nome" enquanto o modelo k é lido, e o
    /// trecho põe a fração de cada modelo dentro do total (a barra geral não volta a zero). Cancelada
    /// devolve `None` e nada se monta.
    ///
    /// Decisão (prazo): os modelos são lidos **sem prazo** (`Duration::MAX`, como na tela de
    /// importação). Quem abre pode cancelar ou pular o modelo atual; um .skp grande não dá
    /// "tempo esgotado".
    ///
    /// Sem os laudos do arquivo: quem tem o pacote lido usa
    /// [`Sessao::de_arquivo_com_laudos_acompanhado`] (ou `_e_pulo`).
    pub fn de_arquivo_acompanhado(
        projeto: Projeto,
        recursos: &BTreeMap<String, Vec<u8>>,
        acomp: &Acompanhamento,
    ) -> Option<(Self, Vec<AvisoAoAbrir>)> {
        Self::de_arquivo_com_laudos_e_pulo(projeto, recursos, &BTreeMap::new(), acomp, None)
    }

    /// Como [`Sessao::de_arquivo_acompanhado`], recebendo também os laudos do pacote `.axarq`.
    pub fn de_arquivo_com_laudos_acompanhado(
        projeto: Projeto,
        recursos: &BTreeMap<String, Vec<u8>>,
        laudos: &BTreeMap<String, Vec<u8>>,
        acomp: &Acompanhamento,
    ) -> Option<(Self, Vec<AvisoAoAbrir>)> {
        Self::de_arquivo_com_laudos_e_pulo(projeto, recursos, laudos, acomp, None)
    }

    /// Como [`Sessao::de_arquivo_acompanhado`], aceitando um [`PuloDeModelo`] para pular apenas
    /// o modelo atualmente em leitura e seguir para os demais.
    ///
    /// Sem os laudos: quem tem o documento lido usa [`Sessao::de_arquivo_com_laudos_e_pulo`]. Uma
    /// sessão feita aqui e salva depois apaga os laudos do arquivo (ver I4 na revisão geral).
    pub fn de_arquivo_com_pulo(
        projeto: Projeto,
        recursos: &BTreeMap<String, Vec<u8>>,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Option<(Self, Vec<AvisoAoAbrir>)> {
        Self::de_arquivo_com_laudos_e_pulo(projeto, recursos, &BTreeMap::new(), acomp, pular)
    }

    /// Como [`Sessao::de_arquivo_acompanhado`], recebendo tanto os laudos do pacote quanto um
    /// [`PuloDeModelo`] opcional.
    pub fn de_arquivo_com_laudos_e_pulo(
        projeto: Projeto,
        recursos: &BTreeMap<String, Vec<u8>>,
        laudos: &BTreeMap<String, Vec<u8>>,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Option<(Self, Vec<AvisoAoAbrir>)> {
        let mut s = Self::com_projeto(projeto);
        s.laudos = laudos.clone();
        let mut avisos = Vec::new();
        // Só os recursos que o arquivo tem (os outros já são avisados pelo pacote).
        let linhas: Vec<(Id<Recurso>, Recurso)> = s
            .projeto
            .recursos()
            .iter()
            .filter(|(_, r)| recursos.contains_key(&format!("{}.{}", r.hash, r.extensao)))
            .map(|(id, r)| (id, r.clone()))
            .collect();
        let imagens_citadas = recursos_de_imagem_citados(&s.projeto);
        let total = linhas.len();
        for (k, (id, recurso)) in linhas.into_iter().enumerate() {
            if acomp.cancelado() {
                return None;
            }
            let nome_no_arquivo = format!("{}.{}", recurso.hash, recurso.extensao);
            let Some(bytes) = recursos.get(&nome_no_arquivo) else {
                continue;
            };
            // O índice de blocos do arquivo do arquiteto nunca vai ao importador 3D (ver `arquiteto`).
            if recurso.extensao == modelo::EXTENSAO_DO_INDICE {
                arquiteto::ler_indice_ao_abrir(&mut s, id, &recurso, bytes, &mut avisos);
                continue;
            }
            // Imagem (png, jpg ou jpeg) que nenhum material cita: sobra de uma troca de aparência, ou
            // de um arquivo antigo. Não é decoração (nenhum importador de decoração aceita esses
            // formatos), então não vira aviso nem cena. Fica na tabela: não se apaga ao abrir.
            let e_imagem = ["png", "jpg", "jpeg"]
                .iter()
                .any(|ext| recurso.extensao.eq_ignore_ascii_case(ext));
            if e_imagem && !imagens_citadas.contains(&id) {
                continue;
            }
            // Foto de material (cor, relevo ou rugosidade): é imagem, não modelo 3D. Não passa pelo
            // importador; os bytes vão para o mapa de imagens da sessão.
            // Caso conhecido, só em arquivo montado por fora: um recurso citado como imagem (textura
            // ou mapa) e também por um objeto de malha vai só para as imagens, e a malha fica sem cena
            // e sem aviso. O programa não produz esse caso (a validação de malha não confere a
            // extensão, e o programa só põe imagens nos campos de imagem); os dados não se perdem.
            if imagens_citadas.contains(&id) {
                s.imagens.insert(id, Arc::from(bytes.as_slice()));
                continue;
            }
            // Recurso preservado apenas como `recurso_original` (sem nenhuma malha usando-o como
            // `recurso` limpo): não precisa decodificar a cena 3D ao abrir, mas mantém os bytes em
            // `s.arquivos` para que o projeto antigo salve igual (não há botão de restaurar: os bytes
            // são mantidos só para isso e para "Salvar como…").
            let citado_como_limpo = s.projeto.malhas().iter().any(|(_, m)| m.recurso == id);
            let citado_como_original = s
                .projeto
                .malhas()
                .iter()
                .any(|(_, m)| m.recurso_original == Some(id));
            if citado_como_original && !citado_como_limpo {
                let arquivos = if recurso.extensao == EXTENSAO_PACOTE {
                    desempacotar(bytes)
                        .ok()
                        .map(|(nome_arquivo, principal, externos)| {
                            let extensao_do_formato = std::path::Path::new(&nome_arquivo)
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("")
                                .to_owned();
                            ArquivosDoRecurso {
                                nome_arquivo,
                                extensao_do_formato,
                                principal: principal.into(),
                                externos,
                            }
                        })
                } else {
                    let nome_arquivo = std::path::Path::new(&recurso.nome_original)
                        .file_name()
                        .map_or_else(
                            || recurso.nome_original.clone(),
                            |n| n.to_string_lossy().into(),
                        );
                    Some(ArquivosDoRecurso {
                        nome_arquivo,
                        extensao_do_formato: recurso.extensao.clone(),
                        principal: bytes.clone().into(),
                        externos: BTreeMap::new(),
                    })
                };
                if let Some(a) = arquivos {
                    s.arquivos.insert(recurso.hash.clone(), a);
                }
                continue;
            }
            // O rótulo e o trecho são do modelo k; a etapa é a do leitor, que a troca a cada passo
            // (por isso o rótulo não vem nela).
            acomp.rotulo(&format!(
                "Lendo modelo {} de {}: {}",
                k + 1,
                total,
                nome_para_a_tela(&s, id, &recurso)
            ));
            acomp.trecho(k as f64 / total as f64, (k + 1) as f64 / total as f64);
            acomp.etapa("Preparando o modelo", 0);
            // Uma cena por unidade que os objetos de malha deste recurso usam (o mesmo arquivo
            // pode ter sido importado mais de uma vez, em unidades diferentes); sem objeto, a
            // do arquivo.
            let mut unidades: Vec<Option<u64>> = s
                .projeto
                .malhas()
                .iter()
                .filter(|(_, m)| m.recurso == id)
                .map(|(_, m)| m.mm_por_unidade.map(f64::to_bits))
                .collect();
            unidades.sort_unstable();
            unidades.dedup();
            if unidades.is_empty() {
                unidades.push(None);
            }
            let unidades: Vec<Option<f64>> = unidades
                .into_iter()
                .map(|u| u.map(f64::from_bits))
                .collect();
            let sinal_pulo = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let _limpar_pulo = pular.map(|p| p.registrar(Arc::clone(&sinal_pulo)));
            let acomp_modelo = acomp.derivado(Arc::clone(&sinal_pulo));
            let lido = s.ler_recurso_do_arquivo(&recurso, bytes, &unidades, &acomp_modelo);
            drop(_limpar_pulo);
            if acomp.cancelado() {
                return None;
            }
            if sinal_pulo.load(std::sync::atomic::Ordering::SeqCst) {
                avisos.push(AvisoAoAbrir::DecoracaoPulada {
                    nome: nome_para_a_tela(&s, id, &recurso),
                });
                continue;
            }
            match lido {
                Ok((cenas, arquivos)) => {
                    for (unidade, cena) in cenas {
                        s.importadas
                            .insert(ChaveCena::nova(id, unidade), Arc::new(cena));
                    }
                    s.mudou_o_que_a_planta_le();
                    s.arquivos.insert(recurso.hash.clone(), arquivos);
                }
                Err(motivo) => avisos.push(AvisoAoAbrir::DecoracaoIlegivel {
                    nome: nome_para_a_tela(&s, id, &recurso),
                    motivo,
                }),
            }
        }
        acomp.rotulo("");
        acomp.trecho(0.0, 1.0);
        // Confere partes ocultas, partes em quarentena e eventual sobreposição entre as duas listas.
        for (_, objeto) in s.projeto.malhas_ativas() {
            if !objeto.partes_ocultas.is_empty() && !objeto.partes_em_quarentena.is_empty() {
                let em_quarentena: BTreeSet<_> =
                    objeto.partes_em_quarentena.iter().copied().collect();
                let sobrepostas = objeto
                    .partes_ocultas
                    .iter()
                    .filter(|p| em_quarentena.contains(*p))
                    .count();
                if sobrepostas > 0 {
                    avisos.push(AvisoAoAbrir::PartesOcultasEEmQuarentena {
                        nome: objeto.nome.clone(),
                        quantidade: sobrepostas,
                    });
                }
            }
            let Some(cena) = s.importadas.get(&ChaveCena::do_objeto(objeto)) else {
                continue;
            };
            let partes = vista3d::partes_ocultas_validas(cena, objeto);
            if !partes.que_nao_conferem.is_empty() {
                avisos.push(AvisoAoAbrir::PartesOcultasNaoConferem {
                    nome: objeto.nome.clone(),
                    quantidade: partes.que_nao_conferem.len(),
                });
            }
            let quarentena = vista3d::partes_em_quarentena_validas(cena, objeto);
            if !quarentena.que_nao_conferem.is_empty() {
                avisos.push(AvisoAoAbrir::PartesEmQuarentenaNaoConferem {
                    nome: objeto.nome.clone(),
                    quantidade: quarentena.que_nao_conferem.len(),
                });
            }
        }
        s.invalidar_cena();
        // As médias das fotos saem em paralelo aqui, na thread da abertura, inclusive as dos materiais
        // sem uso, para ligar o Pintar não parar a tela.
        vista3d::cena::preparar_cores_das_fotos(
            &s.projeto,
            &s.imagens,
            s.chaves_das_texturas.get_mut(),
        );
        s.enquadrar_tudo();
        s.atualizar_malhas_livres();
        for (nome, motivo) in s.modelos_livres_ilegiveis() {
            avisos.push(AvisoAoAbrir::ModeloLivreIlegivel { nome, motivo });
        }
        for nome in s.modelos_livres_com_malha_incompleta() {
            avisos.push(AvisoAoAbrir::ModeloLivreMalhaIncompleta { nome });
        }
        // R6: laje com espessura fora da faixa de 80 a 400 mm abre (sem recusa), com aviso.
        let fora: Vec<String> = s
            .projeto
            .lajes()
            .iter()
            .filter(|(_, l)| !l.espessura_na_faixa())
            .map(|(_, l)| l.nome.clone())
            .collect();
        if !fora.is_empty() {
            avisos.push(AvisoAoAbrir::LajeForaDaFaixa { nomes: fora });
        }
        // S1: cobertura com 2+ águas sobre contorno não convexo abre com aviso (nunca recusa).
        let nao_convexas: Vec<String> = s
            .projeto
            .coberturas()
            .iter()
            .enumerate()
            .filter(|(_, (_, c))| c.contorno_nao_convexo_com_varias_aguas())
            .map(|(i, _)| format!("Cobertura {}", i + 1))
            .collect();
        if !nao_convexas.is_empty() {
            avisos.push(AvisoAoAbrir::CoberturaNaoConvexaComVariasAguas {
                nomes: nao_convexas,
            });
        }
        // S6: beira de uma água cortando o contorno, sem repetir as que já saíram no S1.
        let cortam: Vec<String> = s
            .projeto
            .coberturas()
            .iter()
            .enumerate()
            .filter(|(_, (_, c))| {
                c.beira_corta_o_contorno() && !c.contorno_nao_convexo_com_varias_aguas()
            })
            .map(|(i, _)| format!("Cobertura {}", i + 1))
            .collect();
        if !cortam.is_empty() {
            avisos.push(AvisoAoAbrir::CoberturaComBeiraCortandoOContorno { nomes: cortam });
        }
        Some((s, avisos))
    }

    /// Lê o conteúdo de um recurso do arquivo, uma cena por unidade pedida (`None` = a do
    /// arquivo).
    #[allow(clippy::type_complexity)]
    fn ler_recurso_do_arquivo(
        &self,
        recurso: &Recurso,
        bytes: &[u8],
        unidades: &[Option<f64>],
        acomp: &Acompanhamento,
    ) -> Result<(Vec<(Option<f64>, importador::Cena)>, ArquivosDoRecurso), String> {
        let (nome_arquivo, principal, externos): (String, Arc<[u8]>, BTreeMap<String, Vec<u8>>) =
            if recurso.extensao == EXTENSAO_PACOTE {
                let (nome, princ, ext) = desempacotar(bytes).map_err(|e| e.to_string())?;
                (nome, Arc::from(princ), ext)
            } else {
                let nome = std::path::Path::new(&recurso.nome_original)
                    .file_name()
                    .map_or_else(
                        || recurso.nome_original.clone(),
                        |n| n.to_string_lossy().into(),
                    );
                (nome, Arc::from(bytes), BTreeMap::new())
            };
        let extensao = if recurso.extensao == EXTENSAO_PACOTE || recurso.extensao.is_empty() {
            std::path::Path::new(&nome_arquivo)
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_owned)
        } else {
            Some(recurso.extensao.clone())
        };
        let formato = Formato::detectar(extensao.as_deref(), &principal)
            .ok_or_else(|| ErroImportacao::FormatoDesconhecido { extensao }.to_string())?;
        let mut fonte = RecursosEmMemoria::novo();
        for (nome, conteudo) in &externos {
            fonte = fonte.com(nome, conteudo.clone());
        }
        let mut cenas = Vec::with_capacity(unidades.len());
        for unidade in unidades {
            let mut opcoes = crate::importacao::opcoes_de_leitura(formato, *unidade);
            if matches!(formato, Formato::Glb) {
                // O .glb do projeto foi gravado pelo próprio programa: lê com os limites da versão limpa.
                opcoes.limites = importador::cena::Limites::da_versao_limpa();
            }
            let cena = crate::leitura_de_modelo::ler_com_prazo_compartilhado(
                formato,
                Arc::clone(&principal),
                &fonte,
                &opcoes,
                acomp,
                std::time::Duration::MAX,
            )
            .map_err(|e| e.to_string())?;
            cenas.push((*unidade, cena));
        }
        let extensao_do_formato = if recurso.extensao == EXTENSAO_PACOTE {
            extensao_do_formato(formato).to_owned()
        } else {
            recurso.extensao.clone()
        };
        Ok((
            cenas,
            ArquivosDoRecurso {
                nome_arquivo,
                extensao_do_formato,
                principal,
                externos,
            },
        ))
    }

    /// Sessão com o projeto vazio.
    pub fn nova() -> Self {
        Self::com_projeto(Projeto::novo("Sem título"))
    }

    pub fn com_configuracao(mut self, configuracao: Configuracao) -> Self {
        self.configuracao = configuracao;
        self
    }

    /// Troca a configuração do usuário (por exemplo, ao abrir outro projeto na mesma janela).
    pub fn definir_configuracao(&mut self, configuracao: Configuracao) {
        self.configuracao = configuracao;
    }

    /// Troca o esquema de mouse e devolve a configuração para o programa gravar.
    pub fn escolher_esquema(&mut self, esquema: EsquemaMouse) -> &Configuracao {
        self.configuracao.escolher_esquema(esquema);
        &self.configuracao
    }

    /// Troca o modo de trabalho (marcenaria ou arquitetura) e devolve a configuração para o
    /// programa gravar. Não mexe no projeto aberto: o modo é da pessoa, não do arquivo.
    pub fn escolher_modo_de_trabalho(
        &mut self,
        modo: crate::configuracao::ModoDeTrabalho,
    ) -> &Configuracao {
        let mudou = self.configuracao.modo_de_trabalho() != modo;
        self.configuracao.escolher_modo_de_trabalho(modo);
        if mudou {
            // Piso e forro entram ou saem da cena conforme o modo: a cena montada não serve mais.
            self.invalidar_cena();
            // Trocar de modo acaba o encaixe em curso, com o mesmo aviso de desfazer.
            self.cancelar_encaixe_com_aviso(false);
        }
        &self.configuracao
    }

    /// Troca os dados do escritório (aparados) e devolve a configuração para o programa gravar. Não
    /// mexe no projeto: os dados são da pessoa, e o carimbo os copia só quando o caderno é gerado.
    pub fn escolher_dados_do_escritorio(
        &mut self,
        dados: crate::configuracao::DadosDoEscritorio,
    ) -> &Configuracao {
        self.configuracao
            .escolher_dados_do_escritorio(dados.aparados());
        &self.configuracao
    }

    /// Troca a pasta da biblioteca da empresa (`None` = a padrão) e devolve a configuração para o programa
    /// gravar. Não mexe no projeto.
    pub fn escolher_pasta_da_biblioteca(&mut self, pasta: Option<String>) -> &Configuracao {
        self.configuracao.escolher_pasta_da_biblioteca(pasta);
        &self.configuracao
    }

    // ------------------------------------------------------------ leitura

    pub fn projeto(&self) -> &Projeto {
        &self.projeto
    }

    /// Executa uma operação transacional direta no projeto (como a aplicação de uma planta
    /// reconhecida em D3) e invalida a cena 3D em caso de sucesso. O passo que só muda etiquetas, ou só a ponte
    /// do arquiteto, não a invalida: a cena não lê nenhuma das duas, e remontá-la num projeto do Revit leva centenas de milissegundos.
    pub fn aplicar_no_projeto<R>(
        &mut self,
        f: impl FnOnce(&mut Projeto) -> Result<(R, modelo::Registro), modelo::Erro>,
    ) -> Result<R, String> {
        if self.somente_leitura {
            return Err("projeto aberto em modo somente leitura".to_string());
        }
        let (resultado, registro) = f(&mut self.projeto).map_err(|e| e.to_string())?;
        let sem_cena =
            a_conferir::so_muda_etiquetas(&registro) || a_conferir::so_muda_a_ponte(&registro);
        // O passo entra como qualquer outro já aplicado: versão, fila do arquivo e desfazer.
        self.registrar_passo(registro);
        if sem_cena {
            self.mudou_o_que_a_planta_le();
        } else {
            self.invalidar_cena();
        }
        Ok(resultado)
    }
    pub fn camera(&self) -> &Camera {
        &self.camera
    }
    pub fn selecao(&self) -> &Selecao {
        &self.selecao
    }
    pub fn ferramenta(&self) -> Ferramenta {
        self.ferramenta
    }
    pub fn fita(&self) -> &Fita {
        &self.fita
    }
    pub fn guias(&self) -> &[Medicao] {
        &self.guias
    }
    pub fn abas(&self) -> &AreaDeVistas {
        &self.abas
    }
    pub fn abas_mut(&mut self) -> &mut AreaDeVistas {
        &mut self.abas
    }
    pub fn configuracao(&self) -> &Configuracao {
        &self.configuracao
    }
    pub fn esquema(&self) -> EsquemaMouse {
        self.configuracao.esquema()
    }
    pub fn modo_vista(&self) -> ModoVista {
        self.modo_vista
    }
    pub fn historico(&self) -> &Historico {
        &self.historico
    }
    /// Última mensagem para a barra de status.
    pub fn mensagem(&self) -> &str {
        &self.mensagem
    }
    /// As cenas importadas por recurso e unidade (o projeto só guarda o recurso).
    pub fn cenas_importadas(&self) -> &BTreeMap<ChaveCena, Arc<importador::Cena>> {
        &self.importadas
    }

    /// O valor que `arquivo_original` do bloco deve ter depois de trocar o recurso dele.
    /// Se o bloco já tem registro, fica o mesmo; se tem `recurso_original` (projeto
    /// antigo), nada muda (`None`, porque o registro não existe ali). Senão, se o recurso anterior
    /// não é `glb` (sem diferenciar maiúsculas), é o arquivo cru que a pessoa trouxe: vale o registro
    /// dele. Um `.glb` pode ser a versão limpa feita por nós, então dá `None`. Os bytes vêm de
    /// `arquivos` pelo hash do recurso: sem eles na sessão, `None`.
    pub(crate) fn registro_ao_trocar_recurso(
        &self,
        objeto: &modelo::ObjetoMalha,
    ) -> Option<modelo::ArquivoRecebido> {
        if objeto.arquivo_original.is_some() {
            return objeto.arquivo_original.clone();
        }
        if objeto.recurso_original.is_some() {
            return None;
        }
        let recurso = self.projeto.obter(objeto.recurso)?;
        if recurso.extensao.eq_ignore_ascii_case("glb") {
            return None;
        }
        self.arquivos
            .get(&recurso.hash)
            .map(ArquivosDoRecurso::arquivo_recebido)
    }

    /// Os bytes (principal e externos) de cada recurso importado, por hash do recurso, para o
    /// pacote `arquivo` gravar depois. **Nunca encolhe** na sessão: desfazer uma importação
    /// não os apaga (o refazer precisa deles). Pendência: podar o que nenhum recurso do
    /// projeto usa ao salvar.
    pub fn arquivos_dos_recursos(&self) -> &BTreeMap<String, ArquivosDoRecurso> {
        &self.arquivos
    }

    /// As fotos dos materiais (cor, relevo e rugosidade), por recurso do projeto, com os bytes. Vêm do
    /// arquivo ao abrir e do acervo ao trazer um material; o app as entrega ao documento ao salvar
    /// (ver `entregar_recursos`). **Nunca encolhe**, como [`arquivos_dos_recursos`](Self::arquivos_dos_recursos).
    pub fn imagens_dos_materiais(&self) -> &vista3d::ImagensDoCatalogo {
        &self.imagens
    }

    /// Define o acervo instalado (ou nenhum). É com ele que a inserção de móvel copia as imagens dos
    /// materiais do acervo. O app chama uma vez, na inicialização, e a cada sessão que abre.
    pub fn definir_acervo(&mut self, acervo: Option<Arc<Acervos>>) {
        self.acervo = acervo;
    }

    /// O acervo que a sessão está usando (ver [`Sessao::definir_acervo`]).
    pub fn acervo(&self) -> Option<Arc<Acervos>> {
        self.acervo.clone()
    }

    /// Põe no mapa de imagens os bytes das imagens que a transação recém-aplicada guardou, achando o
    /// id de cada recurso pelo hash. Chamada depois de a transação dar certo (nunca antes).
    fn aplicar_imagens_pendentes(&mut self, pendentes: materiais_do_acervo::ImagensPendentes) {
        if pendentes.is_empty() {
            return;
        }
        for (hash, bytes) in pendentes {
            if let Some((id, _)) = self.projeto.recursos().iter().find(|(_, r)| r.hash == hash) {
                self.imagens.insert(id, bytes);
            }
        }
        self.invalidar_cena();
    }

    /// A cena **da vista**, para desenhar e para os cliques (refeita quando o projeto muda ou
    /// quando muda o estado de vista das portas de correr). A imagem e o render também saem dela,
    /// como a vista está.
    ///
    /// Com a edição do móvel aberta é a cena **isolada** daquele móvel
    /// ([`CenaVista::so_do_movel`]): a vista 3D, o clique, a caixa de seleção, o enquadramento, a
    /// imagem e o render mostram só ele. Quem precisa do projeto inteiro (lugar de inserir uma
    /// peça nova, por exemplo) usa [`cena_para_posicionar`](Self::cena_para_posicionar). Exportação para
    /// fabricação e o arquivo nunca usam cena: saem do modelo.
    pub fn cena(&mut self) -> Arc<CenaVista> {
        // B2c2-b: o modelo do arquiteto que sai da vista muda só a cena da vista. Ela se refaz quando o
        // conjunto de malhas escondidas muda, e a da obra fica como está.
        let fora = self.malhas_fora_da_vista();
        if fora == self.fora_da_cena
            && let Some(da_vista) = &self.cena
        {
            return Arc::clone(da_vista);
        }
        if self.cena.is_some() {
            self.fusivel_render.ultima_leitura = None;
        }
        self.sincronizar_edicao_do_movel();
        let completa = self.cena_da_obra();
        let base = if fora.is_empty() || self.edicao_movel.is_some() {
            completa
        } else {
            Arc::new(completa.sem_decoracoes(&fora))
        };
        let da_vista = match self.edicao_movel.as_ref().map(EdicaoDaElevacao::movel) {
            Some(movel) => {
                // As portas de correr abertas ou ocultas na vista (só a cena muda).
                let (abertas, ocultas) = self.edicao_movel.as_ref().map_or((false, false), |e| {
                    (e.portas_de_correr_abertas(), e.portas_de_correr_ocultas())
                });
                Arc::new(portas_na_vista::aplicar(
                    base.so_do_movel(movel),
                    &self.projeto,
                    movel,
                    abertas,
                    ocultas,
                ))
            }
            None => base,
        };
        // Com o corte ligado e a cota ainda sem valor (ligado numa cena vazia), a cota nasce da caixa da cena nova.
        let caixa = da_vista.caixa();
        // A cena nova pode mover o centro: a âncora do giro é recalculada no próximo giro.
        self.corte.soltar_ancora_do_giro();
        if self.corte.ligado() {
            self.corte.garantir_cota(&caixa);
        }
        self.cena = Some(da_vista);
        self.fora_da_cena = fora;
        self.versao_cena += 1;
        Arc::clone(self.cena.as_ref().expect("cena montada acima"))
    }

    /// Avisos do desenho 3D das ferragens (dobradiça, corrediça, puxador) que saíram como caixa
    /// de reserva ou sem desenho, da última montagem da cena do projeto. Vazio até a cena ser
    /// montada por [`Sessao::cena_da_obra`].
    pub fn avisos_das_ferragens_3d(&self) -> &[String] {
        &self.avisos_das_ferragens_3d
    }

    /// Avisos do desenho 3D das ferragens filtrados para um móvel específico.
    pub fn avisos_das_ferragens_3d_do_movel(&self, movel: Id<modelo::Movel>) -> Vec<String> {
        self.avisos_das_ferragens_3d_por_movel
            .iter()
            .filter(|a| a.movel == movel)
            .map(|a| a.texto.clone())
            .collect()
    }

    /// Resumo curto e não bloqueante dos avisos das ferragens 3D na cena inteira, para a barra de
    /// status/mensagens (`""` quando não há avisos).
    pub fn resumo_avisos_ferragens_3d(&self) -> String {
        let total = self.avisos_das_ferragens_3d.len();
        if total == 0 {
            return String::new();
        }
        let mut moveis_afetados: Vec<Id<modelo::Movel>> = Vec::new();
        for a in &self.avisos_das_ferragens_3d_por_movel {
            if !moveis_afetados.contains(&a.movel) {
                moveis_afetados.push(a.movel);
            }
        }
        let n_moveis = moveis_afetados.len();
        if total == 1 {
            "1 aviso nas ferragens 3D".to_owned()
        } else if n_moveis > 1 {
            format!("{total} avisos nas ferragens 3D ({n_moveis} móveis)")
        } else {
            format!("{total} avisos nas ferragens 3D")
        }
    }

    /// Dados prontos e não bloqueantes para a tela exibir os avisos das ferragens 3D: o resumo da
    /// cena na barra de status e a lista filtrada para o móvel selecionado (se houver).
    pub fn avisos_ferragens_3d_para_tela(
        &self,
        movel_selecionado: Option<Id<modelo::Movel>>,
    ) -> AvisosFerragens3dNaTela {
        let avisos_do_movel = movel_selecionado
            .map(|m| self.avisos_das_ferragens_3d_do_movel(m))
            .unwrap_or_default();
        let cabecalho_movel = match avisos_do_movel.len() {
            0 => String::new(),
            1 => "1 aviso nas ferragens 3D (não afeta a fabricação):".to_owned(),
            n => format!("{n} avisos nas ferragens 3D (não afeta a fabricação):"),
        };
        AvisosFerragens3dNaTela {
            resumo_status: self.resumo_avisos_ferragens_3d(),
            cabecalho_movel,
            avisos_do_movel,
            total_na_cena: self.avisos_das_ferragens_3d.len(),
        }
    }

    /// A cena da obra: o projeto **inteiro**, mesmo com a edição do móvel aberta (nunca isolada). O
    /// que será demolido sai dela enquanto "Mostrar o que será demolido" estiver desligado (I7).
    pub fn cena_da_obra(&mut self) -> Arc<CenaVista> {
        if self.cena_completa.is_none() {
            let cena = self.montar_cena_da_obra(self.mostrar_a_demolir);
            self.cena_completa = Some(Arc::new(cena));
        }
        Arc::clone(self.cena_completa.as_ref().expect("cena montada acima"))
    }

    /// A cena para achar o lugar livre (inserir móvel ao lado da obra, importar): a obra inteira, com
    /// o que será demolido sempre dentro. Assim a posição não depende do item "Mostrar o que será
    /// demolido" (MEN-3). Sem nada a demolir, é a própria cena da obra, já na cache (MEN-C). Com algo a
    /// demolir e o item desligado, monta de novo a cena com o que será demolido (sem cache): é usada só
    /// ao inserir ou importar.
    pub fn cena_para_posicionar(&mut self) -> Arc<CenaVista> {
        if self.mostrar_a_demolir || !self.tem_a_demolir() {
            return self.cena_da_obra();
        }
        Arc::new(self.montar_cena_da_obra(true))
    }

    /// Monta a cena da obra: os objetos do projeto, pisos e forros, ferragens, e a fase da reforma
    /// (`mostrar_a_demolir` diz se o que será demolido fica).
    fn montar_cena_da_obra(&mut self, mostrar_a_demolir: bool) -> CenaVista {
        let malhas_livres = self.malhas_livres_para_cena();
        let a_demolir = if mostrar_a_demolir {
            vista3d::cena::ParedesADemolir::Contam
        } else {
            vista3d::cena::ParedesADemolir::NaoContam
        };
        let mut cena = CenaVista::montar_da_obra(
            &self.projeto,
            &self.importadas,
            &self.imagens,
            &malhas_livres,
            self.chaves_das_texturas.get_mut(),
            a_demolir,
        );
        // Piso e forro são objetos da arquitetura: só o modo Arquitetura os mostra.
        if self.configuracao.modo_de_trabalho() == crate::configuracao::ModoDeTrabalho::Arquitetura
        {
            acrescentar_pisos_e_forros(&mut cena, &self.projeto);
        }
        cena.acrescentar_ferragens(
            &self.projeto,
            &crate::edicao_movel::ferragens_para_cena(&self.projeto),
        );
        let desenhos =
            chapas::forma3d::desenhar_ferragens(&self.projeto, detalhe_da_vista(self.modo_vista));
        cena.acrescentar_ferragens_desenhadas(
            &self.projeto,
            &crate::edicao_movel::ferragens_desenhadas_para_cena(&desenhos.desenhos),
        );
        self.avisos_das_ferragens_3d = desenhos.avisos;
        self.avisos_das_ferragens_3d_por_movel = desenhos.avisos_por_movel;
        vista3d::reforma::aplicar_fase_da_reforma(&mut cena, &self.projeto, mostrar_a_demolir);
        self.marcar_o_arquiteto_travado(&mut cena);
        cena
    }

    /// Sobe a cada vez que a cena é refeita: a tela compara para saber se precisa enviar a
    /// cena de novo para a GPU.
    pub fn versao_da_cena(&mut self) -> u64 {
        let _ = self.cena();
        self.versao_cena
    }

    fn invalidar_cena(&mut self) {
        self.cena = None;
        self.cena_completa = None;
        self.geracao_peso_aux = self.geracao_peso_aux.wrapping_add(1);
        self.mudou_o_que_a_planta_le();
        // Os ids da cena mudam: a próxima leitura da GPU vira a base da conta (M4).
        self.fusivel_render.ultima_leitura = None;
        self.fechar_blocos_sem_remessa();
    }

    pub fn definir_viewport(&mut self, largura: f64, altura: f64) {
        if largura > 0.0 && altura > 0.0 {
            let mudou = self.viewport != (largura, altura);
            self.viewport = (largura, altura);
            if self.enquadrar_no_primeiro_tamanho {
                // Só a primeira vez: depois a câmera é da pessoa.
                self.enquadrar_no_primeiro_tamanho = false;
                self.reenquadrar_ao_mudar_o_tamanho = false;
                self.enquadrar_tudo();
            } else if self.reenquadrar_ao_mudar_o_tamanho && mudou {
                // A edição do móvel abriu com o tamanho de antes da divisão da tela: enquadra o
                // móvel no tamanho real (uma vez).
                self.reenquadrar_ao_mudar_o_tamanho = false;
                self.enquadrar_tudo();
            }
        }
    }

    pub fn viewport(&self) -> (f64, f64) {
        self.viewport
    }

    /// Fator de escala da tela (1,0 = 100%; 2,0 = 200%): quantos pixels físicos tem um pixel
    /// lógico. A vista e os eventos de mouse vêm em pixels **físicos**; a tolerância da fita e
    /// a velocidade da órbita são definidas em pixels **lógicos** e por isso multiplicam ou
    /// dividem por esse fator. Valor inválido (zero, negativo, infinito) é ignorado.
    pub fn definir_escala(&mut self, escala: f64) {
        if escala.is_finite() && escala > 0.0 {
            self.escala = escala;
        }
    }

    pub fn escala(&self) -> f64 {
        self.escala
    }

    fn aspecto(&self) -> f64 {
        self.viewport.0 / self.viewport.1
    }

    /// A câmera como a vista 3D a entende.
    pub fn camera_vista(&mut self) -> CameraVista {
        let caixa = self.cena().caixa();
        self.camera.para_vista(Some(&caixa))
    }

    // ------------------------------------------------------------ vista

    /// Troca o modo da vista. A cena só se refaz quando o detalhe do desenho das ferragens muda
    /// (entrar ou sair da maquete): trocar entre sombreado, raio X e os outros não muda a cena.
    pub fn definir_modo_vista(&mut self, modo: ModoVista) {
        self.avisar_o_realista(modo);
        let detalhe_antes = detalhe_da_vista(self.modo_vista);
        self.modo_vista = modo;
        if detalhe_da_vista(modo) != detalhe_antes {
            self.invalidar_cena();
        }
    }

    pub fn definir_vista(&mut self, vista: VistaPronta) {
        self.assentar_alvo();
        self.camera.definir_vista(vista);
    }

    /// Gira a câmera para o azimute dado (graus), sem mexer na elevação. Só o gancho de captura
    /// (`AXIORDOS_TESTE_CANTO`, sob `debug_assertions`) usa, para ver as duas frentes de um canto.
    pub fn definir_azimute_da_camera(&mut self, graus: f64) {
        self.camera.definir_azimute(graus);
    }

    /// Põe a elevação da câmera (graus), sem mexer no azimute nem no alvo. Só o gancho de captura
    /// dos olhos (`AXIORDOS_TESTE_CAMERA=olhos`, sob `debug_assertions`) usa.
    pub fn definir_elevacao_da_camera(&mut self, graus: f64) {
        self.camera.definir_elevacao(graus);
    }

    /// I7: se o 3D mostra o que será demolido (menu Exibir).
    pub fn mostrar_a_demolir(&self) -> bool {
        self.mostrar_a_demolir
    }

    /// I7: se o projeto tem algo a demolir. O item "Mostrar o que será demolido" só fica habilitado
    /// com isso.
    pub fn tem_a_demolir(&self) -> bool {
        vista3d::reforma::projeto_tem_a_demolir(&self.projeto)
    }

    /// I7: liga ou desliga o que será demolido no 3D. Refaz a cena; não é desfeito e não é gravado.
    /// MEN-2: pelo `invalidar_cena`, que também recomeça as contas que leem a cena (os ids mudam).
    pub fn alternar_mostrar_a_demolir(&mut self) {
        self.mostrar_a_demolir = !self.mostrar_a_demolir;
        self.invalidar_cena();
    }

    pub fn alternar_projecao(&mut self) {
        self.assentar_alvo();
        self.camera.alternar_projecao();
    }

    pub fn definir_projecao(&mut self, projecao: TipoProjecao) {
        self.assentar_alvo();
        self.camera.definir_projecao(projecao);
    }

    pub fn enquadrar_tudo(&mut self) {
        let caixa = self.cena().caixa();
        let aspecto = self.aspecto();
        self.camera.enquadrar(&caixa, aspecto);
        self.ancora.saltou = false;
    }

    /// Enquadra a seleção; sem seleção, enquadra tudo.
    pub fn enquadrar_selecao(&mut self) {
        let cena = self.cena();
        let caixa = self
            .ids_destacados()
            .iter()
            .filter_map(|id| cena.objeto(*id))
            .fold(Caixa3::VAZIA, |c, o| c.uniao(o.caixa));
        if caixa.e_vazia() {
            self.enquadrar_tudo();
        } else {
            let aspecto = self.aspecto();
            self.camera.enquadrar(&caixa, aspecto);
            self.ancora.saltou = false;
        }
    }

    // ------------------------------------------------------------ mouse

    /// Arrasto com botões pressionados: aplica a ação de câmera do esquema (se houver) e a
    /// devolve. `dx` e `dy` em pixels desde o último evento.
    pub fn arrastar_camera(
        &mut self,
        botoes: Botoes,
        mods: Modificadores,
        dx: f64,
        dy: f64,
    ) -> AcaoCamera {
        let (largura, altura) = self.viewport;
        self.arrastar_camera_em((largura / 2.0, altura / 2.0), botoes, mods, dx, dy)
    }

    /// O arrasto da câmera com o cursor em `de` (pixels, no começo do movimento). Deslocar põe a
    /// âncora no cursor, uma vez por arrasto; girar mede o centro da vista antes (ver
    /// `assentar_alvo`). O zoom da ferramenta Zoom vai para o centro da vista.
    pub fn arrastar_camera_em(
        &mut self,
        de: (f64, f64),
        botoes: Botoes,
        mods: Modificadores,
        dx: f64,
        dy: f64,
    ) -> AcaoCamera {
        let mut acao = self.esquema().acao_de_arrasto(botoes, mods);
        // As ferramentas de câmera dão ao botão esquerdo sozinho o que o esquema dá ao meio.
        if acao == AcaoCamera::Nada && botoes == Botoes::ESQUERDO {
            acao = match self.ferramenta {
                Ferramenta::Orbitar if mods.shift => AcaoCamera::Deslocar,
                Ferramenta::Orbitar => AcaoCamera::Orbitar,
                Ferramenta::Panoramica => AcaoCamera::Deslocar,
                Ferramenta::Zoom => AcaoCamera::Aproximar {
                    passos: -dy / (PIXELS_POR_PASSO_DE_ZOOM * self.escala),
                    no_cursor: false,
                },
                Ferramenta::Selecionar
                | Ferramenta::FitaMetrica
                | Ferramenta::Linha
                | Ferramenta::Retangulo
                | Ferramenta::Circulo
                | Ferramenta::Puxar
                | Ferramenta::Offset
                | Ferramenta::Mover
                | Ferramenta::Girar
                | Ferramenta::Escala
                | Ferramenta::Borracha
                | Ferramenta::Pintar
                | Ferramenta::Encaixar => AcaoCamera::Nada,
            };
        }
        match acao {
            AcaoCamera::Orbitar => {
                self.assentar_alvo();
                self.camera.orbitar(dx / self.escala, dy / self.escala);
            }
            AcaoCamera::Deslocar => {
                if !self.ancora.deslocando {
                    self.ancorar_para_deslocar(de);
                }
                let altura = self.viewport.1;
                self.camera.deslocar(dx, dy, altura);
            }
            AcaoCamera::Aproximar { passos, .. } if self.ferramenta == Ferramenta::Zoom => {
                self.aproximar_do_cursor(passos, None);
            }
            _ => {}
        }
        self.ancora.deslocando = acao == AcaoCamera::Deslocar;
        acao
    }

    /// Roda do mouse (`passos` > 0 aproxima) com o cursor em pixels. A roda mexe na câmera: a borracha no meio do arrasto
    /// cancela (B5), como o arrasto da câmera faz.
    pub fn roda(&mut self, passos: f64, cursor: (f64, f64)) -> AcaoCamera {
        let acao = self.esquema().acao_da_roda(passos);
        if acao != AcaoCamera::Nada {
            self.cancelar_borracha();
        }
        if let AcaoCamera::Aproximar { passos, no_cursor } = acao {
            self.aproximar_do_cursor(passos, no_cursor.then_some(cursor));
        }
        acao
    }

    pub fn duplo_clique_do_meio(&mut self) -> AcaoCamera {
        let acao = self.esquema().acao_de_duplo_clique_do_meio();
        if acao == AcaoCamera::EnquadrarTudo {
            self.enquadrar_tudo();
        }
        acao
    }

    // ------------------------------------------------------------ seleção

    /// O objeto do projeto por trás de um id da imagem de id (0 = fundo).
    pub fn objeto_do_id(&mut self, id: u32) -> Option<ReferenciaObjeto> {
        self.cena().objeto(id).map(|o| o.referencia)
    }

    /// Clique com o botão esquerdo no pixel cujo id é `id`. Com a ferramenta de seleção
    /// seleciona (Shift alterna, Ctrl soma, Ctrl+Shift tira); com a fita métrica, marca ponto.
    pub fn clicar(&mut self, id: u32, mods: Modificadores) {
        if self.ferramenta == Ferramenta::Encaixar {
            self.clicar_encaixe_no_cursor();
            return;
        }
        match self.ferramenta {
            Ferramenta::Selecionar => {
                let alvo = self.objeto_do_id(id);
                self.selecao
                    .clicar(alvo, ModoSelecao::dos_modificadores(mods));
                if let Some(aviso) = self.texto_rodape_selecao_isolada() {
                    self.mensagem = aviso;
                }
            }
            Ferramenta::FitaMetrica => self.fita_clicar(),
            // Com uma ferramenta de câmera o clique não seleciona nem mede.
            Ferramenta::Orbitar
            | Ferramenta::Panoramica
            | Ferramenta::Zoom
            | Ferramenta::Linha
            | Ferramenta::Retangulo
            | Ferramenta::Circulo
            | Ferramenta::Puxar
            | Ferramenta::Offset
            | Ferramenta::Mover
            | Ferramenta::Girar
            | Ferramenta::Escala
            | Ferramenta::Borracha
            | Ferramenta::Pintar
            | Ferramenta::Encaixar => {}
        }
        self.manter_o_contexto_da_edicao();
    }

    /// Clique na vista 3D informando também o pixel `(x, y)`: quando nenhum triângulo sólido foi
    /// atingido (`id == 0`), testa o raio da câmera contra as caixas tracejadas de quarentena para
    /// selecionar o bloco isolado com a mesma [`ReferenciaObjeto::Decoracao`].
    pub fn clicar_em(&mut self, id: u32, x: f64, y: f64, mods: Modificadores) {
        if self.ferramenta == Ferramenta::Encaixar {
            self.clicar_encaixe(x, y);
            return;
        }
        if self.edicao_livre.is_some() {
            match self.ferramenta {
                Ferramenta::Selecionar => {
                    self.clicar_na_edicao_livre((x, y), mods, 1);
                }
                Ferramenta::FitaMetrica => self.fita_clicar_na_edicao(),
                Ferramenta::Linha => self.clicar_linha(),
                Ferramenta::Retangulo | Ferramenta::Circulo => {
                    self.clicar_retangulo_ou_circulo((x, y))
                }
                Ferramenta::Puxar => self.clicar_puxar((x, y)),
                Ferramenta::Offset => self.clicar_offset((x, y)),
                Ferramenta::Mover => self.clicar_mover((x, y)),
                Ferramenta::Girar => self.clicar_girar((x, y)),
                Ferramenta::Escala => self.clicar_escala((x, y)),
                Ferramenta::Borracha => {}
                Ferramenta::Pintar => self.clicar_pintar((x, y), mods),
                Ferramenta::Orbitar
                | Ferramenta::Panoramica
                | Ferramenta::Zoom
                | Ferramenta::Encaixar => {}
            }
            return;
        }
        match self.ferramenta {
            Ferramenta::Selecionar => {
                if self.clicar_nos_blocos(id, x, y, mods) {
                    return;
                }
                let alvo = self
                    .linha_livre_na_frente((x, y))
                    .or_else(|| self.objeto_do_id(id))
                    .or_else(|| {
                        let (w, h) = self.viewport;
                        let raio = self.camera_vista().raio_do_pixel(x, y, w, h)?;
                        let caixas = self.caixas_de_quarentena();
                        vista3d::acertar_caixa_de_quarentena(raio, &caixas)
                    });
                self.selecao
                    .clicar(alvo, ModoSelecao::dos_modificadores(mods));
                if let Some(aviso) = self.texto_rodape_selecao_isolada() {
                    self.mensagem = aviso;
                }
            }
            Ferramenta::FitaMetrica => self.fita_clicar(),
            // Com uma ferramenta de câmera o clique não seleciona nem mede.
            Ferramenta::Orbitar
            | Ferramenta::Panoramica
            | Ferramenta::Zoom
            | Ferramenta::Linha
            | Ferramenta::Retangulo
            | Ferramenta::Circulo
            | Ferramenta::Puxar
            | Ferramenta::Offset
            | Ferramenta::Mover
            | Ferramenta::Girar
            | Ferramenta::Escala
            | Ferramenta::Borracha
            | Ferramenta::Pintar
            | Ferramenta::Encaixar => {}
        }
        self.manter_o_contexto_da_edicao();
    }

    /// Duplo clique com a ferramenta de seleção: entra no móvel e seleciona a chapa. Com a
    /// edição do móvel aberta, o contexto do móvel fica (o duplo clique no fundo só limpa as
    /// chapas).
    /// Duplo clique no pixel `(x, y)`: uma linha solta do modelo livre ao alcance (e na frente do sólido) vale antes do
    /// id da imagem (B8). Sem isso, é `duplo_clique(id)`.
    pub fn duplo_clique_em(&mut self, id: u32, x: f64, y: f64) {
        if self.duplo_nos_blocos(id, x, y) {
            return;
        }
        if self.edicao_livre.is_none()
            && self.ferramenta == Ferramenta::Selecionar
            && let Some(linha) = self.linha_livre_na_frente((x, y))
        {
            self.duplo_clique_do_alvo(Some(linha));
            return;
        }
        self.duplo_clique(id);
    }

    pub fn duplo_clique(&mut self, id: u32) {
        if self.edicao_livre.is_some() {
            return;
        }
        if self.duplo_sem_pixel_com_painel_fechado(id) {
            return;
        }
        let alvo = self.objeto_do_id(id);
        self.duplo_clique_do_alvo(alvo);
    }

    fn duplo_clique_do_alvo(&mut self, alvo: Option<ReferenciaObjeto>) {
        if self.ferramenta == Ferramenta::Selecionar {
            if let Some(ReferenciaObjeto::ModeloLivre { objeto }) = alvo {
                if let Err(erro) = self.entrar_na_edicao_livre(objeto) {
                    self.definir_mensagem(erro.to_string());
                }
                return;
            }
            self.selecao.duplo_clique(alvo);
        }
        self.manter_o_contexto_da_edicao();
    }

    /// Com a edição do móvel aberta, a seleção fica no contexto dele depois de um clique no 3D
    /// (a cena isolada só tem as chapas daquele móvel, então nada se perde). As chapas já
    /// selecionadas nele ficam.
    fn manter_o_contexto_da_edicao(&mut self) {
        if let Some(movel) = self.edicao_movel.as_ref().map(EdicaoDaElevacao::movel) {
            self.selecao.entrar_no_movel(movel);
        }
    }

    /// Seleciona uma chapa por id (entra no móvel dela), sem passar pelo mouse.
    pub fn selecionar_chapa(&mut self, movel: Id<modelo::Movel>, chapa: Id<modelo::Chapa>) {
        self.selecao.selecionar_chapa(movel, chapa);
    }

    /// Entra no contexto do móvel e combina `chapas` com a seleção (`Substituir` troca o que
    /// havia; `Somar`, `Alternar` e `Tirar` como Ctrl, Shift e Ctrl+Shift). Sem mouse: para
    /// selecionar várias chapas por id (o painel da peça trabalha com elas).
    pub fn selecionar_chapas(
        &mut self,
        movel: Id<modelo::Movel>,
        chapas: &[Id<modelo::Chapa>],
        modo: ModoSelecao,
    ) {
        self.selecao.entrar_no_movel(movel);
        self.selecao
            .combinar(chapas.iter().map(|c| Item::Chapa(*c)), modo);
    }

    /// Esc: cancela o arrasto de decoração, a fita ou sai do contexto/limpa a seleção.
    pub fn tecla_esc(&mut self) {
        if self.cancelar_arrasto_decoracao() {
            return;
        }
        if self.ferramenta == Ferramenta::Encaixar {
            self.esc_no_encaixe();
            return;
        }
        if self.ferramenta.e_de_camera() && self.encaixando().is_some() {
            self.definir_ferramenta(Ferramenta::Encaixar);
            return;
        }
        if self.edicao_livre.is_some() {
            self.esc_na_edicao_livre();
            return;
        }
        if self.ferramenta == Ferramenta::FitaMetrica {
            self.fita.cancelar();
            if !self.fita.ativa() {
                self.ferramenta = Ferramenta::Selecionar;
                // A dica da ferramenta volta ao rodapé.
                self.mensagem.clear();
            }
        } else if self.ferramenta.e_de_camera() {
            self.ferramenta = Ferramenta::Selecionar;
            self.mensagem.clear();
        } else if self.edicao_movel.is_some() {
            self.esc_na_edicao_do_movel();
        } else if !self.esc_nos_blocos() {
            self.selecao.esc();
        }
    }

    // ------------------------------------------------- edição do móvel (elevação)

    /// Abre a edição do móvel selecionado: o móvel que é o **único** item da seleção, ou o do
    /// contexto (depois de um duplo clique numa chapa dele, por exemplo). Entra no contexto do
    /// móvel (as chapas já selecionadas nele ficam). `false` se não há exatamente um móvel
    /// (nada selecionado, uma chapa só sem contexto, várias coisas, decoração) ou se ele não
    /// existe mais; nesse caso nada muda. Abrir a do mesmo móvel de novo não zera o estado.
    pub fn entrar_na_edicao_do_movel(&mut self) -> bool {
        // Só sai do modo de edição do modelo livre se há móvel para abrir (M8): sem ele, nada muda.
        let Some(movel) = self.movel_para_editar() else {
            return false;
        };
        self.acabar_o_encaixe_em_curso();
        self.cancelar_arrasto_decoracao();
        self.sair_da_edicao_livre();
        self.selecao.entrar_no_movel(movel);
        if self.edicao_movel.as_ref().map(EdicaoDaElevacao::movel) != Some(movel) {
            // Só a primeira entrada guarda a câmera (trocar de móvel não sobrescreve a original).
            if self.edicao_movel.is_none() {
                self.camera_antes_da_edicao = Some(Box::new(self.camera));
            }
            self.edicao_movel = Some(EdicaoDaElevacao::nova(movel));
            // A cena da vista passa a ser a do móvel: refaz (a versão sobe e a GPU recebe) e
            // enquadra o móvel.
            self.cena = None;
            self.enquadrar_tudo();
            // O viewport ainda é o de antes de a tela se dividir: enquadra de novo no próximo
            // tamanho real.
            self.reenquadrar_ao_mudar_o_tamanho = true;
        }
        true
    }

    /// O móvel que a edição abriria agora: o único item da seleção, ou o do contexto.
    fn movel_para_editar(&self) -> Option<Id<modelo::Movel>> {
        let movel = match self.selecao.contexto() {
            Contexto::Movel(m) => Some(m),
            Contexto::Raiz => {
                let mut itens = self.selecao.itens();
                match (itens.next(), itens.next()) {
                    (Some(Item::Movel(m)), None) => Some(m),
                    _ => None,
                }
            }
        };
        // Um móvel sem nenhuma chapa não tem o que mostrar nem escolher na elevação.
        movel.filter(|m| {
            self.projeto.moveis().contem(*m) && self.projeto.chapas_do_movel(*m).next().is_some()
        })
    }

    /// A seleção de agora permite abrir a edição do móvel? (Para habilitar o botão e o menu.)
    pub fn pode_entrar_na_edicao_do_movel(&self) -> bool {
        self.movel_para_editar().is_some()
    }

    /// Escolhe o trecho `i` da elevação (a aba). Só aceita índice válido; devolve se aceitou.
    pub fn escolher_trecho_da_elevacao(&mut self, i: usize) -> bool {
        self.sincronizar_edicao_do_movel();
        self.edicao_movel
            .as_mut()
            .is_some_and(|e| e.escolher_trecho(&self.projeto, i))
    }

    /// Fecha a edição do móvel e volta ao contexto raiz com o móvel selecionado (como o Esc
    /// do 3D). Sem edição aberta não faz nada.
    pub fn sair_da_edicao_do_movel(&mut self) {
        let Some(edicao) = self.fechar_edicao_do_movel() else {
            return;
        };
        if self.selecao.contexto() == Contexto::Movel(edicao.movel()) {
            self.selecao.esc();
        }
    }

    /// A edição do móvel aberta, se houver (e o móvel existir).
    pub fn edicao_do_movel(&self) -> Option<&EdicaoDaElevacao> {
        self.edicao_movel
            .as_ref()
            .filter(|e| e.valida(&self.projeto))
    }

    /// Fecha a edição se o móvel sumiu do projeto (desfazer, refazer, edição de fora), sem
    /// pânico. Já é chamada depois de desfazer, refazer e das mudanças da planta; a tela pode
    /// chamar por quadro para o caso de uma mudança que a sessão não vê.
    ///
    /// Também esquece o que a inserção pela elevação guardava (vãos escolhidos, alvo, medida
    /// digitada) quando o projeto mudou desde a última vez: desfazer, refazer ou editar pelo
    /// painel pode deixar o mesmo número de nó para **outro** vão.
    pub fn sincronizar_edicao_do_movel(&mut self) {
        if self
            .edicao_movel
            .as_ref()
            .is_some_and(|e| !e.valida(&self.projeto))
        {
            self.fechar_edicao_do_movel();
        }
        let versao = self.versao_do_projeto;
        if let Some(e) = self.edicao_movel.as_mut() {
            e.esquecer_se_o_projeto_mudou(versao);
        }
    }

    /// Tira a edição do estado: a cena da vista volta a ser a do projeto e a câmera, a de antes
    /// de entrar.
    fn fechar_edicao_do_movel(&mut self) -> Option<EdicaoDaElevacao> {
        let edicao = self.edicao_movel.take()?;
        self.cena = None;
        self.reenquadrar_ao_mudar_o_tamanho = false;
        self.frontal_em_cache = None;
        self.vaos_em_cache = None;
        self.erro_dos_vaos = None;
        if let Some(camera) = self.camera_antes_da_edicao.take() {
            self.camera = *camera;
        }
        Some(edicao)
    }

    /// A frontal do móvel em edição (o desenho e a tabela de peças). `None` sem edição aberta.
    /// Os parâmetros são os da elevação (sem cotas nem nome: a tabela não depende deles).
    ///
    /// Guardada com a chave `(versão do projeto, móvel, frentes ocultas, trecho)`: só é gerada de novo
    /// quando algo disso muda (o quadro e o clique repetem a chamada).
    pub fn frontal_de_edicao(&mut self) -> Option<Arc<FrontalDeEdicao>> {
        let edicao = self.edicao_do_movel()?;
        let chave = (
            self.versao_do_projeto,
            edicao.movel(),
            edicao.ocultar_frentes(),
            edicao.trecho(),
        );
        if let Some((c, f)) = &self.frontal_em_cache
            && *c == chave
        {
            return Some(Arc::clone(f));
        }
        let parametros = ParametrosVista {
            cotas: false,
            nomes_dos_moveis: false,
            ..ParametrosVista::default()
        };
        let frontal = Arc::new(edicao.frontal(&self.projeto, &parametros));
        self.frontal_em_cache = Some((chave, Arc::clone(&frontal)));
        Some(frontal)
    }

    /// Clique na elevação em `ponto` `(h, v)` do desenho, com `tolerancia` em mm e os
    /// modificadores do clique (Ctrl soma, Shift alterna, Ctrl+Shift tira; sem eles, escolhe a
    /// chapa da frente e o clique repetido cicla). Só com a ferramenta de seleção, como o
    /// clique no 3D. A seleção é a mesma do 3D.
    pub fn clicar_na_elevacao(&mut self, ponto: (f64, f64), tolerancia: f64, mods: Modificadores) {
        self.clicar_na_elevacao_em(ponto, tolerancia, mods, crate::edicao_movel::agora_ms());
    }

    /// O mesmo de [`Sessao::clicar_na_elevacao`], com o instante do clique em ms (o relógio
    /// dos movimentos do mouse, [`Sessao::mover_na_elevacao_em`]): os testes não misturam
    /// relógio falso com o de verdade.
    pub fn clicar_na_elevacao_em(
        &mut self,
        ponto: (f64, f64),
        tolerancia: f64,
        mods: Modificadores,
        agora_ms: u64,
    ) {
        self.sincronizar_edicao_do_movel();
        if self.ferramenta != Ferramenta::Selecionar {
            return;
        }
        // Com uma ferramenta de inserir ativa o clique age no vão, não na chapa.
        if self
            .edicao_do_movel()
            .is_some_and(|e| e.ferramenta().e_de_insercao())
        {
            self.clicar_com_ferramenta_da_elevacao(ponto, tolerancia, mods, agora_ms);
            return;
        }
        let Some(frontal) = self.frontal_de_edicao() else {
            return;
        };
        // O vão livre sob o clique fica guardado para o botão do cabideiro; a seleção das chapas
        // segue como está.
        let vao = self.vao_livre_sob(ponto, tolerancia);
        if let Some(edicao) = self.edicao_movel.as_mut() {
            edicao.escolher_vao(vao);
            edicao.clicar(
                &frontal,
                ponto,
                tolerancia,
                ModoSelecao::dos_modificadores(mods),
                &mut self.selecao,
            );
        }
    }

    /// Abre ou fecha as portas de correr do móvel da edição, **só na vista 3D**. Nada no projeto:
    /// não entra no desfazer nem no arquivo (ver [`crate::portas_na_vista`]).
    pub fn alternar_portas_de_correr_abertas(&mut self) {
        self.sincronizar_edicao_do_movel();
        if let Some(edicao) = self.edicao_movel.as_mut() {
            edicao.alternar_portas_de_correr_abertas();
            self.cena = None;
        }
    }

    /// Mostra ou oculta as portas de correr do móvel da edição, **só na vista 3D**. Nada no
    /// projeto (ver [`crate::portas_na_vista`]).
    pub fn alternar_portas_de_correr_ocultas(&mut self) {
        self.sincronizar_edicao_do_movel();
        if let Some(edicao) = self.edicao_movel.as_mut() {
            edicao.alternar_portas_de_correr_ocultas();
            self.cena = None;
        }
    }

    /// Mostra ou oculta as frentes na elevação (zera o ciclo do clique). Ao **ocultar**, as
    /// frentes (porta, frente de gaveta e frente fixa) do móvel saem da seleção: não se deixa
    /// selecionada uma chapa que a elevação não mostra. Só a seleção muda, nada no modelo.
    pub fn alternar_frentes_na_elevacao(&mut self) {
        self.sincronizar_edicao_do_movel();
        let Some(edicao) = self.edicao_do_movel() else {
            return;
        };
        let movel = edicao.movel();
        // As frentes só estão na tabela com elas à mostra (a de antes de ocultar).
        let frentes: Vec<Id<modelo::Chapa>> = if edicao.ocultar_frentes() {
            Vec::new()
        } else {
            self.frontal_de_edicao()
                .map(|f| {
                    f.pecas
                        .iter()
                        .filter(|p| p.frente)
                        .map(|p| p.chapa)
                        .collect()
                })
                .unwrap_or_default()
        };
        let Some(edicao) = self.edicao_movel.as_mut() else {
            return;
        };
        edicao.alternar_frentes();
        if edicao.ocultar_frentes() && self.selecao.contexto() == Contexto::Movel(movel) {
            self.selecao
                .combinar(frentes.into_iter().map(Item::Chapa), ModoSelecao::Tirar);
        }
    }

    /// Esc com a edição aberta, em até três tempos: com uma ferramenta de inserir ativa, volta
    /// para Selecionar (e continua na edição); havendo chapas selecionadas no móvel, limpa a
    /// seleção (e continua na edição); sem elas, sai da edição.
    fn esc_na_edicao_do_movel(&mut self) {
        self.sincronizar_edicao_do_movel();
        let Some(edicao) = self.edicao_movel.as_mut() else {
            self.selecao.esc();
            return;
        };
        if edicao.largar_a_ferramenta() {
            self.mensagem.clear();
            return;
        }
        if edicao.chapas_realcadas(&self.selecao).is_empty() {
            self.sair_da_edicao_do_movel();
        } else {
            self.selecao.limpar();
        }
    }

    /// Os ids de cena dos objetos que levam contorno de seleção.
    pub fn ids_destacados(&mut self) -> Vec<u32> {
        let cena = self.cena();
        let mut ids = Vec::new();
        for item in self.selecao.itens() {
            match item {
                Item::Movel(m) => {
                    // As chapas e as ferragens (o tubo do cabideiro) do móvel levam o contorno.
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Chapa { movel, .. }
                        | ReferenciaObjeto::Ferragem { movel, .. }
                        | ReferenciaObjeto::Bancada { movel }
                            if movel == m =>
                        {
                            Some(o.id)
                        }
                        _ => None,
                    }))
                }
                Item::Chapa(c) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Chapa { chapa, .. } if chapa == c => Some(o.id),
                        _ => None,
                    }))
                }
                Item::Decoracao(d) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Decoracao { malha } if malha == d => Some(o.id),
                        _ => None,
                    }))
                }
                // No modo de edição, o objeto em edição não leva o contorno: fica a caixa tracejada. Com o realce da
                // conversão, o objeto realçado também não leva: o azul dele já marca a peça acesa.
                Item::ModeloLivre(m)
                    if self.editando_livre() != Some(m)
                        && self
                            .realce_da_conversao
                            .as_ref()
                            .is_none_or(|(o, _)| *o != m) =>
                {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::ModeloLivre { objeto } if objeto == m => Some(o.id),
                        _ => None,
                    }))
                }
                Item::ModeloLivre(_) => {}
                Item::Luminaria(_) => {}
                Item::Pilar(p) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Pilar { pilar } if pilar == p => Some(o.id),
                        _ => None,
                    }))
                }
                Item::Viga(v) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Viga { viga } if viga == v => Some(o.id),
                        _ => None,
                    }))
                }
                Item::Laje(l) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Laje { laje } if laje == l => Some(o.id),
                        _ => None,
                    }))
                }
                Item::Parede(p) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Parede { parede } if parede == p => Some(o.id),
                        _ => None,
                    }))
                }
                Item::Abertura(a) => {
                    ids.extend(cena.objetos.iter().filter_map(|o| match o.referencia {
                        ReferenciaObjeto::Abertura { abertura } if abertura == a => Some(o.id),
                        _ => None,
                    }))
                }
                // A vista 3D não tem estes objetos como alvo de seleção: nada a destacar.
                Item::Escada(_) | Item::Ponto(_) | Item::Eletroduto(_) | Item::Cobertura(_) => {}
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Caixa de seleção arrastada de `inicio` a `fim` (pixels). Da esquerda para a direita
    /// pega só o que está inteiro dentro; da direita para a esquerda, o que toca. Os
    /// candidatos dependem do contexto: móveis e decorações na raiz, chapas dentro de um
    /// móvel.
    pub fn selecionar_caixa(&mut self, inicio: (f64, f64), fim: (f64, f64), mods: Modificadores) {
        let candidatos = self.candidatos_da_caixa();
        let caixa = Retangulo::de_cantos(inicio, fim);
        let itens = selecionar_por_caixa(&caixa, fim.0 >= inicio.0, &candidatos);
        self.selecao
            .combinar(itens, ModoSelecao::dos_modificadores(mods));
        if !self.selecao.e_vazia() {
            self.sair_do_escolhido();
        }
    }

    fn candidatos_da_caixa(&mut self) -> Vec<Candidato> {
        let cena = self.cena();
        let camera = self.camera_vista();
        let (l, a) = self.viewport;
        let vp = camera.matriz_visao_projecao(l / a);
        let mut moveis: BTreeMap<Id<modelo::Movel>, Vec<ParteProjetada>> = BTreeMap::new();
        let mut candidatos = Vec::new();
        let corte = self.corte_3d();
        for o in &cena.objetos {
            // A malha do modelo do arquiteto que a caixa não alcança nem se projeta.
            if matches!(o.referencia, ReferenciaObjeto::Decoracao { malha } if !self.caixa_alcanca_decoracao(malha))
            {
                continue;
            }
            // Os vértices e triângulos reais da malha (não a caixa envolvente do mundo), sem o que
            // o plano de corte da vista 3D retirou.
            let parte = ParteProjetada::de_malha_visivel(&o.malha, &vp, l, a, corte.as_ref());
            match (o.referencia, self.selecao.contexto()) {
                (
                    ReferenciaObjeto::Chapa { movel, .. }
                    | ReferenciaObjeto::Ferragem { movel, .. }
                    | ReferenciaObjeto::FerragemDesenhada { movel, .. }
                    | ReferenciaObjeto::Bancada { movel },
                    Contexto::Raiz,
                ) => {
                    moveis.entry(movel).or_default().extend(parte);
                }
                (ReferenciaObjeto::Chapa { chapa, movel }, Contexto::Movel(atual)) => {
                    if movel == atual {
                        candidatos.push(Candidato {
                            item: Item::Chapa(chapa),
                            partes: parte.into_iter().collect(),
                        });
                    }
                }
                (ReferenciaObjeto::Decoracao { malha }, Contexto::Raiz) => {
                    if self.caixa_alcanca_decoracao(malha) {
                        candidatos.push(Candidato {
                            item: Item::Decoracao(malha),
                            partes: parte.into_iter().collect(),
                        });
                    }
                }
                (ReferenciaObjeto::ModeloLivre { objeto }, Contexto::Raiz) => {
                    candidatos.push(Candidato {
                        item: Item::ModeloLivre(objeto),
                        partes: parte.into_iter().collect(),
                    });
                }
                (ReferenciaObjeto::Pilar { pilar }, Contexto::Raiz) => {
                    candidatos.push(Candidato {
                        item: Item::Pilar(pilar),
                        partes: parte.into_iter().collect(),
                    });
                }
                (ReferenciaObjeto::Viga { viga }, Contexto::Raiz) => {
                    candidatos.push(Candidato {
                        item: Item::Viga(viga),
                        partes: parte.into_iter().collect(),
                    });
                }
                (ReferenciaObjeto::Laje { laje }, Contexto::Raiz) => {
                    candidatos.push(Candidato {
                        item: Item::Laje(laje),
                        partes: parte.into_iter().collect(),
                    });
                }
                (ReferenciaObjeto::Parede { parede }, Contexto::Raiz) => {
                    candidatos.push(Candidato {
                        item: Item::Parede(parede),
                        partes: parte.into_iter().collect(),
                    });
                }
                (ReferenciaObjeto::Abertura { abertura }, Contexto::Raiz) => {
                    candidatos.push(Candidato {
                        item: Item::Abertura(abertura),
                        partes: parte.into_iter().collect(),
                    });
                }
                (
                    ReferenciaObjeto::Decoracao { .. }
                    | ReferenciaObjeto::ModeloLivre { .. }
                    | ReferenciaObjeto::Parede { .. }
                    | ReferenciaObjeto::Abertura { .. }
                    | ReferenciaObjeto::Pilar { .. }
                    | ReferenciaObjeto::Viga { .. }
                    | ReferenciaObjeto::Laje { .. }
                    | ReferenciaObjeto::Ferragem { .. }
                    | ReferenciaObjeto::FerragemDesenhada { .. }
                    | ReferenciaObjeto::Bancada { .. },
                    Contexto::Movel(_),
                )
                | (
                    ReferenciaObjeto::Cobertura { .. }
                    | ReferenciaObjeto::Escada { .. }
                    | ReferenciaObjeto::Piso { .. }
                    | ReferenciaObjeto::Forro { .. }
                    | ReferenciaObjeto::Ponto { .. },
                    _,
                ) => {}
            }
        }
        candidatos.extend(moveis.into_iter().map(|(m, partes)| Candidato {
            item: Item::Movel(m),
            partes,
        }));
        candidatos
    }

    // ------------------------------------------------------------ fita métrica

    /// Troca a ferramenta. A última mensagem ("Medida: …", "Desfeito: …") vale só até a
    /// troca: depois dela o rodapé volta a mostrar a dica da ferramenta.
    pub fn definir_ferramenta(&mut self, ferramenta: Ferramenta) {
        // A ferramenta Encaixar só retoma um encaixe que já está em curso.
        if ferramenta == Ferramenta::Encaixar && self.encaixe_em_curso.is_none() {
            return;
        }
        // Trocar de ferramenta cancela a borracha no meio do arrasto (B5).
        self.cancelar_borracha();
        if ferramenta == self.ferramenta {
            return;
        }
        // As ferramentas de desenho só existem dentro do modo de edição do modelo livre, e não num projeto só para
        // leitura: fora disso a troca não acontece e a mensagem diz por quê.
        if ferramenta.e_de_desenho() {
            let verbo = match ferramenta {
                Ferramenta::Puxar => "puxar",
                Ferramenta::Offset => "fazer o contorno paralelo",
                Ferramenta::Mover => "mover",
                Ferramenta::Girar => "girar",
                Ferramenta::Escala => "escalar",
                Ferramenta::Pintar => "pintar",
                _ => "desenhar",
            };
            if self.edicao_livre.is_none() {
                self.mensagem = format!("Entre num modelo livre (duplo clique) para {verbo}.");
                return;
            }
            if self.somente_leitura {
                self.mensagem =
                    format!("O projeto está aberto só para leitura: não dá para {verbo}.");
                return;
            }
        }
        // Trocar para outra ferramenta que não seja de câmera acaba o encaixe em curso; as de câmera
        // deixam o encaixe guardado para a pessoa voltar a ele.
        if ferramenta != Ferramenta::Encaixar && !ferramenta.e_de_camera() {
            self.encaixe_em_curso = None;
        }
        self.cancelar_arrasto_decoracao();
        self.ferramenta = ferramenta;
        self.mensagem.clear();
        match ferramenta {
            Ferramenta::FitaMetrica => self.fita.ativar(),
            Ferramenta::Selecionar
            | Ferramenta::Orbitar
            | Ferramenta::Panoramica
            | Ferramenta::Zoom
            | Ferramenta::Linha
            | Ferramenta::Retangulo
            | Ferramenta::Circulo
            | Ferramenta::Puxar
            | Ferramenta::Offset
            | Ferramenta::Mover
            | Ferramenta::Girar
            | Ferramenta::Escala
            | Ferramenta::Borracha
            | Ferramenta::Pintar
            | Ferramenta::Encaixar => self.fita.desativar(),
        }
        // No modo, trocar de ferramenta zera a medida em andamento (ponto, trava, referência e caixa).
        self.zerar_medida_livre();
    }

    /// A prévia de um retângulo ou círculo no modo (linhas em mm), vazia fora dele.
    pub fn previa_do_desenho_livre(&self) -> Vec<Linha3d> {
        self.edicao_livre
            .as_ref()
            .map(|e| e.desenho.previa.clone())
            .unwrap_or_default()
    }

    /// O cursor andou sobre a vista (pixels): atualiza a atração da fita.
    pub fn fita_mover(&mut self, x: f64, y: f64) -> Option<Snap> {
        if self.ferramenta == Ferramenta::Encaixar {
            return self.mover_encaixe(x, y);
        }
        if self.edicao_livre.is_some() {
            self.mover_na_edicao_livre((x, y));
            return None;
        }
        if !self.fita.ativa() {
            return None;
        }
        let cena = self.cena();
        let indices = self.indices_da_cena(&cena);
        let camera = self.camera_vista();
        let ctx = ContextoSnap {
            cena: &cena,
            camera: &camera,
            largura: self.viewport.0,
            altura: self.viewport.1,
            tolerancia_px: TOLERANCIA_PADRAO_PX * self.escala,
            origem_eixos: self.fita.ponto_inicial(),
            corte: self.corte_3d(),
        };
        let snap = achar_snap_em(&ctx, (x, y), &|_| true, &indices);
        self.fita.mover(snap);
        snap
    }

    fn fita_clicar(&mut self) {
        if let Some(m) = self.fita.clicar() {
            self.mensagem = format!("Medida: {}", m.texto());
            self.guias.push(m);
        }
    }

    pub fn fita_digitar(&mut self, c: char) {
        if self.edicao_livre.is_some() {
            self.fita_digitar_na_edicao(c);
            return;
        }
        self.fita.digitar(c);
    }

    pub fn fita_apagar(&mut self) {
        if self.edicao_livre.is_some() {
            self.fita_apagar_na_edicao();
            return;
        }
        self.fita.apagar();
    }

    /// A caixa de medida da barra de status mudou de texto.
    pub fn fita_definir_texto(&mut self, texto: &str) {
        if self.edicao_livre.is_some() {
            self.fita_definir_texto_na_edicao(texto);
            return;
        }
        self.fita.definir_texto(texto);
    }

    /// Enter na caixa de medida: aplica o valor digitado e guarda a linha-guia.
    pub fn fita_enter(&mut self) -> Result<Medicao, ErroFita> {
        if self.edicao_livre.is_some() {
            return self.fita_enter_na_edicao();
        }
        match self.fita.confirmar_digitado() {
            Ok(m) => {
                self.mensagem = format!("Linha-guia: {}", m.texto());
                self.guias.push(m);
                Ok(m)
            }
            Err(e) => {
                self.mensagem = e.to_string();
                Err(e)
            }
        }
    }

    /// Largura de referência para inserção: a última medida da fita, **só se for horizontal**
    /// (desnível em Z de até 0,05 mm) **e alinhada a X ou a Y** (desvio de até 0,05 mm no outro
    /// eixo da planta): o vão pode estar em qualquer parede. Uma medida com desnível ou na
    /// diagonal da planta não representa a largura do vão. Devolve a medida inteira, entre as
    /// paredes; o que vai para o móvel é [`Self::largura_de_encaixe`].
    pub fn largura_da_fita(&self) -> Option<f64> {
        let medicao = self.guias.last()?;
        let desvio = |eixo: usize| (medicao.fim[eixo] - medicao.inicio[eixo]).abs();
        let horizontal = desvio(2) <= TOLERANCIA_DO_EIXO;
        let alinhada = desvio(0) <= TOLERANCIA_DO_EIXO || desvio(1) <= TOLERANCIA_DO_EIXO;
        (horizontal && alinhada && medicao.distancia > 0.0).then_some(medicao.distancia)
    }

    /// A folga total, em mm, que se desconta da medida da fita entre as paredes (campo
    /// `folga_de_encaixe` do padrão construtivo da empresa; 5 mm no padrão de fábrica).
    pub fn folga_de_encaixe(&self) -> f64 {
        self.padrao_da_empresa.folga_de_encaixe.mm()
    }

    /// A largura do móvel que encaixa entre as paredes medidas pela fita: a medida da fita
    /// ([`Self::largura_da_fita`]) menos a folga de encaixe, em mm e ao décimo (2000 medidos
    /// dão 1995). `None` se não há medida servível ou se a folga a deixaria sem largura.
    pub fn largura_de_encaixe(&self) -> Option<f64> {
        let util = self.largura_da_fita()? - self.folga_de_encaixe();
        let util = (util * 10.0).round() / 10.0;
        (util > 0.0).then_some(util)
    }

    pub fn limpar_guias(&mut self) {
        self.guias.clear();
    }

    /// Texto da barra de status: o da fita enquanto ela está ativa, senão a última mensagem.
    pub fn status(&self) -> String {
        if self.edicao_livre.is_some() {
            return self.status_da_edicao_livre();
        }
        if self.ferramenta == Ferramenta::FitaMetrica {
            self.fita.status()
        } else {
            self.mensagem.clone()
        }
    }

    /// As linhas por cima da cena: guias guardadas, a medida em andamento e a marca do ponto
    /// atraído.
    pub fn anotacoes(&self) -> Vec<Linha3d> {
        let mut linhas: Vec<Linha3d> = self.guias.iter().map(Medicao::linha).collect();
        // O contorno do corte não aparece no Realista (só nos outros modos).
        let mostra_contorno = self.modo_vista() != ModoVista::Realista;
        if let (Some(plano), Some(cena), true) =
            (self.corte_3d(), self.cena.as_ref(), mostra_contorno)
        {
            linhas.extend(self.linhas_do_contorno(cena, &plano));
        }
        linhas.extend(self.caixa_tracejada_da_edicao());
        linhas.extend(self.linhas_do_encaixe());
        linhas.extend(self.linhas_dos_blocos_no_desenho());
        linhas.extend(self.linhas_dos_grupos());
        linhas.extend(self.linhas_das_guias());
        linhas.extend(self.linha_da_medida_livre());
        linhas.extend(self.linha_da_guia_futura());
        linhas.extend(self.linha_de_referencia_livre());
        linhas.extend(self.previa_do_desenho_livre());
        if let Some(l) = self.fita.linha_provisoria() {
            linhas.push(l);
        }
        if let Some(s) = self.fita.ultimo_snap().filter(|_| self.fita.ativa()) {
            let mm_por_px = self.camera.altura_visivel() / self.viewport.1;
            let r = mm_por_px * 7.0;
            let cor = match s.tipo {
                TipoSnap::PontoFinal => [20, 170, 60, 255],
                TipoSnap::PontoMedio => [0, 170, 190, 255],
                TipoSnap::Aresta => [220, 40, 40, 255],
                TipoSnap::Eixo(e) => e.cor(),
                TipoSnap::Face => [90, 90, 120, 255],
                TipoSnap::Piso => [130, 130, 130, 255],
            };
            for d in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
                let delta = vista3d::matematica::escalar(d, r);
                linhas.push(Linha3d {
                    a: vista3d::matematica::subtrair(s.ponto, delta),
                    b: add_ou(s.ponto, delta),
                    cor,
                });
            }
        }
        // Caixa de bloco isolado selecionado sai em outra cor: o bloco não tem objeto na cena, então
        // a caixa é o único destaque dele (M9).
        let selecionados: Vec<Id<modelo::ObjetoMalha>> = self
            .selecao
            .itens()
            .filter_map(|item| {
                if let Item::Decoracao(d) = item {
                    Some(d)
                } else {
                    None
                }
            })
            .collect();
        for c in self.caixas_de_quarentena() {
            let selecionada = matches!(
                c.referencia,
                ReferenciaObjeto::Decoracao { malha } if selecionados.contains(&malha)
            );
            let cor = if selecionada {
                COR_CAIXA_QUARENTENA_SELECIONADA
            } else {
                vista3d::COR_CAIXA_QUARENTENA
            };
            linhas.extend(vista3d::linhas_da_caixa_tracejada(&c.cantos, cor));
        }
        linhas
    }

    // ------------------------------------------------------------ arquivo

    /// Define o que o arquivo do projeto aceita de decorações; importar o que passar disso é
    /// recusado com uma mensagem que diz quanto é o limite. `None` não recusa nada.
    pub fn definir_limites_de_decoracao(&mut self, limites: Option<LimitesDeDecoracao>) {
        self.limites_de_decoracao = limites;
    }

    /// Diz à sessão quanto o arquivo retém de cada recurso (por hash): o `Documento` guarda na
    /// memória tudo o que recebeu, inclusive importações desfeitas, e conta isso no total.
    pub fn definir_retidos_no_arquivo(&mut self, retidos: BTreeMap<String, u64>) {
        self.retidos_no_arquivo = retidos;
    }

    /// O conteúdo gravado de uma decoração nova (`tamanho` bytes) cabe no arquivo? A soma conta
    /// as decorações que a tabela `recursos` do projeto cita agora e as que o arquivo retém
    /// ([`Sessao::definir_retidos_no_arquivo`]), cada hash uma vez.
    /// `ja_somados`: bytes de outros .glb que a mesma importação já vai gravar (antes deste).
    fn conferir_limites_de_decoracao(
        &self,
        nome: &str,
        hash: &str,
        tamanho: u64,
        ja_somados: u64,
    ) -> Result<(), ErroImportar> {
        let Some(limites) = self.limites_de_decoracao else {
            return Ok(());
        };
        if tamanho > limites.por_decoracao {
            return Err(ErroImportar::DecoracaoGrande {
                nome: nome.to_string(),
                tamanho,
                limite: limites.por_decoracao,
            });
        }
        let citados: std::collections::BTreeSet<&str> = self
            .projeto
            .recursos()
            .iter()
            .map(|(_, r)| r.hash.as_str())
            .collect();
        let tamanho_de = |hash: &str| {
            self.retidos_no_arquivo
                .get(hash)
                .copied()
                .or_else(|| {
                    self.arquivos
                        .get(hash)
                        .map(ArquivosDoRecurso::tamanho_no_arquivo)
                })
                .unwrap_or(0)
        };
        let em_uso: u64 = citados.iter().map(|h| tamanho_de(h)).sum();
        let retidas_sem_uso: u64 = self
            .retidos_no_arquivo
            .iter()
            .filter(|(h, _)| !citados.contains(h.as_str()))
            .map(|(_, n)| *n)
            .sum();
        let presente = em_uso
            .saturating_add(retidas_sem_uso)
            .saturating_add(ja_somados);
        // O arquivo já retém estes bytes (uma importação desfeita do mesmo modelo): reimportar
        // não acrescenta nada ao que ele guarda, então não soma de novo.
        let a_somar = if self.retidos_no_arquivo.contains_key(hash) {
            0
        } else {
            tamanho
        };
        if presente.saturating_add(a_somar) > limites.total {
            return Err(ErroImportar::DecoracoesPassamDoTotal {
                nome: nome.to_string(),
                tamanho,
                presente,
                limite: limites.total,
                retidas_sem_uso,
            });
        }
        Ok(())
    }

    /// Anota um registro **efetivamente aplicado** ao projeto (transação, desfazer ou refazer)
    /// para o programa entregá-lo ao pacote `arquivo` e marca o projeto como alterado.
    fn registrar_aplicado(&mut self, registro: &Registro) {
        if registro.e_vazio() {
            return;
        }
        self.registros_aplicados.push(registro.clone());
        self.versao_do_projeto += 1;
    }

    /// Anota um passo que **já foi aplicado** ao projeto. Fora de um passo único, vai para a fila
    /// para o arquivo e para o histórico agora. Dentro de [`Sessao::passo_unico`], o contador de
    /// alterações sobe agora, mas a fila e o histórico recebem o registro só quando o passo fecha
    /// (se ele falhar, o projeto volta ao que era, e nada chega ao arquivo nem ao histórico).
    fn registrar_passo(&mut self, registro: Registro) {
        if registro.e_vazio() {
            return;
        }
        match self.passo_em_montagem.as_mut() {
            Some(registros) => {
                self.versao_do_projeto += 1;
                registros.push(registro);
            }
            None => {
                self.registrar_aplicado(&registro);
                self.historico.registrar(registro);
                self.passos_desfazer.push(PassoSessao::Projeto);
                self.passos_refazer.clear();
            }
        }
    }

    /// Roda `f` e junta **o que ele aplicar ao projeto como um passo só de desfazer**: uma edição
    /// que traz a cópia de um material do catálogo e depois a edita (o painel do móvel) vira um
    /// passo, com o nome da última alteração (a edição pedida). Se `f` der certo, o passo entra no
    /// histórico e na fila para o arquivo. Se falhar, nada entra em nenhum dos dois: o que `f`
    /// aplicou deste passo é desfeito pelo inverso (do último para o primeiro). As ferragens trazidas
    /// (fora do histórico) continuam na fila, e [`Sessao::desfazendo_copias_se_falhar`] as tira.
    /// Dentro de outro `passo_unico`, junta-se ao de fora.
    pub fn passo_unico<T, E>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, E>) -> Result<T, E> {
        if self.passo_em_montagem.is_some() {
            return f(self);
        }
        self.passo_em_montagem = Some(Vec::new());
        let resultado = f(self);
        let registros = self.passo_em_montagem.take().unwrap_or_default();
        if resultado.is_ok() {
            self.fechar_passo(registros);
        } else {
            self.desfazer_passo_recusado(&registros);
        }
        resultado
    }

    /// Põe os registros de um passo que deu certo na fila para o arquivo e no histórico, como um passo
    /// só (fundidos pelo grupo do histórico). Se um registro não continua o anterior, o que já fundiu
    /// fica como passo e os seguintes viram passos próprios, na mesma ordem (o projeto já mudou; nada
    /// se perde).
    fn fechar_passo(&mut self, registros: Vec<Registro>) {
        let Some(ultimo) = registros.last() else {
            return;
        };
        self.historico.iniciar_grupo(ultimo.nome.clone());
        for registro in registros {
            self.registros_aplicados.push(registro.clone());
            if self.historico.registrar_no_grupo(registro.clone()).is_err() {
                self.historico.encerrar_grupo();
                self.historico.registrar(registro);
            }
        }
        self.historico.encerrar_grupo();
        self.passos_desfazer.push(PassoSessao::Projeto);
        self.passos_refazer.clear();
    }

    /// Desfaz, pelo inverso e do último para o primeiro, o que um passo recusado aplicou ao projeto. Não
    /// passa pela fila nem pelo histórico: o passo nunca chegou a nenhum dos dois.
    fn desfazer_passo_recusado(&mut self, registros: &[Registro]) {
        for registro in registros.iter().rev() {
            let desfeito = self.projeto.aplicar(&registro.inverso());
            debug_assert!(
                desfeito.is_ok(),
                "o inverso de um passo recusado não confere"
            );
        }
    }

    /// Roda `f` e, se ela falhar, desfaz o que ela deixou no projeto **fora do histórico**: as
    /// cópias de ferragem trazidas do catálogo ([`Sessao::trazer_item_do_catalogo`]). O programa
    /// usa isso nas ações do painel do móvel, que trazem a ferragem do catálogo para só então
    /// editar: uma recusa não pode deixar a cópia no projeto. Se `f` der certo, nada muda.
    ///
    /// Uma cópia de material trazida **fora** de um passo único entra no histórico como qualquer
    /// edição (passo "Trazer … do catálogo"): nesse caso a falha não a tira, e ela se desfaz com
    /// Desfazer.
    ///
    /// Só saem os registros que são **inserção de material ou de item de ferragem, com as imagens
    /// dessa cópia** (os recursos inseridos no mesmo registro; ver `e_copia_do_catalogo`), na ordem
    /// inversa, e da fila de registros a entregar ao arquivo; o contador de
    /// alterações volta ao que era quando nada fica. Se o histórico de desfazer mudou durante
    /// `f` (uma edição aceita antes do erro), **nada é revertido**: a cópia pode estar em uso
    /// por essa edição, e tirá-la travaria o desfazer ("o registro não confere"). Os registros
    /// que não são cópias seguem na fila.
    pub fn desfazendo_copias_se_falhar<T, E>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let fila = self.registros_aplicados.len();
        let versao = self.versao_do_projeto;
        let historico = self.marca_do_historico();
        let resultado = f(self);
        if resultado.is_err()
            && self.registros_aplicados.len() >= fila
            && self.marca_do_historico() == historico
        {
            let novos = self.registros_aplicados.split_off(fila);
            let mut ficam = Vec::new();
            for registro in novos.into_iter().rev() {
                if !e_copia_do_catalogo(&registro) {
                    ficam.push(registro);
                    continue;
                }
                // Cada cópia acabou de ser aplicada a este projeto e nada a usa (o histórico
                // não mudou): o inverso confere. Se não conferir, a cópia fica, registrada.
                let aplicado = self.projeto.aplicar(&registro.inverso());
                debug_assert!(aplicado.is_ok(), "o inverso de uma cópia não confere");
                if aplicado.is_err() {
                    ficam.push(registro);
                }
            }
            ficam.reverse();
            self.versao_do_projeto = versao + ficam.len() as u64;
            self.registros_aplicados.extend(ficam);
        }
        resultado
    }

    /// O que muda quando o histórico de desfazer e refazer muda (passos, tamanho em bytes,
    /// descartes e o nome do próximo passo), para saber se ele mudou durante uma chamada.
    fn marca_do_historico(&self) -> (usize, usize, usize, usize, usize, usize, Option<String>) {
        let h = &self.historico;
        (
            h.passos_desfazer(),
            h.passos_refazer(),
            h.bytes_desfazer(),
            h.bytes_refazer(),
            h.bytes_do_grupo(),
            h.passos_descartados_por_memoria(),
            h.proximo_desfazer().map(str::to_owned),
        )
    }

    /// Esvazia e devolve a fila dos registros aplicados desde a última chamada, na ordem em
    /// que foram aplicados: cada transação, cada desfazer e cada refazer. O programa os
    /// entrega, um a um, ao arquivo (`Documento::registrar`), depois dos conteúdos dos
    /// recursos novos ([`Sessao::arquivos_dos_recursos`]).
    pub fn tomar_registros(&mut self) -> Vec<Registro> {
        std::mem::take(&mut self.registros_aplicados)
    }

    /// O contador de mudanças do projeto: sobe a cada transação, desfazer e refazer aplicados. A
    /// tela da planta o compara com o do quadro anterior para saber se o modelo mudou (sem montar
    /// a cena 3D, que [`Sessao::versao_da_cena`] monta).
    pub fn versao_do_projeto(&self) -> u64 {
        self.versao_do_projeto
    }

    /// A identidade desta sessão: fixa desde a criação e única no processo. Junto com
    /// [`Sessao::versao_do_projeto`] (que começa em 0 em toda sessão), identifica o projeto de um
    /// cálculo em segundo plano, como a faxina, para que o plano não seja aplicado em outro projeto.
    pub fn identidade(&self) -> u64 {
        self.identidade
    }

    /// Há registros na fila ainda não tomados.
    pub fn tem_registros_pendentes(&self) -> bool {
        !self.registros_aplicados.is_empty()
    }

    /// Se o projeto mudou desde a última gravação ([`Sessao::marcar_como_salvo`]) ou desde que
    /// a sessão foi criada. Desfazer e refazer contam como mudança, mesmo quando voltam ao
    /// estado gravado (o arquivo não compara estados).
    pub fn alterado(&self) -> bool {
        self.versao_do_projeto != self.versao_salva
    }

    /// O projeto como está agora é o que está no arquivo.
    pub fn marcar_como_salvo(&mut self) {
        self.versao_salva = self.versao_do_projeto;
    }

    /// Marca o projeto como alterado sem registro novo (por exemplo, uma recuperação aplicada
    /// ao abrir: o projeto já difere do arquivo).
    pub fn marcar_como_alterado(&mut self) {
        self.versao_do_projeto += 1;
    }

    /// Projeto aberto só para leitura: importar, desfazer e refazer são recusados.
    pub fn definir_somente_leitura(&mut self, somente_leitura: bool) {
        self.somente_leitura = somente_leitura;
    }

    pub fn somente_leitura(&self) -> bool {
        self.somente_leitura
    }

    /// Dá número fixo ao que ainda não tem (arquivo de antes da numeração fixa): móveis,
    /// ambientes e chapas, por [`Tx::numerar_pendentes`](modelo::Tx::numerar_pendentes). Devolve
    /// quantos objetos numerou.
    ///
    /// O passo vai para o arquivo (diário de recuperação e "alterado") mas **não** entra no
    /// desfazer: desfazê-lo devolveria o projeto ao estado sem número, que a exportação para a
    /// fábrica recusa (`FB012`). Não faz nada em sessão somente leitura. Se o projeto não
    /// aceita a transação, nada muda e a mensagem de status diz por quê.
    pub fn numerar_pendentes(&mut self) -> usize {
        let p = &self.projeto;
        let ha_pendente = p.moveis().iter().any(|(_, m)| m.numero == 0)
            || p.ambientes().iter().any(|(_, a)| a.codigo == 0)
            || p.chapas().iter().any(|(_, c)| c.numero == 0);
        if self.somente_leitura || !ha_pendente {
            return 0;
        }
        match self
            .projeto
            .transacao("Numerar arquivo antigo", |tx| Ok(tx.numerar_pendentes()))
        {
            Ok((quantos, registro)) => {
                self.registrar_aplicado(&registro);
                quantos
            }
            Err(e) => {
                self.mensagem = format!("Não foi possível numerar o arquivo: {e}");
                0
            }
        }
    }

    // ------------------------------------------------------------ desfazer

    pub fn pode_desfazer(&self) -> bool {
        !self.somente_leitura
            && (self.historico.pode_desfazer()
                || self
                    .passos_desfazer
                    .iter()
                    .any(|p| matches!(p, PassoSessao::CriarLuminaria(_))))
    }

    pub fn pode_refazer(&self) -> bool {
        !self.somente_leitura
            && (self.historico.pode_refazer()
                || self
                    .passos_refazer
                    .iter()
                    .any(|p| matches!(p, PassoSessao::CriarLuminaria(_))))
    }

    /// Desfaz o último passo do projeto. Devolve o nome do passo, se havia.
    pub fn desfazer(&mut self) -> Option<String> {
        let versao = self.versao_do_projeto;
        let nome = self.desfazer_sem_encaixe();
        self.encaixe_cancelado_pela_mudanca(versao, true);
        nome
    }

    fn desfazer_sem_encaixe(&mut self) -> Option<String> {
        let antes = self.geometrias_livres();
        let mut nome = self.passo_do_historico(false);
        // Tirar o modelo livre que ficou vazio é o fim do passo que o esvaziou: desfazer a remoção desfaz também
        // esse passo anterior (B8). Sem o par, o objeto voltaria vazio. Entre os dois pode haver passos de linha-guia
        // (criar ou apagar guia num modelo já sem geometria): eles também se desfazem, até a geometria voltar.
        if nome.as_deref() == Some(crate::sessao::modelo_livre::NOME_DO_PASSO_DO_VAZIO) {
            while self.historico.proximo_desfazer().is_some()
                && self.ficou_vazio_fora_do_modo(&antes)
            {
                let Some(n) = self.passo_do_historico(false) else {
                    break;
                };
                nome = Some(n);
            }
        }
        self.sincronizar_edicao_livre();
        self.zerar_medida_livre();
        self.sincronizar_balde();
        nome
    }

    /// Refaz o último passo desfeito. Devolve o nome do passo, se havia.
    pub fn refazer(&mut self) -> Option<String> {
        let versao = self.versao_do_projeto;
        let nome = self.refazer_sem_encaixe();
        self.encaixe_cancelado_pela_mudanca(versao, true);
        nome
    }

    fn refazer_sem_encaixe(&mut self) -> Option<String> {
        let antes = self.geometrias_livres();
        let mut nome = self.passo_do_historico(true);
        // Refazer o passo que esvaziou o modelo refaz também a remoção do vazio (B8), que vem logo depois ou depois dos
        // passos de linha-guia feitos no modelo já vazio.
        let vazio = crate::sessao::modelo_livre::NOME_DO_PASSO_DO_VAZIO;
        while nome.is_some()
            && nome.as_deref() != Some(vazio)
            && (self.historico.proximo_refazer() == Some(vazio)
                || (self.historico.proximo_refazer().is_some()
                    && self.ficou_vazio_fora_do_modo(&antes)))
        {
            let Some(n) = self.passo_do_historico(true) else {
                break;
            };
            nome = Some(n);
        }
        self.sincronizar_edicao_livre();
        self.zerar_medida_livre();
        self.sincronizar_balde();
        nome
    }

    /// A tela Planta, sem emprestar o projeto: para ler o estado dela (a linha de comando, os modos,
    /// a seleção). Para agir, [`Sessao::planta_com`].
    pub fn planta(&self) -> &crate::planta::Planta {
        &self.planta
    }

    /// Roda `f` com a [`Planta`](crate::planta::Planta) e o [`Mundo`](crate::planta::Mundo) da
    /// sessão (o projeto e o histórico emprestados). Os registros que a planta aplicou (um por
    /// operação) entram na fila de [`Sessao::tomar_registros`], o projeto passa a contar como
    /// alterado, a cena 3D é refeita e a seleção 3D perde o que sumiu. O esquema de mouse da
    /// configuração vale na planta.
    /// As caixas P99 da planta, da cache se a versão do projeto e a geração das caixas não mudaram.
    fn caixas_p99_em_cache(&mut self) -> BTreeMap<Id<modelo::ObjetoMalha>, [f64; 6]> {
        let chave = (self.versao_do_projeto, self.geracao_caixas);
        if self
            .caixas_p99_em_cache
            .as_ref()
            .is_none_or(|(c, _)| *c != chave)
        {
            let caixas = self.caixas_p99_da_planta();
            self.caixas_p99_em_cache = Some((chave, caixas));
            self.caixas_p99_calculos += 1;
        }
        self.caixas_p99_em_cache
            .as_ref()
            .map(|(_, caixas)| caixas.clone())
            .unwrap_or_default()
    }

    /// Quantas vezes as caixas P99 da planta foram calculadas desde que a sessão nasceu.
    pub fn caixas_p99_calculos(&self) -> u64 {
        self.caixas_p99_calculos
    }

    /// Marca que mudou o que as caixas P99 leem (cena importada, laudo gravado ou pendente).
    fn mudou_o_que_a_planta_le(&mut self) {
        self.geracao_caixas = self.geracao_caixas.wrapping_add(1);
    }

    /// O topo das pilhas de passo da sessão que o histórico do projeto não tem (a luminária criada
    /// no 3D, se ela é o passo mais recente de cada lado). A planta e a prancha o leem para pedir o
    /// desfazer e o refazer à sessão na ordem certa (ver [`TopoDaSessao`](crate::planta::TopoDaSessao)).
    fn topo_da_sessao(&self) -> crate::planta::TopoDaSessao {
        let nome = |p: &PassoSessao| match p {
            PassoSessao::CriarLuminaria(lum) => Some(format!("Pôr {}", lum.nome)),
            PassoSessao::Projeto => None,
        };
        crate::planta::TopoDaSessao {
            desfazer: self.passos_desfazer.last().and_then(nome),
            refazer: self.passos_refazer.last().and_then(nome),
        }
    }

    /// Anota nas pilhas de passo da sessão o que a planta ou a prancha aplicou ao projeto. Um passo
    /// novo vai para o desfazer (e limpa o refazer); um desfazer ou refazer do histórico move o
    /// passo do projeto entre as duas pilhas, como o [`Sessao::desfazer`] faz. Assim o histórico do
    /// projeto e as pilhas ficam na mesma ordem, e o Ctrl+Z desfaz o passo mais recente de qualquer
    /// vista (luminária, parede ou abertura).
    fn anotar_passos_da_planta(&mut self, aplicados: Vec<crate::planta::Aplicado>) {
        use crate::planta::Sentido;
        for a in aplicados {
            self.registrar_aplicado(&a.registro);
            match a.sentido {
                Sentido::Novo => {
                    self.passos_desfazer.push(PassoSessao::Projeto);
                    self.passos_refazer.clear();
                }
                Sentido::Desfeito => {
                    if matches!(self.passos_desfazer.last(), Some(PassoSessao::Projeto)) {
                        self.passos_desfazer.pop();
                        self.passos_refazer.push(PassoSessao::Projeto);
                    }
                }
                Sentido::Refeito => {
                    if matches!(self.passos_refazer.last(), Some(PassoSessao::Projeto)) {
                        self.passos_refazer.pop();
                        self.passos_desfazer.push(PassoSessao::Projeto);
                    }
                }
            }
        }
    }

    /// O ambiente da planta que a tela mostra agora (ver [`crate::planta::Planta::ambiente_da_tela`]).
    pub fn ambiente_da_planta_na_tela(&mut self) -> Option<modelo::Id<modelo::Ambiente>> {
        self.planta_com(|p, m| p.ambiente_da_tela(m.projeto))
    }

    pub fn planta_com<R>(
        &mut self,
        f: impl FnOnce(&mut crate::planta::Planta, &mut crate::planta::Mundo<'_>) -> R,
    ) -> R {
        let versao_antes = self.versao_do_projeto;
        self.cancelar_arrasto_decoracao();
        let em_dia = self.planta_em_dia();
        let caixas_p99 = self.caixas_p99_em_cache();
        let geracao_caixas = self.geracao_caixas;
        let mut planta = std::mem::take(&mut self.planta);
        if let Some(e) = self.configuracao.esquema_mouse {
            planta.definir_esquema_do_mouse(e);
        }
        let topo = self.topo_da_sessao();
        let mut mundo = crate::planta::Mundo::novo(&mut self.projeto, &mut self.historico)
            .com_versao(self.versao_do_projeto)
            .somente_leitura(self.somente_leitura)
            .com_caixas_p99(caixas_p99)
            .com_geracao_das_caixas(geracao_caixas)
            .com_selecao_do_modelo(&mut self.selecao)
            .com_topo_da_sessao(topo);
        let r = f(&mut planta, &mut mundo);
        let aplicados = std::mem::take(&mut mundo.aplicados);
        let pedido = mundo.pedido_da_sessao.take();
        self.planta = planta;
        if let Some(refazer) = pedido {
            self.passo_do_historico(refazer);
        }
        if !aplicados.is_empty() {
            self.anotar_passos_da_planta(aplicados);
            self.invalidar_cena();
            let projeto = &self.projeto;
            let luminarias = &self.luminarias;
            self.selecao.manter_so(|i| match i {
                Item::Movel(m) => projeto.moveis().contem(m),
                Item::Chapa(c) => projeto.chapas().contem(c),
                Item::Decoracao(d) => projeto.malhas().contem(d),
                Item::ModeloLivre(m) => projeto.modelos_livres().contem(m),
                Item::Luminaria(l) => luminarias.iter().any(|x| x.id == l),
                Item::Pilar(p) => projeto.pilares().contem(p),
                Item::Viga(v) => projeto.vigas().contem(v),
                Item::Laje(l) => projeto.lajes().contem(l),
                Item::Parede(p) => projeto.paredes().contem(p),
                Item::Abertura(a) => projeto.aberturas().contem(a),
                Item::Escada(e) => projeto.escadas().contem(e),
                Item::Ponto(q) => projeto.pontos().contem(q),
                Item::Eletroduto(e) => projeto
                    .eletrodutos()
                    .obter(e)
                    .is_some_and(|x| x.estado != modelo::EstadoDoEletroduto::Recusado),
                Item::Cobertura(c) => projeto.coberturas().contem(c),
            });
            self.sincronizar_edicao_do_movel();
        }
        // O que a planta mesma mudou ela já viu (e já refez os caches); só a mudança de fora, que
        // veio antes ou no meio, fica pendente.
        if em_dia {
            self.versao_vista_pela_planta = self.versao_do_projeto;
        }
        self.encaixe_cancelado_pela_mudanca(versao_antes, false);
        r
    }

    /// O estado da aba Prancha (só leitura). Para agir, [`Sessao::prancha_com`].
    pub fn prancha(&self) -> &crate::prancha::EstadoDaPrancha {
        &self.prancha
    }

    /// Roda `f` com o [`EstadoDaPrancha`](crate::prancha::EstadoDaPrancha) e o
    /// [`Mundo`](crate::planta::Mundo) da sessão. Os registros aplicados (um por operação, o
    /// desfazer único do projeto) entram na fila de [`Sessao::tomar_registros`], o projeto passa a
    /// contar como alterado, a cena 3D é refeita e a seleção 3D perde o que sumiu. A planta da
    /// aba Planta fica por sincronizar ([`Sessao::planta_em_dia`] passa a `false`).
    pub fn prancha_com<R>(
        &mut self,
        f: impl FnOnce(&mut crate::prancha::EstadoDaPrancha, &mut crate::planta::Mundo<'_>) -> R,
    ) -> R {
        let versao_antes = self.versao_do_projeto;
        self.cancelar_arrasto_decoracao();
        let mut prancha = std::mem::take(&mut self.prancha);
        if let Some(e) = self.configuracao.esquema_mouse {
            prancha.planta_mut().definir_esquema_do_mouse(e);
        }
        let topo = self.topo_da_sessao();
        let mut mundo = crate::planta::Mundo::novo(&mut self.projeto, &mut self.historico)
            .com_versao(self.versao_do_projeto)
            .somente_leitura(self.somente_leitura)
            .com_topo_da_sessao(topo);
        let r = f(&mut prancha, &mut mundo);
        let aplicados = std::mem::take(&mut mundo.aplicados);
        let pedido = mundo.pedido_da_sessao.take();
        self.prancha = prancha;
        if let Some(refazer) = pedido {
            self.passo_do_historico(refazer);
        }
        if !aplicados.is_empty() {
            self.anotar_passos_da_planta(aplicados);
            self.invalidar_cena();
            let projeto = &self.projeto;
            let luminarias = &self.luminarias;
            self.selecao.manter_so(|i| match i {
                Item::Movel(m) => projeto.moveis().contem(m),
                Item::Chapa(c) => projeto.chapas().contem(c),
                Item::Decoracao(d) => projeto.malhas().contem(d),
                Item::ModeloLivre(m) => projeto.modelos_livres().contem(m),
                Item::Luminaria(l) => luminarias.iter().any(|x| x.id == l),
                Item::Pilar(p) => projeto.pilares().contem(p),
                Item::Viga(v) => projeto.vigas().contem(v),
                Item::Laje(l) => projeto.lajes().contem(l),
                Item::Parede(p) => projeto.paredes().contem(p),
                Item::Abertura(a) => projeto.aberturas().contem(a),
                Item::Escada(e) => projeto.escadas().contem(e),
                Item::Ponto(q) => projeto.pontos().contem(q),
                Item::Eletroduto(e) => projeto
                    .eletrodutos()
                    .obter(e)
                    .is_some_and(|x| x.estado != modelo::EstadoDoEletroduto::Recusado),
                Item::Cobertura(c) => projeto.coberturas().contem(c),
            });
            self.sincronizar_edicao_do_movel();
        }
        self.encaixe_cancelado_pela_mudanca(versao_antes, false);
        r
    }

    /// A planta já viu todas as mudanças do projeto? `false` depois de um desfazer ou refazer de
    /// fora dela (a barra, a vista 3D): a tela chama [`Sessao::sincronizar_planta`] antes do
    /// próximo quadro. As mudanças da própria planta **não** contam (ela já refez os caches), o que
    /// evita refazer o cache da planta duas vezes por mudança.
    pub fn planta_em_dia(&self) -> bool {
        self.versao_vista_pela_planta == self.versao_do_projeto
    }

    /// Põe a planta em dia depois de o projeto mudar por fora dela
    /// ([`Planta::sincronizar`](crate::planta::Planta::sincronizar)) e marca a versão como vista.
    pub fn sincronizar_planta(&mut self) {
        self.planta_com(|p, m| p.sincronizar(m));
        self.versao_vista_pela_planta = self.versao_do_projeto;
        let conteudo = self.planta.instalacoes(&self.projeto).conteudo();
        crate::planta::instalacoes::tirar_pontos_que_a_opcao_nao_mostra(
            &mut self.selecao,
            &self.projeto,
            conteudo,
        );
    }

    /// **O único lugar** que chama `Historico::desfazer/refazer`. Devolvem
    /// `Result<Option<Registro>, Erro>`; o nome do passo é `Registro::nome`.
    fn passo_do_historico(&mut self, refazer: bool) -> Option<String> {
        self.cancelar_arrasto_decoracao();
        if self.somente_leitura {
            return None;
        }
        if !refazer {
            if let Some(PassoSessao::CriarLuminaria(lum)) = self.passos_desfazer.last().cloned() {
                self.passos_desfazer.pop();
                self.luminarias.retain(|l| l.id != lum.id);
                self.selecao.manter_so(|i| i != Item::Luminaria(lum.id));
                let nome = format!("Pôr {}", lum.nome);
                self.passos_refazer.push(PassoSessao::CriarLuminaria(lum));
                self.mensagem = format!("Desfeito: {nome}");
                return Some(nome);
            }
            if matches!(self.passos_desfazer.last(), Some(PassoSessao::Projeto)) {
                self.passos_desfazer.pop();
                self.passos_refazer.push(PassoSessao::Projeto);
            }
        } else {
            if let Some(PassoSessao::CriarLuminaria(lum)) = self.passos_refazer.last().cloned() {
                self.passos_refazer.pop();
                let id = lum.id;
                let nome = format!("Pôr {}", lum.nome);
                self.luminarias.push(lum.clone());
                self.passos_desfazer.push(PassoSessao::CriarLuminaria(lum));
                self.selecao.selecionar_so(Item::Luminaria(id));
                self.mensagem = format!("Refeito: {nome}");
                return Some(nome);
            }
            if matches!(self.passos_refazer.last(), Some(PassoSessao::Projeto)) {
                self.passos_refazer.pop();
                self.passos_desfazer.push(PassoSessao::Projeto);
            }
        }
        let resultado = if refazer {
            self.historico.refazer(&mut self.projeto)
        } else {
            self.historico.desfazer(&mut self.projeto)
        };
        let mut so_etiquetas = false;
        let nome: Option<String> = match resultado {
            Ok(registro) => registro.map(|r| {
                so_etiquetas = a_conferir::so_muda_etiquetas(&r) || a_conferir::so_muda_a_ponte(&r);
                self.registrar_aplicado(&r);
                r.nome
            }),
            Err(e) => {
                self.mensagem = format!(
                    "Não foi possível {}: {e}",
                    if refazer { "refazer" } else { "desfazer" }
                );
                return None;
            }
        };
        if let Some(n) = &nome {
            self.mensagem = format!("{}: {n}", if refazer { "Refeito" } else { "Desfeito" });
            for (_, malha) in self.projeto.malhas().iter() {
                if let Some(chave) = &malha.laudo {
                    let nome_arq = chave.nome_arquivo();
                    if !self.laudos.contains_key(&nome_arq)
                        && let Some(bytes) = self.laudos_preservados.get(&nome_arq)
                    {
                        self.laudos.insert(nome_arq, bytes.clone());
                    }
                }
            }
            self.geracao_peso_aux = self.geracao_peso_aux.wrapping_add(1);
            self.mudou_o_que_a_planta_le();
            if !so_etiquetas {
                self.invalidar_cena();
            }
            let projeto = &self.projeto;
            let luminarias = &self.luminarias;
            self.selecao.manter_so(|i| match i {
                Item::Movel(m) => projeto.moveis().contem(m),
                Item::Chapa(c) => projeto.chapas().contem(c),
                Item::Decoracao(d) => projeto.malhas().contem(d),
                Item::ModeloLivre(m) => projeto.modelos_livres().contem(m),
                Item::Luminaria(l) => luminarias.iter().any(|x| x.id == l),
                Item::Pilar(p) => projeto.pilares().contem(p),
                Item::Viga(v) => projeto.vigas().contem(v),
                Item::Laje(l) => projeto.lajes().contem(l),
                Item::Parede(p) => projeto.paredes().contem(p),
                Item::Abertura(a) => projeto.aberturas().contem(a),
                Item::Escada(e) => projeto.escadas().contem(e),
                Item::Ponto(q) => projeto.pontos().contem(q),
                Item::Eletroduto(e) => projeto
                    .eletrodutos()
                    .obter(e)
                    .is_some_and(|x| x.estado != modelo::EstadoDoEletroduto::Recusado),
                Item::Cobertura(c) => projeto.coberturas().contem(c),
            });
            self.sincronizar_edicao_do_movel();
        }
        nome
    }
}

impl Sessao {
    pub(crate) fn chave_cache_peso(&self) -> (u64, u64, bool) {
        (
            self.versao_do_projeto,
            self.geracao_peso_aux,
            self.cena_completa.is_some(),
        )
    }

    pub(crate) fn obter_peso_em_cache(
        &self,
        chave: (u64, u64, bool),
    ) -> Option<Arc<crate::peso::PesoDoProjeto>> {
        let guard = self.peso_em_cache.lock().ok()?;
        let (c, peso) = guard.as_ref()?;
        (*c == chave).then(|| Arc::clone(peso))
    }

    pub(crate) fn guardar_peso_em_cache(
        &self,
        chave: (u64, u64, bool),
        peso: Arc<crate::peso::PesoDoProjeto>,
    ) {
        if let Ok(mut guard) = self.peso_em_cache.lock() {
            *guard = Some((chave, peso));
        }
    }

    pub(crate) fn cena_completa_em_cache(&self) -> Option<&Arc<CenaVista>> {
        self.cena_completa.as_ref()
    }

    pub(crate) fn detalhe_atual_da_vista(&self) -> chapas::forma3d::Detalhe {
        detalhe_da_vista(self.modo_vista)
    }

    pub(crate) fn imagens_do_catalogo(&self) -> &vista3d::ImagensDoCatalogo {
        &self.imagens
    }

    pub(crate) fn retido_no_arquivo_por_hash(&self, hash: &str) -> Option<u64> {
        self.retidos_no_arquivo.get(hash).copied()
    }

    pub(crate) fn registrar_arquivo_de_recurso(
        &mut self,
        hash: String,
        arquivos: ArquivosDoRecurso,
    ) {
        self.arquivos.insert(hash, arquivos);
        self.geracao_peso_aux = self.geracao_peso_aux.wrapping_add(1);
    }

    pub(crate) fn substituir_selecao_por_itens(&mut self, itens: Vec<Item>) {
        self.selecao.combinar(itens, ModoSelecao::Substituir);
    }

    pub(crate) fn executar_transacao_peso<T>(
        &mut self,
        titulo: &str,
        f: impl FnOnce(&mut modelo::Tx<'_>) -> Result<T, modelo::Erro>,
    ) -> Result<(T, Registro), modelo::Erro> {
        self.projeto.transacao(titulo, f)
    }

    pub(crate) fn finalizar_transacao_peso(
        &mut self,
        registro: Registro,
        removidos: &[Id<modelo::ObjetoMalha>],
    ) {
        self.selecao
            .manter_so(|item| !matches!(item, Item::Decoracao(id) if removidos.contains(&id)));
        self.registrar_passo(registro);
        self.invalidar_cena();
    }

    pub(crate) fn finalizar_transacao_peso_sem_deselecionar(&mut self, registro: Registro) {
        self.registrar_passo(registro);
        self.invalidar_cena();
    }

    pub(crate) fn limpar_laudos_orfaos(&mut self) -> usize {
        let citados: BTreeSet<String> = self
            .projeto
            .malhas()
            .iter()
            .filter_map(|(_, m)| m.laudo.as_ref().map(modelo::ChaveDoLaudo::nome_arquivo))
            .collect();
        let orfaos: Vec<String> = self
            .laudos
            .keys()
            .filter(|nome| !citados.contains(*nome))
            .cloned()
            .collect();
        let removidos = orfaos.len();
        for nome in orfaos {
            if let Some(bytes) = self.laudos.remove(&nome) {
                self.laudos_preservados.insert(nome, bytes);
            }
        }
        if removidos > 0 {
            self.geracao_peso_aux = self.geracao_peso_aux.wrapping_add(1);
            self.mudou_o_que_a_planta_le();
        }
        removidos
    }

    pub(crate) fn limpar_laudos_pendentes(&mut self) {
        self.laudos_pendentes.clear();
        self.mudou_o_que_a_planta_le();
    }
}

#[cfg(test)]
mod testes_da_largura_da_fita {
    use super::*;

    fn medicao(inicio: [f64; 3], fim: [f64; 3]) -> Medicao {
        let d = ((fim[0] - inicio[0]).powi(2)
            + (fim[1] - inicio[1]).powi(2)
            + (fim[2] - inicio[2]).powi(2))
        .sqrt();
        Medicao {
            inicio,
            fim,
            distancia: d,
            digitada: false,
        }
    }

    #[test]
    fn sem_medida_guardada_nao_ha_largura() {
        assert_eq!(Sessao::nova().largura_da_fita(), None);
    }

    #[test]
    fn medida_horizontal_vira_a_largura_e_vale_a_ultima() {
        let mut s = Sessao::nova();
        s.guias.push(medicao([0.0, 0.0, 0.0], [900.0, 0.0, 0.0]));
        assert_eq!(s.largura_da_fita(), Some(900.0));
        s.guias
            .push(medicao([0.0, 0.0, 700.0], [1234.5, 0.0, 700.0]));
        assert_eq!(s.largura_da_fita(), Some(1234.5));
        // Ao longo de Y (outra parede) também vale, e a folga entra como em X.
        s.guias
            .push(medicao([0.0, 0.0, 700.0], [0.0, 1234.5, 700.0]));
        assert_eq!(s.largura_da_fita(), Some(1234.5));
        assert_eq!(s.largura_de_encaixe(), Some(1229.5));
        // Depois de limpar as guias, nada.
        s.limpar_guias();
        assert_eq!(s.largura_da_fita(), None);
    }

    #[test]
    fn medida_na_diagonal_da_planta_nao_e_largura() {
        let mut s = Sessao::nova();
        s.guias.push(medicao([0.0, 0.0, 0.0], [900.0, 300.0, 0.0]));
        assert_eq!(s.largura_da_fita(), None, "diagonal não é largura");
        assert_eq!(s.largura_de_encaixe(), None);
        // Um desvio de 1 mm no outro eixo já é diagonal.
        s.guias.clear();
        s.guias.push(medicao([0.0, 0.0, 0.0], [900.0, 1.0, 0.0]));
        assert_eq!(s.largura_da_fita(), None);
        // Dentro da tolerância de 0,05 mm vale, em X e em Y.
        s.guias.clear();
        s.guias.push(medicao([0.0, 0.0, 0.0], [900.0, 0.04, 0.0]));
        assert!(s.largura_da_fita().is_some());
        s.guias.clear();
        s.guias.push(medicao([0.0, 0.0, 0.0], [0.04, 900.0, 0.0]));
        assert!(s.largura_da_fita().is_some());
        // Para um lado ou para o outro do eixo X, a medida vale.
        s.guias.clear();
        s.guias.push(medicao([900.0, 50.0, 0.0], [0.0, 50.0, 0.0]));
        assert_eq!(s.largura_da_fita(), Some(900.0));
    }

    #[test]
    fn medida_com_desnivel_em_z_nao_e_largura_mesmo_alinhada() {
        let mut s = Sessao::nova();
        s.guias.push(medicao([0.0, 0.0, 0.0], [0.0, 900.0, 100.0]));
        assert_eq!(s.largura_da_fita(), None, "desnível ao longo de Y");
        s.guias.clear();
        s.guias.push(medicao([0.0, 0.0, 0.0], [900.0, 0.0, 0.06]));
        assert_eq!(s.largura_da_fita(), None, "desnível de 0,06 mm");
        s.guias.clear();
        s.guias.push(medicao([0.0, 0.0, 0.0], [900.0, 0.0, 0.05]));
        assert_eq!(s.largura_da_fita().map(|l| l.round()), Some(900.0));
    }

    #[test]
    fn largura_de_encaixe_desconta_a_folga_do_padrao() {
        let mut s = Sessao::nova();
        assert_eq!(s.largura_de_encaixe(), None, "sem medida");
        s.guias.push(medicao([0.0, 0.0, 0.0], [2000.0, 0.0, 0.0]));
        assert_eq!(s.folga_de_encaixe(), 5.0, "5 mm no total, de fábrica");
        assert_eq!(s.largura_da_fita(), Some(2000.0));
        assert_eq!(s.largura_de_encaixe(), Some(1995.0));
        // A folga é do padrão da empresa.
        let mut padrao = s.padrao_da_empresa().clone();
        padrao.folga_de_encaixe = modelo::Medida::de_decimos(80);
        s.definir_padrao_da_empresa(padrao.clone());
        assert_eq!(s.largura_de_encaixe(), Some(1992.0));
        // Sem folga, a largura é a da fita; com folga maior que a medida, não há largura.
        padrao.folga_de_encaixe = modelo::Medida::ZERO;
        s.definir_padrao_da_empresa(padrao.clone());
        assert_eq!(s.largura_de_encaixe(), Some(2000.0));
        padrao.folga_de_encaixe = modelo::Medida::de_decimos(30000);
        s.definir_padrao_da_empresa(padrao);
        assert_eq!(s.largura_de_encaixe(), None);
        // A medida na diagonal da planta não vira largura de encaixe.
        s.guias.clear();
        s.guias
            .push(medicao([0.0, 0.0, 0.0], [1500.0, 1500.0, 0.0]));
        assert_eq!(s.largura_de_encaixe(), None);
    }

    #[test]
    fn medida_inclinada_ou_sem_comprimento_nao_serve() {
        let mut s = Sessao::nova();
        s.guias.push(medicao([0.0, 0.0, 0.0], [900.0, 0.0, 100.0]));
        assert_eq!(s.largura_da_fita(), None, "com desnível não é largura");
        s.guias.clear();
        s.guias.push(medicao([5.0, 5.0, 0.0], [5.0, 5.0, 0.0]));
        assert_eq!(s.largura_da_fita(), None, "distância zero");
        // Só a última conta: uma inclinada depois de uma boa também recusa.
        s.guias.clear();
        s.guias.push(medicao([0.0, 0.0, 0.0], [900.0, 0.0, 0.0]));
        s.guias.push(medicao([0.0, 0.0, 0.0], [0.0, 0.0, 800.0]));
        assert_eq!(s.largura_da_fita(), None);
    }
}

#[cfg(test)]
mod testes_da_caixa_selecionada {
    use super::*;

    /// Luminância relativa de um sRGB de 8 bits (WCAG).
    fn luminancia(c: [u8; 4]) -> f64 {
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }

    fn contraste(a: [u8; 4], b: [u8; 4]) -> f64 {
        let (la, lb) = (luminancia(a), luminancia(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn caixa_do_bloco_selecionado_tem_contraste_sobre_o_fundo_creme() {
        // O fundo da vista é `FUNDO_MAQUETE` (crates/app/src/main.rs). Branco sobre ele dava ~1,1:1.
        let creme = [247, 242, 233, 255];
        let contraste_selecionada = contraste(COR_CAIXA_QUARENTENA_SELECIONADA, creme);
        assert!(
            contraste_selecionada >= 3.0,
            "contraste {contraste_selecionada:.2}:1 abaixo de 3:1 (texto/objeto não textual)"
        );
        // E continua distinta da laranja da caixa de quarentena não selecionada.
        assert_ne!(
            COR_CAIXA_QUARENTENA_SELECIONADA,
            vista3d::COR_CAIXA_QUARENTENA
        );
    }
}
