//! Receitas que gerariam peças sobrepostas: o motor não gera a peça conflitante e relata a
//! pendência; a verificação acusa o mesmo como erro (`CH024`). As duas usam
//! [`conflitos`], para que nunca discordem.
//!
//! # Regras
//!
//! - **Itens do mesmo vão livre.** A especificação diz que um vão livre recebe prateleiras
//!   fixas, prateleiras reguláveis **ou** um gaveteiro. Valem: qualquer número de prateleiras
//!   fixas; ou um único grupo de prateleiras reguláveis; ou um único gaveteiro. O primeiro item
//!   decide o tipo do vão; os seguintes que não combinam com ele são o conflito (decisão do
//!   programador: prateleira fixa e reguláveis no mesmo vão também é recusado, porque as
//!   reguláveis se distribuem pela altura inteira do vão e atravessariam a fixa).
//! - **Ferragem de canto.** O vão com ferragem de canto leva só ela (decisão do gerente, política
//!   de conflitos): outro item no mesmo vão é conflito, e a mensagem diz "a ferragem de canto pede
//!   o vão só para ela". As prateleiras atravessariam a ferragem.
//! - **Frente sobre gaveteiro.** Uma frente que cobre um vão com gaveteiro (nele ou em algum vão
//!   de dentro dele) cairia por cima das frentes de gaveta. A única exceção é a frente que
//!   cobre **exatamente** o vão do gaveteiro: ela não vira porta, empresta a sobreposição (e o
//!   puxador, se o gaveteiro não tiver um) às frentes de gaveta. Frente `Aberto` não empresta
//!   nada (ver o último item).
//! - **Porta de canto sobre gaveteiro.** A `PortaDeCanto` não empresta sobreposição nem puxador
//!   ao gaveteiro, nem mesmo quando cobre exatamente o vão dele: se cobre um vão com gaveteiro (ou
//!   um vão de dentro dele), é conflito, como a frente comum que cai por cima das gavetas. Motor e
//!   verificação usam esta mesma regra (CH024), então não discordam.
//! - A frente `Correr` não conflita com o gaveteiro de dentro do vão dela: o gaveteiro recua para
//!   trás do trilho e mantém as próprias frentes (ver [`correr`](crate::motor::correr)); ela também
//!   não empresta nada a ele.
//! - **Duas frentes sobre o mesmo vão.** Cada frente cobre os vãos citados e todos os vãos de
//!   dentro deles; duas frentes cujos conjuntos se cruzam ficariam uma por cima da outra. A
//!   primeira da lista fica; a seguinte é o conflito.
//! - Frente `Aberto` não gera peça, não entra nestas contas e **não empresta sobreposição nem
//!   puxador** às frentes de gaveta: uma porta que cobre o mesmo vão do gaveteiro, mesmo depois
//!   de uma `Aberto`, é quem empresta (o motor, em `construcao`, usa a mesma regra).

use std::collections::{BTreeMap, BTreeSet};

use modelo::{Conteudo, Item, Receita, TipoFrente, Trecho, Vao};

/// O que fica de fora por causa de um conflito.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ignorado {
    /// O item (pelo número de nó) não é gerado.
    Item(u32),
    /// A frente (pelo número de nó) não é gerada.
    Frente(u32),
}

/// Um conflito da receita.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflito {
    pub ignorado: Ignorado,
    /// Frase em português: o que conflita e o que fazer.
    pub mensagem: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TipoVao {
    Fixas,
    Regulaveis,
    Gaveteiro,
    FerragemDeCanto,
    Cabideiro,
}

fn tipo_do_item(i: &Item) -> TipoVao {
    match i {
        Item::PrateleiraFixa { .. } => TipoVao::Fixas,
        Item::PrateleirasRegulaveis { .. } => TipoVao::Regulaveis,
        Item::Gaveteiro { .. } => TipoVao::Gaveteiro,
        Item::FerragemDeCanto { .. } => TipoVao::FerragemDeCanto,
        Item::Cabideiro { .. } => TipoVao::Cabideiro,
    }
}

const fn nome_do_item(i: &Item) -> &'static str {
    match i {
        Item::PrateleiraFixa { .. } => "prateleira fixa",
        Item::PrateleirasRegulaveis { .. } => "prateleiras reguláveis",
        Item::Gaveteiro { .. } => "gaveteiro",
        Item::FerragemDeCanto { .. } => "ferragem de canto",
        Item::Cabideiro { .. } => "cabideiro",
    }
}

/// O que a análise precisa saber de cada vão.
#[derive(Default)]
struct Arvore {
    /// Vão → vãos de dentro dele (ele incluso).
    descendentes: BTreeMap<u32, BTreeSet<u32>>,
    /// Vãos com gaveteiro (gerado: o primeiro item do vão).
    com_gaveteiro: BTreeSet<u32>,
}

/// A frase do conflito de dois itens no mesmo vão. Com ferragem de canto, diz que ela pede o vão
/// só para ela (ver a regra no módulo).
fn mensagem_do_conflito(vao: u32, itens: &[Item], item: &Item) -> String {
    let primeiro = itens.first().map_or("", nome_do_item);
    let segundo = nome_do_item(item);
    if tipo_do_item(item) == TipoVao::FerragemDeCanto
        || itens
            .iter()
            .any(|i| tipo_do_item(i) == TipoVao::FerragemDeCanto)
    {
        return format!(
            "o vão do nó {vao} já tem {primeiro} e recebe também {segundo} (nó {}): a ferragem de \
             canto pede o vão só para ela; tire o outro item ou divida o vão",
            item.no()
        );
    }
    format!(
        "o vão do nó {vao} já tem {primeiro} e recebe também {segundo} (nó {}): um vão livre leva \
         prateleiras fixas, um grupo de prateleiras reguláveis ou um gaveteiro; divida o vão ou \
         tire o item",
        item.no()
    )
}

fn percorrer(v: &Vao, arvore: &mut Arvore, conflitos: &mut Vec<Conflito>) -> BTreeSet<u32> {
    let mut meus = BTreeSet::from([v.no]);
    match &v.conteudo {
        Conteudo::Livre(itens) => {
            let mut tipo: Option<TipoVao> = None;
            // O cabideiro só vai em vão vazio: com outro item no vão, todos ficam de fora.
            let com_cabideiro =
                itens.len() > 1 && itens.iter().any(|i| matches!(i, Item::Cabideiro { .. }));
            if com_cabideiro {
                for item in itens {
                    conflitos.push(Conflito {
                        ignorado: Ignorado::Item(item.no()),
                        mensagem: format!(
                            "o vão do nó {} tem cabideiro e outro item (nó {}): o cabideiro só \
                             vai em vão vazio; divida o vão ou tire um dos dois",
                            v.no,
                            item.no()
                        ),
                    });
                }
            }
            let tipos_a_conferir: &[Item] = if com_cabideiro { &[] } else { itens };
            for item in tipos_a_conferir {
                let t = tipo_do_item(item);
                match tipo {
                    None => tipo = Some(t),
                    Some(TipoVao::Fixas) if t == TipoVao::Fixas => {}
                    Some(_) => conflitos.push(Conflito {
                        ignorado: Ignorado::Item(item.no()),
                        mensagem: mensagem_do_conflito(v.no, itens, item),
                    }),
                }
            }
            if tipo == Some(TipoVao::Gaveteiro) {
                arvore.com_gaveteiro.insert(v.no);
            }
        }
        Conteudo::Dividido { partes, .. } => {
            for p in partes {
                meus.extend(percorrer(&p.vao, arvore, conflitos));
            }
        }
    }
    arvore.descendentes.insert(v.no, meus.clone());
    meus
}

/// Os conflitos da receita: os de cada trecho, na ordem dos trechos (ver
/// [`conflitos_do_trecho`]). Receita sem conflito: vazio.
pub fn conflitos(receita: &Receita) -> Vec<Conflito> {
    receita
        .trechos
        .iter()
        .flat_map(conflitos_do_trecho)
        .collect()
}

/// Os conflitos de um trecho, na ordem: itens (na ordem da árvore), depois frentes (na ordem
/// da lista). Cada frente só cobre vãos do próprio trecho.
pub fn conflitos_do_trecho(trecho: &Trecho) -> Vec<Conflito> {
    let mut saida = Vec::new();
    let mut arvore = Arvore::default();
    percorrer(&trecho.interior, &mut arvore, &mut saida);
    let mut ocupados: BTreeMap<u32, u32> = BTreeMap::new();
    for f in &trecho.frentes {
        if f.tipo == TipoFrente::Aberto {
            continue;
        }
        let cobertos: BTreeSet<u32> = f
            .cobre
            .iter()
            .flat_map(|n| {
                arvore
                    .descendentes
                    .get(n)
                    .cloned()
                    .unwrap_or_else(|| BTreeSet::from([*n]))
            })
            .collect();
        // A porta de canto nunca empresta (ver o módulo): cobrindo o gaveteiro, é conflito.
        let emprestimo = f.tipo != TipoFrente::PortaDeCanto
            && matches!(f.cobre.as_slice(), [n] if arvore.com_gaveteiro.contains(n));
        // A porta de correr corre por dentro do vão, na frente do gaveteiro (que recua para
        // trás do trilho): não cai por cima das frentes de gaveta.
        if !emprestimo
            && f.tipo != TipoFrente::Correr
            && let Some(g) = cobertos.iter().find(|n| arvore.com_gaveteiro.contains(n))
        {
            let mensagem = if f.tipo == TipoFrente::PortaDeCanto {
                format!(
                    "a porta de canto do nó {} cobre o vão do nó {}, que tem gaveteiro; a porta \
                     de canto não empresta a sobreposição às gavetas, então não foi gerada (tire \
                     a porta ou o gaveteiro deste vão)",
                    f.no, g
                )
            } else {
                format!(
                    "a frente do nó {} cobre o vão do nó {}, que tem gaveteiro, e ficaria por \
                     cima das frentes de gaveta; faça a frente cobrir só os outros vãos (a \
                     frente que cobre exatamente o vão do gaveteiro só dá a sobreposição às \
                     gavetas)",
                    f.no, g
                )
            };
            saida.push(Conflito {
                ignorado: Ignorado::Frente(f.no),
                mensagem,
            });
            continue;
        }
        if let Some((vao, outra)) = cobertos
            .iter()
            .find_map(|n| ocupados.get(n).map(|o| (*n, *o)))
        {
            saida.push(Conflito {
                ignorado: Ignorado::Frente(f.no),
                mensagem: format!(
                    "a frente do nó {} cobre o vão do nó {}, que a frente do nó {} já cobre; as \
                     duas ficariam uma por cima da outra: tire uma delas ou mude os vãos que \
                     cobrem",
                    f.no, vao, outra
                ),
            });
            continue;
        }
        for n in cobertos {
            ocupados.insert(n, f.no);
        }
    }
    saida
}
