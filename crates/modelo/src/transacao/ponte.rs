//! Manutenção da ponte dentro de cada transação: o que some junto com um objeto que a ponte cita,
//! e a malha travada que fica na posição do encaixe. Roda na mudança da pessoa, antes da
//! numeração. Ao desfazer ou refazer não roda: o registro já traz tudo.

use crate::erro::Erro;
use crate::id::Id;
use crate::movel::Movel;
use crate::objeto::{IdQualquer, Objeto};
use crate::ponte::{AlvoDaJustificativa, RefBloco, Remessa};

impl super::Tx<'_> {
    /// Se o objeto sumiu nesta transação: estava no diário e não existe mais.
    fn sumiu<T: Objeto>(&self, id: Id<T>) -> bool {
        let q = IdQualquer::de(id);
        !self.projeto().existe(q) && self.tocados.contains(&(q.tabela, q.id))
    }

    /// Se o objeto foi inserido ou alterado nesta transação.
    fn tocado<T: Objeto>(&self, id: Id<T>) -> bool {
        self.tocados.contains(&(T::TABELA, id.uuid()))
    }

    /// Mantém a ponte depois da mudança: tira do item o móvel que sumiu; tira a malha que sumiu da
    /// remessa; tira a justificativa cujo alvo sumiu ou deixou de ser marcenaria; e põe a malha
    /// travada na posição do encaixe, na conta da cota do nível. A justificativa de bloco que
    /// deixou de ser marcenaria só sai em silêncio se ela mesma não foi escrita nesta transação: se
    /// foi, fica, e a validação recusa a transação com o motivo (apagar sem aviso o que a pessoa
    /// acabou de escrever seria perda de dado).
    pub(super) fn acertar_ponte(&mut self) -> Result<(), Erro> {
        {
            let v = self.projeto();
            if v.remessas().is_empty()
                && v.itens_da_ponte().is_empty()
                && v.justificativas_da_ponte().is_empty()
            {
                return Ok(());
            }
        }

        let mut itens = Vec::new();
        for (id, item) in self.projeto().itens_da_ponte().iter() {
            let restam: Vec<Id<Movel>> = item
                .moveis
                .iter()
                .copied()
                .filter(|m| !self.sumiu(*m))
                .collect();
            if restam.len() != item.moveis.len() {
                itens.push((id, restam));
            }
        }
        for (id, restam) in itens {
            self.alterar(id, |item| item.moveis = restam)?;
        }

        let mut sem_malha: Vec<Id<Remessa>> = Vec::new();
        for (id, r) in self.projeto().remessas().iter() {
            if r.malha.is_some_and(|m| self.sumiu(m)) {
                sem_malha.push(id);
            }
        }
        for id in sem_malha {
            self.alterar(id, |r| r.malha = None)?;
        }

        let mut sem_alvo = Vec::new();
        for (id, j) in self.projeto().justificativas_da_ponte().iter() {
            let sumiu = match j.alvo {
                AlvoDaJustificativa::Item { item } => self.sumiu(item),
                AlvoDaJustificativa::Movel { movel } => self.sumiu(movel),
                AlvoDaJustificativa::Bloco { remessa, bloco } => {
                    self.sumiu(remessa)
                        || (!self.tocado(id)
                            && self
                                .projeto()
                                .remessas()
                                .obter(remessa)
                                .is_some_and(|r| !r.e_da_marcenaria(bloco)))
                }
            };
            if sumiu {
                sem_alvo.push(id);
            }
        }
        for id in sem_alvo {
            self.remover(id)?;
        }

        let mut posicoes = Vec::new();
        {
            let v = self.projeto();
            for (_, r) in v.remessas().iter() {
                if !r.travada {
                    continue;
                }
                let (Some(malha), Some(mut posicao)) = (r.malha, r.posicao_da_malha_na_obra())
                else {
                    continue;
                };
                let Some(objeto) = v.malhas().obter(malha) else {
                    continue;
                };
                posicao.translacao[2] -= v.cota_do_ambiente(objeto.ambiente);
                if objeto.posicao != posicao {
                    posicoes.push((malha, posicao));
                }
            }
        }
        for (malha, posicao) in posicoes {
            self.alterar(malha, |objeto| objeto.posicao = posicao)?;
        }
        Ok(())
    }

    /// Remove a remessa com o que depende dela: os blocos dela saem dos itens (item que fica sem
    /// bloco sai), quem a substituía passa a substituir o que ela substituía (ou fica sem
    /// substituição, se ela não substituía nada), a malha dela sai, e depois a remessa. As
    /// justificativas saem em `acertar_ponte`. Os recursos ficam (quem os tira é o editor).
    pub fn remover_remessa_em_cascata(&mut self, remessa: Id<Remessa>) -> Result<(), Erro> {
        let (malha, substitui) = {
            let r = self.existente(remessa)?;
            (r.malha, r.substitui)
        };
        let mut itens = Vec::new();
        for (id, item) in self.projeto().itens_da_ponte().iter() {
            if item.blocos.iter().any(|b| b.remessa == remessa) {
                let restam: Vec<RefBloco> = item
                    .blocos
                    .iter()
                    .copied()
                    .filter(|b| b.remessa != remessa)
                    .collect();
                itens.push((id, restam));
            }
        }
        for (id, restam) in itens {
            if restam.is_empty() {
                self.remover(id)?;
            } else {
                self.alterar(id, |item| item.blocos = restam)?;
            }
        }
        let substitutas: Vec<Id<Remessa>> = self
            .projeto()
            .remessas()
            .iter()
            .filter(|(_, r)| r.substitui == Some(remessa))
            .map(|(id, _)| id)
            .collect();
        for id in substitutas {
            self.alterar(id, |r| r.substitui = substitui)?;
        }
        if let Some(malha) = malha {
            self.remover(malha)?;
        }
        self.remover(remessa)?;
        Ok(())
    }
}
