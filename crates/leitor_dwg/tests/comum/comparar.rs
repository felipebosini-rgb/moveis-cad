//! Comparação de dois `Documento2D` (JSON) ignorando Ids e com tolerância nos reais.
#![allow(dead_code)]

use serde_json::Value;

const TOLERANCIA: f64 = 1e-6;

/// Substitui os Ids (campos `id`, `contorno`, `entidade`, `anotacao`) por `#`, para comparar documentos
/// que sorteiam Ids novos a cada leitura.
fn normalizar(v: &mut Value) {
    match v {
        Value::Object(mapa) => {
            mapa.remove("id");
            for (chave, valor) in mapa.iter_mut() {
                if (chave == "contorno" || chave == "entidade" || chave == "anotacao")
                    && valor.is_string()
                {
                    *valor = Value::String("#".into());
                } else {
                    normalizar(valor);
                }
            }
        }
        Value::Array(itens) => itens.iter_mut().for_each(normalizar),
        _ => {}
    }
}

fn numero(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn comparar(caminho: &str, a: &Value, b: &Value, ignorar: &[&str], saida: &mut Vec<String>) {
    if ignorar.iter().any(|i| caminho.ends_with(i)) {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut chaves: Vec<&String> = x.keys().chain(y.keys()).collect();
            chaves.sort();
            chaves.dedup();
            for k in chaves {
                let sub = format!("{caminho}/{k}");
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => comparar(&sub, p, q, ignorar, saida),
                    (Some(p), None) => {
                        if !ignorar.iter().any(|i| sub.ends_with(i)) {
                            saida.push(format!("{sub}: só no DWG: {}", resumo(p)));
                        }
                    }
                    (None, Some(q)) => {
                        if !ignorar.iter().any(|i| sub.ends_with(i)) {
                            saida.push(format!("{sub}: só no DXF: {}", resumo(q)));
                        }
                    }
                    (None, None) => {}
                }
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                saida.push(format!(
                    "{caminho}: tamanhos diferentes (DWG {}, DXF {})",
                    x.len(),
                    y.len()
                ));
            }
            for (i, (p, q)) in x.iter().zip(y.iter()).enumerate() {
                comparar(&format!("{caminho}[{i}]"), p, q, ignorar, saida);
            }
        }
        _ => {
            if let (Some(p), Some(q)) = (numero(a), numero(b)) {
                let escala = p.abs().max(q.abs()).max(1.0);
                if (p - q).abs() <= TOLERANCIA * escala {
                    return;
                }
            }
            if a != b {
                saida.push(format!("{caminho}: DWG {} x DXF {}", resumo(a), resumo(b)));
            }
        }
    }
}

fn resumo(v: &Value) -> String {
    let t = v.to_string();
    if t.len() > 160 {
        format!("{}...", &t[..160])
    } else {
        t
    }
}

/// Diferenças entre dois documentos (já serializados), nos caminhos que não terminam em
/// nenhum dos `ignorar`.
pub fn diferencas(dwg: &Value, dxf: &Value, ignorar: &[&str]) -> Vec<String> {
    let mut a = dwg.clone();
    let mut b = dxf.clone();
    normalizar(&mut a);
    normalizar(&mut b);
    let mut saida = Vec::new();
    comparar("", &a, &b, ignorar, &mut saida);
    saida
}

/// Deixa só as entidades das formas dadas (campo `forma`) em `modelo`, nas entidades dos
/// blocos e nas das folhas. Serve para conferir uma forma de cada vez durante o
/// desenvolvimento (variável de ambiente `CONVERSAO_FILTRO`, formas separadas por vírgula).
pub fn filtrar_formas(doc: &mut Value, formas: &[&str]) {
    fn manter(lista: &mut Value, formas: &[&str]) {
        if let Value::Array(itens) = lista {
            itens.retain(|e| {
                e.get("forma")
                    .and_then(Value::as_str)
                    .is_some_and(|f| formas.contains(&f))
            });
        }
    }
    if let Some(m) = doc.get_mut("modelo") {
        manter(m, formas);
    }
    for chave in ["blocos", "folhas"] {
        if let Some(Value::Array(grupos)) = doc.get_mut(chave) {
            for g in grupos {
                if let Some(e) = g.get_mut("entidades") {
                    manter(e, formas);
                }
            }
        }
    }
}

/// Tira os `grupos` das folhas (configuração de impressão do layout) e das janelas: o DWG não
/// traz os grupos de DXF, e a conversão não os inventa (diferença conhecida, documentada em
/// `docs/leitor-dwg-conversao.md`).
pub fn sem_grupos_de_impressao(doc: &mut Value) {
    fn limpar(lista: &mut Value) {
        if let Value::Array(itens) = lista {
            for e in itens {
                if e.get("forma").and_then(Value::as_str) == Some("janela")
                    && let Value::Object(m) = e
                {
                    m.remove("grupos");
                }
            }
        }
    }
    if let Some(Value::Array(folhas)) = doc.get_mut("folhas") {
        for f in folhas {
            if let Value::Object(m) = f {
                m.remove("grupos");
            }
            if let Some(e) = f.get_mut("entidades") {
                limpar(e);
            }
        }
    }
}
