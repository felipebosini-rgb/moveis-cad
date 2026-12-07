//! Apagar as entidades selecionadas.
//!
//! - Tira da lista (o modelo ou a folha) as selecionadas, de uma vez só: apagar várias é **um passo**
//!   (a transação do `modelo` guarda o documento de antes; desfazer devolve cada uma na mesma
//!   posição da lista, com o mesmo `Id`).
//! - **As janelas da folha nunca se apagam** (aviso); o conteúdo de janela não é selecionável.
//! - **`Id` repetido** (modelo e folha com a mesma `Id`: só acontece fora de um projeto, a validação
//!   o recusa): apagar uma apaga as duas, porque a seleção e o apagar trabalham por `Id`.
//! - **A camada travada não se altera** (M1 da revisão do PR 34): as selecionadas de camada travada
//!   ficam, com aviso ("N entidade(s) de camada travada não se apagam."); se todas são travadas,
//!   a edição é recusada ([`Recusa::CamadaTravada`]).
//! - Cota apagada leva o desenho dela (o bloco `*D`) junto, se mais nenhuma cota nem inserção o usa.
//! - O contorno de recorte de janela que se apaga: a janela volta ao retângulo (a referência é
//!   desfeita, senão a validação do projeto recusaria a transação).
//! - A cota (e a chamada) que ficava ligada a uma entidade apagada perde a ligação: a validação do
//!   projeto não aceita ligação para entidade que não existe. A cota **não** é apagada junto.
//!
//! # Cotas ligadas (etapa 3C)
//!
//! - A cota ligada pelo `DIMASSOC` (qualquer ponta, de qualquer tipo) perde a ligação com a
//!   entidade apagada; o desfazer devolve a ligação junto com a entidade (o passo é um só).
//! - Num documento sem associação, as cotas de linear e alinhada que acompanhavam a entidade pela
//!   posição (regra do original, ver [`super::cotas_ligadas_a`]) também são contadas: não guardam
//!   ligação nenhuma, mas ficam no desenho sem a entidade.
//! - O aviso diz quantas cotas ficaram sem a ligação: "N cota(s) perderam a ligação ...". A cota
//!   nunca é apagada junto, e `Documento2D.tem_associacao` não muda.

use std::collections::{HashMap, HashSet};

use modelo::{Documento2D, Entidade2D, Forma2D, Id, LigacaoCota};

use super::alcas::entidade_editavel;
use super::ligacao::{cotas_ligadas_a_todas, lista_tem_ligacao};
use super::{Recusa, ResultadoEdicao};
use crate::indice::{IndiceEntidades, UsoDeBlocos, nome_de_bloco_de_cota};
use crate::selecao::Selecao;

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
    let travadas: HashSet<String> = documento
        .camadas
        .iter()
        .filter(|c| c.travada)
        .map(|c| c.nome.to_lowercase())
        .collect();
    let contornos_travados = crate::exibicao::contornos_de_janelas_travadas(documento);
    let mut contornos_que_ficam = 0usize;
    let mut apagar: Vec<Id<Entidade2D>> = Vec::new();
    let mut conjunto: HashSet<Id<Entidade2D>> = HashSet::new();
    let mut janelas = 0usize;
    // As de camada travada ficam (a camada travada não se altera): quantas, e a primeira camada.
    let mut travadas_que_ficam = 0usize;
    let mut primeira_travada: Option<String> = None;
    for &id in selecao.ids() {
        let Some(e) = entidade_editavel(documento, &indice, id) else {
            continue;
        };
        if matches!(e.forma, Forma2D::Janela(_)) {
            janelas += 1;
        } else if contornos_travados.contains(&id) {
            contornos_que_ficam += 1;
        } else if !travadas.is_empty() && travadas.contains(&e.comuns.camada.to_lowercase()) {
            travadas_que_ficam += 1;
            primeira_travada.get_or_insert_with(|| e.comuns.camada.clone());
        } else if conjunto.insert(id) {
            apagar.push(id);
        }
    }
    drop(indice);
    if apagar.is_empty() {
        return ResultadoEdicao::recusado(if janelas > 0 {
            Recusa::JanelasNaoSeApagam
        } else if let Some(nome) = primeira_travada {
            Recusa::CamadaTravada { nome }
        } else if contornos_que_ficam > 0 {
            Recusa::JanelaTravada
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

    // As cotas que acompanhavam as apagadas **só pela posição** (lista sem nenhuma ligação e
    // documento sem DIMASSOC): contadas aqui, antes de a geometria mudar. As que têm ligação
    // guardada são contadas ao soltar (abaixo); as duas contas são de listas diferentes.
    //
    // Só o modelo e as folhas: são as listas que o laço de soltar (abaixo) percorre e as únicas
    // onde uma entidade se apaga. Os blocos não entram: a conta por bloco, com um `*D` por cota,
    // custava (blocos x selecionadas) e não achava nada (I2 da revisão do PR 34).
    let mut pela_posicao: HashSet<Id<Entidade2D>> = HashSet::new();
    if !documento.tem_associacao {
        for lista in
            std::iter::once(&documento.modelo).chain(documento.folhas.iter().map(|f| &f.entidades))
        {
            if lista_tem_ligacao(lista) {
                continue;
            }
            for (_, cota) in cotas_ligadas_a_todas(lista, &conjunto, false) {
                if !conjunto.contains(&cota) {
                    pela_posicao.insert(cota);
                }
            }
        }
    }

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

    // O bloco `*D` sai com a última cota que o usa (e só se nenhuma inserção o usa). Os blocos a
    // tirar são marcados por posição e saem de uma vez: tirar um a um (`position` + `remove`) custa
    // (blocos x cotas apagadas).
    if !blocos_das_cotas.is_empty() {
        let usos = UsoDeBlocos::novo(documento);
        let mut primeiro_de: HashMap<String, usize> = HashMap::new();
        for (k, b) in documento.blocos.iter().enumerate() {
            primeiro_de.entry(b.nome.to_ascii_lowercase()).or_insert(k);
        }
        let mut sai: HashSet<usize> = HashSet::new();
        for nome in &blocos_das_cotas {
            if usos.usos(nome) == 0
                && let Some(&k) = primeiro_de.get(&nome.to_ascii_lowercase())
            {
                sai.insert(k);
            }
        }
        if !sai.is_empty() {
            let mut k = 0usize;
            documento.blocos.retain(|_| {
                k += 1;
                !sai.contains(&(k - 1))
            });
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
    if travadas_que_ficam > 0 {
        r.avisar(format!(
            "{travadas_que_ficam} entidade(s) de camada travada não se apagam."
        ));
    }
    if contornos_que_ficam > 0 {
        r.avisar(format!(
            "{contornos_que_ficam} contorno(s) de janela travada não se apagam."
        ));
    }
    let perderam = cotas_soltas + pela_posicao.len();
    if perderam > 0 {
        r.avisar(format!(
            "{perderam} cota(s) perderam a ligação; ficam no desenho (não se apagam junto)."
        ));
    }
    r
}
