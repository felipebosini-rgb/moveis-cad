//! O modelo do arquiteto: a malha que é a referência de uma remessa (`Projeto::remessa_da_malha`).
//! A conferência depende dele como chegou, então os caminhos de edição o recusam antes de qualquer
//! trabalho. Travada (`Projeto::remessa_travada_da_malha`) quer dizer presa ao encaixe: não se move
//! nem se gira por número, nem se arrasta. Referência destravada aceita arrasto, número e giro.

use std::collections::BTreeSet;

use modelo::{Id, ObjetoMalha, Recurso, Remessa, Transformacao};

use super::encaixar::ErroDeEncaixar;
use super::{ErroQuarentena, Sessao};

/// Texto do erro quando a remessa não tem desenho no projeto.
const SEM_DESENHO: &str = "o desenho do modelo do arquiteto não está no projeto";

/// O que tirar do modelo do arquiteto: só o desenho (a remessa fica, sem imagem) ou tudo (a remessa
/// e os recursos que só ela usa).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TirarDoArquiteto {
    SoODesenho,
    Tudo,
}

/// Texto da recusa de referência (quarentena, fusível, corrigir, trocar, reduzir, simplificar).
pub(crate) const TEXTO_DO_ARQUITETO: &str = "este é o modelo do arquiteto, e a conferência depende dele como chegou. Peça ao arquiteto um arquivo novo e importe de novo.";

impl Sessao {
    /// Se a malha é a referência de uma remessa (o modelo do arquiteto).
    pub fn e_do_arquiteto(&self, malha: Id<ObjetoMalha>) -> bool {
        self.projeto.remessa_da_malha(malha).is_some()
    }

    /// Se a malha é a referência de uma remessa travada no encaixe.
    pub fn referencia_travada(&self, malha: Id<ObjetoMalha>) -> bool {
        self.projeto.remessa_travada_da_malha(malha).is_some()
    }

    /// As malhas que não são o modelo do arquiteto, na mesma ordem.
    pub fn sem_as_do_arquiteto(&self, malhas: &[Id<ObjetoMalha>]) -> Vec<Id<ObjetoMalha>> {
        malhas
            .iter()
            .copied()
            .filter(|m| !self.e_do_arquiteto(*m))
            .collect()
    }

    /// O texto da recusa se alguma das malhas é o modelo do arquiteto; `None` se nenhuma é.
    pub fn recusa_do_arquiteto(&self, malhas: &[Id<ObjetoMalha>]) -> Option<&'static str> {
        malhas
            .iter()
            .any(|m| self.e_do_arquiteto(*m))
            .then_some(TEXTO_DO_ARQUITETO)
    }

    /// Recusa a operação se alguma das malhas é o modelo do arquiteto.
    pub(crate) fn recusar_se_do_arquiteto(
        &self,
        malhas: &[Id<ObjetoMalha>],
    ) -> Result<(), ErroQuarentena> {
        match self.recusa_do_arquiteto(malhas) {
            Some(texto) => Err(ErroQuarentena::Invalido(texto.into())),
            None => Ok(()),
        }
    }

    /// Destrava a remessa: a malha fica onde está, com o encaixe. Passo `Destravar <nome>`. Já
    /// destravada, nada (fora do histórico).
    pub fn destravar_do_arquiteto(&mut self, remessa: Id<Remessa>) -> Result<(), ErroDeEncaixar> {
        self.cancelar_arrasto_decoracao();
        let (nome, travada) = {
            let r = self
                .projeto
                .remessas()
                .obter(remessa)
                .ok_or(ErroDeEncaixar::RemessaInexistente)?;
            (r.arquivo.nome.clone(), r.travada)
        };
        if !travada {
            return Ok(());
        }
        let texto = format!("Destravar {nome}");
        self.aplicar_no_projeto(|p| {
            p.transacao(&texto, |tx| tx.alterar(remessa, |m| m.travada = false))
        })
        .map_err(ErroDeEncaixar::Falhou)?;
        self.mostrar_modelo_do_arquiteto = true;
        self.mensagem = format!("Destravado: {nome}");
        Ok(())
    }

    /// Trava a remessa no lugar atual: o encaixe passa a ser a posição da malha na obra desfeita do
    /// deslocamento (`posicao ∘ translação(−deslocamento)`), e a malha não se move. Passo
    /// `Travar <nome>`. Sem desenho, erro.
    pub fn travar_do_arquiteto(&mut self, remessa: Id<Remessa>) -> Result<(), ErroDeEncaixar> {
        self.cancelar_arrasto_decoracao();
        let (nome, deslocamento, malha) = {
            let r = self
                .projeto
                .remessas()
                .obter(remessa)
                .ok_or(ErroDeEncaixar::RemessaInexistente)?;
            (r.arquivo.nome.clone(), r.deslocamento, r.malha)
        };
        let malha = malha
            .filter(|m| self.projeto.malhas().contem(*m))
            .ok_or_else(|| ErroDeEncaixar::Falhou(SEM_DESENHO.into()))?;
        let encaixe = {
            let vista = self.projeto.vista();
            let objeto = vista
                .malhas()
                .obter(malha)
                .ok_or_else(|| ErroDeEncaixar::Falhou(SEM_DESENHO.into()))?;
            vista
                .posicao_da_malha_na_obra(objeto)
                .compor(&Transformacao::translacao(
                    -deslocamento.x,
                    -deslocamento.y,
                    -deslocamento.z,
                ))
        };
        let ja_travada = self
            .projeto
            .remessas()
            .obter(remessa)
            .is_some_and(|r| r.travada && r.encaixe == Some(encaixe));
        if ja_travada {
            return Ok(());
        }
        let texto = format!("Travar {nome}");
        self.aplicar_no_projeto(|p| {
            p.transacao(&texto, |tx| {
                tx.alterar(remessa, |m| {
                    m.encaixe = Some(encaixe);
                    m.travada = true;
                })
            })
        })
        .map_err(ErroDeEncaixar::Falhou)?;
        self.mostrar_modelo_do_arquiteto = true;
        self.mensagem = format!("Travado: {nome}");
        Ok(())
    }

    /// Tira o desenho (ou o projeto inteiro) do arquiteto, num passo só. Os recursos que ficaram sem
    /// uso saem junto (regra de `excluir_blocos`). Passos `Tirar o desenho do arquiteto: <nome>` e
    /// `Tirar o projeto do arquiteto: <nome>`.
    pub fn tirar_do_arquiteto(
        &mut self,
        remessa: Id<Remessa>,
        o_que: TirarDoArquiteto,
    ) -> Result<(), ErroDeEncaixar> {
        self.cancelar_arrasto_decoracao();
        let (nome, malha, indice) = {
            let r = self
                .projeto
                .remessas()
                .obter(remessa)
                .ok_or(ErroDeEncaixar::RemessaInexistente)?;
            (r.arquivo.nome.clone(), r.malha, r.indice)
        };
        let mut candidatos: BTreeSet<Id<Recurso>> = BTreeSet::new();
        if let Some(objeto) = malha.and_then(|m| self.projeto.malhas().obter(m)) {
            candidatos.insert(objeto.recurso);
            if let Some(original) = objeto.recurso_original {
                candidatos.insert(original);
            }
        }
        if o_que == TirarDoArquiteto::Tudo {
            candidatos.insert(indice);
        }
        let candidatos: Vec<Id<Recurso>> = candidatos.into_iter().collect();
        let texto = match o_que {
            TirarDoArquiteto::SoODesenho => format!("Tirar o desenho do arquiteto: {nome}"),
            TirarDoArquiteto::Tudo => format!("Tirar o projeto do arquiteto: {nome}"),
        };
        if o_que == TirarDoArquiteto::SoODesenho && malha.is_none() {
            return Err(ErroDeEncaixar::Falhou(SEM_DESENHO.into()));
        }
        self.aplicar_no_projeto(|p| {
            p.transacao(&texto, move |tx| {
                match (o_que, malha) {
                    (TirarDoArquiteto::SoODesenho, Some(m)) => {
                        tx.remover(m)?;
                    }
                    (TirarDoArquiteto::Tudo, _) => tx.remover_remessa_em_cascata(remessa)?,
                    (TirarDoArquiteto::SoODesenho, None) => {}
                }
                for id in candidatos {
                    if crate::peso::recurso_sem_uso::recurso_sem_uso(tx.projeto(), id) {
                        tx.remover(id)?;
                    }
                }
                Ok(())
            })
        })
        .map_err(ErroDeEncaixar::Falhou)?;
        self.selecao.limpar();
        self.mensagem = format!("Tirado do arquiteto: {nome}");
        Ok(())
    }
}
