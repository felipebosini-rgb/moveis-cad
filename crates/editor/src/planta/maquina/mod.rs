//! A máquina de estados de cada comando: consome **eventos** (um ponto já capturado, um objeto
//! clicado, a seleção terminada, um número, um texto, uma opção, Enter, Esc) e produz o próximo
//! pedido ou as **ações** a executar (um lote de [`Comando`]s do `cad2d`, uma mudança da vista...).
//!
//! A máquina é **pura**: não lê o documento, não captura pontos e não grava nada. Quem faz isso é a
//! [`Planta`](super::Planta), que traduz o mouse e o teclado em [`Evento`]s conforme o
//! [`ModoDePedido`] do pedido de agora, e executa as [`Acao`]s.
//!
//! # Regras comuns
//!
//! - **Esc** cancela o comando inteiro e descarta o que ele ainda não gravou.
//! - **Comandos de acúmulo** (linha, polilinha, cópia múltipla, parede) só gravam ao terminar
//!   (Enter, Espaço ou a opção de fechar): um comando, **um passo de desfazer**. O que ainda não foi
//!   gravado aparece no rastro ([`Maquina::previa`]).
//! - **Comandos de passos independentes** (aparar, estender, deslocar, concordar, chanfrar,
//!   alongar) gravam cada operação na hora, **um passo de desfazer por operação** (a especificação,
//!   seção 8: "cada aparo é um passo de desfazer"); a opção `Desfazer` desfaz o último passo do
//!   próprio comando.
//! - **Enter** num pedido com valor atual `< >` aceita o valor.
//! - As opções valem pela letra maiúscula do rótulo, pelo rótulo inteiro ou pelo sinônimo do AutoCAD
//!   em inglês (`U`, `C`, `E`, `W`, `P`...), em [`escolher_opcao`](super::linha::escolher_opcao).

mod construcao;
mod desenho;
mod edicao;
mod vista;

use cad2d::comandos::desenho::PadraoDeHachura;
use cad2d::comandos::deslocar::OpcoesDeDeslocar;
use cad2d::comandos::quebrar::ModoDeAlongar;
use cad2d::comandos::{
    Comando, MemoriaDosComandos, ModoDeAparar, NomeDoComando, Pedido, TipoDePedido, numero_em_texto,
};
use modelo::{Entidade2D, Id, Ponto2D};

use crate::planta::ponto_tecnico::tipo_pela_sigla;

pub use construcao::{
    MudancaDeParametro, ParametrosDaAbertura, ParametrosDeConstrucao, ParametrosDoPonto,
    PedidoDeAbertura, PedidoDeParede, limites,
};

use super::modos::polar;
use super::verbos::Verbo;

/// Um segmento do rastro (a prévia do comando em andamento), em unidades do desenho.
pub type Segmento = (Ponto2D, Ponto2D);

/// O que aconteceu, já traduzido pela [`Planta`](super::Planta).
#[derive(Clone, Debug, PartialEq)]
pub enum Evento {
    /// Um ponto marcado (clique com a captura, ou coordenada digitada). `entidade` é a de onde a
    /// captura veio (a cota ligada a ponto de entidade usa).
    Ponto {
        ponto: Ponto2D,
        entidade: Option<Id<Entidade2D>>,
        /// O objeto do projeto capturado (parede, abertura, móvel), se a cota deve segui-lo.
        objeto: Option<modelo::LigacaoObjeto>,
    },
    /// Um objeto clicado, quando o pedido espera um só (`ModoDePedido::Objeto`).
    Objeto {
        id: Id<Entidade2D>,
        ponto: Ponto2D,
        shift: bool,
    },
    /// A seleção terminou (Enter no "Selecione objetos", ou a seleção prévia já feita). `janela`
    /// são os cantos da última janela de cruzamento, para o `STRETCH`.
    Selecionados {
        ids: Vec<Id<Entidade2D>>,
        janela: Option<(Ponto2D, Ponto2D)>,
    },
    /// Um número digitado.
    Numero(f64),
    /// Um texto digitado.
    Texto(String),
    /// Uma opção do pedido, pelo índice.
    Opcao(usize),
    /// Enter ou Espaço sem texto: termina ou aceita o valor atual.
    Enter,
    /// Esc.
    Esc,
}

/// O que o pedido de agora espera. Diz à [`Planta`](super::Planta) como ler o mouse e o teclado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModoDePedido {
    /// Um ponto (clique com captura, coordenada, distância direta). `base` é o último ponto
    /// marcado: o ortogonal, o polar, a perpendicular e a entrada dinâmica partem dele.
    Ponto { base: Option<Ponto2D> },
    /// Uma distância (número, ou um ponto: a distância dele a `base`).
    Distancia { base: Option<Ponto2D> },
    /// Um ângulo em graus (número, ou um ponto: o ângulo de `base` até ele).
    Angulo { base: Option<Ponto2D> },
    /// Um número (ou uma opção).
    Numero,
    /// Um texto livre.
    Texto,
    /// "Selecione objetos": clique, janela, cruzamento e as palavras `W C ALL L P R A U`.
    Objetos,
    /// Um objeto só, pelo clique.
    Objeto,
    /// Só as opções.
    Opcao,
}

/// O pedido de agora: o texto (com as opções e o valor atual) e o modo.
#[derive(Clone, Debug, PartialEq)]
pub struct Pergunta {
    pub pedido: Pedido,
    pub modo: ModoDePedido,
}

impl Pergunta {
    fn nova(pedido: Pedido, modo: ModoDePedido) -> Self {
        Pergunta { pedido, modo }
    }

    /// A linha como o usuário a vê: `Próximo ponto ou [Desfazer]:`.
    pub fn texto(&self) -> String {
        self.pedido.formatar()
    }
}

/// Como a vista muda num `ZOOM`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PedidoDeZoom {
    /// `E` e `A` (Extensão e Tudo): enquadra tudo o que se vê.
    Extensao,
    /// `W`: a janela dos dois cantos.
    Janela(Ponto2D, Ponto2D),
    /// `P`: a vista anterior.
    Anterior,
    /// `O`: a seleção.
    Objeto,
    /// `2`, `2x`, `0,5`: multiplica o zoom.
    Fator(f64),
}

/// O que lembrar na memória dos comandos (opções que mudam um valor sem executar nada).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MudancaDeMemoria {
    RaioDaConcordancia(f64),
    AparaNaConcordancia(bool),
    DistanciasDoChanfro(f64, f64),
}

/// O que a máquina pede à planta.
#[derive(Clone, Debug)]
pub enum Acao {
    /// Roda os comandos do `cad2d` numa transação só (um passo de desfazer).
    Executar {
        nome: &'static str,
        comandos: Vec<Comando>,
    },
    Memoria(MudancaDeMemoria),
    /// Desfaz o último passo gravado por este comando.
    DesfazerPasso,
    Zoom(PedidoDeZoom),
    /// Leva o ponto `de` ao ponto `para` (o `PAN` de dois pontos).
    DeslocarVista(Ponto2D, Ponto2D),
    /// Deixa esta seleção pronta (o `SELECT`).
    DefinirSelecao(Vec<Id<Entidade2D>>),
    Parametro(MudancaDeParametro),
    Parede(PedidoDeParede),
    Abertura(PedidoDeAbertura),
    /// Põe um ponto de instalação (o tipo e a altura vêm de `ParametrosDeConstrucao::ponto`).
    PontoDeInstalacao(Ponto2D),
    /// Um clique no comando Comanda: a `Planta` acha a luz sob o ponto e liga à tecla (E5b).
    Comanda(Ponto2D),
    /// A tecla digitada na opção `Tecla` da Comanda: a letra, ou `N`/`NOVA` (tecla nova).
    TeclaDaComanda(String),
    /// Um clique no comando Ligar: a `Planta` guarda o primeiro ponto ou cria o eletroduto (E6b).
    Ligar(Ponto2D),
}

/// Como o comando termina.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fim {
    /// Continua pedindo.
    Continua,
    /// Terminou (com ou sem ações).
    Terminou,
    /// Foi cancelado (Esc): nada do que estava pendente vale.
    Cancelou,
}

/// A resposta de um evento.
#[derive(Clone, Debug)]
pub struct Saida {
    pub acoes: Vec<Acao>,
    /// Mensagens para a linha de comando (avisos e recusas da entrada).
    pub avisos: Vec<String>,
    pub fim: Fim,
}

impl Saida {
    fn continua() -> Self {
        Saida {
            acoes: Vec::new(),
            avisos: Vec::new(),
            fim: Fim::Continua,
        }
    }

    fn aviso(texto: impl Into<String>) -> Self {
        Saida {
            avisos: vec![texto.into()],
            ..Self::continua()
        }
    }

    fn cancelar() -> Self {
        Saida {
            fim: Fim::Cancelou,
            ..Self::continua()
        }
    }

    fn terminar() -> Self {
        Saida {
            fim: Fim::Terminou,
            ..Self::continua()
        }
    }

    fn terminar_com(acao: Acao) -> Self {
        Saida {
            acoes: vec![acao],
            ..Self::terminar()
        }
    }

    fn com(acao: Acao) -> Self {
        Saida {
            acoes: vec![acao],
            ..Self::continua()
        }
    }
}

/// O que a máquina sabe de fora dela.
#[derive(Clone, Copy, Debug)]
pub struct ContextoDaMaquina<'a> {
    pub memoria: &'a MemoriaDosComandos,
    /// O último ponto marcado em qualquer comando (`LASTPOINT`): `@` parte dele.
    pub ultimo_ponto: Option<Ponto2D>,
    /// O estilo de cota do desenho.
    pub estilo_de_cota: &'a str,
    pub construcao: &'a ParametrosDeConstrucao,
    /// O denominador da vista em que se desenha (1 fora de vista): a escala padrão da hachura
    /// o acompanha, para o padrão sair como no papel (O5 do 6A).
    pub escala_da_vista: u32,
    /// A comanda em curso (só o verbo Comanda lê): a tecla que vale aparece no pedido (E5b).
    pub comanda: Option<&'a crate::planta::comanda::ComandaEmCurso>,
    /// O Ligar em curso (só o verbo Ligar lê): o primeiro ponto escolhido muda o pedido (E6b).
    pub ligar: Option<&'a crate::planta::ligar::LigarEmCurso>,
}

/// Uma pergunta menor feita por uma opção (`Raio`, `Diâmetro`, `Camada`...).
#[derive(Clone, Debug)]
struct Sub {
    pergunta: Pergunta,
    destino: Destino,
}

/// O que fazer com a resposta de uma [`Sub`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destino {
    /// A tecla digitada na opção `Tecla` da Comanda (E5b).
    TeclaDaComanda,
    DiametroDoCirculo,
    RaioDoRetangulo,
    ComprimentoDoRetangulo,
    LarguraDoRetangulo,
    DeslocamentoDoMover,
    AnguloDeReferencia,
    NovoAngulo,
    ComprimentoDeReferencia,
    NovoComprimento,
    RaioDaConcordancia,
    ApararNaConcordancia,
    PrimeiraDistanciaDoChanfro,
    SegundaDistanciaDoChanfro,
    ApagarNoDeslocamento,
    CamadaNoDeslocamento,
    NomeDoPadrao,
    AnguloDaHachura,
    EscalaDaHachura,
    RotacaoDaCota,
    ValorDoAlongamento,
    JanelaDoZoom,
    ParametroDeConstrucao(MudancaDeParametroPendente),
}

use construcao::MudancaDeParametroPendente;

/// As escolhas de um comando que muda de modo no meio do caminho.
#[derive(Clone, Copy, Debug, Default)]
struct Marcas {
    /// Girar e escalar: faz uma cópia.
    copia: bool,
    /// Polilinha: o próximo segmento é um arco.
    arco: bool,
    /// Deslocar: passando por um ponto.
    passando: bool,
    /// Deslocar: modo múltiplo.
    multiplo: bool,
    /// Copiar: modo de uma cópia só.
    unico: bool,
    /// Aparar e estender: as arestas valem estendidas.
    estendida: bool,
    /// Aparar e estender: modo rápido (todo objeto visível corta).
    rapido: bool,
    /// Deslocar: apaga a origem.
    apagar_origem: bool,
    /// Deslocar: a cópia vai para a camada da origem.
    camada_da_origem: bool,
    /// Concordar e chanfrar: apara os objetos.
    aparar: bool,
    /// Copiar e mover: o segundo ponto é o deslocamento já medido.
    por_deslocamento: bool,
}

/// A máquina de estados de um comando em andamento.
#[derive(Clone, Debug)]
pub struct Maquina {
    verbo: Verbo,
    /// O passo em que o comando está (o sentido depende do verbo).
    etapa: usize,
    /// Qual variante do comando (círculo 3P, arco por centro...).
    variante: usize,
    ids: Vec<Id<Entidade2D>>,
    janela: Option<(Ponto2D, Ponto2D)>,
    pts: Vec<Ponto2D>,
    ents: Vec<Option<Id<Entidade2D>>>,
    /// O objeto do projeto de cada ponto, ao lado de `ents` (a cota ligada a objeto usa).
    objetos: Vec<Option<modelo::LigacaoObjeto>>,
    nums: Vec<f64>,
    texto: Option<String>,
    alvo: Option<(Id<Entidade2D>, Ponto2D)>,
    sub: Option<Sub>,
    marcas: Marcas,
    vertices: Vec<(Ponto2D, f64)>,
    tangente: Option<f64>,
    destinos: Vec<Ponto2D>,
    arestas: Vec<Id<Entidade2D>>,
    modo_alongar: Option<ModoDeAlongar>,
    padrao: PadraoDeHachura,
    nome_do_padrao: String,
    angulo_da_hachura: f64,
    escala_da_hachura: f64,
    rotacao_da_cota: Option<f64>,
    abertura: ParametrosDaAbertura,
    /// As identidades (`Historico::id_do_topo`) dos passos que o comando gravou (aparar,
    /// deslocar...), na ordem: a opção `Desfazer` só vale se o topo do histórico ainda é o último
    /// deles. Assim um desfazer de fora do comando (a barra, a vista 3D) nunca faz o `U` desfazer
    /// o que veio antes do comando.
    gravadas: Vec<u64>,
}

impl Maquina {
    /// A máquina de um verbo (os verbos que não são comando de várias etapas, como `ORTHO`, não
    /// passam por aqui).
    pub fn nova(verbo: Verbo, ctx: &ContextoDaMaquina<'_>) -> Self {
        let mut m = Maquina {
            verbo,
            etapa: 0,
            variante: 0,
            ids: Vec::new(),
            janela: None,
            pts: Vec::new(),
            ents: Vec::new(),
            objetos: Vec::new(),
            nums: Vec::new(),
            texto: None,
            alvo: None,
            sub: None,
            marcas: Marcas {
                aparar: ctx.memoria.aparar_na_concordancia,
                rapido: ctx.memoria.modo_aparar == ModoDeAparar::Rapido,
                apagar_origem: ctx.memoria.apagar_origem_deslocamento,
                camada_da_origem: ctx.memoria.camada_da_origem_no_deslocamento,
                ..Marcas::default()
            },
            vertices: Vec::new(),
            tangente: None,
            destinos: Vec::new(),
            arestas: Vec::new(),
            modo_alongar: None,
            padrao: PadraoDeHachura::Ansi31 { escala: 1.0 },
            nome_do_padrao: "ANSI31".to_owned(),
            angulo_da_hachura: 45.0,
            escala_da_hachura: 1.0,
            rotacao_da_cota: None,
            abertura: ctx.construcao.abertura,
            gravadas: Vec::new(),
        };
        m.preparar(ctx);
        m
    }

    pub fn verbo(&self) -> Verbo {
        self.verbo
    }

    /// A máquina espera a origem de uma cota linear ou alinhada (o 1º ou o 2º ponto), fora de um
    /// pedido auxiliar? Só então a captura liga a ponta da cota a um objeto do projeto.
    pub(super) fn espera_origem_de_cota(&self) -> bool {
        matches!(
            self.verbo,
            Verbo::Cad(NomeDoComando::CotaLinear | NomeDoComando::CotaAlinhada)
        ) && self.etapa <= 1
            && !self.em_sub()
    }

    /// Há uma pergunta menor em andamento (uma opção que pediu um valor)?
    pub fn em_sub(&self) -> bool {
        self.sub.is_some()
    }

    /// Quantas operações o comando já gravou.
    pub fn gravadas(&self) -> usize {
        self.gravadas.len()
    }

    /// Põe a lista do que o comando gravou de acordo com o topo de agora do histórico: passos que
    /// saíram do topo por um desfazer de fora são esquecidos (o que sobra é só o que ainda está
    /// no topo, numa ordem que o histórico confirma). Devolve se o topo é um passo do comando.
    pub fn alinhar_com_o_topo(&mut self, topo: Option<u64>) -> bool {
        let Some(topo) = topo else {
            self.gravadas.clear();
            return false;
        };
        match self.gravadas.iter().rposition(|&g| g == topo) {
            Some(i) => {
                self.gravadas.truncate(i + 1);
                true
            }
            None => {
                self.gravadas.clear();
                false
            }
        }
    }

    /// O comando pede seleção no primeiro pedido (a seleção prévia pode responder por ele).
    pub fn pede_selecao_primeiro(&self) -> bool {
        self.sub.is_none() && self.etapa == 0 && self.modo_atual_e_selecao_de_objetos()
    }

    fn modo_atual_e_selecao_de_objetos(&self) -> bool {
        matches!(
            self.pergunta_sem_contexto().map(|p| p.modo),
            Some(ModoDePedido::Objetos)
        )
    }

    fn pergunta_sem_contexto(&self) -> Option<Pergunta> {
        let mem = MemoriaDosComandos::default();
        let c = ParametrosDeConstrucao::default();
        let ctx = ContextoDaMaquina {
            memoria: &mem,
            ultimo_ponto: None,
            estilo_de_cota: "",
            construcao: &c,
            escala_da_vista: 1,
            comanda: None,
            ligar: None,
        };
        Some(self.pergunta(&ctx))
    }

    /// O verbo aceita a seleção prévia como resposta do primeiro pedido? (`STRETCH` não: precisa da
    /// janela de cruzamento.) Aparar e estender usam a seleção prévia como arestas.
    pub fn aceita_selecao_previa(&self) -> bool {
        self.pede_selecao_primeiro() && !matches!(self.verbo, Verbo::Cad(NomeDoComando::Esticar))
    }

    /// O último ponto marcado neste comando, ou o de fora dele.
    pub fn ultimo_ponto(&self, ctx: &ContextoDaMaquina<'_>) -> Option<Ponto2D> {
        self.pts.last().copied().or(ctx.ultimo_ponto)
    }

    /// O ponto de onde o ortogonal, o polar e a entrada dinâmica partem: o do pedido de agora.
    pub fn base(&self, ctx: &ContextoDaMaquina<'_>) -> Option<Ponto2D> {
        match self.pergunta(ctx).modo {
            ModoDePedido::Ponto { base }
            | ModoDePedido::Distancia { base }
            | ModoDePedido::Angulo { base } => base,
            _ => None,
        }
    }

    /// Se o último ponto de `pts` entra como base (comandos em que o ponto anterior é o centro,
    /// a base ou a ponta anterior).
    fn base_do_ultimo(&self) -> Option<Ponto2D> {
        self.pts.last().copied()
    }

    /// O pedido de agora.
    pub fn pergunta(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        if let Some(s) = &self.sub {
            return s.pergunta.clone();
        }
        match self.verbo {
            Verbo::Cad(n) => self.pergunta_cad(n, ctx),
            Verbo::Array => self.pergunta_array(ctx),
            Verbo::ParaFrente | Verbo::ParaTras => Pergunta::nova(
                Pedido::novo(TipoDePedido::Selecao, "Selecione objetos"),
                ModoDePedido::Objetos,
            ),
            Verbo::Zoom => self.pergunta_zoom(),
            Verbo::Pan => self.pergunta_pan(),
            Verbo::Selecionar => Pergunta::nova(
                Pedido::novo(TipoDePedido::Selecao, "Selecione objetos"),
                ModoDePedido::Objetos,
            ),
            Verbo::Parede => self.pergunta_parede(ctx),
            Verbo::Abertura => self.pergunta_abertura(ctx),
            Verbo::PontoDeInstalacao => self.pergunta_ponto(ctx),
            Verbo::Comanda => self.pergunta_comanda(ctx),
            Verbo::Ligar => self.pergunta_ligar(ctx),
            Verbo::SelecionarTudo
            | Verbo::Desfazer
            | Verbo::Refazer
            | Verbo::Alternar(_)
            | Verbo::Referencia
            | Verbo::NaoFeito(_) => Pergunta::nova(
                Pedido::novo(TipoDePedido::Opcao, "Comando"),
                ModoDePedido::Opcao,
            ),
        }
    }

    /// Prepara o estado inicial de alguns verbos.
    fn preparar(&mut self, ctx: &ContextoDaMaquina<'_>) {
        if matches!(self.verbo, Verbo::Cad(NomeDoComando::Alongar)) {
            self.modo_alongar = None;
        }
        self.escala_da_hachura = f64::from(ctx.escala_da_vista.max(1));
    }

    /// Um evento. Esc cancela sempre.
    pub fn avancar(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        if matches!(ev, Evento::Esc) {
            return Saida::cancelar();
        }
        if self.sub.is_some() {
            return self.responder_sub(ev, ctx);
        }
        match self.verbo {
            Verbo::Cad(n) => self.avancar_cad(n, ev, ctx),
            Verbo::Array => self.avancar_array(ev, ctx),
            Verbo::ParaFrente | Verbo::ParaTras => self.avancar_ordem_fixa(ev),
            Verbo::Zoom => self.avancar_zoom(ev, ctx),
            Verbo::Pan => self.avancar_pan(ev),
            Verbo::Selecionar => self.avancar_selecionar(ev),
            Verbo::Parede => self.avancar_parede(ev, ctx),
            Verbo::Abertura => self.avancar_abertura(ev, ctx),
            Verbo::PontoDeInstalacao => self.avancar_ponto(ev, ctx),
            Verbo::Comanda => self.avancar_comanda(ev, ctx),
            Verbo::Ligar => self.avancar_ligar(ev, ctx),
            Verbo::SelecionarTudo
            | Verbo::Desfazer
            | Verbo::Refazer
            | Verbo::Alternar(_)
            | Verbo::Referencia
            | Verbo::NaoFeito(_) => Saida::terminar(),
        }
    }

    /// O rastro: o que o comando vai fazer, até o cursor.
    pub fn previa(&self, cursor: Ponto2D) -> Vec<Segmento> {
        self.previa_cad(cursor)
    }

    // ------------------------------------------------------------------ sub-perguntas

    fn perguntar(&mut self, destino: Destino, pergunta: Pergunta) -> Saida {
        self.sub = Some(Sub { pergunta, destino });
        Saida::continua()
    }

    fn responder_sub(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        let Some(sub) = self.sub.take() else {
            return Saida::continua();
        };
        let tipo = sub.pergunta.pedido.tipo;
        // Enter aceita o valor atual, quando há um número nele; senão volta ao pedido anterior.
        let ev = match (&ev, tipo) {
            (
                Evento::Enter,
                TipoDePedido::Distancia | TipoDePedido::Numero | TipoDePedido::Angulo,
            ) => {
                match sub
                    .pergunta
                    .pedido
                    .valor_atual
                    .as_deref()
                    .and_then(|v| super::linha::numero_de_texto(v).ok())
                {
                    Some(v) => Evento::Numero(v),
                    None => return Saida::continua(),
                }
            }
            (Evento::Enter, _) => return Saida::continua(),
            _ => ev,
        };
        // Um ponto onde se espera distância ou ângulo vira o número (a partir da base).
        let ev = match (ev, sub.pergunta.modo) {
            (Evento::Ponto { ponto, .. }, ModoDePedido::Distancia { base: Some(b) }) => {
                Evento::Numero(polar(b, ponto).0)
            }
            (Evento::Ponto { ponto, .. }, ModoDePedido::Angulo { base: Some(b) }) => {
                Evento::Numero(polar(b, ponto).1)
            }
            (e, _) => e,
        };
        let refazer = |m: &mut Maquina, s: Sub| {
            m.sub = Some(s);
        };
        match (sub.destino, &ev) {
            (d, Evento::Texto(t)) => self.responder_texto_da_sub(d, t.clone(), sub, ctx),
            (Destino::DeslocamentoDoMover, Evento::Ponto { ponto, .. }) => {
                self.marcas.por_deslocamento = true;
                self.pts.push(*ponto);
                self.finalizar_deslocamento(ctx)
            }
            (Destino::JanelaDoZoom, Evento::Ponto { ponto, .. }) => {
                if self.pts.is_empty() {
                    self.pts.push(*ponto);
                    return self.perguntar(
                        Destino::JanelaDoZoom,
                        Pergunta::nova(
                            Pedido::novo(TipoDePedido::Ponto, "Canto oposto da janela"),
                            ModoDePedido::Ponto { base: Some(*ponto) },
                        ),
                    );
                }
                let a = self.pts[0];
                self.pts.clear();
                Saida::terminar_com(Acao::Zoom(PedidoDeZoom::Janela(a, *ponto)))
            }
            (d, Evento::Opcao(i)) => self.responder_opcao_da_sub(d, *i, sub, ctx),
            (d, Evento::Numero(v)) => self.responder_numero_da_sub(d, *v, ctx),
            _ => {
                // Resposta que não serve: pergunta de novo.
                refazer(self, sub);
                Saida::aviso("Resposta que não serve para este pedido.")
            }
        }
    }

    fn responder_texto_da_sub(
        &mut self,
        destino: Destino,
        texto: String,
        sub: Sub,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        match destino {
            Destino::ParametroDeConstrucao(MudancaDeParametroPendente::TipoDoPonto) => {
                let Some(tipo) = tipo_pela_sigla(&texto) else {
                    self.sub = Some(sub);
                    return Saida::aviso(format!("Sigla desconhecida: «{}».", texto.trim()));
                };
                // Trocar o tipo apaga a altura (a de uma tomada não serve a um interruptor); o mesmo
                // tipo mantém a altura.
                let atual = ctx.construcao.ponto;
                let altura = if tipo == atual.tipo {
                    atual.altura
                } else {
                    None
                };
                Saida::com(Acao::Parametro(MudancaDeParametro::Ponto(
                    ParametrosDoPonto { tipo, altura },
                )))
            }
            Destino::TeclaDaComanda => Saida::com(Acao::TeclaDaComanda(texto)),
            Destino::NomeDoPadrao => {
                let n = super::verbos::normalizar(&texto);
                let (padrao, nome) = match n.as_str() {
                    "SOLID" | "SOLIDO" => (PadraoDeHachura::Solido, "SOLID"),
                    "ANSI31" => (
                        PadraoDeHachura::Ansi31 {
                            escala: self.escala_da_hachura,
                        },
                        "ANSI31",
                    ),
                    "ANSI37" => (
                        PadraoDeHachura::Ansi37 {
                            escala: self.escala_da_hachura,
                        },
                        "ANSI37",
                    ),
                    "USER" | "U" | "USUARIO" => (
                        PadraoDeHachura::Usuario {
                            angulo: self.angulo_da_hachura,
                            espacamento: self.escala_da_hachura,
                            dupla: false,
                        },
                        "USER",
                    ),
                    _ => {
                        self.sub = Some(sub);
                        return Saida::aviso(
                            "Padrão desconhecido. Use SOLID, ANSI31, ANSI37 ou USER.",
                        );
                    }
                };
                self.padrao = padrao;
                self.nome_do_padrao = nome.to_owned();
                Saida::continua()
            }
            _ => {
                self.sub = Some(sub);
                Saida::aviso("Digite um número.")
            }
        }
    }

    fn responder_opcao_da_sub(
        &mut self,
        destino: Destino,
        i: usize,
        sub: Sub,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        let rotulo = sub.pergunta.pedido.opcoes.get(i).map_or("", |o| o.rotulo);
        match destino {
            Destino::ApararNaConcordancia => {
                let aparar = rotulo == "Aparar";
                self.marcas.aparar = aparar;
                Saida::com(Acao::Memoria(MudancaDeMemoria::AparaNaConcordancia(aparar)))
            }
            Destino::ApagarNoDeslocamento => {
                self.marcas.apagar_origem = rotulo == "Sim";
                Saida::continua()
            }
            Destino::CamadaNoDeslocamento => {
                self.marcas.camada_da_origem = rotulo == "Origem";
                Saida::continua()
            }
            Destino::ParametroDeConstrucao(p) => self.responder_parametro(p, rotulo, ctx),
            _ => {
                self.sub = Some(sub);
                Saida::aviso("Resposta que não serve para este pedido.")
            }
        }
    }

    fn responder_numero_da_sub(
        &mut self,
        destino: Destino,
        v: f64,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        let positivo = |v: f64| v.is_finite() && v > 0.0;
        match destino {
            Destino::DiametroDoCirculo => self.finalizar_circulo(v / 2.0),
            Destino::TeclaDaComanda => Saida::continua(),
            Destino::RaioDoRetangulo => {
                self.nums.clear();
                self.nums.push(v.max(0.0));
                Saida::continua()
            }
            Destino::ComprimentoDoRetangulo => {
                if !positivo(v) {
                    return Saida::aviso("O comprimento precisa ser maior que zero.");
                }
                self.nums.push(v);
                self.perguntar(
                    Destino::LarguraDoRetangulo,
                    Pergunta::nova(
                        Pedido::novo(TipoDePedido::Distancia, "Largura do retângulo"),
                        ModoDePedido::Distancia { base: None },
                    ),
                )
            }
            Destino::LarguraDoRetangulo => {
                if !positivo(v) {
                    return Saida::aviso("A largura precisa ser maior que zero.");
                }
                self.nums.push(v);
                self.etapa = 2;
                Saida::continua()
            }
            Destino::AnguloDeReferencia => {
                self.nums.push(v);
                self.perguntar(
                    Destino::NovoAngulo,
                    Pergunta::nova(
                        Pedido::novo(TipoDePedido::Angulo, "Novo ângulo").com_valor("0"),
                        ModoDePedido::Angulo {
                            base: self.base_do_ultimo(),
                        },
                    ),
                )
            }
            Destino::NovoAngulo => {
                let (Some(&ref_), Some(&centro), true) =
                    (self.nums.first(), self.pts.first(), !self.ids.is_empty())
                else {
                    return Saida::cancelar();
                };
                Saida::terminar_com(Maquina::executar_um(
                    "Girar",
                    Comando::GirarPorReferencia {
                        ids: self.ids.clone(),
                        centro,
                        angulo_referencia: ref_,
                        novo_angulo: v,
                        com_copia: self.marcas.copia,
                    },
                ))
            }
            Destino::ComprimentoDeReferencia => {
                if !positivo(v) {
                    return Saida::aviso("O comprimento de referência precisa ser maior que zero.");
                }
                self.nums.push(v);
                self.perguntar(
                    Destino::NovoComprimento,
                    Pergunta::nova(
                        Pedido::novo(TipoDePedido::Distancia, "Novo comprimento"),
                        ModoDePedido::Distancia {
                            base: self.base_do_ultimo(),
                        },
                    ),
                )
            }
            Destino::NovoComprimento => {
                let (Some(&ref_), Some(&base), true) =
                    (self.nums.first(), self.pts.first(), !self.ids.is_empty())
                else {
                    return Saida::cancelar();
                };
                Saida::terminar_com(Maquina::executar_um(
                    "Escalar",
                    Comando::EscalarPorReferencia {
                        ids: self.ids.clone(),
                        base,
                        comprimento_referencia: ref_,
                        novo_comprimento: v,
                        com_copia: self.marcas.copia,
                    },
                ))
            }
            Destino::RaioDaConcordancia => {
                if v < 0.0 {
                    return Saida::aviso("O raio não pode ser negativo.");
                }
                Saida::com(Acao::Memoria(MudancaDeMemoria::RaioDaConcordancia(v)))
            }
            Destino::PrimeiraDistanciaDoChanfro => {
                if v < 0.0 {
                    return Saida::aviso("A distância não pode ser negativa.");
                }
                self.nums.clear();
                self.nums.push(v);
                self.perguntar(
                    Destino::SegundaDistanciaDoChanfro,
                    Pergunta::nova(
                        Pedido::novo(TipoDePedido::Distancia, "Segunda distância do chanfro")
                            .com_valor(numero_em_texto(v)),
                        ModoDePedido::Distancia { base: None },
                    ),
                )
            }
            Destino::SegundaDistanciaDoChanfro => {
                if v < 0.0 {
                    return Saida::aviso("A distância não pode ser negativa.");
                }
                let d1 = self.nums.first().copied().unwrap_or(0.0);
                self.nums.clear();
                Saida::com(Acao::Memoria(MudancaDeMemoria::DistanciasDoChanfro(d1, v)))
            }
            Destino::AnguloDaHachura => {
                self.angulo_da_hachura = v;
                self.refazer_padrao();
                Saida::continua()
            }
            Destino::EscalaDaHachura => {
                if !positivo(v) {
                    return Saida::aviso("A escala precisa ser maior que zero.");
                }
                self.escala_da_hachura = v;
                self.refazer_padrao();
                Saida::continua()
            }
            Destino::RotacaoDaCota => {
                self.rotacao_da_cota = Some(v);
                Saida::continua()
            }
            Destino::ValorDoAlongamento => self.definir_valor_do_alongamento(v),
            Destino::ParametroDeConstrucao(p) => self.responder_numero_do_parametro(p, v, ctx),
            Destino::DeslocamentoDoMover | Destino::JanelaDoZoom => {
                Saida::aviso("Marque um ponto.")
            }
            Destino::NomeDoPadrao
            | Destino::ApararNaConcordancia
            | Destino::ApagarNoDeslocamento
            | Destino::CamadaNoDeslocamento => Saida::aviso("Escolha uma das opções."),
        }
    }

    fn refazer_padrao(&mut self) {
        self.padrao = match self.nome_do_padrao.as_str() {
            "SOLID" => PadraoDeHachura::Solido,
            "ANSI37" => PadraoDeHachura::Ansi37 {
                escala: self.escala_da_hachura,
            },
            "USER" => PadraoDeHachura::Usuario {
                angulo: self.angulo_da_hachura,
                espacamento: self.escala_da_hachura,
                dupla: false,
            },
            _ => PadraoDeHachura::Ansi31 {
                escala: self.escala_da_hachura,
            },
        };
    }

    // ------------------------------------------------------------------ utilidades

    /// Uma ação de um comando só.
    fn executar_um(nome: &'static str, c: Comando) -> Acao {
        Acao::Executar {
            nome,
            comandos: vec![c],
        }
    }

    /// O texto do nome do verbo de edição, para o passo de desfazer.
    fn nome_do_passo(&self) -> &'static str {
        self.verbo.nome()
    }
}

/// A distância entre dois pontos.
pub(super) fn dist(a: Ponto2D, b: Ponto2D) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Os lados de um polígono aproximando o círculo da prévia.
pub(super) const LADOS_DA_PREVIA: usize = 48;

/// O círculo de centro `c` e raio `r` em segmentos (para a prévia).
pub(super) fn segmentos_do_circulo(c: Ponto2D, r: f64) -> Vec<Segmento> {
    if !(r.is_finite() && r > 0.0) {
        return Vec::new();
    }
    let ponto = |k: usize| {
        let a = std::f64::consts::TAU * (k % LADOS_DA_PREVIA) as f64 / LADOS_DA_PREVIA as f64;
        Ponto2D::novo(c.x + r * a.cos(), c.y + r * a.sin())
    };
    (0..LADOS_DA_PREVIA)
        .map(|k| (ponto(k), ponto(k + 1)))
        .collect()
}

/// Opções padrão do deslocamento a partir das marcas.
pub(super) fn opcoes_de_deslocar(apagar_origem: bool, camada_da_origem: bool) -> OpcoesDeDeslocar {
    OpcoesDeDeslocar {
        apagar_origem,
        camada_da_origem,
    }
}
