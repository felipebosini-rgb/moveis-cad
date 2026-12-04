//! Transação: o único caminho para alterar o projeto.

use std::collections::{BTreeSet, HashSet};

use crate::ambiente::{Ambiente, Parede};
use crate::apresentacao::DonoDesenho;
use crate::aviso::RefObjeto;
use crate::chapa::Chapa;
use crate::erro::Erro;
use crate::id::Id;
use crate::movel::{FerragemAplicada, Movel};
use crate::objeto::{Alteracao, IdQualquer, Objeto};
use crate::projeto::{Meta, Projeto};
use crate::registro::{ChaveObjeto, Entrada, Registro, chave_de};
use crate::usinagem::OrigemUsinagem;
use crate::validacao;

impl Projeto {
    /// Executa `f` como uma transação.
    ///
    /// Dentro do fecho, o [`Tx`] lê o estado atual e insere, altera e remove objetos de
    /// qualquer tabela. Ao final o projeto inteiro é validado. Se o fecho devolver erro ou a
    /// validação falhar, **o projeto volta exatamente ao estado anterior** e o erro é
    /// devolvido. Em caso de sucesso devolve o resultado do fecho e o [`Registro`] com uma
    /// entrada por objeto alterado (primeiro "antes", último "depois"); objeto tocado que
    /// terminou igual não entra no registro.
    ///
    /// Se o fecho entrar em pânico, o estado do projeto não é garantido.
    pub fn transacao<R>(
        &mut self,
        nome: &str,
        f: impl FnOnce(&mut Tx<'_>) -> Result<R, Erro>,
    ) -> Result<(R, Registro), Erro> {
        let mut tx = Tx {
            projeto: self,
            diario: Vec::new(),
            tocados: HashSet::new(),
        };
        match f(&mut tx).and_then(|r| tx.validar().map(|()| r)) {
            Ok(r) => Ok((r, tx.concluir(nome))),
            Err(e) => {
                tx.reverter();
                Err(e)
            }
        }
    }
}

/// Acesso de escrita ao projeto durante uma transação. Ver [`Projeto::transacao`].
///
/// As operações são genéricas pelo tipo do objeto: `tx.inserir(chapa)`,
/// `tx.alterar(id_movel, |m| m.nome = ...)`, `tx.remover(id_parede)`.
pub struct Tx<'p> {
    projeto: &'p mut Projeto,
    /// Uma alteração por objeto tocado, com o "antes" da primeira vez.
    diario: Vec<Alteracao>,
    tocados: HashSet<ChaveObjeto>,
}

impl Tx<'_> {
    /// O projeto no estado atual (com as mudanças já feitas nesta transação).
    pub fn projeto(&self) -> &Projeto {
        self.projeto
    }

    /// Um objeto no estado atual.
    pub fn obter<T: Objeto>(&self, id: Id<T>) -> Option<&T> {
        self.projeto.obter(id)
    }

    /// Insere com um identificador novo e devolve o identificador.
    pub fn inserir<T: Objeto>(&mut self, valor: T) -> Id<T> {
        let mut id = Id::novo();
        // Colisão de UUID v4 é praticamente impossível; ainda assim nunca sobrescreve.
        while self.projeto.obter(id).is_some() {
            id = Id::novo();
        }
        self.definir(id, Some(valor));
        id
    }

    /// Insere com um identificador escolhido (geração determinística, testes, colar).
    pub fn inserir_com_id<T: Objeto>(&mut self, id: Id<T>, valor: T) -> Result<(), Erro> {
        if self.projeto.obter(id).is_some() {
            return Err(Erro::IdRepetido {
                objeto: IdQualquer::de(id),
            });
        }
        self.definir(id, Some(valor));
        Ok(())
    }

    /// Troca o objeto inteiro e devolve o valor anterior.
    pub fn substituir<T: Objeto>(&mut self, id: Id<T>, valor: T) -> Result<T, Erro> {
        let anterior = self.existente(id)?.clone();
        self.definir(id, Some(valor));
        Ok(anterior)
    }

    /// Altera o objeto no lugar.
    pub fn alterar<T: Objeto, R>(
        &mut self,
        id: Id<T>,
        f: impl FnOnce(&mut T) -> R,
    ) -> Result<R, Erro> {
        self.existente(id)?;
        self.tocar(id);
        match T::tabela_mut(&mut self.projeto.dados).obter_mut(id) {
            Some(valor) => Ok(f(valor)),
            // Conferido em `existente` logo acima.
            None => Err(Erro::ObjetoInexistente {
                objeto: IdQualquer::de(id),
            }),
        }
    }

    /// Remove e devolve o objeto. Se ele ainda for usado por outro ao final da transação, a
    /// transação inteira é recusada com [`Erro::ObjetoReferenciado`].
    pub fn remover<T: Objeto>(&mut self, id: Id<T>) -> Result<T, Erro> {
        let valor = self.existente(id)?.clone();
        self.definir(id, None);
        Ok(valor)
    }

    /// Altera os dados gerais do projeto.
    pub fn alterar_meta<R>(&mut self, f: impl FnOnce(&mut Meta) -> R) -> R {
        let chave = (crate::objeto::NomeTabela::Meta, uuid::Uuid::nil());
        if self.tocados.insert(chave) {
            let meta = self.projeto.dados.meta.clone();
            self.diario.push(Alteracao::Meta {
                antes: meta.clone(),
                depois: meta,
            });
        }
        f(&mut self.projeto.dados.meta)
    }

    /// Remove o móvel com as suas chapas e ferragens. Também remove as ferragens de outros
    /// móveis que unem chapas deste, tira das chapas restantes as usinagens dessas
    /// ferragens e remove os avisos aceitos que citam algum objeto removido.
    pub fn remover_movel_em_cascata(&mut self, movel: Id<Movel>) -> Result<(), Erro> {
        self.existente(movel)?;
        let chapas: BTreeSet<Id<Chapa>> = self
            .projeto
            .chapas_do_movel(movel)
            .map(|(id, _)| id)
            .collect();
        let ferragens: BTreeSet<Id<FerragemAplicada>> = self
            .projeto
            .ferragens()
            .iter()
            .filter(|(_, f)| f.movel == movel || f.chapas.iter().any(|c| chapas.contains(c)))
            .map(|(id, _)| id)
            .collect();

        // Usinagens das ferragens removidas que ficaram em chapas de outros móveis.
        let afetadas: Vec<Id<Chapa>> = self
            .projeto
            .chapas()
            .iter()
            .filter(|(id, c)| {
                !chapas.contains(id)
                    && c.usinagens
                        .iter()
                        .any(|u| de_ferragem_removida(u.origem(), &ferragens))
            })
            .map(|(id, _)| id)
            .collect();
        for id in afetadas {
            self.alterar(id, |c| {
                c.usinagens
                    .retain(|u| !de_ferragem_removida(u.origem(), &ferragens));
            })?;
        }

        let avisos: Vec<_> = self
            .projeto
            .avisos_aceitos()
            .iter()
            .filter(|(_, a)| {
                a.objetos.iter().any(|o| match o {
                    RefObjeto::Movel(id) => *id == movel,
                    RefObjeto::Chapa(id) => chapas.contains(id),
                    RefObjeto::Ferragem(id) => ferragens.contains(id),
                })
            })
            .map(|(id, _)| id)
            .collect();
        for id in avisos {
            self.remover(id)?;
        }
        for id in ferragens {
            self.remover(id)?;
        }
        for id in chapas {
            self.remover(id)?;
        }
        self.remover(movel)?;
        Ok(())
    }

    /// Remove o ambiente com tudo o que é dele: móveis (em cascata), paredes e as aberturas
    /// delas, objetos de malha e desenhos 2D do ambiente. As cenas que mostravam o ambiente
    /// passam a mostrar o projeto inteiro (`ambiente = None`) em vez de serem apagadas.
    pub fn remover_ambiente_em_cascata(&mut self, ambiente: Id<Ambiente>) -> Result<(), Erro> {
        self.existente(ambiente)?;
        let moveis: Vec<Id<Movel>> =
            ids_onde(self.projeto.moveis().iter(), |m| m.ambiente == ambiente);
        for id in moveis {
            self.remover_movel_em_cascata(id)?;
        }
        let paredes: BTreeSet<Id<Parede>> = self
            .projeto
            .paredes()
            .iter()
            .filter(|(_, p)| p.ambiente == ambiente)
            .map(|(id, _)| id)
            .collect();
        let aberturas = ids_onde(self.projeto.aberturas().iter(), |a| {
            paredes.contains(&a.parede)
        });
        for id in aberturas {
            self.remover(id)?;
        }
        for id in paredes {
            self.remover(id)?;
        }
        let malhas = ids_onde(self.projeto.malhas().iter(), |m| m.ambiente == ambiente);
        for id in malhas {
            self.remover(id)?;
        }
        let desenhos = ids_onde(self.projeto.desenhos().iter(), |d| {
            d.dono == DonoDesenho::Ambiente { ambiente }
        });
        for id in desenhos {
            self.remover(id)?;
        }
        let cenas = ids_onde(self.projeto.cenas().iter(), |c| {
            c.ambiente == Some(ambiente)
        });
        for id in cenas {
            self.alterar(id, |c| c.ambiente = None)?;
        }
        self.remover(ambiente)?;
        Ok(())
    }

    /// Põe `valor` em `id` (`Some`) ou tira (`None`), anotando no diário.
    pub(crate) fn definir<T: Objeto>(&mut self, id: Id<T>, valor: Option<T>) {
        self.tocar(id);
        T::tabela_mut(&mut self.projeto.dados).definir(id, valor);
    }

    fn existente<T: Objeto>(&self, id: Id<T>) -> Result<&T, Erro> {
        self.projeto.obter(id).ok_or(Erro::ObjetoInexistente {
            objeto: IdQualquer::de(id),
        })
    }

    /// Anota o estado "antes" do objeto na primeira vez que ele é tocado.
    fn tocar<T: Objeto>(&mut self, id: Id<T>) {
        if self.tocados.insert((T::TABELA, id.uuid())) {
            let antes = self.projeto.obter(id).cloned();
            self.diario.push(T::embrulhar(Entrada {
                id,
                antes,
                depois: None,
            }));
        }
    }

    /// Valida o projeto inteiro. Uma referência para um objeto que esta transação removeu
    /// vira [`Erro::ObjetoReferenciado`].
    fn validar(&self) -> Result<(), Erro> {
        validacao::validar(&self.projeto.dados).map_err(|e| match e {
            Erro::ReferenciaInexistente {
                objeto,
                campo,
                alvo,
            } if self.tocados.contains(&(alvo.tabela, alvo.id)) => Erro::ObjetoReferenciado {
                objeto: alvo,
                referenciado_por: objeto,
                campo,
            },
            outro => outro,
        })
    }

    fn concluir(self, nome: &str) -> Registro {
        let Tx {
            projeto, diario, ..
        } = self;
        let mut alteracoes = diario;
        for a in &mut alteracoes {
            a.preencher_depois(&projeto.dados);
        }
        alteracoes.retain(|a| !a.e_nula());
        debug_assert!({
            let mut vistos = HashSet::new();
            alteracoes.iter().all(|a| vistos.insert(chave_de(a)))
        });
        Registro {
            nome: nome.to_owned(),
            alteracoes,
        }
    }

    fn reverter(self) {
        for a in self.diario.iter().rev() {
            a.restaurar_antes(&mut self.projeto.dados);
        }
    }
}

fn de_ferragem_removida(
    origem: OrigemUsinagem,
    removidas: &BTreeSet<Id<FerragemAplicada>>,
) -> bool {
    matches!(origem, OrigemUsinagem::Ferragem(f) if removidas.contains(&f))
}

fn ids_onde<'a, T: 'a>(
    iter: impl Iterator<Item = (Id<T>, &'a T)>,
    condicao: impl Fn(&T) -> bool,
) -> Vec<Id<T>> {
    iter.filter(|(_, v)| condicao(v))
        .map(|(id, _)| id)
        .collect()
}
