//! A cena do Collada: `visual_scene`, nós, transformações e instâncias.
//!
//! Os nós são criados em pré-ordem, por um percurso com pilha explícita (nunca por
//! recursão), com profundidade limitada.

use super::erro::ErroCollada;
use super::xml::{self, Indice, nome_local};
use crate::cena::matriz::IDENTIDADE;
use crate::cena::{NoBruto, Opcoes};
use roxmltree::{Node, NodeId};
use std::collections::HashMap;

/// Profundidade máxima da hierarquia de nós da cena (raízes têm profundidade 1).
const PROFUNDIDADE_MAX_CENA: usize = 256;

/// O que um nó faz com cada filho elemento que importa, na ordem do documento.
#[derive(Clone, Copy)]
enum Acao<'a, 'i> {
    /// Um `node` aninhado.
    Filho(Node<'a, 'i>),
}

/// Um `node` do XML já lido (nome, matriz e ações); serve a todas as cópias dele.
struct NoPreparado<'a, 'i> {
    nome: Option<String>,
    matriz: [f64; 16],
    malha: Option<usize>,
    acoes: Vec<Acao<'a, 'i>>,
}

/// Um passo do percurso: o nó criado, o nó XML preparado e a próxima ação.
struct Passo {
    no: usize,
    preparado: usize,
    proxima: usize,
}

/// Constrói a lista de nós brutos da cena.
pub(super) struct Construtor<'a, 'i> {
    max_nos: usize,
    preparados: Vec<NoPreparado<'a, 'i>>,
    preparado_por_xml: HashMap<NodeId, usize>,
    /// Os nós criados, na ordem de criação.
    pub nos: Vec<NoBruto>,
    /// Índices das raízes.
    pub raizes: Vec<usize>,
}

impl<'a, 'i: 'a> Construtor<'a, 'i> {
    pub(super) fn novo(opcoes: &Opcoes) -> Self {
        Self {
            max_nos: opcoes.limites.max_nos,
            preparados: Vec::new(),
            preparado_por_xml: HashMap::new(),
            nos: Vec::new(),
            raizes: Vec::new(),
        }
    }

    /// Lê (uma vez só) um elemento `node`.
    fn preparar(&mut self, xml: Node<'a, 'i>) -> Result<usize, ErroCollada> {
        if let Some(&p) = self.preparado_por_xml.get(&xml.id()) {
            return Ok(p);
        }
        let nome = xml
            .attribute("name")
            .or_else(|| xml.attribute("id"))
            .map(str::to_string);
        let mut acoes = Vec::new();
        for filho in xml.children().filter(|f| f.is_element()) {
            if nome_local(filho) == "node" {
                acoes.push(Acao::Filho(filho));
            }
        }
        self.preparados.push(NoPreparado {
            nome,
            matriz: IDENTIDADE,
            malha: None,
            acoes,
        });
        let indice = self.preparados.len() - 1;
        self.preparado_por_xml.insert(xml.id(), indice);
        Ok(indice)
    }

    /// Cria o nó (cópia) de `xml` como filho de `pai` (ou raiz) e o empilha.
    fn entrar(
        &mut self,
        xml: Node<'a, 'i>,
        pai: Option<usize>,
        pilha: &mut Vec<Passo>,
    ) -> Result<(), ErroCollada> {
        if pilha.len() >= PROFUNDIDADE_MAX_CENA {
            return Err(ErroCollada::limite(
                "a profundidade da hierarquia de nós",
                pilha.len() as u64 + 1,
                PROFUNDIDADE_MAX_CENA as u64,
            ));
        }
        if self.nos.len() >= self.max_nos {
            return Err(ErroCollada::limite(
                "o número de nós",
                self.nos.len() as u64 + 1,
                self.max_nos as u64,
            ));
        }
        let preparado = self.preparar(xml)?;
        let dados = &self.preparados[preparado];
        let indice = self.nos.len();
        self.nos.push(NoBruto {
            nome: dados.nome.clone(),
            filhos: Vec::new(),
            matriz_local: dados.matriz,
            malha: dados.malha,
            extras: None,
        });
        match pai {
            Some(p) => self.nos[p].filhos.push(indice),
            None => self.raizes.push(indice),
        }
        pilha.push(Passo {
            no: indice,
            preparado,
            proxima: 0,
        });
        Ok(())
    }

    /// Cria os nós da `visual_scene`: cada `node` filho dela é uma raiz.
    pub(super) fn construir(
        &mut self,
        cena: Node<'a, 'i>,
        _indice: &Indice<'a, 'i>,
    ) -> Result<(), ErroCollada> {
        let mut pilha: Vec<Passo> = Vec::new();
        for raiz in xml::filhos(cena, "node") {
            self.entrar(raiz, None, &mut pilha)?;
            while let Some(topo) = pilha.last_mut() {
                let acao = self.preparados[topo.preparado]
                    .acoes
                    .get(topo.proxima)
                    .copied();
                match acao {
                    Some(Acao::Filho(filho)) => {
                        topo.proxima += 1;
                        let pai = topo.no;
                        self.entrar(filho, Some(pai), &mut pilha)?;
                    }
                    None => {
                        pilha.pop();
                    }
                }
            }
        }
        Ok(())
    }
}
