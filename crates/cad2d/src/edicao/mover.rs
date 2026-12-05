//! Mover uma alça: a edição em si e a prévia da tela.

use modelo::{Documento2D, Forma2D, Ponto2D};

use super::acompanhar::mover_entidade_e_cotas;
use super::alcas::{
    AlcaDeEntidade, alcas_da_entidade, alcas_da_selecao_com_indice, cota_com_alcas,
    entidade_editavel, recusa_se_travada,
};
use super::cota::{esboco_da_cota, mover_alca_da_cota};
use super::entidades::esboco_da_entidade;
use super::{Recusa, ResultadoEdicao, Segmento};
use crate::documento::Ganchos;
use crate::indice::IndiceEntidades;
use crate::selecao::{LIMITE_ENTIDADES_COM_ALCAS, Selecao};

/// Move a alça de número `indice_da_alca` (a posição em [`super::alcas_da_selecao`]) para `para`.
///
/// - Entidade comum: muda a geometria ([`aplicar_alca`]).
/// - Cota linear ou alinhada: muda os pontos pela semântica do AutoCAD (ver [`super::cota`]) e
///   redesenha o `*D` com os `ganchos` (use [`crate::GanchosCotas`]).
/// - Número que não é finito, alça solta onde estava e movimento que deixa tudo igual: recusa e o
///   documento fica como estava (nada vai ao histórico).
/// - Mais de [`LIMITE_ENTIDADES_COM_ALCAS`] selecionadas: nenhuma alça, recusa.
///
/// Raio, diâmetro, angular, ordenada, hachura, spline e elipse não têm alça (a recusa diz qual).
pub fn mover_alca(
    documento: &mut Documento2D,
    selecao: &Selecao,
    indice_da_alca: usize,
    para: Ponto2D,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    if selecao.esta_vazia() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    if !selecao.cabem_alcas() {
        return ResultadoEdicao::recusado(Recusa::MuitasSelecionadas {
            quantidade: selecao.quantidade(),
            limite: LIMITE_ENTIDADES_COM_ALCAS,
        });
    }
    let indice = IndiceEntidades::novo(documento);
    let alcas = alcas_da_selecao_com_indice(documento, &indice, selecao);
    let Some(alca) = alcas.get(indice_da_alca).copied() else {
        let unica = selecao
            .unica()
            .and_then(|id| entidade_editavel(documento, &indice, id));
        let motivo = match unica {
            Some(e) if matches!(&e.forma, Forma2D::Cota(c) if !cota_com_alcas(c.tipo)) => {
                Recusa::CotaSemAlcas
            }
            Some(_) if alcas.is_empty() => Recusa::EntidadeSemAlcas,
            _ => Recusa::AlcaInexistente {
                indice: indice_da_alca,
            },
        };
        return ResultadoEdicao::recusado(motivo);
    };
    drop(indice);
    mover_alca_de(documento, &alca, para, ganchos)
}

/// Move a alça `alca` (de [`super::alcas_da_selecao`]) para `para`. É o que [`mover_alca`] faz depois
/// de achar a alça.
///
/// A alça tem de vir de `alcas_da_selecao` **do documento atual**: ela é conferida contra as alças
/// da entidade como está agora, e uma alça velha (lida antes de outra edição) ou montada à mão é
/// recusada ([`Recusa::AlcaDesatualizada`]) sem mudar nada.
pub fn mover_alca_de(
    documento: &mut Documento2D,
    alca: &AlcaDeEntidade,
    para: Ponto2D,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    mover_com_pontos(documento, alca, para, ganchos)
}

/// A edição de verdade: a cota leva a alça da cota ([`mover_alca_da_cota`]); a entidade comum anda e
/// as cotas ligadas a ela vão junto, no mesmo passo ([`mover_entidade_e_cotas`]).
fn mover_com_pontos(
    documento: &mut Documento2D,
    alca: &AlcaDeEntidade,
    para: Ponto2D,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    if !(para.x.is_finite() && para.y.is_finite()) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let indice = IndiceEntidades::novo(documento);
    let Some(e) = entidade_editavel(documento, &indice, alca.entidade) else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    // A camada travada não se altera.
    if let Some(r) = recusa_se_travada(documento, e) {
        return ResultadoEdicao::recusado(r);
    }
    // A alça tem de ser uma das alças da entidade **como ela está agora**: a conta da edição parte
    // de `alca.ponto` (a translação, por exemplo), e uma alça velha ou montada à mão moveria a
    // entidade pela diferença errada (observação 2 da revisão do PR 34).
    if !alcas_da_entidade(e).contains(&alca.alca) {
        return ResultadoEdicao::recusado(Recusa::AlcaDesatualizada);
    }
    let e_cota = matches!(e.forma, Forma2D::Cota(_));
    drop(indice);
    if e_cota {
        return mover_alca_da_cota(documento, alca.entidade, &alca.alca, para, ganchos);
    }
    mover_entidade_e_cotas(documento, &alca.alca, alca.entidade, para, ganchos)
}

/// Os segmentos do esboço da alça em `para`, para a prévia da tela durante o arrasto: a entidade
/// como ficaria (e, na cota, as duas linhas de chamada e a linha de cota). **Não muda o documento.**
/// Vazio se a entidade não está no documento. Quem arrasta monta o índice uma vez
/// ([`IndiceEntidades::novo`]) e o repete a cada movimento do ponteiro.
pub fn esboco_da_alca(
    documento: &Documento2D,
    indice: &IndiceEntidades,
    alca: &AlcaDeEntidade,
    para: Ponto2D,
) -> Vec<Segmento> {
    let Some(e) = entidade_editavel(documento, indice, alca.entidade) else {
        return Vec::new();
    };
    match &e.forma {
        Forma2D::Cota(c) if cota_com_alcas(c.tipo) => {
            if !(para.x.is_finite() && para.y.is_finite()) {
                return vec![(alca.alca.ponto, para)];
            }
            esboco_da_cota(documento, c, alca.alca.tipo, para)
        }
        Forma2D::Cota(_) => Vec::new(),
        _ => esboco_da_entidade(e, &alca.alca, para),
    }
}
