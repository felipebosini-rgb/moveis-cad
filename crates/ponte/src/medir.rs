//! A medição de um item: as extensões dos móveis com caixa e dos blocos, nos eixos do primeiro
//! móvel com caixa; e as linhas de medida, posição e vão que saem dela.

use std::collections::BTreeMap;
use std::sync::Arc;

use modelo::{
    AlvoDaJustificativa, Eixo, Id, IndiceDeBlocos, ItemDaPonte, Movel, Projeto, Remessa,
    TipoDeDiferenca, Transformacao,
};

use crate::caixa::{Caixa, cantos};
use crate::eixos::{Extensao, Quadro, extensao, medida_e_posicao, mm, um, uniao};
use crate::impressao::linha;
use crate::vao::vaos;
use crate::{Aviso, Diferenca, Valores};

const EIXOS: [Eixo; 3] = [Eixo::X, Eixo::Y, Eixo::Z];
/// Coordenada além disso (1e9 mm) não mede: número absurdo de arquivo ou de cadastro.
const LIMITE_MM: f64 = 1.0e9;

/// O que a medição precisa do projeto, já lido pela conferência.
pub(crate) struct Contexto<'a> {
    pub(crate) projeto: &'a Projeto,
    /// Só as remessas ativas.
    pub(crate) indices: &'a BTreeMap<Id<Remessa>, Option<Arc<IndiceDeBlocos>>>,
    /// A caixa de cada móvel (`None` se não tem chapa que conte).
    pub(crate) caixas: &'a BTreeMap<Id<Movel>, Option<Caixa>>,
}

/// Os avisos de uma conferência: sem repetir, e em ordem no fim.
#[derive(Default)]
pub(crate) struct Avisos(Vec<Aviso>);

impl Avisos {
    pub(crate) fn emitir(&mut self, aviso: Aviso) {
        self.0.push(aviso);
    }

    pub(crate) fn ordenados(mut self) -> Vec<Aviso> {
        self.0.sort();
        self.0.dedup();
        self.0
    }
}

/// Os móveis com caixa (extensão de cada um) e os blocos (extensão de cada um), nos eixos do item.
pub(crate) struct Medicao {
    pub(crate) moveis: Vec<(Id<Movel>, Extensao)>,
    pub(crate) blocos: Vec<Extensao>,
}

fn fora_do_alcance(p: [f64; 3]) -> bool {
    p.iter().any(|v| !v.is_finite() || v.abs() > LIMITE_MM)
}

/// Mede o item, se ele mede. Avisa de móvel sem chapa, de índice e encaixe faltando (mesmo sem
/// móvel com caixa) e de coordenada fora do alcance.
pub(crate) fn medir(
    ctx: &Contexto<'_>,
    item_id: Id<ItemDaPonte>,
    item: &modelo::ItemDaPonte,
    avisos: &mut Avisos,
) -> Option<Medicao> {
    let projeto = ctx.projeto;
    let mut com_caixa: Vec<(Id<Movel>, Caixa, Transformacao)> = Vec::new();
    for id in item
        .moveis
        .iter()
        .copied()
        .filter(|m| projeto.moveis().contem(*m))
    {
        let Some(movel) = projeto.moveis().obter(id) else {
            continue;
        };
        match ctx.caixas.get(&id).copied().flatten() {
            Some(caixa) => com_caixa.push((id, caixa, projeto.posicao_do_movel_na_obra(movel))),
            None => avisos.emitir(Aviso::MovelSemChapa(id)),
        }
    }

    // Blocos: índice e encaixe de cada um. Falta um e falta o outro, os dois avisam.
    let mut blocos_na_obra: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut todos_os_blocos = true;
    for b in &item.blocos {
        let indice = ctx
            .indices
            .get(&b.remessa)
            .and_then(Option::as_ref)
            .and_then(|i| i.blocos.get(b.bloco as usize));
        let encaixe = projeto
            .remessas()
            .obter(b.remessa)
            .and_then(|r| r.encaixe)
            .filter(Transformacao::e_finita);
        if indice.is_none() {
            avisos.emitir(Aviso::SemIndice(b.remessa));
        }
        if encaixe.is_none() {
            avisos.emitir(Aviso::SemEncaixe(b.remessa));
        }
        match (indice, encaixe) {
            (Some(bl), Some(e)) => blocos_na_obra.push(
                bl.contorno
                    .iter()
                    .flat_map(|p| [bl.z_min, bl.z_max].map(|z| e.aplicar([p.x, p.y, z])))
                    .collect(),
            ),
            _ => todos_os_blocos = false,
        }
    }

    let (_, _, primeira) = com_caixa.first()?;
    if !todos_os_blocos {
        return None;
    }
    let fora = com_caixa.iter().any(|(_, caixa, pos)| {
        cantos(caixa)
            .iter()
            .any(|c| fora_do_alcance(pos.aplicar(*c)))
    }) || blocos_na_obra
        .iter()
        .any(|b| b.is_empty() || b.iter().any(|p| fora_do_alcance(*p)));
    if fora {
        avisos.emitir(Aviso::ForaDoAlcance(item_id));
        return None;
    }

    let quadro = Quadro::de_posicao(primeira);
    let moveis: Vec<(Id<Movel>, Extensao)> = com_caixa
        .iter()
        .filter_map(|(id, caixa, pos)| {
            extensao(cantos(caixa).iter().map(|c| quadro.ponto(pos.aplicar(*c)))).map(|e| (*id, e))
        })
        .collect();
    let blocos: Vec<Extensao> = blocos_na_obra
        .iter()
        .filter_map(|pts| extensao(pts.iter().map(|p| quadro.ponto(*p))))
        .collect();
    if moveis.is_empty() || blocos.is_empty() {
        return None;
    }
    Some(Medicao { moveis, blocos })
}

/// As linhas de medida, posição e vão do item, nessa ordem de grupo: (medidas, posições, vãos).
pub(crate) fn linhas_do_item(
    alvo: AlvoDaJustificativa,
    medicao: &Medicao,
    tolerancia_um: i64,
) -> [Vec<Diferenca>; 3] {
    let mut medidas = Vec::new();
    let mut posicoes = Vec::new();
    let mut vaos_linhas = Vec::new();
    let extensoes_m: Vec<Extensao> = medicao.moveis.iter().map(|(_, e)| *e).collect();
    let (Some(ext_m), Some(ext_b)) = (uniao(&extensoes_m), uniao(&medicao.blocos)) else {
        return [medidas, posicoes, vaos_linhas];
    };
    for (k, eixo) in EIXOS.into_iter().enumerate() {
        let span_m = um(ext_m[k].1 - ext_m[k].0);
        let span_b = um(ext_b[k].1 - ext_b[k].0);
        let (medida, posicao) = medida_e_posicao(ext_m[k], ext_b[k]);
        if medida.abs() > tolerancia_um {
            medidas.push(linha(
                alvo,
                TipoDeDiferenca::Medida { eixo },
                Valores::Medida {
                    projeto_mm: mm(span_b),
                    moveis_mm: mm(span_m),
                    diferenca_mm: mm(medida),
                },
                &format!("projeto_um={span_b};moveis_um={span_m}"),
            ));
        }
        if posicao.abs() > tolerancia_um {
            posicoes.push(linha(
                alvo,
                TipoDeDiferenca::Posicao { eixo },
                Valores::Posicao {
                    diferenca_mm: mm(posicao),
                },
                &format!("deslocamento_um={posicao}"),
            ));
        }
    }
    if medicao.moveis.len() >= 2 {
        for v in vaos(&medicao.moveis, &medicao.blocos, tolerancia_um) {
            let mut uuids = [v.esquerdo.uuid().to_string(), v.direito.uuid().to_string()];
            uuids.sort();
            vaos_linhas.push(linha(
                alvo,
                TipoDeDiferenca::VaoNoConjunto,
                Valores::Vao {
                    largura_mm: mm(v.largura_um),
                    moveis: [v.esquerdo, v.direito],
                },
                &format!(
                    "largura_um={};moveis={},{};eixo=X",
                    v.largura_um, uuids[0], uuids[1]
                ),
            ));
        }
    }
    [medidas, posicoes, vaos_linhas]
}
