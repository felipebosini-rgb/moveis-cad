//! A6 (PR 4): códigos de esquadria. O código digitado reserva o número; a numeração automática
//! segue o nível e a posição (x, depois y), como pede o briefing D5.

use modelo::{
    Abertura, Ambiente, DetalheDaEsquadria, Fase, Id, LadoReferencia, Nivel, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoDeFolha,
};
use quantitativos::perfil::SeparadorDecimal;
use quantitativos::{calcular, codigos_das_aberturas, perfis_de_fabrica};

/// Uma parede de 8 m e uma janela por `(posição, largura, código digitado)`.
fn projeto_com_janelas(janelas: &[(f64, f64, Option<&str>)]) -> Projeto {
    let mut p = Projeto::novo("codigos A6");
    let janelas: Vec<(f64, f64, Option<String>)> = janelas
        .iter()
        .map(|(x, l, c)| (*x, *l, c.map(str::to_owned)))
        .collect();
    p.transacao("codigos A6", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: vec![],
            codigo: 1,
        });
        let parede = tx.inserir(Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(8000.0, 0.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        for (pos, larg, cod) in janelas.clone() {
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Janela,
                posicao: pos,
                largura: larg,
                altura: 1200.0,
                peitoril: 1000.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Correr,
                    folhas: 2,
                    material: None,
                    acabamento: String::new(),
                    codigo: cod,
                }),
            });
        }
        Ok(())
    })
    .expect("montar projeto");
    p
}

/// A6: o código "J1" digitado para uma janela não pode ser dado também à janela automática: a
/// automática pula o número reservado e sai "J2".
#[test]
fn a6_codigo_digitado_reserva_o_numero_da_numeracao_automatica() {
    let p = projeto_com_janelas(&[(500.0, 1200.0, Some("J1")), (3000.0, 1500.0, None)]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    let mut codigos: Vec<String> = q.esquadrias.iter().map(|e| e.codigo.clone()).collect();
    codigos.sort();
    assert_eq!(
        codigos,
        vec!["J1".to_string(), "J2".to_string()],
        "{codigos:?}"
    );
}

/// A6: o aviso QT010 aparece quando dois grupos diferentes levam o mesmo código digitado.
#[test]
fn a6_dois_grupos_com_o_mesmo_codigo_digitado_geram_qt010() {
    let p = projeto_com_janelas(&[(500.0, 1200.0, Some("J1")), (3000.0, 1500.0, Some("J1"))]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    assert!(
        q.avisos.iter().any(|a| a.codigo == "QT010"),
        "faltou o aviso QT010: {:?}",
        q.avisos.iter().map(|a| a.codigo).collect::<Vec<_>>()
    );
}

/// A6: a numeração segue a posição (x) da parede, não a ordem das medidas. A janela mais à
/// esquerda (1500 mm) leva J1, mesmo sendo maior que a da direita (1200 mm).
#[test]
fn a6_numeracao_segue_a_posicao_na_parede() {
    let p = projeto_com_janelas(&[(3000.0, 1200.0, None), (500.0, 1500.0, None)]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    let da_esquerda = q
        .esquadrias
        .iter()
        .find(|e| (e.largura_m - 1.5).abs() < 1e-9)
        .expect("grupo de 1500 mm");
    assert_eq!(da_esquerda.codigo, "J1");
    let da_direita = q
        .esquadrias
        .iter()
        .find(|e| (e.largura_m - 1.2).abs() < 1e-9)
        .expect("grupo de 1200 mm");
    assert_eq!(da_direita.codigo, "J2");
}

/// Quadro de esquadrias (linhas) como `(código, quantidade)`, na ordem do quadro.
fn linhas_do_quadro(q: &quantitativos::Quantitativos) -> Vec<(String, usize)> {
    q.esquadrias
        .iter()
        .map(|e| (e.codigo.clone(), e.quantidade))
        .collect()
}

/// I8: J1 e J2 digitados em janelas de mesmas medidas não se fundem. Cada um sai na sua linha, com
/// a sua quantidade, e a etiqueta de cada janela mostra o seu código. Antes, só "J1" sobrevivia.
#[test]
fn i8_codigos_digitados_diferentes_nas_mesmas_medidas_saem_em_linhas_proprias() {
    let p = projeto_com_janelas(&[
        (500.0, 1200.0, Some("J1")),
        (1500.0, 1200.0, Some("J1")),
        (3000.0, 1200.0, Some("J2")),
    ]);
    let perfil = &perfis_de_fabrica()[0];
    let q = calcular(&p, perfil);
    assert_eq!(
        linhas_do_quadro(&q),
        vec![("J1".to_string(), 2), ("J2".to_string(), 1)],
        "{:?}",
        linhas_do_quadro(&q)
    );
    let mut etiquetas: Vec<String> = codigos_das_aberturas(&p, perfil).into_values().collect();
    etiquetas.sort();
    assert_eq!(etiquetas, vec!["J1", "J1", "J2"]);
}

/// I8: a esquadria sem código digitado herda o código do grupo quando ele tem um só código
/// digitado (como antes).
#[test]
fn i8_esquadria_sem_codigo_herda_o_unico_codigo_digitado_das_mesmas_medidas() {
    let p = projeto_com_janelas(&[(500.0, 1200.0, Some("J1")), (1500.0, 1200.0, None)]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    assert_eq!(linhas_do_quadro(&q), vec![("J1".to_string(), 2)]);
    assert!(
        q.avisos.iter().all(|a| a.codigo != "QT011"),
        "{:?}",
        q.avisos
    );
}

/// I8: sem código digitado num tamanho com dois códigos digitados, a esquadria não adivinha
/// (não herda o J1 da lista). Ganha código automático próprio (J3, o próximo livre) e sai um aviso
/// QT011 que a nomeia.
#[test]
fn i8_sem_codigo_num_tamanho_com_dois_codigos_ganha_automatico_e_qt011() {
    let p = projeto_com_janelas(&[
        (500.0, 1200.0, Some("J1")),
        (1500.0, 1200.0, Some("J2")),
        (3000.0, 1200.0, None),
    ]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    assert_eq!(
        linhas_do_quadro(&q),
        vec![
            ("J1".to_string(), 1),
            ("J2".to_string(), 1),
            ("J3".to_string(), 1)
        ],
        "{:?}",
        linhas_do_quadro(&q)
    );
    let avisos: Vec<&str> = q
        .avisos
        .iter()
        .filter(|a| a.codigo == "QT011")
        .map(|a| a.texto.as_str())
        .collect();
    assert_eq!(avisos.len(), 1, "{:?}", q.avisos);
    assert!(
        avisos[0].starts_with("1 janela de 1,20 x 1,20 m (Sala: 1) ficou sem código digitado"),
        "{}",
        avisos[0]
    );
    assert!(avisos[0].contains("J1 e J2"), "{}", avisos[0]);
    assert!(
        avisos[0].contains("ela recebeu o automático J3"),
        "{}",
        avisos[0]
    );
    assert!(!avisos[0].contains("Digite"), "{}", avisos[0]);
}

/// I8: duas esquadrias sem código no mesmo tamanho de dois códigos digitados ficam na mesma linha
/// automática, e o tamanho tem um aviso só (com a quantidade).
#[test]
fn i8_duas_sem_codigo_no_mesmo_tamanho_ficam_juntas_com_um_aviso() {
    let p = projeto_com_janelas(&[
        (500.0, 1200.0, Some("J1")),
        (1500.0, 1200.0, Some("J2")),
        (3000.0, 1200.0, None),
        (3500.0, 1200.0, None),
    ]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    assert_eq!(
        linhas_do_quadro(&q),
        vec![
            ("J1".to_string(), 1),
            ("J2".to_string(), 1),
            ("J3".to_string(), 2)
        ]
    );
    let qt011: Vec<&str> = q
        .avisos
        .iter()
        .filter(|a| a.codigo == "QT011")
        .map(|a| a.texto.as_str())
        .collect();
    assert_eq!(qt011.len(), 1, "{:?}", q.avisos);
    assert!(
        qt011[0].starts_with("2 janelas de 1,20 x 1,20 m (Sala: 2) ficaram sem código digitado"),
        "{}",
        qt011[0]
    );
}

/// Janelas `(ambiente, posição, largura, código digitado)`: um ambiente de 8 m por nome, na
/// ordem em que aparece (o primeiro nome vira o primeiro ambiente do projeto).
fn projeto_com_janelas_por_ambiente(janelas: &[(&str, f64, f64, Option<&str>)]) -> Projeto {
    let mut p = Projeto::novo("codigos QT011 por ambiente");
    p.transacao("codigos QT011 por ambiente", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let mut paredes: Vec<(String, Id<Parede>)> = Vec::new();
        for (nome, ..) in janelas {
            if paredes.iter().any(|(n, _)| n == nome) {
                continue;
            }
            let amb = tx.inserir(Ambiente {
                nome: (*nome).into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: u32::try_from(paredes.len() + 1).unwrap_or(1),
            });
            let parede = tx.inserir(Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(8000.0, 0.0),
                espessura: 150.0,
                altura: 2800.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            paredes.push(((*nome).to_owned(), parede));
        }
        for (nome, pos, larg, cod) in janelas {
            let parede = paredes
                .iter()
                .find(|(n, _)| n == nome)
                .map(|(_, id)| *id)
                .expect("ambiente da janela");
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Janela,
                posicao: *pos,
                largura: *larg,
                altura: 1200.0,
                peitoril: 1000.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Correr,
                    folhas: 2,
                    material: None,
                    acabamento: String::new(),
                    codigo: cod.map(str::to_owned),
                }),
            });
        }
        Ok(())
    })
    .expect("montar projeto");
    p
}

/// QT011 (IMP-1): 300 janelas sem código no tamanho de dois códigos digitados dão um aviso só, com
/// a quantidade. Antes saíam 300 avisos com o mesmo texto.
#[test]
fn im1_300_janelas_sem_codigo_no_mesmo_tamanho_dao_um_aviso_so() {
    let mut janelas = vec![(500.0, 1200.0, Some("J1")), (1500.0, 1200.0, Some("J2"))];
    janelas.extend((0..300).map(|i| (3000.0 + f64::from(i) * 1300.0, 1200.0, None)));
    let p = projeto_com_janelas(&janelas);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    assert_eq!(
        linhas_do_quadro(&q).last(),
        Some(&("J3".to_string(), 300)),
        "{:?}",
        linhas_do_quadro(&q)
    );
    let qt011: Vec<&str> = q
        .avisos
        .iter()
        .filter(|a| a.codigo == "QT011")
        .map(|a| a.texto.as_str())
        .collect();
    assert_eq!(qt011.len(), 1, "{:?}", q.avisos);
    assert_eq!(
        qt011[0],
        "300 janelas de 1,20 x 1,20 m (Sala: 300) ficaram sem código digitado; esse tamanho tem \
         os códigos J1 e J2, e elas receberam o automático J3.",
    );
}

/// QT011 (IMP-1): a quantidade sai por ambiente, em ordem de nome (não na ordem de criação).
#[test]
fn im1_quantidade_por_ambiente_em_ordem_de_nome() {
    let p = projeto_com_janelas_por_ambiente(&[
        ("Torre", 500.0, 1200.0, Some("J1")),
        ("Torre", 1500.0, 1200.0, Some("J2")),
        ("Torre", 3000.0, 1200.0, None),
        ("Sala", 500.0, 1200.0, None),
        ("Sala", 1500.0, 1200.0, None),
    ]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    let qt011: Vec<&str> = q
        .avisos
        .iter()
        .filter(|a| a.codigo == "QT011")
        .map(|a| a.texto.as_str())
        .collect();
    assert_eq!(qt011.len(), 1, "{:?}", q.avisos);
    assert_eq!(
        qt011[0],
        "3 janelas de 1,20 x 1,20 m (Sala: 2, Torre: 1) ficaram sem código digitado; esse tamanho \
         tem os códigos J1 e J2, e elas receberam o automático J3.",
    );
}

/// QT011 (IMP-1): o texto segue as casas e o separador decimal do perfil.
#[test]
fn im1_texto_segue_casas_e_separador_do_perfil() {
    let p = projeto_com_janelas(&[
        (500.0, 1200.0, Some("J1")),
        (1500.0, 1200.0, Some("J2")),
        (3000.0, 1200.0, None),
    ]);
    let mut perfil = perfis_de_fabrica()[0].clone();
    perfil.numeros.casas_comprimento = 3;
    perfil.numeros.separador_decimal = SeparadorDecimal::Ponto;
    let q = calcular(&p, &perfil);
    let texto = q
        .avisos
        .iter()
        .find(|a| a.codigo == "QT011")
        .map(|a| a.texto.as_str())
        .expect("aviso QT011");
    assert!(
        texto.starts_with("1 janela de 1.200 x 1.200 m (Sala: 1) ficou"),
        "{texto}"
    );
}

/// I8: o espaço nas pontas do código digitado não separa o grupo (como antes).
#[test]
fn i8_espaco_nas_pontas_do_codigo_nao_separa_o_grupo() {
    let p = projeto_com_janelas(&[(500.0, 1200.0, Some("J1 ")), (1500.0, 1200.0, Some("J1"))]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    assert_eq!(linhas_do_quadro(&q), vec![("J1".to_string(), 2)]);
}

/// MEN-5: J1 de 600 mm e J2 de 604 mm caem na mesma medida de 2 casas, mas são linhas próprias. A
/// linha do J2 sai com a largura e a área dele, e não com as do J1.
#[test]
fn men5_codigos_de_medidas_proximas_tem_largura_e_area_proprias() {
    let p = projeto_com_janelas(&[(500.0, 600.0, Some("J1")), (1500.0, 604.0, Some("J2"))]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    let linha = |codigo: &str| {
        q.esquadrias
            .iter()
            .find(|e| e.codigo == codigo)
            .unwrap_or_else(|| panic!("linha do {codigo}: {:?}", linhas_do_quadro(&q)))
    };
    let (j1, j2) = (linha("J1"), linha("J2"));
    assert!((j1.largura_m - 0.6).abs() < 1e-9, "J1: {}", j1.largura_m);
    assert!((j2.largura_m - 0.604).abs() < 1e-9, "J2: {}", j2.largura_m);
    assert!(
        (j2.area_unitaria_m2 - 0.604 * 1.2).abs() < 1e-9,
        "J2: {}",
        j2.area_unitaria_m2
    );
}

/// Projeto com janelas `(nível, ambiente, posição, código digitado)`, todas de 1,20 m de largura,
/// e níveis `(nome, elevação)`. Há um ambiente por par (nível, nome). Nome vazio ou só de espaços
/// dá ambiente sem nome.
fn projeto_com_janelas_em_niveis(
    niveis: &[(&str, f64)],
    janelas: &[(&str, &str, f64, Option<&str>)],
) -> Projeto {
    let mut p = Projeto::novo("codigos QT011 por nível");
    p.transacao("codigos QT011 por nível", |tx| {
        let mut ids: Vec<(&str, Id<Nivel>)> = Vec::new();
        for (ordem, (nome, elevacao)) in niveis.iter().enumerate() {
            let id = tx.inserir(Nivel {
                nome: (*nome).into(),
                elevacao: *elevacao,
                pe_direito: 2800.0,
                ordem: u32::try_from(ordem).unwrap_or(0),
                etiquetas: vec![],
            });
            ids.push((*nome, id));
        }
        let mut paredes: Vec<(&str, &str, Id<Parede>)> = Vec::new();
        for (nivel, ambiente, ..) in janelas {
            if paredes.iter().any(|(n, a, _)| n == nivel && a == ambiente) {
                continue;
            }
            let id_nivel = ids
                .iter()
                .find(|(n, _)| n == nivel)
                .map(|(_, id)| *id)
                .expect("nível da janela");
            let amb = tx.inserir(Ambiente {
                nome: (*ambiente).into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(id_nivel),
                etiquetas: vec![],
                codigo: u32::try_from(paredes.len() + 1).unwrap_or(1),
            });
            let parede = tx.inserir(Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(8000.0, 0.0),
                espessura: 150.0,
                altura: 2800.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            paredes.push((*nivel, *ambiente, parede));
        }
        for (nivel, ambiente, pos, cod) in janelas {
            let parede = {
                paredes
                    .iter()
                    .find(|(n, a, _)| n == nivel && a == ambiente)
                    .map(|(_, _, id)| *id)
                    .expect("parede da janela")
            };
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Janela,
                posicao: *pos,
                largura: 1200.0,
                altura: 1200.0,
                peitoril: 1000.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Correr,
                    folhas: 2,
                    material: None,
                    acabamento: String::new(),
                    codigo: (*cod).map(str::to_owned),
                }),
            });
        }
        Ok(())
    })
    .expect("montar projeto");
    p
}

/// MEN-A: ambiente sem nome (vazio ou só espaços) e esquadria sem ambiente saem em linhas
/// separadas no aviso QT011, e não se misturam.
#[test]
fn men_a_ambiente_sem_nome_e_esquadria_sem_ambiente_nao_se_misturam() {
    let p = projeto_com_janelas_em_niveis(
        &[("Térreo", 0.0)],
        &[
            ("Térreo", "Sala", 500.0, Some("J1")),
            ("Térreo", "Sala", 1500.0, Some("J2")),
            ("Térreo", "", 3000.0, None),
            ("Térreo", "   ", 4500.0, None),
        ],
    );
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    let qt011: Vec<&str> = q
        .avisos
        .iter()
        .filter(|a| a.codigo == "QT011")
        .map(|a| a.texto.as_str())
        .collect();
    assert_eq!(
        qt011,
        vec![
            "2 janelas de 1,20 x 1,20 m (ambiente sem nome: 2) ficaram sem código digitado; esse \
             tamanho tem os códigos J1 e J2, e elas receberam o automático J3."
        ],
        "{:?}",
        q.avisos
    );
}

/// MEN-B: ambientes de mesmo nome em níveis diferentes saem separados, com o nível entre
/// parênteses. Só o nome que se repete leva o nível (Cozinha não leva). Ordem: a do nível
/// (elevação), não a de criação.
#[test]
fn men_b_mesmo_nome_em_niveis_diferentes_sai_separado_com_o_nivel() {
    let janelas = [
        ("Térreo", "Sala", 500.0, Some("J1")),
        ("Térreo", "Sala", 1500.0, Some("J2")),
        ("Superior", "Banheiro", 500.0, None),
        ("Térreo", "Banheiro", 500.0, None),
        ("Térreo", "Banheiro", 1500.0, None),
        ("Térreo", "Cozinha", 3000.0, None),
    ];
    let esperado = "4 janelas de 1,20 x 1,20 m (Banheiro (Térreo): 2, Banheiro (Superior): 1, \
                    Cozinha: 1) ficaram sem código digitado; esse tamanho tem os códigos J1 e J2, \
                    e elas receberam o automático J3.";
    // Ordem dos níveis na criação não muda o aviso.
    for niveis in [
        [("Térreo", 0.0), ("Superior", 2800.0)],
        [("Superior", 2800.0), ("Térreo", 0.0)],
    ] {
        let p = projeto_com_janelas_em_niveis(&niveis, &janelas);
        let q = calcular(&p, &perfis_de_fabrica()[0]);
        let qt011: Vec<&str> = q
            .avisos
            .iter()
            .filter(|a| a.codigo == "QT011")
            .map(|a| a.texto.as_str())
            .collect();
        assert_eq!(qt011, vec![esperado], "{:?}", q.avisos);
    }
}

/// Aviso QT011 (c): as medidas saem com pelo menos 2 casas, mesmo quando o perfil pede 0 ou 1.
#[test]
fn qt011_medidas_do_aviso_tem_pelo_menos_2_casas() {
    let p = projeto_com_janelas(&[
        (500.0, 1250.0, Some("J1")),
        (1500.0, 1250.0, Some("J2")),
        (3000.0, 1250.0, None),
    ]);
    for casas in [0_u8, 1] {
        let mut perfil = perfis_de_fabrica()[0].clone();
        perfil.numeros.casas_comprimento = casas;
        let q = calcular(&p, &perfil);
        let texto = q
            .avisos
            .iter()
            .find(|a| a.codigo == "QT011")
            .map(|a| a.texto.as_str())
            .expect("aviso QT011");
        assert!(
            texto.starts_with("1 janela de 1,25 x 1,20 m (Sala: 1) ficou"),
            "casas {casas}: {texto}"
        );
    }
}
