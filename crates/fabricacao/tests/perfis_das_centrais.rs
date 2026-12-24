//! Os perfis das centrais: a marca de teste no destino, o que conferir, a validação dessa marca e
//! a regra de quando ela cai. Os valores esperados são escritos à mão.

mod comum;

use std::fs;
use std::path::PathBuf;

use fabricacao::perfil::{
    CampoColuna, Codificacao, Coluna, ErroPerfil, FitaComo, NOME_DO_EXEMPLO_DE_CNC, Perfil,
    SeparadorColunas, perfis_de_fabrica,
};
use fabricacao::perfis_da_empresa::CatalogoDePerfis;
use fabricacao::sessao_de_exportacao::{ErroDaCopia, Motivo, SessaoDeExportacao};
use fabricacao::{
    SituacaoDoTeste, Verificacao, escrever_lista, ferragens_do_projeto, linhas_para_colar,
    pecas_do_projeto, verificar,
};
use modelo::{
    Ambiente, Chapa, Fitas, Id, Material, Medida, Movel, Origem, Papel, Projeto, TipoMaterial,
    Transformacao, Veio,
};

const DATA: &str = "2026-12-24";

/// Uma mudança no perfil de teste, para os casos que viram um teste cada.
type Mudanca = Box<dyn Fn(&mut Perfil)>;

fn central() -> Perfil {
    let mut p = perfis_de_fabrica().remove(0);
    p.identificacao.nome = "Minha central".to_owned();
    p
}

fn teste() -> SituacaoDoTeste {
    SituacaoDoTeste {
        texto: "colei 12 peças e a central confirmou".to_owned(),
        data: "2026-12-24".to_owned(),
        quem: "Ana".to_owned(),
    }
}

/// Grava e lê o perfil: o que volta é igual ao que foi gravado, com a versão que o conteúdo pede.
fn ida_e_volta_igual(p: &Perfil) {
    let mut esperado = p.clone();
    esperado.versao_formato = esperado.versao_necessaria();
    assert_eq!(Perfil::de_json(&p.para_json()).expect("volta"), esperado);
}

fn versao_no_json(p: &Perfil) -> u64 {
    let json: serde_json::Value = serde_json::from_str(&p.para_json()).expect("json");
    json["versao_formato"].as_u64().expect("versao_formato")
}

fn pasta_de_teste(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("axiordos-centrais-{}-{nome}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    p
}

/// Aplica a mudança ao perfil central e devolve os erros de validação dele.
fn erros_com(mudar: impl FnOnce(&mut Perfil)) -> Vec<ErroPerfil> {
    let mut p = central();
    mudar(&mut p);
    p.validar()
}

#[test]
fn perfil_com_marca_ou_pontos_grava_3_e_volta_igual() {
    let mut p = central();
    assert_eq!(versao_no_json(&p), 1);

    p.situacao_do_teste = Some(teste());
    assert_eq!(versao_no_json(&p), 3);
    ida_e_volta_igual(&p);

    p.situacao_do_teste = None;
    p.conferir_no_destino = vec!["Confira a fita da borda".to_owned()];
    assert_eq!(versao_no_json(&p), 3);
    ida_e_volta_igual(&p);

    p.situacao_do_teste = Some(teste());
    assert_eq!(versao_no_json(&p), 3);
    ida_e_volta_igual(&p);

    p.situacao_do_teste = None;
    p.conferir_no_destino.clear();
    assert_eq!(versao_no_json(&p), 1);
}

#[test]
fn perfil_2_sem_os_campos_novos_abre_e_regrava_2() {
    let mut p = central();
    p.lista.cabecalho = false;
    let json = p.para_json();
    assert!(!json.contains("conferir_no_destino"), "{json}");
    assert!(!json.contains("situacao_do_teste"), "{json}");
    assert_eq!(versao_no_json(&p), 2);
    let lido = Perfil::de_json(&json).expect("abre");
    assert_eq!(lido.para_json(), json);
}

#[test]
fn validacao_da_marca_e_dos_pontos() {
    // (mudança, campo, trecho da mensagem): cada caso tem um erro só.
    let casos: Vec<(Mudanca, &str, &str)> = vec![
        (
            Box::new(|p: &mut Perfil| p.conferir_no_destino = vec!["x".to_owned(); 21]),
            "conferir_no_destino",
            "use no máximo 20 pontos para conferir",
        ),
        (
            Box::new(|p: &mut Perfil| p.conferir_no_destino = vec!["   ".to_owned()]),
            "conferir_no_destino[0]",
            "ponto vazio",
        ),
        (
            Box::new(|p: &mut Perfil| p.conferir_no_destino = vec!["a\nb".to_owned()]),
            "conferir_no_destino[0]",
            "use até 300 caracteres, numa linha só",
        ),
        (
            Box::new(|p: &mut Perfil| p.conferir_no_destino = vec!["x".repeat(301)]),
            "conferir_no_destino[0]",
            "use até 300 caracteres, numa linha só",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    quem: String::new(),
                    ..teste()
                })
            }),
            "situacao_do_teste.quem",
            "diga quem testou",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    quem: "a\tb".to_owned(),
                    ..teste()
                })
            }),
            "situacao_do_teste.quem",
            "use até 80 caracteres, numa linha só",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    quem: "x".repeat(81),
                    ..teste()
                })
            }),
            "situacao_do_teste.quem",
            "use até 80 caracteres, numa linha só",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    texto: " ".to_owned(),
                    ..teste()
                })
            }),
            "situacao_do_teste.texto",
            "diga o que foi testado",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    texto: "x".repeat(301),
                    ..teste()
                })
            }),
            "situacao_do_teste.texto",
            "use até 300 caracteres, numa linha só",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    texto: "a\nb".to_owned(),
                    ..teste()
                })
            }),
            "situacao_do_teste.texto",
            "use até 300 caracteres, numa linha só",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    texto: "é".repeat(301),
                    ..teste()
                })
            }),
            "situacao_do_teste.texto",
            "use até 300 caracteres, numa linha só",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    quem: "é".repeat(81),
                    ..teste()
                })
            }),
            "situacao_do_teste.quem",
            "use até 80 caracteres, numa linha só",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    data: "2026-12-5".to_owned(),
                    ..teste()
                })
            }),
            "situacao_do_teste.data",
            "use a data no formato AAAA-MM-DD",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    data: "2026-13-01".to_owned(),
                    ..teste()
                })
            }),
            "situacao_do_teste.data",
            "use a data no formato AAAA-MM-DD",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    data: "2026-00-10".to_owned(),
                    ..teste()
                })
            }),
            "situacao_do_teste.data",
            "use a data no formato AAAA-MM-DD",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    data: "2026-12-32".to_owned(),
                    ..teste()
                })
            }),
            "situacao_do_teste.data",
            "use a data no formato AAAA-MM-DD",
        ),
        (
            Box::new(|p: &mut Perfil| {
                p.situacao_do_teste = Some(SituacaoDoTeste {
                    data: "2026/12/24".to_owned(),
                    ..teste()
                })
            }),
            "situacao_do_teste.data",
            "use a data no formato AAAA-MM-DD",
        ),
    ];
    for (mudar, campo, trecho) in &casos {
        let erros = erros_com(|p| mudar(p));
        assert_eq!(erros.len(), 1, "{erros:?}");
        assert_eq!(erros[0].campo, *campo, "{erros:?}");
        assert!(erros[0].mensagem.contains(*trecho), "{erros:?}");
    }

    // Os limites que passam: 20 pontos, 300 caracteres, 80 caracteres, dia 31 e mês 12.
    assert_eq!(
        erros_com(|p| p.conferir_no_destino = vec!["x".to_owned(); 20]),
        vec![]
    );
    assert_eq!(
        erros_com(|p| p.conferir_no_destino = vec!["x".repeat(300)]),
        vec![]
    );
    // Conta caracteres, não bytes: "é" tem 2 bytes e 1 caractere.
    assert_eq!(
        erros_com(|p| p.situacao_do_teste = Some(SituacaoDoTeste {
            texto: "é".repeat(300),
            ..teste()
        })),
        vec![]
    );
    assert_eq!(
        erros_com(|p| p.situacao_do_teste = Some(SituacaoDoTeste {
            quem: "x".repeat(80),
            ..teste()
        })),
        vec![]
    );
    assert_eq!(
        erros_com(|p| p.situacao_do_teste = Some(SituacaoDoTeste {
            quem: "é".repeat(80),
            ..teste()
        })),
        vec![]
    );
    assert_eq!(
        erros_com(|p| p.situacao_do_teste = Some(SituacaoDoTeste {
            data: "2026-12-31".to_owned(),
            ..teste()
        })),
        vec![]
    );
    assert_eq!(
        erros_com(|p| p.situacao_do_teste = Some(SituacaoDoTeste {
            data: "2026-01-01".to_owned(),
            ..teste()
        })),
        vec![]
    );
}

#[test]
fn mudar_a_lista_as_medidas_ou_o_sistema_tira_a_marca() {
    // Cada mudança é a que sai diferente na lista: colunas, separador, casas decimais e sistema dos códigos.
    let mudancas: Vec<Mudanca> = vec![
        Box::new(|p: &mut Perfil| p.lista.colunas.reverse()),
        Box::new(|p: &mut Perfil| {
            p.lista.separador = match p.lista.separador {
                SeparadorColunas::PontoEVirgula => SeparadorColunas::Tabulacao,
                _ => SeparadorColunas::PontoEVirgula,
            }
        }),
        Box::new(|p: &mut Perfil| p.medidas.casas_decimais += 1),
        Box::new(|p: &mut Perfil| {
            p.identificacao.sistema_codigo_externo = Some("Central X".to_owned())
        }),
    ];
    for mudar in &mudancas {
        // Por `substituir`.
        let mut cat = CatalogoDePerfis::novo();
        let mut original = central();
        original.situacao_do_teste = Some(teste());
        cat.salvar(original).expect("salva");
        let mut mudado = cat.buscar("Minha central").expect("existe").clone();
        mudar(&mut mudado);
        let gravado = cat.substituir("Minha central", mudado).expect("substitui");
        assert_eq!(gravado.situacao_do_teste, None);
        assert_eq!(
            cat.buscar("Minha central")
                .expect("existe")
                .situacao_do_teste,
            None
        );

        // Por `salvar`, com o mesmo nome.
        let mut cat = CatalogoDePerfis::novo();
        let mut original = central();
        original.situacao_do_teste = Some(teste());
        cat.salvar(original).expect("salva");
        let mut mudado = cat.buscar("Minha central").expect("existe").clone();
        mudar(&mut mudado);
        let gravado = cat.salvar(mudado).expect("salva");
        assert_eq!(gravado.situacao_do_teste, None);
        assert_eq!(
            cat.buscar("Minha central")
                .expect("existe")
                .situacao_do_teste,
            None
        );
    }
}

#[test]
fn mudar_nome_brocas_serra_maquina_ou_saidas_mantem_a_marca() {
    // O nome vai primeiro: só ele não roda por `salvar` (com nome novo, `salvar` cria outro perfil).
    let mudancas: Vec<Mudanca> = vec![
        Box::new(|p: &mut Perfil| p.identificacao.nome = "Outra central".to_owned()),
        Box::new(|p: &mut Perfil| {
            let antes = p.usinagem.brocas.clone();
            p.usinagem.brocas.push(Medida::de_mm(8.0).expect("medida"));
            assert_ne!(antes, p.usinagem.brocas, "as brocas tinham que mudar");
        }),
        Box::new(|p: &mut Perfil| {
            let antes = p.plano.espessura_serra;
            p.plano.espessura_serra = Medida::de_mm(5.0).expect("medida");
            assert_ne!(antes, p.plano.espessura_serra, "a serra tinha que mudar");
        }),
        Box::new(|p: &mut Perfil| {
            assert!(p.maquina.is_none(), "a central de teste não tem máquina");
            p.maquina = perfis_de_fabrica()
                .into_iter()
                .find(|e| e.identificacao.nome == NOME_DO_EXEMPLO_DE_CNC)
                .and_then(|e| e.maquina);
            assert!(p.maquina.is_some(), "a máquina do exemplo de CNC");
        }),
        Box::new(|p: &mut Perfil| {
            p.identificacao.saidas.orcamento = !p.identificacao.saidas.orcamento
        }),
    ];
    for mudar in &mudancas {
        // Por `substituir`, o que a tela faz ao editar (e ao renomear).
        let mut cat = CatalogoDePerfis::novo();
        let mut original = central();
        original.situacao_do_teste = Some(teste());
        cat.salvar(original).expect("salva");
        let mut mudado = cat.buscar("Minha central").expect("existe").clone();
        mudar(&mut mudado);
        let gravado = cat.substituir("Minha central", mudado).expect("substitui");
        assert_eq!(gravado.situacao_do_teste, Some(teste()));
        assert_eq!(
            cat.buscar(&gravado.identificacao.nome)
                .expect("existe")
                .situacao_do_teste,
            Some(teste())
        );
    }
    for mudar in &mudancas[1..] {
        // Por `salvar`, com o mesmo nome.
        let mut cat = CatalogoDePerfis::novo();
        let mut original = central();
        original.situacao_do_teste = Some(teste());
        cat.salvar(original).expect("salva");
        let mut mudado = cat.buscar("Minha central").expect("existe").clone();
        mudar(&mut mudado);
        let gravado = cat.salvar(mudado).expect("salva");
        assert_eq!(gravado.situacao_do_teste, Some(teste()));
    }
}

#[test]
fn duplicar_leva_os_pontos_e_nao_leva_a_marca() {
    let mut cat = CatalogoDePerfis::novo();
    let mut p = central();
    p.situacao_do_teste = Some(teste());
    p.conferir_no_destino = vec!["Confira a fita".to_owned()];
    cat.salvar(p).expect("salva");
    let copia = cat.duplicar("Minha central", "Outra").expect("duplica");
    assert_eq!(copia.situacao_do_teste, None);
    assert_eq!(copia.conferir_no_destino, vec!["Confira a fita".to_owned()]);
}

#[test]
fn marca_sobrevive_ao_disco() {
    let pasta = pasta_de_teste("disco");
    let mut cat = CatalogoDePerfis::novo();
    let mut p = central();
    p.situacao_do_teste = Some(teste());
    cat.salvar(p).expect("salva");
    cat.gravar_em(&pasta).expect("grava");
    let lido = CatalogoDePerfis::carregar_de(&pasta);
    assert_eq!(
        lido.buscar("Minha central")
            .expect("carregou")
            .situacao_do_teste,
        Some(teste())
    );
    let _ = fs::remove_dir_all(&pasta);
}

#[test]
fn resumo_diz_testado_nao_testado_ou_nada() {
    let e = comum::exemplo();
    let raiz = pasta_de_teste("resumo");

    // Lê o resumo da exportação e devolve as linhas.
    let exportar = |p: Perfil| -> Vec<String> {
        let mut s = SessaoDeExportacao::nova(p);
        s.verificar(&e.projeto);
        s.aceitar_todos();
        let r = s.exportar(&e.projeto, &raiz, DATA).expect("exporta");
        fs::read_to_string(r.pasta.join("resumo.txt"))
            .expect("resumo")
            .lines()
            .map(str::to_owned)
            .collect()
    };
    let versao = |linhas: &[String]| {
        linhas
            .iter()
            .position(|l| l.starts_with("Versão do motor: "))
            .expect("versão do motor")
    };

    // Com marca: uma linha, e a linha em branco depois dela.
    let mut com_marca = central();
    com_marca.situacao_do_teste = Some(teste());
    let linhas = exportar(com_marca);
    let i = versao(&linhas);
    assert_eq!(
        linhas[i + 1],
        "Teste no destino: testado em 2026-12-24 por Ana: colei 12 peças e a central confirmou"
    );
    assert_eq!(linhas[i + 2], "");

    // Sem marca e com pontos: o bloco de NÃO TESTADO.
    let mut com_pontos = central();
    com_pontos.conferir_no_destino = vec!["Confira A".to_owned(), "Confira B".to_owned()];
    let linhas = exportar(com_pontos);
    let i = versao(&linhas);
    assert_eq!(
        &linhas[i + 1..i + 5],
        [
            "Teste no destino: NÃO TESTADO. Confira na central antes de mandar o pedido:",
            "- Confira A",
            "- Confira B",
            "",
        ]
    );

    // Sem marca e sem pontos: nada sai.
    let linhas = exportar(central());
    assert!(
        !linhas.iter().any(|l| l.contains("Teste no destino")),
        "{linhas:?}"
    );

    // Com a lista desligada (e o orçamento ligado): nada sai, mesmo com marca.
    let mut sem_lista = central();
    sem_lista.identificacao.saidas.lista = false;
    sem_lista.situacao_do_teste = Some(teste());
    let linhas = exportar(sem_lista);
    assert!(
        !linhas.iter().any(|l| l.contains("Teste no destino")),
        "{linhas:?}"
    );

    let _ = fs::remove_dir_all(&raiz);
}

#[test]
fn lista_sem_titulos_sai_sem_bom() {
    // Com a linha de títulos, o perfil que pede BOM o escreve, na frente do arquivo.
    let e = comum::exemplo();
    let mut p = perfis_de_fabrica().remove(0);
    p.lista.codificacao = Codificacao::Utf8ComBom;
    p.lista.cabecalho = true;
    let pecas = pecas_do_projeto(&e.projeto, &p);
    let ferragens = ferragens_do_projeto(&e.projeto, &p);
    let com = escrever_lista(&e.projeto, &p, &pecas, &ferragens);
    assert!(com.starts_with(&[0xEF, 0xBB, 0xBF]), "{:x?}", &com[..4]);

    // Sem a linha de títulos, o BOM grudaria na primeira célula: não sai, e o arquivo começa
    // pela primeira peça (`A-01`).
    p.lista.cabecalho = false;
    let pecas = pecas_do_projeto(&e.projeto, &p);
    let ferragens = ferragens_do_projeto(&e.projeto, &p);
    let sem = escrever_lista(&e.projeto, &p, &pecas, &ferragens);
    assert!(!sem.starts_with(&[0xEF, 0xBB, 0xBF]), "{:x?}", &sem[..4]);
    assert!(sem.starts_with(b"A-01"), "{:x?}", &sem[..4]);
}

#[test]
fn linhas_para_colar_usa_tabulacao_e_nao_dobra_aspas() {
    let e = comum::exemplo();
    let mut p = perfis_de_fabrica().remove(0);
    p.lista.colunas = vec![
        Coluna {
            campo: CampoColuna::Quantidade,
            titulo: "Quantidade".into(),
            texto: None,
        },
        Coluna {
            campo: CampoColuna::Nome,
            titulo: "Nome".into(),
            texto: None,
        },
    ];
    p.lista.incluir_ferragens = false;
    p.lista.cabecalho = false;
    let pecas = pecas_do_projeto(&e.projeto, &p);
    let ferragens = ferragens_do_projeto(&e.projeto, &p);
    let texto = linhas_para_colar(&e.projeto, &p, &pecas, &ferragens);
    // A aspa fica como está (sem dobrar), e a linha termina em CRLF.
    assert!(
        texto.contains("1\tFrente; gaveta \"grande\"\r\n"),
        "{texto}"
    );
    assert!(texto.ends_with("\r\n"), "{texto:?}");
    assert!(!texto.contains('\u{feff}'), "{texto:?}");

    // Com a linha de títulos, ela vem primeiro, com a mesma tabulação.
    p.lista.cabecalho = true;
    let pecas = pecas_do_projeto(&e.projeto, &p);
    let ferragens = ferragens_do_projeto(&e.projeto, &p);
    let texto = linhas_para_colar(&e.projeto, &p, &pecas, &ferragens);
    assert!(texto.starts_with("Quantidade\tNome\r\n"), "{texto}");
}

#[test]
fn tabulacao_e_quebra_dentro_da_celula_viram_espaco() {
    // A chapa "Lateral esquerda" recebe cada nome com quebra de linha que a pessoa pode ter digitado
    // ou colado, e a linha colada sai sempre a mesma.
    let texto_com_nome = |nome: &str| -> String {
        let mut e = comum::exemplo();
        let chapa = e
            .projeto
            .chapas()
            .iter()
            .find(|(_, c)| c.nome.as_deref() == Some("Lateral esquerda"))
            .map(|(id, _)| id)
            .expect("a chapa Lateral esquerda");
        e.projeto
            .transacao("nome com quebra", |tx| {
                tx.alterar(chapa, |c: &mut Chapa| c.nome = Some(nome.into()))
            })
            .expect("renomeia");

        // Coluna de texto fixo com tabulação: passa na validação e não pode quebrar a linha colada.
        let mut p = perfis_de_fabrica().remove(0);
        p.lista.cabecalho = false;
        p.lista.incluir_ferragens = false;
        p.lista.colunas = vec![
            Coluna {
                campo: CampoColuna::TextoFixo,
                titulo: "Obra".into(),
                texto: Some("a\tb".into()),
            },
            Coluna {
                campo: CampoColuna::Nome,
                titulo: "Nome".into(),
                texto: None,
            },
        ];
        let pecas = pecas_do_projeto(&e.projeto, &p);
        let ferragens = ferragens_do_projeto(&e.projeto, &p);
        linhas_para_colar(&e.projeto, &p, &pecas, &ferragens)
    };

    let com_crlf = texto_com_nome("Lateral\r\nesquerda");
    let linhas: Vec<&str> = com_crlf.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert!(linhas.len() > 1, "{com_crlf}");
    for l in &linhas {
        // Duas colunas, uma tabulação: a da coluna de texto fixo virou espaço.
        assert_eq!(l.matches('\t').count(), 1, "{l:?}");
        assert!(l.starts_with("a b\t"), "{l:?}");
    }
    assert!(
        linhas.iter().any(|l| l.ends_with("\tLateral esquerda")),
        "{com_crlf}"
    );

    // Quebra só com `\n` ou só com `\r`: o mesmo texto colado, com as mesmas linhas e tabulações.
    for nome in ["Lateral\nesquerda", "Lateral\resquerda"] {
        let texto = texto_com_nome(nome);
        assert_eq!(
            texto.split('\n').count(),
            com_crlf.split('\n').count(),
            "{nome:?}: linhas"
        );
        assert_eq!(
            texto.matches('\t').count(),
            com_crlf.matches('\t').count(),
            "{nome:?}: tabulações"
        );
        assert!(texto.contains("\tLateral esquerda\r\n"), "{texto:?}");
        assert_eq!(texto, com_crlf, "{nome:?}");
    }
}

#[test]
fn copiar_pede_as_mesmas_travas_da_exportacao() {
    let e = comum::exemplo();
    let p = perfis_de_fabrica().remove(0);

    // Sem conferir: nada a copiar.
    let mut s = SessaoDeExportacao::nova(p.clone());
    assert_eq!(
        s.linhas_para_colar(&e.projeto),
        Err(ErroDaCopia::NaoPode(Motivo::NaoVerificado))
    );

    // Conferido e com ciência: 14 linhas de peça, e a de títulos (15 linhas no texto).
    s.verificar(&e.projeto);
    s.aceitar_todos();
    let copia = s.linhas_para_colar(&e.projeto).expect("copia");
    assert_eq!(copia.linhas, 14);
    assert_eq!(copia.texto.matches("\r\n").count(), 15);

    // O projeto mudou depois da conferência.
    let mut mudado = e.projeto.clone();
    let chapa = mudado
        .chapas()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("uma chapa");
    mudado
        .transacao("mudou", |tx| {
            tx.alterar(chapa, |c: &mut Chapa| c.nome = Some("Outra".into()))
        })
        .expect("muda");
    assert_eq!(
        s.linhas_para_colar(&mudado),
        Err(ErroDaCopia::NaoPode(Motivo::ProjetoMudou))
    );

    // Um aviso sem ciência: o exemplo não tem código no sistema, e a cópia pede a ciência.
    let mut com_aviso = p.clone();
    com_aviso.identificacao.sistema_codigo_externo = Some("Central X".into());
    com_aviso.lista.fita_como = FitaComo::Codigo;
    let mut s = SessaoDeExportacao::nova(com_aviso);
    s.verificar(&e.projeto);
    assert!(
        matches!(
            s.linhas_para_colar(&e.projeto),
            Err(ErroDaCopia::NaoPode(Motivo::AvisosPendentes(_)))
        ),
        "{:?}",
        s.linhas_para_colar(&e.projeto)
    );
    s.aceitar_todos();
    assert!(s.linhas_para_colar(&e.projeto).is_ok());
}

#[test]
fn copiar_sem_lista_ligada_ou_sem_peca_e_erro() {
    let e = comum::exemplo();

    // Lista desligada: a cópia não sai.
    let mut sem_lista = perfis_de_fabrica().remove(0);
    sem_lista.identificacao.saidas.lista = false;
    let mut s = SessaoDeExportacao::nova(sem_lista);
    s.verificar(&e.projeto);
    s.aceitar_todos();
    assert_eq!(
        s.linhas_para_colar(&e.projeto),
        Err(ErroDaCopia::ListaNaoSai)
    );

    // Projeto vazio, conferido: nenhuma linha de peça.
    let vazio = Projeto::novo("Vazio");
    let mut s = SessaoDeExportacao::nova(perfis_de_fabrica().remove(0));
    s.verificar(&vazio);
    assert_eq!(s.linhas_para_colar(&vazio), Err(ErroDaCopia::SemLinhas));
}

// ---- Provas do formato das centrais de fábrica (F2, parte C-1) ----
// Os esperados são escritos à mão. As fontes são só os endereços da ajuda de cada central, no
// comentário de `perfis_de_fabrica`; nada foi copiado delas.

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

fn material_fita(nome: &str) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.to_uppercase().replace(' ', "-"),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: mm(22.0),
            espessura: mm(1.0),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

/// Um projeto com a chapa "MDF Teste" (18 mm, 2750 x 1850, `tem_veio`) e uma peça "Base" de
/// `comprimento` x 300 mm com `veio`. Fitas: "Fita 1" em C1, "Fita 2" em C2, "Fita 3" em L1 e
/// "Fita 4" em L2.
fn projeto(tem_veio: bool, comprimento: f64, veio: Veio) -> Projeto {
    let mut p = Projeto::novo("Centrais");
    p.transacao("peça de teste", |tx| {
        let mdf = tx.inserir(Material {
            nome: "MDF Teste".into(),
            codigo: "MDF-TESTE".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(18.0),
                comprimento: mm(2750.0),
                largura: mm(1850.0),
                tem_veio,
                refilo: mm(10.0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        });
        let f1 = tx.inserir(material_fita("Fita 1"));
        let f2 = tx.inserir(material_fita("Fita 2"));
        let f3 = tx.inserir(material_fita("Fita 3"));
        let f4 = tx.inserir(material_fita("Fita 4"));
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nivel: None,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let movel = tx.inserir_movel(Movel {
            proximo_numero_peca: 1,
            ambiente,
            nome: "Armário".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        });
        tx.inserir(Chapa {
            numero: 0,
            movel,
            nome: Some("Base".into()),
            origem: Origem::Manual,
            papel: Papel::Base,
            comprimento: mm(comprimento),
            largura: mm(300.0),
            espessura: mm(18.0),
            material: mdf,
            veio,
            fitas: Fitas {
                c1: Some(f1),
                c2: Some(f2),
                l1: Some(f3),
                l2: Some(f4),
            },
            usinagens: vec![],
            posicao: Transformacao::identidade(),
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("montar o projeto de teste");
    p
}

/// Os códigos do sistema "Promob Cut Pro": chapa `10018`, Fita 1 `F1` ... Fita 4 `F4`.
fn com_codigos_do_cut_pro(mut p: Projeto) -> Projeto {
    let materiais: Vec<(Id<Material>, String)> = p
        .materiais()
        .iter()
        .map(|(id, m)| (id, m.nome.clone()))
        .collect();
    p.transacao("códigos do Cut Pro", |tx| {
        for (id, nome) in &materiais {
            let codigo = match nome.as_str() {
                "MDF Teste" => "10018",
                "Fita 1" => "F1",
                "Fita 2" => "F2",
                "Fita 3" => "F3",
                "Fita 4" => "F4",
                _ => continue,
            };
            tx.alterar(*id, |m| {
                m.codigos_externos
                    .insert("Promob Cut Pro".into(), codigo.into());
            })?;
        }
        Ok(())
    })
    .expect("os códigos entram no projeto");
    p
}

/// O texto da lista como o programa a escreve.
fn texto_da_lista(projeto: &Projeto, perfil: &fabricacao::perfil::Perfil) -> String {
    let pecas = pecas_do_projeto(projeto, perfil);
    let ferragens = ferragens_do_projeto(projeto, perfil);
    String::from_utf8(escrever_lista(projeto, perfil, &pecas, &ferragens)).expect("utf-8")
}

/// As células da primeira linha do texto.
fn primeira_linha(texto: &str) -> Vec<String> {
    texto
        .lines()
        .next()
        .expect("uma linha")
        .split('\t')
        .map(str::to_owned)
        .collect()
}

fn achados(
    projeto: &Projeto,
    perfil: &fabricacao::perfil::Perfil,
    codigo: &str,
) -> Vec<Verificacao> {
    let pecas = pecas_do_projeto(projeto, perfil);
    verificar(projeto, perfil, &pecas)
        .into_iter()
        .filter(|v| v.codigo == codigo)
        .collect()
}

#[test]
fn cortecloud_escreve_as_onze_colunas_na_ordem_publicada() {
    // Formato da ajuda da Cortecloud: 11 colunas, sem títulos, tabulação, `\r\n`, sem BOM.
    // Aqui `|` é a tabulação.
    let e = comum::exemplo();
    let perfil = perfis_de_fabrica().remove(4);
    let esperado_linhas = [
        "1|720|560|Lateral esquerda|Fita Branca 1||||MDF Branco 18|A-01-01|S",
        "1|720|560|Lateral direita|Fita Branca 1||||MDF Branco 18|A-01-02|S",
        "1|564|560|Base|Fita Branca 1||Fita Branca 1|Fita Branca 045|MDF Branco 18|A-01-03|S",
        "2|564|540|Prateleira|Fita Branca 1||||MDF Branco 18|A-01-04 A-01-05|S",
        "1|700|540|Fundo|||||MDF Branco 15|A-01-06|S",
        "1|400|300|Lateral|Fita Branca 1||||MDF Branco 18|A-02-01|S",
        "1|600|400|Porta|Fita Carvalho 1|Fita Carvalho 1|Fita Carvalho 1|Fita Carvalho 1|MDF Carvalho 18|A-02-02|S",
        "1|450|900|Tampo|Fita Carvalho 1|Fita Carvalho 1|Fita Carvalho 1|Fita Carvalho 1|MDF Carvalho 18|B-03-01|S",
        "1|880|200|\"Frente; gaveta \"\"grande\"\"\"|Fita Branca 045|Fita Branca 045|Fita Branca 045|Fita Branca 045|MDF Carvalho 18|B-03-02|S",
    ];
    let esperado: String = esperado_linhas
        .iter()
        .map(|l| format!("{}\r\n", l.replace('|', "\t")))
        .collect();
    let pecas = pecas_do_projeto(&e.projeto, &perfil);
    let ferragens = ferragens_do_projeto(&e.projeto, &perfil);
    let escrito = escrever_lista(&e.projeto, &perfil, &pecas, &ferragens);
    assert_eq!(String::from_utf8(escrito).expect("utf-8"), esperado);

    // Para colar: os mesmos bytes, menos a última linha, que sai sem as aspas de CSV.
    let colar = linhas_para_colar(&e.projeto, &perfil, &pecas, &ferragens);
    let mut esperado_colar: String = esperado_linhas[..8]
        .iter()
        .map(|l| format!("{}\r\n", l.replace('|', "\t")))
        .collect();
    esperado_colar.push_str(
        "1\t880\t200\tFrente; gaveta \"grande\"\tFita Branca 045\tFita Branca 045\tFita Branca 045\tFita Branca 045\tMDF Carvalho 18\tB-03-02\tS\r\n",
    );
    assert_eq!(colar, esperado_colar);
}

#[test]
fn cortecloud_com_veio_gira_a_linha_e_deixa_girar_vazio() {
    // "Girar" vazio quando a peça não pode girar: a ajuda diz que S ou 1 libera o giro.
    let perfil = perfis_de_fabrica().remove(4);
    // Cada caso: (veio, células 1 a 8 esperadas, célula 11 esperada). A célula 1 é a quantidade.
    let casos: [(Veio, [&str; 8], &str); 3] = [
        (
            Veio::Comprimento,
            [
                "1", "700", "300", "Base", "Fita 1", "Fita 2", "Fita 3", "Fita 4",
            ],
            "",
        ),
        (
            Veio::Largura,
            [
                "1", "300", "700", "Base", "Fita 3", "Fita 4", "Fita 2", "Fita 1",
            ],
            "",
        ),
        (
            Veio::Indiferente,
            [
                "1", "700", "300", "Base", "Fita 1", "Fita 2", "Fita 3", "Fita 4",
            ],
            "S",
        ),
    ];
    for (veio, celulas, girar) in casos {
        let p = projeto(true, 700.0, veio);
        let linha = primeira_linha(&texto_da_lista(&p, &perfil));
        assert_eq!(&linha[..8], celulas, "{veio:?}");
        assert_eq!(linha[10], girar, "{veio:?}");
    }
}

#[test]
fn cortecloud_arredonda_para_milimetro_e_avisa() {
    // Sem casa decimal: 716,5 mm sai 717 e o FB011 avisa uma vez; 716 mm sai 716 e não avisa.
    let perfil = perfis_de_fabrica().remove(4);
    let com_fracao = projeto(false, 716.5, Veio::Indiferente);
    let linha = primeira_linha(&texto_da_lista(&com_fracao, &perfil));
    assert_eq!(linha[1], "717");
    assert_eq!(linha[2], "300");
    assert_eq!(achados(&com_fracao, &perfil, "FB011").len(), 1);

    let inteiro = projeto(false, 716.0, Veio::Indiferente);
    let linha = primeira_linha(&texto_da_lista(&inteiro, &perfil));
    assert_eq!(linha[1], "716");
    assert!(achados(&inteiro, &perfil, "FB011").is_empty());
}

#[test]
fn cut_pro_escreve_as_oito_colunas_com_os_codigos() {
    // Layout "simplificado com código de material": ";" de separador, títulos, decimal com ponto,
    // sem BOM. Sem FB007, porque cada chapa e cada fita tem código no sistema "Promob Cut Pro".
    let perfil = perfis_de_fabrica().remove(5);
    let cabecalho = "Descrição Item;Largura Item;Profundidade Item;Código Chapa;Fita Lateral Esquerda;Fita Superior;Fita Lateral Direita;Fita Inferior\r\n";

    let no_comprimento = com_codigos_do_cut_pro(projeto(true, 700.0, Veio::Comprimento));
    assert_eq!(
        texto_da_lista(&no_comprimento, &perfil),
        format!("{cabecalho}Base;700.0;300.0;10018;F3;F2;F4;F1\r\n")
    );
    assert!(achados(&no_comprimento, &perfil, "FB007").is_empty());

    let na_largura = com_codigos_do_cut_pro(projeto(true, 700.0, Veio::Largura));
    assert_eq!(
        texto_da_lista(&na_largura, &perfil),
        format!("{cabecalho}Base;300.0;700.0;10018;F2;F4;F1;F3\r\n")
    );
}

#[test]
fn cut_pro_nao_agrupa_e_nao_leva_ferragem() {
    // Sem coluna de quantidade: uma linha por peça. As duas prateleiras do exemplo saem em duas linhas.
    // O exemplo não tem código, então o FB007 cita o sistema "Promob Cut Pro".
    let e = comum::exemplo();
    let perfil = perfis_de_fabrica().remove(5);
    let texto = texto_da_lista(&e.projeto, &perfil);
    let linhas: Vec<&str> = texto.lines().collect();
    assert_eq!(linhas.len(), 11, "{texto}");
    assert_eq!(
        linhas
            .iter()
            .filter(|l| l.starts_with("Prateleira;"))
            .count(),
        2,
        "{texto}"
    );
    let fb007 = achados(&e.projeto, &perfil, "FB007");
    assert!(
        fb007.iter().any(|v| v.mensagem.contains("Promob Cut Pro")),
        "{fb007:?}"
    );
}

#[test]
fn perfis_das_centrais_dizem_que_nao_foram_testados() {
    let perfis = perfis_de_fabrica();
    for p in [&perfis[4], &perfis[5]] {
        assert!(
            !p.conferir_no_destino.is_empty(),
            "{}",
            p.identificacao.nome
        );
        assert_eq!(p.situacao_do_teste, None, "{}", p.identificacao.nome);
        assert_eq!(versao_no_json(p), 3, "{}", p.identificacao.nome);
        assert!(
            p.validar().is_empty(),
            "{}: {:?}",
            p.identificacao.nome,
            p.validar()
        );
    }
    assert_eq!(perfis[4].conferir_no_destino.len(), 7);
    assert_eq!(perfis[5].conferir_no_destino.len(), 7);

    // O resumo da Cortecloud diz que não foi testada e traz os sete pontos.
    let e = comum::exemplo();
    let raiz = pasta_de_teste("centrais-nao-testado");
    let mut s = fabricacao::sessao_de_exportacao::SessaoDeExportacao::nova(perfis[4].clone());
    s.verificar(&e.projeto);
    s.aceitar_todos();
    let r = s.exportar(&e.projeto, &raiz, DATA).expect("exporta");
    let resumo = fs::read_to_string(r.pasta.join("resumo.txt")).expect("resumo");
    assert!(
        resumo.contains("Teste no destino: NÃO TESTADO."),
        "{resumo}"
    );
    for ponto in &perfis[4].conferir_no_destino {
        assert!(resumo.contains(&format!("- {ponto}")), "{resumo}");
    }
    let _ = fs::remove_dir_all(&raiz);
}

#[test]
fn os_novos_vem_depois_do_exemplo_de_cnc() {
    let perfis = perfis_de_fabrica();
    let nomes: Vec<&str> = perfis
        .iter()
        .map(|p| p.identificacao.nome.as_str())
        .collect();
    assert_eq!(
        nomes,
        [
            "Lista OpenCutList",
            "DXF genérico de furos",
            "Fornecedor padrão (OpenCutList + DXF genérico)",
            "CNC de exemplo (só para ver)",
            "Cortecloud",
            "Promob Cut Pro com código",
        ]
    );
}
