//! Edição do documento 2D: alças, mover alça, apagar, texto da cota, camadas e escala.
//!
//! Tudo aqui trabalha sobre um `&mut Documento2D` e devolve um [`ResultadoEdicao`]: o que mudou,
//! o motivo da recusa, os avisos, as entidades afetadas e as cotas que a edição marcou para
//! redesenhar (e que já foram refeitas pelos ganchos antes de a função voltar). A ordem é a do
//! programa original (`cad.edicao.pas`), que aqui é lido como **especificação de comportamento**,
//! não traduzido linha a linha.
//!
//! # Desfazer: um só, pelo `modelo`
//!
//! O programa original tinha uma pilha de desfazer própria (`TPassoDesfazer`) que guardava o bloco
//! `*D` antigo de cada cota e a geometria antiga de cada entidade. **Isso não existe aqui.** O
//! desfazer é o do `modelo`: [`editar_desenho`] roda a edição dentro de [`modelo::Projeto::transacao`]
//! (`Tx::alterar` no [`modelo::Desenho2D`]) e registra no [`modelo::Historico`] a diferença do
//! documento (as entidades e tabelas que mudaram, não o documento inteiro). Desfazer volta o documento **idêntico** (`==`, e o DXF gravado byte a
//! byte), com os mesmos `Id` e as entidades apagadas na mesma posição da lista. Por isso as
//! funções de edição têm duas regras:
//!
//! 1. quem **recusa** (`mudou == false`) deixa o documento exatamente como estava (nada entra no
//!    histórico); e
//! 2. quem muda deixa o documento **válido** para a validação do projeto (números finitos,
//!    ligações e contornos que apontam para entidades da mesma lista).
//!
//! Selecionar nunca muda o documento (ver [`crate::selecao`]).
//!
//! # Módulos
//!
//! - `alcas`: [`TipoAlca`], [`Alca`], [`AlcaDeEntidade`], [`alcas_da_entidade`],
//!   [`alcas_da_selecao`], [`achar_alca`];
//! - `mover`: [`mover_alca`] e a prévia da tela ([`esboco_da_alca`]);
//! - `entidades`: a geometria das entidades comuns ([`aplicar_alca`]);
//! - `cota`: a semântica das alças da cota linear e da alinhada e o texto da cota;
//! - `apagar`: [`apagar_entidades`];
//! - `camadas`: apagar, renomear e congelar camada, camada atual e escala dos tipos de linha;
//! - `projeto`: [`editar_desenho`], o registro no desfazer do `modelo`.

pub(crate) mod acompanhar;
pub(crate) use acompanhar::completar_cota_ligada;
pub mod alcas;
pub mod apagar;
pub mod camadas;
pub mod cota;
pub mod entidades;
pub mod geometria;
pub mod ligacao;
pub mod mover;
pub mod projeto;
pub(crate) mod redesenho;

use std::fmt;

use modelo::{Entidade2D, Id};

pub use alcas::{Alca, AlcaDeEntidade, TipoAlca, achar_alca, alcas_da_entidade, alcas_da_selecao};
pub use apagar::apagar_entidades;
pub use camadas::{
    apagar_camada, congelar_camada, definir_camada_atual, definir_escala_tipos_linha,
    renomear_camada,
};
pub use cota::{
    PontosDaCota, esboco_da_cota, mudar_texto_cota, pontos_depois_da_alca, texto_no_lugar_padrao,
};
pub use entidades::{PontoMovido, aplicar_alca};
pub use ligacao::{
    AlvoDaLigacao, alvo_da_ligacao, cota_segue_entidade, cotas_ligadas_a, ligacao_da_posicao,
    ligacao_do_ponto, ligacoes_da_posicao_em_lote, lista_tem_ligacao, ponta_ligada_a,
    ponta_ligada_a_objeto, ponto_da_ligacao, tolerancia_associacao,
};
pub use mover::{esboco_da_alca, mover_alca, mover_alca_de};
pub use projeto::editar_desenho;

/// Um segmento do esboço (a prévia da tela durante o arrasto).
pub type Segmento = (modelo::Ponto2D, modelo::Ponto2D);

/// Por que uma edição foi recusada. O documento fica como estava.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Recusa {
    /// Nada selecionado.
    NadaSelecionado,
    /// Mais entidades selecionadas que o limite das alças (`GRIPOBJLIMIT`).
    MuitasSelecionadas { quantidade: usize, limite: usize },
    /// Mais de uma entidade selecionada onde se pede só uma cota.
    VariasSelecionadas { quantidade: usize },
    /// A seleção (uma entidade) não é uma cota.
    NaoECota,
    /// A entidade selecionada não está no modelo nem numa folha.
    EntidadeForaDoDocumento,
    /// Não há alça com esse número.
    AlcaInexistente { indice: usize },
    /// A alça dada não é uma alça da entidade como ela está agora (alça velha, de antes de outra
    /// edição, ou montada à mão): use as de [`alcas_da_selecao`].
    AlcaDesatualizada,
    /// A cota selecionada (raio, diâmetro, angular ou ordenada) não tem alças: só o texto muda.
    CotaSemAlcas,
    /// A entidade não tem alças (hachura, spline, elipse, fora do plano XY...).
    EntidadeSemAlcas,
    /// Ponto, tolerância ou número da edição que não é finito (NaN ou infinito), ou resultado que
    /// sairia assim.
    NumeroNaoFinito,
    /// A alça já está onde foi solta, ou a edição deixaria tudo igual.
    NadaMudou,
    /// A alça não serve para a entidade (tipo de alça de outra entidade).
    AlcaNaoServe,
    /// O raio ficaria zero.
    RaioZero,
    /// A ponta do arco foi solta em cima da outra.
    PontasDoArcoCoincidem,
    /// O arco por três pontos alinhados não existe.
    ArcoPorPontosAlinhados,
    /// A cota mudou mas o desenho dela não pôde ser refeito (a cota fica como estava).
    CotaNaoRedesenhada,
    /// Uma cota ligada à entidade que mudou não pôde ser redesenhada: nada mudou. `cota` é a
    /// primeira que falhou; os avisos do resultado dizem qual é (medida e origens) e o motivo.
    CotaLigadaNaoRedesenhada { cota: Id<Entidade2D> },
    /// A cota (raio, diâmetro...) não tem texto no desenho para trocar.
    CotaSemTextoNoDesenho,
    /// Trocar o texto no desenho da cota mudaria também o de outra entidade que usa o mesmo bloco,
    /// e o programa não sabe refazer este tipo de cota.
    BlocoDivididoSemRedesenho,
    /// O texto da cota já está no lugar padrão.
    TextoJaNoLugarPadrao,
    /// O programa não redesenha este tipo de cota: o texto não volta ao lugar padrão.
    TipoDeCotaNaoRedesenhado,
    /// As janelas da folha não se apagam.
    JanelasNaoSeApagam,
    /// A camada `0` não se apaga nem se renomeia.
    CamadaZero,
    /// A camada `Defpoints` é do programa (as cotas a recriam): não se apaga nem se renomeia, e
    /// o nome `Defpoints` não serve para outra camada.
    CamadaReservada,
    /// A camada não existe.
    CamadaInexistente { nome: String },
    /// A camada atual não se apaga nem se congela.
    CamadaAtual { nome: String },
    /// A camada tem entidades.
    CamadaEmUso { nome: String, entidades: usize },
    /// A camada congelada não pode ser a atual.
    CamadaCongelada { nome: String },
    /// Nome de camada vazio ou com caractere que o DXF não aceita.
    NomeDeCamadaInvalido,
    /// Já existe outra camada com esse nome (sem diferença de maiúsculas).
    NomeDeCamadaJaExiste { nome: String },
    /// A escala global dos tipos de linha tem de ser finita e maior que zero.
    EscalaInvalida,
    /// A entidade está numa camada travada: a camada travada não se seleciona **nem se altera**
    /// (mover, apagar, mudar o texto). `nome` é a camada da entidade.
    CamadaTravada { nome: String },
    /// A entidade é o contorno de recorte de uma janela travada ([`modelo::Janela::travada`]): a
    /// janela travada não muda de lugar, de tamanho, de vista nem de enquadramento, e o contorno
    /// faz parte dele.
    JanelaTravada,
    /// Um comando de desenho ou edição (`cad2d::comandos`) recusou o pedido: o motivo.
    Comando(crate::comandos::MotivoDeComando),
}

impl fmt::Display for Recusa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Recusa::NadaSelecionado => f.write_str("Nada selecionado."),
            Recusa::MuitasSelecionadas { quantidade, limite } => write!(
                f,
                "Há {quantidade} entidades selecionadas: acima de {limite} o programa não \
                 mostra alças (como o GRIPOBJLIMIT do AutoCAD)."
            ),
            Recusa::VariasSelecionadas { quantidade } => write!(
                f,
                "Há {quantidade} entidades selecionadas: selecione só uma cota para mudar o texto."
            ),
            Recusa::NaoECota => {
                f.write_str("A seleção não é uma cota (o texto só se muda em cota).")
            }
            Recusa::EntidadeForaDoDocumento => {
                f.write_str("Esta entidade não está no modelo nem numa folha; não se edita.")
            }
            Recusa::AlcaInexistente { .. } => f.write_str("Alça inexistente."),
            Recusa::AlcaDesatualizada => f.write_str(
                "Esta alça não é uma alça da entidade como ela está agora (a entidade mudou \
                 depois de a alça ser lida): leia as alças de novo.",
            ),
            Recusa::CotaSemAlcas => f.write_str(
                "Esta cota (raio, diâmetro, angular ou ordenada) não tem alças: o programa \
                 ainda não sabe redesenhar este tipo. Só o texto pode ser mudado.",
            ),
            Recusa::EntidadeSemAlcas => {
                f.write_str("Esta entidade não tem alças nesta versão (só se seleciona e apaga).")
            }
            Recusa::NumeroNaoFinito => {
                f.write_str("Número que não é finito (NaN ou infinito): nada mudou.")
            }
            Recusa::NadaMudou => f.write_str("Nada mudou."),
            Recusa::AlcaNaoServe => f.write_str("Esta alça não serve para esta entidade."),
            Recusa::RaioZero => f.write_str("O raio não pode ser zero."),
            Recusa::PontasDoArcoCoincidem => f.write_str("As pontas do arco não podem coincidir."),
            Recusa::ArcoPorPontosAlinhados => {
                f.write_str("O arco não pode passar por pontos alinhados.")
            }
            Recusa::CotaNaoRedesenhada => {
                f.write_str("A cota não pôde ser redesenhada; nada mudou.")
            }
            Recusa::CotaLigadaNaoRedesenhada { .. } => {
                f.write_str("Uma cota ligada não pôde ser redesenhada; nada mudou.")
            }
            Recusa::CotaSemTextoNoDesenho => {
                f.write_str("A cota não tem texto no desenho para trocar.")
            }
            Recusa::BlocoDivididoSemRedesenho => f.write_str(
                "Esta cota divide o desenho com outro objeto; trocar o texto mudaria os dois. \
                 Nada mudou.",
            ),
            Recusa::TextoJaNoLugarPadrao => f.write_str("O texto já está no lugar padrão."),
            Recusa::TipoDeCotaNaoRedesenhado => f.write_str(
                "O programa não redesenha este tipo de cota; o texto não pode voltar ao lugar \
                 padrão.",
            ),
            Recusa::JanelasNaoSeApagam => {
                f.write_str("A janela da folha não se apaga nesta versão.")
            }
            Recusa::CamadaZero => f.write_str("A camada 0 não pode ser apagada nem renomeada."),
            Recusa::CamadaReservada => f.write_str(
                "A camada Defpoints é do programa (as cotas a recriam): não pode ser apagada \
                 nem renomeada, e o nome Defpoints não serve para outra camada.",
            ),
            Recusa::CamadaInexistente { nome } => write!(f, "A camada {nome} não existe."),
            Recusa::CamadaAtual { nome } => write!(
                f,
                "A camada {nome} é a atual: não pode ser apagada nem congelada. Escolha outra \
                 camada atual antes."
            ),
            Recusa::CamadaEmUso { nome, entidades } => write!(
                f,
                "A camada {nome} tem {entidades} entidade(s): mova-as para outra camada antes \
                 de apagá-la."
            ),
            Recusa::CamadaCongelada { nome } => {
                write!(f, "A camada {nome} está congelada: não pode ser a atual.")
            }
            Recusa::NomeDeCamadaInvalido => f.write_str(
                "Nome de camada inválido: não pode ser vazio nem ter < > / \\ \" : ; ? * | = ou `.",
            ),
            Recusa::NomeDeCamadaJaExiste { nome } => {
                write!(f, "Já existe outra camada chamada {nome}.")
            }
            Recusa::EscalaInvalida => f.write_str(
                "A escala dos tipos de linha tem de ser um número finito maior que zero.",
            ),
            Recusa::CamadaTravada { nome } => write!(
                f,
                "A entidade está na camada {nome}, que está travada: a camada travada não se \
                 altera. Destrave a camada antes."
            ),
            Recusa::JanelaTravada => f.write_str(
                "A entidade é o contorno de uma janela travada: a janela travada não se altera. \
                 Destrave a janela antes.",
            ),
            Recusa::Comando(m) => write!(f, "{m}"),
        }
    }
}

/// O resultado de uma edição.
///
/// - `mudou`: o documento mudou. Com `mudou == false` ele está **exatamente** como estava.
/// - `recusa`: o motivo, quando a edição foi recusada (`mudou == false` e a causa não é só "nada a
///   fazer"); `Some(Recusa::NadaMudou)` quando a alça foi solta onde estava.
/// - `avisos`: o que a edição fez mas merece atenção (medida da cota ficou zero, cota que ganhou
///   bloco próprio, janela da folha que não se apaga, seta que virou a cheia).
/// - `ids_afetados`: as entidades que mudaram (ou foram apagadas).
/// - `cotas_a_redesenhar`: as cotas que a edição marcou como desatualizadas. Quando a função
///   volta, os ganchos já as refizeram (`cotas_refeitas`); uma que não pôde ser refeita faz a edição
///   inteira ser recusada ([`Recusa::CotaNaoRedesenhada`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultadoEdicao {
    pub mudou: bool,
    pub recusa: Option<Recusa>,
    pub avisos: Vec<String>,
    pub ids_afetados: Vec<Id<Entidade2D>>,
    pub cotas_a_redesenhar: Vec<Id<Entidade2D>>,
    pub cotas_refeitas: usize,
}

impl ResultadoEdicao {
    /// A edição foi feita.
    pub(crate) fn feito() -> Self {
        ResultadoEdicao {
            mudou: true,
            ..Self::default()
        }
    }

    /// A edição foi recusada: o documento não mudou.
    pub(crate) fn recusado(motivo: Recusa) -> Self {
        ResultadoEdicao {
            mudou: false,
            recusa: Some(motivo),
            ..Self::default()
        }
    }

    /// Acrescenta um aviso (sem repetir).
    pub(crate) fn avisar(&mut self, texto: impl Into<String>) {
        let texto = texto.into();
        if !self.avisos.contains(&texto) {
            self.avisos.push(texto);
        }
    }

    /// O texto para mostrar ao usuário: o motivo da recusa e, depois, os avisos.
    pub fn mensagem(&self) -> String {
        let mut partes: Vec<String> = Vec::new();
        if let Some(r) = &self.recusa {
            partes.push(r.to_string());
        }
        partes.extend(self.avisos.iter().cloned());
        partes.join(" ")
    }

    /// O resultado foi recusado por esse motivo?
    pub fn recusado_por(&self, motivo: &Recusa) -> bool {
        self.recusa.as_ref() == Some(motivo)
    }
}
