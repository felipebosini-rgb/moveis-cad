//! O índice de blocos da remessa: ida e volta, bytes iguais, cada recusa, versão 2, a árvore e a
//! marcação de blocos. Dados inventados.

use modelo::{
    BlocoDoArquiteto, ConflitoDeMarca, ErroDoIndice, IndiceDeBlocos, MAX_BYTES_DO_INDICE,
    MaterialDoBloco, PontoPlanta,
};

fn bloco(no: u32, pai: Option<u32>) -> BlocoDoArquiteto {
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

/// Árvore de três níveis: 0 é a raiz; 1 e 3 estão dentro de 0; 2 está dentro de 1.
fn arvore() -> IndiceDeBlocos {
    IndiceDeBlocos::novo(vec![
        bloco(10, None),
        bloco(11, Some(0)),
        bloco(12, Some(1)),
        bloco(13, Some(0)),
    ])
    .expect("árvore válida")
}

fn invalido_no_bloco(e: &ErroDoIndice, quero: usize) -> bool {
    matches!(e, ErroDoIndice::Invalido { bloco: Some(i), .. } if *i == quero)
}

fn recusa(indice: IndiceDeBlocos) -> ErroDoIndice {
    match indice.conferir() {
        Err(e) => e,
        Ok(()) => panic!("o índice devia ser recusado"),
    }
}

#[test]
fn ida_e_volta_no_json() {
    let indice = IndiceDeBlocos::novo(vec![
        BlocoDoArquiteto {
            material: Some(MaterialDoBloco {
                nome: "Carvalho".into(),
                cor: [120, 80, 40],
            }),
            guid: Some("guid-de-exemplo-1".into()),
            definicao: Some("Armário".into()),
            etiqueta: Some("A-01".into()),
            ..bloco(1, None)
        },
        bloco(2, Some(0)),
    ])
    .expect("válido");
    let bytes = indice.para_json().expect("grava");
    let lido = IndiceDeBlocos::de_json(&bytes).expect("lê");
    assert_eq!(lido, indice);
}

#[test]
fn mesma_entrada_mesmos_bytes() {
    let indice = arvore();
    assert_eq!(indice.para_json().unwrap(), indice.para_json().unwrap());
}

#[test]
fn indice_sem_bloco_vale() {
    let indice = IndiceDeBlocos::novo(vec![]).expect("vazio vale");
    let lido = IndiceDeBlocos::de_json(&indice.para_json().unwrap()).expect("lê vazio");
    assert!(lido.blocos.is_empty());
    assert!(lido.ancestrais(0).is_empty());
}

#[test]
fn versao_dois_e_recusada_antes_do_resto() {
    // O resto nem se lê (blocos com tipo errado), mas a versão já basta para recusar.
    let texto = br#"{"versao":2,"blocos":"nao e uma lista"}"#;
    let e = IndiceDeBlocos::de_json(texto).expect_err("versão 2 não se aceita");
    assert_eq!(e, ErroDoIndice::Versao { encontrada: 2 });
}

#[test]
fn json_que_nao_le_e_recusado() {
    let e = IndiceDeBlocos::de_json(b"{ isto nao e json").expect_err("não é JSON");
    assert!(matches!(e, ErroDoIndice::Json(_)), "{e:?}");
}

#[test]
fn nos_fora_de_ordem_sao_recusados() {
    let e = recusa(IndiceDeBlocos {
        versao: 1,
        blocos: vec![bloco(5, None), bloco(5, None)],
    });
    assert!(invalido_no_bloco(&e, 1), "{e:?}");
}

#[test]
fn pai_depois_do_bloco_e_recusado() {
    let e = recusa(IndiceDeBlocos {
        versao: 1,
        blocos: vec![bloco(1, Some(1)), bloco(2, None)],
    });
    assert!(invalido_no_bloco(&e, 0), "{e:?}");
}

#[test]
fn texto_com_caractere_de_controle_e_recusado() {
    let mut b = bloco(1, None);
    b.nome = "Armário\u{7}".into();
    assert!(invalido_no_bloco(
        &recusa(IndiceDeBlocos {
            versao: 1,
            blocos: vec![b]
        }),
        0
    ));
}

#[test]
fn texto_com_mais_de_300_caracteres_e_recusado() {
    let mut b = bloco(1, None);
    b.etiqueta = Some("x".repeat(301));
    assert!(invalido_no_bloco(
        &recusa(IndiceDeBlocos {
            versao: 1,
            blocos: vec![b]
        }),
        0
    ));
}

#[test]
fn contorno_vazio_e_recusado() {
    let mut b = bloco(1, None);
    b.contorno.clear();
    assert!(invalido_no_bloco(
        &recusa(IndiceDeBlocos {
            versao: 1,
            blocos: vec![b]
        }),
        0
    ));
}

#[test]
fn contorno_com_65_pontos_e_recusado() {
    let mut b = bloco(1, None);
    b.contorno = vec![PontoPlanta { x: 1.0, y: 1.0 }; 65];
    assert!(invalido_no_bloco(
        &recusa(IndiceDeBlocos {
            versao: 1,
            blocos: vec![b]
        }),
        0
    ));
}

#[test]
fn contorno_com_numero_que_nao_e_finito_e_recusado() {
    let mut b = bloco(1, None);
    b.contorno[1].x = f64::INFINITY;
    assert!(invalido_no_bloco(
        &recusa(IndiceDeBlocos {
            versao: 1,
            blocos: vec![b]
        }),
        0
    ));
}

#[test]
fn altura_minima_maior_que_maxima_e_recusada() {
    let mut b = bloco(1, None);
    b.z_min = 800.0;
    b.z_max = 700.0;
    assert!(invalido_no_bloco(
        &recusa(IndiceDeBlocos {
            versao: 1,
            blocos: vec![b]
        }),
        0
    ));
}

#[test]
fn impressao_vazia_e_recusada() {
    let mut b = bloco(1, None);
    b.impressao = String::new();
    assert!(invalido_no_bloco(
        &recusa(IndiceDeBlocos {
            versao: 1,
            blocos: vec![b]
        }),
        0
    ));
}

#[test]
fn ancestrais_mais_alto_e_filhos_numa_arvore_de_tres_niveis() {
    let indice = arvore();
    assert_eq!(indice.ancestrais(2), vec![1, 0]);
    assert_eq!(indice.ancestrais(0), Vec::<u32>::new());
    assert_eq!(indice.ancestrais(99), Vec::<u32>::new());
    assert_eq!(indice.mais_alto(2), Some(0));
    assert_eq!(indice.mais_alto(0), Some(0));
    assert_eq!(indice.mais_alto(99), None);
    assert_eq!(indice.filhos(0), vec![1, 3]);
    assert_eq!(indice.filhos(1), vec![2]);
    assert_eq!(indice.filhos(2), Vec::<u32>::new());
}

#[test]
fn pode_marcar_nos_quatro_casos() {
    let indice = arvore();
    // Não existe.
    assert_eq!(indice.pode_marcar(&[], 9), Err(ConflitoDeMarca::NaoExiste));
    // Um bloco que contém este já está marcado.
    assert_eq!(
        indice.pode_marcar(&[0], 2),
        Err(ConflitoDeMarca::AncestralMarcado(0))
    );
    // Um bloco que está dentro deste já está marcado.
    assert_eq!(
        indice.pode_marcar(&[2], 0),
        Err(ConflitoDeMarca::DescendenteMarcado(2))
    );
    // Marcar de novo um já marcado é Ok; e um irmão marcado não atrapalha.
    assert_eq!(indice.pode_marcar(&[1], 1), Ok(()));
    assert_eq!(indice.pode_marcar(&[3], 1), Ok(()));
}

#[test]
fn cem_mil_blocos_em_leque_marcacao_acha_o_descendente_e_o_ancestral() {
    let mut blocos = vec![bloco(0, None)];
    blocos.extend((1..100_000).map(|i| bloco(i, Some(0))));
    let indice = IndiceDeBlocos::novo(blocos).expect("leque válido");
    assert_eq!(
        indice.pode_marcar(&[99_999], 0),
        Err(ConflitoDeMarca::DescendenteMarcado(99_999))
    );
    assert_eq!(
        indice.pode_marcar(&[0], 99_999),
        Err(ConflitoDeMarca::AncestralMarcado(0))
    );
}

#[test]
fn cem_mil_blocos_em_cadeia_marcacao_acha_o_descendente_e_o_ancestral() {
    let mut blocos = vec![bloco(0, None)];
    blocos.extend((1..100_000).map(|i| bloco(i, Some(i - 1))));
    let indice = IndiceDeBlocos::novo(blocos).expect("cadeia válida");
    assert_eq!(
        indice.pode_marcar(&[99_999], 0),
        Err(ConflitoDeMarca::DescendenteMarcado(99_999))
    );
    assert_eq!(
        indice.pode_marcar(&[0], 99_999),
        Err(ConflitoDeMarca::AncestralMarcado(0))
    );
}

#[test]
fn json_maior_que_o_teto_de_bytes_e_recusado_antes_de_ler() {
    let bytes = vec![b' '; MAX_BYTES_DO_INDICE + 1];
    let e = IndiceDeBlocos::de_json(&bytes).expect_err("grande demais não se lê");
    assert_eq!(
        e,
        ErroDoIndice::Invalido {
            bloco: None,
            motivo: "índice grande demais",
        }
    );
}

#[test]
fn para_json_recusa_altura_nan_e_nao_grava() {
    let mut indice = arvore();
    indice.blocos[0].z_max = f64::NAN;
    let e = indice.para_json().expect_err("NaN não se grava");
    assert!(invalido_no_bloco(&e, 0), "{e:?}");
}
