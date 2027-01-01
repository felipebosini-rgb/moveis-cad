//! Regras da ponte com o arquiteto (B1a): remessa, item, justificativa e aprovação; a manutenção
//! em cascata e na malha travada; e o ida e volta do JSON. Dados inventados.

use modelo::{
    AlvoDaJustificativa, Ambiente, AprovacaoDaPonte, ArquivoRecebido, BlocoDoArquiteto,
    ChaveDoLaudo, Eixo, Erro, ErroDoIndice, Id, IndiceDeBlocos, ItemDaPonte, JustificativaDaPonte,
    Medida, Movel, MovelAprovado, Nivel, ObjetoMalha, ParteDaMalha, PontoPlanta, Projeto,
    Quarentena, Recurso, RefBloco, Registro, Remessa, RemessaAprovada, TipoDeDiferenca,
    Transformacao, Vetor3D,
};

type Res<R> = Result<(R, Registro), Erro>;

fn recusa<R>(r: Res<R>) -> Erro {
    match r {
        Err(e) => e,
        Ok(_) => panic!("a transação devia ser recusada"),
    }
}

fn json(p: &Projeto) -> String {
    serde_json::to_string(p).unwrap()
}

/// Um projeto com nível, ambiente, índice, malha e dois móveis. Os ids voltam juntos.
struct Cenario {
    p: Projeto,
    nivel: Id<Nivel>,
    amb: Id<Ambiente>,
    indice: Id<Recurso>,
    malha: Id<ObjetoMalha>,
    movel: Id<Movel>,
    movel2: Id<Movel>,
}

fn movel_novo(ambiente: Id<Ambiente>, nome: &str) -> Movel {
    Movel {
        proximo_numero_peca: 1,
        ambiente,
        nome: nome.into(),
        posicao: Transformacao::identidade(),
        receita: None,
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![],
        numero: 0,
        bancada: None,
    }
}

fn malha_nova(ambiente: Id<Ambiente>, recurso: Id<Recurso>) -> ObjetoMalha {
    ObjetoMalha {
        credito: None,
        parametrico: None,
        ambiente,
        recurso,
        nome: "Cena do arquiteto".into(),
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
    }
}

fn cenario() -> Cenario {
    let mut p = Projeto::novo("Ponte com o arquiteto");
    let ((nivel, amb, indice, malha, movel, movel2), _) = p
        .transacao("base", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let indice = tx.inserir(Recurso {
                hash: "a".repeat(64),
                extensao: "json".into(),
                nome_original: "blocos.json".into(),
            });
            let recurso = tx.inserir(Recurso {
                hash: "b".repeat(64),
                extensao: "glb".into(),
                nome_original: "cena.glb".into(),
            });
            let malha = tx.inserir(malha_nova(amb, recurso));
            let movel = tx.inserir_movel(movel_novo(amb, "Armário A"));
            let movel2 = tx.inserir_movel(movel_novo(amb, "Armário B"));
            Ok((nivel, amb, indice, malha, movel, movel2))
        })
        .expect("base");
    Cenario {
        p,
        nivel,
        amb,
        indice,
        malha,
        movel,
        movel2,
    }
}

/// Uma remessa válida, sem malha e sem encaixe, com os blocos da marcenaria dados.
fn remessa(indice: Id<Recurso>, quantidade: u32, marcados: &[u32]) -> Remessa {
    Remessa {
        arquivo: ArquivoRecebido::novo("arquiteto.obj", 2048, "c".repeat(64)),
        data: "2026-12-30".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
        substitui: None,
        malha: None,
        deslocamento: Vetor3D::novo(0.0, 0.0, 0.0),
        encaixe: None,
        travada: false,
        indice,
        quantidade_de_blocos: quantidade,
        blocos_da_marcenaria: marcados.to_vec(),
    }
}

fn item(blocos: &[RefBloco], moveis: &[Id<Movel>]) -> ItemDaPonte {
    ItemDaPonte {
        blocos: blocos.to_vec(),
        moveis: moveis.to_vec(),
    }
}

fn justificativa(
    alvo: AlvoDaJustificativa,
    diferenca: TipoDeDiferenca,
    impressao: &str,
) -> JustificativaDaPonte {
    JustificativaDaPonte {
        alvo,
        diferenca,
        impressao: impressao.into(),
        texto: "Conferido na obra".into(),
        data: "2026-12-31".into(),
        por: "Ana".into(),
    }
}

fn aprovacao(
    remessas: Vec<RemessaAprovada>,
    moveis: Vec<MovelAprovado>,
    tolerancia_mm: f64,
) -> AprovacaoDaPonte {
    AprovacaoDaPonte {
        data: "2026-12-31".into(),
        por: "Arquiteta Exemplo".into(),
        remessas,
        tolerancia: Medida::de_mm(tolerancia_mm).expect("tolerância em mm"),
        versao_das_impressoes: 1,
        moveis,
    }
}

// 1. Ida e volta do JSON.

#[test]
fn ida_e_volta_com_as_quatro_tabelas_da_ponte() {
    let mut c = cenario();
    let (indice, movel) = (c.indice, c.movel);
    c.p.transacao("ponte", |tx| {
        let r = tx.inserir(remessa(indice, 2, &[0, 1]));
        let i = tx.inserir(item(
            &[RefBloco {
                remessa: r,
                bloco: 0,
            }],
            &[movel],
        ));
        tx.inserir(justificativa(
            AlvoDaJustificativa::Item { item: i },
            TipoDeDiferenca::FaltaFazer,
            "2 blocos",
        ));
        tx.inserir(aprovacao(
            vec![RemessaAprovada {
                remessa: r,
                nome: "arquiteto.obj".into(),
                sha256: "c".repeat(64),
            }],
            vec![],
            5.0,
        ));
        Ok(())
    })
    .expect("ponte");
    let texto = json(&c.p);
    let lido: Projeto = serde_json::from_str(&texto).expect("lê o próprio JSON");
    assert_eq!(json(&lido), texto);
    let valor: serde_json::Value = serde_json::from_str(&texto).unwrap();
    for chave in [
        "remessas",
        "itens_da_ponte",
        "justificativas_da_ponte",
        "aprovacoes_da_ponte",
    ] {
        assert!(valor.get(chave).is_some(), "falta a chave {chave}");
    }
}

#[test]
fn projeto_sem_as_tabelas_da_ponte_nao_grava_as_chaves() {
    let valor = serde_json::to_value(Projeto::novo("Sem ponte")).unwrap();
    let objeto = valor.as_object().unwrap();
    for chave in [
        "remessas",
        "itens_da_ponte",
        "justificativas_da_ponte",
        "aprovacoes_da_ponte",
    ] {
        assert!(!objeto.contains_key(chave), "não devia gravar {chave}");
    }
}

// 2. Recusas da validação.

#[test]
fn arquivo_sem_nome_e_recusado() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let mut r = remessa(indice, 2, &[]);
        r.arquivo = ArquivoRecebido {
            nome: String::new(),
            tamanho: 1,
            sha256: "c".repeat(64),
        };
        tx.inserir(r);
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { ref campo, .. } if campo == "arquivo.nome"),
        "{e:?}"
    );
}

#[test]
fn data_que_nao_e_aaaa_mm_dd_e_recusada() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let mut r = remessa(indice, 2, &[]);
        r.data = "31/12/2026".into();
        tx.inserir(r);
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { ref campo, .. } if campo == "data"),
        "{e:?}"
    );
}

#[test]
fn indice_que_nao_e_json_e_recusado() {
    let mut c = cenario();
    let malha_do_cenario = c.malha;
    let e = recusa(c.p.transacao("x", |tx| {
        let png = tx.inserir(Recurso {
            hash: "d".repeat(64),
            extensao: "png".into(),
            nome_original: "imagem.png".into(),
        });
        tx.inserir(remessa(png, 2, &[]));
        let _ = malha_do_cenario;
        Ok(())
    }));
    assert!(
        matches!(e, Erro::ValorNaoAceito { ref campo, .. } if campo == "indice"),
        "{e:?}"
    );
}

#[test]
fn duas_remessas_com_a_mesma_malha_sao_recusadas() {
    let mut c = cenario();
    let (indice, malha) = (c.indice, c.malha);
    let e = recusa(c.p.transacao("x", |tx| {
        let mut a = remessa(indice, 1, &[]);
        a.malha = Some(malha);
        let mut b = remessa(indice, 1, &[]);
        b.malha = Some(malha);
        tx.inserir(a);
        tx.inserir(b);
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { ref campo, .. } if campo == "malha"),
        "{e:?}"
    );
}

#[test]
fn deslocamento_que_nao_e_finito_e_recusado() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let mut r = remessa(indice, 1, &[]);
        r.deslocamento = Vetor3D::novo(f64::NAN, 0.0, 0.0);
        tx.inserir(r);
        Ok(())
    }));
    assert!(
        matches!(e, Erro::NumeroInvalido { ref campo, .. } if campo == "deslocamento.x"),
        "{e:?}"
    );
}

#[test]
fn encaixe_que_gira_fora_de_z_e_recusado() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let mut r = remessa(indice, 1, &[]);
        // Giro de 90 graus em torno do eixo X: é uma rotação válida, mas não só em Z.
        r.encaixe = Some(Transformacao {
            translacao: [0.0; 3],
            rotacao: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        });
        tx.inserir(r);
        Ok(())
    }));
    assert!(
        matches!(e, Erro::RotacaoInvalida { ref campo, .. } if campo == "encaixe.rotacao"),
        "{e:?}"
    );
}

#[test]
fn travada_sem_encaixe_e_recusada() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let mut r = remessa(indice, 1, &[]);
        r.travada = true;
        tx.inserir(r);
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { ref campo, .. } if campo == "travada"),
        "{e:?}"
    );
}

#[test]
fn blocos_da_marcenaria_fora_de_ordem_sao_recusados() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        tx.inserir(remessa(indice, 3, &[2, 1]));
        Ok(())
    }));
    assert!(matches!(e, Erro::ListaForaDeOrdem { .. }), "{e:?}");
}

#[test]
fn bloco_marcado_acima_da_quantidade_e_recusado() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        // Com 2 blocos, o máximo é 1: o 2 não existe.
        tx.inserir(remessa(indice, 2, &[0, 2]));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::ForaDaFaixa { ref campo, maximo, .. } if campo == "blocos_da_marcenaria[1]" && maximo == 1.0),
        "{e:?}"
    );
}

#[test]
fn remessa_que_substitui_a_si_mesma_forma_ciclo() {
    let mut c = cenario();
    let indice = c.indice;
    let ((a,), _) =
        c.p.transacao("uma remessa", |tx| {
            Ok((tx.inserir(remessa(indice, 1, &[])),))
        })
        .expect("remessa");
    let e = recusa(c.p.transacao("x", |tx| {
        tx.alterar(a, |r| r.substitui = Some(a))?;
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { ref campo, .. } if campo == "substitui"),
        "{e:?}"
    );
}

#[test]
fn item_sem_bloco_e_recusado() {
    let mut c = cenario();
    let movel = c.movel;
    let e = recusa(c.p.transacao("x", |tx| {
        tx.inserir(item(&[], &[movel]));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TabelaVazia { ref campo, .. } if campo == "blocos"),
        "{e:?}"
    );
}

#[test]
fn item_com_bloco_nao_marcado_e_recusado() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let r = tx.inserir(remessa(indice, 2, &[0]));
        tx.inserir(item(
            &[RefBloco {
                remessa: r,
                bloco: 1,
            }],
            &[],
        ));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { motivo, .. } if motivo == "o bloco não está marcado como marcenaria"),
        "{e:?}"
    );
}

#[test]
fn bloco_em_dois_itens_e_recusado() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let r = tx.inserir(remessa(indice, 1, &[0]));
        let bloco = RefBloco {
            remessa: r,
            bloco: 0,
        };
        tx.inserir(item(&[bloco], &[]));
        tx.inserir(item(&[bloco], &[]));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { motivo, .. } if motivo == "o bloco já está em um item"),
        "{e:?}"
    );
}

#[test]
fn movel_em_dois_itens_e_recusado() {
    let mut c = cenario();
    let (indice, movel) = (c.indice, c.movel);
    let e = recusa(c.p.transacao("x", |tx| {
        let r = tx.inserir(remessa(indice, 2, &[0, 1]));
        tx.inserir(item(
            &[RefBloco {
                remessa: r,
                bloco: 0,
            }],
            &[movel],
        ));
        tx.inserir(item(
            &[RefBloco {
                remessa: r,
                bloco: 1,
            }],
            &[movel],
        ));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { motivo, .. } if motivo == "o móvel já está em um item"),
        "{e:?}"
    );
}

#[test]
fn a_mais_so_vale_para_movel() {
    let mut c = cenario();
    let (indice, movel) = (c.indice, c.movel);
    let e = recusa(c.p.transacao("x", |tx| {
        let r = tx.inserir(remessa(indice, 1, &[0]));
        let i = tx.inserir(item(
            &[RefBloco {
                remessa: r,
                bloco: 0,
            }],
            &[movel],
        ));
        tx.inserir(justificativa(
            AlvoDaJustificativa::Item { item: i },
            TipoDeDiferenca::AMais,
            "sobra",
        ));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { ref campo, .. } if campo == "diferenca"),
        "{e:?}"
    );
}

#[test]
fn alvo_bloco_so_aceita_falta_fazer() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let r = tx.inserir(remessa(indice, 1, &[0]));
        tx.inserir(justificativa(
            AlvoDaJustificativa::Bloco {
                remessa: r,
                bloco: 0,
            },
            TipoDeDiferenca::Medida { eixo: Eixo::X },
            "100 mm",
        ));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { ref campo, .. } if campo == "diferenca"),
        "{e:?}"
    );
}

#[test]
fn mesma_diferenca_com_a_mesma_impressao_nao_se_repete() {
    let mut c = cenario();
    let movel = c.movel;
    let e = recusa(c.p.transacao("x", |tx| {
        tx.inserir(justificativa(
            AlvoDaJustificativa::Movel { movel },
            TipoDeDiferenca::AMais,
            "2 peças",
        ));
        tx.inserir(justificativa(
            AlvoDaJustificativa::Movel { movel },
            TipoDeDiferenca::AMais,
            "2 peças",
        ));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { motivo, .. } if motivo == "esta diferença já tem justificativa"),
        "{e:?}"
    );
}

#[test]
fn tolerancia_da_aprovacao_fora_de_0_a_1000_mm_e_recusada() {
    let mut c = cenario();
    let e = recusa(c.p.transacao("x", |tx| {
        tx.inserir(aprovacao(
            vec![RemessaAprovada {
                remessa: Id::novo(),
                nome: "arquiteto.obj".into(),
                sha256: "c".repeat(64),
            }],
            vec![],
            1001.0,
        ));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::ForaDaFaixa { ref campo, .. } if campo == "tolerancia"),
        "{e:?}"
    );
}

#[test]
fn aprovacao_sem_remessa_e_recusada() {
    let mut c = cenario();
    let e = recusa(c.p.transacao("x", |tx| {
        tx.inserir(aprovacao(vec![], vec![], 5.0));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TabelaVazia { ref campo, .. } if campo == "remessas"),
        "{e:?}"
    );
}

#[test]
fn item_que_cita_movel_que_nunca_existiu_e_recusado() {
    let mut c = cenario();
    let indice = c.indice;
    let fantasma: Id<Movel> = Id::novo();
    let e = recusa(c.p.transacao("x", |tx| {
        let r = tx.inserir(remessa(indice, 1, &[0]));
        tx.inserir(item(
            &[RefBloco {
                remessa: r,
                bloco: 0,
            }],
            &[fantasma],
        ));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::ReferenciaInexistente { ref campo, .. } if campo == "moveis[0]"),
        "{e:?}"
    );
}

// 3 e 7. Remover em cascata e desfazer.

#[test]
fn apagar_movel_tira_do_item_e_as_justificativas_dele_e_desfaz_exato() {
    let mut c = cenario();
    let (indice, m1, m2) = (c.indice, c.movel, c.movel2);
    let (r, _) =
        c.p.transacao("ponte", |tx| {
            let r = tx.inserir(remessa(indice, 2, &[0, 1]));
            tx.inserir(item(
                &[RefBloco {
                    remessa: r,
                    bloco: 0,
                }],
                &[m1, m2],
            ));
            Ok(r)
        })
        .expect("ponte");
    let i = c.p.vista().itens_da_ponte().ids().next().unwrap();
    let _ = r;
    let (_, _) =
        c.p.transacao("justificativas", |tx| {
            tx.inserir(justificativa(
                AlvoDaJustificativa::Movel { movel: m1 },
                TipoDeDiferenca::AMais,
                "1 peça",
            ));
            tx.inserir(justificativa(
                AlvoDaJustificativa::Item { item: i },
                TipoDeDiferenca::FaltaFazer,
                "item",
            ));
            Ok(())
        })
        .expect("justificativas");

    let antes = json(&c.p);
    let (_, reg) =
        c.p.transacao("apagar móvel", |tx| tx.remover_movel_em_cascata(m1))
            .expect("apagar móvel");
    let depois = json(&c.p);

    let item_depois = c.p.obter(i).expect("o item fica");
    assert_eq!(item_depois.moveis, vec![m2]);
    let justificativas: Vec<_> =
        c.p.vista()
            .justificativas_da_ponte()
            .iter()
            .map(|(_, j)| j.alvo)
            .collect();
    assert_eq!(justificativas, vec![AlvoDaJustificativa::Item { item: i }]);

    c.p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(&c.p), antes, "desfazer volta exato");
    c.p.aplicar(&reg).unwrap();
    assert_eq!(json(&c.p), depois, "refazer volta exato");
}

#[test]
fn apagar_a_malha_deixa_a_remessa_sem_imagem_e_desfaz_exato() {
    let mut c = cenario();
    let (indice, malha) = (c.indice, c.malha);
    let (r, _) =
        c.p.transacao("remessa com malha", |tx| {
            let mut r = remessa(indice, 1, &[]);
            r.malha = Some(malha);
            r.encaixe = Some(Transformacao::rotacao_z(90.0).com_translacao(500.0, 200.0, 2800.0));
            Ok(tx.inserir(r))
        })
        .expect("remessa");
    let antes = json(&c.p);
    let (_, reg) =
        c.p.transacao("apagar malha", |tx| tx.remover(malha).map(|_| ()))
            .expect("apagar malha");
    let sem_malha = c.p.obter(r).expect("remessa fica");
    assert_eq!(sem_malha.malha, None);
    assert!(sem_malha.encaixe.is_some(), "o encaixe fica");
    c.p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(&c.p), antes);
}

#[test]
fn apagar_o_ambiente_da_malha_deixa_a_remessa_sem_imagem() {
    let mut c = cenario();
    let (indice, malha, amb) = (c.indice, c.malha, c.amb);
    let (r, _) =
        c.p.transacao("remessa com malha", |tx| {
            let mut r = remessa(indice, 1, &[]);
            r.malha = Some(malha);
            r.encaixe = Some(Transformacao::identidade());
            Ok(tx.inserir(r))
        })
        .expect("remessa");
    let antes = json(&c.p);
    let (_, reg) =
        c.p.transacao("apagar ambiente", |tx| tx.remover_ambiente_em_cascata(amb))
            .expect("apagar ambiente");
    assert_eq!(c.p.obter(r).expect("remessa fica").malha, None);
    c.p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(&c.p), antes);
}

#[test]
fn remover_remessa_em_cascata_tira_so_o_bloco_dela_e_o_item_so_dela_some() {
    let mut c = cenario();
    let indice = c.indice;
    let ((r1, r2), _) =
        c.p.transacao("duas remessas", |tx| {
            let r1 = tx.inserir(remessa(indice, 2, &[0, 1]));
            let r2 = tx.inserir(remessa(indice, 1, &[0]));
            tx.inserir(item(
                &[
                    RefBloco {
                        remessa: r1,
                        bloco: 0,
                    },
                    RefBloco {
                        remessa: r2,
                        bloco: 0,
                    },
                ],
                &[],
            ));
            let so_da_r1 = tx.inserir(item(
                &[RefBloco {
                    remessa: r1,
                    bloco: 1,
                }],
                &[],
            ));
            tx.inserir(justificativa(
                AlvoDaJustificativa::Bloco {
                    remessa: r1,
                    bloco: 1,
                },
                TipoDeDiferenca::FaltaFazer,
                "bloco da r1",
            ));
            tx.inserir(justificativa(
                AlvoDaJustificativa::Item { item: so_da_r1 },
                TipoDeDiferenca::FaltaFazer,
                "item só da r1",
            ));
            Ok((r1, r2))
        })
        .expect("duas remessas");
    let antes = json(&c.p);
    let (_, reg) =
        c.p.transacao("remover r1", |tx| tx.remover_remessa_em_cascata(r1))
            .expect("remover r1");

    let itens: Vec<ItemDaPonte> =
        c.p.vista()
            .itens_da_ponte()
            .iter()
            .map(|(_, i)| i.clone())
            .collect();
    assert_eq!(itens.len(), 1, "o item só da r1 some");
    assert_eq!(
        itens[0].blocos,
        vec![RefBloco {
            remessa: r2,
            bloco: 0
        }]
    );
    assert!(
        c.p.vista()
            .justificativas_da_ponte()
            .iter()
            .next()
            .is_none(),
        "as justificativas das duas somem"
    );

    c.p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(&c.p), antes, "desfazer volta exato");
}

// 4 e 5. Malha travada.

#[test]
fn malha_travada_fica_na_posicao_do_encaixe_e_nivel_mudado_nao_a_tira_do_lugar() {
    let mut c = cenario();
    let (indice, malha, nivel) = (c.indice, c.malha, c.nivel);
    // Exemplo de conta: deslocamento (1000, 0, 0) e encaixe em 90 graus com translação (500, 200, 2800)
    // dá translação (500, 1200, 2800) e giro de 90 graus.
    let esperada = Transformacao::rotacao_z(90.0).com_translacao(500.0, 1200.0, 2800.0);
    let (r, _) =
        c.p.transacao("travar", |tx| {
            let mut r = remessa(indice, 1, &[]);
            r.malha = Some(malha);
            r.deslocamento = Vetor3D::novo(1000.0, 0.0, 0.0);
            r.encaixe = Some(Transformacao::rotacao_z(90.0).com_translacao(500.0, 200.0, 2800.0));
            r.travada = true;
            Ok(tx.inserir(r))
        })
        .expect("travar");
    assert_eq!(c.p.obter(malha).unwrap().posicao, esperada);
    assert_eq!(
        c.p.obter(r).unwrap().posicao_da_malha_na_obra(),
        Some(esperada)
    );

    // Tentar mudar a posição da malha travada termina na posição do encaixe.
    let antes = json(&c.p);
    let (_, reg_pos) =
        c.p.transacao("mexer na posição", |tx| {
            tx.alterar(malha, |m| {
                m.posicao = Transformacao::translacao(1.0, 2.0, 3.0)
            })
        })
        .expect("mexer na posição");
    assert_eq!(c.p.obter(malha).unwrap().posicao, esperada);
    c.p.aplicar(&reg_pos.inverso()).unwrap();
    assert_eq!(json(&c.p), antes);

    // Mudar a elevação do nível de 0 para 300 baixa a posição em 300, e a posição na obra não muda.
    let (_, reg_nivel) =
        c.p.transacao("elevação", |tx| tx.alterar(nivel, |n| n.elevacao = 300.0))
            .expect("elevação");
    let m = c.p.obter(malha).unwrap();
    assert_eq!(m.posicao.translacao[2], 2500.0);
    assert_eq!(
        c.p.vista().posicao_da_malha_na_obra(m).translacao[2],
        2800.0
    );
    let depois_nivel = json(&c.p);
    c.p.aplicar(&reg_nivel.inverso()).unwrap();
    assert_eq!(c.p.obter(malha).unwrap().posicao, esperada);
    c.p.aplicar(&reg_nivel).unwrap();
    assert_eq!(json(&c.p), depois_nivel, "refazer volta exato");
}

#[test]
fn mudar_o_ambiente_de_nivel_nao_tira_a_malha_travada_do_lugar() {
    let mut c = cenario();
    let (indice, malha, amb) = (c.indice, c.malha, c.amb);
    c.p.transacao("travar", |tx| {
        let mut r = remessa(indice, 1, &[]);
        r.malha = Some(malha);
        r.deslocamento = Vetor3D::novo(1000.0, 0.0, 0.0);
        r.encaixe = Some(Transformacao::rotacao_z(90.0).com_translacao(500.0, 200.0, 2800.0));
        r.travada = true;
        tx.inserir(r);
        Ok(())
    })
    .expect("travar");
    let (_, reg) =
        c.p.transacao("outro nível", |tx| {
            let alto = tx.inserir(Nivel {
                nome: "Piso 1".into(),
                elevacao: 300.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            tx.alterar(amb, |a| a.nivel = Some(alto))
        })
        .expect("outro nível");
    let m = c.p.obter(malha).unwrap();
    assert_eq!(m.posicao.translacao[2], 2500.0);
    assert_eq!(
        c.p.vista().posicao_da_malha_na_obra(m).translacao[2],
        2800.0
    );
    let depois = json(&c.p);
    c.p.aplicar(&reg.inverso()).unwrap();
    c.p.aplicar(&reg).unwrap();
    assert_eq!(json(&c.p), depois);
}

#[test]
fn malha_destravada_tem_posicao_livre() {
    let mut c = cenario();
    let (indice, malha) = (c.indice, c.malha);
    c.p.transacao("solta", |tx| {
        let mut r = remessa(indice, 1, &[]);
        r.malha = Some(malha);
        r.encaixe = Some(Transformacao::identidade());
        tx.inserir(r);
        Ok(())
    })
    .expect("solta");
    c.p.transacao("mexer", |tx| {
        tx.alterar(malha, |m| {
            m.posicao = Transformacao::translacao(10.0, 20.0, 30.0)
        })
    })
    .expect("mexer");
    assert_eq!(
        c.p.obter(malha).unwrap().posicao,
        Transformacao::translacao(10.0, 20.0, 30.0)
    );
}

// 8. Aprovação é um registro histórico.

#[test]
fn aprovacao_que_cita_movel_e_remessa_que_nao_existem_mais_vale() {
    let mut c = cenario();
    let (r, m): (Id<Remessa>, Id<Movel>) = (Id::novo(), Id::novo());
    c.p.transacao("aprovação antiga", |tx| {
        tx.inserir(aprovacao(
            vec![RemessaAprovada {
                remessa: r,
                nome: "arquiteto.obj".into(),
                sha256: "c".repeat(64),
            }],
            vec![MovelAprovado {
                movel: m,
                nome: "Armário que saiu".into(),
                numero: 7,
                impressao_de_fabricacao: "a1".into(),
                impressao_do_conferido: "b2".into(),
            }],
            5.0,
        ));
        Ok(())
    })
    .expect("a aprovação vale mesmo sem os objetos");
    assert!(c.p.validar().is_ok());
}

// 9. A conta do encaixe, sem transação.

#[test]
fn posicao_da_malha_na_obra_segue_a_conta_do_exemplo() {
    let r = Remessa {
        malha: None,
        deslocamento: Vetor3D::novo(1000.0, 0.0, 0.0),
        encaixe: Some(Transformacao::rotacao_z(90.0).com_translacao(500.0, 200.0, 2800.0)),
        ..remessa(Id::novo(), 1, &[])
    };
    assert_eq!(
        r.posicao_da_malha_na_obra(),
        Some(Transformacao::rotacao_z(90.0).com_translacao(500.0, 1200.0, 2800.0))
    );
    assert_eq!(remessa(Id::novo(), 1, &[]).posicao_da_malha_na_obra(), None);
}

#[test]
fn e_da_marcenaria_busca_os_blocos_marcados() {
    let r = remessa(Id::novo(), 5, &[1, 3]);
    assert!(r.e_da_marcenaria(1));
    assert!(r.e_da_marcenaria(3));
    assert!(!r.e_da_marcenaria(2));
    assert!(!r.e_da_marcenaria(9));
}

#[test]
fn remessa_substituida_e_remessa_da_malha_leem_o_projeto() {
    let mut c = cenario();
    let (indice, malha) = (c.indice, c.malha);
    let ((antiga, nova), _) =
        c.p.transacao("substituicao", |tx| {
            let antiga = tx.inserir(remessa(indice, 1, &[]));
            let mut nova = remessa(indice, 1, &[]);
            nova.substitui = Some(antiga);
            nova.malha = Some(malha);
            Ok((antiga, tx.inserir(nova)))
        })
        .expect("substituicao");
    assert!(c.p.remessa_substituida(antiga));
    assert!(!c.p.remessa_substituida(nova));
    assert_eq!(c.p.remessa_da_malha(malha).map(|(id, _)| id), Some(nova));
    assert!(c.p.remessa_travada_da_malha(malha).is_none());
}

// 10. Revisão da B1: desmarcar, cascata, conferência com o índice, tetos e encaixe estourado.

#[test]
fn desmarcar_bloco_tira_so_a_justificativa_dele_e_desfaz_exato() {
    let mut c = cenario();
    let indice = c.indice;
    let (r, _) =
        c.p.transacao("remessa", |tx| {
            let r = tx.inserir(remessa(indice, 2, &[0, 1]));
            tx.inserir(item(
                &[RefBloco {
                    remessa: r,
                    bloco: 0,
                }],
                &[],
            ));
            tx.inserir(justificativa(
                AlvoDaJustificativa::Bloco {
                    remessa: r,
                    bloco: 0,
                },
                TipoDeDiferenca::FaltaFazer,
                "bloco 0",
            ));
            tx.inserir(justificativa(
                AlvoDaJustificativa::Bloco {
                    remessa: r,
                    bloco: 1,
                },
                TipoDeDiferenca::FaltaFazer,
                "bloco 1",
            ));
            Ok(r)
        })
        .expect("remessa");
    let antes = json(&c.p);
    let (_, reg) =
        c.p.transacao("desmarcar o bloco 1", |tx| {
            tx.alterar(r, |x| x.blocos_da_marcenaria = vec![0])
        })
        .expect("desmarcar");
    let restam: Vec<AlvoDaJustificativa> =
        c.p.vista()
            .justificativas_da_ponte()
            .iter()
            .map(|(_, j)| j.alvo)
            .collect();
    assert_eq!(
        restam,
        vec![AlvoDaJustificativa::Bloco {
            remessa: r,
            bloco: 0
        }]
    );
    let depois = json(&c.p);
    c.p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(&c.p), antes, "desfazer volta exato");
    c.p.aplicar(&reg).unwrap();
    assert_eq!(json(&c.p), depois, "refazer volta exato");
}

#[test]
fn justificativa_escrita_agora_para_bloco_nao_marcado_e_recusada_e_nao_some() {
    let mut c = cenario();
    let indice = c.indice;
    let (r, _) =
        c.p.transacao("remessa", |tx| Ok(tx.inserir(remessa(indice, 2, &[0]))))
            .expect("remessa");
    let e = recusa(c.p.transacao("justificativa para o bloco 1", |tx| {
        tx.inserir(justificativa(
            AlvoDaJustificativa::Bloco {
                remessa: r,
                bloco: 1,
            },
            TipoDeDiferenca::FaltaFazer,
            "bloco 1",
        ));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::TextoInvalido { ref campo, .. } if campo == "alvo"),
        "{e:?}"
    );
}

#[test]
fn remover_remessa_com_malha_travada_tira_a_malha_do_projeto_e_desfaz_exato() {
    let mut c = cenario();
    let (indice, malha) = (c.indice, c.malha);
    let (r, _) =
        c.p.transacao("travar", |tx| {
            let mut r = remessa(indice, 1, &[]);
            r.malha = Some(malha);
            r.encaixe = Some(Transformacao::rotacao_z(90.0).com_translacao(500.0, 200.0, 2800.0));
            r.travada = true;
            Ok(tx.inserir(r))
        })
        .expect("travar");
    let antes = json(&c.p);
    let (_, reg) =
        c.p.transacao("remover a remessa", |tx| tx.remover_remessa_em_cascata(r))
            .expect("remover a remessa");
    assert!(c.p.obter(malha).is_none(), "a malha sai com a remessa");
    let depois = json(&c.p);
    c.p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(&c.p), antes, "desfazer volta exato");
    c.p.aplicar(&reg).unwrap();
    assert_eq!(json(&c.p), depois, "refazer volta exato");
}

#[test]
fn remover_remessa_do_meio_da_cadeia_passa_a_substituicao_para_a_de_cima() {
    let mut c = cenario();
    let indice = c.indice;
    let ((r1, r2, r3), _) =
        c.p.transacao("cadeia 1 <- 2 <- 3", |tx| {
            let r1 = tx.inserir(remessa(indice, 1, &[]));
            let mut segunda = remessa(indice, 1, &[]);
            segunda.substitui = Some(r1);
            let r2 = tx.inserir(segunda);
            let mut terceira = remessa(indice, 1, &[]);
            terceira.substitui = Some(r2);
            let r3 = tx.inserir(terceira);
            Ok((r1, r2, r3))
        })
        .expect("cadeia");
    let antes = json(&c.p);
    let (_, reg) =
        c.p.transacao("remover a do meio", |tx| tx.remover_remessa_em_cascata(r2))
            .expect("remover a do meio");
    assert_eq!(c.p.obter(r3).unwrap().substitui, Some(r1));
    assert!(c.p.remessa_substituida(r1));
    let depois = json(&c.p);
    c.p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(&c.p), antes, "desfazer volta exato");
    c.p.aplicar(&reg).unwrap();
    assert_eq!(json(&c.p), depois, "refazer volta exato");
}

#[test]
fn remover_a_substituida_deixa_a_que_substituia_sem_substituicao() {
    let mut c = cenario();
    let indice = c.indice;
    let ((r1, r2), _) =
        c.p.transacao("1 <- 2", |tx| {
            let r1 = tx.inserir(remessa(indice, 1, &[]));
            let mut segunda = remessa(indice, 1, &[]);
            segunda.substitui = Some(r1);
            Ok((r1, tx.inserir(segunda)))
        })
        .expect("par");
    let antes = json(&c.p);
    let (_, reg) =
        c.p.transacao("remover a 1", |tx| tx.remover_remessa_em_cascata(r1))
            .expect("remover a 1");
    assert_eq!(c.p.obter(r2).unwrap().substitui, None);
    let depois = json(&c.p);
    c.p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(&c.p), antes, "desfazer volta exato");
    c.p.aplicar(&reg).unwrap();
    assert_eq!(json(&c.p), depois, "refazer volta exato");
}

/// Um bloco do índice da remessa, com os textos e o contorno de exemplo.
fn bloco_do_indice(no: u32, pai: Option<u32>) -> BlocoDoArquiteto {
    BlocoDoArquiteto {
        no,
        pai,
        nome: format!("Bloco {no}"),
        guid: None,
        definicao: None,
        etiqueta: None,
        material: None,
        contorno: vec![
            PontoPlanta { x: 0.0, y: 0.0 },
            PontoPlanta { x: 100.0, y: 0.0 },
            PontoPlanta { x: 100.0, y: 50.0 },
        ],
        z_min: 0.0,
        z_max: 700.0,
        triangulos: 12,
        impressao: "a1b2".into(),
    }
}

/// Três blocos em cadeia: 0 contém 1, e 1 contém 2 (o neto está dentro do avô).
fn cadeia_de_tres() -> IndiceDeBlocos {
    IndiceDeBlocos::novo(vec![
        bloco_do_indice(10, None),
        bloco_do_indice(11, Some(0)),
        bloco_do_indice(12, Some(1)),
    ])
    .expect("cadeia válida")
}

#[test]
fn conferir_com_indice_aceita_a_remessa_que_confere() {
    let indice = cadeia_de_tres();
    assert_eq!(
        remessa(Id::novo(), 3, &[1]).conferir_com_indice(&indice),
        Ok(())
    );
}

#[test]
fn conferir_com_indice_recusa_quantidade_diferente() {
    let indice = cadeia_de_tres();
    let e = remessa(Id::novo(), 2, &[])
        .conferir_com_indice(&indice)
        .expect_err("a quantidade não é a do índice");
    assert_eq!(
        e,
        ErroDoIndice::Invalido {
            bloco: None,
            motivo: "a quantidade de blocos não é a da remessa",
        }
    );
}

#[test]
fn conferir_com_indice_recusa_neto_marcado_com_o_avo() {
    let indice = cadeia_de_tres();
    let e = remessa(Id::novo(), 3, &[0, 2])
        .conferir_com_indice(&indice)
        .expect_err("o neto marcado dentro do avô marcado");
    assert_eq!(
        e,
        ErroDoIndice::Invalido {
            bloco: Some(2),
            motivo: "bloco marcado dentro de outro marcado",
        }
    );
}

#[test]
fn encaixe_que_estoura_com_o_deslocamento_e_recusado() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        let mut r = remessa(indice, 1, &[]);
        // Cada parte é finita; a soma com o deslocamento estoura.
        r.deslocamento = Vetor3D::novo(1e308, 0.0, 0.0);
        r.encaixe = Some(Transformacao::translacao(1e308, 0.0, 0.0));
        tx.inserir(r);
        Ok(())
    }));
    assert!(
        matches!(e, Erro::NumeroInvalido { ref campo, .. } if campo == "encaixe"),
        "{e:?}"
    );
}

#[test]
fn duzentas_e_uma_remessas_sao_recusadas() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("muitas", |tx| {
        for _ in 0..201 {
            tx.inserir(remessa(indice, 1, &[]));
        }
        Ok(())
    }));
    assert!(
        matches!(e, Erro::ListaGrandeDemais { ref campo, .. } if campo == "remessas"),
        "{e:?}"
    );
}

#[test]
fn duzentas_remessas_sao_aceitas() {
    let mut c = cenario();
    let indice = c.indice;
    c.p.transacao("duzentas", |tx| {
        for _ in 0..200 {
            tx.inserir(remessa(indice, 1, &[]));
        }
        Ok(())
    })
    .expect("200 remessas valem");
}

#[test]
fn quantidade_de_blocos_de_100001_e_recusada() {
    let mut c = cenario();
    let indice = c.indice;
    let e = recusa(c.p.transacao("x", |tx| {
        tx.inserir(remessa(indice, 100_001, &[]));
        Ok(())
    }));
    assert!(
        matches!(e, Erro::ForaDaFaixa { ref campo, .. } if campo == "quantidade_de_blocos"),
        "{e:?}"
    );
}

#[test]
fn malha_travada_em_ambiente_sem_nivel_fica_no_encaixe_quando_entra_nivel_mais_baixo() {
    let mut c = cenario();
    let (indice, malha, amb) = (c.indice, c.malha, c.amb);
    let encaixe = Transformacao::rotacao_z(90.0).com_translacao(500.0, 200.0, 2800.0);
    c.p.transacao("travar sem nível", |tx| {
        tx.alterar(amb, |a| a.nivel = None)?;
        let mut r = remessa(indice, 1, &[]);
        r.malha = Some(malha);
        r.encaixe = Some(encaixe);
        r.travada = true;
        tx.inserir(r);
        Ok(())
    })
    .expect("travar sem nível");
    assert_eq!(c.p.obter(malha).unwrap().posicao, encaixe);

    // Entra um nível mais baixo que o Térreo (elevação 0): a cota do ambiente vira -300.
    c.p.transacao("nível mais baixo", |tx| {
        tx.inserir(Nivel {
            nome: "Subsolo".into(),
            elevacao: -300.0,
            pe_direito: 2700.0,
            ordem: 1,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("nível mais baixo");
    let m = c.p.obter(malha).unwrap();
    assert_eq!(m.posicao.translacao[2], 3100.0);
    assert_eq!(c.p.vista().posicao_da_malha_na_obra(m), encaixe);
}

fn parte(no: usize) -> ParteDaMalha {
    ParteDaMalha { no, corpo: None }
}

fn quarentena_de(codigo: &str) -> Quarentena {
    Quarentena {
        codigos: vec![codigo.into()],
    }
}

/// Um recurso novo, para trocar o arquivo da malha. Volta o id.
fn recurso_novo(p: &mut Projeto, letra: &str) -> Id<Recurso> {
    let (r, _) = p
        .transacao("recurso novo", |tx| {
            Ok(tx.inserir(Recurso {
                hash: letra.repeat(64),
                extensao: "glb".into(),
                nome_original: "outra.glb".into(),
            }))
        })
        .expect("recurso novo");
    r
}

/// Uma remessa que mostra a malha do cenário (o modelo do arquiteto). Volta o id dela.
fn remessa_na_malha(c: &mut Cenario) -> Id<Remessa> {
    let (indice, malha) = (c.indice, c.malha);
    let (r, _) =
        c.p.transacao("remessa na malha", |tx| {
            let mut r = remessa(indice, 1, &[]);
            r.malha = Some(malha);
            Ok(tx.inserir(r))
        })
        .expect("remessa na malha");
    r
}

/// Uma mudança na malha do cenário que a rede tem que recusar: a transação sai com o erro da
/// referência e o projeto fica como estava.
fn recusada(c: &mut Cenario, f: impl FnOnce(&mut ObjetoMalha)) {
    let malha = c.malha;
    let antes = json(&c.p);
    let erro = recusa(c.p.transacao("mudança recusada", |tx| tx.alterar(malha, f)));
    assert_eq!(erro, Erro::ReferenciaDoArquiteto { malha });
    assert_eq!(json(&c.p), antes, "a transação recusada não muda o projeto");
}

#[test]
fn a_rede_recusa_cada_campo_que_a_conferencia_le() {
    let mut c = cenario();
    remessa_na_malha(&mut c);
    let novo = recurso_novo(&mut c.p, "d");
    recusada(&mut c, |m| m.recurso = novo);
    recusada(&mut c, |m| m.mm_por_unidade = None);
    recusada(&mut c, |m| m.partes_ocultas = vec![parte(0)]);
    recusada(&mut c, |m| m.quarentena = Some(quarentena_de("B1")));
    recusada(&mut c, |m| m.partes_em_quarentena = vec![parte(0)]);
}

#[test]
fn a_rede_recusa_parte_nova_em_quarentena_mesmo_com_outra_ja_la() {
    let mut c = cenario();
    let malha = c.malha;
    c.p.transacao("quarentena antes da remessa", |tx| {
        tx.alterar(malha, |m| {
            m.quarentena = Some(quarentena_de("B1"));
            m.partes_em_quarentena = vec![parte(0)];
        })
    })
    .expect("quarentena antes da remessa");
    remessa_na_malha(&mut c);
    recusada(&mut c, |m| m.partes_em_quarentena.push(parte(1)));
    // Tirar uma parte da quarentena passa.
    c.p.transacao("tirar parte da quarentena", |tx| {
        tx.alterar(malha, |m| m.partes_em_quarentena.clear())
    })
    .expect("tirar da quarentena passa");
}

#[test]
fn a_rede_aceita_o_que_a_conferencia_nao_le() {
    let mut c = cenario();
    let (malha, nivel) = (c.malha, c.nivel);
    remessa_na_malha(&mut c);
    let novo_recurso = recurso_novo(&mut c.p, "d");
    let (outro_ambiente, _) =
        c.p.transacao("outro ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 2,
            }))
        })
        .expect("outro ambiente");
    c.p.transacao("nome", |tx| {
        tx.alterar(malha, |m| m.nome = "Cena nova".into())
    })
    .expect("nome");
    c.p.transacao("ambiente", |tx| {
        tx.alterar(malha, |m| m.ambiente = outro_ambiente)
    })
    .expect("ambiente");
    c.p.transacao("posicao", |tx| {
        tx.alterar(malha, |m| {
            m.posicao = Transformacao::translacao(1.0, 2.0, 3.0)
        })
    })
    .expect("posicao");
    c.p.transacao("laudo", |tx| {
        tx.alterar(malha, |m| {
            m.laudo = Some(ChaveDoLaudo {
                hash_recurso: "b".repeat(64),
                mm_por_unidade: 1000.0,
                versao_regras: 1,
            })
        })
    })
    .expect("laudo");
    c.p.transacao("arquivo original", |tx| {
        tx.alterar(malha, |m| {
            m.arquivo_original = Some(ArquivoRecebido::novo("orig.obj", 10, "e".repeat(64)))
        })
    })
    .expect("arquivo original");
    c.p.transacao("recurso original", |tx| {
        tx.alterar(malha, |m| m.recurso_original = Some(novo_recurso))
    })
    .expect("recurso original");
    c.p.transacao("liberar pela pessoa", |tx| {
        tx.alterar(malha, |m| m.liberado_pela_pessoa = true)
    })
    .expect("liberar");
}

#[test]
fn importar_com_quarentena_na_mesma_transacao_passa_e_tirar_depois_tambem() {
    let mut c = cenario();
    let (amb, indice) = (c.amb, c.indice);
    let recurso = c.p.obter(c.malha).unwrap().recurso;
    let ((malha, r), _) =
        c.p.transacao("importar com quarentena", |tx| {
            let mut m = malha_nova(amb, recurso);
            m.quarentena = Some(quarentena_de("B2"));
            let malha = tx.inserir(m);
            let mut r = remessa(indice, 1, &[]);
            r.malha = Some(malha);
            Ok((malha, tx.inserir(r)))
        })
        .expect("importar com quarentena");
    assert!(c.p.obter(malha).unwrap().quarentena.is_some());
    assert!(c.p.obter(r).is_some());
    c.p.transacao("tirar da quarentena", |tx| {
        tx.alterar(malha, |m| m.quarentena = None)
    })
    .expect("tirar da quarentena passa");
    c.p.transacao("liberar", |tx| {
        tx.alterar(malha, |m| m.liberado_pela_pessoa = true)
    })
    .expect("liberar passa");
}

#[test]
fn desfazer_e_refazer_passam_mesmo_o_que_a_mudanca_recusaria() {
    let mut c = cenario();
    let (amb, indice) = (c.amb, c.indice);
    let recurso = c.p.obter(c.malha).unwrap().recurso;
    let (malha, _) =
        c.p.transacao("importar com quarentena", |tx| {
            let mut m = malha_nova(amb, recurso);
            m.quarentena = Some(quarentena_de("B2"));
            let malha = tx.inserir(m);
            let mut r = remessa(indice, 1, &[]);
            r.malha = Some(malha);
            tx.inserir(r);
            Ok(malha)
        })
        .expect("importar com quarentena");
    let (_, reg) =
        c.p.transacao("tirar da quarentena", |tx| {
            tx.alterar(malha, |m| m.quarentena = None)
        })
        .expect("tirar da quarentena");
    let depois = json(&c.p);
    // Desfazer põe a quarentena de volta (None -> Some), o que a mudança da pessoa recusaria.
    c.p.aplicar(&reg.inverso()).expect("desfazer passa");
    assert!(c.p.obter(malha).unwrap().quarentena.is_some());
    c.p.aplicar(&reg).expect("refazer passa");
    assert_eq!(json(&c.p), depois);
}

#[test]
fn malha_que_nao_e_referencia_muda_a_vontade() {
    let mut c = cenario();
    let malha = c.malha;
    let novo = recurso_novo(&mut c.p, "d");
    c.p.transacao("mexer na malha livre", |tx| {
        tx.alterar(malha, |m| {
            m.recurso = novo;
            m.mm_por_unidade = None;
            m.partes_ocultas = vec![parte(0)];
            m.quarentena = Some(quarentena_de("B1"));
            m.partes_em_quarentena = vec![parte(1)];
        })
    })
    .expect("malha que não é referência muda à vontade");
}

#[test]
fn trocar_a_malha_da_remessa_deixa_a_antiga_livre() {
    let mut c = cenario();
    let (amb, malha) = (c.amb, c.malha);
    let r = remessa_na_malha(&mut c);
    let recurso = c.p.obter(malha).unwrap().recurso;
    let novo = recurso_novo(&mut c.p, "d");
    c.p.transacao("trocar a malha da remessa", |tx| {
        let nova = tx.inserir(malha_nova(amb, recurso));
        tx.alterar(r, |r| r.malha = Some(nova))?;
        Ok(nova)
    })
    .expect("trocar a malha da remessa");
    c.p.transacao("mexer na malha antiga", |tx| {
        tx.alterar(malha, |m| m.recurso = novo)
    })
    .expect("a antiga, já sem remessa, muda à vontade");
}

// 9. Desmarcar e blocos ligados a móveis (o passo de desfazer fica no editor).

#[test]
fn desmarcar_tira_o_bloco_da_lista_e_o_item_de_um_bloco_sai() {
    let mut c = cenario();
    let (indice, m1) = (c.indice, c.movel);
    let (r, _) =
        c.p.transacao("ponte", |tx| {
            let r = tx.inserir(remessa(indice, 3, &[0, 1]));
            tx.inserir(item(
                &[RefBloco {
                    remessa: r,
                    bloco: 0,
                }],
                &[m1],
            ));
            Ok(r)
        })
        .expect("ponte");
    c.p.transacao("desmarcar", |tx| tx.desmarcar_bloco(r, 0))
        .expect("desmarcar");
    let v = c.p.vista();
    assert_eq!(v.remessas().obter(r).unwrap().blocos_da_marcenaria, vec![1]);
    assert_eq!(v.itens_da_ponte().ids().count(), 0);
}

#[test]
fn desmarcar_tira_o_bloco_do_item_de_dois_e_o_item_fica_com_o_outro() {
    let mut c = cenario();
    let (indice, m1) = (c.indice, c.movel);
    let (r, _) =
        c.p.transacao("ponte", |tx| {
            let r = tx.inserir(remessa(indice, 3, &[0, 1]));
            tx.inserir(item(
                &[
                    RefBloco {
                        remessa: r,
                        bloco: 0,
                    },
                    RefBloco {
                        remessa: r,
                        bloco: 1,
                    },
                ],
                &[m1],
            ));
            Ok(r)
        })
        .expect("ponte");
    c.p.transacao("desmarcar", |tx| tx.desmarcar_bloco(r, 0))
        .expect("desmarcar");
    let v = c.p.vista();
    assert_eq!(v.remessas().obter(r).unwrap().blocos_da_marcenaria, vec![1]);
    let (_, it) = v.itens_da_ponte().iter().next().expect("o item continua");
    assert_eq!(
        it.blocos,
        vec![RefBloco {
            remessa: r,
            bloco: 1
        }]
    );
    assert_eq!(it.moveis, vec![m1]);
}

#[test]
fn blocos_ligados_a_moveis_conta_so_os_itens_que_sairiam() {
    let mut c = cenario();
    let (indice, m1, m2) = (c.indice, c.movel, c.movel2);
    let (r, _) =
        c.p.transacao("ponte", |tx| {
            let r = tx.inserir(remessa(indice, 3, &[0, 1, 2]));
            tx.inserir(item(
                &[RefBloco {
                    remessa: r,
                    bloco: 0,
                }],
                &[m1],
            ));
            tx.inserir(item(
                &[
                    RefBloco {
                        remessa: r,
                        bloco: 1,
                    },
                    RefBloco {
                        remessa: r,
                        bloco: 2,
                    },
                ],
                &[m2],
            ));
            Ok(r)
        })
        .expect("ponte");
    let v = c.p.vista();
    assert_eq!(v.blocos_ligados_a_moveis(r, 0), 1);
    assert_eq!(v.blocos_ligados_a_moveis(r, 1), 0);
}
