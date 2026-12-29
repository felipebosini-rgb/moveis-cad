//! `PAREDE` e `ABERTURA`: as ferramentas de construção da tela Arquitetura. Elas **criam objetos
//! do modelo** (`Parede` e `Abertura`), não linhas do desenho. A máquina só colhe os pontos e as
//! medidas; quem cria é a [`Planta`](crate::planta::Planta) (módulo `construcao`), numa transação
//! só (um passo de desfazer).

use cad2d::comandos::{Pedido, TipoDePedido};
use modelo::{Fase, LadoPorta, LadoReferencia, Ponto2D, TipoAbertura, TipoDePonto};

use super::{
    Acao, ContextoDaMaquina, Destino, Evento, Maquina, ModoDePedido, Pergunta, Saida, dist,
};

/// Espessura padrão da parede nova, em mm.
pub const ESPESSURA_PADRAO: f64 = 150.0;
/// Altura padrão da parede nova, em mm.
pub const ALTURA_PADRAO: f64 = 2700.0;

/// Limites de sentido físico das medidas de `PAREDE` e `ABERTURA`, em mm. Fora deles o comando
/// recusa, com mensagem, e não grava nada (o `Projeto::validar` só pede números finitos e não
/// negativos). Mínimo e máximo são **inclusivos**.
pub mod limites {
    /// Espessura da parede.
    pub const ESPESSURA: (f64, f64) = (10.0, 2000.0);
    /// Altura da parede.
    pub const ALTURA_DA_PAREDE: (f64, f64) = (100.0, 20_000.0);
    /// Comprimento de cada segmento de parede (do eixo inicial ao final).
    pub const COMPRIMENTO_DA_PAREDE: (f64, f64) = (10.0, 100_000.0);
    /// Largura da abertura.
    pub const LARGURA_DA_ABERTURA: (f64, f64) = (50.0, 10_000.0);
    /// Altura da abertura.
    pub const ALTURA_DA_ABERTURA: (f64, f64) = (50.0, 10_000.0);
    /// Peitoril (do chão à base da abertura); o mínimo é zero.
    pub const PEITORIL: (f64, f64) = (0.0, 10_000.0);
    /// Altura do ponto de instalação acima do piso do nível. O mínimo é zero; o topo do apoio é
    /// conferido depois, em `ponto_tecnico::conferir_altura`.
    pub const ALTURA_DO_PONTO: (f64, f64) = (0.0, 20_000.0);

    /// `Err` com a mensagem em português se `v` não está em `faixa` (inclusive). `nome` vem com o
    /// artigo («A espessura»).
    pub fn conferir(nome: &str, v: f64, faixa: (f64, f64)) -> Result<(), String> {
        if v.is_finite() && v >= faixa.0 && v <= faixa.1 {
            return Ok(());
        }
        let n = cad2d::comandos::numero_em_texto;
        Err(format!(
            "{nome} precisa estar entre {} e {} mm.",
            n(faixa.0),
            n(faixa.1)
        ))
    }
}

/// As medidas de uma abertura nova.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParametrosDaAbertura {
    pub tipo: TipoAbertura,
    pub largura: f64,
    pub altura: f64,
    pub peitoril: f64,
    /// O lado das dobradiças (só da porta).
    pub dobradica: LadoPorta,
}

impl ParametrosDaAbertura {
    /// As medidas de fábrica de um tipo: porta 800 × 2100, janela 1200 × 1200 a 1000 do chão, vão
    /// 900 × 2100.
    pub fn de_fabrica(tipo: TipoAbertura) -> Self {
        let (largura, altura, peitoril) = match tipo {
            TipoAbertura::Porta => (800.0, 2100.0, 0.0),
            TipoAbertura::Janela => (1200.0, 1200.0, 1000.0),
            TipoAbertura::Vao => (900.0, 2100.0, 0.0),
        };
        ParametrosDaAbertura {
            tipo,
            largura,
            altura,
            peitoril,
            dobradica: LadoPorta::Esquerda,
        }
    }
}

impl Default for ParametrosDaAbertura {
    fn default() -> Self {
        Self::de_fabrica(TipoAbertura::Porta)
    }
}

/// O ponto de instalação de agora: o tipo e a altura (`None`: "A DEFINIR"). A altura vale acima do
/// piso do nível.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParametrosDoPonto {
    pub tipo: TipoDePonto,
    pub altura: Option<f64>,
}

impl Default for ParametrosDoPonto {
    fn default() -> Self {
        ParametrosDoPonto {
            tipo: TipoDePonto::TomadaBaixa,
            altura: None,
        }
    }
}

/// Os valores "atuais" das ferramentas de construção (viram `< >` nos pedidos).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParametrosDeConstrucao {
    pub espessura: f64,
    pub altura: f64,
    pub lado_referencia: LadoReferencia,
    pub fase: Fase,
    pub abertura: ParametrosDaAbertura,
    pub ponto: ParametrosDoPonto,
}

impl Default for ParametrosDeConstrucao {
    fn default() -> Self {
        ParametrosDeConstrucao {
            espessura: ESPESSURA_PADRAO,
            altura: ALTURA_PADRAO,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            abertura: ParametrosDaAbertura::default(),
            ponto: ParametrosDoPonto::default(),
        }
    }
}

/// Um valor de construção que uma opção muda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MudancaDeParametro {
    Espessura(f64),
    Altura(f64),
    Abertura(ParametrosDaAbertura),
    Ponto(ParametrosDoPonto),
}

/// Qual valor a opção está pedindo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MudancaDeParametroPendente {
    Espessura,
    AlturaDaParede,
    Tipo,
    Largura,
    AlturaDaAbertura,
    Peitoril,
    /// A sigla do tipo do ponto (um texto).
    TipoDoPonto,
    /// A altura do ponto, em mm (um número).
    AlturaDoPonto,
}

/// O que a parede nova pede: os pontos do eixo (cada par vira uma parede).
#[derive(Clone, Debug, PartialEq)]
pub struct PedidoDeParede {
    pub pontos: Vec<Ponto2D>,
    /// Fecha a polilinha (liga o último ponto ao primeiro).
    pub fechar: bool,
    pub espessura: f64,
    pub altura: f64,
}

/// O que a abertura nova pede: o clique na parede, o clique do lado e as medidas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PedidoDeAbertura {
    /// Onde se clicou na parede (a abertura fica centrada na projeção deste ponto no eixo).
    pub na_parede: Ponto2D,
    /// O ponto que diz para que lado a porta abre (o lado da parede onde ele está); `None`: o
    /// lado de referência.
    pub do_lado: Option<Ponto2D>,
    pub parametros: ParametrosDaAbertura,
}

impl Maquina {
    // ------------------------------------------------------------------ PAREDE

    pub(super) fn pergunta_parede(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        if self.pts.is_empty() {
            return Pergunta::nova(
                Pedido::novo(TipoDePedido::Ponto, "Ponto inicial da parede")
                    .com_opcoes(&["Espessura", "Altura"])
                    .com_valor(format!(
                        "{} x {}",
                        cad2d::comandos::numero_em_texto(ctx.construcao.espessura),
                        cad2d::comandos::numero_em_texto(ctx.construcao.altura)
                    )),
                ModoDePedido::Ponto { base: None },
            );
        }
        let mut ops = vec!["Desfazer"];
        if self.pts.len() >= 3 {
            ops.insert(0, "Fechar");
        }
        Pergunta::nova(
            Pedido::novo(TipoDePedido::Ponto, "Próximo ponto da parede").com_opcoes(&ops),
            ModoDePedido::Ponto {
                base: self.pts.last().copied(),
            },
        )
    }

    pub(super) fn avancar_parede(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        match ev {
            Evento::Ponto { ponto, .. } => {
                if self.pts.last().is_some_and(|u| dist(*u, ponto) <= 0.0) {
                    return Saida::aviso("Ponto igual ao anterior.");
                }
                self.pts.push(ponto);
                Saida::continua()
            }
            Evento::Opcao(i) => {
                let rotulo = self
                    .pergunta_parede(ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match rotulo {
                    Some("Espessura") => self.pedir_parametro(
                        MudancaDeParametroPendente::Espessura,
                        "Espessura da parede (mm)",
                        ctx.construcao.espessura,
                    ),
                    Some("Altura") => self.pedir_parametro(
                        MudancaDeParametroPendente::AlturaDaParede,
                        "Altura da parede (mm)",
                        ctx.construcao.altura,
                    ),
                    Some("Fechar") => self.terminar_parede(true, ctx),
                    Some("Desfazer") => {
                        if self.pts.pop().is_none() {
                            return Saida::aviso("Não há ponto para desfazer.");
                        }
                        Saida::continua()
                    }
                    _ => Saida::continua(),
                }
            }
            Evento::Enter => self.terminar_parede(false, ctx),
            _ => Saida::aviso("Marque um ponto da parede."),
        }
    }

    fn terminar_parede(&mut self, fechar: bool, ctx: &ContextoDaMaquina<'_>) -> Saida {
        if self.pts.len() < 2 {
            return Saida::terminar();
        }
        let fechar = fechar && self.pts.len() >= 3;
        Saida::terminar_com(Acao::Parede(PedidoDeParede {
            pontos: std::mem::take(&mut self.pts),
            fechar,
            espessura: ctx.construcao.espessura,
            altura: ctx.construcao.altura,
        }))
    }

    fn pedir_parametro(
        &mut self,
        qual: MudancaDeParametroPendente,
        texto: &'static str,
        atual: f64,
    ) -> Saida {
        self.perguntar(
            Destino::ParametroDeConstrucao(qual),
            Pergunta::nova(
                Pedido::novo(TipoDePedido::Distancia, texto)
                    .com_valor(cad2d::comandos::numero_em_texto(atual)),
                ModoDePedido::Distancia { base: None },
            ),
        )
    }

    // ------------------------------------------------------------------ ABERTURA

    pub(super) fn pergunta_abertura(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        let a = &self.abertura;
        let tipo = match a.tipo {
            TipoAbertura::Porta => "porta",
            TipoAbertura::Janela => "janela",
            TipoAbertura::Vao => "vão",
        };
        let _ = ctx;
        if self.pts.is_empty() {
            let mut ops = vec!["Tipo", "Largura", "Altura", "Peitoril"];
            if a.tipo == TipoAbertura::Porta {
                ops.push("Giro");
            }
            return Pergunta::nova(
                Pedido::novo(TipoDePedido::Ponto, "Clique na parede")
                    .com_opcoes(&ops)
                    .com_valor(format!(
                        "{tipo} {} x {}",
                        cad2d::comandos::numero_em_texto(a.largura),
                        cad2d::comandos::numero_em_texto(a.altura)
                    )),
                ModoDePedido::Ponto { base: None },
            );
        }
        Pergunta::nova(
            Pedido::novo(TipoDePedido::Ponto, "Clique do lado para onde a porta abre")
                .com_opcoes(&["Giro"])
                .com_valor("lado de referência"),
            ModoDePedido::Ponto { base: None },
        )
    }

    pub(super) fn avancar_abertura(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        match ev {
            Evento::Ponto { ponto, .. } if self.pts.is_empty() => {
                if self.abertura.tipo == TipoAbertura::Porta {
                    self.pts.push(ponto);
                    return Saida::continua();
                }
                // Janela e vão não têm folha: o clique na parede basta.
                Saida::terminar_com(Acao::Abertura(PedidoDeAbertura {
                    na_parede: ponto,
                    do_lado: None,
                    parametros: self.abertura,
                }))
            }
            Evento::Ponto { ponto, .. } => Saida::terminar_com(Acao::Abertura(PedidoDeAbertura {
                na_parede: self.pts[0],
                do_lado: Some(ponto),
                parametros: self.abertura,
            })),
            Evento::Enter if !self.pts.is_empty() => {
                Saida::terminar_com(Acao::Abertura(PedidoDeAbertura {
                    na_parede: self.pts[0],
                    do_lado: None,
                    parametros: self.abertura,
                }))
            }
            Evento::Enter => Saida::terminar(),
            Evento::Opcao(i) => {
                let rotulo = self
                    .pergunta_abertura(ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match rotulo {
                    Some("Tipo") => self.perguntar(
                        Destino::ParametroDeConstrucao(MudancaDeParametroPendente::Tipo),
                        Pergunta::nova(
                            Pedido::novo(TipoDePedido::Opcao, "Tipo de abertura")
                                .com_opcoes(&["Porta", "Janela", "Vão"]),
                            ModoDePedido::Opcao,
                        ),
                    ),
                    Some("Largura") => {
                        let v = self.abertura.largura;
                        self.pedir_parametro(MudancaDeParametroPendente::Largura, "Largura (mm)", v)
                    }
                    Some("Altura") => {
                        let v = self.abertura.altura;
                        self.pedir_parametro(
                            MudancaDeParametroPendente::AlturaDaAbertura,
                            "Altura (mm)",
                            v,
                        )
                    }
                    Some("Peitoril") => {
                        let v = self.abertura.peitoril;
                        self.pedir_parametro(
                            MudancaDeParametroPendente::Peitoril,
                            "Peitoril (mm)",
                            v,
                        )
                    }
                    Some("Giro") => {
                        self.abertura.dobradica = match self.abertura.dobradica {
                            LadoPorta::Esquerda => LadoPorta::Direita,
                            LadoPorta::Direita => LadoPorta::Esquerda,
                        };
                        Saida::com(Acao::Parametro(MudancaDeParametro::Abertura(self.abertura)))
                    }
                    _ => Saida::continua(),
                }
            }
            _ => Saida::aviso("Clique na parede."),
        }
    }

    // ------------------------------------------------------------------ PONTO DE INSTALAÇÃO

    /// O pedido do ponto: o tipo e a altura saem sempre de `ctx.construcao.ponto` (a tela pode trocá-los
    /// no meio do comando).
    pub(super) fn pergunta_ponto(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        let p = ctx.construcao.ponto;
        let mut ops = vec!["Tipo", "Altura"];
        if p.altura.is_some() {
            ops.push("Sem altura");
        }
        let valor = match p.altura {
            Some(a) => format!(
                "{}, altura {} mm",
                p.tipo.nome(),
                cad2d::comandos::numero_em_texto(a)
            ),
            None => format!("{}, altura A DEFINIR", p.tipo.nome()),
        };
        Pergunta::nova(
            Pedido::novo(TipoDePedido::Ponto, "Clique onde fica o ponto")
                .com_opcoes(&ops)
                .com_valor(valor),
            ModoDePedido::Ponto { base: None },
        )
    }

    pub(super) fn avancar_ponto(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        match ev {
            Evento::Ponto { ponto, .. } => Saida::com(Acao::PontoDeInstalacao(ponto)),
            Evento::Enter => Saida::terminar(),
            Evento::Opcao(i) => {
                let rotulo = self
                    .pergunta_ponto(ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match rotulo {
                    Some("Tipo") => self.perguntar(
                        Destino::ParametroDeConstrucao(MudancaDeParametroPendente::TipoDoPonto),
                        Pergunta::nova(
                            Pedido::novo(
                                TipoDePedido::Texto,
                                "Sigla do ponto (TB, TM, TA, TUE, S, S3, LT, LP, AR, AF, AQ, ESG, RL, GAS, AC, DD, TV, RA, RG, QD)",
                            ),
                            ModoDePedido::Texto,
                        ),
                    ),
                    Some("Altura") => {
                        let pedido = Pedido::novo(TipoDePedido::Distancia, "Altura do ponto (mm)");
                        let pedido = match ctx.construcao.ponto.altura {
                            Some(a) => pedido.com_valor(cad2d::comandos::numero_em_texto(a)),
                            None => pedido,
                        };
                        self.perguntar(
                            Destino::ParametroDeConstrucao(MudancaDeParametroPendente::AlturaDoPonto),
                            Pergunta::nova(pedido, ModoDePedido::Distancia { base: None }),
                        )
                    }
                    Some("Sem altura") => Saida::com(Acao::Parametro(MudancaDeParametro::Ponto(
                        ParametrosDoPonto {
                            altura: None,
                            ..ctx.construcao.ponto
                        },
                    ))),
                    _ => Saida::continua(),
                }
            }
            _ => Saida::aviso("Clique onde fica o ponto."),
        }
    }

    // ------------------------------------------------------------------ COMANDA (E5b)

    /// O pedido da Comanda: clique nas luzes da tecla. A opção `Tecla` troca a tecla; a `Planta`
    /// guarda a tecla que vale e refaz este pedido quando ela muda.
    pub(super) fn pergunta_comanda(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        let valor = ctx
            .comanda
            .and_then(|c| c.tecla.clone())
            .unwrap_or_else(|| "nova".to_owned());
        Pergunta::nova(
            Pedido::novo(TipoDePedido::Ponto, "Clique nas luzes da tecla")
                .com_opcoes(&["Tecla"])
                .com_valor(valor),
            ModoDePedido::Ponto { base: None },
        )
    }

    pub(super) fn avancar_comanda(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        match ev {
            Evento::Ponto { ponto, .. } => Saida::com(Acao::Comanda(ponto)),
            Evento::Enter => Saida::terminar(),
            Evento::Opcao(i) => {
                let rotulo = self
                    .pergunta_comanda(ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match rotulo {
                    Some("Tecla") => self.perguntar(
                        Destino::TeclaDaComanda,
                        Pergunta::nova(
                            Pedido::novo(TipoDePedido::Texto, "Letra da tecla, ou N para nova"),
                            ModoDePedido::Texto,
                        ),
                    ),
                    _ => Saida::continua(),
                }
            }
            _ => Saida::aviso("Clique numa luz."),
        }
    }

    // ------------------------------------------------------------------ LIGAR (E6b)

    /// O pedido do Ligar: o primeiro clique pede o primeiro ponto; com ele guardado, pede o segundo.
    pub(super) fn pergunta_ligar(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        let texto = match ctx.ligar.and_then(|l| l.primeiro) {
            Some(_) => "Clique no segundo ponto",
            None => "Clique no primeiro ponto",
        };
        Pergunta::nova(
            Pedido::novo(TipoDePedido::Ponto, texto),
            ModoDePedido::Ponto { base: None },
        )
    }

    pub(super) fn avancar_ligar(&mut self, ev: Evento, _ctx: &ContextoDaMaquina<'_>) -> Saida {
        match ev {
            Evento::Ponto { ponto, .. } => Saida::com(Acao::Ligar(ponto)),
            Evento::Enter => Saida::terminar(),
            _ => Saida::aviso("Clique num ponto de instalação."),
        }
    }

    /// O rastro do Ligar: do primeiro ponto (guardado em `pts`) até o cursor.
    pub(super) fn previa_ligar(&self, cursor: Ponto2D) -> Vec<super::Segmento> {
        self.pts
            .first()
            .map(|a| vec![(*a, cursor)])
            .unwrap_or_default()
    }

    /// Guarda (ou tira) onde está o primeiro ponto do Ligar, para a prévia. Quem chama é a `Planta`.
    pub fn definir_primeiro_do_ligar(&mut self, posicao: Option<Ponto2D>) {
        self.pts = posicao.into_iter().collect();
    }

    // ------------------------------------------------------------------ respostas das opções

    pub(super) fn responder_parametro(
        &mut self,
        qual: MudancaDeParametroPendente,
        rotulo: &str,
        _ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        if qual == MudancaDeParametroPendente::Tipo {
            let tipo = match rotulo {
                "Janela" => TipoAbertura::Janela,
                "Vão" => TipoAbertura::Vao,
                _ => TipoAbertura::Porta,
            };
            let dobradica = self.abertura.dobradica;
            self.abertura = ParametrosDaAbertura {
                dobradica,
                ..ParametrosDaAbertura::de_fabrica(tipo)
            };
            return Saida::com(Acao::Parametro(MudancaDeParametro::Abertura(self.abertura)));
        }
        Saida::continua()
    }

    pub(super) fn responder_numero_do_parametro(
        &mut self,
        qual: MudancaDeParametroPendente,
        v: f64,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        use limites::{ALTURA_DA_ABERTURA, ALTURA_DA_PAREDE, ESPESSURA, LARGURA_DA_ABERTURA};
        let conferido = |nome: &str, faixa| limites::conferir(nome, v, faixa);
        let recusa = match qual {
            MudancaDeParametroPendente::Espessura => conferido("A espessura", ESPESSURA),
            MudancaDeParametroPendente::AlturaDaParede => {
                conferido("A altura da parede", ALTURA_DA_PAREDE)
            }
            MudancaDeParametroPendente::Largura => {
                conferido("A largura da abertura", LARGURA_DA_ABERTURA)
            }
            MudancaDeParametroPendente::AlturaDaAbertura => {
                conferido("A altura da abertura", ALTURA_DA_ABERTURA)
            }
            MudancaDeParametroPendente::Peitoril => {
                if v.is_finite() && v < 0.0 {
                    Err("O peitoril não pode ser negativo.".to_owned())
                } else {
                    conferido("O peitoril", limites::PEITORIL)
                }
            }
            MudancaDeParametroPendente::Tipo => Err("Escolha Porta, Janela ou Vão.".to_owned()),
            MudancaDeParametroPendente::AlturaDoPonto => {
                conferido("A altura do ponto", limites::ALTURA_DO_PONTO)
            }
            MudancaDeParametroPendente::TipoDoPonto => Err("Digite a sigla do ponto.".to_owned()),
        };
        if let Err(m) = recusa {
            return Saida::aviso(m);
        }
        match qual {
            MudancaDeParametroPendente::Espessura => {
                Saida::com(Acao::Parametro(MudancaDeParametro::Espessura(v)))
            }
            MudancaDeParametroPendente::AlturaDaParede => {
                Saida::com(Acao::Parametro(MudancaDeParametro::Altura(v)))
            }
            MudancaDeParametroPendente::Largura => {
                self.abertura.largura = v;
                Saida::com(Acao::Parametro(MudancaDeParametro::Abertura(self.abertura)))
            }
            MudancaDeParametroPendente::AlturaDaAbertura => {
                self.abertura.altura = v;
                Saida::com(Acao::Parametro(MudancaDeParametro::Abertura(self.abertura)))
            }
            MudancaDeParametroPendente::Peitoril => {
                self.abertura.peitoril = v;
                Saida::com(Acao::Parametro(MudancaDeParametro::Abertura(self.abertura)))
            }
            MudancaDeParametroPendente::Tipo => Saida::continua(),
            MudancaDeParametroPendente::AlturaDoPonto => {
                let tipo = ctx.construcao.ponto.tipo;
                Saida::com(Acao::Parametro(MudancaDeParametro::Ponto(
                    ParametrosDoPonto {
                        tipo,
                        altura: Some(v),
                    },
                )))
            }
            MudancaDeParametroPendente::TipoDoPonto => Saida::continua(),
        }
    }

    pub(super) fn previa_construcao(&self, cursor: Ponto2D) -> Vec<super::Segmento> {
        let mut v: Vec<super::Segmento> = self.pts.windows(2).map(|w| (w[0], w[1])).collect();
        if matches!(self.verbo, crate::planta::Verbo::Parede)
            && let Some(u) = self.pts.last()
        {
            v.push((*u, cursor));
        }
        v
    }
}
