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
    Abertura, Agua, Ambiente, ApoioDoPonto, COR_POR_CAMADA, Camada, CaminhoDaEscada, Chapa,
    Cobertura, Comodo, Desenho2D, Documento2D, DonoDesenho, ESPESSURA_POR_CAMADA, Entidade2D,
    Escada, Fase, Fitas, Forma2D, Forro, Id, LadoReferencia, Laje, Material, Medida, Movel, Nivel,
    Origem, Papel, Parede, Piso, Polilinha, Ponto, PontoPlanta, Projeto, Propriedades,
    TipoAbertura, TipoDeEscada, TipoDePonto, TipoMaterial, Transformacao, Veio,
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
                medidas_travadas: Vec::new(),
            });
            let c_coz = tx.inserir(Comodo {
                nome: "Cozinha".into(),
                nivel: terreo,
                ambiente: Some(amb_t),
                contorno: ret(4500.0, 0.0, 8000.0, 3500.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            let c_bwt = tx.inserir(Comodo {
                nome: "Banheiro Térreo".into(),
                nivel: terreo,
                ambiente: Some(amb_t),
                contorno: ret(4500.0, 3500.0, 8000.0, 6000.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            let c_d1 = tx.inserir(Comodo {
                nome: "Dormitório 1".into(),
                nivel: superior,
                ambiente: Some(amb_s),
                contorno: ret(0.0, 0.0, 4000.0, 6000.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            let c_d2 = tx.inserir(Comodo {
                nome: "Dormitório 2".into(),
                nivel: superior,
                ambiente: Some(amb_s),
                contorno: ret(4000.0, 0.0, 8000.0, 3800.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            let _c_bws = tx.inserir(Comodo {
                nome: "Banheiro Superior".into(),
                nivel: superior,
                ambiente: Some(amb_s),
                contorno: ret(4000.0, 3800.0, 8000.0, 6000.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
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
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: obs.into(),
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }

            // Lote / terreno na camada AX-REF-TERRENO (14 m x 12 m envolvendo a casa com recuos).
            tx.inserir(desenho_do_terreno([
                (-3000.0, -3000.0),
                (11000.0, -3000.0),
                (11000.0, 9000.0),
                (-3000.0, 9000.0),
            ]));

            Ok((terreo, superior))
        })
        .expect("casa D7 válida");

    CasaD7 {
        projeto,
        nivel_terreo,
        nivel_superior,
    }
}

/// O terreno (camada `AX-REF-TERRENO`) como desenho do projeto, com os vértices dados em mm.
#[allow(dead_code)]
fn desenho_do_terreno(vertices: [(f64, f64); 4]) -> Desenho2D {
    let mut doc_lote = Documento2D::novo();
    doc_lote.unidade = 4;
    doc_lote.camadas.push(Camada::nova(CAMADA_REF_TERRENO));
    let mut pl = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for (x, y) in vertices {
        pl.acrescentar(x, y, 0.0);
    }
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
    Desenho2D {
        nome: "Terreno".into(),
        dono: DonoDesenho::Projeto,
        documento: doc_lote,
        origem: modelo::OrigemDesenho::Livre,
    }
}

/// Casa-teste completa (D7, item 10): a casa base mais o que o ouro do caderno cobre a mais. Três
/// móveis (dois no Térreo, um no Superior, cada um com base e tampo), um objeto a demolir (a parede
/// de divisa entre a Cozinha e o Banheiro Térreo) e o terreno com divisa inclinada (a divisa norte
/// sobe de (-3000, 7500) até (11000, 9000)). Os 12 pontos e as 8 aberturas são os da base.
#[allow(dead_code)]
pub fn montar_casa_d7_completa() -> CasaD7 {
    let mut casa = montar_casa_d7();
    let p = &mut casa.projeto;
    let amb_t = ambiente_com_nome(p, "Pavimento Térreo");
    let amb_s = ambiente_com_nome(p, "Pavimento Superior");
    let divisa = parede_com_trecho(p, amb_t, (4500.0, 3500.0), (8000.0, 3500.0));
    let terreno = p
        .desenhos()
        .iter()
        .find(|(_, d)| d.nome == "Terreno")
        .map(|(id, _)| id)
        .expect("terreno da casa-teste");
    p.transacao("completar casa-teste D7", |tx| {
        tx.alterar(divisa, |w: &mut Parede| w.fase = Fase::Demolir)?;
        tx.remover(terreno)?;
        tx.inserir(desenho_do_terreno([
            (-3000.0, -3000.0),
            (11000.0, -3000.0),
            (11000.0, 9000.0),
            (-3000.0, 7500.0),
        ]));
        let mat = tx.inserir(Material {
            nome: "MDF 18".into(),
            codigo: "MDF-18".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_mm(18.0).expect("medida"),
                comprimento: Medida::de_mm(2750.0).expect("medida"),
                largura: Medida::de_mm(1850.0).expect("medida"),
                tem_veio: false,
                refilo: Medida::de_mm(0.0).expect("medida"),
            },
            cor: None,
            textura: None,
            aparencia: None,
        });
        // (ambiente, nome, posição (x, y) no ambiente, medidas (largura, profundidade, altura)).
        for (amb, nome, (x, y), (w, d, h)) in [
            (amb_t, "Balcão", (300.0, 5000.0), (1800.0, 600.0, 900.0)),
            (amb_t, "Armário", (4600.0, 2800.0), (2000.0, 600.0, 2200.0)),
            (amb_s, "Cama", (500.0, 4500.0), (1600.0, 2000.0, 500.0)),
        ] {
            let movel = tx.inserir(Movel {
                ambiente: amb,
                nome: nome.into(),
                posicao: Transformacao::translacao(x, y, 0.0),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: None,
            });
            // Base e tampo (duas chapas de 18 mm): o contorno do móvel na planta.
            for (papel, z) in [(Papel::Base, 0.0), (Papel::Tampo, h - 18.0)] {
                tx.inserir(Chapa {
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel,
                    comprimento: Medida::de_mm(w).expect("medida"),
                    largura: Medida::de_mm(d).expect("medida"),
                    espessura: Medida::de_mm(18.0).expect("medida"),
                    material: mat,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao {
                        translacao: [0.0, 0.0, z],
                        rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    },
                    etiquetas: vec![],
                    numero: 0,
                });
            }
        }
        Ok(())
    })
    .expect("casa-teste completa");
    casa
}

#[allow(dead_code)]
fn ambiente_com_nome(p: &Projeto, nome: &str) -> Id<Ambiente> {
    p.ambientes()
        .iter()
        .find(|(_, a)| a.nome == nome)
        .map(|(id, _)| id)
        .expect("ambiente da casa-teste")
}

/// A parede do ambiente que vai de `a` até `b` (a ordem dos pontos não importa).
#[allow(dead_code)]
fn parede_com_trecho(p: &Projeto, amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Id<Parede> {
    let mesmo = |q: PontoPlanta, (x, y): (f64, f64)| q.x == x && q.y == y;
    p.paredes()
        .iter()
        .find(|(_, w)| {
            w.ambiente == amb
                && ((mesmo(w.inicio, a) && mesmo(w.fim, b))
                    || (mesmo(w.inicio, b) && mesmo(w.fim, a)))
        })
        .map(|(id, _)| id)
        .expect("parede da casa-teste")
}
