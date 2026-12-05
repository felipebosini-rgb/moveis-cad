//! O resultado do motor aplicado ao projeto, por transação, e a simulação do recálculo.
//!
//! "Nada recalcula sozinho": a interface chama [`comparar_movel`] para mostrar o que mudaria
//! e só chama [`recalcular_movel`] quando o usuário decide.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use modelo::{
    Alteracao, AvisoAceito, Chapa, Chave, ChaveFerragem, FerragemAplicada, Id, IdQualquer,
    ItemFerragem, Movel, Origem, OrigemUsinagem, Projeto, Registro, Usinagem, VistaProjeto,
};
use serde::{Deserialize, Serialize};

use crate::VERSAO_MOTOR;
use crate::geometria::{ChapaNoEspaco, ErroGeometria};
use crate::ids::{FonteIds, IdsAleatorios};
use crate::motor::{Entrada, ErroGeracao, Geracao, gerar};
use crate::pendencia::{CodigoPendencia, Pendencia};
use crate::regras::{self, ErroRegra};

/// Por que a operação no projeto não foi feita (nada mudou).
#[derive(Clone, Debug, PartialEq)]
pub enum ErroAplicacao {
    MovelInexistente(Id<Movel>),
    /// O móvel não tem receita (móvel livre): não há o que recalcular.
    MovelLivre(Id<Movel>),
    ChapaInexistente(Id<Chapa>),
    ItemInexistente(Id<ItemFerragem>),
    /// Sem chapa nenhuma para a ferragem.
    SemChapas,
    /// Na versão pura de `aplicar_ferragem`, as chapas precisam ser do mesmo móvel.
    ChapasDeMoveisDiferentes,
    Geracao(ErroGeracao),
    Regra(ErroRegra),
    Geometria(ErroGeometria),
    Modelo(modelo::Erro),
}

impl fmt::Display for ErroAplicacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroAplicacao::MovelInexistente(id) => write!(f, "o móvel {id} não existe"),
            ErroAplicacao::MovelLivre(id) => {
                write!(
                    f,
                    "o móvel {id} é livre (sem receita); não há o que recalcular"
                )
            }
            ErroAplicacao::ChapaInexistente(id) => write!(f, "a chapa {id} não existe"),
            ErroAplicacao::ItemInexistente(id) => {
                write!(f, "o item de ferragem {id} não está no catálogo do projeto")
            }
            ErroAplicacao::SemChapas => f.write_str("a ferragem precisa de pelo menos uma chapa"),
            ErroAplicacao::ChapasDeMoveisDiferentes => {
                f.write_str("as chapas são de móveis diferentes")
            }
            ErroAplicacao::Geracao(e) => e.fmt(f),
            ErroAplicacao::Regra(e) => write!(f, "a ferragem não pode ser aplicada: {e}"),
            ErroAplicacao::Geometria(e) => e.fmt(f),
            ErroAplicacao::Modelo(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ErroAplicacao {}

impl From<ErroGeracao> for ErroAplicacao {
    fn from(e: ErroGeracao) -> Self {
        ErroAplicacao::Geracao(e)
    }
}

impl From<modelo::Erro> for ErroAplicacao {
    fn from(e: modelo::Erro) -> Self {
        ErroAplicacao::Modelo(e)
    }
}

/// Usinagens agrupadas por chapa.
pub type UsinagensPorChapa = Vec<(Id<Chapa>, Vec<Usinagem>)>;

/// O que um recálculo mudou (ou mudaria) no projeto.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResumoGeracao {
    pub chapas_novas: Vec<Chave>,
    pub chapas_alteradas: Vec<Chave>,
    pub chapas_removidas: Vec<Chave>,
    pub ferragens_novas: Vec<ChaveFerragem>,
    pub ferragens_alteradas: Vec<ChaveFerragem>,
    pub ferragens_removidas: Vec<ChaveFerragem>,
    /// Chapas e ferragens manuais tocadas: usinagens de ferragem manual refeitas, ou
    /// ferragem manual removida porque uma chapa que ela unia deixou de existir.
    pub manuais_alterados: Vec<IdQualquer>,
    pub manuais_removidos: Vec<IdQualquer>,
    /// Avisos aceitos ("ciente") removidos porque citavam uma chapa ou ferragem que saiu. O
    /// conteúdo de cada um está no "antes" do registro.
    pub avisos_aceitos_removidos: Vec<Id<AvisoAceito>>,
    /// A versão do motor gravada na receita muda.
    pub motor_muda: bool,
    pub ajustes_orfaos: Vec<usize>,
    pub pendencias: Vec<Pendencia>,
}

/// Diferença entre o projeto como está e como ficaria se o móvel fosse recalculado agora.
pub type Diferenca = ResumoGeracao;

impl ResumoGeracao {
    /// Se nada mudaria (pendências e órfãos não contam).
    pub fn e_vazio(&self) -> bool {
        self.chapas_novas.is_empty()
            && self.chapas_alteradas.is_empty()
            && self.chapas_removidas.is_empty()
            && self.ferragens_novas.is_empty()
            && self.ferragens_alteradas.is_empty()
            && self.ferragens_removidas.is_empty()
            && self.manuais_alterados.is_empty()
            && self.manuais_removidos.is_empty()
            && self.avisos_aceitos_removidos.is_empty()
            && !self.motor_muda
    }

    fn de_registro(r: &Registro, ajustes_orfaos: Vec<usize>, pendencias: Vec<Pendencia>) -> Self {
        let mut s = ResumoGeracao {
            ajustes_orfaos,
            pendencias,
            ..Default::default()
        };
        fn classificar<T, K>(
            antes: Option<&T>,
            depois: Option<&T>,
            chave: Option<K>,
            obj: IdQualquer,
            listas: [&mut Vec<K>; 3],
            manuais: (&mut Vec<IdQualquer>, &mut Vec<IdQualquer>),
        ) {
            let [novas, alteradas, removidas] = listas;
            match (chave, antes.is_some(), depois.is_some()) {
                (Some(k), false, _) => novas.push(k),
                (Some(k), true, false) => removidas.push(k),
                (Some(k), true, true) => alteradas.push(k),
                (None, _, false) => manuais.1.push(obj),
                (None, _, true) => manuais.0.push(obj),
            }
        }
        for a in &r.alteracoes {
            match a {
                Alteracao::Chapas(e) => {
                    let chave = e
                        .antes
                        .as_ref()
                        .or(e.depois.as_ref())
                        .and_then(|c| c.chave().cloned());
                    classificar(
                        e.antes.as_ref(),
                        e.depois.as_ref(),
                        chave,
                        e.objeto(),
                        [
                            &mut s.chapas_novas,
                            &mut s.chapas_alteradas,
                            &mut s.chapas_removidas,
                        ],
                        (&mut s.manuais_alterados, &mut s.manuais_removidos),
                    );
                }
                Alteracao::Ferragens(e) => {
                    let chave = e
                        .antes
                        .as_ref()
                        .or(e.depois.as_ref())
                        .and_then(|f| f.chave().cloned());
                    classificar(
                        e.antes.as_ref(),
                        e.depois.as_ref(),
                        chave,
                        e.objeto(),
                        [
                            &mut s.ferragens_novas,
                            &mut s.ferragens_alteradas,
                            &mut s.ferragens_removidas,
                        ],
                        (&mut s.manuais_alterados, &mut s.manuais_removidos),
                    );
                }
                Alteracao::AvisosAceitos(e) if e.depois.is_none() => {
                    s.avisos_aceitos_removidos.push(e.id);
                }
                Alteracao::Moveis(e) => {
                    let motor = |m: &Option<Movel>| {
                        m.as_ref().and_then(|m| m.receita.as_ref()).map(|r| r.motor)
                    };
                    if motor(&e.antes) != motor(&e.depois) {
                        s.motor_muda = true;
                    }
                }
                _ => {}
            }
        }
        for l in [
            &mut s.chapas_novas,
            &mut s.chapas_alteradas,
            &mut s.chapas_removidas,
        ] {
            l.sort();
        }
        for l in [
            &mut s.ferragens_novas,
            &mut s.ferragens_alteradas,
            &mut s.ferragens_removidas,
        ] {
            l.sort();
        }
        s.avisos_aceitos_removidos.sort();
        s
    }
}

/// A chapa posta no sistema do móvel `referencia` (compõe as posições dos móveis quando ela
/// é de outro móvel). Lê pela vista do projeto (`projeto.vista()`, ou `tx.projeto()` dentro de
/// uma transação).
pub fn geo_no_movel(
    projeto: VistaProjeto<'_>,
    chapa: &Chapa,
    referencia: Id<Movel>,
) -> Result<ChapaNoEspaco, ErroAplicacao> {
    if chapa.movel == referencia {
        return ChapaNoEspaco::de_chapa(chapa).map_err(ErroAplicacao::Geometria);
    }
    let mr = projeto
        .obter(referencia)
        .ok_or(ErroAplicacao::MovelInexistente(referencia))?;
    let mc = projeto
        .obter(chapa.movel)
        .ok_or(ErroAplicacao::MovelInexistente(chapa.movel))?;
    let t = mr
        .posicao
        .inversa()
        .compor(&mc.posicao)
        .compor(&chapa.posicao);
    ChapaNoEspaco::de_partes(chapa.dimensoes(), &t).map_err(ErroAplicacao::Geometria)
}

/// Junta as usinagens de um cálculo por chapa, na ordem das chapas.
pub(crate) fn agrupar(
    chapas: &[Id<Chapa>],
    usinagens: Vec<(usize, Usinagem)>,
) -> UsinagensPorChapa {
    let mut por: BTreeMap<usize, Vec<Usinagem>> = BTreeMap::new();
    for (i, u) in usinagens {
        por.entry(i).or_default().push(u);
    }
    por.into_iter()
        .filter_map(|(i, us)| chapas.get(i).map(|c| (*c, us)))
        .collect()
}

/// As usinagens que a ferragem exige, pela regra do item, nas chapas que ela une (lidas do
/// projeto). É o que refaz as usinagens das ferragens manuais. Lê pela vista do projeto
/// (`projeto.vista()`, ou `tx.projeto()` dentro de uma transação).
pub fn usinagens_da_ferragem(
    projeto: VistaProjeto<'_>,
    id: Id<FerragemAplicada>,
    f: &FerragemAplicada,
) -> Result<UsinagensPorChapa, ErroAplicacao> {
    let item = projeto
        .obter(f.item)
        .ok_or(ErroAplicacao::ItemInexistente(f.item))?;
    let mut geos = Vec::new();
    for c in &f.chapas {
        let chapa = projeto
            .obter(*c)
            .ok_or(ErroAplicacao::ChapaInexistente(*c))?;
        geos.push(geo_no_movel(projeto, chapa, f.movel)?);
    }
    let calc = regras::calcular(
        &item.regra,
        &geos,
        f.posicao,
        f.afastamento,
        None,
        OrigemUsinagem::Ferragem(id),
    )
    .map_err(ErroAplicacao::Regra)?;
    Ok(agrupar(&f.chapas, calc.usinagens))
}

/// As ferragens manuais do projeto (origem `Manual`), para a ordem canônica das usinagens.
pub(crate) fn ferragens_manuais(projeto: VistaProjeto<'_>) -> BTreeSet<Id<FerragemAplicada>> {
    projeto
        .ferragens()
        .iter()
        .filter(|(_, f)| f.origem == Origem::Manual)
        .map(|(id, _)| id)
        .collect()
}

/// **Ordem canônica das usinagens de uma chapa**, a mesma em todo caminho que as grava
/// ([`recalcular_movel`] e [`aplicar_ferragem_no_projeto`](crate::aplicar_ferragem_no_projeto)):
/// primeiro as que não são de ferragem manual, na ordem em que a geração (ou o usuário) as pôs
/// (rasgo da receita, ferragens geradas por chave, usinagens manuais); depois as das ferragens
/// manuais, agrupadas por ferragem em ordem de identificador, cada grupo na ordem da regra.
/// Assim a lista gravada não depende da ordem em que o usuário aplicou as ferragens, e o
/// recálculo não a muda. A ordenação é estável.
pub(crate) fn ordenar_usinagens(
    usinagens: &mut [Usinagem],
    manuais: &BTreeSet<Id<FerragemAplicada>>,
) {
    usinagens.sort_by_key(|u| match u.origem() {
        OrigemUsinagem::Ferragem(f) if manuais.contains(&f) => Some(f),
        _ => None,
    });
}

fn de_ferragem_em(u: &Usinagem, conjunto: &BTreeSet<Id<FerragemAplicada>>) -> bool {
    matches!(u.origem(), OrigemUsinagem::Ferragem(f) if conjunto.contains(&f))
}

/// As chapas e ferragens geradas que o móvel já tem, por chave.
pub(crate) fn existentes(
    projeto: &Projeto,
    movel: Id<Movel>,
) -> (
    BTreeMap<Chave, Id<Chapa>>,
    BTreeMap<ChaveFerragem, Id<FerragemAplicada>>,
) {
    let chapas = projeto
        .chapas_do_movel(movel)
        .filter_map(|(id, c)| c.chave().map(|k| (k.clone(), id)))
        .collect();
    let ferragens = projeto
        .ferragens_do_movel(movel)
        .filter_map(|(id, f)| f.chave().map(|k| (k.clone(), id)))
        .collect();
    (chapas, ferragens)
}

/// O que o recálculo tira do projeto e as ferragens manuais cujas usinagens ele refaz.
struct PlanoRecalculo {
    chapas_remover: BTreeSet<Id<Chapa>>,
    ferragens_remover: BTreeSet<Id<FerragemAplicada>>,
    regenerar: Vec<Id<FerragemAplicada>>,
}

type Existentes<'a> = (
    &'a BTreeMap<Chave, Id<Chapa>>,
    &'a BTreeMap<ChaveFerragem, Id<FerragemAplicada>>,
);

fn planejar(
    projeto: &Projeto,
    movel: Id<Movel>,
    ger: &Geracao,
    (chapas_exist, ferragens_exist): Existentes<'_>,
) -> PlanoRecalculo {
    let geradas_c: BTreeSet<Id<Chapa>> = ger.chapas.iter().map(|c| c.id).collect();
    let geradas_f: BTreeSet<Id<FerragemAplicada>> = ger.ferragens.iter().map(|f| f.id).collect();
    let chapas_remover: BTreeSet<Id<Chapa>> = chapas_exist
        .values()
        .filter(|id| !geradas_c.contains(id))
        .copied()
        .collect();
    let mut ferragens_remover: BTreeSet<Id<FerragemAplicada>> = ferragens_exist
        .values()
        .filter(|id| !geradas_f.contains(id))
        .copied()
        .collect();
    let chapas_do_movel: BTreeSet<Id<Chapa>> = projeto
        .chapas_do_movel(movel)
        .map(|(id, _)| id)
        .filter(|id| !chapas_remover.contains(id))
        .chain(geradas_c.iter().copied())
        .collect();
    let mut regenerar = Vec::new();
    for (id, f) in projeto.ferragens().iter() {
        if f.origem != Origem::Manual {
            continue;
        }
        if f.chapas.iter().any(|c| chapas_remover.contains(c)) {
            ferragens_remover.insert(id);
        } else if f.movel == movel || f.chapas.iter().any(|c| chapas_do_movel.contains(c)) {
            regenerar.push(id);
        }
    }
    PlanoRecalculo {
        chapas_remover,
        ferragens_remover,
        regenerar,
    }
}

/// Se gravar a geração `ger` do móvel (o que [`recalcular_movel`] faz) mudaria o projeto: o
/// mesmo que [`comparar_movel`] não vazio, fora a versão do motor gravada na receita, mas sem
/// copiar o projeto nem gerar de novo. Faz as mesmas contas do recálculo (as mesmas chaves,
/// remoções e usinagens refeitas das ferragens manuais) sobre cópias só das chapas tocadas.
/// `ger` precisa ter saído de [`gerar`] com os identificadores de [`existentes`].
pub(crate) fn recalculo_muda(
    projeto: &Projeto,
    movel: Id<Movel>,
    ger: &Geracao,
    existentes: Existentes<'_>,
) -> bool {
    let (chapas_exist, ferragens_exist) = existentes;
    let plano = planejar(projeto, movel, ger, existentes);
    if !plano.chapas_remover.is_empty() || !plano.ferragens_remover.is_empty() {
        return true;
    }
    // Chapas geradas: a mesma chave, o mesmo identificador e o mesmo conteúdo (etiquetas e
    // nome são do usuário e ficam). As usinagens das ferragens manuais são refeitas abaixo.
    let mut finais: BTreeMap<Id<Chapa>, Chapa> = BTreeMap::new();
    for cg in &ger.chapas {
        let Some(antes) = cg
            .chapa
            .chave()
            .filter(|k| chapas_exist.get(*k) == Some(&cg.id))
            .and_then(|_| projeto.obter(cg.id))
        else {
            return true;
        };
        let mut nova = cg.chapa.clone();
        nova.etiquetas.clone_from(&antes.etiquetas);
        nova.nome.clone_from(&antes.nome);
        nova.numero = antes.numero;
        let sem_usinagens = |c: &Chapa| Chapa {
            usinagens: Vec::new(),
            ..c.clone()
        };
        if sem_usinagens(&nova) != sem_usinagens(antes) {
            return true;
        }
        finais.insert(cg.id, nova);
    }
    for fg in &ger.ferragens {
        let Some(antes) = fg
            .ferragem
            .chave()
            .filter(|k| ferragens_exist.get(*k) == Some(&fg.id))
            .and_then(|_| projeto.obter(fg.id))
        else {
            return true;
        };
        let mut nova = fg.ferragem.clone();
        nova.etiquetas.clone_from(&antes.etiquetas);
        if &nova != antes {
            return true;
        }
    }
    // Ferragens manuais: as usinagens refeitas, na mesma ordem do recálculo. A geometria das
    // chapas geradas é a gravada (conferido acima), então a conta pode ler o projeto.
    for fid in plano.regenerar {
        let Some(f) = projeto.obter(fid) else {
            continue;
        };
        let calculo = usinagens_da_ferragem(projeto.vista(), fid, f);
        let so_esta: BTreeSet<Id<FerragemAplicada>> = [fid].into_iter().collect();
        for c in &f.chapas {
            if let Some(atual) = projeto.obter(*c) {
                finais
                    .entry(*c)
                    .or_insert_with(|| atual.clone())
                    .usinagens
                    .retain(|u| !de_ferragem_em(u, &so_esta));
            }
        }
        if let Ok(lista) = calculo {
            for (cid, us) in lista {
                if let Some(atual) = projeto.obter(cid) {
                    finais
                        .entry(cid)
                        .or_insert_with(|| atual.clone())
                        .usinagens
                        .extend(us);
                }
            }
        }
    }
    let manuais = ferragens_manuais(projeto.vista());
    for chapa in finais.values_mut() {
        ordenar_usinagens(&mut chapa.usinagens, &manuais);
    }
    finais
        .iter()
        .any(|(id, nova)| projeto.obter(*id) != Some(nova))
}

/// Recalcula o móvel e grava o resultado numa transação (um passo de desfazer).
///
/// - Roda [`gerar`] com as chaves que já existem: a mesma chave mantém o identificador, as
///   etiquetas e o nome dado pelo usuário.
/// - Remove as chapas e ferragens geradas que deixaram de ser geradas, em cascata
///   ([`modelo::Tx::remover_chapa_em_cascata`] e
///   [`modelo::Tx::remover_ferragem_em_cascata`]): saem junto as usinagens dessas ferragens
///   e os avisos aceitos que citam o que saiu (listados em
///   [`ResumoGeracao::avisos_aceitos_removidos`]).
/// - Não toca nas chapas e ferragens manuais, com duas exceções: refaz as usinagens das
///   ferragens manuais que tocam chapas do móvel (as chapas geradas voltam sem elas), e
///   remove a ferragem manual que unia uma chapa que deixou de existir (fica no resumo).
/// - Grava `receita.motor = VERSAO_MOTOR`.
pub fn recalcular_movel(
    projeto: &mut Projeto,
    movel: Id<Movel>,
    ids: &mut dyn FonteIds,
) -> Result<(ResumoGeracao, Registro), ErroAplicacao> {
    let m = projeto
        .obter(movel)
        .ok_or(ErroAplicacao::MovelInexistente(movel))?
        .clone();
    let receita = m.receita.clone().ok_or(ErroAplicacao::MovelLivre(movel))?;
    let (chapas_exist, ferragens_exist) = existentes(projeto, movel);
    let ger = gerar(
        &Entrada {
            movel,
            receita: &receita,
            ajustes: &m.ajustes,
            catalogo: &*projeto,
            chapas_existentes: &chapas_exist,
            ferragens_existentes: &ferragens_exist,
        },
        ids,
    )?;

    let PlanoRecalculo {
        chapas_remover,
        ferragens_remover,
        regenerar,
    } = planejar(projeto, movel, &ger, (&chapas_exist, &ferragens_exist));
    let pendencias = ger.pendencias.clone();
    let orfaos = ger.ajustes_orfaos.clone();

    let (pendencias, registro) = projeto.transacao("Recalcular móvel", |tx| {
        let mut pend = pendencias;
        // Ferragens que saem, com as usinagens delas em qualquer chapa e os avisos aceitos
        // que as citam; depois as chapas que saem, com as ferragens que ainda as unem e os
        // avisos aceitos que as citam. Uma cascata pode já ter levado o objeto da seguinte.
        for id in &ferragens_remover {
            if tx.obter(*id).is_some() {
                tx.remover_ferragem_em_cascata(*id)?;
            }
        }
        for id in &chapas_remover {
            if tx.obter(*id).is_some() {
                tx.remover_chapa_em_cascata(*id)?;
            }
        }
        for cg in &ger.chapas {
            let mut nova = cg.chapa.clone();
            match tx.obter(cg.id) {
                Some(antes) => {
                    nova.etiquetas = antes.etiquetas.clone();
                    nova.nome = antes.nome.clone();
                    nova.numero = antes.numero;
                    tx.substituir(cg.id, nova)?;
                }
                None => tx.inserir_com_id(cg.id, nova)?,
            }
        }
        for fg in &ger.ferragens {
            let mut nova = fg.ferragem.clone();
            match tx.obter(fg.id) {
                Some(antes) => {
                    nova.etiquetas = antes.etiquetas.clone();
                    tx.substituir(fg.id, nova)?;
                }
                None => tx.inserir_com_id(fg.id, nova)?,
            }
        }
        let mut tocadas: BTreeSet<Id<Chapa>> = BTreeSet::new();
        for fid in regenerar {
            let Some(f) = tx.obter(fid).cloned() else {
                continue;
            };
            let calculo = usinagens_da_ferragem(tx.projeto(), fid, &f);
            let so_esta: BTreeSet<Id<FerragemAplicada>> = [fid].into_iter().collect();
            for c in &f.chapas {
                if tx.obter(*c).is_some() {
                    tocadas.insert(*c);
                    tx.alterar(*c, |ch| {
                        ch.usinagens.retain(|u| !de_ferragem_em(u, &so_esta))
                    })?;
                }
            }
            match calculo {
                Ok(lista) => {
                    for (cid, us) in lista {
                        tx.alterar(cid, |ch| ch.usinagens.extend(us))?;
                    }
                }
                Err(e) => pend.push(Pendencia::nova(
                    CodigoPendencia::RegraNaoServe,
                    None::<modelo::Alvo>,
                    format!("a ferragem manual {fid} ficou sem usinagens: {e}"),
                )),
            }
        }
        // As chapas geradas voltaram sem as usinagens das manuais, refeitas acima: todas na
        // ordem canônica (ver `ordenar_usinagens`).
        let manuais = ferragens_manuais(tx.projeto());
        for c in tocadas {
            tx.alterar(c, |ch| ordenar_usinagens(&mut ch.usinagens, &manuais))?;
        }
        tx.alterar(movel, |m| {
            if let Some(r) = &mut m.receita {
                r.motor = VERSAO_MOTOR;
            }
        })?;
        Ok(pend)
    })?;
    Ok((
        ResumoGeracao::de_registro(&registro, orfaos, pendencias),
        registro,
    ))
}

/// O que mudaria se o móvel fosse recalculado agora, sem alterar nada (simula o recálculo
/// numa cópia do projeto).
pub fn comparar_movel(projeto: &Projeto, movel: Id<Movel>) -> Result<Diferenca, ErroAplicacao> {
    let mut copia = projeto.clone();
    recalcular_movel(&mut copia, movel, &mut IdsAleatorios).map(|(r, _)| r)
}
