//! Passos 2, 4 e 6: ajustes manuais de chapa, de ferragem e usinagens manuais.
//!
//! - Chapa: primeiro todas as trocas de material (a espessura passa a ser a do material novo
//!   e o veio volta ao padrão do papel para esse material); depois as outras mudanças na ordem
//!   da lista. A medida muda a partir da origem local da chapa (a peça cresce para o lado de
//!   x ou y local positivo). Deslocar soma à posição. Suprimir tira a chapa: as ferragens que
//!   dependiam dela não são geradas.
//!
//!   **Para o dono do produto:** como a origem local de cada peça depende de como o motor a
//!   orienta (ver [`orientacoes`](crate::motor::orientacoes)), peças espelhadas crescem para
//!   lados opostos do móvel. "Somar 20 mm" no comprimento das duas laterais faz as duas
//!   crescerem para cima; "somar 20 mm" na largura da lateral esquerda e da direita pode fazer
//!   uma crescer para o fundo e a outra para a frente, conforme a orientação de cada uma.
//!   Comportamento mantido; a interface deve mostrar para onde a peça cresce (ou o ajuste
//!   pode ganhar um lado de ancoragem).
//! - Ferragem: suprimir, trocar item (só por item do mesmo modelo de regra; ver
//!   [`trocar_item`]), reposicionar (posição ao longo da junção), deslocar (a componente do
//!   deslocamento no eixo da junção soma à posição) e nota. Ajuste de ferragem cujo alvo as
//!   regras não colocam (sobre as chapas já ajustadas) é órfão.
//! - Nota não muda nada no resultado (fica guardada no ajuste).
//! - Ajuste que não se aplica ao alvo (combinação inválida, material que não é chapa, fita
//!   que não é fita, medida que ficaria zero ou negativa) é ignorado e relatado.

use std::collections::{BTreeMap, BTreeSet};

use modelo::{
    Ajuste, Alvo, Campo, Chave, Id, ItemFerragem, Medida, Mudanca, OrigemUsinagem, RegraFuracao,
    Usinagem, Valor,
};

use crate::catalogo::{Catalogo, dados_chapa};
use crate::motor::construcao::{Peca, veio_padrao};
use crate::motor::ferragens::Plano;
use crate::pendencia::{CodigoPendencia, Pendencia};
use crate::regras;

fn ignorado(pend: &mut Vec<Pendencia>, i: usize, chave: impl Into<Alvo>, motivo: &str) {
    pend.push(Pendencia::nova(
        CodigoPendencia::AjusteIgnorado,
        Some(chave),
        format!("ajuste {i} ignorado: {motivo}"),
    ));
}

/// Passo 2.
pub(crate) fn chapas(
    pecas: &mut BTreeMap<Chave, Peca>,
    ajustes: &[Ajuste],
    catalogo: &dyn Catalogo,
    pend: &mut Vec<Pendencia>,
) {
    for (i, a) in ajustes.iter().enumerate() {
        let (Alvo::Chapa(k), Mudanca::Material(m)) = (&a.alvo, &a.mudanca) else {
            continue;
        };
        let Some(p) = pecas.get_mut(k) else {
            continue;
        };
        match dados_chapa(catalogo, *m) {
            Some((espessura, tem_veio)) => {
                p.chapa.material = *m;
                p.chapa.espessura = espessura;
                p.chapa.veio = veio_padrao(&p.orientacao, p.eixo_veio, tem_veio);
            }
            None => ignorado(
                pend,
                i,
                k.clone(),
                "o material não é uma chapa do catálogo do projeto",
            ),
        }
    }
    let mut suprimidas = BTreeSet::new();
    for (i, a) in ajustes.iter().enumerate() {
        let Alvo::Chapa(k) = &a.alvo else {
            continue;
        };
        let Some(p) = pecas.get_mut(k) else {
            continue;
        };
        let c = &mut p.chapa;
        match &a.mudanca {
            Mudanca::Material(_) | Mudanca::UsinagemExtra(_) | Mudanca::Nota(_) => {}
            Mudanca::Veio(v) => c.veio = *v,
            Mudanca::Fita { borda, fita } => {
                let ok = fita.is_none_or(|f| catalogo.material(f).is_some_and(|m| m.e_fita()));
                if ok {
                    c.fitas.definir(*borda, *fita);
                } else {
                    ignorado(
                        pend,
                        i,
                        k.clone(),
                        "o material da fita não é uma fita do catálogo",
                    );
                }
            }
            Mudanca::Medida { campo, valor } => {
                let atual = match campo {
                    Campo::Comprimento => c.comprimento,
                    Campo::Largura => c.largura,
                };
                let novo = match valor {
                    Valor::Somar(m) => atual + *m,
                    Valor::Fixar(m) => *m,
                };
                if novo <= Medida::ZERO {
                    ignorado(pend, i, k.clone(), "a medida ficaria zero ou negativa");
                } else {
                    match campo {
                        Campo::Comprimento => c.comprimento = novo,
                        Campo::Largura => c.largura = novo,
                    }
                }
            }
            Mudanca::Deslocar { dx, dy, dz } => {
                for (t, d) in c.posicao.translacao.iter_mut().zip([dx, dy, dz]) {
                    *t += d.mm();
                }
            }
            Mudanca::Suprimir => {
                suprimidas.insert(k.clone());
            }
            Mudanca::TrocarItem(_) | Mudanca::Reposicionar(_) => {
                ignorado(
                    pend,
                    i,
                    k.clone(),
                    "trocar item e reposicionar só valem para ferragem",
                );
            }
        }
    }
    for k in suprimidas {
        pecas.remove(&k);
    }
}

/// Passo 4.
pub(crate) fn ferragens(
    planos: &mut Vec<Plano>,
    ajustes: &[Ajuste],
    catalogo: &dyn Catalogo,
    pend: &mut Vec<Pendencia>,
) {
    let mut suprimidas = BTreeSet::new();
    for (i, a) in ajustes.iter().enumerate() {
        let Alvo::Ferragem(k) = &a.alvo else {
            continue;
        };
        let Some(p) = planos.iter_mut().find(|p| &p.chave == k) else {
            continue;
        };
        match &a.mudanca {
            Mudanca::Suprimir => {
                suprimidas.insert(k.clone());
            }
            Mudanca::TrocarItem(item) => trocar_item(p, *item, i, catalogo, pend),
            Mudanca::Reposicionar(m) => p.posicao = *m,
            Mudanca::Deslocar { dx, dy, dz } => match p.eixo {
                Some(e) => p.posicao += [*dx, *dy, *dz][e.indice()],
                None => ignorado(pend, i, k.clone(), "a ferragem não tem junção calculada"),
            },
            Mudanca::Nota(_) => {}
            Mudanca::Material(_)
            | Mudanca::Veio(_)
            | Mudanca::Fita { .. }
            | Mudanca::Medida { .. }
            | Mudanca::UsinagemExtra(_) => {
                ignorado(pend, i, k.clone(), "esta mudança só vale para chapa");
            }
        }
    }
    planos.retain(|p| !suprimidas.contains(&p.chave));
}

/// Troca o item de uma ferragem planejada. Só vale para item do **mesmo modelo de regra**
/// (um minifix por outro minifix): trocar um minifix por um suporte de prateleira deixaria a
/// ferragem sem furo nenhum. Na corrediça, o comprimento nominal é recalculado pela regra do
/// item novo sobre a mesma profundidade interna; se nenhum comprimento dela cabe, a troca é
/// recusada; se o comprimento muda, a caixa da gaveta (feita para o comprimento antigo) não
/// acompanha e o motor relata.
fn trocar_item(
    p: &mut Plano,
    item: Id<ItemFerragem>,
    i: usize,
    catalogo: &dyn Catalogo,
    pend: &mut Vec<Pendencia>,
) {
    let k = p.chave.clone();
    let Some(novo) = catalogo.item(item) else {
        ignorado(pend, i, k, "o item não está no catálogo do projeto");
        return;
    };
    let atual = catalogo.item(p.item).map(|it| &it.regra);
    if atual.is_some_and(|r| std::mem::discriminant(r) != std::mem::discriminant(&novo.regra)) {
        let motivo = format!(
            "o item \"{}\" tem regra de {} e a ferragem é de {}; troque por um item do mesmo \
             modelo de regra",
            novo.nome,
            regras::nome_do_modelo(&novo.regra),
            atual.map_or("", regras::nome_do_modelo)
        );
        ignorado(pend, i, k, &motivo);
        return;
    }
    if let (RegraFuracao::CorredicaTelescopica(rc), Some(profundidade)) =
        (&novo.regra, p.profundidade)
    {
        let Some(nominal) = regras::comprimento_nominal(rc, profundidade) else {
            let motivo = format!(
                "nenhuma corrediça do item \"{}\" cabe na profundidade interna de {profundidade}",
                novo.nome
            );
            ignorado(pend, i, k, &motivo);
            return;
        };
        let nominal = crate::medidas::arredondar(nominal);
        if p.comprimento_nominal
            .is_some_and(|antigo| antigo != nominal)
        {
            pend.push(Pendencia::nova(
                CodigoPendencia::CorredicaNaoCabe,
                Some(k),
                format!(
                    "ajuste {i}: a corrediça nova tem {nominal}, e a caixa da gaveta foi feita \
                     para {}; troque a corrediça do gaveteiro na receita para refazer a gaveta",
                    p.comprimento_nominal.unwrap_or_default()
                ),
            ));
        }
        p.comprimento_nominal = Some(nominal);
    }
    p.item = item;
}

/// A usinagem com outra origem.
pub(crate) fn com_origem(u: &Usinagem, nova: OrigemUsinagem) -> Usinagem {
    let mut u = u.clone();
    match &mut u {
        Usinagem::Furo { origem, .. }
        | Usinagem::Rasgo { origem, .. }
        | Usinagem::Rebaixo { origem, .. }
        | Usinagem::Recorte { origem, .. } => *origem = nova,
    }
    u
}

/// Passo 6: usinagens manuais, com origem `Manual`.
pub(crate) fn usinagens_extras(pecas: &mut BTreeMap<Chave, Peca>, ajustes: &[Ajuste]) {
    for a in ajustes {
        if let (Alvo::Chapa(k), Mudanca::UsinagemExtra(u)) = (&a.alvo, &a.mudanca)
            && let Some(p) = pecas.get_mut(k)
        {
            p.chapa
                .usinagens
                .push(com_origem(u, OrigemUsinagem::Manual));
        }
    }
}
