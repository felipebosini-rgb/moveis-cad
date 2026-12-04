//! Móvel livre: o usuário aplica a ferragem entre duas chapas (ou numa, no puxador) e o
//! programa calcula a área de contato pela geometria e usa as mesmas regras do motor.
//!
//! Nas junções borda-face (minifix, cavilha, parafuso) a ordem das chapas é acertada pela
//! geometria: a que recebe o furo de face vem primeiro. Nas outras regras a ordem é a da
//! [tabela de regras](crate::regras). Sem contato, ou geometria que não serve à regra, é
//! erro com a frase do motivo; nada é gravado.

use modelo::{
    Chapa, FerragemAplicada, Id, ItemFerragem, Medida, Origem, OrigemUsinagem, Projeto, Registro,
    RegraFuracao,
};

use crate::aplicacao::{ErroAplicacao, UsinagensPorChapa, agrupar, geo_no_movel};
use crate::geometria::ChapaNoEspaco;
use crate::ids::FonteIds;
use crate::regras::{self, ErroRegra, juncao_borda_face};

/// A ferragem aplicada e as usinagens que ela põe em cada chapa.
#[derive(Clone, Debug, PartialEq)]
pub struct AplicacaoFerragem {
    pub id: Id<FerragemAplicada>,
    pub ferragem: FerragemAplicada,
    pub usinagens: UsinagensPorChapa,
}

#[allow(clippy::too_many_arguments)]
fn aplicar_com_geos(
    id: Id<FerragemAplicada>,
    movel: Id<modelo::Movel>,
    mut chapas: Vec<Id<Chapa>>,
    mut geos: Vec<ChapaNoEspaco>,
    item_id: Id<ItemFerragem>,
    item: &ItemFerragem,
    posicao: Medida,
    afastamento: Option<Medida>,
) -> Result<AplicacaoFerragem, ErroAplicacao> {
    let borda_face = matches!(
        item.regra,
        RegraFuracao::Minifix(_) | RegraFuracao::Cavilha(_) | RegraFuracao::ParafusoMontagem(_)
    );
    if borda_face
        && let [a, b] = geos.as_slice()
        && juncao_borda_face(a, b) == Err(ErroRegra::PapeisTrocados)
    {
        geos.swap(0, 1);
        chapas.swap(0, 1);
    }
    let calc = regras::calcular(
        &item.regra,
        &geos,
        posicao,
        afastamento,
        None,
        OrigemUsinagem::Ferragem(id),
    )
    .map_err(ErroAplicacao::Regra)?;
    let usinagens = agrupar(&chapas, calc.usinagens);
    Ok(AplicacaoFerragem {
        id,
        ferragem: FerragemAplicada {
            movel,
            item: item_id,
            origem: Origem::Manual,
            chapas,
            posicao,
            afastamento,
            comprimento_nominal: None,
            etiquetas: Vec::new(),
        },
        usinagens,
    })
}

/// Versão pura: as chapas (do mesmo móvel, já posicionadas), o item e a posição entram; a
/// ferragem (origem manual, com o identificador `id`) e as usinagens saem.
pub fn aplicar_ferragem(
    id: Id<FerragemAplicada>,
    chapas: &[(Id<Chapa>, &Chapa)],
    item_id: Id<ItemFerragem>,
    item: &ItemFerragem,
    posicao: Medida,
    afastamento: Option<Medida>,
) -> Result<AplicacaoFerragem, ErroAplicacao> {
    let movel = chapas.first().ok_or(ErroAplicacao::SemChapas)?.1.movel;
    if chapas.iter().any(|(_, c)| c.movel != movel) {
        return Err(ErroAplicacao::ChapasDeMoveisDiferentes);
    }
    let geos = chapas
        .iter()
        .map(|(_, c)| ChapaNoEspaco::de_chapa(c))
        .collect::<Result<Vec<_>, _>>()
        .map_err(ErroAplicacao::Geometria)?;
    aplicar_com_geos(
        id,
        movel,
        chapas.iter().map(|(i, _)| *i).collect(),
        geos,
        item_id,
        item,
        posicao,
        afastamento,
    )
}

/// Versão transacional: lê as chapas e o item do projeto, aplica a regra e grava a ferragem
/// (no móvel da primeira chapa) e as usinagens. As chapas podem ser de móveis diferentes
/// (união entre módulos): a geometria é levada para o sistema do móvel da primeira.
pub fn aplicar_ferragem_no_projeto(
    projeto: &mut Projeto,
    chapas: &[Id<Chapa>],
    item: Id<ItemFerragem>,
    posicao: Medida,
    afastamento: Option<Medida>,
    ids: &mut dyn FonteIds,
) -> Result<(AplicacaoFerragem, Registro), ErroAplicacao> {
    let primeira = *chapas.first().ok_or(ErroAplicacao::SemChapas)?;
    let movel = projeto
        .obter(primeira)
        .ok_or(ErroAplicacao::ChapaInexistente(primeira))?
        .movel;
    let it = projeto
        .obter(item)
        .ok_or(ErroAplicacao::ItemInexistente(item))?
        .clone();
    let mut geos = Vec::new();
    for c in chapas {
        let chapa = projeto
            .obter(*c)
            .ok_or(ErroAplicacao::ChapaInexistente(*c))?;
        geos.push(geo_no_movel(projeto.vista(), chapa, movel)?);
    }
    let mut id = Id::de_uuid(ids.novo_uuid());
    while projeto.obter(id).is_some() {
        id = Id::de_uuid(ids.novo_uuid());
    }
    let ap = aplicar_com_geos(
        id,
        movel,
        chapas.to_vec(),
        geos,
        item,
        &it,
        posicao,
        afastamento,
    )?;
    // As usinagens entram na ordem canônica (ver `ordenar_usinagens`), a mesma do recálculo:
    // a lista gravada não depende da ordem em que as ferragens manuais foram aplicadas.
    let mut manuais = crate::aplicacao::ferragens_manuais(projeto.vista());
    manuais.insert(ap.id);
    let ((), registro) = projeto.transacao("Aplicar ferragem", |tx| {
        tx.inserir_com_id(ap.id, ap.ferragem.clone())?;
        for (c, us) in &ap.usinagens {
            let us = us.clone();
            tx.alterar(*c, |ch| {
                ch.usinagens.extend(us);
                crate::aplicacao::ordenar_usinagens(&mut ch.usinagens, &manuais);
            })?;
        }
        Ok(())
    })?;
    Ok((ap, registro))
}
