//! Manutenção da ponte dentro de cada transação: o que some junto com um objeto que a ponte cita,
//! e a malha travada que fica na posição do encaixe. Roda na mudança da pessoa, antes da
//! numeração. Ao desfazer ou refazer não roda: o registro já traz tudo.

use crate::erro::Erro;
use crate::id::Id;
use crate::malha::ObjetoMalha;
use crate::movel::Movel;
use crate::objeto::{Alteracao, IdQualquer, Objeto};
use crate::ponte::{AlvoDaJustificativa, RefBloco, Remessa};
use crate::projeto::VistaProjeto;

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

    /// Rede de segurança do modelo do arquiteto, só na mudança da pessoa (ver `Projeto::transacao`).
    /// A malha que era a referência de uma remessa antes da transação e ainda é não muda recurso,
    /// escala, partes ocultas, nem entra em quarentena (nem ganha parte em quarentena). Tirar da
    /// quarentena, liberar, nome, ambiente, laudo, arquivo e posição passam. Malha inserida nesta
    /// transação não era referência antes, então passa.
    pub(super) fn validar_referencias_do_usuario(&self) -> Result<(), Erro> {
        for a in &self.diario {
            let Alteracao::Malhas(e) = a else {
                continue;
            };
            let Some(antes) = &e.antes else {
                continue;
            };
            let Some(atual) = self.projeto().malhas().obter(e.id) else {
                continue;
            };
            if self.era_referencia_antes(e.id)
                && self.projeto().remessa_da_malha(e.id).is_some()
                && muda_o_que_a_conferencia_le(antes, atual)
            {
                return Err(Erro::ReferenciaDoArquiteto { malha: e.id });
            }
        }
        Ok(())
    }

    /// Se a malha era a referência de uma remessa antes da transação. A remessa tocada nesta
    /// transação vale pelo "antes" do diário; a não tocada, pelo estado atual.
    fn era_referencia_antes(&self, malha: Id<ObjetoMalha>) -> bool {
        let nao_tocada = self
            .projeto()
            .remessas()
            .iter()
            .any(|(id, r)| r.malha == Some(malha) && !self.tocado(id));
        let tocada_antes = self.diario.iter().any(|a| {
            matches!(a, Alteracao::Remessas(e)
                if e.antes.as_ref().is_some_and(|r| r.malha == Some(malha)))
        });
        nao_tocada || tocada_antes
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

/// Se a mudança de uma malha que é referência de remessa mexe no que a conferência lê: recurso,
/// escala, partes ocultas, ou a quarentena (entrar, ou ganhar parte).
fn muda_o_que_a_conferencia_le(antes: &ObjetoMalha, atual: &ObjetoMalha) -> bool {
    atual.recurso != antes.recurso
        || atual.mm_por_unidade != antes.mm_por_unidade
        || atual.partes_ocultas != antes.partes_ocultas
        || (antes.quarentena.is_none() && atual.quarentena.is_some())
        || atual
            .partes_em_quarentena
            .iter()
            .any(|p| !antes.partes_em_quarentena.contains(p))
}

impl super::Tx<'_> {
    /// Desmarca o bloco de uma remessa, num passo só. Tira o bloco da lista da remessa e de todo item
    /// que o cita: item que fica sem bloco sai (a justificativa dele sai em `acertar_ponte`), e item
    /// que continua com outro bloco fica igual, só sem este. Não confere se o bloco estava marcado:
    /// quem chama decide se há o que desmarcar.
    pub fn desmarcar_bloco(&mut self, remessa: Id<Remessa>, bloco: u32) -> Result<(), Erro> {
        self.existente(remessa)?;
        let cita = |b: &RefBloco| b.remessa == remessa && b.bloco == bloco;
        let mut itens = Vec::new();
        for (id, item) in self.projeto().itens_da_ponte().iter() {
            if item.blocos.iter().any(cita) {
                let restam: Vec<RefBloco> =
                    item.blocos.iter().copied().filter(|b| !cita(b)).collect();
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
        self.alterar(remessa, |r| r.blocos_da_marcenaria.retain(|b| *b != bloco))?;
        Ok(())
    }
}

impl VistaProjeto<'_> {
    /// Quantos itens com móvel sairiam se este bloco fosse desmarcado: os que citam só este bloco e
    /// têm móvel. Os que continuam com outro bloco não contam.
    pub fn blocos_ligados_a_moveis(self, remessa: Id<Remessa>, bloco: u32) -> usize {
        self.itens_da_ponte()
            .iter()
            .filter(|(_, item)| {
                !item.moveis.is_empty()
                    && item
                        .blocos
                        .iter()
                        .all(|b| b.remessa == remessa && b.bloco == bloco)
            })
            .count()
    }
}
