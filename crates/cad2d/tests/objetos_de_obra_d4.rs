use std::path::Path;

use cad2d::vistas::{
    Escopo, EstiloDeHachura, Olhar, ParametrosVista, gerar_corte, gerar_planta, para_dxf, para_svg,
};
use modelo::{
    Agua, Ambiente, CaminhoDaEscada, Cobertura, Escada, Fase, LadoReferencia, Laje, Nivel, Parede,
    PontoPlanta, Projeto, TipoDeEscada,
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
