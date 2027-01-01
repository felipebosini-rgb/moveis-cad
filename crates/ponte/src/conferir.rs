//! A conferência: lê o projeto e devolve a lista de diferenças na ordem fixa (medida, posição,
//! vão, falta fazer, a mais, sem bloco).
//!
//! Só contam as remessas não substituídas, e só delas se lê o índice. Um item (blocos ligados a
//! móveis) mede se tem móvel com caixa e todos os blocos com índice e encaixe. Os eixos vêm do
//! primeiro móvel com caixa do item; o resto é a conta de `medir.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use modelo::{
    AlvoDaJustificativa, Chapa, Id, IndiceDeBlocos, ItemDaPonte, Medida, Movel, Projeto, RefBloco,
    Remessa, TipoDeDiferenca,
};

use crate::caixa::{Caixa, caixa_das_chapas};
use crate::impressao::linha;
use crate::justificativa::atribuir;
use crate::medir::{Avisos, Contexto, linhas_do_item, medir};
use crate::{Conferencia, Diferenca, ErroDaPonte, Valores};

/// Maior tolerância aceita, em micrômetros (1000 mm).
const TOLERANCIA_MAXIMA_UM: i64 = 1_000_000;

/// Os blocos ligados a cada item: (item, se o item tem móvel).
type BlocosEmItem = BTreeMap<RefBloco, Vec<(Id<ItemDaPonte>, bool)>>;

/// A conferência: lê o projeto e devolve as diferenças e os avisos.
///
/// `indice_da` devolve o índice de blocos de uma remessa (ou `None` se não há); é chamada só para
/// as remessas ativas. `tolerancia` vai de 0 a 1000 mm; fora disso é erro. Não lê disco.
pub fn conferir(
    projeto: &Projeto,
    indice_da: &dyn Fn(Id<Remessa>) -> Option<Arc<IndiceDeBlocos>>,
    tolerancia: Medida,
) -> Result<Conferencia, ErroDaPonte> {
    let tolerancia_um = i64::from(tolerancia.um());
    if !(0..=TOLERANCIA_MAXIMA_UM).contains(&tolerancia_um) {
        return Err(ErroDaPonte::ToleranciaForaDaFaixa);
    }
    let substituidas: BTreeSet<Id<Remessa>> = projeto
        .remessas()
        .iter()
        .filter_map(|(_, r)| r.substitui)
        .collect();
    let ativas: Vec<Id<Remessa>> = projeto
        .remessas()
        .ids()
        .filter(|id| !substituidas.contains(id))
        .collect();
    let indices: BTreeMap<Id<Remessa>, Option<Arc<IndiceDeBlocos>>> =
        ativas.iter().map(|id| (*id, indice_da(*id))).collect();
    let caixas = caixas_dos_moveis(projeto);
    let ctx = Contexto {
        projeto,
        indices: &indices,
        caixas: &caixas,
    };

    let mut avisos = Avisos::default();
    let mut medidas: Vec<Diferenca> = Vec::new();
    let mut posicoes: Vec<Diferenca> = Vec::new();
    let mut vaos: Vec<Diferenca> = Vec::new();
    let mut sem_bloco: Vec<Diferenca> = Vec::new();
    let mut moveis_em_item: BTreeSet<Id<Movel>> = BTreeSet::new();
    let mut blocos_em_item: BlocosEmItem = BTreeMap::new();
    for (item_id, item) in projeto.itens_da_ponte().iter() {
        let tem_movel = item.moveis.iter().any(|m| projeto.moveis().contem(*m));
        moveis_em_item.extend(item.moveis.iter().copied());
        for b in &item.blocos {
            blocos_em_item
                .entry(*b)
                .or_default()
                .push((item_id, tem_movel));
        }
        let alvo = AlvoDaJustificativa::Item { item: item_id };
        if item
            .blocos
            .iter()
            .any(|b| substituidas.contains(&b.remessa))
        {
            sem_bloco.push(linha(
                alvo,
                TipoDeDiferenca::SemBloco,
                Valores::Vazio,
                &texto_dos_blocos(&item.blocos),
            ));
            continue;
        }
        if let Some(m) = medir(&ctx, item_id, item, &mut avisos) {
            let [a, b, c] = linhas_do_item(alvo, &m, tolerancia_um);
            medidas.extend(a);
            posicoes.extend(b);
            vaos.extend(c);
        }
    }

    let falta = faltas(projeto, &ativas, &blocos_em_item);
    let a_mais = if ativas.is_empty() {
        Vec::new()
    } else {
        linhas_a_mais(projeto, &moveis_em_item, &caixas)
    };

    let mut diferencas = medidas;
    diferencas.extend(posicoes);
    diferencas.extend(vaos);
    diferencas.extend(falta);
    diferencas.extend(a_mais);
    diferencas.extend(sem_bloco);
    atribuir(projeto, &mut diferencas);
    Ok(Conferencia {
        tolerancia,
        diferencas,
        avisos: avisos.ordenados(),
    })
}

/// A caixa de cada móvel, com as chapas agrupadas por móvel numa passada só.
fn caixas_dos_moveis(projeto: &Projeto) -> BTreeMap<Id<Movel>, Option<Caixa>> {
    let mut chapas: BTreeMap<Id<Movel>, Vec<&Chapa>> = BTreeMap::new();
    for (_, c) in projeto.tabela::<Chapa>().iter() {
        chapas.entry(c.movel).or_default().push(c);
    }
    projeto
        .moveis()
        .iter()
        .map(|(id, m)| {
            let da_peca: &[&Chapa] = chapas.get(&id).map_or(&[], Vec::as_slice);
            (
                id,
                caixa_das_chapas(da_peca.iter().copied(), m.receita.as_ref()),
            )
        })
        .collect()
}

/// O texto de impressão dos blocos de um item: `blocos=<uuid>:<número>,...`, em ordem.
fn texto_dos_blocos(blocos: &[RefBloco]) -> String {
    let mut ordenados = blocos.to_vec();
    ordenados.sort();
    let partes: Vec<String> = ordenados
        .iter()
        .map(|b| format!("{}:{}", b.remessa.uuid(), b.bloco))
        .collect();
    format!("blocos={}", partes.join(","))
}

/// Falta fazer: bloco marcado (de remessa ativa) que não está em item com móvel. Se o bloco está
/// num item sem móvel, sai uma linha só por item, com o alvo item.
fn faltas(
    projeto: &Projeto,
    ativas: &[Id<Remessa>],
    blocos_em_item: &BlocosEmItem,
) -> Vec<Diferenca> {
    let mut saida = Vec::new();
    let mut itens_ja_listados: BTreeSet<Id<ItemDaPonte>> = BTreeSet::new();
    for remessa in ativas {
        let Some(r) = projeto.remessas().obter(*remessa) else {
            continue;
        };
        for bloco in &r.blocos_da_marcenaria {
            let chave = RefBloco {
                remessa: *remessa,
                bloco: *bloco,
            };
            match blocos_em_item.get(&chave) {
                None => saida.push(linha(
                    AlvoDaJustificativa::Bloco {
                        remessa: *remessa,
                        bloco: *bloco,
                    },
                    TipoDeDiferenca::FaltaFazer,
                    Valores::Vazio,
                    "",
                )),
                Some(itens) => {
                    if itens.iter().any(|(_, com_movel)| *com_movel) {
                        continue;
                    }
                    for (item_id, _) in itens {
                        if itens_ja_listados.insert(*item_id) {
                            let texto = projeto
                                .itens_da_ponte()
                                .obter(*item_id)
                                .map(|it| texto_dos_blocos(&it.blocos))
                                .unwrap_or_default();
                            saida.push(linha(
                                AlvoDaJustificativa::Item { item: *item_id },
                                TipoDeDiferenca::FaltaFazer,
                                Valores::Vazio,
                                &texto,
                            ));
                        }
                    }
                }
            }
        }
    }
    saida.sort_by_key(|d| d.alvo);
    saida
}

/// A mais: móvel que não está em nenhum item, na ordem de número e id. O texto leva o tamanho da
/// caixa externa em décimos de milímetro (`caixa_dmm=x,y,z`), ou `caixa_dmm=sem`.
fn linhas_a_mais(
    projeto: &Projeto,
    moveis_em_item: &BTreeSet<Id<Movel>>,
    caixas: &BTreeMap<Id<Movel>, Option<Caixa>>,
) -> Vec<Diferenca> {
    let mut sobra: Vec<(u32, Id<Movel>)> = projeto
        .moveis()
        .iter()
        .filter(|(id, _)| !moveis_em_item.contains(id))
        .map(|(id, m)| (m.numero, id))
        .collect();
    sobra.sort();
    sobra
        .into_iter()
        .map(|(_, id)| {
            let texto = match caixas.get(&id).copied().flatten() {
                Some(c) => format!(
                    "caixa_dmm={},{},{}",
                    decimos(c.max[0] - c.min[0]),
                    decimos(c.max[1] - c.min[1]),
                    decimos(c.max[2] - c.min[2])
                ),
                None => "caixa_dmm=sem".to_string(),
            };
            linha(
                AlvoDaJustificativa::Movel { movel: id },
                TipoDeDiferenca::AMais,
                Valores::Vazio,
                &texto,
            )
        })
        .collect()
}

/// Milímetros em décimos de milímetro, arredondados.
fn decimos(mm: f64) -> i64 {
    (mm * 10.0).round() as i64
}
