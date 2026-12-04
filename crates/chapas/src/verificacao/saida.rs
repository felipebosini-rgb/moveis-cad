//! Coletor de achados: calcula a impressão, confere os avisos aceitos e ordena a saída.

use std::collections::{BTreeMap, BTreeSet};

use modelo::{Id, Movel, Projeto, RefObjeto};

use super::achado::{Achado, Codigo, Nivel};
use super::impressao;

/// Quantas ocorrências aparecem por extenso numa mensagem; as demais viram "e mais N".
const OCORRENCIAS_POR_MENSAGEM: usize = 4;

/// Reúne os achados de uma conferência.
pub(super) struct Saida<'a> {
    projeto: &'a Projeto,
    aceitos: BTreeSet<(String, Vec<RefObjeto>, u64)>,
    conteudos: BTreeMap<RefObjeto, String>,
    achados: Vec<Achado>,
}

impl<'a> Saida<'a> {
    pub(super) fn novo(projeto: &'a Projeto) -> Self {
        let aceitos = projeto
            .avisos_aceitos()
            .iter()
            .map(|(_, a)| {
                let mut objetos = a.objetos.clone();
                objetos.sort();
                objetos.dedup();
                (a.codigo.clone(), objetos, a.impressao)
            })
            .collect();
        Saida {
            projeto,
            aceitos,
            conteudos: BTreeMap::new(),
            achados: Vec::new(),
        }
    }

    /// Acrescenta um achado. Os objetos são ordenados e deduplicados; o nível vem do código.
    pub(super) fn emitir(
        &mut self,
        codigo: Codigo,
        movel: Option<Id<Movel>>,
        mut objetos: Vec<RefObjeto>,
        mensagem: String,
    ) {
        objetos.sort();
        objetos.dedup();
        let projeto = self.projeto;
        for objeto in &objetos {
            self.conteudos
                .entry(*objeto)
                .or_insert_with(|| impressao::conteudo(projeto, *objeto));
        }
        let conteudos = objetos
            .iter()
            .filter_map(|o| self.conteudos.get(o))
            .map(String::as_str);
        let impressao = impressao::calcular(codigo, conteudos);
        let nivel = codigo.nivel();
        let aceito = nivel == Nivel::Aviso
            && self
                .aceitos
                .contains(&(codigo.as_str().to_owned(), objetos.clone(), impressao));
        self.achados.push(Achado {
            codigo,
            nivel,
            movel,
            objetos,
            mensagem,
            impressao,
            aceito,
        });
    }

    /// Se algum achado do móvel com este código já cita o objeto.
    pub(super) fn cita(&self, movel: Id<Movel>, codigo: Codigo, objeto: &RefObjeto) -> bool {
        self.achados
            .iter()
            .any(|a| a.movel == Some(movel) && a.codigo == codigo && a.objetos.contains(objeto))
    }

    /// A lista final, ordenada por (móvel, código, objetos) e, para desempate, pela mensagem.
    pub(super) fn finalizar(mut self) -> Vec<Achado> {
        self.achados.sort_by(|a, b| {
            (a.movel, a.codigo, &a.objetos, &a.mensagem).cmp(&(
                b.movel,
                b.codigo,
                &b.objetos,
                &b.mensagem,
            ))
        });
        self.achados
    }
}

/// Ocorrências de uma verificação num móvel, agrupadas pelas peças envolvidas: cada grupo vira
/// um achado só, com as ocorrências na mensagem. Assim um aviso aceito vale para o conjunto
/// que o usuário viu, e uma ocorrência nova faz o aviso voltar.
#[derive(Default)]
pub(super) struct Ocorrencias {
    grupos: BTreeMap<Vec<RefObjeto>, Vec<String>>,
}

impl Ocorrencias {
    pub(super) fn adicionar(&mut self, mut objetos: Vec<RefObjeto>, texto: String) {
        objetos.sort();
        objetos.dedup();
        self.grupos.entry(objetos).or_default().push(texto);
    }

    /// Emite um achado por grupo. A mensagem é as ocorrências separadas por `;`, seguidas da
    /// ação que o usuário deve tomar.
    pub(super) fn emitir(
        self,
        saida: &mut Saida<'_>,
        codigo: Codigo,
        movel: Id<Movel>,
        acao: &str,
    ) {
        for (objetos, textos) in self.grupos {
            let total = textos.len();
            let mut partes: Vec<String> =
                textos.into_iter().take(OCORRENCIAS_POR_MENSAGEM).collect();
            if total > OCORRENCIAS_POR_MENSAGEM {
                partes.push(format!(
                    "e mais {} ocorrências",
                    total - OCORRENCIAS_POR_MENSAGEM
                ));
            }
            let mensagem = format!("{}. {acao}", partes.join("; "));
            saida.emitir(codigo, Some(movel), objetos, mensagem);
        }
    }
}
