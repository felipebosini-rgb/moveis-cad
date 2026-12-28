//! Encostar um móvel ao lado de outro, sem tela (contrato W3). A conta fica em
//! [`crate::encaixe_ao_lado`]; aqui se junta os dados do projeto, e a gravação é um passo só de
//! desfazer, "Encostar <móvel> no móvel ao lado".

use modelo::{Id, Movel};

use super::Sessao;
use crate::encaixe_ao_lado::{Encosto, LadoDoVizinho, MovelQueEncosta, OutroMovel, preferido};
use crate::movel::ErroEdicao;

/// Só o móvel de um trecho, sem canto, encosta ou serve de vizinho.
fn e_de_um_trecho(movel: &Movel) -> bool {
    movel
        .receita
        .as_ref()
        .is_some_and(|r| r.trechos.len() == 1 && r.cantos.is_empty())
}

/// Candidato a vizinho: de um trecho, sem canto, e de pé.
fn e_candidato(movel: &Movel) -> bool {
    e_de_um_trecho(movel) && movel.posicao.rotacao[2][2] > 1.0 - 1e-6
}

impl Sessao {
    /// Os encostos do móvel a cada lado dos vizinhos do mesmo ambiente (dois por vizinho). Vazio se
    /// o móvel não existe, não é de um trecho sem canto, ou não há vizinho que sirva.
    pub fn encostos_ao_lado(&self, movel: Id<Movel>) -> Vec<Encosto> {
        let Some(m) = self.projeto.obter(movel) else {
            return Vec::new();
        };
        if !e_de_um_trecho(m) {
            return Vec::new();
        }
        let Some(caixa) = self.caixa_do_encaixe(movel) else {
            return Vec::new();
        };
        let outros: Vec<OutroMovel> = self
            .projeto
            .moveis()
            .iter()
            .filter(|(id, o)| *id != movel && o.ambiente == m.ambiente)
            .filter_map(|(id, o)| {
                Some(OutroMovel {
                    movel: id,
                    numero: o.numero,
                    rotulo: self.nome_com_numero(id),
                    caixa: self.caixa_do_encaixe(id)?,
                    posicao: o.posicao,
                    encostado_em: o.encostado_em,
                    candidato: e_candidato(o),
                })
            })
            .collect();
        let (paredes, aberturas) = self.paredes_e_aberturas_do_encaixe(m.ambiente);
        let do_movel = MovelQueEncosta {
            caixa: &caixa,
            posicao: &m.posicao,
        };
        crate::encaixe_ao_lado::encostos_ao_lado(&paredes, &aberturas, &outros, &do_movel)
    }

    /// Por que não há onde encostar o móvel, para o botão apagado e para a recusa; `None` quando há
    /// pelo menos um encosto (ou o móvel não existe).
    pub fn motivo_sem_encosto(&self, movel: Id<Movel>) -> Option<&'static str> {
        let lista = self.encostos_ao_lado(movel);
        self.frase_sem_encosto(movel, &lista)
    }

    /// A frase de [`Self::motivo_sem_encosto`], dada a lista de encostos já calculada. Só a frase
    /// de quem não tem encosto; `None` com encosto ou com o móvel inexistente.
    fn frase_sem_encosto(&self, movel: Id<Movel>, lista: &[Encosto]) -> Option<&'static str> {
        let m = self.projeto.obter(movel)?;
        if !e_de_um_trecho(m) {
            return Some("só para móvel de um trecho");
        }
        if !lista.is_empty() {
            return None;
        }
        let tem_outro = self
            .projeto
            .moveis()
            .iter()
            .any(|(id, o)| id != movel && o.ambiente == m.ambiente);
        Some(if tem_outro {
            "nenhum móvel do ambiente serve de vizinho"
        } else {
            "o ambiente não tem outro móvel"
        })
    }

    /// O encosto que "Encostar no móvel ao lado" usa (ver [`crate::encaixe_ao_lado::preferido`]).
    pub fn encosto_preferido(&self, movel: Id<Movel>) -> Option<Encosto> {
        let ja_na_parede = self.projeto.obter(movel)?.encostado_em.is_some();
        let lista = self.encostos_ao_lado(movel);
        preferido(&lista, ja_na_parede).cloned()
    }

    /// Encosta o móvel no lado `lado` do vizinho `vizinho`: troca `posicao` e `encostado_em` num
    /// passo só de desfazer, "Encostar <móvel> no móvel ao lado". Se nem a posição nem a parede
    /// mudam, não cria passo e devolve o encosto com a mensagem de que já está encostado. Não mexe
    /// nas chapas do móvel.
    pub fn encostar_ao_lado(
        &mut self,
        movel: Id<Movel>,
        vizinho: Id<Movel>,
        lado: LadoDoVizinho,
    ) -> Result<Encosto, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(movel)
            .cloned()
            .ok_or(ErroEdicao::MovelInexistente)?;
        if !e_de_um_trecho(&atual) {
            return Err(ErroEdicao::Encaixe("só para móvel de um trecho".into()));
        }
        let lista = self.encostos_ao_lado(movel);
        if let Some(frase) = self.frase_sem_encosto(movel, &lista) {
            return Err(ErroEdicao::Encaixe(frase.into()));
        }
        let encosto = lista
            .into_iter()
            .find(|e| e.vizinho == vizinho && e.lado == lado)
            .ok_or_else(|| {
                ErroEdicao::Encaixe("não há esse lado para encostar (os móveis mudaram)".into())
            })?;
        let nome = atual.nome.clone();
        let mesma_posicao = (0..3)
            .all(|i| (encosto.posicao.translacao[i] - atual.posicao.translacao[i]).abs() <= 1e-6)
            && (0..3).all(|i| {
                (0..3).all(|j| {
                    (encosto.posicao.rotacao[i][j] - atual.posicao.rotacao[i][j]).abs() <= 1e-6
                })
            });
        if mesma_posicao && atual.encostado_em == encosto.parede {
            self.mensagem = format!("{nome} já está encostado nesse lado.");
            return Ok(encosto);
        }
        let nome_do_passo = format!("Encostar {nome} no móvel ao lado");
        let mut novo = atual;
        novo.posicao = encosto.posicao;
        novo.encostado_em = encosto.parede;
        let (_, registro) = self
            .projeto
            .transacao(&nome_do_passo, |tx| {
                tx.substituir(movel, novo)?;
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = nome_do_passo;
        Ok(encosto)
    }
}
