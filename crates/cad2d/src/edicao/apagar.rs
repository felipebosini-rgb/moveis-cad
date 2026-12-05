//! Apagar as entidades selecionadas.
//!
//! - Tira da lista (o modelo ou a folha) as selecionadas, de uma vez só: apagar várias é **um passo**
//!   (a transação do `modelo` guarda o documento de antes; desfazer devolve cada uma na mesma
//!   posição da lista, com o mesmo `Id`).
//! - **As janelas da folha nunca se apagam** (aviso); o conteúdo de janela não é selecionável.
//! - Cota apagada leva o desenho dela (o bloco `*D`) junto, se mais nenhuma cota nem inserção o usa.
//! - O contorno de recorte de janela que se apaga: a janela volta ao retângulo (a referência é
//!   desfeita, senão a validação do projeto recusaria a transação).
//! - A cota (e a chamada) que ficava ligada a uma entidade apagada perde a ligação: a validação do
//!   projeto não aceita ligação para entidade que não existe. A cota **não** é apagada junto.
//!
//! # Parte C
//!
//! O que falta é da cota ligada: achar as cotas ligadas (pela ligação do DIMASSOC ou, num documento
//! sem DIMASSOC, pela posição) para contar e avisar quantas ficaram no desenho; ver
//! [`cotas_ligadas_a`], que hoje devolve vazio. As ligações em si já são soltas aqui.

use std::collections::HashSet;

use modelo::{Documento2D, Entidade2D, Forma2D, Id, LigacaoCota};

use super::alcas::entidade_editavel;
use super::{Recusa, ResultadoEdicao};
use crate::indice::{IndiceEntidades, UsoDeBlocos, nome_de_bloco_de_cota};
use crate::selecao::Selecao;

/// As cotas ligadas às entidades `alvos` (pela ligação do DIMASSOC ou, num documento sem DIMASSOC,
/// pela regra por posição).
///
/// **PARTE C da etapa 3: hoje devolve vazio.** É o ponto de extensão: [`apagar_entidades`] usa o
/// resultado para avisar quantas cotas ficaram no desenho sem a entidade.
pub fn cotas_ligadas_a(_documento: &Documento2D, _alvos: &[Id<Entidade2D>]) -> Vec<Id<Entidade2D>> {
    Vec::new()
}

/// Apaga as entidades selecionadas (que estão no modelo ou numa folha). Quem chama esvazia a seleção
/// depois (`Selecao::limpar`).
///
/// Recusa: nada selecionado; só janelas da folha selecionadas; nenhuma selecionada no documento.
/// Se há janelas entre as selecionadas, as outras são apagadas e as janelas ficam (com aviso).
pub fn apagar_entidades(documento: &mut Documento2D, selecao: &Selecao) -> ResultadoEdicao {
    if selecao.esta_vazia() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let indice = IndiceEntidades::novo(documento);
    let mut apagar: Vec<Id<Entidade2D>> = Vec::new();
    let mut conjunto: HashSet<Id<Entidade2D>> = HashSet::new();
    let mut janelas = 0usize;
    for &id in selecao.ids() {
        let Some(e) = entidade_editavel(documento, &indice, id) else {
            continue;
        };
        if matches!(e.forma, Forma2D::Janela(_)) {
            janelas += 1;
        } else if conjunto.insert(id) {
            apagar.push(id);
        }
    }
    drop(indice);
    if apagar.is_empty() {
        return ResultadoEdicao::recusado(if janelas > 0 {
            Recusa::JanelasNaoSeApagam
        } else {
            Recusa::EntidadeForaDoDocumento
        });
    }

    // Os desenhos (blocos `*D`) das cotas que saem.
    let blocos_das_cotas: Vec<String> = documento
        .listas()
        .flat_map(<[Entidade2D]>::iter)
        .filter(|e| conjunto.contains(&e.id))
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) if nome_de_bloco_de_cota(&c.nome_bloco) => Some(c.nome_bloco.clone()),
            _ => None,
        })
        .collect();

    // PARTE C: as cotas ligadas (para o aviso); as ligações em si são soltas logo abaixo.
    let ligadas = cotas_ligadas_a(documento, &apagar);

    let mut alteradas: Vec<Id<Entidade2D>> = Vec::new();
    let mut cotas_soltas = 0usize;
    let folhas = documento.folhas.iter_mut().map(|f| &mut f.entidades);
    for lista in std::iter::once(&mut documento.modelo).chain(folhas) {
        for e in lista.iter_mut() {
            if conjunto.contains(&e.id) {
                continue;
            }
            let id = e.id;
            let mudou = match &mut e.forma {
                // O contorno apagado: a janela volta ao retângulo.
                Forma2D::Janela(j) if j.contorno.is_some_and(|c| conjunto.contains(&c)) => {
                    j.contorno = None;
                    true
                }
                Forma2D::Cota(c) => {
                    let mut solta = false;
                    for l in &mut c.ligacoes {
                        if l.entidade.is_some_and(|x| conjunto.contains(&x)) {
                            *l = LigacaoCota::default();
                            solta = true;
                        }
                    }
                    cotas_soltas += usize::from(solta);
                    solta
                }
                Forma2D::Chamada(c) if c.anotacao.is_some_and(|x| conjunto.contains(&x)) => {
                    c.anotacao = None;
                    true
                }
                _ => false,
            };
            if mudou {
                alteradas.push(id);
            }
        }
        lista.retain(|e| !conjunto.contains(&e.id));
    }

    // O bloco `*D` sai com a última cota que o usa (e só se nenhuma inserção o usa).
    if !blocos_das_cotas.is_empty() {
        let usos = UsoDeBlocos::novo(documento);
        for nome in &blocos_das_cotas {
            if usos.usos(nome) == 0
                && let Some(k) = documento
                    .blocos
                    .iter()
                    .position(|b| b.nome.eq_ignore_ascii_case(nome))
            {
                documento.blocos.remove(k);
            }
        }
    }

    let mut r = ResultadoEdicao::feito();
    r.ids_afetados = apagar;
    r.ids_afetados.extend(alteradas.iter().copied());
    if janelas > 0 {
        r.avisar(format!(
            "{janelas} janela(s) da folha não se apagam nesta versão."
        ));
    }
    if cotas_soltas > 0 || !ligadas.is_empty() {
        r.avisar("Cotas ligadas às entidades apagadas não se apagam junto.");
    }
    r
}
