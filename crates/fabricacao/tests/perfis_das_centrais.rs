//! Os perfis das centrais: a marca de teste no destino, o que conferir, a validação dessa marca e
//! a regra de quando ela cai. Os valores esperados são escritos à mão.

mod comum;

use std::fs;
use std::path::PathBuf;

use fabricacao::SituacaoDoTeste;
use fabricacao::perfil::{ErroPerfil, Perfil, SeparadorColunas, perfis_de_fabrica};
use fabricacao::perfis_da_empresa::CatalogoDePerfis;
use fabricacao::sessao_de_exportacao::SessaoDeExportacao;
use modelo::Medida;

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
    assert_eq!(
        erros_com(|p| p.situacao_do_teste = Some(SituacaoDoTeste {
            quem: "x".repeat(80),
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
fn mudar_nome_brocas_serra_ou_saidas_mantem_a_marca() {
    let mudancas: Vec<Mudanca> = vec![
        Box::new(|p: &mut Perfil| p.identificacao.nome = "Outra central".to_owned()),
        Box::new(|p: &mut Perfil| {
            let antes = p.plano.espessura_serra;
            p.plano.espessura_serra = Medida::de_mm(5.0).expect("medida");
            assert_ne!(antes, p.plano.espessura_serra, "a serra tinha que mudar");
        }),
        Box::new(|p: &mut Perfil| {
            p.identificacao.saidas.orcamento = !p.identificacao.saidas.orcamento
        }),
    ];
    for mudar in &mudancas {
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
