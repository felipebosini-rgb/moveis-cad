//! A conferência da furação das ferragens no projeto: marcar (ou desmarcar) a conferência com a
//! ficha técnica em todas as cópias do mesmo código e da mesma regra, num passo só de desfazer, e
//! contar as cópias para a tela do catálogo.
//!
//! Só `conferido_em` muda. A regra e a revisão de cada cópia ficam como estão: a regra diferente
//! não recebe a marca (a ficha de uma furação não vale para outra), e a revisão não entra na
//! conta (cada computador tem o seu catálogo).
//!
//! A busca de cópia ([`copia_no_projeto`]) também fica aqui: a inserção de um móvel e a
//! troca de ferragem do catálogo precisam achar a cópia do projeto sem criar outra, mesmo quando
//! a marca de conferência é diferente.

use catalogo::mudancas_do_item;
use modelo::{Conferencia, Id, ItemFerragem, RegraFuracao, Tabela};

use super::Sessao;
use crate::movel::ErroEdicao;

/// Quantas cópias do projeto têm o código de uma ferragem do catálogo, e em que situação.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CopiasNoProjeto {
    /// Mesmo código e mesma regra, conferidas ou não.
    pub iguais: usize,
    /// Das `iguais`, as que ainda não têm conferência.
    pub iguais_sem_conferencia: usize,
    /// Mesmo código, mas regra de furação diferente.
    pub diferentes: usize,
    /// Das `diferentes`, as que já têm conferência (a marca vale para a regra que foi conferida,
    /// não para esta: a exportação usa as medidas da cópia).
    pub diferentes_conferidas: usize,
}

/// Duas ferragens são a mesma quando são iguais em tudo menos na conferência (`conferido_em`) e nos
/// códigos em outros sistemas (`codigos_externos`, ver `sessao::codigos_externos`): nenhum dos dois
/// muda a peça.
pub(crate) fn mesma_ferragem(a: &ItemFerragem, b: &ItemFerragem) -> bool {
    let mut a = a.clone();
    a.conferido_em = b.conferido_em.clone();
    a.codigos_externos = b.codigos_externos.clone();
    a == *b
}

/// A cópia do projeto que vale para a ferragem `i` (do catálogo): a igual em tudo; na falta, a
/// igual a menos da conferência e dos códigos em outros sistemas. Assim uma marca ou um código só no
/// catálogo, ou só na cópia, não faz uma segunda cópia da mesma ferragem.
pub(crate) fn copia_no_projeto(
    itens: &Tabela<ItemFerragem>,
    i: &ItemFerragem,
) -> Option<Id<ItemFerragem>> {
    itens
        .iter()
        .find(|(_, x)| *x == i)
        .or_else(|| itens.iter().find(|(_, x)| mesma_ferragem(x, i)))
        .map(|(id, _)| id)
}

impl Sessao {
    /// Quantas cópias do projeto têm o código e a regra dados (ver [`CopiasNoProjeto`]).
    pub fn copias_da_ferragem(&self, codigo: &str, regra: &RegraFuracao) -> CopiasNoProjeto {
        let mut c = CopiasNoProjeto::default();
        for (_, i) in self.projeto.itens_ferragem().iter() {
            if i.codigo != codigo {
                continue;
            }
            if i.regra == *regra {
                c.iguais += 1;
                if i.conferido_em.is_none() {
                    c.iguais_sem_conferencia += 1;
                }
            } else {
                c.diferentes += 1;
                if i.conferido_em.is_some() {
                    c.diferentes_conferidas += 1;
                }
            }
        }
        c
    }

    /// Se alguma cópia do projeto, do mesmo código que `item` (do catálogo), tem alguma mudança na
    /// ficha (`mudancas_do_item`: nome, regra, medidas e o resto que a ficha mostra). Revisão e
    /// conferência não contam: a tela usa isso para liberar "Atualizar no projeto".
    pub fn copia_diferente_do_catalogo(&self, item: &ItemFerragem) -> bool {
        self.projeto.itens_ferragem().iter().any(|(_, copia)| {
            copia.codigo == item.codigo && !mudancas_do_item(copia, item).is_empty()
        })
    }

    /// Põe (ou tira, com `None`) a conferência da furação em cada cópia do projeto com o código e a
    /// regra dados cuja conferência seja diferente. Tudo numa transação, num passo de desfazer
    /// ("Conferir a furação de X" ou "Desmarcar a conferência de X").
    ///
    /// Devolve quantas cópias mudaram. Nenhuma a mudar: `Ok(0)`, sem passo e sem marcar o projeto
    /// como alterado, mesmo em sessão somente leitura. Com alguma a mudar em sessão somente
    /// leitura: [`ErroEdicao::SomenteLeitura`].
    pub fn conferir_ferragem(
        &mut self,
        codigo: &str,
        regra: &RegraFuracao,
        conferencia: Option<Conferencia>,
    ) -> Result<usize, ErroEdicao> {
        let a_mudar: Vec<(Id<ItemFerragem>, String)> = self
            .projeto
            .itens_ferragem()
            .iter()
            .filter(|(_, i)| {
                i.codigo == codigo && i.regra == *regra && i.conferido_em != conferencia
            })
            .map(|(id, i)| (id, i.nome.clone()))
            .collect();
        let Some((_, nome)) = a_mudar.first().cloned() else {
            return Ok(0);
        };
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let titulo = if conferencia.is_some() {
            format!("Conferir a furação de {nome}")
        } else {
            format!("Desmarcar a conferência de {nome}")
        };
        let ids: Vec<Id<ItemFerragem>> = a_mudar.iter().map(|(id, _)| *id).collect();
        let (_, registro) = self
            .projeto
            .transacao(&titulo, |tx| {
                for id in &ids {
                    tx.alterar(*id, |i| i.conferido_em = conferencia.clone())?;
                }
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        Ok(ids.len())
    }
}
