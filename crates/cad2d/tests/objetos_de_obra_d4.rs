use std::path::Path;

use cad2d::vistas::{
    Escopo, EstiloDeHachura, Olhar, ParametrosVista, camadas, gerar_corte, gerar_fachada,
    gerar_planta, para_dxf, para_svg,
};
use modelo::{
    Agua, Ambiente, CaminhoDaEscada, Cobertura, DirecaoCardeal, Documento2D, Escada, Fase, Forma2D,
    LadoReferencia, Laje, Nivel, Parede, PontoPlanta, Projeto, TipoDeEscada,
};

fn casa_de_exemplo() -> (Projeto, modelo::Id<Nivel>) {
    let mut projeto = Projeto::novo("Casa D4");
    let mut terreo_id = None;

    projeto
        .transacao("criar casa de exemplo D4", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 3000.0,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: Vec::new(),
            });
            terreo_id = Some(terreo);

            let sala = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(terreo),
                etiquetas: Vec::new(),
                codigo: 1,
            });
            for (a, b) in [
                ((0.0, 0.0), (8000.0, 0.0)),
                ((8000.0, 0.0), (8000.0, 6000.0)),
                ((8000.0, 6000.0), (0.0, 6000.0)),
                ((0.0, 6000.0), (0.0, 0.0)),
            ] {
                tx.inserir(Parede {
                    ambiente: sala,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2800.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
            }

            let contorno = vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(8000.0, 0.0),
                PontoPlanta::novo(8000.0, 6000.0),
                PontoPlanta::novo(0.0, 6000.0),
            ];

            tx.inserir(Laje {
                nome: "Laje Térreo".into(),
                nivel: terreo,
                ambiente: None,
                material: None,
                contorno: contorno.clone(),
                aberturas: Vec::new(),
                elevacao_topo: 0.0,
                espessura: 150.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            tx.inserir(Laje {
                nome: "Laje Cobertura".into(),
                nivel: terreo,
                ambiente: None,
                material: None,
                contorno: contorno.clone(),
                aberturas: Vec::new(),
                elevacao_topo: 2800.0,
                espessura: 180.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });

            tx.inserir(Cobertura {
                nivel: superior,
                contorno,
                aguas: vec![
                    Agua {
                        aresta_baixa: (0, 1),
                        caimento: Some(30.0),
                    },
                    Agua {
                        aresta_baixa: (2, 3),
                        caimento: Some(30.0),
                    },
                ],
                beiral: 600.0,
                platibanda: Some(400.0),
                material: None,
                acabamento: "Telha cerâmica".into(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });

            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(1000.0, 2500.0),
                    fim: PontoPlanta::novo(5800.0, 2500.0),
                },
                largura: 1200.0,
                degraus: 17,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });

            Ok(())
        })
        .unwrap();

    (projeto, terreo_id.unwrap())
}

#[test]
fn casa_exemplo_gera_planta_e_corte_com_laje_cobertura_e_escada() {
    let (projeto, terreo) = casa_de_exemplo();
    let p = ParametrosVista {
        hachura: EstiloDeHachura::Diagonal,
        ..ParametrosVista::default()
    };

    let mut planta = gerar_planta(&projeto, Escopo::Nivel(Some(terreo)), &p);
    let tem_escada_planta = planta
        .documento
        .modelo
        .iter()
        .any(|e| e.comuns.camada == "AX-ESCADA");
    assert!(
        tem_escada_planta,
        "a planta deve conter entidades na camada AX-ESCADA"
    );

    let mut corte = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        PontoPlanta::novo(0.0, 2500.0),
        PontoPlanta::novo(8000.0, 2500.0),
        Olhar::ParaEsquerda,
        &p,
    );
    let tem_laje = corte
        .documento
        .modelo
        .iter()
        .any(|e| e.comuns.camada == "AX-LAJE");
    let tem_cobertura = corte
        .documento
        .modelo
        .iter()
        .any(|e| e.comuns.camada == "AX-COBERTURA");
    let tem_escada_corte = corte
        .documento
        .modelo
        .iter()
        .any(|e| e.comuns.camada == "AX-ESCADA");
    assert!(tem_laje, "o corte deve conter laje em AX-LAJE");
    // A5 (PR 4): o corte é de um nível. A cobertura desta casa está no Superior, então sai no
    // corte do Superior, na cota relativa ao piso dele, e não flutua sobre o corte do Térreo.
    assert!(
        !tem_cobertura,
        "a cobertura do Superior não sai no corte do Térreo"
    );
    let superior = projeto
        .niveis()
        .iter()
        .find(|(_, n)| n.nome == "Superior")
        .map(|(id, _)| id)
        .unwrap();
    let corte_superior = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(superior)),
        PontoPlanta::novo(0.0, 2500.0),
        PontoPlanta::novo(8000.0, 2500.0),
        Olhar::ParaEsquerda,
        &p,
    );
    assert!(
        corte_superior
            .documento
            .modelo
            .iter()
            .any(|e| e.comuns.camada == "AX-COBERTURA"),
        "o corte do Superior deve conter a cobertura em AX-COBERTURA"
    );
    assert!(tem_escada_corte, "o corte deve conter escada em AX-ESCADA");

    if let Ok(dir) = std::env::var("AX_SAIDA_ACEITE_D4") {
        let pasta = Path::new(&dir);
        std::fs::create_dir_all(pasta).unwrap();
        let svg_corte = para_svg(&mut corte.documento, p.escala_valida());
        std::fs::write(pasta.join("d4-casa-corte.svg"), &svg_corte).unwrap();
        let svg_planta = para_svg(&mut planta.documento, p.escala_valida());
        std::fs::write(pasta.join("d4-casa-planta.svg"), &svg_planta).unwrap();
        let dxf_corte = para_dxf(&corte).unwrap();
        std::fs::write(pasta.join("d4-casa-corte.dxf"), &dxf_corte.bytes).unwrap();
    }
}

/// Retângulo 10 x 6 m com 4 águas a 30%, no nível Térreo (pé-direito 3000 mm), e a cumeeira em
/// 900 mm. Para R3: o perfil real do telhado no corte e na fachada.
fn projeto_quatro_aguas_a_30() -> Projeto {
    let mut p = Projeto::novo("R3");
    p.transacao("cobertura de 4 águas", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 3000.0,
            ordem: 0,
            etiquetas: vec![],
        });
        tx.inserir(Cobertura {
            nivel,
            contorno: vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(10_000.0, 0.0),
                PontoPlanta::novo(10_000.0, 6_000.0),
                PontoPlanta::novo(0.0, 6_000.0),
            ],
            aguas: (0..4)
                .map(|i| Agua {
                    aresta_baixa: (i, (i + 1) % 4),
                    caimento: Some(30.0),
                })
                .collect(),
            beiral: 0.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .unwrap();
    p
}

/// Altura superior da cobertura (camada COBERTURA) na abscissa `x` do desenho: a maior cota entre
/// as arestas das polilinhas que cruzam `x`.
fn topo_da_cobertura_em(doc: &Documento2D, x: f64) -> f64 {
    let mut topo = f64::NEG_INFINITY;
    for e in doc
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::COBERTURA)
    {
        if let Forma2D::Polilinha(pl) = &e.forma {
            let n = pl.vertices.len();
            for i in 0..n {
                let (p, q) = (pl.vertices[i], pl.vertices[(i + 1) % n]);
                if (p.x - x) * (q.x - x) <= 0.0 && (p.x - q.x).abs() > 1e-9 {
                    let t = (x - p.x) / (q.x - p.x);
                    topo = topo.max(p.y + t * (q.y - p.y));
                }
            }
        }
    }
    topo
}

/// R3 (revisão do PR 130): corte em y = 1000 (fora da cumeeira) mostra a altura do plano cortado,
/// 1000 x 0,30 = 300 mm, e não o triângulo até a cumeeira de 900 mm. Com a espessura de 120 mm e
/// o pé-direito de 3000 mm, o topo no meio do corte sai em 3420 mm.
#[test]
fn r3_corte_fora_da_cumeeira_mostra_a_altura_do_plano_cortado() {
    let p = projeto_quatro_aguas_a_30();
    let nivel = p.niveis().iter().next().unwrap().0;
    // Plano em y = 1000, de x = -500 a 10500 (a vista mostra x + 500 no eixo horizontal).
    let v = gerar_corte(
        &p,
        Escopo::Nivel(Some(nivel)),
        PontoPlanta::novo(-500.0, 1000.0),
        PontoPlanta::novo(10_500.0, 1000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let topo = topo_da_cobertura_em(&v.documento, 5_500.0);
    assert!(
        (topo - 3420.0).abs() < 1.0,
        "topo do telhado no corte em y=1000: {topo} (300 mm de subida sobre o pé-direito de 3000, mais 120 de espessura)"
    );
}

/// R3: corte pela cumeeira (y = 3000) mostra o trapézio: sobe dos beirais até a cumeeira de 900 mm
/// (que vai de x = 3000 a 7000), fica nela e desce do outro lado. Nos pontos de x = 1500, 5000 e
/// 8500 mm do modelo: 3570, 4020 e 3570 mm (com 120 mm de espessura).
#[test]
fn r3_corte_pela_cumeeira_mostra_o_trapezio() {
    let p = projeto_quatro_aguas_a_30();
    let nivel = p.niveis().iter().next().unwrap().0;
    let v = gerar_corte(
        &p,
        Escopo::Nivel(Some(nivel)),
        PontoPlanta::novo(-500.0, 3000.0),
        PontoPlanta::novo(10_500.0, 3000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    for (x_plano, esperado) in [(1_500.0, 3570.0), (5_000.0, 4020.0), (8_500.0, 3570.0)] {
        let topo = topo_da_cobertura_em(&v.documento, x_plano + 500.0);
        assert!(
            (topo - esperado).abs() < 1.0,
            "corte pela cumeeira em x={x_plano}: topo {topo} (esperado {esperado})"
        );
    }
}

/// R3: a fachada (olhando para o norte) mostra a silhueta da cobertura: sobe do beiral até os
/// 900 mm da cumeeira, com o platô entre x = 3000 e 7000 mm. Com a espessura de 120 mm (S6, como o
/// corte): 3570 em x = 1500, 4020 em x = 5000 e 3570 em x = 8500 (o pé-direito é 3000).
#[test]
fn r3_fachada_mostra_a_silhueta_e_nao_um_triangulo() {
    let p = projeto_quatro_aguas_a_30();
    let v = gerar_fachada(&p, DirecaoCardeal::Norte, &ParametrosVista::default());
    for (x, esperado) in [(1_500.0, 3570.0), (5_000.0, 4020.0), (8_500.0, 3570.0)] {
        let topo = topo_da_cobertura_em(&v.documento, x);
        assert!(
            (topo - esperado).abs() < 1.0,
            "fachada norte em x={x}: topo {topo} (esperado {esperado})"
        );
    }
    // Pelo sul a vista espelha o eixo: a abscissa do desenho é -x do modelo.
    let v = gerar_fachada(&p, DirecaoCardeal::Sul, &ParametrosVista::default());
    for (x, esperado) in [(-1_500.0, 3570.0), (-5_000.0, 4020.0), (-8_500.0, 3570.0)] {
        let topo = topo_da_cobertura_em(&v.documento, x);
        assert!(
            (topo - esperado).abs() < 1.0,
            "fachada sul em x={x}: topo {topo} (esperado {esperado})"
        );
    }
}

/// R3: 2 águas opostas (empena), vistas do beiral (pelo norte, paralelas à cumeeira): o telhado é
/// um retângulo até a cumeeira de 900 mm, do começo ao fim do vão, sem o triângulo.
#[test]
fn r3_duas_aguas_vistas_do_beiral_sao_um_retangulo() {
    let mut p = Projeto::novo("R3 2 águas");
    p.transacao("cobertura de 2 águas", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 3000.0,
            ordem: 0,
            etiquetas: vec![],
        });
        tx.inserir(Cobertura {
            nivel,
            contorno: vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(10_000.0, 0.0),
                PontoPlanta::novo(10_000.0, 6_000.0),
                PontoPlanta::novo(0.0, 6_000.0),
            ],
            aguas: vec![
                Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                },
                Agua {
                    aresta_baixa: (2, 3),
                    caimento: Some(30.0),
                },
            ],
            beiral: 0.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .unwrap();
    let v = gerar_fachada(&p, DirecaoCardeal::Norte, &ParametrosVista::default());
    for x in [1_000.0, 3_000.0, 5_000.0, 9_000.0] {
        let topo = topo_da_cobertura_em(&v.documento, x);
        assert!(
            (topo - 4020.0).abs() < 1.0,
            "2 águas vistas do beiral em x={x}: topo {topo} (esperado 4020: a cumeeira de 3900 mais 120 de espessura)"
        );
    }
}

/// S6 (revisão 2 do PR 130): a cumeeira sai na mesma cota no corte e na fachada (3000 + 900 + 120).
#[test]
fn s6_cumeeira_na_mesma_cota_no_corte_e_na_fachada() {
    let p = projeto_quatro_aguas_a_30();
    let nivel = p.niveis().iter().next().unwrap().0;
    let corte = gerar_corte(
        &p,
        Escopo::Nivel(Some(nivel)),
        PontoPlanta::novo(-500.0, 3_000.0),
        PontoPlanta::novo(10_500.0, 3_000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let fachada = gerar_fachada(&p, DirecaoCardeal::Norte, &ParametrosVista::default());
    let no_corte = topo_da_cobertura_em(&corte.documento, 5_500.0);
    let na_fachada = topo_da_cobertura_em(&fachada.documento, 5_000.0);
    assert!(
        (no_corte - 4020.0).abs() < 1.0,
        "cumeeira no corte: {no_corte}"
    );
    assert!(
        (no_corte - na_fachada).abs() < 1.0,
        "cumeeira no corte ({no_corte}) e na fachada ({na_fachada}) devem ser a mesma cota"
    );
}

/// R4 (revisão do PR 130): com o escopo sem nível (ambientes sem nível num projeto de um nível), o
/// corte usa o nível mais baixo para as lajes, coberturas e escadas, como a planta de forro (PR
/// 129). Antes a laje do Térreo sumia do corte, porque nenhum nível era o "nível" do corte.
#[test]
fn r4_corte_sem_nivel_mostra_a_laje_do_nivel_mais_baixo() {
    let mut p = Projeto::novo("R4");
    let cantos = [(0.0, 0.0), (6000.0, 0.0), (6000.0, 4000.0), (0.0, 4000.0)];
    let terreo = p
        .transacao("casa sem nível", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 2950.0,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Casa".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 1,
            });
            for i in 0..4 {
                let (a, b) = (cantos[i], cantos[(i + 1) % 4]);
                tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2800.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            tx.inserir(Laje {
                nome: "Laje do térreo".into(),
                nivel: terreo,
                ambiente: None,
                material: None,
                contorno: cantos
                    .iter()
                    .map(|&(x, y)| PontoPlanta::novo(x, y))
                    .collect(),
                aberturas: vec![],
                elevacao_topo: 0.0,
                espessura: 150.0,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(terreo)
        })
        .unwrap()
        .0;
    let corte = |escopo: Escopo| {
        gerar_corte(
            &p,
            escopo,
            PontoPlanta::novo(-500.0, 2000.0),
            PontoPlanta::novo(6500.0, 2000.0),
            Olhar::ParaEsquerda,
            &ParametrosVista::default(),
        )
    };
    let laje_no_corte = |escopo: Escopo| {
        corte(escopo)
            .documento
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == camadas::LAJE)
            // A linha do topo das paredes também usa a camada LAJE: a laje é a polilinha.
            .filter(|e| matches!(e.forma, Forma2D::Polilinha(_)))
            .count()
    };
    let sem_nivel = laje_no_corte(Escopo::Nivel(None));
    let do_terreo = laje_no_corte(Escopo::Nivel(Some(terreo)));
    assert!(
        do_terreo > 0,
        "o corte do térreo tem que mostrar a laje dele"
    );
    assert_eq!(
        sem_nivel, do_terreo,
        "o escopo sem nível devia cortar a laje do nível mais baixo (Térreo)"
    );
}
