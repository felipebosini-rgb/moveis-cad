//! Registro de alterações de uma transação: serve ao desfazer, ao arquivo de recuperação, ao
//! redesenho das vistas e, no futuro, à sincronização.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::erro::Erro;
use crate::id::Id;
use crate::objeto::{Alteracao, IdQualquer, NomeTabela, Objeto};
use crate::projeto::Dados;
use crate::transacao::Tx;

/// Estado de um objeto antes e depois: `None` em `antes` é inserção, `None` em `depois` é
/// remoção.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entrada<T> {
    pub id: Id<T>,
    pub antes: Option<T>,
    pub depois: Option<T>,
}

impl<T: Objeto> Entrada<T> {
    /// O objeto alterado.
    pub fn objeto(&self) -> IdQualquer {
        IdQualquer::de(self.id)
    }

    /// Antes e depois trocados.
    pub fn inverso(&self) -> Self {
        Entrada {
            id: self.id,
            antes: self.depois.clone(),
            depois: self.antes.clone(),
        }
    }

    pub(crate) fn restaurar_antes(&self, d: &mut Dados) {
        T::tabela_mut(d).definir(self.id, self.antes.clone());
    }

    pub(crate) fn preencher_depois(&mut self, d: &Dados) {
        self.depois = T::tabela(d).obter(self.id).cloned();
    }

    pub(crate) fn aplicar(&self, tx: &mut Tx<'_>) -> Result<(), Erro> {
        if tx.obter(self.id) != self.antes.as_ref() {
            return Err(Erro::RegistroNaoConfere {
                objeto: self.objeto(),
            });
        }
        tx.definir(self.id, self.depois.clone());
        Ok(())
    }
}

/// Registro de uma transação: o nome da ação e a lista de alterações, no máximo uma por
/// objeto, na ordem em que cada objeto foi tocado pela primeira vez.
///
/// Gravável em JSON (arquivo de recuperação, sincronização futura).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Registro {
    pub nome: String,
    pub alteracoes: Vec<Alteracao>,
}

/// Chave interna de um objeto (tabela + UUID; o UUID nulo para os dados gerais).
pub(crate) type ChaveObjeto = (NomeTabela, Uuid);

pub(crate) fn chave_de(a: &Alteracao) -> ChaveObjeto {
    let r = a.objeto();
    (r.tabela, r.id)
}

impl Registro {
    /// Registro sem alterações.
    pub fn vazio(nome: impl Into<String>) -> Self {
        Registro {
            nome: nome.into(),
            alteracoes: Vec::new(),
        }
    }

    /// Se o registro não altera nada.
    pub fn e_vazio(&self) -> bool {
        self.alteracoes.is_empty()
    }

    /// O registro que desfaz este: alterações invertidas, em ordem contrária.
    pub fn inverso(&self) -> Registro {
        Registro {
            nome: self.nome.clone(),
            alteracoes: self
                .alteracoes
                .iter()
                .rev()
                .map(Alteracao::inverso)
                .collect(),
        }
    }

    /// Os objetos alterados (para as vistas redesenharem só o que mudou).
    pub fn objetos(&self) -> impl Iterator<Item = IdQualquer> + '_ {
        self.alteracoes.iter().map(Alteracao::objeto)
    }

    /// Junta o registro `seguinte`, aplicado logo depois deste, num passo só (por exemplo os
    /// movimentos de um arrasto). Para cada objeto fica o "antes" mais antigo e o "depois"
    /// mais novo; alteração que volta ao estado original some. O nome continua o deste
    /// registro.
    ///
    /// Confere a continuidade: para cada objeto que os dois registros alteram, o "antes" do
    /// seguinte precisa ser o "depois" deste. Se não for, devolve
    /// [`Erro::RegistrosDesconexos`] e este registro fica como estava.
    pub fn fundir(&mut self, seguinte: Registro) -> Result<(), Erro> {
        let mut posicoes: HashMap<ChaveObjeto, usize> = HashMap::new();
        for (i, a) in self.alteracoes.iter().enumerate() {
            // Com entrada repetida (registro montado à mão), vale a última: é ela que tem o
            // estado mais novo do objeto.
            posicoes.insert(chave_de(a), i);
        }
        for alteracao in &seguinte.alteracoes {
            if let Some(atual) = posicoes
                .get(&chave_de(alteracao))
                .and_then(|&i| self.alteracoes.get(i))
                && !atual.continua_em(alteracao)
            {
                return Err(Erro::RegistrosDesconexos {
                    objeto: alteracao.objeto(),
                });
            }
        }
        for alteracao in seguinte.alteracoes {
            let chave = chave_de(&alteracao);
            match posicoes.get(&chave) {
                // `i` veio de `posicoes`, montado a partir deste mesmo vetor, que só cresce
                // até o `retain` final: o índice sempre existe.
                Some(&i) => {
                    if let Some(atual) = self.alteracoes.get_mut(i) {
                        atual.absorver(alteracao);
                    }
                }
                None => {
                    posicoes.insert(chave, self.alteracoes.len());
                    self.alteracoes.push(alteracao);
                }
            }
        }
        self.alteracoes.retain(|a| !a.e_nula());
        Ok(())
    }
}
