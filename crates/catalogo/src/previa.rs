//! A prévia da importação: o que entra, o que muda e o que some, antes de gravar.

use std::collections::BTreeMap;

use modelo::{ItemFerragem, Material, TipoMaterial};
use serde_json::Value;

use crate::empresa::CatalogoDaEmpresa;

/// Que tipo de item a linha da prévia descreve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TipoDeItem {
    Chapa,
    Fita,
    Ferragem,
}

impl TipoDeItem {
    /// Nome para a tela: "Chapa", "Fita", "Ferragem".
    pub fn nome(self) -> &'static str {
        match self {
            TipoDeItem::Chapa => "Chapa",
            TipoDeItem::Fita => "Fita",
            TipoDeItem::Ferragem => "Ferragem",
        }
    }
}

/// Uma linha da prévia: um item do catálogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDaPrevia {
    pub tipo: TipoDeItem,
    pub codigo: String,
    pub nome: String,
    /// A revisão que o item terá (ou tinha, nos que somem).
    pub revisao: u32,
    /// O que mudou (só nos alterados): `campo: antes → depois`.
    pub mudancas: Vec<String>,
}

/// O que a importação faria com o catálogo atual.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Previa {
    pub novos: Vec<LinhaDaPrevia>,
    pub alterados: Vec<LinhaDaPrevia>,
    pub removidos: Vec<LinhaDaPrevia>,
    /// Quantos itens continuam iguais.
    pub iguais: usize,
}

impl Previa {
    /// O catálogo novo é igual ao atual.
    pub fn e_vazia(&self) -> bool {
        self.novos.is_empty() && self.alterados.is_empty() && self.removidos.is_empty()
    }

    /// Compara o catálogo atual com o novo.
    pub fn entre(atual: &CatalogoDaEmpresa, novo: &CatalogoDaEmpresa) -> Previa {
        let mut previa = Previa::default();
        let antes = itens_por_chave(atual);
        let depois = itens_por_chave(novo);
        // Na ordem do catálogo novo (a da planilha), para a prévia seguir o que a pessoa vê.
        let ordem_nova: Vec<(TipoDeItem, String)> = novo
            .materiais
            .iter()
            .map(|m| (tipo_do_material(m), m.codigo.clone()))
            .chain(
                novo.itens
                    .iter()
                    .map(|i| (TipoDeItem::Ferragem, i.codigo.clone())),
            )
            .collect();
        for chave in ordem_nova {
            let item_novo = depois[&chave];
            match antes.get(&chave) {
                None => previa.novos.push(linha(&chave, item_novo, Vec::new())),
                Some(item_antigo) => {
                    let mudancas = diferencas(&item_antigo.json(), &item_novo.json());
                    if mudancas.is_empty() {
                        previa.iguais += 1;
                    } else {
                        previa.alterados.push(linha(&chave, item_novo, mudancas));
                    }
                }
            }
        }
        for (chave, item) in &antes {
            if !depois.contains_key(chave) {
                previa.removidos.push(linha(chave, *item, Vec::new()));
            }
        }
        previa
    }
}

fn itens_por_chave(c: &CatalogoDaEmpresa) -> BTreeMap<(TipoDeItem, String), Item<'_>> {
    let mut m = BTreeMap::new();
    for x in &c.materiais {
        m.insert((tipo_do_material(x), x.codigo.clone()), Item::Material(x));
    }
    for i in &c.itens {
        m.insert((TipoDeItem::Ferragem, i.codigo.clone()), Item::Ferragem(i));
    }
    m
}

fn tipo_do_material(m: &Material) -> TipoDeItem {
    match m.tipo {
        TipoMaterial::Fita { .. } => TipoDeItem::Fita,
        _ => TipoDeItem::Chapa,
    }
}

#[derive(Clone, Copy)]
enum Item<'a> {
    Material(&'a Material),
    Ferragem(&'a ItemFerragem),
}

impl Item<'_> {
    fn json(&self) -> Value {
        match self {
            Item::Material(m) => serde_json::to_value(m),
            Item::Ferragem(i) => serde_json::to_value(i),
        }
        .expect("o item vira JSON")
    }
    fn nome(&self) -> &str {
        match self {
            Item::Material(m) => &m.nome,
            Item::Ferragem(i) => &i.nome,
        }
    }
    fn revisao(&self) -> u32 {
        match self {
            Item::Material(m) => m.revisao,
            Item::Ferragem(i) => i.revisao,
        }
    }
}

fn linha(chave: &(TipoDeItem, String), item: Item<'_>, mudancas: Vec<String>) -> LinhaDaPrevia {
    LinhaDaPrevia {
        tipo: chave.0,
        codigo: chave.1.clone(),
        nome: item.nome().to_owned(),
        revisao: item.revisao(),
        mudancas,
    }
}

/// Campos que mudam sozinhos e não contam como mudança de conteúdo.
const IGNORADOS: &[&str] = &["revisao", "conferido_em"];

/// As diferenças entre dois JSONs de item, uma frase por campo: `campo: antes → depois`.
fn diferencas(antes: &Value, depois: &Value) -> Vec<String> {
    let mut saida = Vec::new();
    comparar("", antes, depois, &mut saida);
    saida
}

fn comparar(caminho: &str, antes: &Value, depois: &Value, saida: &mut Vec<String>) {
    match (antes, depois) {
        (Value::Object(a), Value::Object(b)) => {
            let mut chaves: Vec<&String> = a.keys().chain(b.keys()).collect();
            chaves.sort();
            chaves.dedup();
            for k in chaves {
                if caminho.is_empty() && IGNORADOS.contains(&k.as_str()) {
                    continue;
                }
                let sub = if caminho.is_empty() {
                    k.clone()
                } else {
                    format!("{caminho}.{k}")
                };
                comparar(
                    &sub,
                    a.get(k).unwrap_or(&Value::Null),
                    b.get(k).unwrap_or(&Value::Null),
                    saida,
                );
            }
        }
        (a, b) if a == b => {}
        (a, b) => saida.push(format!("{caminho}: {} → {}", valor(a), valor(b))),
    }
}

fn valor(v: &Value) -> String {
    match v {
        Value::Null => "(vazio)".to_owned(),
        Value::Bool(b) => (if *b { "sim" } else { "não" }).to_owned(),
        Value::Number(n) => n.to_string().replace('.', ","),
        Value::String(s) => s.clone(),
        outro => outro.to_string(),
    }
}
