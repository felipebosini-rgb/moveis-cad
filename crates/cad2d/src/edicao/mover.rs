//! Mover uma alça: a edição em si e a prévia da tela.

use modelo::{Documento2D, Forma2D, Ponto2D};

use super::alcas::{
    AlcaDeEntidade, alcas_da_selecao_com_indice, cota_com_alcas, entidade_editavel,
};
use super::cota::{esboco_da_cota, mover_alca_da_cota};
use super::entidades::{PontoMovido, aplicar_alca, esboco_da_entidade};
use super::geometria::distancia;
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
pub fn mover_alca_de(
    documento: &mut Documento2D,
    alca: &AlcaDeEntidade,
    para: Ponto2D,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    mover_com_pontos(documento, alca, para, ganchos).0
}

/// [`mover_alca_de`] devolvendo também os pontos da entidade comum que andaram (vazio na cota).
///
/// PARTE C: é daqui que as cotas ligadas à entidade serão achadas e refeitas, no mesmo passo.
pub(crate) fn mover_com_pontos(
    documento: &mut Documento2D,
    alca: &AlcaDeEntidade,
    para: Ponto2D,
    ganchos: &dyn Ganchos,
) -> (ResultadoEdicao, Vec<PontoMovido>) {
    if !(para.x.is_finite() && para.y.is_finite()) {
        return (
            ResultadoEdicao::recusado(Recusa::NumeroNaoFinito),
            Vec::new(),
        );
    }
    let indice = IndiceEntidades::novo(documento);
    let Some(e) = entidade_editavel(documento, &indice, alca.entidade) else {
        return (
            ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento),
            Vec::new(),
        );
    };
    if matches!(e.forma, Forma2D::Cota(_)) {
        drop(indice);
        return (
            mover_alca_da_cota(documento, alca.entidade, &alca.alca, para, ganchos),
            Vec::new(),
        );
    }
    // Soltar a alça onde ela já está (clique sem arrastar) não muda nada.
    if distancia(para, alca.alca.ponto) <= 1e-9 {
        return (ResultadoEdicao::recusado(Recusa::NadaMudou), Vec::new());
    }
    let antes = e.clone();
    let Some(e) = indice.entidade_mut(documento, alca.entidade) else {
        return (
            ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento),
            Vec::new(),
        );
    };
    let pontos = match aplicar_alca(e, &alca.alca, para) {
        Ok(p) => p,
        Err(r) => return (ResultadoEdicao::recusado(r), Vec::new()),
    };
    if !e.numeros_finitos() {
        *e = antes;
        return (
            ResultadoEdicao::recusado(Recusa::NumeroNaoFinito),
            Vec::new(),
        );
    }
    if *e == antes {
        return (ResultadoEdicao::recusado(Recusa::NadaMudou), Vec::new());
    }
    let mut r = ResultadoEdicao::feito();
    r.ids_afetados.push(alca.entidade);
    (r, pontos)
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
