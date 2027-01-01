//! As justificativas das linhas da conferência.
//!
//! Para cada (alvo, tipo), as justificativas disponíveis são de duas espécies. A de impressão igual
//! a de alguma linha atual fica com essas linhas (todas que casam); ela não é oferecida às outras.
//! As linhas que sobram sem casamento recebem todas a mesma: a mais recente das justificativas que
//! sobraram; elas reabrem. Sem nenhuma: sem justificativa.

use std::collections::{BTreeSet, HashMap};

use modelo::{AlvoDaJustificativa, Id, JustificativaDaPonte, Projeto, TipoDeDiferenca};

use crate::Diferenca;

type Chave = (AlvoDaJustificativa, TipoDeDiferenca);
type Candidata<'a> = (Id<JustificativaDaPonte>, &'a JustificativaDaPonte);

/// Preenche `justificativa` e `mudou_depois_da_justificativa` de cada linha.
pub(crate) fn atribuir(projeto: &Projeto, linhas: &mut [Diferenca]) {
    let mut justificativas: HashMap<Chave, Vec<Candidata<'_>>> = HashMap::new();
    for (id, j) in projeto.justificativas_da_ponte().iter() {
        justificativas
            .entry((j.alvo, j.diferenca))
            .or_default()
            .push((id, j));
    }
    let mut por_chave: HashMap<Chave, Vec<usize>> = HashMap::new();
    for (i, l) in linhas.iter().enumerate() {
        por_chave.entry((l.alvo, l.tipo)).or_default().push(i);
    }
    for (chave, indices) in &por_chave {
        let Some(candidatas) = justificativas.get(chave) else {
            continue;
        };
        let mut usadas: BTreeSet<Id<JustificativaDaPonte>> = BTreeSet::new();
        // Mesma impressão: a linha fica com a mais recente delas.
        for &i in indices {
            let da_linha = linhas[i].impressao.clone();
            let iguais: Vec<Candidata<'_>> = candidatas
                .iter()
                .filter(|(_, j)| j.impressao == da_linha)
                .copied()
                .collect();
            usadas.extend(iguais.iter().map(|(id, _)| *id));
            if let Some(k) = mais_recente(&iguais) {
                linhas[i].justificativa = Some(iguais[k].0);
            }
        }
        // Sem casamento: todas as linhas sem justificativa do alvo e tipo recebem a mais recente
        // das que sobram (reabre).
        let sobram: Vec<Candidata<'_>> = candidatas
            .iter()
            .filter(|(id, _)| !usadas.contains(id))
            .copied()
            .collect();
        if let Some(k) = mais_recente(&sobram) {
            let escolhida = sobram[k].0;
            for &i in indices {
                if linhas[i].justificativa.is_none() {
                    linhas[i].justificativa = Some(escolhida);
                    linhas[i].mudou_depois_da_justificativa = true;
                }
            }
        }
    }
}

/// A de maior data (AAAA-MM-DD compara como texto) e, no empate, a de maior id. Posição na lista.
fn mais_recente(lista: &[Candidata<'_>]) -> Option<usize> {
    let mut melhor: Option<usize> = None;
    for (i, (id, j)) in lista.iter().enumerate() {
        melhor = match melhor {
            None => Some(i),
            Some(m) => {
                let (mid, mj) = &lista[m];
                if (j.data.as_str(), *id) > (mj.data.as_str(), *mid) {
                    Some(i)
                } else {
                    Some(m)
                }
            }
        };
    }
    melhor
}
