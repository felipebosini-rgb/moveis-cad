//! Aplicação da conversão ao projeto: `Conversao::aplicar`, dentro de uma transação do chamador.
//!
//! Insere na ordem de dependência (níveis, ambientes, cômodos, paredes, aberturas, pisos, forros e
//! objetos de malha de referência), com `inserir_com_id`. Se um Id já existe no projeto (o mesmo IFC
//! importado de novo), esse objeto entra com `Id::novo()`, as referências a ele são remapeadas e sai
//! o aviso IR012: a reimportação de verdade (atualizar o que já existe) é a etapa 2.
//!
//! Os .glb das referências passam por `registrar`, uma vez por conteúdo distinto (ver
//! `docs/leitor-ifc-conversao.md`, "Referências"); cada `ObjetoMalha` aponta para o `Recurso` do seu.

use std::collections::HashMap;

use modelo::{
    Abertura, Ambiente, Comodo, Forro, Id, Nivel, Objeto, ObjetoMalha, Parede, Piso, Recurso, Tx,
};

use super::tipos::{AvisoIfc, Conversao, ErroAplicacao, ResumoAplicacao};

/// O registrador de .glb que `Conversao::aplicar` recebe: (bytes, nome do arquivo) -> `Recurso`.
pub type Registrador<'a, E> = dyn FnMut(&[u8], &str) -> Result<Recurso, E> + 'a;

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
    ///
    /// `registrar` recebe o .glb de uma referência e o nome do arquivo, e devolve o `Recurso` que
    /// o projeto guardou (no app, `Documento::adicionar_recurso`). É chamado **uma vez por conteúdo
    /// distinto**; o `Recurso` é inserido em `tx` e cada `ObjetoMalha` aponta para o seu.
    pub fn aplicar<E>(
        &self,
        tx: &mut Tx<'_>,
        registrar: &mut Registrador<'_, E>,
    ) -> Result<ResumoAplicacao, ErroAplicacao<E>> {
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

        // Referências: um Recurso por conteúdo. Por .glb distinto (a chave é o endereço compartilhado
        // do `Arc`) chama-se o registrador; se o projeto já tem um Recurso com o mesmo hash (outra
        // aplicação, ou outro .glb de igual conteúdo), ele é reaproveitado e nada entra de novo. Assim
        // a segunda aplicação no mesmo projeto não repete o recurso (`RecursoRepetido`).
        let mut recursos: HashMap<*const u8, Id<Recurso>> = HashMap::new();
        for r in &self.referencias {
            let chave = r.glb.as_ptr();
            let recurso = match recursos.get(&chave) {
                Some(id) => *id,
                None => {
                    let registrado = registrar(&r.glb, &format!("{}.glb", r.nome))
                        .map_err(ErroAplicacao::Registro)?;
                    let existente = tx
                        .projeto()
                        .recursos()
                        .iter()
                        .find(|(_, outro)| outro.hash == registrado.hash)
                        .map(|(id, _)| id);
                    let id = match existente {
                        Some(id) => id,
                        None => {
                            resumo.recursos += 1;
                            tx.inserir(registrado)
                        }
                    };
                    recursos.insert(chave, id);
                    id
                }
            };
            let novo = escolher(tx, r.id, Some(&r.nome), &mut resumo);
            let ambiente = mapas
                .ambientes
                .get(&r.ambiente)
                .copied()
                .unwrap_or(r.ambiente);
            tx.inserir_com_id(
                novo,
                ObjetoMalha {
                    ambiente,
                    recurso,
                    nome: r.nome.clone(),
                    posicao: r.posicao,
                    dicas: None,
                    etiquetas: Vec::new(),
                    partes_ocultas: Vec::new(),
                    mm_por_unidade: None,
                    impressoes_das_partes: Vec::new(),
                },
            )?;
            resumo.referencias += 1;
        }

        Ok(resumo)
    }
}
