//! Modelo livre no projeto (etapa 1B): a tabela `modelos_livres`, a diferença da geometria, o
//! desfazer e o refazer exatos, a validação (formato, tetos, referências) e a cascata do ambiente.

use std::collections::BTreeMap;
use std::sync::Arc;

use modelo::{
    Alteracao, Ambiente, Erro, Etiqueta, GeometriaLivre, Historico, Id, IdQualquer, Material,
    ObjetoLivre, PREFIXO_DO_MATERIAL_DO_PROJETO, Projeto, Registro, Secao, Transformacao,
    ValorLivre, material_do_projeto_pelo_nome, nome_do_material_do_projeto,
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

// Correções do PR 1B: o `null` no diário (G1), a composição com seção que some (M4), as seções
// que não se gravam e relêem iguais (B2) e os tetos de bytes, por objeto e na soma (G2).

/// Um passo que põe `active_group` (o núcleo grava `null` fora de grupo, e isso é seção de
/// primeiro nível) e o `valor` do grupo ativo.
fn entrar_no_grupo(p: &mut Projeto, id: Id<ObjetoLivre>, valor: u32) -> Registro {
    let (_, r) = p
        .transacao("entrar no grupo", |tx| {
            tx.alterar(id, |o| {
                o.geometria.secoes.insert(
                    "active_group".to_owned(),
                    Secao::Valor(ValorLivre::novo(json!(valor))),
                );
            })
        })
        .unwrap();
    r
}

/// Um passo que puxa o vértice 1 para uma posição diferente a cada `n`.
fn puxar(p: &mut Projeto, id: Id<ObjetoLivre>, n: usize) -> Registro {
    let (_, r) = p
        .transacao("puxar", |tx| {
            tx.alterar(id, |o| {
                if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                    Arc::make_mut(t).insert(
                        "1".to_owned(),
                        ValorLivre::novo(json!({"p": [n as f64 + 0.25, 0.5, 0.0]})),
                    );
                }
            })
        })
        .unwrap();
    r
}

#[test]
fn registro_com_secao_nula_se_reaplica_depois_do_json() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let mut registros = vec![entrar_no_grupo(&mut p, id, 5)];
    for n in 0..3 {
        registros.push(puxar(&mut p, id, n));
    }
    let mut recuperado = base.clone();
    for r in &registros {
        let texto = serde_json::to_string(r).unwrap();
        let volta: Registro = serde_json::from_str(&texto).unwrap();
        assert_eq!(&volta, r, "o registro sobrevive ao JSON igual");
        recuperado
            .aplicar(&volta)
            .expect("o passo gravado se reaplica depois do JSON");
    }
    assert_eq!(recuperado, p);
}

#[test]
fn compoe_celula_editada_e_secao_que_some() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let (_, r1) = p
        .transacao("renomear grupo", |tx| {
            tx.alterar(id, |o| {
                if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut("groups") {
                    Arc::make_mut(t)
                        .insert("5".to_owned(), ValorLivre::novo(json!({"nome": "outro"})));
                }
            })
        })
        .unwrap();
    let (_, r2) = p
        .transacao("tirar a seção de grupos", |tx| {
            tx.alterar(id, |o| {
                o.geometria.secoes.remove("groups");
            })
        })
        .unwrap();
    // Fundido, a célula editada se desfaz no "antes" da seção que some: um passo só.
    let mut fundido = r1.clone();
    fundido
        .fundir(r2.clone())
        .expect("célula editada antes de a seção sumir compõe");
    let mut q = base.clone();
    q.aplicar(&fundido).unwrap();
    assert_eq!(q, p);
    // Pelo histórico, um desfazer volta ao início (a ação vale um passo, não dois).
    let mut h = Historico::novo(10);
    h.iniciar_grupo("arrasto");
    h.registrar_no_grupo(r1).unwrap();
    h.registrar_no_grupo(r2)
        .expect("o grupo aceita o passo que some a seção");
    h.encerrar_grupo();
    h.desfazer(&mut p).unwrap();
    assert_eq!(p, base);
}

#[test]
fn secao_com_nome_do_cabecalho_ou_valor_objeto_e_recusada() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let antes = p.clone();
    let r = p.transacao("seção chamada formato", |tx| {
        tx.alterar(id, |o| {
            o.geometria.secoes.insert(
                "formato".to_owned(),
                Secao::Valor(ValorLivre::novo(json!(7))),
            );
        })
    });
    assert!(
        matches!(r, Err(Erro::SecaoDeGeometriaInvalida { .. })),
        "{r:?}"
    );
    let r = p.transacao("valor simples que é objeto", |tx| {
        tx.alterar(id, |o| {
            o.geometria.secoes.insert(
                "next_id".to_owned(),
                Secao::Valor(ValorLivre::novo(json!({"a": 1}))),
            );
        })
    });
    assert!(
        matches!(r, Err(Erro::SecaoDeGeometriaInvalida { .. })),
        "{r:?}"
    );
    assert_eq!(p, antes, "recusada, o projeto fica como estava");
}

/// Geometria de um objeto com uma célula de texto de `mib` MiB: pesa cerca de `mib` MiB de JSON,
/// com um elemento só (os tetos de bytes são o que se testa aqui, não o de elementos).
fn geometria_de_mib(mib: usize) -> GeometriaLivre {
    let mut g = caixa();
    let celula = ValorLivre::novo(json!("x".repeat(mib << 20)));
    g.secoes.insert(
        "texto".to_owned(),
        Secao::Tabela(Arc::new(BTreeMap::from([("1".to_owned(), celula)]))),
    );
    g
}

#[test]
fn objeto_acima_do_teto_de_bytes_e_recusado_com_o_que_fazer() {
    let (mut p, amb, _) = projeto_com_modelo(caixa());
    let r = p.transacao("objeto grande", |tx| {
        Ok(tx.inserir(objeto(amb, "grande", geometria_de_mib(25))))
    });
    match r {
        Err(e @ Erro::GeometriaComBytesDemais { .. }) => {
            assert!(e.to_string().contains("divida"), "{e}");
        }
        outro => panic!("esperava recusa por bytes, veio {outro:?}"),
    }
}

#[test]
fn soma_dos_modelos_livres_recusa_so_o_que_aumenta() {
    let (mut p, amb, _) = projeto_com_modelo(caixa());
    // Quatro objetos de 7 MiB: 28 MiB no total, abaixo do teto (32 MiB menos 4 KiB).
    let mut ids = Vec::new();
    for n in 0..4 {
        let (id, _) = p
            .transacao("inserir", |tx| {
                Ok(tx.inserir(objeto(amb, &format!("m{n}"), geometria_de_mib(7))))
            })
            .unwrap();
        ids.push(id);
    }
    // Uma célula de 6 MiB a mais num dos objetos leva a soma a 34 MiB e aumenta: recusado.
    let r = p.transacao("crescer", |tx| {
        tx.alterar(ids[0], |o| {
            if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut("texto") {
                Arc::make_mut(t)
                    .insert("2".to_owned(), ValorLivre::novo(json!("y".repeat(6 << 20))));
            }
        })
    });
    assert!(
        matches!(r, Err(Erro::SomaDeModelosLivresDemais { .. })),
        "{r:?}"
    );
    // Encolher um objeto cabe: a soma cai.
    p.transacao("encolher", |tx| {
        tx.alterar(ids[1], |o| {
            o.geometria.secoes.insert(
                "texto".to_owned(),
                Secao::Tabela(Arc::new(BTreeMap::from([(
                    "1".to_owned(),
                    ValorLivre::novo(json!("x".repeat(5 << 20))),
                )]))),
            );
        })
    })
    .expect("a transação que diminui o projeto passa");
}

/// Projeto com três modelos de 12 MiB (36 MiB, acima do teto de 32 MiB menos 4 KiB). A transação do
/// usuário não deixa chegar aqui (o terceiro seria recusado), então o terceiro entra pela validação
/// completa de um JSON, que não confere a soma: é o que acontece ao abrir um arquivo antigo.
fn projeto_acima_do_teto() -> (Projeto, Id<Ambiente>, [Id<ObjetoLivre>; 3]) {
    use modelo::MAX_BYTES_DOS_MODELOS_LIVRES;
    let (mut p, amb, a) = projeto_com_modelo(geometria_de_mib(12));
    let (b, _) = p
        .transacao("B", |tx| {
            Ok(tx.inserir(objeto(amb, "B", geometria_de_mib(12))))
        })
        .expect("24 MiB cabem");
    let mut v = serde_json::to_value(&p).unwrap();
    let tabela = v
        .get_mut("modelos_livres")
        .unwrap()
        .as_object_mut()
        .unwrap();
    let modelo_a = tabela[&a.uuid().to_string()].clone();
    let c = Id::<ObjetoLivre>::novo();
    let mut modelo_c = modelo_a;
    modelo_c["nome"] = json!("C");
    tabela.insert(c.uuid().to_string(), modelo_c);
    let p: Projeto =
        serde_json::from_value(v).expect("a validação completa aceita o que a soma recusaria");
    let total: usize = p
        .modelos_livres()
        .iter()
        .map(|(_, o)| o.geometria.bytes_json())
        .sum();
    assert!(
        total > MAX_BYTES_DOS_MODELOS_LIVRES,
        "o projeto começa acima do teto"
    );
    (p, amb, [a, b, c])
}

/// Acima do teto, a transação que diminui a soma passa (com alterar, pela diferença; com
/// substituir, pelo objeto inteiro). Só o que aumenta é recusado.
#[test]
fn acima_do_teto_o_que_diminui_passa() {
    let (mut p, amb, [a, _, _]) = projeto_acima_do_teto();
    p.transacao("encolher pela diferença", |tx| {
        tx.alterar(a, |o| o.geometria = geometria_de_mib(11))
    })
    .expect("diminui a soma: passa");
    p.transacao("encolher o objeto inteiro", |tx| {
        tx.substituir(a, objeto(amb, "A", geometria_de_mib(10)))
    })
    .expect("diminui a soma: passa");
    let r = p.transacao("crescer", |tx| {
        tx.alterar(a, |o| o.geometria = geometria_de_mib(12))
    });
    assert!(
        matches!(r, Err(Erro::SomaDeModelosLivresDemais { .. })),
        "{r:?}"
    );
}

/// Desfazer, refazer e aplicar um registro (o caminho da recuperação) não conferem o teto da soma:
/// voltam a um estado que já foi aceito, mesmo acima do teto. Antes, desfazer um apagar recusava e
/// travava o desfazer inteiro.
#[test]
fn desfazer_refazer_e_recuperar_acima_do_teto_passam() {
    let (mut p, _, [a, _, _]) = projeto_acima_do_teto();
    let antes = p.clone();
    let (_, encolher) = p
        .transacao("encolher", |tx| {
            tx.alterar(a, |o| o.geometria = geometria_de_mib(11))
        })
        .expect("diminui a soma: passa");
    let inverso = encolher.inverso();
    p.aplicar(&inverso).expect("desfazer acima do teto passa");
    assert_eq!(p, antes, "desfeito, volta ao estado de antes");
    p.aplicar(&encolher).expect("refazer acima do teto passa");
    let (_, apagar) = p
        .transacao("apagar", |tx| tx.remover(a).map(|_| ()))
        .expect("apagar diminui a soma: passa");
    p.aplicar(&apagar.inverso())
        .expect("desfazer o apagar acima do teto passa");
    assert_eq!(p.modelos_livres().len(), 3);
}

/// Um desfazer de troca de etiqueta do modelo livre tem de devolver a etiqueta: a diferença leva o
/// campo `etiquetas` (ver `diferenca::livre`).
#[test]
fn desfazer_troca_de_etiqueta_do_modelo_livre() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let (etiqueta, _) = p
        .transacao("etiqueta", |tx| {
            Ok(tx.inserir(Etiqueta {
                nome: "Revisar".into(),
                cor: [200, 0, 0],
                visivel: true,
            }))
        })
        .unwrap();
    let antes = p.clone();
    let (_, registro) = p
        .transacao("etiquetar", |tx| {
            tx.alterar(id, |o| o.etiquetas.push(etiqueta))
        })
        .unwrap();
    assert_eq!(
        p.modelos_livres().obter(id).unwrap().etiquetas,
        vec![etiqueta]
    );
    p.aplicar(&registro.inverso()).unwrap();
    assert_eq!(p, antes, "desfeito, a etiqueta sai do modelo livre");
}

/// O histórico conta a memória de um passo pelo texto da geometria (a estimativa de `tamanho`), não
/// pela árvore: 200 mil zeros pesam cerca de 400 KB de texto (`0,` cada um), e cabem num histórico de
/// 1 MiB junto com um passo pequeno. Pela árvore (8 bytes por número na estimativa), pesariam cerca
/// de 1,6 MB, passariam do limite e o passo pequeno seria descartado por memória.
#[test]
fn historico_conta_o_texto_da_geometria_e_nao_a_arvore() {
    let (mut p, amb, _) = projeto_com_modelo(caixa());
    let mut g = GeometriaLivre::vazia();
    g.secoes.insert(
        "numeros".to_owned(),
        Secao::Valor(ValorLivre::novo(json!(vec![0; 200_000]))),
    );
    let mut historico = Historico::com_limites(100, 1 << 20);
    let (_, pequeno) = p
        .transacao("pequeno", |tx| Ok(tx.inserir(objeto(amb, "P", caixa()))))
        .unwrap();
    historico.registrar(pequeno);
    let (_, grande) = p
        .transacao("números", |tx| Ok(tx.inserir(objeto(amb, "N", g))))
        .unwrap();
    historico.registrar(grande);
    assert_eq!(historico.passos_desfazer(), 2);
    assert_eq!(historico.passos_descartados_por_memoria(), 0);
}

/// Colchete dentro de um texto da geometria não é nível de profundidade: 65 `[` num texto passam
/// (o teto de 64 níveis conta só arrays e objetos de fato).
#[test]
fn colchetes_dentro_de_texto_nao_contam_na_profundidade() {
    let (mut p, _, id) = projeto_com_modelo(caixa());
    p.transacao("texto com colchetes", |tx| {
        tx.alterar(id, |o| {
            o.geometria.secoes.insert(
                "nota".to_owned(),
                Secao::Valor(ValorLivre::novo(json!("[".repeat(65)))),
            );
        })
    })
    .expect("colchetes dentro de texto não são níveis");
}

/// O teto de profundidade é exato: 64 arrays aninhados entram, o 65º nível é recusado.
#[test]
fn profundidade_no_limite_exato() {
    let aninhado = |niveis: usize| {
        let mut v = json!(0);
        for _ in 0..niveis {
            v = json!([v]);
        }
        v
    };
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let ok = p.transacao("64 níveis", |tx| {
        tx.alterar(id, |o| {
            o.geometria.secoes.insert(
                "extra".to_owned(),
                Secao::Valor(ValorLivre::novo(aninhado(64))),
            );
        })
    });
    assert!(ok.is_ok(), "64 níveis entram: {ok:?}");
    let r = p.transacao("65 níveis", |tx| {
        tx.alterar(id, |o| {
            o.geometria.secoes.insert(
                "extra".to_owned(),
                Secao::Valor(ValorLivre::novo(aninhado(65))),
            );
        })
    });
    assert!(
        matches!(r, Err(Erro::GeometriaComProfundidadeDemais { .. })),
        "{r:?}"
    );
}

/// O teto de bytes por objeto é exato: um objeto que pesa exatamente `MAX_BYTES_DO_MODELO_LIVRE`
/// entra, e um byte a mais é recusado.
#[test]
fn bytes_por_objeto_no_limite_exato() {
    use modelo::MAX_BYTES_DO_MODELO_LIVRE;
    let com_texto = |tamanho: usize| {
        let mut g = caixa();
        g.secoes.insert(
            "texto".to_owned(),
            Secao::Tabela(Arc::new(BTreeMap::from([(
                "1".to_owned(),
                ValorLivre::novo(json!("x".repeat(tamanho))),
            )]))),
        );
        g
    };
    // O peso cresce um a um com o texto: o texto vazio dá a base.
    let base = com_texto(0).bytes_json();
    let exato = MAX_BYTES_DO_MODELO_LIVRE - base;
    assert_eq!(com_texto(exato).bytes_json(), MAX_BYTES_DO_MODELO_LIVRE);
    let (mut p, amb, _) = projeto_com_modelo(caixa());
    let (_, _) = p
        .transacao("no limite", |tx| {
            Ok(tx.inserir(objeto(amb, "exato", com_texto(exato))))
        })
        .expect("um objeto que pesa exatamente o teto entra");
    let r = p.transacao("um byte a mais", |tx| {
        Ok(tx.inserir(objeto(amb, "passa", com_texto(exato + 1))))
    });
    assert!(
        matches!(r, Err(Erro::GeometriaComBytesDemais { .. })),
        "{r:?}"
    );
}

/// A caixa mais uma célula de texto de `tamanho` bytes (o peso cresce um a um com o texto).
fn caixa_com_texto(tamanho: usize) -> GeometriaLivre {
    let mut g = caixa();
    g.secoes.insert(
        "texto".to_owned(),
        Secao::Tabela(Arc::new(BTreeMap::from([(
            "1".to_owned(),
            ValorLivre::novo(json!("x".repeat(tamanho))),
        )]))),
    );
    g
}

/// A soma é exata: um projeto que chega a `MAX_BYTES_DOS_MODELOS_LIVRES` entra; a transação que
/// acrescenta mais uma caixa (e passa do teto) é recusada.
#[test]
fn soma_no_limite_exato() {
    use modelo::{MAX_BYTES_DO_MODELO_LIVRE, MAX_BYTES_DOS_MODELOS_LIVRES};
    let (mut p, amb, _) = projeto_com_modelo(caixa());
    let c = caixa().bytes_json();
    let b0 = caixa_com_texto(0).bytes_json();
    // A tem o teto de um objeto; B completa a soma (a caixa do projeto, de `c` bytes, também conta).
    let a = MAX_BYTES_DO_MODELO_LIVRE - b0;
    let b = MAX_BYTES_DOS_MODELOS_LIVRES - MAX_BYTES_DO_MODELO_LIVRE - c - b0;
    p.transacao("A", |tx| {
        Ok(tx.inserir(objeto(amb, "A", caixa_com_texto(a))))
    })
    .expect("o primeiro objeto entra");
    p.transacao("B", |tx| {
        Ok(tx.inserir(objeto(amb, "B", caixa_com_texto(b))))
    })
    .expect("a soma chega exatamente ao teto e entra");
    let r = p.transacao("C", |tx| Ok(tx.inserir(objeto(amb, "C", caixa()))));
    assert!(
        matches!(r, Err(Erro::SomaDeModelosLivresDemais { .. })),
        "{r:?}"
    );
}

/// O teto de elementos recusa o objeto que passa dele (um elemento a mais que `MAX_ELEMENTOS_DO_MODELO_LIVRE`).
#[test]
fn elementos_demais_sao_recusados() {
    use modelo::MAX_ELEMENTOS_DO_MODELO_LIVRE;
    let (mut p, _, id) = projeto_com_modelo(caixa());
    let falta = MAX_ELEMENTOS_DO_MODELO_LIVRE + 1 - caixa().elementos();
    let tabela: BTreeMap<String, ValorLivre> = (0..falta)
        .map(|i| (i.to_string(), ValorLivre::novo(json!(0))))
        .collect();
    let r = p.transacao("elementos demais", |tx| {
        tx.alterar(id, |o| {
            o.geometria
                .secoes
                .insert("extra".to_owned(), Secao::Tabela(Arc::new(tabela)));
        })
    });
    assert!(
        matches!(r, Err(Erro::GeometriaComElementosDemais { .. })),
        "{r:?}"
    );
}

// Testes que matam as mutações da revisão (M5): a conferência do "antes", a composição com a
// continuidade, a entrada inteira, a validação do que a transação toca (inclusive no replay) e o
// que a diferença calcula.

/// Um passo que puxa o vértice 1 para `[n + 0,25, 0,5, 0]` (o "antes" é o vértice original).
fn puxar_v1(p: &mut Projeto, id: Id<ObjetoLivre>, n: usize) -> Registro {
    let (_, r) = p
        .transacao("puxar v1", |tx| {
            tx.alterar(id, |o| {
                if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                    Arc::make_mut(t).insert(
                        "1".to_owned(),
                        ValorLivre::novo(json!({"p": [n as f64 + 0.25, 0.5, 0.0]})),
                    );
                }
            })
        })
        .unwrap();
    r
}

#[test]
fn passo_com_celula_que_nao_confere_e_recusado() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let r = puxar_v1(&mut p, id, 1);
    let mut outro = base.clone();
    puxar_v1(&mut outro, id, 5);
    let antes = outro.clone();
    let erro = outro.aplicar(&r).unwrap_err();
    assert!(matches!(erro, Erro::RegistroNaoConfere { .. }), "{erro:?}");
    assert_eq!(outro, antes, "recusado, o projeto fica como estava");
}

#[test]
fn passo_com_secao_que_nao_confere_e_recusado() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let (_, r) = p
        .transacao("entrar no grupo", |tx| {
            tx.alterar(id, |o| {
                o.geometria.secoes.insert(
                    "active_group".to_owned(),
                    Secao::Valor(ValorLivre::novo(json!(5))),
                );
            })
        })
        .unwrap();
    let mut outro = base.clone();
    outro
        .transacao("outro grupo", |tx| {
            tx.alterar(id, |o| {
                o.geometria.secoes.insert(
                    "active_group".to_owned(),
                    Secao::Valor(ValorLivre::novo(json!(7))),
                );
            })
        })
        .unwrap();
    let erro = outro.aplicar(&r).unwrap_err();
    assert!(matches!(erro, Erro::RegistroNaoConfere { .. }), "{erro:?}");
}

#[test]
fn passo_com_celula_repetida_e_recusado() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let r = puxar_v1(&mut p, id, 1);
    let mut v = serde_json::to_value(&r).unwrap();
    let celulas = v["alteracoes"][0]["celulas"].as_array().unwrap().clone();
    v["alteracoes"][0]["celulas"] = json!([celulas[0].clone(), celulas[0].clone()]);
    let repetido: Registro = serde_json::from_value(v).unwrap();
    let mut q = base.clone();
    assert!(
        q.aplicar(&repetido).is_err(),
        "a mesma célula duas vezes é recusada"
    );
}

#[test]
fn fundir_recusa_celulas_que_nao_se_seguem() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let r1 = puxar_v1(&mut p, id, 1);
    let mut q = base.clone();
    puxar_v1(&mut q, id, 5);
    let r2 = puxar_v1(&mut q, id, 7);
    let erro = r1.clone().fundir(r2).unwrap_err();
    assert!(matches!(erro, Erro::RegistrosDesconexos { .. }), "{erro:?}");
}

#[test]
fn fundir_recusa_secoes_que_nao_se_seguem() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let grupo = |p: &mut Projeto, g: u32| {
        p.transacao("grupo", |tx| {
            tx.alterar(id, |o| {
                o.geometria.secoes.insert(
                    "active_group".to_owned(),
                    Secao::Valor(ValorLivre::novo(json!(g))),
                );
            })
        })
        .unwrap()
        .1
    };
    let mut p = base.clone();
    let r1 = grupo(&mut p, 5);
    let mut q = base.clone();
    grupo(&mut q, 7);
    let r2 = grupo(&mut q, 8);
    let erro = r1.clone().fundir(r2).unwrap_err();
    assert!(matches!(erro, Erro::RegistrosDesconexos { .. }), "{erro:?}");
}

#[test]
fn fundir_recusa_celula_de_secao_que_some_com_outro_valor() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let (_, r1) = p
        .transacao("renomear grupo", |tx| {
            tx.alterar(id, |o| {
                if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut("groups") {
                    Arc::make_mut(t)
                        .insert("5".to_owned(), ValorLivre::novo(json!({"nome": "outro"})));
                }
            })
        })
        .unwrap();
    let mut q = base.clone();
    q.transacao("outro nome", |tx| {
        tx.alterar(id, |o| {
            if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut("groups") {
                Arc::make_mut(t).insert(
                    "5".to_owned(),
                    ValorLivre::novo(json!({"nome": "diferente"})),
                );
            }
        })
    })
    .unwrap();
    let (_, r2) = q
        .transacao("tirar a seção de grupos", |tx| {
            tx.alterar(id, |o| {
                o.geometria.secoes.remove("groups");
            })
        })
        .unwrap();
    let erro = r1.clone().fundir(r2).unwrap_err();
    assert!(matches!(erro, Erro::RegistrosDesconexos { .. }), "{erro:?}");
}

#[test]
fn fundir_recusa_alteracao_que_nao_segue_a_insercao() {
    let (mut p, amb, _) = projeto_com_modelo(caixa());
    let novo: Id<ObjetoLivre> = Id::novo();
    let (_, r_ins) = p
        .transacao("inserir", |tx| {
            tx.inserir_com_id(novo, objeto(amb, "novo", caixa()))
        })
        .unwrap();
    // O mesmo objeto, num estado em que a v2 já é outra: a alteração que vem depois não segue a inserção.
    let mut q = p.clone();
    q.transacao("mudar v2", |tx| {
        tx.alterar(novo, |o| {
            if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                Arc::make_mut(t).insert(
                    "2".to_owned(),
                    ValorLivre::novo(json!({"p": [9.0, 9.0, 9.0]})),
                );
            }
        })
    })
    .unwrap();
    let (_, r_alter) = q
        .transacao("puxar v2", |tx| {
            tx.alterar(novo, |o| {
                if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                    Arc::make_mut(t).insert(
                        "2".to_owned(),
                        ValorLivre::novo(json!({"p": [8.0, 8.0, 8.0]})),
                    );
                }
            })
        })
        .unwrap();
    let erro = r_ins.clone().fundir(r_alter).unwrap_err();
    assert!(matches!(erro, Erro::RegistrosDesconexos { .. }), "{erro:?}");
}

#[test]
fn fundir_recusa_remocao_que_nao_segue_a_alteracao() {
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let r_alter = puxar_v1(&mut p, id, 1);
    let mut q = base.clone();
    puxar_v1(&mut q, id, 9);
    let (_, r_rem) = q
        .transacao("remover", |tx| tx.remover(id).map(|_| ()))
        .unwrap();
    let erro = r_alter.clone().fundir(r_rem).unwrap_err();
    assert!(matches!(erro, Erro::RegistrosDesconexos { .. }), "{erro:?}");
}

#[test]
fn passo_que_passa_do_teto_de_bytes_e_recusado_no_replay() {
    use modelo::MAX_BYTES_DO_MODELO_LIVRE;
    let (base, _, id) = projeto_com_modelo(caixa());
    let mut p = base.clone();
    let r = puxar_v1(&mut p, id, 1);
    // Montado à mão: a célula nova pesa mais que o teto. O replay tem de conferir o tamanho.
    let mut v = serde_json::to_value(&r).unwrap();
    v["alteracoes"][0]["celulas"][0]["depois"] = json!("x".repeat(MAX_BYTES_DO_MODELO_LIVRE + 1));
    let grande: Registro = serde_json::from_value(v).unwrap();
    let mut q = base.clone();
    let erro = q.aplicar(&grande).unwrap_err();
    assert!(
        matches!(erro, Erro::GeometriaComBytesDemais { .. }),
        "{erro:?}"
    );
}

#[test]
fn objeto_com_ambiente_inexistente_e_recusado() {
    let (mut p, _, _) = projeto_com_modelo(caixa());
    let sem_ambiente: Id<Ambiente> = Id::novo();
    let r = p.transacao("ambiente inexistente", |tx| {
        Ok(tx.inserir(objeto(sem_ambiente, "x", caixa())))
    });
    assert!(
        matches!(r, Err(Erro::ReferenciaInexistente { .. })),
        "{r:?}"
    );
}

#[test]
fn objeto_com_posicao_fora_de_faixa_e_recusado() {
    let (mut p, amb, _) = projeto_com_modelo(caixa());
    let mut torto = objeto(amb, "torto", caixa());
    torto.posicao.translacao[0] = f64::NAN;
    assert!(
        p.transacao("posição NaN", |tx| Ok(tx.inserir(torto)))
            .is_err()
    );
}

#[test]
fn objeto_com_nome_demais_e_recusado() {
    let (mut p, amb, _) = projeto_com_modelo(caixa());
    let longo = objeto(amb, &"n".repeat(10_000), caixa());
    assert!(
        p.transacao("nome longo", |tx| Ok(tx.inserir(longo)))
            .is_err()
    );
}

#[test]
fn diferenca_calcula_a_mudanca_de_formato() {
    use modelo::AlteracaoModeloLivre;
    let antes = objeto(Id::novo(), "x", caixa());
    let mut depois = antes.clone();
    depois.geometria.formato = 2;
    let a = AlteracaoModeloLivre::calcular(Id::novo(), &antes, &depois);
    assert!(a.formato.is_some(), "a diferença leva o formato");
    assert!(!a.e_nula());
}

/// M1: a igualdade de um valor da geometria é a do texto, que é total: vale `Eq`. Com `Eq`, o `Arc` compara o
/// ponteiro antes do texto, e a mesma geometria sai igual sem percorrer as células. Sem `Eq`, esta linha não compila.
#[test]
fn valor_livre_tem_igualdade_total_eq() {
    fn exige_eq<T: Eq>(_: &T) {}
    let valor = modelo::ValorLivre::novo(json!(1));
    exige_eq(&valor);
    assert!(valor == valor.clone(), "o mesmo texto é igual");
}

#[test]
fn nome_do_material_do_projeto_vai_e_volta() {
    let id: Id<Material> = Id::novo();
    let nome = nome_do_material_do_projeto(id);
    assert!(nome.starts_with(PREFIXO_DO_MATERIAL_DO_PROJETO));
    assert_eq!(nome.len(), PREFIXO_DO_MATERIAL_DO_PROJETO.len() + 36);
    assert_eq!(material_do_projeto_pelo_nome(&nome), Some(id));
}

#[test]
fn nome_que_nao_e_a_forma_escrita_nao_e_material_do_projeto() {
    let uuid = "00000000-0000-0000-0000-000000000abc";
    let p = PREFIXO_DO_MATERIAL_DO_PROJETO;
    for nome in [
        "#ff0000".to_owned(),
        String::new(),
        p.to_owned(),
        format!("{p}abc"),
        format!("{p}00000000000000000000000000000abc"),
        format!("{p}{}", uuid.to_uppercase()),
    ] {
        assert_eq!(material_do_projeto_pelo_nome(&nome), None, "{nome}");
    }
    assert!(material_do_projeto_pelo_nome(&format!("{p}{uuid}")).is_some());
}

/// Geometria com `materials` com a chave de `a` e uma definição (componente) cujo texto cita `b`.
fn geometria_com_materiais_do_projeto(a: Id<Material>, b: Id<Material>) -> GeometriaLivre {
    let (na, nb) = (
        nome_do_material_do_projeto(a),
        nome_do_material_do_projeto(b),
    );
    let texto = format!(
        r#"{{"formato":1,"materials":{{"{na}":{{"color":[1.0,0.0,0.0]}}}},"definitions":{{"7":{{"name":"puxador","model":{{"materials":{{"{nb}":{{"color":[0.0,1.0,0.0]}}}}}}}}}}}}"#
    );
    geometria(serde_json::from_str(&texto).expect("texto de teste bem formado"))
}

#[test]
fn materiais_referenciados_contam_o_que_o_modelo_livre_cita() {
    let a: Id<Material> = Id::novo();
    let b: Id<Material> = Id::novo();
    let c: Id<Material> = Id::novo();
    let (p, _, _) = projeto_com_modelo(geometria_com_materiais_do_projeto(a, b));
    let citados = p.vista().materiais_referenciados();
    assert!(citados.contains(&a));
    assert!(citados.contains(&b));
    assert!(!citados.contains(&c));
}

#[test]
fn materiais_do_projeto_com_secao_que_nao_e_tabela_ou_texto_cortado_nao_quebra() {
    assert!(
        geometria(json!({"formato": 1, "materials": 5, "definitions": 3}))
            .materiais_do_projeto()
            .is_empty()
    );
    assert!(
        geometria(json!({"formato": 1}))
            .materiais_do_projeto()
            .is_empty()
    );
    // o prefixo seguido de letras com acento: os 36 bytes caem no meio de um caractere e não contam
    let texto = format!(
        r#"{{"formato":1,"definitions":{{"7":{{"name":"{PREFIXO_DO_MATERIAL_DO_PROJETO}çççççççççççççççççççççççççççç"}}}}}}"#
    );
    let geo = geometria(serde_json::from_str(&texto).expect("texto de teste bem formado"));
    assert!(geo.materiais_do_projeto().is_empty());
}
