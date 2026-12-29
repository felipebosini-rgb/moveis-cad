//! A lógica **completa** da tela "Planta" do CAD 2D, sem janela e sem GPU (etapa 5C).
//!
//! A tela desenha o que [`Planta::quadro`] devolve e repassa o mouse, o teclado e o texto da linha
//! de comando; tudo o que decide fica aqui, e é testável sem tela.
//!
//! # As partes
//!
//! | Módulo | O quê |
//! |---|---|
//! | [`visao`] | centro, zoom (unidades do desenho por pixel), ajustar à janela, zoom no cursor, deslocar, tela ↔ desenho com o eixo Y para cima |
//! | [`vista`] | o seletor: desenho livre **ou** vista gerada (planta, elevação, corte, detalhe), com cache |
//! | [`desenho2d`] | do [`Quadro`] às primitivas do renderizador 2D do `vista3d` (cores no papel, espessura em pixels, camadas estáticas por geração e dinâmicas por quadro) |
//! | [`seletor`] | as opções do seletor de vista (desenho livre, planta, elevações, corte, detalhe) e os valores padrão de cada uma |
//! | [`quadro`] | o que se desenha, por valor: as primitivas do `cad2d::exibicao` e as camadas de retorno visual |
//! | [`verbos`] | a tabela de apelidos (AutoCAD, português, inglês) e a análise da linha digitada |
//! | [`linha`] | a linha de comando como dados: mensagens, histórico, números, opções |
//! | [`maquina`] | a máquina de estados de cada comando (pura, dirigida por eventos) |
//! | [`modos`] | ortogonal, polar, captura, grade, salto, entrada dinâmica, mira, teclas |
//! | [`ferramentas`] | os botões ([`Ferramenta2D`]) |
//! | [`mundo`] | o projeto e o histórico emprestados, e a execução de um lote em **um passo** |
//!
//! # Fluxo
//!
//! 1. O mouse chega em pixels ([`Planta::mover_mouse`], [`Planta::botao_baixo`],
//!    [`Planta::botao_cima`], [`Planta::roda`]); o teclado em [`TeclaDeComando`]
//!    ([`Planta::tecla`]); o texto da linha de comando em [`Planta::linha_enter`]; os botões em
//!    [`Planta::acionar`]. **O botão e a linha de comando passam pelo mesmo caminho.**
//! 2. A planta traduz o que chegou num [`maquina::Evento`] conforme o pedido de agora (um ponto
//!    capturado, um objeto, a seleção, um número, um texto, uma opção, Enter, Esc) e o entrega à
//!    [`maquina::Maquina`] do comando.
//! 3. A máquina responde com o próximo pedido ou com [`maquina::Acao`]s; a planta as executa:
//!    **uma operação, um passo de desfazer** (ver [`mundo`]).
//!
//! # Decisões
//!
//! - **Vista gerada é de leitura** ([`vista`]): o desenho livre é editado por cima dela.
//! - **Unidade**: 1 unidade do desenho = 1 mm (`$INSUNITS` 4). As coordenadas digitadas valem em
//!   mm e convertem pela unidade do documento.
//! - **Seleção**: como o AutoCAD com `PICKADD = 2`: clicar soma; Shift tira; clicar no vazio
//!   limpa; arrastar para a direita é janela, para a esquerda é cruzamento; Esc limpa.
//! - **Botão direito** com comando ativo é Enter. Sem comando, a tela mostra o menu dela.
//! - **Arrastar uma alça** aplica **uma vez**, ao soltar (um passo de desfazer); a prévia durante
//!   o arrasto é o esboço do `cad2d`, que não toca no documento. Não é preciso grupo do histórico.

pub mod alvo;
pub mod comanda;
pub mod desenho2d;
pub mod ferramentas;
pub mod instalacoes;
pub mod ligar;
pub mod linha;
pub mod maquina;
pub mod modos;
pub mod mundo;
pub mod ponto_tecnico;
pub mod quadro;
pub mod seletor;
pub mod verbos;
pub mod visao;
pub mod vista;

mod alcas;
mod comandos;
pub(crate) mod construcao;
mod curva_do_eletroduto;
mod entrada;
mod moveis_da_parede;
mod mover_movel;
mod mover_ponto;
pub(crate) mod objeto_do_modelo;
mod selecionar;

use cad2d::comandos::MemoriaDosComandos;
use cad2d::selecao::Selecao;
use cad2d::vistas::Escopo;
use modelo::{Ambiente, ApoioDoPonto, Desenho2D, Entidade2D, Id, Nivel, Ponto, Ponto2D};

pub use alvo::AlvoDaEdicao;
pub use ferramentas::Ferramenta2D;
pub use instalacoes::InstalacoesNaPlanta;
pub use linha::{Linha, LinhaDeComando, TipoDeLinha};
pub use maquina::{ParametrosDaAbertura, ParametrosDeConstrucao, ParametrosDoPonto};
pub use modos::{EntradaDinamica, MIRA_MAXIMA, MIRA_PADRAO, Modos, TeclaDeComando};
pub use mundo::{
    Aplicado, DestinoDoLote, Executado, Mundo, Sentido, TopoDaSessao, executar_lote,
    executar_lote_em,
};
pub use quadro::{AlcaVisivel, CaixaDeSelecao, GradeVisivel, MarcadorDeCaptura, Quadro};
pub use seletor::OpcaoDeVista;
pub use verbos::{Analise, ModoAlternavel, Verbo, analisar};
pub use visao::{PontoDaTela, Visao};
pub use vista::{Cardinal, QueMostrar, olhar_da_elevacao};

use crate::mouse::EsquemaMouse;
use maquina::Maquina;
use selecionar::Pendente;
use visao::VistasAnteriores;
use vista::{ChaveGerada, ChaveLivre, DesenhoEmCache, VistaGeradaPronta};

/// Uma opção do pedido de agora (a palavra entre colchetes), para a tela mostrar como botão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpcaoDoPedido {
    /// O rótulo como o pedido o mostra (`Desfazer`, `cOnverter`).
    pub rotulo: &'static str,
    /// A letra maiúscula do rótulo: o que se digita para escolher a opção.
    pub atalho: char,
}

/// Um botão do mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotaoDoMouse {
    Esquerdo,
    Meio,
    Direito,
}

/// O que o botão esquerdo apertado está fazendo.
#[derive(Clone, Debug)]
enum Gesto {
    Nenhum,
    /// Apertado, ainda sem saber se é clique ou arrasto.
    Esquerdo {
        inicio_px: PontoDaTela,
        inicio: Ponto2D,
        mods: crate::mouse::Modificadores,
        arrastou: bool,
    },
    /// Arrastando uma alça.
    Alca {
        alca: cad2d::edicao::AlcaDeEntidade,
        destino: Ponto2D,
    },
    /// Apertado sobre o ponto de instalação selecionado: vira arrasto (ou clique, se não andar).
    /// `atual` é o cursor com o ORTO; `escopo` é a vista em que o arrasto começou.
    PontoDoModelo {
        ponto: Id<Ponto>,
        /// O apoio do ponto quando o arrasto começou: se ele mudou no meio, soltar não move.
        apoio: ApoioDoPonto,
        inicio_px: PontoDaTela,
        inicio: Ponto2D,
        atual: Ponto2D,
        arrastou: bool,
        escopo: Escopo,
    },
    /// Apertado sobre o meio do arco do eletroduto selecionado: vira arrasto da flecha (E6a).
    /// `valor` é o eletroduto como estava; `a` e `b` os pontos em planta.
    MeioDoEletroduto {
        eletroduto: Id<modelo::Eletroduto>,
        valor: modelo::Eletroduto,
        a: modelo::PontoPlanta,
        b: modelo::PontoPlanta,
        inicio_px: PontoDaTela,
        /// O ponto do desenho apertado: a curva mede a partir dele (o zoom não o move).
        inicio: Ponto2D,
        atual: Ponto2D,
        arrastou: bool,
        escopo: Escopo,
    },
}

/// O quanto o mouse precisa andar, em pixels, para o clique virar arrasto.
pub const LIMIAR_DE_ARRASTO_PX: f64 = 4.0;

/// A tela Planta: estado e lógica, sem janela.
pub struct Planta {
    visao: Visao,
    vistas: VistasAnteriores,
    modos: Modos,
    dinamica: EntradaDinamica,
    linha: LinhaDeComando,
    selecao: Selecao,
    /// A seleção que o último comando usou (a palavra `P` do "Selecione objetos").
    anterior: Vec<Id<Entidade2D>>,
    /// O que o último comando criou ou alterou (a palavra `L`).
    ultimo_criado: Vec<Id<Entidade2D>>,
    memoria: MemoriaDosComandos,
    construcao: ParametrosDeConstrucao,
    esquema: EsquemaMouse,
    que_mostrar: QueMostrar,
    desenho_escolhido: Option<Id<Desenho2D>>,
    ambiente: Option<Id<Ambiente>>,
    maquina: Option<Maquina>,
    pendente: Pendente,
    consumiu_selecao: bool,
    ultimo_verbo: Option<Verbo>,
    ultimo_ponto: Option<Ponto2D>,
    /// Se o último ponto do comando veio digitado (`@`, coordenada ou distância), e não do mouse. O
    /// `Enter` no segundo ponto mantém o modo do primeiro. Um móvel movido por ponto digitado não
    /// cola na parede (`mover_movel`).
    ponto_digitado: bool,
    cursor: Option<Ponto2D>,
    cursor_px: Option<PontoDaTela>,
    gesto: Gesto,
    botoes: crate::mouse::Botoes,
    ultimo_px_do_pan: Option<PontoDaTela>,
    marcador: Option<MarcadorDeCaptura>,
    /// O ponto sob o cursor depois da captura, do ortogonal e do polar (o que um clique marcaria).
    ponto_corrente: Option<Ponto2D>,
    destaque: Option<Id<Entidade2D>>,
    /// Sobe a cada mudança que a própria planta fez no projeto (invalida os caches).
    mudancas: u64,
    cache_livre: Option<(ChaveLivre, DesenhoEmCache)>,
    /// Quantas vezes o cache do desenho livre foi refeito (medida e teste).
    reconstrucoes_do_cache: u64,
    /// Quantas vezes a vista gerada foi refeita (ver [`Planta::reconstrucoes_da_vista_gerada`]).
    reconstrucoes_da_vista_gerada: u64,
    cache_gerada: Option<(ChaveGerada, VistaGeradaPronta)>,
    /// O desenho de referência do projeto (DWG e terreno), com a versão do projeto em que foi montado.
    cache_referencia: Option<(
        (u64, cad2d::vistas::Escopo),
        std::sync::Arc<cad2d::exibicao::Exibicao>,
    )>,
    /// Mostra o desenho de referência por trás da vista gerada (comando `REF`).
    mostrar_referencias: bool,
    erro_da_vista: Option<String>,
    /// Onde os comandos caem (o desenho livre, o papel de uma prancha ou uma vista).
    alvo: AlvoDaEdicao,
    /// A caixa que `ZOOM E` enquadra no lugar do conteúdo (a folha, na prancha).
    area_de_enquadramento: Option<(Ponto2D, Ponto2D)>,
    /// O nível que a tela mostrava e que um desfazer tirou, com o escopo para onde a planta foi.
    /// Um refazer que traz o nível de volta devolve a planta a ele (emenda B do `ambientes`).
    niveis_que_sumiram: Vec<(Id<Nivel>, cad2d::vistas::Escopo)>,
    /// O que a aba mostra dos pontos de instalação (estado da tela, não é gravado).
    instalacoes: InstalacoesNaPlanta,
    /// A comanda em curso (E5b): existe só com o comando Comanda ativo.
    comanda: Option<comanda::ComandaEmCurso>,
    /// O Ligar em curso (E6b): existe só com o comando Ligar ativo.
    ligar: Option<ligar::LigarEmCurso>,
}

impl Default for Planta {
    fn default() -> Self {
        Self::nova()
    }
}

impl Planta {
    /// Diz uma mensagem na linha de comando (a tela usa para avisar). Com um comando ativo, o pedido
    /// dele fica como está: a mensagem não o troca.
    pub fn dizer(&mut self, texto: &str) {
        self.linha.info(texto);
    }

    /// Diz uma mensagem de erro na linha de comando, como `dizer`.
    pub fn dizer_erro(&mut self, texto: &str) {
        self.linha.erro(texto);
    }

    pub fn nova() -> Self {
        let mut p = Planta {
            visao: Visao::default(),
            vistas: VistasAnteriores::default(),
            modos: Modos::default(),
            dinamica: EntradaDinamica::default(),
            linha: LinhaDeComando::default(),
            selecao: Selecao::nova(),
            anterior: Vec::new(),
            ultimo_criado: Vec::new(),
            memoria: MemoriaDosComandos::default(),
            construcao: ParametrosDeConstrucao::default(),
            esquema: EsquemaMouse::AutoCad,
            que_mostrar: QueMostrar::Desenho,
            desenho_escolhido: None,
            ambiente: None,
            maquina: None,
            pendente: Pendente::default(),
            consumiu_selecao: false,
            ultimo_verbo: None,
            ultimo_ponto: None,
            ponto_digitado: false,
            cursor: None,
            cursor_px: None,
            gesto: Gesto::Nenhum,
            botoes: crate::mouse::Botoes::NENHUM,
            ultimo_px_do_pan: None,
            marcador: None,
            ponto_corrente: None,
            destaque: None,
            mudancas: 0,
            cache_livre: None,
            reconstrucoes_do_cache: 0,
            reconstrucoes_da_vista_gerada: 0,
            cache_gerada: None,
            cache_referencia: None,
            mostrar_referencias: true,
            erro_da_vista: None,
            alvo: AlvoDaEdicao::Livre,
            area_de_enquadramento: None,
            instalacoes: InstalacoesNaPlanta::default(),
            comanda: None,
            ligar: None,
            niveis_que_sumiram: Vec::new(),
        };
        p.dizer_onde_esta("Planta");
        p
    }

    /// A linha de comando diz onde os comandos caem: `onde: digite um comando (...)`. A aba
    /// Prancha usa "Prancha" (o papel) e "Vista «nome»" (dentro de uma janela).
    pub fn dizer_onde_esta(&mut self, onde: &str) {
        self.linha.info(format!(
            "{onde}: digite um comando (L, C, PL, REC, M, CO, E...) ou use a barra."
        ));
    }

    /// Como [`dizer_onde_esta`](Self::dizer_onde_esta), apagando antes as mensagens que já havia
    /// (para quem acaba de criar a planta e não quer a frase da aba Planta).
    pub fn recomecar_dizendo_onde_esta(&mut self, onde: &str) {
        self.linha.limpar_mensagens();
        self.dizer_onde_esta(onde);
    }

    // ------------------------------------------------------------------ leitura

    pub fn visao(&self) -> &Visao {
        &self.visao
    }

    pub fn visao_mut(&mut self) -> &mut Visao {
        &mut self.visao
    }

    pub fn modos(&self) -> &Modos {
        &self.modos
    }

    pub fn modos_mut(&mut self) -> &mut Modos {
        &mut self.modos
    }

    pub fn dinamica(&self) -> &EntradaDinamica {
        &self.dinamica
    }

    pub fn linha_de_comando(&self) -> &LinhaDeComando {
        &self.linha
    }

    /// O pedido de agora (`Comando:`, `Próximo ponto ou [Desfazer]:`).
    pub fn prompt(&self) -> &str {
        self.linha.prompt()
    }

    pub fn selecao(&self) -> &Selecao {
        &self.selecao
    }

    pub fn memoria(&self) -> &MemoriaDosComandos {
        &self.memoria
    }

    pub fn construcao(&self) -> &ParametrosDeConstrucao {
        &self.construcao
    }

    pub fn construcao_mut(&mut self) -> &mut ParametrosDeConstrucao {
        &mut self.construcao
    }

    /// Há um comando em andamento?
    pub fn comando_ativo(&self) -> Option<Verbo> {
        self.maquina.as_ref().map(Maquina::verbo)
    }

    pub fn ultimo_comando(&self) -> Option<Verbo> {
        self.ultimo_verbo
    }

    pub fn esquema_do_mouse(&self) -> EsquemaMouse {
        self.esquema
    }

    /// O esquema de mouse que a pessoa escolheu na primeira abertura vale também na planta.
    pub fn definir_esquema_do_mouse(&mut self, esquema: EsquemaMouse) {
        self.esquema = esquema;
    }

    pub fn cursor(&self) -> Option<Ponto2D> {
        self.cursor
    }

    /// O ambiente onde as paredes novas entram. Não escolhido (`None`): o da planta na tela ou, se
    /// não há, um novo criado com a parede. No desenho livre vale o primeiro do projeto, e só nasce
    /// um se não houver nenhum (emenda C).
    pub fn ambiente_de_construcao(&self) -> Option<Id<Ambiente>> {
        self.ambiente
    }

    pub fn definir_ambiente_de_construcao(&mut self, ambiente: Option<Id<Ambiente>>) {
        self.ambiente = ambiente;
    }

    /// Avisa que a planta tem de mostrar de novo (depois de mudar o projeto por fora dela).
    pub fn modelo_mudou(&mut self) {
        self.mudancas += 1;
    }

    /// Há objetos selecionados no desenho livre?
    pub fn tem_selecao(&self) -> bool {
        !self.selecao.esta_vazia()
    }

    /// O botão está habilitado agora? (Precisa de seleção; modifica o desenho e o projeto está
    /// somente leitura; já há outro comando em andamento: os botões ficam acesos, porque o botão
    /// durante um comando o cancela e começa o dele, como no AutoCAD.)
    pub fn habilitada(&self, f: Ferramenta2D, so_leitura: bool) -> bool {
        if so_leitura && f.verbo().modifica() {
            return false;
        }
        if f.verbo().modifica() && self.recusa_de_edicao_fora_da_planta().is_some() {
            return false;
        }
        !(f.precisa_de_selecao() && self.selecao.esta_vazia() && self.maquina.is_none())
    }
}
