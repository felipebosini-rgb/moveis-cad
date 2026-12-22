//! A geometria de um modelo livre no formato do projeto (`modelo::GeometriaLivre`), e a volta.
//!
//! `para_geometria` lê o modelo do núcleo como JSON (o que o núcleo grava) e o divide em seções; `de_geometria`
//! faz o caminho inverso e passa pela mesma reparação de `ModeloLivre::de_model`. A ida e a volta são idênticas:
//! números f64 e f32 bit a bit (o `serde_json` com `float_roundtrip`), ids e `next_id`. O `deadline` do núcleo não
//! vai (é `#[serde(skip)]` no núcleo e não entra na geometria).
//!
//! O que a geometria guarda é só o que o núcleo serializa. Quando o núcleo mudar a forma do JSON, a conversão é
//! `FORMATO_GEOMETRIA_LIVRE` (hoje 1): um `formato` diferente é recusado aqui com `ErroLivre::Geometria`.

use modelo::{FORMATO_GEOMETRIA_LIVRE, GeometriaLivre, Secao};
use serde_json::{Map, Value};
use sketchcraft::model::Model;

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
