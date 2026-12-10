//! Aplicação da conversão ao projeto: `Conversao::aplicar`, dentro de uma transação do chamador.
//!
//! Insere na ordem de dependência (níveis, ambientes, cômodos, paredes, aberturas, pisos, forros),
//! com `inserir_com_id`. Se um Id já existe no projeto (o mesmo IFC importado de novo), esse
//! objeto entra com `Id::novo()`, as referências a ele são remapeadas e sai o aviso IR012: a
//! reimportação de verdade (atualizar o que já existe) é a etapa 2.

use std::collections::HashMap;

use modelo::{Abertura, Ambiente, Comodo, Forro, Id, Nivel, Objeto, Parede, Piso, Tx};

use super::tipos::{AvisoIfc, Conversao, ResumoAplicacao};

/// Quem remapeou: o Id novo de cada objeto do arquivo, por tipo.
#[derive(Default)]
struct Mapas {
    niveis: HashMap<Id<Nivel>, Id<Nivel>>,
    ambientes: HashMap<Id<Ambiente>, Id<Ambiente>>,
    comodos: HashMap<Id<Comodo>, Id<Comodo>>,
    paredes: HashMap<Id<Parede>, Id<Parede>>,
}

/// Um Id escolhido para um objeto: o do arquivo, ou um novo (com aviso) se ele já existe.
fn escolher<T: Objeto>(
    tx: &Tx<'_>,
    id: Id<T>,
    nome: Option<&str>,
    resumo: &mut ResumoAplicacao,
) -> Id<T> {
    if tx.obter(id).is_none() {
        return id;
    }
    resumo.reatribuidos += 1;
    resumo.avisos.push(AvisoIfc {
        codigo: "IR012",
        global_id: None,
        nome: nome.map(str::to_string),
        texto: "objeto já existe no projeto: entrou com outro identificador (reimportar de verdade é a etapa 2)".into(),
    });
    Id::novo()
}

impl Conversao {
    /// Insere a conversão no projeto, dentro da transação `tx`. Não valida o projeto: quem
    /// fecha a transação (`Projeto::transacao`) valida, e reverte se o projeto não passar.
    pub fn aplicar(&self, tx: &mut Tx<'_>) -> Result<ResumoAplicacao, modelo::Erro> {
        let mut resumo = ResumoAplicacao::default();
        let mut mapas = Mapas::default();

        for (id, nivel) in &self.niveis {
            let novo = escolher(tx, *id, Some(&nivel.nome), &mut resumo);
            tx.inserir_com_id(novo, nivel.clone())?;
            mapas.niveis.insert(*id, novo);
            resumo.niveis += 1;
        }

        for (id, ambiente) in &self.ambientes {
            let novo = escolher(tx, *id, Some(&ambiente.nome), &mut resumo);
            let mut a = ambiente.clone();
            a.nivel = a.nivel.map(|n| mapas.niveis.get(&n).copied().unwrap_or(n));
            tx.inserir_com_id(novo, a)?;
            mapas.ambientes.insert(*id, novo);
            resumo.ambientes += 1;
        }

        for (id, comodo) in &self.comodos {
            let novo = escolher(tx, *id, Some(&comodo.nome), &mut resumo);
            let mut c = comodo.clone();
            c.nivel = mapas.niveis.get(&c.nivel).copied().unwrap_or(c.nivel);
            c.ambiente = c
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            tx.inserir_com_id(novo, c)?;
            mapas.comodos.insert(*id, novo);
            resumo.comodos += 1;
        }

        for (id, parede) in &self.paredes {
            let novo = escolher(tx, *id, None, &mut resumo);
            let mut p = parede.clone();
            p.ambiente = mapas
                .ambientes
                .get(&p.ambiente)
                .copied()
                .unwrap_or(p.ambiente);
            tx.inserir_com_id(novo, p)?;
            mapas.paredes.insert(*id, novo);
            resumo.paredes += 1;
        }

        for (id, abertura) in &self.aberturas {
            let novo = escolher(tx, *id, None, &mut resumo);
            let mut a: Abertura = abertura.clone();
            a.parede = mapas.paredes.get(&a.parede).copied().unwrap_or(a.parede);
            tx.inserir_com_id(novo, a)?;
            resumo.aberturas += 1;
        }

        for (id, piso) in &self.pisos {
            let novo = escolher(tx, *id, None, &mut resumo);
            let mut p: Piso = piso.clone();
            p.comodo = mapas.comodos.get(&p.comodo).copied().unwrap_or(p.comodo);
            tx.inserir_com_id(novo, p)?;
            resumo.pisos += 1;
        }

        for (id, forro) in &self.forros {
            let novo = escolher(tx, *id, None, &mut resumo);
            let mut f: Forro = forro.clone();
            f.comodo = mapas.comodos.get(&f.comodo).copied().unwrap_or(f.comodo);
            tx.inserir_com_id(novo, f)?;
            resumo.forros += 1;
        }

        Ok(resumo)
    }
}
