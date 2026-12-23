//! A geometria de um modelo livre no formato do projeto (`modelo::GeometriaLivre`), e a volta.
//!
//! `para_geometria` lê o modelo do núcleo como JSON (o que o núcleo grava) e o divide em seções; `de_geometria`
//! faz o caminho inverso e passa pela mesma reparação de `ModeloLivre::de_model`. A ida e a volta são idênticas:
//! números f64 e f32 bit a bit (o `serde_json` com `float_roundtrip`), ids e `next_id`. O `deadline` do núcleo não
//! vai (é `#[serde(skip)]` no núcleo e não entra na geometria).
//!
//! O que a geometria guarda é só o que o núcleo serializa. Quando o núcleo mudar a forma do JSON, a conversão é
//! `FORMATO_GEOMETRIA_LIVRE` (hoje 1): um `formato` diferente é recusado aqui com `ErroLivre::Geometria`.

use std::collections::BTreeMap;
use std::sync::Arc;

use modelo::{FORMATO_GEOMETRIA_LIVRE, GeometriaLivre, Secao, ValorLivre};
use serde_json::{Map, Value};
use sketchcraft::model::{Id, Model};

use crate::seguro::{ErroAbertura, ErroLivre, ModeloLivre, Reparo};

/// A geometria do modelo livre, no formato do projeto. As seções saem direto do mapa que o núcleo
/// grava (cada campo de primeiro nível é uma seção, sem reler o mapa como tipo). Falha só se o
/// núcleo não conseguir gravar o próprio modelo como JSON (não acontece com um modelo que passou
/// pela porta).
pub fn para_geometria(modelo: &ModeloLivre) -> Result<GeometriaLivre, ErroLivre> {
    let valor = serde_json::to_value(modelo.modelo())
        .map_err(|e| ErroLivre::Geometria(format!("o núcleo não grava o modelo: {e}")))?;
    let Value::Object(mapa) = valor else {
        return Err(ErroLivre::Geometria(
            "o núcleo não grava o modelo como objeto JSON".into(),
        ));
    };
    let secoes = mapa
        .into_iter()
        .map(|(nome, valor)| (nome, Secao::de_json(valor)))
        .collect();
    Ok(GeometriaLivre {
        formato: FORMATO_GEOMETRIA_LIVRE,
        secoes,
    })
}

/// A geometria de `depois`, igual a `para_geometria(depois)`, mas reaproveitando as células de `geometria_antes` que
/// não mudaram. `antes` é o modelo de onde saiu `geometria_antes` (o cache da sessão guarda o par). Vértices, arestas
/// e faces são comparados um a um com `antes`: o que é igual leva o texto que já estava na geometria, e só o resto é
/// serializado. O resto do modelo (grupos, materiais, instâncias...) é serializado como em `para_geometria`.
///
/// Vale só se `geometria_antes` é o texto que `para_geometria(antes)` daria. Uma célula que não está em
/// `geometria_antes` é serializada; uma que está é reaproveitada sem conferir. Por isso quem chama não usa esta
/// função com um `antes` reparado ao abrir (o texto não é o dele): o editor grava por inteiro nesse caso (ver
/// `desenho_livre` na sessão, e o teste `face_com_espora_aberta_com_reparo...`).
pub fn para_geometria_a_partir(
    antes: &ModeloLivre,
    geometria_antes: &GeometriaLivre,
    depois: &ModeloLivre,
) -> Result<GeometriaLivre, ErroLivre> {
    let (a, d) = (antes.modelo(), depois.modelo());
    let valor = serde_json::to_value(resto_do_modelo(d))
        .map_err(|e| ErroLivre::Geometria(format!("o núcleo não grava o modelo: {e}")))?;
    let Value::Object(mapa) = valor else {
        return Err(ErroLivre::Geometria(
            "o núcleo não grava o modelo como objeto JSON".into(),
        ));
    };
    let mut secoes: BTreeMap<String, Secao> = mapa
        .into_iter()
        .map(|(nome, valor)| (nome, Secao::de_json(valor)))
        .collect();
    let antiga = |nome: &str| match geometria_antes.secoes.get(nome) {
        Some(Secao::Tabela(tabela)) => Some(tabela.as_ref()),
        _ => None,
    };
    secoes.insert(
        "vertices".into(),
        Secao::Tabela(Arc::new(tabela_de(
            &a.vertices,
            antiga("vertices"),
            &d.vertices,
            |v| serde_json::to_value(v),
        )?)),
    );
    secoes.insert(
        "edges".into(),
        Secao::Tabela(Arc::new(tabela_de(
            &a.edges,
            antiga("edges"),
            &d.edges,
            |v| serde_json::to_value(v),
        )?)),
    );
    secoes.insert(
        "faces".into(),
        Secao::Tabela(Arc::new(tabela_de(
            &a.faces,
            antiga("faces"),
            &d.faces,
            |v| serde_json::to_value(v),
        )?)),
    );
    Ok(GeometriaLivre {
        formato: FORMATO_GEOMETRIA_LIVRE,
        secoes,
    })
}

/// A tabela de uma seção (chave = id, valor = o JSON da entrada) de `depois`: a célula que é igual à de `antes` e já
/// está em `antiga` é reaproveitada; as demais são serializadas como `para_geometria` faz.
fn tabela_de<V: PartialEq>(
    antes: &BTreeMap<Id, V>,
    antiga: Option<&BTreeMap<String, ValorLivre>>,
    depois: &BTreeMap<Id, V>,
    como_json: impl Fn(&V) -> Result<Value, serde_json::Error>,
) -> Result<BTreeMap<String, ValorLivre>, ErroLivre> {
    let mut saida = BTreeMap::new();
    for (id, valor) in depois {
        let chave = id.to_string();
        let igual = antes.get(id) == Some(valor);
        let celula = match (igual, antiga.and_then(|t| t.get(&chave))) {
            (true, Some(texto)) => texto.clone(),
            _ => {
                let json = como_json(valor).map_err(|e| {
                    ErroLivre::Geometria(format!("a entrada {chave} não grava: {e}"))
                })?;
                ValorLivre::novo(json)
            }
        };
        saida.insert(chave, celula);
    }
    Ok(saida)
}

/// O modelo sem as tabelas que o desenho muda (vértices, arestas e faces): o resto, com as mesmas seções. A
/// desestruturação lista todos os campos do `Model`, então um campo novo do núcleo não passa despercebido aqui.
fn resto_do_modelo(m: &Model) -> Model {
    let Model {
        next_id,
        vertices: _,
        edges: _,
        faces: _,
        groups,
        materials,
        active_group,
        tags,
        environment,
        tag_colors,
        locked_tags,
        definitions,
        instances,
        guides,
        cages,
        views,
        annotations,
        units,
        classes,
        location,
        sections,
        active_section,
        axes,
        plugin_data,
        deadline: _,
    } = m;
    Model {
        next_id: *next_id,
        vertices: BTreeMap::new(),
        edges: BTreeMap::new(),
        faces: BTreeMap::new(),
        groups: groups.clone(),
        materials: materials.clone(),
        active_group: *active_group,
        tags: tags.clone(),
        environment: environment.clone(),
        tag_colors: tag_colors.clone(),
        locked_tags: locked_tags.clone(),
        definitions: definitions.clone(),
        instances: instances.clone(),
        guides: guides.clone(),
        cages: cages.clone(),
        views: views.clone(),
        annotations: annotations.clone(),
        units: units.clone(),
        classes: classes.clone(),
        location: location.clone(),
        sections: sections.clone(),
        active_section: *active_section,
        axes: *axes,
        plugin_data: plugin_data.clone(),
        deadline: None,
    }
}

/// O modelo livre a partir da geometria do projeto, com a mesma reparação de `ModeloLivre::de_model` (o que ela
/// relata vem em `Reparo`). Recusa `formato` que este programa não lê e geometria que o núcleo não aceita.
pub fn de_geometria(
    geometria: &GeometriaLivre,
) -> Result<(ModeloLivre, Vec<Reparo>), ErroAbertura> {
    let falha = |detalhe: String| ErroAbertura(ErroLivre::Geometria(detalhe));
    if geometria.formato != FORMATO_GEOMETRIA_LIVRE {
        return Err(falha(format!(
            "formato {} (este programa lê o {FORMATO_GEOMETRIA_LIVRE})",
            geometria.formato
        )));
    }
    // Cada seção volta a ser o valor do núcleo (tabela = objeto, valor simples = o próprio valor),
    // sem passar pelo `Serialize` da geometria (que reparsearia tudo).
    let mut mapa = Map::new();
    for (nome, secao) in &geometria.secoes {
        let valor = match secao {
            Secao::Tabela(tabela) => {
                let mut cells = Map::new();
                for (chave, celula) in tabela.iter() {
                    let v = celula
                        .valor()
                        .map_err(|e| falha(format!("a seção {nome} não se lê: {e}")))?;
                    cells.insert(chave.clone(), v);
                }
                Value::Object(cells)
            }
            Secao::Valor(v) => v
                .valor()
                .map_err(|e| falha(format!("a seção {nome} não se lê: {e}")))?,
        };
        mapa.insert(nome.clone(), valor);
    }
    let modelo: Model = serde_json::from_value(Value::Object(mapa))
        .map_err(|e| falha(format!("o núcleo não lê as seções: {e}")))?;
    ModeloLivre::de_model(modelo)
}

/// Caixa sólida de lados `[largura, profundidade, altura]` em mm, com a base no plano z = 0 e um canto em
/// (0, 0, 0). Feita pela porta do núcleo (`operar`), como qualquer outro modelo livre; devolve a geometria para
/// guardar no projeto.
pub fn caixa_em_mm(lados_mm: [f64; 3]) -> Result<GeometriaLivre, ErroLivre> {
    let [w, d, h] = lados_mm.map(crate::unidades::mm_para_metros);
    let base = [
        glam::DVec3::new(0.0, 0.0, 0.0),
        glam::DVec3::new(w, 0.0, 0.0),
        glam::DVec3::new(w, d, 0.0),
        glam::DVec3::new(0.0, d, 0.0),
    ];
    let polys = sketchcraft::csg::prism(&base, glam::DVec3::new(0.0, 0.0, h), None);
    let mut modelo = ModeloLivre::novo();
    modelo.operar(None, |m| {
        sketchcraft::csg::to_group(m, &polys, "Caixa")?;
        Ok(())
    })?;
    para_geometria(&modelo)
}
