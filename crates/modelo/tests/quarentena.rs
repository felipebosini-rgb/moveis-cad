//! Testes da etapa Q4 no modelo: quarentena, partes em quarentena, recurso original, laudo,
//! validação de invariantes e recusa segura de arquivo hostil.

mod comum;

use comum::*;
use modelo::*;

fn projeto_com_malha() -> (Projeto, Id<ObjetoMalha>, Id<Recurso>, Id<Recurso>) {
    let mut projeto = exemplo();
    let id_ambiente = projeto
        .ambientes()
        .ids()
        .next()
        .expect("ambiente no exemplo");

    let ((id_rec_limpo, id_rec_original, id_malha), _) = projeto
        .transacao("inserir malha de teste", |tx| {
            let id_rec_limpo = tx.inserir(Recurso {
                hash: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                extensao: "glb".into(),
                nome_original: "cadeira-limpa.glb".into(),
            });
            let id_rec_original = tx.inserir(Recurso {
                hash: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                extensao: "glb".into(),
                nome_original: "cadeira-original.glb".into(),
            });
            let id_malha = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: id_ambiente,
                recurso: id_rec_limpo,
                nome: "Cadeira".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: Vec::new(),
                partes_ocultas: Vec::new(),
                mm_por_unidade: Some(1000.0),
                impressoes_das_partes: Vec::new(),
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok((id_rec_limpo, id_rec_original, id_malha))
        })
        .expect("setup da malha");

    (projeto, id_malha, id_rec_limpo, id_rec_original)
}

#[test]
fn versao_do_formato_subiu_para_20() {
    assert_eq!(VERSAO_FORMATO, 27);
}

#[test]
fn campos_novos_vazios_sao_omitidos_no_json() {
    let (projeto, id_malha, _, _) = projeto_com_malha();
    let valor = serde_json::to_value(&projeto).unwrap();
    let malha = &valor["malhas"][id_malha.to_string()];
    assert!(malha.get("quarentena").is_none());
    assert!(malha.get("partes_em_quarentena").is_none());
    assert!(malha.get("impressoes_das_partes_em_quarentena").is_none());
    assert!(malha.get("liberado_pela_pessoa").is_none());
    assert!(malha.get("recurso_original").is_none());
    assert!(malha.get("arquivo_original").is_none());
    assert!(malha.get("laudo").is_none());
}

#[test]
fn ida_e_volta_json_preserva_todos_os_campos_de_quarentena_e_laudo() {
    let (mut projeto, id_malha, _, id_rec_original) = projeto_com_malha();
    projeto
        .transacao("preencher quarentena", |tx| {
            tx.alterar(id_malha, |m| {
                m.quarentena = Some(Quarentena {
                    codigos: vec!["B01".into(), "B04".into()],
                });
                m.partes_em_quarentena = vec![
                    ParteDaMalha {
                        no: 0,
                        corpo: Some(1),
                    },
                    ParteDaMalha {
                        no: 0,
                        corpo: Some(3),
                    },
                    ParteDaMalha { no: 1, corpo: None },
                ];
                m.impressoes_das_partes_em_quarentena = vec![
                    ImpressaoDaParte {
                        parte: ParteDaMalha {
                            no: 0,
                            corpo: Some(1),
                        },
                        triangulos: 120,
                        caixa: Some([0, 0, 0, 4000, 4000, 4500]),
                    },
                    ImpressaoDaParte {
                        parte: ParteDaMalha {
                            no: 0,
                            corpo: Some(3),
                        },
                        triangulos: 80,
                        caixa: Some([0, 0, 4500, 4000, 4000, 5000]),
                    },
                ];
                m.liberado_pela_pessoa = true;
                m.recurso_original = Some(id_rec_original);
                m.laudo = Some(ChaveDoLaudo {
                    hash_recurso:
                        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                    mm_por_unidade: 1000.0,
                    versao_regras: 1,
                });
            })
        })
        .expect("quarentena válida");

    projeto.validar().unwrap();

    let texto = serde_json::to_string_pretty(&projeto).unwrap();
    let reaberto: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(reaberto, projeto);
    reaberto.validar().unwrap();
}

#[test]
fn recusa_quarentena_vazia_ou_fora_de_ordem_ou_repetida() {
    let (mut projeto, id_malha, _, _) = projeto_com_malha();

    // Quarentena vazia
    let err = projeto
        .transacao("vazia", |tx| {
            tx.alterar(id_malha, |m| {
                m.quarentena = Some(Quarentena {
                    codigos: Vec::new(),
                });
            })
        })
        .expect_err("quarentena vazia deve ser recusada");
    assert!(matches!(err, Erro::TabelaVazia { .. }), "erro: {err:?}");

    // Código fora de ordem
    let err = projeto
        .transacao("fora de ordem", |tx| {
            tx.alterar(id_malha, |m| {
                m.quarentena = Some(Quarentena {
                    codigos: vec!["B04".into(), "B01".into()],
                });
            })
        })
        .expect_err("códigos fora de ordem devem ser recusados");
    assert!(
        matches!(err, Erro::ListaForaDeOrdem { .. }),
        "erro: {err:?}"
    );

    // Código repetido
    let err = projeto
        .transacao("repetido", |tx| {
            tx.alterar(id_malha, |m| {
                m.quarentena = Some(Quarentena {
                    codigos: vec!["B01".into(), "B01".into()],
                });
            })
        })
        .expect_err("códigos repetidos devem ser recusados");
    assert!(
        matches!(err, Erro::ElementoRepetido { .. }),
        "erro: {err:?}"
    );

    // Código fora do formato B..
    let err = projeto
        .transacao("formato", |tx| {
            tx.alterar(id_malha, |m| {
                m.quarentena = Some(Quarentena {
                    codigos: vec!["X01".into()],
                });
            })
        })
        .expect_err("código fora de B.. deve ser recusado");
    assert!(matches!(err, Erro::TextoInvalido { .. }), "erro: {err:?}");
}

#[test]
fn recusa_recurso_original_inexistente_ou_igual_ao_recurso() {
    let (mut projeto, id_malha, id_rec_limpo, _) = projeto_com_malha();

    let err = projeto
        .transacao("igual", |tx| {
            tx.alterar(id_malha, |m| {
                m.recurso_original = Some(id_rec_limpo);
            })
        })
        .expect_err("recurso_original igual a recurso deve ser recusado");
    assert!(
        matches!(err, Erro::RecursoOriginalIgualAoRecurso { .. }),
        "erro: {err:?}"
    );

    let err = projeto
        .transacao("inexistente", |tx| {
            tx.alterar(id_malha, |m| {
                m.recurso_original = Some(id(999_999));
            })
        })
        .expect_err("recurso_original inexistente deve ser recusado");
    assert!(
        matches!(err, Erro::ReferenciaInexistente { .. }),
        "erro: {err:?}"
    );
}

#[test]
fn recusa_partes_em_quarentena_fora_de_ordem_ou_repetidas() {
    let (mut projeto, id_malha, _, _) = projeto_com_malha();
    let p1 = ParteDaMalha {
        no: 0,
        corpo: Some(2),
    };
    let p2 = ParteDaMalha {
        no: 0,
        corpo: Some(1),
    };

    let err = projeto
        .transacao("fora de ordem", |tx| {
            tx.alterar(id_malha, |m| {
                m.partes_em_quarentena = vec![p1, p2];
            })
        })
        .expect_err("partes fora de ordem devem ser recusadas");
    assert!(
        matches!(err, Erro::ListaForaDeOrdem { .. }),
        "erro: {err:?}"
    );

    let err = projeto
        .transacao("repetida", |tx| {
            tx.alterar(id_malha, |m| {
                m.partes_em_quarentena = vec![p2, p2];
            })
        })
        .expect_err("partes repetidas devem ser recusadas");
    assert!(
        matches!(err, Erro::ElementoRepetido { .. }),
        "erro: {err:?}"
    );
}

#[test]
fn arquivo_hostil_com_um_milhao_e_uma_partes_em_quarentena_e_recusado_sem_panico() {
    let (mut projeto, id_malha, _, _) = projeto_com_malha();
    let quantidade = 1_000_001usize;
    assert!(quantidade > MAX_PARTES_OCULTAS);

    let mut partes = Vec::with_capacity(quantidade);
    for i in 0..quantidade {
        partes.push(ParteDaMalha {
            no: i / 1000,
            corpo: Some(i % 1000),
        });
    }

    let err = projeto
        .transacao("hostil", |tx| {
            tx.alterar(id_malha, |m| {
                m.partes_em_quarentena = partes;
            })
        })
        .expect_err("arquivo hostil precisa ser recusado sem pânico");

    assert!(
        matches!(
            err,
            Erro::ListaGrandeDemais {
                maximo,
                ..
            } if maximo == MAX_PARTES_OCULTAS
        ),
        "esperava ListaGrandeDemais com maximo = {}, veio: {:?}",
        MAX_PARTES_OCULTAS,
        err
    );
}

#[test]
fn chave_do_laudo_formata_nome_canonico_e_valida_campos() {
    let chave = ChaveDoLaudo {
        hash_recurso: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".into(),
        mm_por_unidade: 1000.0,
        versao_regras: 1,
    };
    assert_eq!(
        chave.nome_arquivo(),
        "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789-1000-v1.json"
    );

    let chave_frac = ChaveDoLaudo {
        hash_recurso: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".into(),
        mm_por_unidade: 25.4,
        versao_regras: 2,
    };
    assert_eq!(
        chave_frac.nome_arquivo(),
        "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789-25.4-v2.json"
    );

    let (mut projeto, id_malha, _, _) = projeto_com_malha();

    // Hash inválido (com barra / travessia)
    let err = projeto
        .transacao("hash invalido", |tx| {
            tx.alterar(id_malha, |m| {
                m.laudo = Some(ChaveDoLaudo {
                    hash_recurso: "../fora".into(),
                    mm_por_unidade: 1000.0,
                    versao_regras: 1,
                });
            })
        })
        .expect_err("hash inválido deve ser recusado");
    assert!(matches!(err, Erro::TextoInvalido { .. }), "erro: {err:?}");

    // Versão de regras 0
    let err = projeto
        .transacao("versao 0", |tx| {
            tx.alterar(id_malha, |m| {
                m.laudo = Some(ChaveDoLaudo {
                    hash_recurso:
                        "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".into(),
                    mm_por_unidade: 1000.0,
                    versao_regras: 0,
                });
            })
        })
        .expect_err("versao_regras 0 deve ser recusada");
    assert!(
        matches!(
            err,
            Erro::MedidaNaoPositiva { .. } | Erro::ForaDaFaixa { .. }
        ),
        "erro: {err:?}"
    );
}

#[test]
fn malhas_ativas_exclui_blocos_em_quarentena_inteira_e_mantem_ativos() {
    let (mut p, id_ativo, _, _) = projeto_com_malha();
    let total_antes = p.malhas().len();
    let ativas_antes = p.malhas_ativas().count();
    let ambiente = p.ambientes().iter().next().unwrap().0;
    let recurso = p.recursos().iter().next().unwrap().0;

    let id_isolado = p
        .transacao("adicionar bloco isolado", |tx| {
            Ok(tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente,
                recurso,
                nome: "Bloco Isolado".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: Some(Quarentena {
                    codigos: vec!["B01".into()],
                }),
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            }))
        })
        .unwrap()
        .0;

    assert_eq!(p.malhas().len(), total_antes + 1);
    let ativas: Vec<_> = p.malhas_ativas().map(|(id, _)| id).collect();
    assert_eq!(ativas.len(), ativas_antes);
    assert!(ativas.contains(&id_ativo));
    assert!(!ativas.contains(&id_isolado));
    assert!(!p.obter(id_ativo).unwrap().em_quarentena());
    assert!(p.obter(id_isolado).unwrap().em_quarentena());
    assert!(p.obter(id_isolado).unwrap().tem_quarentena());
}

/// Monta a impressão digital num bloco de teste e devolve o erro, se a validação recusar.
fn erro_da_impressao_digital(a: ArquivoRecebido) -> Option<Erro> {
    let (mut projeto, id_malha, _, _) = projeto_com_malha();
    projeto
        .transacao("impressão digital do arquivo", |tx| {
            tx.alterar(id_malha, |m| {
                m.arquivo_original = Some(a.clone());
            })
        })
        .err()
}

#[test]
fn arquivo_original_com_valor_vai_e_volta_no_json_com_os_tres_campos() {
    let (mut projeto, id_malha, _, _) = projeto_com_malha();
    let valor = serde_json::to_value(&projeto).unwrap();
    let malha = &valor["malhas"][id_malha.to_string()];
    assert!(malha.get("arquivo_original").is_none());
    projeto
        .transacao("impressão digital do arquivo", |tx| {
            tx.alterar(id_malha, |m| {
                m.arquivo_original = Some(ArquivoRecebido::novo("casa.skp", 4096, "a".repeat(64)));
            })
        })
        .expect("impressão digital válida");
    let texto = serde_json::to_string_pretty(&projeto).unwrap();
    let reaberto: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(reaberto, projeto);
    reaberto.validar().unwrap();
    let a = reaberto
        .malhas()
        .obter(id_malha)
        .and_then(|m| m.arquivo_original.clone())
        .expect("a impressão digital volta");
    assert_eq!(a.nome, "casa.skp");
    assert_eq!(a.tamanho, 4096);
    assert_eq!(a.sha256, "a".repeat(64));
}

#[test]
fn arquivo_recebido_novo_arruma_so_o_nome() {
    let sha = "0".repeat(64);
    let nome = |n: &str| ArquivoRecebido::novo(n, 1, sha.clone()).nome;
    assert_eq!(nome("C:\\obras\\casa.skp"), "casa.skp");
    assert_eq!(nome("/tmp/a/b.obj"), "b.obj");
    assert_eq!(nome(""), "arquivo");
    assert_eq!(nome("   "), "arquivo");
    assert_eq!(nome("pasta/"), "arquivo");
    assert_eq!(nome("ca\u{7}sa.skp"), "casa.skp");
    let cortado = nome(&"ã".repeat(400));
    assert_eq!(LIMITE_NOME_DO_ARQUIVO, 300);
    assert_eq!(cortado.chars().count(), LIMITE_NOME_DO_ARQUIVO);
    assert_eq!(cortado, "ã".repeat(300));
}

#[test]
fn arquivo_recebido_novo_tira_marcas_de_direcao_e_largura_zero_do_nome() {
    let sha = "0".repeat(64);
    let nome = ArquivoRecebido::novo("a\u{202E}b\u{200B}.skp", 1, sha).nome;
    assert_eq!(nome, "ab.skp");
}

#[test]
fn validacao_recusa_impressao_digital_com_nome_ou_sha_invalidos() {
    let ok = || "0".repeat(64);
    let com_nome = |nome: String| ArquivoRecebido {
        nome,
        tamanho: 1,
        sha256: ok(),
    };
    assert!(
        matches!(
            erro_da_impressao_digital(com_nome(String::new())),
            Some(Erro::TextoInvalido { .. })
        ),
        "nome vazio"
    );
    assert!(
        matches!(
            erro_da_impressao_digital(com_nome("a".repeat(301))),
            Some(Erro::TextoInvalido { .. })
        ),
        "nome com 301 caracteres"
    );
    assert!(
        matches!(
            erro_da_impressao_digital(com_nome("ca\nsa.skp".into())),
            Some(Erro::TextoInvalido { .. })
        ),
        "nome com quebra de linha"
    );
    let com_sha = |sha: String| ArquivoRecebido {
        nome: "casa.skp".into(),
        tamanho: 1,
        sha256: sha,
    };
    assert!(
        matches!(
            erro_da_impressao_digital(com_sha("0".repeat(63))),
            Some(Erro::TextoInvalido { .. })
        ),
        "SHA-256 com 63 caracteres"
    );
    assert!(
        matches!(
            erro_da_impressao_digital(com_sha(format!("A{}", "0".repeat(63)))),
            Some(Erro::TextoInvalido { .. })
        ),
        "SHA-256 com letra maiúscula"
    );
    assert!(
        matches!(
            erro_da_impressao_digital(com_sha("g".repeat(64))),
            Some(Erro::TextoInvalido { .. })
        ),
        "SHA-256 com g"
    );
    for tamanho in [0, u64::MAX] {
        let a = ArquivoRecebido {
            nome: "casa.skp".into(),
            tamanho,
            sha256: ok(),
        };
        assert!(
            erro_da_impressao_digital(a).is_none(),
            "tamanho {tamanho} é aceito"
        );
    }
}
