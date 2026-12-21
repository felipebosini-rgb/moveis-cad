//! Modelo livre no projeto (etapa 1B): a tabela `modelos_livres`, a diferença da geometria, o
//! desfazer e o refazer exatos, a validação (formato, tetos, referências) e a cascata do ambiente.

use modelo::{
    Alteracao, Ambiente, Erro, GeometriaLivre, Id, IdQualquer, ObjetoLivre, Projeto, Registro,
    Transformacao,
};
use serde_json::json;

fn geometria(valor: serde_json::Value) -> GeometriaLivre {
    serde_json::from_value(valor).expect("geometria de teste bem formada")
}

/// Uma caixa de dois vértices, uma aresta e uma face sem furo, com um valor simples e um grupo.
fn caixa() -> GeometriaLivre {
    geometria(json!({
        "formato": 1,
        "next_id": 4,
        "vertices": {
            "1": {"p": [0.0, 0.0, 0.0]},
            "2": {"p": [1.0, 0.0, 0.0]},
            "3": {"p": [1.0, 1.0, 0.0]}
        },
        "edges": {"10": {"a": 1, "b": 2}, "11": {"a": 2, "b": 3}},
        "faces": {},
        "groups": {"5": {"nome": "corpo"}},
        "active_group": null,
        "units": "m"
    }))
}

fn objeto(ambiente: Id<Ambiente>, nome: &str, geo: GeometriaLivre) -> ObjetoLivre {
    ObjetoLivre {
        ambiente,
        nome: nome.to_owned(),
        posicao: Transformacao::identidade(),
        geometria: geo,
        etiquetas: Vec::new(),
    }
}

/// Projeto com um ambiente e um modelo livre; devolve os dois identificadores.
fn projeto_com_modelo(geo: GeometriaLivre) -> (Projeto, Id<Ambiente>, Id<ObjetoLivre>) {
    let mut p = Projeto::novo("x");
    let (amb, _) = p
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    let (id, _) = p
        .transacao("inserir modelo", |tx| {
            Ok(tx.inserir(objeto(amb, "Caixa", geo)))
        })
        .unwrap();
    (p, amb, id)
}

#[test]
fn projeto_com_modelo_livre_da_ida_e_volta() {
    let (p, _, _) = projeto_com_modelo(caixa());
    let texto = serde_json::to_string(&p).unwrap();
    let volta: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(volta, p);
    assert_eq!(volta.vista().modelos_livres().len(), 1);
}

#[test]
fn tabela_vazia_nao_e_gravada() {
    let p = Projeto::novo("x");
    let texto = serde_json::to_string(&p).unwrap();
    assert!(!texto.contains("modelos_livres"), "vazia não entra no JSON");
}

#[test]
fn etiquetas_vazias_nao_sao_gravadas() {
    let (p, _, id) = projeto_com_modelo(caixa());
    let obj = p.vista().obter(id).unwrap();
    let texto = serde_json::to_string(obj).unwrap();
    assert!(!texto.contains("etiquetas"));
}

#[test]
fn mover_um_vertice_grava_so_a_celula() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let (_, r) = p
        .transacao("puxar vértice", |tx| {
            tx.alterar(id, |o| {
                let tabela = o.geometria.secoes.get_mut("vertices").unwrap();
                let novo = modelo::ValorLivre::novo(json!({"p": [2.0, 0.0, 0.0]}));
                if let modelo::Secao::Tabela(t) = tabela {
                    std::sync::Arc::make_mut(t).insert("2".to_owned(), novo);
                }
            })
        })
        .unwrap();
    assert_eq!(r.alteracoes.len(), 1);
    match &r.alteracoes[0] {
        Alteracao::DiferencaModeloLivre(d) => {
            assert!(d.secoes.is_empty(), "nenhuma seção inteira muda");
            assert_eq!(d.celulas.len(), 1, "uma célula muda");
            assert!(d.ambiente.is_none() && d.nome.is_none() && d.posicao.is_none());
        }
        outra => panic!("esperava a diferença, veio {outra:?}"),
    }
}

#[test]
fn mover_o_objeto_por_fora_nao_grava_geometria() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let (_, r) = p
        .transacao("mover", |tx| {
            tx.alterar(id, |o| o.posicao.translacao[0] += 1.0)
        })
        .unwrap();
    match &r.alteracoes[0] {
        Alteracao::DiferencaModeloLivre(d) => {
            assert!(d.posicao.is_some());
            assert!(
                d.secoes.is_empty() && d.celulas.is_empty(),
                "geometria intacta"
            );
        }
        outra => panic!("esperava a diferença, veio {outra:?}"),
    }
    let bytes_mover = r.bytes_estimados();
    assert!(
        bytes_mover < 400,
        "o registro de mover por fora é pequeno: {bytes_mover}"
    );
}

#[test]
fn desfazer_e_refazer_cada_passo_com_geometria() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let mut passos: Vec<(Projeto, Registro)> = Vec::new();
    let antes = p.clone();
    let (_, r1) = p
        .transacao("puxar", |tx| {
            tx.alterar(id, |o| {
                if let Some(modelo::Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                    std::sync::Arc::make_mut(t).insert(
                        "3".to_owned(),
                        modelo::ValorLivre::novo(json!({"p": [1.0, 2.0, 0.0]})),
                    );
                }
            })
        })
        .unwrap();
    passos.push((antes.clone(), r1.clone()));
    let depois1 = p.clone();
    let (_, r2) = p
        .transacao("apagar aresta", |tx| {
            tx.alterar(id, |o| {
                if let Some(modelo::Secao::Tabela(t)) = o.geometria.secoes.get_mut("edges") {
                    std::sync::Arc::make_mut(t).remove("11");
                }
            })
        })
        .unwrap();
    let depois2 = p.clone();
    let (_, r3) = p
        .transacao("girar", |tx| {
            tx.alterar(id, |o| {
                o.posicao.translacao[2] = 0.5;
                o.geometria.secoes.insert(
                    "active_group".to_owned(),
                    modelo::Secao::Valor(modelo::ValorLivre::novo(json!(5))),
                );
            })
        })
        .unwrap();
    let depois3 = p.clone();

    // Desfaz tudo, conferindo cada passo.
    p.aplicar(&r3.inverso()).unwrap();
    assert_eq!(p, depois2);
    p.aplicar(&r2.inverso()).unwrap();
    assert_eq!(p, depois1);
    p.aplicar(&r1.inverso()).unwrap();
    assert_eq!(p, antes);
    // Refaz tudo.
    p.aplicar(&r1).unwrap();
    assert_eq!(p, depois1);
    p.aplicar(&r2).unwrap();
    assert_eq!(p, depois2);
    p.aplicar(&r3).unwrap();
    assert_eq!(p, depois3);
}

#[test]
fn registro_com_diferenca_sobrevive_ao_json() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let (_, r) = p
        .transacao("renomear", |tx| {
            tx.alterar(id, |o| o.nome = "Gaveta".into())
        })
        .unwrap();
    let texto = serde_json::to_string(&r).unwrap();
    assert!(texto.contains("diferenca_modelo_livre"));
    let lido: Registro = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido, r);
}

#[test]
fn registro_montado_a_mao_confere_o_antes() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let (_, r) = p
        .transacao("renomear", |tx| {
            tx.alterar(id, |o| o.nome = "Gaveta".into())
        })
        .unwrap();
    // Aplicar o mesmo registro de novo, sem desfazer antes, não confere o "antes".
    assert!(matches!(
        p.aplicar(&r),
        Err(Erro::RegistroNaoConfere { .. })
    ));
}

#[test]
fn formato_desconhecido_e_recusado() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let r = p.transacao("mudar formato", |tx| {
        tx.alterar(id, |o| o.geometria.formato = 2)
    });
    assert!(matches!(
        r,
        Err(Erro::FormatoDeGeometriaDesconhecido { .. })
    ));
}

#[test]
fn profundidade_demais_e_recusada() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let mut fundo = json!(0);
    for _ in 0..70 {
        fundo = json!([fundo]);
    }
    let r = p.transacao("fundo", |tx| {
        tx.alterar(id, |o| {
            o.geometria.secoes.insert(
                "extra".to_owned(),
                modelo::Secao::Valor(modelo::ValorLivre::novo(fundo.clone())),
            );
        })
    });
    assert!(matches!(
        r,
        Err(Erro::GeometriaComProfundidadeDemais { .. })
    ));
}

#[test]
fn etiqueta_inexistente_e_recusada() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let r = p.transacao("etiqueta", |tx| {
        tx.alterar(id, |o| o.etiquetas.push(Id::novo()))
    });
    assert!(r.is_err());
}

#[test]
fn ambiente_removido_leva_o_modelo_livre() {
    let (mut p, amb, id) = projeto_com_modelo(caixa());
    p.transacao("apagar ambiente", |tx| tx.remover_ambiente_em_cascata(amb))
        .unwrap();
    assert!(!p.vista().existe(IdQualquer::de(id)));
    assert!(p.vista().modelos_livres().is_empty());
    p.validar().unwrap();
}

#[test]
fn duas_alteracoes_fundidas_valem_como_uma() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let antes = p.clone();
    let (_, mut r1) = p
        .transacao("passo 1", |tx| {
            tx.alterar(id, |o| {
                if let Some(modelo::Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                    std::sync::Arc::make_mut(t).insert(
                        "2".to_owned(),
                        modelo::ValorLivre::novo(json!({"p": [5.0, 0.0, 0.0]})),
                    );
                }
            })
        })
        .unwrap();
    let (_, r2) = p
        .transacao("passo 2", |tx| {
            tx.alterar(id, |o| {
                if let Some(modelo::Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                    std::sync::Arc::make_mut(t).insert(
                        "2".to_owned(),
                        modelo::ValorLivre::novo(json!({"p": [7.0, 0.0, 0.0]})),
                    );
                }
            })
        })
        .unwrap();
    let depois = p.clone();
    r1.fundir(r2).unwrap();
    let mut q = antes.clone();
    q.aplicar(&r1).unwrap();
    assert_eq!(q, depois, "a fusão leva ao mesmo estado");
    q.aplicar(&r1.inverso()).unwrap();
    assert_eq!(q, antes, "e desfaz de uma vez");
}

#[test]
fn modelo_grande_ida_e_volta_e_mesmo_objeto() {
    let mut vertices = serde_json::Map::new();
    for i in 0..5000u32 {
        vertices.insert(i.to_string(), json!({"p": [i as f64 * 0.1, 0.25, -0.0]}));
    }
    let geo = geometria(json!({"formato": 1, "vertices": vertices, "next_id": 5000}));
    let (p, _, id) = projeto_com_modelo(geo.clone());
    let obj = p.vista().obter(id).unwrap();
    assert_eq!(obj.geometria, geo);
    assert_eq!(obj.geometria.elementos(), 5001);
}
