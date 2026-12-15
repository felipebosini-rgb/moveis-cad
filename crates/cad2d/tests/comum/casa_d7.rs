//! Casa-teste de ouro do D7:
//! - 2 pavimentos (`Térreo` 0 mm / PD 3000 mm, `Superior` 3000 mm / PD 2800 mm)
//! - 6 cômodos (Sala, Cozinha, Banheiro Térreo, Dormitório 1, Dormitório 2, Banheiro Superior)
//! - 8 aberturas (portas e janelas)
//! - 1 escada ligando Térreo → Superior
//! - 2 lajes (piso do Térreo e entrepiso do Superior)
//! - 1 cobertura de 4 águas com 1 água sem caimento (`None` → `A DEFINIR`)
//! - 12 pontos de instalação com 3 sem altura (`None` → `A DEFINIR`)
//! - Contorno do lote na camada `AX-REF-TERRENO`

use cad2d::vistas::CAMADA_REF_TERRENO;
use modelo::{
    Abertura, Agua, Ambiente, ApoioDoPonto, COR_POR_CAMADA, Camada, CaminhoDaEscada, Cobertura,
    Comodo, Desenho2D, Documento2D, DonoDesenho, ESPESSURA_POR_CAMADA, Entidade2D, Escada, Fase,
    Forma2D, Forro, Id, LadoReferencia, Laje, Nivel, Parede, Piso, Polilinha, Ponto, PontoPlanta,
    Projeto, Propriedades, TipoAbertura, TipoDeEscada, TipoDePonto,
};

// Cada teste usa só parte da casa: os níveis nem sempre são lidos.
#[allow(dead_code)]
pub struct CasaD7 {
    pub projeto: Projeto,
    pub nivel_terreo: Id<Nivel>,
    pub nivel_superior: Id<Nivel>,
}

pub fn montar_casa_d7() -> CasaD7 {
    let mut projeto = Projeto::novo("Residência Ouro D7");
    let ((nivel_terreo, nivel_superior), _) = projeto
        .transacao("montar casa-teste D7", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 3000.0,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: vec![],
            });

            let amb_t = tx.inserir(Ambiente {
                nome: "Pavimento Térreo".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(terreo),
                etiquetas: vec![],
                codigo: 1,
            });
            let amb_s = tx.inserir(Ambiente {
                nome: "Pavimento Superior".into(),
                pe_direito: 2800.0,
                ordem: 1,
                nivel: Some(superior),
                etiquetas: vec![],
                codigo: 2,
            });

            let parede = |amb: Id<Ambiente>, alt: f64, a: (f64, f64), b: (f64, f64)| Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: alt,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            };

            // Térreo: retângulo 8000 x 6000 mm dividido em Sala, Cozinha e Banheiro Térreo.
            let pt_sul = tx.inserir(parede(amb_t, 3000.0, (0.0, 0.0), (8000.0, 0.0)));
            let pt_leste = tx.inserir(parede(amb_t, 3000.0, (8000.0, 0.0), (8000.0, 6000.0)));
            let pt_norte = tx.inserir(parede(amb_t, 3000.0, (8000.0, 6000.0), (0.0, 6000.0)));
            let pt_oeste = tx.inserir(parede(amb_t, 3000.0, (0.0, 6000.0), (0.0, 0.0)));
            let pt_div1 = tx.inserir(parede(amb_t, 3000.0, (4500.0, 0.0), (4500.0, 6000.0)));
            let pt_div2 = tx.inserir(parede(amb_t, 3000.0, (4500.0, 3500.0), (8000.0, 3500.0)));

            // Superior: mesmo perímetro 8000 x 6000 mm dividido em Dormitório 1, Dormitório 2, Banheiro Superior.
            let ps_sul = tx.inserir(parede(amb_s, 2800.0, (0.0, 0.0), (8000.0, 0.0)));
            let ps_leste = tx.inserir(parede(amb_s, 2800.0, (8000.0, 0.0), (8000.0, 6000.0)));
            let ps_norte = tx.inserir(parede(amb_s, 2800.0, (8000.0, 6000.0), (0.0, 6000.0)));
            let _ps_oeste = tx.inserir(parede(amb_s, 2800.0, (0.0, 6000.0), (0.0, 0.0)));
            let ps_div1 = tx.inserir(parede(amb_s, 2800.0, (4000.0, 0.0), (4000.0, 6000.0)));
            let _ps_div2 = tx.inserir(parede(amb_s, 2800.0, (4000.0, 3800.0), (8000.0, 3800.0)));

            // 8 Aberturas (portas e janelas).
            let ab =
                |par: Id<Parede>, tipo: TipoAbertura, pos: f64, larg: f64, alt: f64, peit: f64| {
                    Abertura {
                        parede: par,
                        tipo,
                        posicao: pos,
                        largura: larg,
                        altura: alt,
                        peitoril: peit,
                        sentido: None,
                        detalhe: None,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                    }
                };
            tx.inserir(ab(pt_sul, TipoAbertura::Porta, 1300.0, 900.0, 2100.0, 0.0));
            tx.inserir(ab(
                pt_sul,
                TipoAbertura::Janela,
                5200.0,
                1500.0,
                1200.0,
                1000.0,
            ));
            tx.inserir(ab(
                pt_norte,
                TipoAbertura::Janela,
                1500.0,
                1500.0,
                1200.0,
                1000.0,
            ));
            tx.inserir(ab(pt_div1, TipoAbertura::Porta, 1000.0, 800.0, 2100.0, 0.0));
            tx.inserir(ab(pt_div2, TipoAbertura::Porta, 1200.0, 700.0, 2100.0, 0.0));
            tx.inserir(ab(
                ps_sul,
                TipoAbertura::Janela,
                1300.0,
                1500.0,
                1200.0,
                1000.0,
            ));
            tx.inserir(ab(
                ps_norte,
                TipoAbertura::Janela,
                5000.0,
                1200.0,
                1000.0,
                1100.0,
            ));
            tx.inserir(ab(ps_div1, TipoAbertura::Porta, 1200.0, 800.0, 2100.0, 0.0));

            // 6 Cômodos.
            let ret = |x0: f64, y0: f64, x1: f64, y1: f64| {
                vec![
                    PontoPlanta::novo(x0, y0),
                    PontoPlanta::novo(x1, y0),
                    PontoPlanta::novo(x1, y1),
                    PontoPlanta::novo(x0, y1),
                ]
            };
            let c_sala = tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel: terreo,
                ambiente: Some(amb_t),
                contorno: ret(0.0, 0.0, 4500.0, 6000.0),
                pe_direito: None,
                etiquetas: vec![],
            });
            let c_coz = tx.inserir(Comodo {
                nome: "Cozinha".into(),
                nivel: terreo,
                ambiente: Some(amb_t),
                contorno: ret(4500.0, 0.0, 8000.0, 3500.0),
                pe_direito: None,
                etiquetas: vec![],
            });
            let c_bwt = tx.inserir(Comodo {
                nome: "Banheiro Térreo".into(),
                nivel: terreo,
                ambiente: Some(amb_t),
                contorno: ret(4500.0, 3500.0, 8000.0, 6000.0),
                pe_direito: None,
                etiquetas: vec![],
            });
            let c_d1 = tx.inserir(Comodo {
                nome: "Dormitório 1".into(),
                nivel: superior,
                ambiente: Some(amb_s),
                contorno: ret(0.0, 0.0, 4000.0, 6000.0),
                pe_direito: None,
                etiquetas: vec![],
            });
            let c_d2 = tx.inserir(Comodo {
                nome: "Dormitório 2".into(),
                nivel: superior,
                ambiente: Some(amb_s),
                contorno: ret(4000.0, 0.0, 8000.0, 3800.0),
                pe_direito: None,
                etiquetas: vec![],
            });
            let _c_bws = tx.inserir(Comodo {
                nome: "Banheiro Superior".into(),
                nivel: superior,
                ambiente: Some(amb_s),
                contorno: ret(4000.0, 3800.0, 8000.0, 6000.0),
                pe_direito: None,
                etiquetas: vec![],
            });

            // Pisos e forros (deixando Banheiro Superior sem piso/forro para testar A DEFINIR no quadro).
            for (cid, piso_acab, forro_acab) in [
                (c_sala, "Porcelanato 90x90", "Gesso liso"),
                (c_coz, "Porcelanato acetinado", "Gesso liso"),
                (c_bwt, "Cerâmica antiderrapante", "Gesso acartonado RU"),
                (c_d1, "Vinílico amadeirado", "Gesso liso"),
                (c_d2, "Vinílico amadeirado", "Gesso liso"),
            ] {
                tx.inserir(Piso {
                    comodo: cid,
                    acabamento: piso_acab.into(),
                    material: None,
                    espessura: 15.0,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
                tx.inserir(Forro {
                    comodo: cid,
                    acabamento: forro_acab.into(),
                    material: None,
                    altura: 2600.0,
                    espessura: 20.0,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }

            // 2 Lajes.
            tx.inserir(Laje {
                nome: "Laje Térreo".into(),
                nivel: terreo,
                ambiente: None,
                material: None,
                contorno: ret(0.0, 0.0, 8000.0, 6000.0),
                aberturas: vec![],
                elevacao_topo: 0.0,
                espessura: 150.0,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            tx.inserir(Laje {
                nome: "Laje Superior".into(),
                nivel: superior,
                ambiente: None,
                material: None,
                contorno: ret(0.0, 0.0, 8000.0, 6000.0),
                aberturas: vec![],
                elevacao_topo: 0.0,
                espessura: 150.0,
                fase: Fase::Existente,
                etiquetas: vec![],
            });

            // 1 Escada reta ligando Térreo → Superior.
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(1200.0, 1500.0),
                    fim: PontoPlanta::novo(1200.0, 5000.0),
                },
                largura: 1000.0,
                degraus: 16,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: vec![],
            });

            // 1 Cobertura de 4 águas com 1 água sem caimento (None -> pendência A DEFINIR).
            tx.inserir(Cobertura {
                nivel: superior,
                contorno: ret(0.0, 0.0, 8000.0, 6000.0),
                aguas: vec![
                    Agua {
                        aresta_baixa: (0, 1),
                        caimento: Some(30.0),
                    },
                    Agua {
                        aresta_baixa: (1, 2),
                        caimento: Some(30.0),
                    },
                    Agua {
                        aresta_baixa: (2, 3),
                        caimento: Some(30.0),
                    },
                    Agua {
                        aresta_baixa: (3, 0),
                        caimento: None, // A DEFINIR
                    },
                ],
                beiral: 600.0,
                platibanda: None,
                material: None,
                acabamento: "Telha cerâmica".into(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });

            // 12 Pontos de instalação (9 com altura definida + 3 com altura None -> pendências).
            let pts_def: [(TipoDePonto, ApoioDoPonto, Option<f64>, &str); 12] = [
                (
                    TipoDePonto::TomadaBaixa,
                    ApoioDoPonto::Parede {
                        parede: pt_oeste,
                        posicao: 800.0,
                        lado_referencia: true,
                    },
                    Some(300.0),
                    "T1",
                ),
                (
                    TipoDePonto::TomadaBaixa,
                    ApoioDoPonto::Parede {
                        parede: pt_oeste,
                        posicao: 2400.0,
                        lado_referencia: true,
                    },
                    Some(300.0),
                    "T2",
                ),
                (
                    TipoDePonto::Interruptor,
                    ApoioDoPonto::Parede {
                        parede: pt_sul,
                        posicao: 2300.0,
                        lado_referencia: true,
                    },
                    Some(1100.0),
                    "I1",
                ),
                (
                    TipoDePonto::TomadaMedia,
                    ApoioDoPonto::Parede {
                        parede: pt_leste,
                        posicao: 1200.0,
                        lado_referencia: true,
                    },
                    Some(1100.0),
                    "T3",
                ),
                (
                    TipoDePonto::AguaFria,
                    ApoioDoPonto::Parede {
                        parede: pt_leste,
                        posicao: 2000.0,
                        lado_referencia: true,
                    },
                    Some(600.0),
                    "AF1",
                ),
                (
                    TipoDePonto::Esgoto,
                    ApoioDoPonto::Parede {
                        parede: pt_leste,
                        posicao: 2200.0,
                        lado_referencia: true,
                    },
                    Some(500.0),
                    "ES1",
                ),
                (
                    TipoDePonto::Gas,
                    ApoioDoPonto::Parede {
                        parede: pt_leste,
                        posicao: 2800.0,
                        lado_referencia: true,
                    },
                    Some(800.0),
                    "G1",
                ),
                (
                    TipoDePonto::LuzDeTeto,
                    ApoioDoPonto::Forro {
                        comodo: c_sala,
                        ponto: PontoPlanta::novo(2250.0, 3000.0),
                    },
                    Some(2600.0),
                    "L1",
                ),
                (
                    TipoDePonto::LuzDeTeto,
                    ApoioDoPonto::Forro {
                        comodo: c_coz,
                        ponto: PontoPlanta::novo(6250.0, 1750.0),
                    },
                    Some(2600.0),
                    "L2",
                ),
                // 3 pontos sem altura definida (A DEFINIR):
                (
                    TipoDePonto::TomadaAlta,
                    ApoioDoPonto::Parede {
                        parede: pt_leste,
                        posicao: 3100.0,
                        lado_referencia: true,
                    },
                    None,
                    "Coifa",
                ),
                (
                    TipoDePonto::TomadaDeUsoEspecifico,
                    ApoioDoPonto::Parede {
                        parede: ps_leste,
                        posicao: 4500.0,
                        lado_referencia: true,
                    },
                    None,
                    "Chuveiro",
                ),
                (
                    TipoDePonto::Dados,
                    ApoioDoPonto::Parede {
                        parede: ps_sul,
                        posicao: 3200.0,
                        lado_referencia: true,
                    },
                    None,
                    "Dados",
                ),
            ];
            for (tipo, apoio, altura, obs) in pts_def {
                tx.inserir(Ponto {
                    tipo,
                    apoio,
                    altura,
                    circuito: None,
                    observacao: obs.into(),
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }

            // Lote / terreno na camada AX-REF-TERRENO (14 m x 12 m envolvendo a casa com recuos).
            let mut doc_lote = Documento2D::novo();
            doc_lote.unidade = 4;
            doc_lote.camadas.push(Camada::nova(CAMADA_REF_TERRENO));
            let mut pl = Polilinha {
                fechada: true,
                ..Polilinha::default()
            };
            pl.acrescentar(-3000.0, -3000.0, 0.0);
            pl.acrescentar(11000.0, -3000.0, 0.0);
            pl.acrescentar(11000.0, 9000.0, 0.0);
            pl.acrescentar(-3000.0, 9000.0, 0.0);
            doc_lote.modelo.push(Entidade2D {
                id: Id::novo(),
                comuns: Propriedades {
                    camada: CAMADA_REF_TERRENO.into(),
                    cor: COR_POR_CAMADA,
                    espessura: ESPESSURA_POR_CAMADA,
                    ..Propriedades::default()
                },
                forma: Forma2D::Polilinha(pl),
            });
            tx.inserir(Desenho2D {
                nome: "Terreno".into(),
                dono: DonoDesenho::Projeto,
                documento: doc_lote,
            });

            Ok((terreo, superior))
        })
        .expect("casa D7 válida");

    CasaD7 {
        projeto,
        nivel_terreo,
        nivel_superior,
    }
}
