use ifc::{exportar, perfis_de_fabrica};
use modelo::{
    Agua, CaminhoDaEscada, Cobertura, Escada, Fase, Laje, Nivel, PontoPlanta, Projeto, TipoDeEscada,
};

#[test]
fn exportacao_ifc_inclui_laje_cobertura_escada_e_rampa() {
    let mut projeto = Projeto::novo("Casa IFC D4");
    projeto
        .transacao("objetos de obra", |tx| {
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
            let contorno = vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(6000.0, 0.0),
                PontoPlanta::novo(6000.0, 4000.0),
                PontoPlanta::novo(0.0, 4000.0),
            ];
            tx.inserir(Laje {
                nome: "Laje 1".into(),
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
                beiral: 500.0,
                platibanda: None,
                material: None,
                acabamento: "Telha".into(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(500.0, 1000.0),
                    fim: PontoPlanta::novo(4500.0, 1000.0),
                },
                largura: 1200.0,
                degraus: 16,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(500.0, 3000.0),
                    fim: PontoPlanta::novo(40000.0, 3000.0),
                },
                largura: 1500.0,
                degraus: 2,
                tipo: TipoDeEscada::Rampa,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            Ok(())
        })
        .unwrap();

    let perfil = &perfis_de_fabrica()[0];
    let exp = exportar(&projeto, perfil, 1_765_000_000).unwrap();
    assert_eq!(exp.contagens.lajes, 1);
    assert_eq!(exp.contagens.coberturas, 1);
    assert_eq!(exp.contagens.escadas, 2);

    let texto = std::str::from_utf8(exp.arquivos.get(ifc::NOME_DO_IFC).unwrap()).unwrap();
    assert!(texto.contains("IFCSLAB("), "deve conter IfcSlab");
    assert!(texto.contains("IFCROOF("), "deve conter IfcRoof");
    assert!(texto.contains("IFCSTAIR("), "deve conter IfcStair");
    assert!(texto.contains("IFCRAMP("), "deve conter IfcRamp");
    assert!(
        texto.contains("IFCRELAGGREGATES("),
        "deve conter IfcRelAggregates das águas da cobertura"
    );
}

/// MEN-1: um L com giro acima de 150 graus não tem patamar, e com 2 espelhos não tem piso: não sobra
/// sólido nenhum. O IFC4 não aceita `Items` vazio, então a escada não sai (e a contagem é zero).
#[test]
fn escada_em_l_sem_piso_nem_patamar_nao_sai_com_items_vazio() {
    let mut projeto = Projeto::novo("Escada sem sólido");
    projeto
        .transacao("escada", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 2800.0,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: Vec::new(),
            });
            // A segunda perna gira 160 graus em relação à primeira.
            let (sen, cos) = 160f64.to_radians().sin_cos();
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::EmL {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    canto: PontoPlanta::novo(1000.0, 0.0),
                    fim: PontoPlanta::novo(1000.0 + 1000.0 * cos, 1000.0 * sen),
                    patamar: 600.0,
                },
                largura: 1000.0,
                degraus: 2,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            Ok(())
        })
        .unwrap();

    let perfil = &perfis_de_fabrica()[0];
    let exp = exportar(&projeto, perfil, 1_765_000_000).unwrap();
    assert_eq!(exp.contagens.escadas, 0, "a escada sem sólido não sai");
    let texto = std::str::from_utf8(exp.arquivos.get(ifc::NOME_DO_IFC).unwrap()).unwrap();
    assert!(
        !texto.contains("IFCSTAIR("),
        "não pode sair IfcStair com Items vazio"
    );
}
