//! As operações da planta sobre o **objeto do modelo** selecionado (a seleção da sessão, a mesma
//! da vista 3D): apagar. Cada uma é uma transação do projeto, ou seja, um passo de desfazer.
//!
//! A seleção do modelo vem do [`Mundo`] ([`Mundo::selecao_do_modelo`]). Só os tipos que a planta
//! desenha e edita entram aqui; chapa, decoração e luminária (objetos do 3D) ficam para a vista 3D.

use modelo::Tx;

use super::{Mundo, Planta};
use crate::selecao::Item;

/// Os objetos do modelo que a planta apaga (os da seleção da sessão que ela desenha).
pub(super) fn itens_apagaveis(mundo: &Mundo<'_>) -> Vec<Item> {
    mundo
        .selecao_do_modelo
        .as_deref()
        .map(|s| {
            s.itens()
                .filter(|i| {
                    matches!(
                        i,
                        Item::Parede(_)
                            | Item::Abertura(_)
                            | Item::Movel(_)
                            | Item::Pilar(_)
                            | Item::Viga(_)
                            | Item::Laje(_)
                            | Item::Escada(_)
                            | Item::Ponto(_)
                            | Item::Cobertura(_)
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Apaga um objeto na transação. A parede leva as aberturas e os pontos apoiados nela (cascata do
/// modelo), e solta os móveis encostados.
fn apagar_no_tx(tx: &mut Tx<'_>, item: Item) -> Result<(), modelo::Erro> {
    match item {
        Item::Parede(p) => tx.remover_parede_em_cascata(p),
        Item::Movel(m) => tx.remover_movel_em_cascata(m),
        Item::Abertura(a) => tx.remover(a).map(|_| ()),
        Item::Pilar(p) => tx.remover(p).map(|_| ()),
        Item::Viga(v) => tx.remover(v).map(|_| ()),
        Item::Laje(l) => tx.remover(l).map(|_| ()),
        Item::Escada(e) => tx.remover(e).map(|_| ()),
        Item::Ponto(p) => tx.remover(p).map(|_| ()),
        Item::Cobertura(c) => tx.remover(c).map(|_| ()),
        Item::Chapa(_) | Item::Decoracao(_) | Item::Luminaria(_) => Ok(()),
    }
}

/// Nome do tipo do objeto, para o passo de desfazer ("Apagar parede").
fn nome_do_tipo(item: Item) -> &'static str {
    match item {
        Item::Parede(_) => "parede",
        Item::Abertura(_) => "abertura",
        Item::Movel(_) => "móvel",
        Item::Pilar(_) => "pilar",
        Item::Viga(_) => "viga",
        Item::Laje(_) => "laje",
        Item::Escada(_) => "escada",
        Item::Ponto(_) => "ponto",
        Item::Cobertura(_) => "cobertura",
        Item::Chapa(_) | Item::Decoracao(_) | Item::Luminaria(_) => "objeto",
    }
}

impl Planta {
    /// Apaga os objetos do modelo selecionados, num passo só de desfazer. Devolve `false` se não
    /// havia nenhum (aí quem chama segue com o desenho livre).
    pub(super) fn apagar_objetos_do_modelo(&mut self, mundo: &mut Mundo<'_>) -> bool {
        let itens = itens_apagaveis(mundo);
        if itens.is_empty() {
            return false;
        }
        let nome = match itens.as_slice() {
            [unico] => format!("Apagar {}", nome_do_tipo(*unico)),
            muitos => format!("Apagar {} objetos", muitos.len()),
        };
        let quantos = itens.len();
        match mundo.transacao(&nome, |tx| {
            for item in &itens {
                apagar_no_tx(tx, *item)?;
            }
            Ok(())
        }) {
            Ok(()) => {
                self.mudancas += 1;
                self.linha.info(format!("{quantos} objeto(s) apagado(s)."));
            }
            Err(e) => self.linha.erro(e),
        }
        true
    }
}
