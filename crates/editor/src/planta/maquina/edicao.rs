//! Os comandos de edição e o motor dos comandos "lineares" (os que só fazem uma sequência de
//! pedidos e então rodam: apagar, mover, espelhar, arranjo, camada...).

use cad2d::comandos::deslocar::Distancia;
use cad2d::comandos::ordem::Ordem;
use cad2d::comandos::propriedades::{CorDeEntidade, QuaisPropriedades};
use cad2d::comandos::quebrar::ModoDeAlongar;
use cad2d::comandos::{Comando, NomeDoComando, Pedido, TipoDePedido, numero_em_texto};
use modelo::Ponto2D;

use super::{
    Acao, ContextoDaMaquina, Destino, Evento, Maquina, ModoDePedido, MudancaDeMemoria, Pergunta,
    Saida, dist, opcoes_de_deslocar,
};
use crate::planta::linha::numero_de_texto;
use crate::planta::modos::polar;
use crate::planta::verbos::Verbo;

type T = TipoDePedido;

const ORIGEM: Ponto2D = Ponto2D::novo(0.0, 0.0);

impl Maquina {
    // =====================================================================================
    // Comandos lineares
    // =====================================================================================

    /// Os pedidos do `cad2d` do comando, sem as opções que a tela ainda não faz.
    fn pedidos_lineares(&self, n: NomeDoComando, ctx: &ContextoDaMaquina<'_>) -> Vec<Pedido> {
        let mut p = n.pedidos(ctx.memoria);
        match n {
            NomeDoComando::TextoMultilinha => p[1].opcoes.clear(),
            NomeDoComando::ArranjoRetangular | NomeDoComando::ArranjoPolar => {}
            NomeDoComando::Copiar => {
                p[2].opcoes.retain(|o| o.rotulo == "Sair");
            }
            _ => {}
        }
        p
    }

    pub(super) fn pergunta_linear(
        &self,
        n: NomeDoComando,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Pergunta {
        let peds = self.pedidos_lineares(n, ctx);
        let i = self.etapa.min(peds.len().saturating_sub(1));
        let ped = peds[i].clone();
        let modo = match ped.tipo {
            T::Ponto => ModoDePedido::Ponto {
                base: self.pts.last().copied(),
            },
            T::Distancia => ModoDePedido::Distancia {
                base: self.pts.last().copied(),
            },
            T::Angulo => ModoDePedido::Angulo {
                base: self.pts.last().copied(),
            },
            T::Numero => ModoDePedido::Numero,
            T::Texto => ModoDePedido::Texto,
            T::Selecao => ModoDePedido::Objetos,
            T::Opcao => ModoDePedido::Opcao,
        };
        Pergunta::nova(ped, modo)
    }

    pub(super) fn avancar_linear(
        &mut self,
        n: NomeDoComando,
        ev: Evento,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        let peds = self.pedidos_lineares(n, ctx);
        let Some(ped) = peds.get(self.etapa).cloned() else {
            return Saida::cancelar();
        };
        match (ped.tipo, ev) {
            (T::Selecao, Evento::Selecionados { ids, janela }) => {
                if ids.is_empty() {
                    return Saida {
                        avisos: vec!["Nada selecionado.".to_owned()],
                        ..Saida::cancelar()
                    };
                }
                self.ids = ids;
                self.janela = janela;
            }
            (
                T::Ponto,
                Evento::Ponto {
                    ponto, entidade, ..
                },
            ) => {
                self.pts.push(ponto);
                self.ents.push(entidade);
            }
            (T::Distancia | T::Angulo | T::Numero, Evento::Numero(v)) => self.nums.push(v),
            (T::Distancia | T::Angulo | T::Numero, Evento::Enter) => {
                match ped.valor_atual.as_deref().map(numero_de_texto) {
                    Some(Ok(v)) => self.nums.push(v),
                    _ => return Saida::aviso("Digite um valor."),
                }
            }
            (T::Texto, Evento::Texto(t)) => {
                if t.trim().is_empty() {
                    return Saida::terminar();
                }
                self.texto = Some(t);
            }
            (T::Texto, Evento::Opcao(i)) => {
                self.texto = ped.opcoes.get(i).map(|o| o.rotulo.to_owned());
            }
            (T::Texto, Evento::Enter) => match ped.valor_atual {
                Some(v) if !ped.opcoes.is_empty() => self.texto = Some(v),
                _ => return Saida::terminar(),
            },
            (T::Opcao, Evento::Opcao(i)) => self.nums.push(i as f64),
            (T::Opcao, Evento::Enter) => {
                let letra = ped
                    .valor_atual
                    .as_deref()
                    .and_then(|v| v.chars().next())
                    .map(|c| c.to_uppercase().to_string());
                let i = letra
                    .and_then(|l| ped.opcoes.iter().position(|o| o.atalho().to_string() == l))
                    .unwrap_or(0);
                self.nums.push(i as f64);
            }
            (T::Ponto, Evento::Enter) => return Saida::aviso("Marque um ponto."),
            _ => return Saida::aviso("Isso não serve para este pedido."),
        }
        self.etapa += 1;
        if self.etapa >= peds.len() {
            return self.concluir_linear(n, ctx);
        }
        Saida::continua()
    }

    /// O número inteiro de 1 a 1.000.000 que `v` é, ou o aviso.
    fn inteiro_positivo(v: f64, o_que: &str) -> Result<u32, String> {
        if v.fract() == 0.0 && (1.0..=1_000_000.0).contains(&v) {
            Ok(v as u32)
        } else {
            Err(format!(
                "{o_que} precisa ser um número inteiro de 1 a 1000000."
            ))
        }
    }

    fn concluir_linear(&mut self, n: NomeDoComando, ctx: &ContextoDaMaquina<'_>) -> Saida {
        use NomeDoComando as N;
        let nome = n.nome();
        let ids = self.ids.clone();
        let comando = match n {
            N::Apagar => Comando::Apagar { ids },
            N::Unir => Comando::Unir { ids },
            N::Explodir => Comando::Explodir { ids },
            N::Mover => Comando::Mover {
                ids,
                de: self.pts[0],
                para: self.pts[1],
            },
            N::Esticar => {
                let Some(janela) = self.janela else {
                    return Saida {
                        avisos: vec![
                            "Selecione com uma janela de cruzamento (arraste da direita para a esquerda ou use C)."
                                .to_owned(),
                        ],
                        ..Saida::cancelar()
                    };
                };
                Comando::Esticar {
                    ids,
                    janela,
                    base: self.pts[0],
                    destino: self.pts[1],
                }
            }
            N::Espelhar => Comando::Espelhar {
                ids,
                p1: self.pts[0],
                p2: self.pts[1],
                apagar_origem: self.nums.first().copied() == Some(0.0),
                texto_legivel: ctx.memoria.texto_legivel_no_espelho,
            },
            N::ArranjoRetangular => {
                let (l, c) = (
                    Self::inteiro_positivo(self.nums[0], "O número de linhas"),
                    Self::inteiro_positivo(self.nums[1], "O número de colunas"),
                );
                match (l, c) {
                    (Ok(linhas), Ok(colunas)) => Comando::ArranjoRetangular {
                        ids,
                        linhas,
                        colunas,
                        espacamento_linhas: self.nums[2],
                        espacamento_colunas: self.nums[3],
                    },
                    (Err(e), _) | (_, Err(e)) => {
                        return Saida {
                            avisos: vec![e],
                            ..Saida::cancelar()
                        };
                    }
                }
            }
            N::ArranjoPolar => match Self::inteiro_positivo(self.nums[0], "O número de itens") {
                Ok(itens) => Comando::ArranjoPolar {
                    ids,
                    centro: self.pts[0],
                    itens,
                    angulo_total: self.nums[1],
                    girar_itens: self.nums.get(2).copied() != Some(1.0),
                },
                Err(e) => {
                    return Saida {
                        avisos: vec![e],
                        ..Saida::cancelar()
                    };
                }
            },
            N::OrdemDeDesenho => Comando::OrdemDeDesenho {
                ids,
                ordem: match self.nums.first().copied().unwrap_or(0.0) as usize {
                    0 => Ordem::ParaFrente,
                    1 => Ordem::ParaTras,
                    2 => Ordem::TextoECotasParaFrente,
                    _ => Ordem::HachurasParaTras,
                },
            },
            N::MudarCamada => Comando::MudarCamada {
                ids,
                nome: self.texto.clone().unwrap_or_default(),
            },
            N::MudarTipoDeLinha => Comando::MudarTipoDeLinha {
                ids,
                nome: self.texto.clone().unwrap_or_default(),
            },
            N::MudarCor => {
                let t = self.texto.clone().unwrap_or_default();
                match cor_de_texto(&t) {
                    Ok(cor) => Comando::MudarCor { ids, cor },
                    Err(e) => {
                        return Saida {
                            avisos: vec![e],
                            ..Saida::cancelar()
                        };
                    }
                }
            }
            N::Texto => Comando::Texto {
                posicao: self.pts[0],
                altura: self.nums[0],
                rotacao: self.nums[1],
                valor: self.texto.clone().unwrap_or_default(),
            },
            N::TextoMultilinha => {
                let (a, b) = (self.pts[0], self.pts[1]);
                Comando::TextoMultilinha {
                    posicao: Ponto2D::novo(a.x.min(b.x), a.y.max(b.y)),
                    altura: ctx.memoria.altura_do_texto,
                    largura_caixa: (a.x - b.x).abs(),
                    valor: self.texto.clone().unwrap_or_default(),
                }
            }
            N::Ponto => Comando::Ponto { ponto: self.pts[0] },
            _ => return Saida::cancelar(),
        };
        Saida::terminar_com(Acao::Executar {
            nome,
            comandos: vec![comando],
        })
    }

    // =====================================================================================
    // Mover, esticar e copiar
    // =====================================================================================

    pub(super) fn avancar_mover_ou_esticar(
        &mut self,
        n: NomeDoComando,
        ev: Evento,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        match (self.etapa, &ev) {
            (1, Evento::Opcao(_)) => self.perguntar(
                Destino::DeslocamentoDoMover,
                Pergunta::nova(
                    Pedido::novo(T::Ponto, "Deslocamento"),
                    ModoDePedido::Ponto { base: None },
                ),
            ),
            (2, Evento::Enter) => {
                self.marcas.por_deslocamento = true;
                self.finalizar_deslocamento(ctx)
            }
            _ => self.avancar_linear(n, ev, ctx),
        }
    }

    /// Termina `MOVE`, `STRETCH` ou `COPY` quando a resposta é o próprio deslocamento (o último
    /// ponto de `pts`, medido a partir da origem).
    pub(super) fn finalizar_deslocamento(&mut self, _ctx: &ContextoDaMaquina<'_>) -> Saida {
        let Some(&d) = self.pts.last() else {
            return Saida::cancelar();
        };
        let ids = self.ids.clone();
        let comando = match self.verbo {
            Verbo::Cad(NomeDoComando::Mover) => Comando::Mover {
                ids,
                de: ORIGEM,
                para: d,
            },
            Verbo::Cad(NomeDoComando::Esticar) => {
                let Some(janela) = self.janela else {
                    return Saida {
                        avisos: vec!["Selecione com uma janela de cruzamento.".to_owned()],
                        ..Saida::cancelar()
                    };
                };
                Comando::Esticar {
                    ids,
                    janela,
                    base: ORIGEM,
                    destino: d,
                }
            }
            Verbo::Cad(NomeDoComando::Copiar) => Comando::Copiar {
                ids,
                base: ORIGEM,
                destinos: vec![d],
            },
            _ => return Saida::cancelar(),
        };
        Saida::terminar_com(Acao::Executar {
            nome: self.nome_do_passo(),
            comandos: vec![comando],
        })
    }

    pub(super) fn pergunta_copiar_girar_escalar(
        &self,
        n: NomeDoComando,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Pergunta {
        let mut p = self.pergunta_linear(n, ctx);
        // A cópia múltipla: o "Segundo ponto" lembra a base e mostra quantas cópias já há.
        if n == NomeDoComando::Copiar && self.etapa == 2 {
            p.pedido.valor_atual = Some(if self.destinos.is_empty() {
                "Sair".to_owned()
            } else {
                format!("Sair; {} cópia(s) marcada(s)", self.destinos.len())
            });
            p.modo = ModoDePedido::Ponto {
                base: self.pts.first().copied(),
            };
        }
        if n == NomeDoComando::Girar && self.marcas.copia && self.etapa == 2 {
            p.pedido.valor_atual = Some("0; cópia".to_owned());
        }
        p
    }

    pub(super) fn avancar_copiar(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        match (self.etapa, ev) {
            (1, Evento::Opcao(i)) => {
                let r = self.pedidos_lineares(NomeDoComando::Copiar, ctx)[1]
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match r {
                    Some("Deslocamento") => self.perguntar(
                        Destino::DeslocamentoDoMover,
                        Pergunta::nova(
                            Pedido::novo(T::Ponto, "Deslocamento"),
                            ModoDePedido::Ponto { base: None },
                        ),
                    ),
                    Some("mOdo") => {
                        self.marcas.unico = !self.marcas.unico;
                        Saida::aviso(if self.marcas.unico {
                            "Modo: uma cópia só."
                        } else {
                            "Modo: várias cópias."
                        })
                    }
                    _ => Saida::continua(),
                }
            }
            (2, Evento::Ponto { ponto, .. }) => {
                self.destinos.push(ponto);
                if self.marcas.unico {
                    return self.terminar_copia();
                }
                Saida::continua()
            }
            (2, Evento::Enter | Evento::Opcao(_)) => self.terminar_copia(),
            (e, ev) => {
                // Os dois primeiros pedidos são os lineares (seleção e ponto base).
                if e < 2 {
                    self.avancar_linear(NomeDoComando::Copiar, ev, ctx)
                } else {
                    Saida::aviso("Marque o ponto da cópia.")
                }
            }
        }
    }

    fn terminar_copia(&mut self) -> Saida {
        if self.destinos.is_empty() {
            return Saida::terminar();
        }
        Saida::terminar_com(Acao::Executar {
            nome: "Copiar",
            comandos: vec![Comando::Copiar {
                ids: self.ids.clone(),
                base: self.pts[0],
                destinos: std::mem::take(&mut self.destinos),
            }],
        })
    }

    // =====================================================================================
    // Girar e escalar
    // =====================================================================================

    pub(super) fn avancar_girar_ou_escalar(
        &mut self,
        n: NomeDoComando,
        ev: Evento,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        if self.etapa < 2 {
            return self.avancar_linear(n, ev, ctx);
        }
        let girar = n == NomeDoComando::Girar;
        let Some(&base) = self.pts.first() else {
            return Saida::cancelar();
        };
        let ids = self.ids.clone();
        let valor = match ev {
            Evento::Numero(v) => v,
            Evento::Enter => {
                if girar {
                    0.0
                } else {
                    1.0
                }
            }
            Evento::Ponto { ponto, .. } if girar => polar(base, ponto).1,
            Evento::Opcao(i) => {
                let r = self
                    .pergunta_linear(n, ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                return match r {
                    Some("Cópia") => {
                        self.marcas.copia = true;
                        Saida::aviso("Vai fazer uma cópia: o original fica onde está.")
                    }
                    Some("Referência") if girar => self.perguntar(
                        Destino::AnguloDeReferencia,
                        Pergunta::nova(
                            Pedido::novo(T::Angulo, "Ângulo de referência").com_valor("0"),
                            ModoDePedido::Angulo { base: Some(base) },
                        ),
                    ),
                    Some("Referência") => self.perguntar(
                        Destino::ComprimentoDeReferencia,
                        Pergunta::nova(
                            Pedido::novo(T::Distancia, "Comprimento de referência").com_valor("1"),
                            ModoDePedido::Distancia { base: Some(base) },
                        ),
                    ),
                    _ => Saida::continua(),
                };
            }
            _ => return Saida::aviso("Digite o valor ou escolha uma opção."),
        };
        let comando = if girar {
            Comando::Girar {
                ids,
                centro: base,
                graus: valor,
                com_copia: self.marcas.copia,
            }
        } else {
            Comando::Escalar {
                ids,
                base,
                fator: valor,
                com_copia: self.marcas.copia,
            }
        };
        Saida::terminar_com(Acao::Executar {
            nome: n.nome(),
            comandos: vec![comando],
        })
    }

    // =====================================================================================
    // Deslocar (OFFSET)
    // =====================================================================================

    /// Etapas: 0 distância; 1 segundo ponto da distância; 2 objeto; 3 lado.
    pub(super) fn pergunta_deslocar(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        let passando = self.marcas.passando;
        match self.etapa {
            0 => {
                let atual = match ctx.memoria.distancia_deslocamento {
                    Some(d) => numero_em_texto(d),
                    None => "Passando".to_owned(),
                };
                Pergunta::nova(
                    Pedido::novo(T::Distancia, "Distância de deslocamento")
                        .com_opcoes(&["Passando", "Apagar", "Camada"])
                        .com_valor(atual),
                    ModoDePedido::Distancia { base: None },
                )
            }
            1 => Pergunta::nova(
                Pedido::novo(T::Ponto, "Segundo ponto da distância"),
                ModoDePedido::Ponto {
                    base: self.pts.first().copied(),
                },
            ),
            2 => Pergunta::nova(
                Pedido::novo(T::Selecao, "Selecione o objeto a deslocar")
                    .com_opcoes(&["Sair", "Desfazer"])
                    .com_valor("Sair"),
                ModoDePedido::Objeto,
            ),
            _ => Pergunta::nova(
                Pedido::novo(
                    T::Ponto,
                    if passando {
                        "Ponto de passagem"
                    } else {
                        "Ponto do lado a deslocar"
                    },
                )
                .com_opcoes(&["Sair", "Múltiplo", "Desfazer"])
                .com_valor(if self.marcas.multiplo {
                    "múltiplo: Enter grava"
                } else {
                    "próximo objeto"
                }),
                ModoDePedido::Ponto { base: None },
            ),
        }
    }

    pub(super) fn avancar_deslocar(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        match (self.etapa, ev) {
            (0, Evento::Numero(d)) => {
                if !(d.is_finite() && d > 0.0) {
                    return Saida::aviso("A distância precisa ser maior que zero.");
                }
                self.nums = vec![d];
                self.marcas.passando = false;
                self.etapa = 2;
                Saida::continua()
            }
            (0, Evento::Enter) => match ctx.memoria.distancia_deslocamento {
                Some(d) => {
                    self.nums = vec![d];
                    self.marcas.passando = false;
                    self.etapa = 2;
                    Saida::continua()
                }
                None => {
                    // Sem distância lembrada o valor atual é "Passando".
                    self.marcas.passando = true;
                    self.etapa = 2;
                    Saida::continua()
                }
            },
            (0, Evento::Ponto { ponto, .. }) => {
                self.pts = vec![ponto];
                self.etapa = 1;
                Saida::continua()
            }
            (0, Evento::Opcao(i)) => {
                let r = self
                    .pergunta_deslocar(ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match r {
                    Some("Passando") => {
                        self.marcas.passando = true;
                        self.etapa = 2;
                        Saida::continua()
                    }
                    Some("Apagar") => self.perguntar(
                        Destino::ApagarNoDeslocamento,
                        Pergunta::nova(
                            Pedido::novo(T::Opcao, "Apagar o objeto de origem depois de deslocar?")
                                .com_opcoes(&["Sim", "Não"])
                                .com_valor(if self.marcas.apagar_origem { "S" } else { "N" }),
                            ModoDePedido::Opcao,
                        ),
                    ),
                    Some("Camada") => self.perguntar(
                        Destino::CamadaNoDeslocamento,
                        Pergunta::nova(
                            Pedido::novo(T::Opcao, "Camada do objeto novo")
                                .com_opcoes(&["Atual", "Origem"])
                                .com_valor(if self.marcas.camada_da_origem {
                                    "Origem"
                                } else {
                                    "Atual"
                                }),
                            ModoDePedido::Opcao,
                        ),
                    ),
                    _ => Saida::continua(),
                }
            }
            (1, Evento::Ponto { ponto, .. }) => {
                let d = dist(self.pts[0], ponto);
                if !(d.is_finite() && d > 0.0) {
                    return Saida::aviso("Os dois pontos são iguais: a distância seria zero.");
                }
                self.nums = vec![d];
                self.etapa = 2;
                Saida::continua()
            }
            (2, Evento::Objeto { id, .. }) => {
                self.alvo = Some((id, ORIGEM));
                self.etapa = 3;
                Saida::continua()
            }
            (2, Evento::Enter | Evento::Selecionados { .. }) => Saida::terminar(),
            (2 | 3, Evento::Opcao(i)) => {
                let r = self
                    .pergunta_deslocar(ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match r {
                    Some("Sair") => self.sair_do_deslocamento(),
                    Some("Desfazer") => Saida::com(Acao::DesfazerPasso),
                    Some("Múltiplo") => {
                        self.marcas.multiplo = true;
                        Saida::aviso("Modo múltiplo: marque os lados e tecle Enter.")
                    }
                    _ => Saida::continua(),
                }
            }
            (3, Evento::Ponto { ponto, .. }) => {
                self.destinos.push(ponto);
                if self.marcas.multiplo {
                    return Saida::continua();
                }
                self.gravar_deslocamento()
            }
            (3, Evento::Enter) => {
                if self.destinos.is_empty() {
                    self.etapa = 2;
                    return Saida::continua();
                }
                self.gravar_deslocamento()
            }
            _ => Saida::aviso("Isso não serve para este pedido."),
        }
    }

    fn sair_do_deslocamento(&mut self) -> Saida {
        if !self.destinos.is_empty() {
            return self.gravar_deslocamento();
        }
        Saida::terminar()
    }

    /// Grava o deslocamento do objeto escolhido pelos lados marcados e volta a pedir um objeto.
    fn gravar_deslocamento(&mut self) -> Saida {
        let Some((origem, _)) = self.alvo.take() else {
            return Saida::cancelar();
        };
        let lados = std::mem::take(&mut self.destinos);
        let distancia = if self.marcas.passando {
            Distancia::Passando(lados.first().copied().unwrap_or(ORIGEM))
        } else {
            Distancia::Fixa(self.nums.first().copied().unwrap_or(0.0))
        };
        self.etapa = 2;
        Saida::com(Acao::Executar {
            nome: "Deslocar",
            comandos: vec![Comando::Deslocar {
                origem,
                distancia,
                lados,
                opcoes: opcoes_de_deslocar(self.marcas.apagar_origem, self.marcas.camada_da_origem),
            }],
        })
    }

    // =====================================================================================
    // Aparar e estender
    // =====================================================================================

    const OPCOES_DO_APARAR: &'static [&'static str] = &[
        "Cerca",
        "cRuzamento",
        "Projeção",
        "Aresta",
        "apaGar",
        "Modo",
        "Desfazer",
    ];
    const OPCOES_DO_ESTENDER: &'static [&'static str] = &[
        "Cerca",
        "cRuzamento",
        "Projeção",
        "Aresta",
        "Modo",
        "Desfazer",
    ];

    pub(super) fn pergunta_aparar(
        &self,
        n: NomeDoComando,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Pergunta {
        let aparar = n == NomeDoComando::Aparar;
        let _ = ctx;
        match self.etapa {
            0 => Pergunta::nova(
                Pedido::novo(
                    T::Selecao,
                    if aparar {
                        "Selecione as arestas de corte"
                    } else {
                        "Selecione as arestas limite"
                    },
                )
                .com_valor("selecionar tudo"),
                ModoDePedido::Objetos,
            ),
            1 => Pergunta::nova(
                Pedido::novo(
                    T::Selecao,
                    if aparar {
                        "Selecione o objeto a aparar (Shift estende)"
                    } else {
                        "Selecione o objeto a estender (Shift apara)"
                    },
                )
                .com_opcoes(if aparar {
                    Self::OPCOES_DO_APARAR
                } else {
                    Self::OPCOES_DO_ESTENDER
                })
                .com_valor(if self.marcas.rapido {
                    "rápido"
                } else {
                    "padrão"
                }),
                ModoDePedido::Objeto,
            ),
            _ => Pergunta::nova(
                Pedido::novo(T::Selecao, "Selecione os objetos a apagar"),
                ModoDePedido::Objetos,
            ),
        }
    }

    pub(super) fn avancar_aparar(
        &mut self,
        n: NomeDoComando,
        ev: Evento,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        let aparar = n == NomeDoComando::Aparar;
        match (self.etapa, ev) {
            (0, Evento::Selecionados { ids, .. }) => {
                self.marcas.rapido = ids.is_empty();
                self.arestas = ids;
                self.etapa = 1;
                Saida::continua()
            }
            (1, Evento::Objeto { id, ponto, shift }) => {
                let comando = if aparar {
                    Comando::Aparar {
                        arestas: self.arestas.clone(),
                        alvos: vec![(id, ponto)],
                        shift,
                        arestas_estendidas: self.marcas.estendida,
                    }
                } else {
                    Comando::Estender {
                        limites: self.arestas.clone(),
                        alvos: vec![(id, ponto)],
                        shift,
                        limites_estendidos: self.marcas.estendida,
                    }
                };
                Saida::com(Acao::Executar {
                    nome: n.nome(),
                    comandos: vec![comando],
                })
            }
            (1, Evento::Enter | Evento::Selecionados { .. }) => Saida::terminar(),
            (1, Evento::Opcao(i)) => {
                let r = self
                    .pergunta_aparar(n, ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match r {
                    Some("Aresta") => {
                        self.marcas.estendida = !self.marcas.estendida;
                        Saida::aviso(if self.marcas.estendida {
                            "Aresta: estendida (a aresta vale com o prolongamento)."
                        } else {
                            "Aresta: sem extensão."
                        })
                    }
                    Some("apaGar") => {
                        self.etapa = 2;
                        Saida::continua()
                    }
                    Some("Modo") => {
                        if self.marcas.rapido {
                            // Do rápido ao padrão: pede as arestas.
                            self.etapa = 0;
                        } else {
                            self.marcas.rapido = true;
                            self.arestas.clear();
                        }
                        Saida::continua()
                    }
                    Some("Desfazer") => Saida::com(Acao::DesfazerPasso),
                    Some(o) => Saida::aviso(format!(
                        "A opção {o} ainda não está disponível: clique no trecho a {}.",
                        if aparar { "aparar" } else { "estender" }
                    )),
                    None => Saida::continua(),
                }
            }
            (2, Evento::Selecionados { ids, .. }) => {
                self.etapa = 1;
                if ids.is_empty() {
                    return Saida::continua();
                }
                Saida::com(Acao::Executar {
                    nome: "Apagar",
                    comandos: vec![Comando::Apagar { ids }],
                })
            }
            _ => Saida::aviso("Clique no objeto."),
        }
    }

    // =====================================================================================
    // Concordar e chanfrar
    // =====================================================================================

    pub(super) fn pergunta_concordar(
        &self,
        n: NomeDoComando,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Pergunta {
        let peds = n.pedidos(ctx.memoria);
        let ped = peds[self.etapa.min(1)].clone();
        Pergunta::nova(ped, ModoDePedido::Objeto)
    }

    pub(super) fn avancar_concordar(
        &mut self,
        n: NomeDoComando,
        ev: Evento,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        let concordar = n == NomeDoComando::Concordar;
        match (self.etapa, ev) {
            (0, Evento::Objeto { id, ponto, .. }) => {
                self.alvo = Some((id, ponto));
                self.etapa = 1;
                Saida::continua()
            }
            (1, Evento::Objeto { id, ponto, .. }) => {
                let Some(a) = self.alvo.take() else {
                    return Saida::cancelar();
                };
                let b = (id, ponto);
                let comando = if concordar {
                    Comando::Concordar {
                        a,
                        b,
                        raio: ctx.memoria.raio_concordancia,
                        aparar: self.marcas.aparar,
                    }
                } else {
                    Comando::Chanfrar {
                        a,
                        b,
                        distancia1: ctx.memoria.chanfro_distancia1,
                        distancia2: ctx.memoria.chanfro_distancia2,
                        aparar: self.marcas.aparar,
                    }
                };
                Saida::terminar_com(Acao::Executar {
                    nome: n.nome(),
                    comandos: vec![comando],
                })
            }
            (0, Evento::Opcao(i)) => {
                let r = self
                    .pergunta_concordar(n, ctx)
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match r {
                    Some("Raio") => self.perguntar(
                        Destino::RaioDaConcordancia,
                        Pergunta::nova(
                            Pedido::novo(T::Distancia, "Raio de concordância")
                                .com_valor(numero_em_texto(ctx.memoria.raio_concordancia)),
                            ModoDePedido::Distancia { base: None },
                        ),
                    ),
                    Some("disTância") => self.perguntar(
                        Destino::PrimeiraDistanciaDoChanfro,
                        Pergunta::nova(
                            Pedido::novo(T::Distancia, "Primeira distância do chanfro")
                                .com_valor(numero_em_texto(ctx.memoria.chanfro_distancia1)),
                            ModoDePedido::Distancia { base: None },
                        ),
                    ),
                    Some("Aparar" | "apaRar") => self.perguntar(
                        Destino::ApararNaConcordancia,
                        Pergunta::nova(
                            Pedido::novo(T::Opcao, "Modo de aparar")
                                .com_opcoes(&["Aparar", "Não aparar"])
                                .com_valor(if self.marcas.aparar {
                                    "Aparar"
                                } else {
                                    "Não aparar"
                                }),
                            ModoDePedido::Opcao,
                        ),
                    ),
                    Some("Desfazer") => Saida::com(Acao::DesfazerPasso),
                    Some(o) => Saida::aviso(format!(
                        "A opção {o} ainda não está disponível: clique nos dois objetos."
                    )),
                    None => Saida::continua(),
                }
            }
            (_, Evento::Enter) => Saida::terminar(),
            _ => Saida::aviso("Clique no objeto."),
        }
    }

    // =====================================================================================
    // Quebrar
    // =====================================================================================

    /// Etapas: 0 objeto (o clique é o primeiro ponto de quebra); 1 segundo ponto; 2 novo primeiro
    /// ponto (opção `Primeiro ponto`).
    pub(super) fn pergunta_quebrar(&self) -> Pergunta {
        match self.etapa {
            0 => Pergunta::nova(
                Pedido::novo(T::Selecao, "Selecione o objeto"),
                ModoDePedido::Objeto,
            ),
            1 => Pergunta::nova(
                Pedido::novo(T::Ponto, "Segundo ponto de quebra")
                    .com_opcoes(&["Primeiro ponto"])
                    .com_valor("@ quebra no próprio ponto"),
                ModoDePedido::Ponto {
                    base: self.pts.first().copied(),
                },
            ),
            _ => Pergunta::nova(
                Pedido::novo(T::Ponto, "Primeiro ponto de quebra"),
                ModoDePedido::Ponto { base: None },
            ),
        }
    }

    pub(super) fn avancar_quebrar(&mut self, ev: Evento) -> Saida {
        match (self.etapa, ev) {
            (0, Evento::Objeto { id, ponto, .. }) => {
                self.alvo = Some((id, ponto));
                self.pts = vec![ponto];
                self.etapa = 1;
                Saida::continua()
            }
            (1, Evento::Ponto { ponto, .. }) => self.gravar_quebra(Some(ponto)),
            (1, Evento::Texto(t)) if t.trim() == "@" => self.gravar_quebra(None),
            (1, Evento::Enter) => self.gravar_quebra(None),
            (1, Evento::Opcao(_)) => {
                self.etapa = 2;
                Saida::continua()
            }
            (2, Evento::Ponto { ponto, .. }) => {
                self.pts = vec![ponto];
                self.etapa = 1;
                Saida::continua()
            }
            _ => Saida::aviso("Clique no objeto."),
        }
    }

    fn gravar_quebra(&mut self, segundo: Option<Ponto2D>) -> Saida {
        let (Some((id, _)), Some(&primeiro)) = (self.alvo, self.pts.first()) else {
            return Saida::cancelar();
        };
        Saida::terminar_com(Acao::Executar {
            nome: "Quebrar",
            comandos: vec![Comando::Quebrar {
                id,
                primeiro,
                segundo,
            }],
        })
    }

    // =====================================================================================
    // Alongar
    // =====================================================================================

    pub(super) fn pergunta_alongar(&self) -> Pergunta {
        let texto = if self.modo_alongar.is_some() {
            "Selecione o objeto a alongar"
        } else {
            "Selecione o objeto ou escolha o modo"
        };
        let valor = match self.modo_alongar {
            Some(ModoDeAlongar::Acrescimo(v)) => format!("acréscimo {}", numero_em_texto(v)),
            Some(ModoDeAlongar::Porcentagem(v)) => format!("{}%", numero_em_texto(v)),
            Some(ModoDeAlongar::Total(v)) => format!("total {}", numero_em_texto(v)),
            None => "sem modo".to_owned(),
        };
        Pergunta::nova(
            Pedido::novo(T::Selecao, texto)
                .com_opcoes(&["Delta", "Porcentagem", "Total"])
                .com_valor(valor),
            ModoDePedido::Objeto,
        )
    }

    pub(super) fn avancar_alongar(&mut self, ev: Evento) -> Saida {
        match ev {
            Evento::Opcao(i) => {
                self.variante = i;
                let (texto, tipo, modo) = match i {
                    0 => (
                        "Acréscimo de comprimento",
                        T::Distancia,
                        ModoDePedido::Distancia { base: None },
                    ),
                    1 => (
                        "Porcentagem do comprimento",
                        T::Numero,
                        ModoDePedido::Numero,
                    ),
                    _ => (
                        "Comprimento total",
                        T::Distancia,
                        ModoDePedido::Distancia { base: None },
                    ),
                };
                self.perguntar(
                    Destino::ValorDoAlongamento,
                    Pergunta::nova(Pedido::novo(tipo, texto), modo),
                )
            }
            Evento::Objeto { id, ponto, .. } => match self.modo_alongar {
                Some(modo) => Saida::com(Acao::Executar {
                    nome: "Alongar",
                    comandos: vec![Comando::Alongar {
                        alvos: vec![(id, ponto)],
                        modo,
                    }],
                }),
                None => Saida::aviso("Escolha antes Delta, Porcentagem ou Total."),
            },
            Evento::Enter | Evento::Selecionados { .. } => Saida::terminar(),
            _ => Saida::aviso("Clique no objeto."),
        }
    }

    pub(super) fn definir_valor_do_alongamento(&mut self, v: f64) -> Saida {
        let modo = match self.variante {
            0 => ModoDeAlongar::Acrescimo(v),
            1 => ModoDeAlongar::Porcentagem(v),
            _ => ModoDeAlongar::Total(v),
        };
        self.modo_alongar = Some(modo);
        Saida::continua()
    }

    // =====================================================================================
    // Igualar propriedades, arranjo e ordem
    // =====================================================================================

    pub(super) fn pergunta_igualar(&self) -> Pergunta {
        if self.etapa == 0 {
            Pergunta::nova(
                Pedido::novo(T::Selecao, "Selecione o objeto de origem"),
                ModoDePedido::Objeto,
            )
        } else {
            Pergunta::nova(
                Pedido::novo(T::Selecao, "Selecione os objetos de destino"),
                ModoDePedido::Objetos,
            )
        }
    }

    pub(super) fn avancar_igualar(&mut self, ev: Evento) -> Saida {
        match (self.etapa, ev) {
            (0, Evento::Objeto { id, ponto, .. }) => {
                self.alvo = Some((id, ponto));
                self.etapa = 1;
                Saida::continua()
            }
            (1, Evento::Selecionados { ids, .. }) => {
                let Some((origem, _)) = self.alvo else {
                    return Saida::cancelar();
                };
                if ids.is_empty() {
                    return Saida::terminar();
                }
                Saida::terminar_com(Acao::Executar {
                    nome: "Igualar propriedades",
                    comandos: vec![Comando::IgualarPropriedades {
                        origem,
                        destinos: ids,
                        quais: QuaisPropriedades::default(),
                    }],
                })
            }
            _ => Saida::aviso("Clique no objeto."),
        }
    }

    pub(super) fn pergunta_array(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        let _ = ctx;
        if self.etapa == 0 {
            Pergunta::nova(
                Pedido::novo(T::Selecao, "Selecione objetos"),
                ModoDePedido::Objetos,
            )
        } else {
            Pergunta::nova(
                Pedido::novo(T::Opcao, "Tipo de arranjo")
                    .com_opcoes(&["Retangular", "Polar"])
                    .com_valor("R"),
                ModoDePedido::Opcao,
            )
        }
    }

    pub(super) fn avancar_array(&mut self, ev: Evento, _ctx: &ContextoDaMaquina<'_>) -> Saida {
        match (self.etapa, ev) {
            (0, Evento::Selecionados { ids, .. }) => {
                if ids.is_empty() {
                    return Saida {
                        avisos: vec!["Nada selecionado.".to_owned()],
                        ..Saida::cancelar()
                    };
                }
                self.ids = ids;
                self.etapa = 1;
                Saida::continua()
            }
            (1, Evento::Opcao(i)) => {
                self.verbo = Verbo::Cad(if i == 0 {
                    NomeDoComando::ArranjoRetangular
                } else {
                    NomeDoComando::ArranjoPolar
                });
                self.etapa = 1;
                Saida::continua()
            }
            (1, Evento::Enter) => {
                self.verbo = Verbo::Cad(NomeDoComando::ArranjoRetangular);
                Saida::continua()
            }
            _ => Saida::aviso("Escolha Retangular ou Polar."),
        }
    }

    pub(super) fn avancar_ordem_fixa(&mut self, ev: Evento) -> Saida {
        match ev {
            Evento::Selecionados { ids, .. } => {
                if ids.is_empty() {
                    return Saida::terminar();
                }
                let ordem = if self.verbo == Verbo::ParaFrente {
                    Ordem::ParaFrente
                } else {
                    Ordem::ParaTras
                };
                Saida::terminar_com(Acao::Executar {
                    nome: self.verbo.nome(),
                    comandos: vec![Comando::OrdemDeDesenho { ids, ordem }],
                })
            }
            _ => Saida::aviso("Selecione os objetos e tecle Enter."),
        }
    }

    /// Guarda o passo que uma operação gravou (a planta chama depois de cada `Executar` que
    /// mudou algo, com `Historico::id_do_topo`; `None` não guarda nada).
    pub fn contar_gravada(&mut self, id_do_passo: Option<u64>) {
        if let Some(id) = id_do_passo {
            self.gravadas.push(id);
        }
    }

    /// A operação gravada mais recente deste comando foi desfeita.
    pub fn descontar_gravada(&mut self) {
        self.gravadas.pop();
    }

    /// Aplica a mudança de memória que a máquina pediu (o que a [`Planta`](crate::planta::Planta)
    /// faz com [`Acao::Memoria`]).
    pub fn aplicar_memoria(
        mudanca: MudancaDeMemoria,
        memoria: &mut cad2d::comandos::MemoriaDosComandos,
    ) {
        match mudanca {
            MudancaDeMemoria::RaioDaConcordancia(r) => memoria.raio_concordancia = r,
            MudancaDeMemoria::AparaNaConcordancia(a) => memoria.aparar_na_concordancia = a,
            MudancaDeMemoria::DistanciasDoChanfro(a, b) => {
                memoria.chanfro_distancia1 = a;
                memoria.chanfro_distancia2 = b;
            }
        }
    }
}

/// A cor de um texto digitado: `porCamada`, `porBloco`, um índice ACI (1 a 255) ou `#RRGGBB`.
pub(super) fn cor_de_texto(t: &str) -> Result<CorDeEntidade, String> {
    let n = crate::planta::verbos::normalizar(t);
    match n.as_str() {
        "PORCAMADA" | "BYLAYER" => return Ok(CorDeEntidade::PorCamada),
        "PORBLOCO" | "BYBLOCK" => return Ok(CorDeEntidade::PorBloco),
        _ => {}
    }
    if let Some(hex) = t.trim().strip_prefix('#') {
        if hex.len() == 6
            && let Ok(v) = u32::from_str_radix(hex, 16)
        {
            return Ok(CorDeEntidade::Rgb(v));
        }
        return Err("Cor inválida: use #RRGGBB (por exemplo #FF8800).".to_owned());
    }
    match numero_de_texto(t) {
        Ok(v) if v.fract() == 0.0 && (1.0..=255.0).contains(&v) => Ok(CorDeEntidade::Aci(v as i32)),
        _ => Err(
            "Cor inválida: use um número de 1 a 255, #RRGGBB, porCamada ou porBloco.".to_owned(),
        ),
    }
}
