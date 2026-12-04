//! Hierarquia pai/filho dos objetos, vinda do keyframer (`0xB000`).
//!
//! Só as informações de pai, id e nome dos nós são lidas; as trilhas de animação não.

use super::blocos::{Bloco, CABECALHO_DO_NO, ID_DO_NO, KEYFRAMER, NO_DE_OBJETO, NOME_DA_INSTANCIA};
use super::erro::Erro3ds;
use crate::cena::ErroCena;
use std::collections::HashMap;

/// Nome que o 3D Studio dá aos nós sem malha (dummies, "objetos vazios").
const NOME_DUMMY: &str = "$$$DUMMY";
/// Valor de "sem pai" no campo de pai do nó.
const SEM_PAI: u16 = 0xFFFF;

/// Um nó de objeto (`0xB002`) do keyframer.
struct NoAnimado {
    nome: String,
    instancia: Option<String>,
    pai: u16,
    id: Option<u16>,
}

/// Os nós de objeto de todos os blocos `0xB000` do arquivo, na ordem do arquivo.
#[derive(Default)]
pub(super) struct Keyframer {
    nos: Vec<NoAnimado>,
    /// Algum nó não tinha cabeçalho (`0xB010`): a numeração implícita não é confiável.
    incompleto: bool,
}

impl Keyframer {
    /// Acrescenta os nós de um bloco `0xB000`.
    ///
    /// Mais de `max_nos` nós no total dá erro de limite, conferido durante a leitura.
    pub fn ler(&mut self, bloco: &Bloco<'_>, max_nos: usize) -> Result<(), Erro3ds> {
        debug_assert_eq!(bloco.id, KEYFRAMER);
        for filho in bloco.filhos() {
            let filho = filho?;
            if filho.id != NO_DE_OBJETO {
                continue;
            }
            let mut cabecalho: Option<(String, u16)> = None;
            let mut instancia = None;
            let mut id = None;
            for sub in filho.filhos() {
                let sub = sub?;
                match sub.id {
                    CABECALHO_DO_NO => {
                        let mut l = sub.leitor();
                        let nome = l.nome()?;
                        l.u16()?; // marcas 1
                        l.u16()?; // marcas 2
                        cabecalho = Some((nome, l.u16()?));
                    }
                    NOME_DA_INSTANCIA => instancia = Some(sub.leitor().nome()?),
                    ID_DO_NO => id = Some(sub.leitor().u16()?),
                    _ => {}
                }
            }
            if self.nos.len() >= max_nos {
                return Err(ErroCena::LimiteExcedido {
                    limite: "o número de nós",
                    valor: self.nos.len() as u64 + 1,
                    maximo: max_nos as u64,
                }
                .into());
            }
            match cabecalho {
                Some((nome, pai)) => self.nos.push(NoAnimado {
                    nome,
                    instancia,
                    pai,
                    id,
                }),
                None => self.incompleto = true,
            }
        }
        Ok(())
    }

    /// Os objetos com malha (`objetos`) que o keyframer cita mais de uma vez (cópias, ou
    /// instâncias), com quantas vezes, na ordem da primeira citação.
    pub fn instancias(&self, objetos: &[&str]) -> Vec<(String, usize)> {
        let mut vezes: Vec<(&str, usize)> = Vec::new();
        let mut posicao: HashMap<&str, usize> = HashMap::new();
        for no in &self.nos {
            if no.nome == NOME_DUMMY || !objetos.contains(&no.nome.as_str()) {
                continue;
            }
            match posicao.get(no.nome.as_str()) {
                Some(&i) => vezes[i].1 += 1,
                None => {
                    posicao.insert(no.nome.as_str(), vezes.len());
                    vezes.push((no.nome.as_str(), 1));
                }
            }
        }
        vezes
            .into_iter()
            .filter(|&(_, n)| n > 1)
            .map(|(nome, n)| (nome.to_string(), n))
            .collect()
    }

    /// Nenhum nó de objeto foi encontrado: o arquivo não traz hierarquia.
    pub fn vazio(&self) -> bool {
        self.nos.is_empty() && !self.incompleto
    }
}

/// A hierarquia resolvida: além dos objetos com malha (nós `0..objetos`), os nós sem
/// malha que o keyframer cita (dummies e objetos sem malha), e o pai de cada nó.
pub(super) struct Plano {
    /// Nomes dos nós extras, que ocupam os índices `objetos..` na ordem em que vêm.
    pub nomes_extras: Vec<String>,
    /// Pai de cada nó (objetos primeiro, depois os extras).
    pub pais: Vec<Option<usize>>,
}

/// Resolve a hierarquia do keyframer para os objetos com malha de nomes `objetos`.
///
/// Devolve o motivo (frase para o aviso) quando a hierarquia não é confiável: objeto com
/// malha citado mais de uma vez (instâncias), nomes de objeto repetidos, numeração
/// repetida, pai inexistente, ciclo, ou nó sem cabeçalho.
pub(super) fn resolver(objetos: &[&str], keyframer: &Keyframer) -> Result<Plano, &'static str> {
    if keyframer.incompleto {
        return Err("há um nó do keyframer sem cabeçalho");
    }
    let mut por_nome: HashMap<&str, usize> = HashMap::with_capacity(objetos.len());
    for (i, nome) in objetos.iter().enumerate() {
        if por_nome.insert(*nome, i).is_some() {
            return Err("há mais de um objeto com o mesmo nome");
        }
    }
    let nos = &keyframer.nos;
    let mut entrada_do_id: HashMap<usize, usize> = HashMap::with_capacity(nos.len());
    for (i, no) in nos.iter().enumerate() {
        let id = no.id.map_or(i, usize::from);
        if entrada_do_id.insert(id, i).is_some() {
            return Err("dois nós têm o mesmo número");
        }
    }

    // Cada entrada vira um nó: o objeto com malha de mesmo nome (no máximo uma vez) ou um
    // nó extra sem malha.
    let mut no_da_entrada: Vec<usize> = Vec::with_capacity(nos.len());
    let mut citado = vec![false; objetos.len()];
    let mut nomes_extras: Vec<String> = Vec::new();
    for no in nos {
        let objeto = (no.nome != NOME_DUMMY)
            .then(|| por_nome.get(no.nome.as_str()).copied())
            .flatten();
        match objeto {
            Some(o) => {
                if std::mem::replace(&mut citado[o], true) {
                    return Err("um mesmo objeto aparece mais de uma vez (instâncias)");
                }
                no_da_entrada.push(o);
            }
            None => {
                no_da_entrada.push(objetos.len() + nomes_extras.len());
                let nome = if no.nome == NOME_DUMMY {
                    no.instancia.clone().unwrap_or_else(|| no.nome.clone())
                } else {
                    no.nome.clone()
                };
                nomes_extras.push(nome);
            }
        }
    }

    // Pai de cada entrada.
    let mut pai_da_entrada: Vec<Option<usize>> = Vec::with_capacity(nos.len());
    for no in nos {
        if no.pai == SEM_PAI {
            pai_da_entrada.push(None);
        } else {
            let pai = entrada_do_id
                .get(&usize::from(no.pai))
                .copied()
                .ok_or("um nó aponta para um pai que não existe")?;
            pai_da_entrada.push(Some(pai));
        }
    }

    // Ciclos, sem recursão: cada entrada é percorrida (para cima) uma vez só.
    // 0 = nova, 1 = no caminho atual, 2 = concluída.
    let mut estado = vec![0u8; nos.len()];
    let mut caminho: Vec<usize> = Vec::new();
    for inicio in 0..nos.len() {
        caminho.clear();
        let mut atual = Some(inicio);
        while let Some(i) = atual {
            match estado[i] {
                2 => break,
                1 => return Err("a hierarquia tem um ciclo"),
                _ => {}
            }
            estado[i] = 1;
            caminho.push(i);
            atual = pai_da_entrada[i];
        }
        for &i in &caminho {
            estado[i] = 2;
        }
    }

    let mut pais = vec![None; objetos.len() + nomes_extras.len()];
    for (entrada, pai) in pai_da_entrada.iter().enumerate() {
        if let Some(p) = pai {
            pais[no_da_entrada[entrada]] = Some(no_da_entrada[*p]);
        }
    }
    Ok(Plano { nomes_extras, pais })
}
