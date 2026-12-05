//! `ZOOM`, `PAN` e `SELECT`: os comandos que mexem na vista e na seleção, não no desenho.

use cad2d::comandos::{Pedido, TipoDePedido, numero_em_texto};

use super::{
    Acao, ContextoDaMaquina, Destino, Evento, Maquina, ModoDePedido, PedidoDeZoom, Pergunta, Saida,
};
use crate::planta::linha::numero_de_texto;

type T = TipoDePedido;

const OPCOES_DO_ZOOM: &[&str] = &["Tudo", "Extensão", "Janela", "Anterior", "Objeto"];

impl Maquina {
    pub(super) fn pergunta_zoom(&self) -> Pergunta {
        Pergunta::nova(
            Pedido::novo(T::Ponto, "Canto da janela, fator de escala (nX) ou")
                .com_opcoes(OPCOES_DO_ZOOM)
                .com_valor("Extensão"),
            ModoDePedido::Ponto { base: None },
        )
    }

    pub(super) fn avancar_zoom(&mut self, ev: Evento, _ctx: &ContextoDaMaquina<'_>) -> Saida {
        let pedido = |p: PedidoDeZoom| Saida::terminar_com(Acao::Zoom(p));
        match ev {
            Evento::Enter => pedido(PedidoDeZoom::Extensao),
            Evento::Opcao(i) => match OPCOES_DO_ZOOM.get(i).copied() {
                Some("Tudo" | "Extensão") => pedido(PedidoDeZoom::Extensao),
                Some("Anterior") => pedido(PedidoDeZoom::Anterior),
                Some("Objeto") => pedido(PedidoDeZoom::Objeto),
                Some("Janela") => self.perguntar(
                    Destino::JanelaDoZoom,
                    Pergunta::nova(
                        Pedido::novo(T::Ponto, "Primeiro canto da janela"),
                        ModoDePedido::Ponto { base: None },
                    ),
                ),
                _ => Saida::continua(),
            },
            Evento::Ponto { ponto, .. } => {
                self.pts.push(ponto);
                self.perguntar(
                    Destino::JanelaDoZoom,
                    Pergunta::nova(
                        Pedido::novo(T::Ponto, "Canto oposto da janela"),
                        ModoDePedido::Ponto { base: Some(ponto) },
                    ),
                )
            }
            Evento::Numero(v) => self.zoom_por_fator(v),
            Evento::Texto(t) => {
                // `2x`, `0,5x`: o fator com o `x` do AutoCAD.
                let sem_x = t.trim().trim_end_matches(['x', 'X']);
                match numero_de_texto(sem_x) {
                    Ok(v) => self.zoom_por_fator(v),
                    Err(_) => Saida::aviso("Use um fator (2, 0,5x) ou uma das opções."),
                }
            }
            _ => Saida::aviso("Use um fator ou uma das opções."),
        }
    }

    fn zoom_por_fator(&mut self, v: f64) -> Saida {
        if !(v.is_finite() && v > 0.0) {
            return Saida::aviso(format!(
                "O fator de zoom precisa ser maior que zero (recebi {}).",
                numero_em_texto(v)
            ));
        }
        Saida::terminar_com(Acao::Zoom(PedidoDeZoom::Fator(v)))
    }

    pub(super) fn pergunta_pan(&self) -> Pergunta {
        if self.pts.is_empty() {
            Pergunta::nova(
                Pedido::novo(T::Ponto, "Ponto base ou deslocamento"),
                ModoDePedido::Ponto { base: None },
            )
        } else {
            Pergunta::nova(
                Pedido::novo(T::Ponto, "Segundo ponto"),
                ModoDePedido::Ponto {
                    base: self.pts.first().copied(),
                },
            )
        }
    }

    pub(super) fn avancar_pan(&mut self, ev: Evento) -> Saida {
        match ev {
            Evento::Ponto { ponto, .. } => {
                if let Some(&a) = self.pts.first() {
                    self.pts.clear();
                    return Saida::terminar_com(Acao::DeslocarVista(a, ponto));
                }
                self.pts.push(ponto);
                Saida::continua()
            }
            Evento::Enter => Saida::terminar(),
            _ => Saida::aviso("Marque um ponto."),
        }
    }

    pub(super) fn avancar_selecionar(&mut self, ev: Evento) -> Saida {
        match ev {
            Evento::Selecionados { ids, .. } => Saida::terminar_com(Acao::DefinirSelecao(ids)),
            Evento::Enter => Saida::terminar(),
            _ => Saida::aviso("Selecione objetos e tecle Enter."),
        }
    }
}
