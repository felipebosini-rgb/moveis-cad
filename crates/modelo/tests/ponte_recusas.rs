//! Recusas da ponte com o arquiteto (B1d): cada tabela parte de um cenário válido, aplica UMA mudança e confere que a
//! transação é recusada, com o erro citando o objeto e o campo certos. Os limites no máximo são aceitos (teste à
//! parte). Dados inventados.

use modelo::{
    AlvoDaJustificativa, Ambiente, AprovacaoDaPonte, ArquivoRecebido, BlocoDoArquiteto, Erro,
    ErroDoIndice, Id, IdQualquer, IndiceDeBlocos, ItemDaPonte, JustificativaDaPonte, Medida, Movel,
    MovelAprovado, Nivel, PontoPlanta, Projeto, Recurso, RefBloco, Remessa, RemessaAprovada,
    TipoDeDiferenca, Tx, Vetor3D,
};

/// Uma mudança sobre a transação: recebe os ids do cenário válido.
type Mudanca = fn(&mut Tx<'_>, Ids) -> Result<(), Erro>;

/// O que se espera do erro: a variante, o campo e quem pode aparecer como objeto.
struct Esperado {
    variante: &'static str,
    campo: &'static str,
    quem: fn(&Ids) -> Vec<IdQualquer>,
}

fn esperado(
    variante: &'static str,
    campo: &'static str,
    quem: fn(&Ids) -> Vec<IdQualquer>,
) -> Esperado {
    Esperado {
        variante,
        campo,
        quem,
    }
}

/// Os ids do cenário válido. `nova` é um id que não está na base: a transação o insere com `inserir_com_id`.
#[derive(Clone, Copy)]
struct Ids {
    indice: Id<Recurso>,
    movel: Id<Movel>,
    movel2: Id<Movel>,
    /// Remessa com 3 blocos, marcados [0, 1]: o bloco 2 existe e não está marcado.
    a: Id<Remessa>,
    /// Segunda remessa, de 1 bloco, sem substituição.
    b: Id<Remessa>,
    nova: Id<Remessa>,
    item: Id<ItemDaPonte>,
    justificativa: Id<JustificativaDaPonte>,
    aprovacao: Id<AprovacaoDaPonte>,
}

struct Base {
    p: Projeto,
    ids: Ids,
}

fn so_a(i: &Ids) -> Vec<IdQualquer> {
    vec![IdQualquer::de(i.a)]
}

fn a_ou_b(i: &Ids) -> Vec<IdQualquer> {
    vec![IdQualquer::de(i.a), IdQualquer::de(i.b)]
}

fn b_ou_nova(i: &Ids) -> Vec<IdQualquer> {
    vec![IdQualquer::de(i.b), IdQualquer::de(i.nova)]
}

fn so_item(i: &Ids) -> Vec<IdQualquer> {
    vec![IdQualquer::de(i.item)]
}

fn so_justificativa(i: &Ids) -> Vec<IdQualquer> {
    vec![IdQualquer::de(i.justificativa)]
}

fn so_aprovacao(i: &Ids) -> Vec<IdQualquer> {
    vec![IdQualquer::de(i.aprovacao)]
}

fn movel_novo(ambiente: Id<Ambiente>, nome: &str) -> Movel {
    Movel {
        proximo_numero_peca: 1,
        ambiente,
        nome: nome.into(),
        posicao: modelo::Transformacao::identidade(),
        receita: None,
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![],
        numero: 0,
        bancada: None,
    }
}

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

fn ra(remessa: Id<Remessa>) -> RemessaAprovada {
    RemessaAprovada {
        remessa,
        nome: "arquiteto.obj".into(),
        sha256: "c".repeat(64),
    }
}

fn ma(movel: Id<Movel>, fabricacao: &str, conferido: &str) -> MovelAprovado {
    MovelAprovado {
        movel,
        nome: "Armário B".into(),
        numero: 2,
        impressao_de_fabricacao: fabricacao.into(),
        impressao_do_conferido: conferido.into(),
    }
}

fn aprovacao(remessas: Vec<RemessaAprovada>, moveis: Vec<MovelAprovado>) -> AprovacaoDaPonte {
    AprovacaoDaPonte {
        data: "2026-12-31".into(),
        por: "Arquiteta Exemplo".into(),
        remessas,
        tolerancia: Medida::de_mm(5.0).expect("tolerância em mm"),
        versao_das_impressoes: 1,
        moveis,
    }
}

/// Um projeto válido com a ponte inteira: remessa `a` (3 blocos, marcados [0, 1]), remessa `b`, item (bloco 0 de `a`
/// e o móvel `movel`), justificativa do item e aprovação de `a` com o móvel `movel2`.
fn base() -> Base {
    let mut p = Projeto::novo("Ponte com o arquiteto: recusas");
    let (ids, _) = p
        .transacao("base", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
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
            let movel = tx.inserir_movel(movel_novo(ambiente, "Armário A"));
            let movel2 = tx.inserir_movel(movel_novo(ambiente, "Armário B"));
            let a = tx.inserir(remessa(indice, 3, &[0, 1]));
            let b = tx.inserir(remessa(indice, 1, &[0]));
            let item = tx.inserir(ItemDaPonte {
                blocos: vec![RefBloco {
                    remessa: a,
                    bloco: 0,
                }],
                moveis: vec![movel],
            });
            let justificativa = tx.inserir(justificativa(
                AlvoDaJustificativa::Item { item },
                TipoDeDiferenca::FaltaFazer,
                "1 bloco",
            ));
            let aprovacao = tx.inserir(aprovacao(vec![ra(a)], vec![ma(movel2, "a2", "b2")]));
            Ok(Ids {
                indice,
                movel,
                movel2,
                a,
                b,
                nova: Id::novo(),
                item,
                justificativa,
                aprovacao,
            })
        })
        .expect("cenário válido da ponte");
    Base { p, ids }
}

/// O objeto, o campo e o nome da variante de um erro que leva objeto e campo.
fn objeto_campo_e_variante(e: &Erro) -> Option<(IdQualquer, String, &'static str)> {
    match e {
        Erro::TextoInvalido { objeto, campo, .. } => {
            Some((*objeto, campo.clone(), "TextoInvalido"))
        }
        Erro::ReferenciaInexistente { objeto, campo, .. } => {
            Some((*objeto, campo.clone(), "ReferenciaInexistente"))
        }
        Erro::ForaDaFaixa { objeto, campo, .. } => Some((*objeto, campo.clone(), "ForaDaFaixa")),
        Erro::TabelaVazia { objeto, campo, .. } => Some((*objeto, campo.clone(), "TabelaVazia")),
        Erro::ElementoRepetido { objeto, campo, .. } => {
            Some((*objeto, campo.clone(), "ElementoRepetido"))
        }
        Erro::ValorNaoAceito { objeto, campo, .. } => {
            Some((*objeto, campo.clone(), "ValorNaoAceito"))
        }
        _ => None,
    }
}

/// Cada caso: parte do cenário válido, aplica a mudança e confere a recusa (variante, campo e objeto).
fn recusas(tabela: &str, casos: &[(&str, Mudanca, Esperado)]) {
    for (nome, mudanca, esperado) in casos {
        let Base { mut p, ids } = base();
        p.validar().unwrap_or_else(|e| {
            panic!("{tabela} / {nome}: o cenário sem a mudança devia ser válido: {e:?}")
        });
        let erro = match p.transacao(nome, |tx| mudanca(tx, ids)) {
            Err(e) => e,
            Ok(_) => panic!("{tabela} / {nome}: a transação devia ser recusada"),
        };
        let (objeto, campo, variante) = objeto_campo_e_variante(&erro)
            .unwrap_or_else(|| panic!("{tabela} / {nome}: erro sem objeto nem campo: {erro:?}"));
        assert_eq!(variante, esperado.variante, "{tabela} / {nome}: {erro:?}");
        assert_eq!(
            campo.as_str(),
            esperado.campo,
            "{tabela} / {nome}: {erro:?}"
        );
        assert!(
            (esperado.quem)(&ids).contains(&objeto),
            "{tabela} / {nome}: o erro cita o objeto errado: {erro:?}"
        );
    }
}

#[test]
fn remessa_recusada_no_campo_e_no_objeto_certos() {
    let casos: &[(&str, Mudanca, Esperado)] = &[
        (
            "sha256 do arquivo com 63 caracteres",
            |tx, i| tx.alterar(i.a, |r| r.arquivo.sha256 = "c".repeat(63)),
            esperado("TextoInvalido", "arquivo.sha256", so_a),
        ),
        (
            "de_quem com 201 caracteres",
            |tx, i| tx.alterar(i.a, |r| r.de_quem = "a".repeat(201)),
            esperado("TextoInvalido", "de_quem", so_a),
        ),
        (
            "observacao com 2.001 caracteres",
            |tx, i| tx.alterar(i.a, |r| r.observacao = "a".repeat(2001)),
            esperado("TextoInvalido", "observacao", so_a),
        ),
        (
            "indice que não existe",
            |tx, i| tx.alterar(i.a, |r| r.indice = Id::novo()),
            esperado("ReferenciaInexistente", "indice", so_a),
        ),
        (
            "malha que não existe",
            |tx, i| tx.alterar(i.a, |r| r.malha = Some(Id::novo())),
            esperado("ReferenciaInexistente", "malha", so_a),
        ),
        (
            "A substitui B e B substitui A",
            |tx, i| {
                tx.alterar(i.a, |r| r.substitui = Some(i.b))?;
                tx.alterar(i.b, |r| r.substitui = Some(i.a))
            },
            esperado("TextoInvalido", "substitui", a_ou_b),
        ),
        (
            "duas remessas substituindo a mesma",
            |tx, i| {
                tx.alterar(i.b, |r| r.substitui = Some(i.a))?;
                let mut nova = remessa(i.indice, 1, &[]);
                nova.substitui = Some(i.a);
                tx.inserir_com_id(i.nova, nova)
            },
            esperado("TextoInvalido", "substitui", b_ou_nova),
        ),
    ];
    recusas("Remessa", casos);
}

#[test]
fn item_recusado_no_campo_e_no_objeto_certos() {
    let casos: &[(&str, Mudanca, Esperado)] = &[
        (
            "remessa que não existe",
            |tx, i| {
                tx.alterar(i.item, |it| {
                    it.blocos = vec![RefBloco {
                        remessa: Id::novo(),
                        bloco: 0,
                    }]
                })
            },
            esperado("ReferenciaInexistente", "blocos[0]", so_item),
        ),
        (
            "bloco igual à quantidade",
            |tx, i| {
                tx.alterar(i.item, |it| {
                    it.blocos = vec![RefBloco {
                        remessa: i.a,
                        bloco: 3,
                    }]
                })
            },
            esperado("ForaDaFaixa", "blocos[0]", so_item),
        ),
        (
            "o mesmo bloco duas vezes no mesmo item",
            |tx, i| {
                tx.alterar(i.item, |it| {
                    it.blocos = vec![
                        RefBloco {
                            remessa: i.a,
                            bloco: 0,
                        },
                        RefBloco {
                            remessa: i.a,
                            bloco: 0,
                        },
                    ]
                })
            },
            esperado("TextoInvalido", "blocos[1]", so_item),
        ),
        (
            "o mesmo móvel duas vezes no mesmo item",
            |tx, i| tx.alterar(i.item, |it| it.moveis = vec![i.movel, i.movel]),
            esperado("TextoInvalido", "moveis[1]", so_item),
        ),
    ];
    recusas("Item", casos);
}

#[test]
fn justificativa_recusada_no_campo_e_no_objeto_certos() {
    let casos: &[(&str, Mudanca, Esperado)] = &[
        (
            "item que nunca existiu",
            |tx, i| {
                tx.alterar(i.justificativa, |j| {
                    j.alvo = AlvoDaJustificativa::Item { item: Id::novo() }
                })
            },
            esperado("ReferenciaInexistente", "alvo", so_justificativa),
        ),
        (
            "móvel que nunca existiu",
            |tx, i| {
                tx.alterar(i.justificativa, |j| {
                    j.alvo = AlvoDaJustificativa::Movel { movel: Id::novo() }
                })
            },
            esperado("ReferenciaInexistente", "alvo", so_justificativa),
        ),
        (
            "remessa que nunca existiu",
            |tx, i| {
                tx.alterar(i.justificativa, |j| {
                    j.alvo = AlvoDaJustificativa::Bloco {
                        remessa: Id::novo(),
                        bloco: 0,
                    }
                })
            },
            esperado("ReferenciaInexistente", "alvo", so_justificativa),
        ),
        (
            "bloco igual à quantidade",
            |tx, i| {
                tx.alterar(i.justificativa, |j| {
                    j.alvo = AlvoDaJustificativa::Bloco {
                        remessa: i.a,
                        bloco: 3,
                    }
                })
            },
            esperado("ForaDaFaixa", "alvo", so_justificativa),
        ),
        (
            "bloco não marcado",
            |tx, i| {
                tx.alterar(i.justificativa, |j| {
                    j.alvo = AlvoDaJustificativa::Bloco {
                        remessa: i.a,
                        bloco: 2,
                    }
                })
            },
            esperado("TextoInvalido", "alvo", so_justificativa),
        ),
        (
            "impressão vazia",
            |tx, i| tx.alterar(i.justificativa, |j| j.impressao = String::new()),
            esperado("TextoInvalido", "impressao", so_justificativa),
        ),
        (
            "impressão com 65 caracteres",
            |tx, i| tx.alterar(i.justificativa, |j| j.impressao = "a".repeat(65)),
            esperado("TextoInvalido", "impressao", so_justificativa),
        ),
        (
            "texto vazio",
            |tx, i| tx.alterar(i.justificativa, |j| j.texto = String::new()),
            esperado("TextoInvalido", "texto", so_justificativa),
        ),
        (
            "texto com 2.001 caracteres",
            |tx, i| tx.alterar(i.justificativa, |j| j.texto = "a".repeat(2001)),
            esperado("TextoInvalido", "texto", so_justificativa),
        ),
        (
            "por com 201 caracteres",
            |tx, i| tx.alterar(i.justificativa, |j| j.por = "a".repeat(201)),
            esperado("TextoInvalido", "por", so_justificativa),
        ),
        (
            "data 2026-13-01",
            |tx, i| tx.alterar(i.justificativa, |j| j.data = "2026-13-01".into()),
            esperado("TextoInvalido", "data", so_justificativa),
        ),
    ];
    recusas("Justificativa", casos);
}

#[test]
fn aprovacao_recusada_no_campo_e_no_objeto_certos() {
    let casos: &[(&str, Mudanca, Esperado)] = &[
        (
            "data no formato 31/12/2026",
            |tx, i| tx.alterar(i.aprovacao, |ap| ap.data = "31/12/2026".into()),
            esperado("TextoInvalido", "data", so_aprovacao),
        ),
        (
            "por vazio",
            |tx, i| tx.alterar(i.aprovacao, |ap| ap.por = String::new()),
            esperado("TextoInvalido", "por", so_aprovacao),
        ),
        (
            "remessa repetida",
            |tx, i| tx.alterar(i.aprovacao, |ap| ap.remessas = vec![ra(i.a), ra(i.a)]),
            esperado("ElementoRepetido", "remessas", so_aprovacao),
        ),
        (
            "móvel repetido",
            |tx, i| {
                tx.alterar(i.aprovacao, |ap| {
                    ap.moveis = vec![ma(i.movel2, "a2", "b2"), ma(i.movel2, "a2", "b2")]
                })
            },
            esperado("ElementoRepetido", "moveis", so_aprovacao),
        ),
        (
            "nome da remessa vazio",
            |tx, i| {
                tx.alterar(i.aprovacao, |ap| {
                    ap.remessas = vec![RemessaAprovada {
                        nome: String::new(),
                        ..ra(i.a)
                    }]
                })
            },
            esperado("TextoInvalido", "remessas.nome", so_aprovacao),
        ),
        (
            "sha256 com letra maiúscula",
            |tx, i| {
                tx.alterar(i.aprovacao, |ap| {
                    ap.remessas = vec![RemessaAprovada {
                        sha256: "C".repeat(64),
                        ..ra(i.a)
                    }]
                })
            },
            esperado("TextoInvalido", "remessas.sha256", so_aprovacao),
        ),
        (
            "impressão de fabricação vazia",
            |tx, i| tx.alterar(i.aprovacao, |ap| ap.moveis = vec![ma(i.movel2, "", "b2")]),
            esperado(
                "TextoInvalido",
                "moveis.impressao_de_fabricacao",
                so_aprovacao,
            ),
        ),
        (
            "impressão de fabricação com 65 caracteres",
            |tx, i| {
                tx.alterar(i.aprovacao, |ap| {
                    ap.moveis = vec![ma(i.movel2, &"a".repeat(65), "b2")]
                })
            },
            esperado(
                "TextoInvalido",
                "moveis.impressao_de_fabricacao",
                so_aprovacao,
            ),
        ),
        (
            "impressão do conferido vazia",
            |tx, i| tx.alterar(i.aprovacao, |ap| ap.moveis = vec![ma(i.movel2, "a2", "")]),
            esperado(
                "TextoInvalido",
                "moveis.impressao_do_conferido",
                so_aprovacao,
            ),
        ),
        (
            "impressão do conferido com 65 caracteres",
            |tx, i| {
                tx.alterar(i.aprovacao, |ap| {
                    ap.moveis = vec![ma(i.movel2, "a2", &"b".repeat(65))]
                })
            },
            esperado(
                "TextoInvalido",
                "moveis.impressao_do_conferido",
                so_aprovacao,
            ),
        ),
    ];
    recusas("Aprovação", casos);
}

/// Um bloco válido do índice: três pontos, altura de 0 a 2700 mm, impressão de 10 caracteres.
fn bloco_do_indice(no: u32) -> BlocoDoArquiteto {
    BlocoDoArquiteto {
        no,
        pai: None,
        nome: "Peça".into(),
        guid: None,
        definicao: None,
        etiqueta: None,
        material: None,
        contorno: vec![
            PontoPlanta { x: 0.0, y: 0.0 },
            PontoPlanta { x: 1000.0, y: 0.0 },
            PontoPlanta {
                x: 1000.0,
                y: 500.0,
            },
        ],
        z_min: 0.0,
        z_max: 2700.0,
        triangulos: 2,
        impressao: "a".repeat(10),
    }
}

fn erro_do_bloco(bloco: usize, motivo: &'static str) -> ErroDoIndice {
    ErroDoIndice::Invalido {
        bloco: Some(bloco),
        motivo,
    }
}

#[test]
fn indice_de_blocos_recusado_no_bloco_certo() {
    let casos: Vec<(&str, Vec<BlocoDoArquiteto>, ErroDoIndice)> = vec![
        (
            "altura mínima infinita",
            vec![BlocoDoArquiteto {
                z_min: f64::INFINITY,
                ..bloco_do_indice(0)
            }],
            erro_do_bloco(0, "altura inválida"),
        ),
        (
            "altura máxima NaN",
            vec![BlocoDoArquiteto {
                z_max: f64::NAN,
                ..bloco_do_indice(0)
            }],
            erro_do_bloco(0, "altura inválida"),
        ),
        (
            "impressão com 65 caracteres",
            vec![BlocoDoArquiteto {
                impressao: "a".repeat(65),
                ..bloco_do_indice(0)
            }],
            erro_do_bloco(0, "impressão fora de 1 a 64 caracteres"),
        ),
        (
            "100.001 blocos",
            (0..100_001u32).map(bloco_do_indice).collect(),
            ErroDoIndice::Invalido {
                bloco: None,
                motivo: "blocos demais",
            },
        ),
    ];
    for (nome, blocos, esperado) in casos {
        assert_eq!(
            IndiceDeBlocos::novo(blocos).err(),
            Some(esperado),
            "índice / {nome}"
        );
    }
}

/// Os limites no máximo cabem: de_quem com 200, observação com 2.000, impressão com 64, e 100.000 blocos no índice.
#[test]
fn limites_no_maximo_sao_aceitos() {
    let casos: &[(&str, Mudanca)] = &[
        ("de_quem com 200 caracteres", |tx, i| {
            tx.alterar(i.a, |r| r.de_quem = "a".repeat(200))
        }),
        ("observacao com 2.000 caracteres", |tx, i| {
            tx.alterar(i.a, |r| r.observacao = "a".repeat(2000))
        }),
        ("impressão da justificativa com 64 caracteres", |tx, i| {
            tx.alterar(i.justificativa, |j| j.impressao = "a".repeat(64))
        }),
        ("impressão do conferido com 64 caracteres", |tx, i| {
            tx.alterar(i.aprovacao, |ap| {
                ap.moveis = vec![ma(i.movel2, "a2", &"b".repeat(64))]
            })
        }),
    ];
    for (nome, mudanca) in casos {
        let Base { mut p, ids } = base();
        p.transacao(nome, |tx| mudanca(tx, ids))
            .unwrap_or_else(|e| panic!("{nome}: devia ser aceito: {e:?}"));
        p.validar()
            .unwrap_or_else(|e| panic!("{nome}: o projeto devia continuar válido: {e:?}"));
    }
    assert!(
        IndiceDeBlocos::novo(vec![BlocoDoArquiteto {
            impressao: "a".repeat(64),
            ..bloco_do_indice(0)
        }])
        .is_ok(),
        "impressão do índice com 64 caracteres cabe"
    );
    assert!(
        IndiceDeBlocos::novo((0..100_000u32).map(bloco_do_indice).collect()).is_ok(),
        "100.000 blocos cabem no índice"
    );
}
