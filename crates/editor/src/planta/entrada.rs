//! O mouse e o teclado da planta: traduzem pixels e teclas em ponto, seleção, arrasto, zoom e
//! deslocar, e entregam à linha de comando e às máquinas o que elas pedem.

use cad2d::captura::Captura;
use cad2d::selecao::e_cruzada;
use modelo::{Entidade2D, Id, Ponto2D};

use super::comandos::contexto;
use super::maquina::{ContextoDaMaquina, Evento, ModoDePedido};
use super::modos::TeclaDeComando;
use super::quadro::{CaixaDeSelecao, GradeVisivel, MarcadorDeCaptura, Quadro};
use super::verbos::{ModoAlternavel, Verbo};
use super::visao::PontoDaTela;
use super::{BotaoDoMouse, Gesto, LIMIAR_DE_ARRASTO_PX, Mundo, Planta};
use crate::mouse::{AcaoCamera, Modificadores};

/// O que a captura achou, e de qual lado.
struct Achado {
    captura: Captura,
    do_desenho_livre: bool,
}

/// De onde veio o ponto capturado: a entidade do desenho livre e a da vista gerada (a captura
/// gerada, se ela venceu ou se o livre venceu com ela a até 1,0 mm). A cota ligada a objeto usa a
/// gerada.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct OrigemDoPonto {
    pub livre: Option<Id<Entidade2D>>,
    pub gerada: Option<Id<Entidade2D>>,
}

/// A origem da captura vencedora (ver [`OrigemDoPonto`]).
fn origem_da_captura(
    vencedora: &Achado,
    gerada: Option<(Ponto2D, Option<Id<Entidade2D>>)>,
) -> OrigemDoPonto {
    if vencedora.do_desenho_livre {
        let p = vencedora.captura.ponto;
        let perto = gerada
            .filter(|(q, _)| (q.x - p.x).hypot(q.y - p.y) <= 1.0)
            .and_then(|(_, e)| e);
        OrigemDoPonto {
            livre: vencedora.captura.entidade,
            gerada: perto,
        }
    } else {
        OrigemDoPonto {
            livre: None,
            gerada: vencedora.captura.entidade,
        }
    }
}

impl Planta {
    /// O tamanho da área da planta, em pixels.
    pub fn definir_tamanho(&mut self, largura: f64, altura: f64) {
        self.visao.definir_tamanho(largura, altura);
    }

    // ------------------------------------------------------------------ o ponto sob o cursor

    /// O que o cursor captura (nos dois lados: o desenho livre e a vista gerada) ou, sem captura,
    /// o cursor com o ortogonal, o polar e o salto. Com `gastar`, o passe digitado vale uma vez.
    pub(super) fn resolver_ponto(
        &mut self,
        mundo: &Mundo<'_>,
        cursor: Ponto2D,
        base: Option<Ponto2D>,
        gastar: bool,
    ) -> (Ponto2D, Option<MarcadorDeCaptura>, OrigemDoPonto) {
        self.garantir_caches(mundo);
        if let Some(b) = base
            && self.dinamica.ligada
            && self.dinamica.tem_travado()
        {
            return (
                self.dinamica.resolver(b, cursor),
                None,
                OrigemDoPonto::default(),
            );
        }
        // Com o ponto de instalação, a captura de objetos não entra: o ímã da ponta da parede levaria o
        // clique ao eixo e perderia o lado. O clique vale como veio.
        if matches!(
            self.comando_ativo(),
            Some(super::Verbo::PontoDeInstalacao | super::Verbo::Comanda | super::Verbo::Ligar)
        ) {
            if gastar {
                self.modos.entrada.cancelar_passe();
            }
            // A Comanda clica no cursor cru: a grade do salto não entra (a luz pode estar fora dela).
            let ponto = if matches!(
                self.comando_ativo(),
                Some(super::Verbo::Comanda | super::Verbo::Ligar)
            ) {
                cursor
            } else {
                self.modos.entrada.modos.restringir(base, cursor)
            };
            return (ponto, None, OrigemDoPonto::default());
        }
        let consulta = self
            .modos
            .entrada
            .consulta(cursor, self.visao.escala(), base);
        let livre = self
            .cache_livre
            .as_ref()
            .and_then(|(_, c)| c.fonte.capturar(&consulta))
            .map(|c| Achado {
                captura: c,
                do_desenho_livre: true,
            });
        let gerada = self
            .cache_gerada
            .as_ref()
            .and_then(|(_, v)| v.fonte.capturar(&consulta))
            .map(|c| Achado {
                captura: c,
                do_desenho_livre: false,
            });
        let gerada_ref = gerada
            .as_ref()
            .map(|g| (g.captura.ponto, g.captura.entidade));
        // O mais perto vence; no empate, o desenho livre (o que se edita).
        let melhor = match (livre, gerada) {
            (Some(a), Some(b)) => {
                if b.captura.distancia_px < a.captura.distancia_px {
                    Some(b)
                } else {
                    Some(a)
                }
            }
            (a, b) => a.or(b),
        };
        if gastar {
            self.modos.entrada.cancelar_passe();
        }
        match melhor {
            Some(a) => {
                let origem = origem_da_captura(&a, gerada_ref);
                (
                    a.captura.ponto,
                    Some(MarcadorDeCaptura {
                        tipo: a.captura.tipo,
                        ponto: a.captura.ponto,
                    }),
                    origem,
                )
            }
            None => (
                self.modos.entrada.modos.restringir(base, cursor),
                None,
                OrigemDoPonto::default(),
            ),
        }
    }

    pub(super) fn base_do_pedido(&self) -> Option<Ponto2D> {
        let m = self.maquina.as_ref()?;
        let ctx = contexto!(self);
        m.base(&ctx)
    }

    // ------------------------------------------------------------------ mouse

    /// O mouse andou até o pixel `px`.
    pub fn mover_mouse(&mut self, mundo: &mut Mundo<'_>, px: PontoDaTela, mods: Modificadores) {
        if !(px.0.is_finite() && px.1.is_finite()) {
            return;
        }
        let anterior_px = self.cursor_px;
        self.cursor_px = Some(px);
        let cur = self.visao.para_desenho(px);
        self.cursor = Some(cur);

        // Deslocar com o botão do meio (ou o que o esquema diz). Na planta não há órbita.
        if self.botoes.meio || self.botoes.direito {
            let acao = self.esquema.acao_de_arrasto(self.botoes, mods);
            if matches!(acao, AcaoCamera::Deslocar | AcaoCamera::Orbitar)
                && let Some(u) = self.ultimo_px_do_pan.or(anterior_px)
            {
                self.visao.deslocar_px(px.0 - u.0, px.1 - u.1);
                self.ultimo_px_do_pan = Some(px);
                // O ponto do desenho sob o cursor mudou.
                self.cursor = Some(self.visao.para_desenho(px));
                return;
            }
        }

        match self.gesto.clone() {
            Gesto::Esquerdo {
                inicio_px,
                arrastou,
                inicio,
                mods: m,
            } => {
                if !arrastou
                    && (px.0 - inicio_px.0).hypot(px.1 - inicio_px.1) > LIMIAR_DE_ARRASTO_PX
                {
                    self.gesto = Gesto::Esquerdo {
                        inicio_px,
                        inicio,
                        mods: m,
                        arrastou: true,
                    };
                }
            }
            Gesto::Alca { alca, .. } => {
                let (p, _, _) = self.resolver_ponto(mundo, cur, Some(alca.alca.ponto), false);
                self.gesto = Gesto::Alca { alca, destino: p };
            }
            Gesto::PontoDoModelo {
                ponto,
                apoio,
                inicio_px: ipx,
                inicio,
                arrastou,
                escopo,
                ..
            } => {
                // O cursor cru (sem captura de objetos); o ORTO, o POLAR e o SALTO valem sobre o
                // deslocamento, no `deslocamento_do_arrasto`.
                let arrastou =
                    arrastou || (px.0 - ipx.0).hypot(px.1 - ipx.1) > LIMIAR_DE_ARRASTO_PX;
                self.gesto = Gesto::PontoDoModelo {
                    ponto,
                    apoio,
                    inicio_px: ipx,
                    inicio,
                    atual: cur,
                    arrastou,
                    escopo,
                };
            }
            Gesto::MeioDoEletroduto {
                eletroduto,
                valor,
                a,
                b,
                inicio_px: ipx,
                inicio,
                arrastou,
                escopo,
                ..
            } => {
                let arrastou =
                    arrastou || (px.0 - ipx.0).hypot(px.1 - ipx.1) > LIMIAR_DE_ARRASTO_PX;
                self.gesto = Gesto::MeioDoEletroduto {
                    eletroduto,
                    valor,
                    a,
                    b,
                    inicio_px: ipx,
                    inicio,
                    atual: cur,
                    arrastou,
                    escopo,
                };
            }
            Gesto::Nenhum => {}
        }

        // O marcador e o destaque.
        let base = self.base_do_pedido();
        let pede_ponto = !matches!(
            self.modo_atual(),
            Some(
                ModoDePedido::Objetos
                    | ModoDePedido::Objeto
                    | ModoDePedido::Numero
                    | ModoDePedido::Texto
                    | ModoDePedido::Opcao
            )
        );
        let arrastando_ponto = matches!(
            self.gesto,
            Gesto::PontoDoModelo { .. } | Gesto::MeioDoEletroduto { .. }
        );
        if pede_ponto && !arrastando_ponto {
            let (p, marcador, _) = self.resolver_ponto(mundo, cur, base, false);
            self.marcador = marcador;
            self.ponto_corrente = Some(p);
        } else {
            self.marcador = None;
            self.ponto_corrente = Some(cur);
        }
        self.destaque = if self.modos.destaque && (self.maquina.is_none() || !pede_ponto) {
            self.entidade_em(mundo, cur)
        } else {
            None
        };
    }

    /// Um botão do mouse desceu em `px`.
    pub fn botao_baixo(
        &mut self,
        mundo: &mut Mundo<'_>,
        px: PontoDaTela,
        botao: BotaoDoMouse,
        mods: Modificadores,
    ) {
        self.mover_mouse(mundo, px, mods);
        let cur = self.visao.para_desenho(px);
        match botao {
            BotaoDoMouse::Esquerdo => {
                self.botoes.esquerdo = true;
                if self.maquina.is_none()
                    && !mods.shift
                    && let Some(alca) = self.alca_em(mundo, cur)
                {
                    self.gesto = Gesto::Alca {
                        destino: alca.alca.ponto,
                        alca,
                    };
                } else if !mods.shift
                    && let Some((ponto, escopo, apoio)) = self.ponto_para_arrastar(mundo, cur)
                {
                    self.gesto = Gesto::PontoDoModelo {
                        ponto,
                        apoio,
                        inicio_px: px,
                        inicio: cur,
                        atual: cur,
                        arrastou: false,
                        escopo,
                    };
                } else if !mods.shift
                    && let Some((eletroduto, valor, a, b, escopo)) =
                        self.meio_para_arrastar(mundo, cur)
                {
                    self.gesto = Gesto::MeioDoEletroduto {
                        eletroduto,
                        valor,
                        a,
                        b,
                        inicio_px: px,
                        inicio: cur,
                        atual: cur,
                        arrastou: false,
                        escopo,
                    };
                } else {
                    self.gesto = Gesto::Esquerdo {
                        inicio_px: px,
                        inicio: cur,
                        mods,
                        arrastou: false,
                    };
                }
            }
            BotaoDoMouse::Meio => {
                self.botoes.meio = true;
                self.ultimo_px_do_pan = Some(px);
            }
            BotaoDoMouse::Direito => {
                self.botoes.direito = true;
                self.ultimo_px_do_pan = Some(px);
            }
        }
    }

    /// Um botão do mouse subiu em `px`.
    pub fn botao_cima(
        &mut self,
        mundo: &mut Mundo<'_>,
        px: PontoDaTela,
        botao: BotaoDoMouse,
        mods: Modificadores,
    ) {
        let antes = self.cursor_px;
        self.mover_mouse(mundo, px, mods);
        let cur = self.visao.para_desenho(px);
        match botao {
            BotaoDoMouse::Esquerdo => {
                self.botoes.esquerdo = false;
                let gesto = std::mem::replace(&mut self.gesto, Gesto::Nenhum);
                match gesto {
                    Gesto::Alca { alca, destino } => {
                        if destino != alca.alca.ponto {
                            self.soltar_alca(mundo, &alca, destino);
                        }
                    }
                    Gesto::PontoDoModelo {
                        ponto,
                        apoio,
                        inicio,
                        atual,
                        arrastou,
                        escopo,
                        ..
                    } => {
                        if arrastou {
                            let d = self.deslocamento_do_arrasto(&apoio, inicio, atual);
                            self.soltar_ponto(mundo, ponto, escopo, &apoio, d);
                        } else {
                            self.clicar(mundo, cur, mods.shift);
                        }
                    }
                    Gesto::Esquerdo {
                        inicio,
                        arrastou,
                        mods: m,
                        ..
                    } => {
                        let shift = m.shift || mods.shift;
                        let modo = self.modo_atual();
                        let seleciona = matches!(modo, None | Some(ModoDePedido::Objetos));
                        if arrastou && seleciona {
                            self.arrasto_de_selecao(mundo, inicio, cur, shift);
                        } else {
                            self.clicar(mundo, cur, shift);
                        }
                    }
                    Gesto::MeioDoEletroduto {
                        eletroduto,
                        valor,
                        a,
                        b,
                        atual,
                        inicio,
                        arrastou,
                        escopo,
                        ..
                    } => {
                        if arrastou {
                            let corrigido = self.cursor_do_meio(a, b, valor.flecha, inicio, atual);
                            self.soltar_meio(mundo, eletroduto, &valor, (a, b), escopo, corrigido);
                        } else {
                            self.clicar(mundo, cur, mods.shift);
                        }
                    }
                    Gesto::Nenhum => {}
                }
            }
            BotaoDoMouse::Meio => {
                self.botoes.meio = false;
                self.ultimo_px_do_pan = None;
            }
            BotaoDoMouse::Direito => {
                let andou = self
                    .ultimo_px_do_pan
                    .zip(antes)
                    .is_some_and(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1) > LIMIAR_DE_ARRASTO_PX);
                self.botoes.direito = false;
                self.ultimo_px_do_pan = None;
                // Com comando ativo, o botão direito é Enter.
                if self.maquina.is_some() && !andou {
                    self.enter(mundo);
                }
            }
        }
    }

    /// Clique e solta no mesmo ponto do desenho (atalho para testes e automação).
    pub fn clicar_em(&mut self, mundo: &mut Mundo<'_>, ponto: Ponto2D, mods: Modificadores) {
        let px = self.visao.para_tela(ponto);
        self.botao_baixo(mundo, px, BotaoDoMouse::Esquerdo, mods);
        self.botao_cima(mundo, px, BotaoDoMouse::Esquerdo, mods);
    }

    /// Arrasta com o botão esquerdo de `a` a `b` (pontos do desenho).
    pub fn arrastar_de_a(
        &mut self,
        mundo: &mut Mundo<'_>,
        a: Ponto2D,
        b: Ponto2D,
        mods: Modificadores,
    ) {
        let (pa, pb) = (self.visao.para_tela(a), self.visao.para_tela(b));
        self.botao_baixo(mundo, pa, BotaoDoMouse::Esquerdo, mods);
        // Alguns passos no meio, como o mouse de verdade.
        for k in 1..=4 {
            let t = f64::from(k) / 4.0;
            let m = (pa.0 + (pb.0 - pa.0) * t, pa.1 + (pb.1 - pa.1) * t);
            self.mover_mouse(mundo, m, mods);
        }
        self.botao_cima(mundo, pb, BotaoDoMouse::Esquerdo, mods);
    }

    /// A roda do mouse: zoom no cursor.
    pub fn roda(&mut self, mundo: &mut Mundo<'_>, passos: f64, px: PontoDaTela) {
        let _ = mundo;
        // Na planta o zoom é sempre no cursor (o ponto sob o mouse fica parado).
        if let AcaoCamera::Aproximar { passos, .. } = self.esquema.acao_da_roda(passos) {
            self.visao.roda(passos, px);
            self.cursor = Some(self.visao.para_desenho(px));
        }
    }

    /// Duplo clique no botão do meio (no esquema AutoCAD: enquadrar tudo).
    pub fn duplo_clique_do_meio(&mut self, mundo: &Mundo<'_>) {
        if self.esquema.acao_de_duplo_clique_do_meio() == AcaoCamera::EnquadrarTudo {
            self.enquadrar_tudo(mundo);
        }
    }

    /// A ligação da ponta de cota a um objeto do projeto. Só com a máquina esperando a origem de
    /// uma cota. Usa a entidade da captura gerada (pela `origens` da vista) e a referência a até
    /// 1,0 mm. Sem ela a cota fica solta; com captura gerada, sai o aviso. Só vale em mm.
    fn objeto_da_cota(
        &mut self,
        mundo: &Mundo<'_>,
        origem: &OrigemDoPonto,
        ponto: Ponto2D,
    ) -> Option<modelo::LigacaoObjeto> {
        let espera = self
            .maquina
            .as_ref()
            .is_some_and(|m| m.espera_origem_de_cota());
        if !espera {
            return None;
        }
        let mm_ok = self
            .cache_livre
            .as_ref()
            .is_some_and(|(_, c)| (c.mm_por_unidade - 1.0).abs() <= 1e-9);
        // Só liga onde se religa: sem desenho livre ainda (o primeiro comando cria um) ou num desenho
        // de planta. Corte e outros desenhos não religam, então a cota fica solta.
        let pode_ligar = match self.desenho_livre(mundo.projeto) {
            None => true,
            Some(id) => mundo
                .projeto
                .desenhos()
                .obter(id)
                .is_some_and(|d| super::mundo::e_desenho_de_planta(mundo.projeto, d)),
        };
        let objeto = match origem.gerada {
            Some(ent) if mm_ok && pode_ligar => self
                .cache_gerada
                .as_ref()
                .and_then(|(_, v)| v.origens.get(&ent).copied())
                .and_then(|uuid| {
                    cad2d::vistas::ligacao_do_ponto_na_planta(mundo.projeto, uuid, ponto)
                }),
            _ => None,
        };
        // A cota se liga à entidade livre que tem ponto onde a pessoa clicou (ver `ligar`): aí não há o
        // que avisar. No meio de uma linha não há ponto, e a cota fica solta.
        let livre_liga = origem.livre.is_some_and(|id| {
            self.documento_livre(mundo.projeto)
                .zip(self.cache_livre.as_ref())
                .and_then(|(doc, (_, c))| c.indice.entidade(doc, id))
                .is_some_and(|e| cad2d::comandos::desenho::ligacao_na_entidade(e, ponto).is_some())
        });
        if origem.gerada.is_some() && objeto.is_none() && !livre_liga {
            self.linha.aviso("Cota solta: não acompanha o projeto.");
        }
        objeto
    }

    fn clicar(&mut self, mundo: &mut Mundo<'_>, cur: Ponto2D, shift: bool) {
        match self.modo_atual() {
            None => {
                self.selecionar_clicando(mundo, cur, shift);
            }
            Some(ModoDePedido::Ponto { base })
            | Some(ModoDePedido::Distancia { base })
            | Some(ModoDePedido::Angulo { base }) => {
                // Com a entrada dinâmica travada, a distância foi digitada: o clique só marca a direção.
                let digitado =
                    base.is_some() && self.dinamica.ligada && self.dinamica.tem_travado();
                let como = if digitado {
                    super::mover_movel::ComoVeioOPonto::Digitado
                } else {
                    super::mover_movel::ComoVeioOPonto::Mouse
                };
                let (p, _, origem) = self.resolver_ponto(mundo, cur, base, true);
                let objeto = self.objeto_da_cota(mundo, &origem, p);
                self.dar_ponto(mundo, p, origem.livre, objeto, como);
            }
            Some(ModoDePedido::Objetos) => {
                let msg = self.pendente_clicar(mundo, cur, shift);
                if !msg.is_empty() {
                    self.linha.info(msg);
                }
                self.pedir_de_novo();
            }
            Some(ModoDePedido::Objeto) => match self.entidade_em(mundo, cur) {
                Some(id) => {
                    self.alimentar(
                        mundo,
                        Evento::Objeto {
                            id,
                            ponto: cur,
                            shift,
                        },
                    );
                }
                None => self.linha.aviso("Não há objeto nesse ponto."),
            },
            Some(ModoDePedido::Numero | ModoDePedido::Texto | ModoDePedido::Opcao) => {
                self.linha.aviso("Digite a resposta na linha de comando.");
            }
        }
    }

    fn arrasto_de_selecao(&mut self, mundo: &mut Mundo<'_>, a: Ponto2D, b: Ponto2D, shift: bool) {
        if self.maquina.is_none() {
            self.selecionar_arrastando(mundo, a, b, shift);
        } else {
            let msg = self.pendente_arrastar(mundo, a, b, shift);
            if !msg.is_empty() {
                self.linha.info(msg);
            }
            self.pedir_de_novo();
        }
    }

    // ------------------------------------------------------------------ teclado

    /// Uma tecla de comando. As setas do histórico devolvem o texto para pôr na linha de comando.
    pub fn tecla(&mut self, mundo: &mut Mundo<'_>, tecla: TeclaDeComando) -> Option<String> {
        match tecla {
            TeclaDeComando::Enter | TeclaDeComando::Espaco => self.enter_com_dinamica(mundo),
            TeclaDeComando::Esc => self.esc(mundo),
            TeclaDeComando::Tab => self.dinamica.tab(),
            TeclaDeComando::Delete => {
                if self.maquina.is_none()
                    && !self.apagar_objetos_do_modelo(mundo)
                    && !self.selecao.esta_vazia()
                {
                    self.iniciar_verbo(
                        mundo,
                        Verbo::Cad(cad2d::comandos::NomeDoComando::Apagar),
                        None,
                    );
                }
            }
            TeclaDeComando::SetaCima => return self.linha.anterior().map(str::to_owned),
            TeclaDeComando::SetaBaixo => return self.linha.seguinte().map(str::to_owned),
            TeclaDeComando::F3 => self.tecla_de_modo(ModoAlternavel::Captura),
            TeclaDeComando::F7 => self.tecla_de_modo(ModoAlternavel::Grade),
            TeclaDeComando::F8 => self.tecla_de_modo(ModoAlternavel::Ortogonal),
            TeclaDeComando::F9 => self.tecla_de_modo(ModoAlternavel::Salto),
            TeclaDeComando::F10 => self.tecla_de_modo(ModoAlternavel::Polar),
            TeclaDeComando::F11 => self.tecla_de_modo(ModoAlternavel::Rastreamento),
            TeclaDeComando::F12 => self.tecla_de_modo(ModoAlternavel::EntradaDinamica),
            TeclaDeComando::CtrlA => {
                if matches!(self.modo_atual(), Some(ModoDePedido::Objetos)) {
                    if let Some(m) = self.palavra_de_selecao(mundo, "ALL") {
                        self.linha.info(m);
                    }
                } else if self.maquina.is_none() {
                    self.selecionar_tudo(mundo);
                }
            }
            TeclaDeComando::CtrlZ => {
                if self.maquina.is_some() {
                    self.alimentar_desfazer_passo(mundo);
                } else {
                    self.desfazer_do_projeto(mundo);
                }
            }
            TeclaDeComando::CtrlY => {
                if self.maquina.is_none() {
                    self.refazer_do_projeto(mundo);
                }
            }
            TeclaDeComando::CtrlW => {
                self.modos.ciclo_de_selecao = !self.modos.ciclo_de_selecao;
                self.linha.info(format!(
                    "Ciclo de seleção: {}.",
                    if self.modos.ciclo_de_selecao {
                        "ligado"
                    } else {
                        "desligado"
                    }
                ));
            }
        }
        None
    }

    fn tecla_de_modo(&mut self, m: ModoAlternavel) {
        self.trocar_modo(m);
        let ligado = self.modo_ligado(m);
        self.linha.info(format!(
            "{}: {}.",
            m.nome(),
            if ligado { "ligado" } else { "desligado" }
        ));
    }

    /// Ctrl+Z com comando ativo: desfaz o último passo gravado por ele (se gravou algum).
    fn alimentar_desfazer_passo(&mut self, mundo: &mut Mundo<'_>) {
        self.desfazer_passo_do_comando(
            mundo,
            "Termine ou cancele o comando (Esc) antes de desfazer.",
        );
    }

    fn esc(&mut self, mundo: &mut Mundo<'_>) {
        self.dinamica.limpar();
        let arrastava = matches!(
            self.gesto,
            Gesto::PontoDoModelo { .. } | Gesto::MeioDoEletroduto { .. }
        );
        if arrastava {
            self.gesto = Gesto::Nenhum;
            self.botoes.esquerdo = false;
        }
        if self.maquina.is_some() {
            self.alimentar(mundo, Evento::Esc);
            return;
        }
        // Esc no meio do arrasto de um ponto técnico ou da curva de um eletroduto só cancela o
        // arrasto: a seleção fica.
        if arrastava {
            return;
        }
        if !matches!(self.gesto, Gesto::Nenhum) {
            self.gesto = Gesto::Nenhum;
            self.botoes.esquerdo = false;
            return;
        }
        self.modos.entrada.cancelar_passe();
        self.selecao.limpar();
        // Na aba Planta, o Esc tira também a seleção do modelo (a mesma que a vista 3D mostra).
        if matches!(self.alvo, super::alvo::AlvoDaEdicao::Livre) {
            Self::limpar_selecao_do_modelo(mundo);
        }
        self.linha.pedir("Comando:");
    }

    fn enter_com_dinamica(&mut self, mundo: &mut Mundo<'_>) {
        let base = self.base_do_pedido();
        if let (Some(b), true) = (base, self.dinamica.ligada) {
            let digitando = self.dinamica.digitando();
            let travou = digitando && self.dinamica.confirmar();
            let todos = self.dinamica.travados_todos();
            if (travou && todos) || (!digitando && self.dinamica.tem_travado()) {
                let cur = self.cursor.unwrap_or(b);
                let p = self.dinamica.resolver(b, cur);
                self.dar_ponto(
                    mundo,
                    p,
                    None,
                    None,
                    super::mover_movel::ComoVeioOPonto::Digitado,
                );
                return;
            }
            if travou || digitando {
                return;
            }
        }
        self.enter(mundo);
    }

    /// Um caractere digitado na caixinha da entrada dinâmica (número, vírgula, ponto, sinal).
    pub fn digitar_na_dinamica(&mut self, c: char) {
        self.dinamica.digitar(c);
    }

    /// Backspace na caixinha da entrada dinâmica.
    pub fn apagar_na_dinamica(&mut self) {
        self.dinamica.apagar();
    }

    // ------------------------------------------------------------------ o quadro

    /// O que desenhar agora, por valor.
    pub fn quadro(&mut self, mundo: &Mundo<'_>) -> Quadro {
        self.garantir_caches(mundo);
        let base = self.base_do_pedido();
        let alca_arrastada = match &self.gesto {
            Gesto::Alca { alca, destino } => Some((*alca, *destino)),
            _ => None,
        };
        let ponto = self.ponto_corrente.or(self.cursor);
        let elastico = match (base, ponto) {
            (Some(b), Some(p)) if self.maquina.is_some() => Some((b, p)),
            _ => None,
        };
        let mut previa = match (&self.maquina, ponto) {
            (Some(m), Some(p)) => m.previa(p),
            _ => Vec::new(),
        };
        let mut marcador = self.marcador;
        let mut elastico = elastico;
        if matches!(
            self.gesto,
            Gesto::PontoDoModelo { .. } | Gesto::MeioDoEletroduto { .. }
        ) {
            marcador = None;
        }
        if let Gesto::PontoDoModelo {
            ponto,
            apoio,
            escopo,
            inicio,
            atual,
            arrastou: true,
            ..
        } = &self.gesto
        {
            previa = self.previa_do_ponto(mundo, *ponto, apoio, *escopo, *inicio, *atual);
        }
        if let Gesto::MeioDoEletroduto {
            a,
            b,
            valor,
            inicio,
            atual,
            arrastou: true,
            escopo,
            ..
        } = &self.gesto
        {
            let corrigido = self.cursor_do_meio(*a, *b, valor.flecha, *inicio, *atual);
            previa = self.previa_do_meio(*a, *b, *escopo, corrigido);
        }
        if let Some((alca, destino)) = alca_arrastada {
            previa = self.previa_da_alca(mundo, &alca, destino);
            elastico = Some((alca.alca.ponto, destino));
            marcador = None;
        }
        let caixa = match &self.gesto {
            Gesto::Esquerdo {
                inicio,
                arrastou: true,
                ..
            } if matches!(self.modo_atual(), None | Some(ModoDePedido::Objetos)) => {
                self.cursor.map(|c| CaixaDeSelecao {
                    a: *inicio,
                    b: c,
                    cruzada: e_cruzada(*inicio, c),
                })
            }
            _ => None,
        };
        let campos = match (base, self.cursor) {
            (Some(b), Some(c)) => self.dinamica.campos(Some(b), ponto.unwrap_or(c)),
            _ => Vec::new(),
        };
        let mut avisos: Vec<String> = self
            .cache_gerada
            .as_ref()
            .map(|(_, v)| v.avisos.clone())
            .unwrap_or_default();
        if let Some(e) = &self.erro_da_vista {
            avisos.push(e.clone());
        }
        let grade = self
            .modos
            .entrada
            .modos
            .grade_visivel
            .then(|| GradeVisivel {
                origem: Ponto2D::novo(0.0, 0.0),
                passo: self.modos.entrada.modos.passo,
            });
        let mut alcas = if alca_arrastada.is_some() || self.maquina.is_none() {
            self.alcas_visiveis(mundo)
        } else {
            Vec::new()
        };
        if self.maquina.is_none() {
            alcas.extend(self.alca_do_meio(mundo));
        }
        let desenho = self.cache_livre.as_ref().map_or_else(
            || std::sync::Arc::new(cad2d::exibicao::Exibicao::nova()),
            |(_, c)| std::sync::Arc::clone(&c.exibicao),
        );
        let sob_a_mira = match (self.modos.ciclo_de_selecao, self.cursor) {
            (true, Some(c)) if self.maquina.is_none() => self.entidades_na_mira(mundo, c),
            _ => Vec::new(),
        };
        Quadro {
            sob_a_mira,
            visao: self.visao,
            fundo: self
                .cache_gerada
                .as_ref()
                .map(|(_, v)| std::sync::Arc::clone(&v.exibicao)),
            desenho,
            selecionadas: self.selecao.ids().to_vec(),
            destacadas_do_modelo: self.destacadas_do_modelo(mundo),
            referencia: self.referencia_visivel(),
            destaque: self.destaque,
            marcador,
            elastico,
            previa,
            caixa,
            alcas,
            campos,
            grade,
            prompt: self.linha.prompt().to_owned(),
            cursor: self.cursor,
            avisos,
        }
    }
}
