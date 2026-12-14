//! Pendência da B4 (Modo Arquitetura): a prancha que o caderno gerou e a pessoa editou é marcada
//! como editada **no mesmo passo** da edição, para a próxima geração não a substituir. A prancha
//! manual não ganha a marca.

use cad2d::caderno::{CAMPO_ORIGEM_CADERNO, ETIQUETA_EDITADO, ETIQUETA_GERADO};
use editor::Sessao;
use editor::prancha::operacoes;
use modelo::{FormatoDaPrancha, Id, Prancha, Projeto};

fn com_prancha(gerada: bool) -> (Sessao, Id<Prancha>) {
    let mut s = Sessao::com_projeto(Projeto::novo("Pendência B4"));
    let id = s.prancha_com(|e, m| {
        let id = e
            .criar_prancha(m, "Caderno", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap();
        if gerada {
            m.transacao("marcar como gerada", |tx| {
                tx.alterar(id, |p: &mut Prancha| {
                    p.carimbo
                        .campos
                        .insert(CAMPO_ORIGEM_CADERNO.to_owned(), ETIQUETA_GERADO.to_owned());
                })
            })
            .unwrap();
        }
        id
    });
    (s, id)
}

fn origem(s: &Sessao, id: Id<Prancha>) -> Option<String> {
    s.projeto()
        .obter(id)
        .and_then(|p| p.carimbo.campos.get(CAMPO_ORIGEM_CADERNO).cloned())
}

#[test]
fn editar_a_prancha_gerada_marca_como_editada() {
    let (mut s, id) = com_prancha(true);
    s.prancha_com(|_, m| operacoes::renomear_prancha(m, id, "Caderno ajustado").unwrap());
    assert_eq!(origem(&s, id).as_deref(), Some(ETIQUETA_EDITADO));
}

#[test]
fn editar_a_prancha_manual_nao_ganha_a_marca() {
    let (mut s, id) = com_prancha(false);
    s.prancha_com(|_, m| operacoes::renomear_prancha(m, id, "Manual ajustada").unwrap());
    assert_eq!(origem(&s, id), None);
}
