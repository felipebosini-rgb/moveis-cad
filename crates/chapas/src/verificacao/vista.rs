//! O que cada verificação enxerga: o projeto, o contexto e as peças de um móvel.

use std::collections::BTreeMap;

use modelo::{
    Chapa, FerragemAplicada, Id, ItemFerragem, Movel, OrigemUsinagem, PadraoConstrutivo, Projeto,
    Receita, RefObjeto, Usinagem,
};

use super::achado::{ChavesPrevistas, Contexto, PrevisaoDeChaves, RevisoesDoCatalogo};

/// Dados compartilhados por todas as verificações de uma chamada.
pub(super) struct Conferencia<'a> {
    pub(super) projeto: &'a Projeto,
    pub(super) previsao: Option<&'a dyn PrevisaoDeChaves>,
    pub(super) catalogo: Option<&'a dyn RevisoesDoCatalogo>,
    pub(super) versao_motor: u32,
    /// Padrão usado por móvel livre (sem receita).
    padrao_livre: PadraoConstrutivo,
    /// Ferragens de qualquer móvel que unem cada chapa (uma ferragem pode unir chapas de
    /// móveis diferentes).
    pub(super) ferragens_por_chapa: BTreeMap<Id<Chapa>, Vec<Id<FerragemAplicada>>>,
}

impl<'a> Conferencia<'a> {
    pub(super) fn novo(projeto: &'a Projeto, contexto: &Contexto<'a>) -> Self {
        let mut ferragens_por_chapa: BTreeMap<Id<Chapa>, Vec<Id<FerragemAplicada>>> =
            BTreeMap::new();
        for (id, ferragem) in projeto.ferragens().iter() {
            for chapa in &ferragem.chapas {
                let lista = ferragens_por_chapa.entry(*chapa).or_default();
                if !lista.contains(&id) {
                    lista.push(id);
                }
            }
        }
        Conferencia {
            projeto,
            previsao: contexto.previsao,
            catalogo: contexto.catalogo,
            versao_motor: contexto.versao_motor,
            padrao_livre: PadraoConstrutivo::default(),
            ferragens_por_chapa,
        }
    }

    /// A vista de um móvel, ou `None` se ele não existe.
    pub(super) fn vista(&self, id: Id<Movel>) -> Option<Vista<'_>> {
        let movel = self.projeto.moveis().obter(id)?;
        let receita = movel.receita.as_ref();
        let padrao = receita.map_or(&self.padrao_livre, |r| &r.padrao);
        let previstas = match (self.previsao, receita) {
            (Some(p), Some(_)) => p.prever(self.projeto, movel),
            _ => None,
        };
        Some(Vista {
            id,
            movel,
            receita,
            padrao,
            chapas: self.projeto.chapas_do_movel(id).collect(),
            ferragens: self.projeto.ferragens_do_movel(id).collect(),
            previstas,
        })
    }

    /// O item de catálogo de uma ferragem aplicada.
    pub(super) fn item(&self, ferragem: &FerragemAplicada) -> Option<&ItemFerragem> {
        self.projeto.itens_ferragem().obter(ferragem.item)
    }
}

/// Um móvel com as suas chapas e ferragens, em ordem de identificador.
pub(super) struct Vista<'a> {
    pub(super) id: Id<Movel>,
    pub(super) movel: &'a Movel,
    pub(super) receita: Option<&'a Receita>,
    /// O padrão da receita; para móvel livre, o padrão de fábrica.
    pub(super) padrao: &'a PadraoConstrutivo,
    pub(super) chapas: Vec<(Id<Chapa>, &'a Chapa)>,
    pub(super) ferragens: Vec<(Id<FerragemAplicada>, &'a FerragemAplicada)>,
    /// O que a receita gera, pela previsão do contexto (uma vez por móvel). `None` sem
    /// previsão, sem receita ou se a previsão não conseguiu gerar.
    pub(super) previstas: Option<ChavesPrevistas>,
}

/// Se a chapa tem as três medidas positivas. Chapa com medida zero ou negativa é acusada pela
/// verificação de medida e fica fora das verificações geométricas, para não gerar uma
/// enxurrada de achados derivados.
pub(super) fn chapa_com_medidas_validas(chapa: &Chapa) -> bool {
    chapa.comprimento.um() > 0 && chapa.largura.um() > 0 && chapa.espessura.um() > 0
}

/// As peças envolvidas num achado sobre uma usinagem: a chapa e, se a usinagem vem de uma
/// ferragem, a ferragem.
pub(super) fn objetos_da_usinagem(chapa: Id<Chapa>, usinagem: &Usinagem) -> Vec<RefObjeto> {
    let mut objetos = vec![RefObjeto::Chapa(chapa)];
    if let OrigemUsinagem::Ferragem(f) = usinagem.origem() {
        objetos.push(RefObjeto::Ferragem(f));
    }
    objetos
}
