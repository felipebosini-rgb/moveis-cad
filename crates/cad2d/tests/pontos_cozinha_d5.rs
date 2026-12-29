//! Teste de aceite D5: cozinha com 10 pontos de instalação (3 sem altura) → planta + elevação SVG.

use std::path::PathBuf;

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_elevacao, gerar_planta, para_svg};
use modelo::{
    Ambiente, ApoioDoPonto, CaminhoDoCano, Comodo, Entidade2D, Fase, Forma2D, Id, LadoReferencia,
    Nivel, Parede, Ponto, PontoPlanta, Projeto, SentidoDoCano, TipoDePonto, TrechoDoCano,
};

fn montar_cozinha_10_pontos() -> (Projeto, modelo::Id<Nivel>, modelo::Id<Parede>) {
    let mut p = Projeto::novo("Cozinha D5");
    let ((nivel, p_norte), _) = p
        .transacao("criar cozinha D5", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let mk_parede = |a: (f64, f64), b: (f64, f64)| Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            };
            let p_norte = tx.inserir(mk_parede((0.0, 2800.0), (3600.0, 2800.0)));
            let p_sul = tx.inserir(mk_parede((3600.0, 0.0), (0.0, 0.0)));
            let _p_leste = tx.inserir(mk_parede((3600.0, 2800.0), (3600.0, 0.0)));
            let _p_oeste = tx.inserir(mk_parede((0.0, 0.0), (0.0, 2800.0)));

            let comodo = tx.inserir(Comodo {
                nome: "Cozinha".into(),
                nivel,
                ambiente: Some(amb),
                pe_direito: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(3600.0, 0.0),
                    PontoPlanta::novo(3600.0, 2800.0),
                    PontoPlanta::novo(0.0, 2800.0),
                ],
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });

            let pontos = [
                (
                    TipoDePonto::TomadaBaixa,
                    ApoioDoPonto::Parede {
                        parede: p_norte,
                        posicao: 400.0,
                        lado_referencia: true,
                    },
                    Some(300.0),
                ),
                (
                    TipoDePonto::TomadaMedia,
                    ApoioDoPonto::Parede {
                        parede: p_norte,
                        posicao: 900.0,
                        lado_referencia: true,
                    },
                    Some(1100.0),
                ),
                (
                    TipoDePonto::TomadaAlta,
                    ApoioDoPonto::Parede {
                        parede: p_norte,
                        posicao: 1400.0,
                        lado_referencia: true,
                    },
                    Some(2100.0),
                ),
                (
                    TipoDePonto::AguaFria,
                    ApoioDoPonto::Parede {
                        parede: p_norte,
                        posicao: 1900.0,
                        lado_referencia: true,
                    },
                    Some(600.0),
                ),
                (
                    TipoDePonto::AguaQuente,
                    ApoioDoPonto::Parede {
                        parede: p_norte,
                        posicao: 2150.0,
                        lado_referencia: true,
                    },
                    Some(600.0),
                ),
                (
                    TipoDePonto::Esgoto,
                    ApoioDoPonto::Parede {
                        parede: p_norte,
                        posicao: 2400.0,
                        lado_referencia: true,
                    },
                    None,
                ),
                (
                    TipoDePonto::Gas,
                    ApoioDoPonto::Parede {
                        parede: p_norte,
                        posicao: 3000.0,
                        lado_referencia: true,
                    },
                    None,
                ),
                (
                    TipoDePonto::Interruptor,
                    ApoioDoPonto::Parede {
                        parede: p_sul,
                        posicao: 600.0,
                        lado_referencia: true,
                    },
                    Some(1100.0),
                ),
                (
                    TipoDePonto::LuzDeTeto,
                    ApoioDoPonto::Forro {
                        comodo,
                        ponto: PontoPlanta::novo(1800.0, 1400.0),
                    },
                    None,
                ),
                (
                    TipoDePonto::Ralo,
                    ApoioDoPonto::Piso {
                        comodo,
                        ponto: PontoPlanta::novo(2400.0, 2200.0),
                    },
                    Some(0.0),
                ),
            ];

            for (tipo, apoio, altura) in pontos {
                tx.inserir(Ponto {
                    tipo,
                    apoio,
                    altura,
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok((nivel, p_norte))
        })
        .expect("cozinha válida");
    (p, nivel, p_norte)
}

#[test]
fn cozinha_10_pontos_gera_planta_e_elevacao_com_a_definir() {
    let (projeto, nivel, parede_norte) = montar_cozinha_10_pontos();
    let params = ParametrosVista::default();

    let mut planta = gerar_planta(&projeto, Escopo::Nivel(Some(nivel)), &params);
    let tem_ax_pontos = planta
        .documento
        .modelo
        .iter()
        .any(|e| e.comuns.camada == "AX-PONTOS");
    assert!(tem_ax_pontos, "planta deve conter entidades em AX-PONTOS");

    let n_a_definir_planta = planta
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.as_str()),
            _ => None,
        })
        // A etiqueta de cômodo sem piso também diz "A DEFINIR", mas ela tem "|" (área | N.A. | piso):
        // aqui conta-se só a do ponto, que é "sigla A DEFINIR".
        .filter(|t| t.contains("A DEFINIR") && !t.contains('|'))
        .count();
    assert_eq!(
        n_a_definir_planta, 3,
        "3 pontos sem altura devem mostrar A DEFINIR na planta"
    );

    let mut elevacao = gerar_elevacao(&projeto, parede_norte, Olhar::ParaEsquerda, &params);
    let n_a_definir_elev = elevacao
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.as_str()),
            _ => None,
        })
        .filter(|t| t.contains("A DEFINIR"))
        .count();
    assert_eq!(
        n_a_definir_elev, 2,
        "2 pontos sem altura na parede norte devem mostrar A DEFINIR na elevação"
    );

    // B9: mesma regra do D7, com a pasta de testes do cargo.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("aceite-d5");
    if std::fs::create_dir_all(&dir).is_ok() {
        let svg_planta = para_svg(&mut planta.documento, params.escala);
        let svg_elev = para_svg(&mut elevacao.documento, params.escala);
        let _ = std::fs::write(dir.join("d5-cozinha-planta.svg"), svg_planta);
        let _ = std::fs::write(dir.join("d5-cozinha-elevacao.svg"), svg_elev);
    }
}

/// Registro na parede norte, com altura de 1100 mm (o ponto tem altura definida).
fn ponto_registro(tipo: TipoDePonto, parede: Id<Parede>, cano: Vec<CaminhoDoCano>) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao: 1000.0,
            lado_referencia: true,
        },
        altura: Some(1100.0),
        cano,
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

/// Quantas válvulas (polilinha fechada de 4 vértices em AX-PONTOS) e quantos rótulos que começam com
/// `prefixo` há.
fn valvulas_e_rotulos<'a>(
    entidades: impl Iterator<Item = &'a Entidade2D>,
    prefixo: &str,
) -> (usize, usize) {
    let (mut valvulas, mut rotulos) = (0, 0);
    for e in entidades {
        match &e.forma {
            Forma2D::Polilinha(pl)
                if e.comuns.camada == "AX-PONTOS" && pl.fechada && pl.vertices.len() == 4 =>
            {
                valvulas += 1;
            }
            Forma2D::Texto(t) if t.valor.starts_with(prefixo) => rotulos += 1,
            _ => {}
        }
    }
    (valvulas, rotulos)
}

/// Registro de água (RA) e de gás (RG): cada um sai com a válvula na planta e na elevação, e com o rótulo da sigla.
#[test]
fn registros_de_parede_saem_com_valvula_na_planta_e_na_elevacao() {
    for (tipo, prefixo) in [
        (TipoDePonto::RegistroDeAgua, "RA "),
        (TipoDePonto::RegistroDeGas, "RG "),
    ] {
        let (mut projeto, nivel, parede_norte) = montar_cozinha_10_pontos();
        let params = ParametrosVista::default();
        let planta_antes = gerar_planta(&projeto, Escopo::Nivel(Some(nivel)), &params);
        let elev_antes = gerar_elevacao(&projeto, parede_norte, Olhar::ParaEsquerda, &params);
        let (valvulas_planta_antes, _) =
            valvulas_e_rotulos(planta_antes.documento.modelo.iter(), prefixo);
        let (valvulas_elev_antes, _) =
            valvulas_e_rotulos(elev_antes.documento.modelo.iter(), prefixo);

        projeto
            .transacao("registro", |tx| {
                tx.inserir(ponto_registro(tipo, parede_norte, Vec::new()));
                Ok::<_, modelo::Erro>(())
            })
            .expect("registro válido");

        let planta = gerar_planta(&projeto, Escopo::Nivel(Some(nivel)), &params);
        let elev = gerar_elevacao(&projeto, parede_norte, Olhar::ParaEsquerda, &params);
        let (valvulas_planta, rotulos_planta) =
            valvulas_e_rotulos(planta.documento.modelo.iter(), prefixo);
        let (valvulas_elev, rotulos_elev) =
            valvulas_e_rotulos(elev.documento.modelo.iter(), prefixo);

        assert_eq!(
            valvulas_planta,
            valvulas_planta_antes + 1,
            "{tipo:?}, planta: uma válvula a mais"
        );
        assert_eq!(
            valvulas_elev,
            valvulas_elev_antes + 1,
            "{tipo:?}, elevação: uma válvula a mais"
        );
        assert_eq!(
            rotulos_planta, 1,
            "{tipo:?}, planta: rótulo que começa com {prefixo:?}"
        );
        assert_eq!(
            rotulos_elev, 1,
            "{tipo:?}, elevação: rótulo que começa com {prefixo:?}"
        );
    }
}

#[test]
fn cano_preenchido_nao_muda_as_entidades_da_planta_nem_da_elevacao() {
    let (mut projeto, nivel, parede_norte) = montar_cozinha_10_pontos();
    let params = ParametrosVista::default();
    let id_registro = Id::<Ponto>::novo();
    projeto
        .transacao("registro sem cano", |tx| {
            tx.inserir_com_id(
                id_registro,
                ponto_registro(TipoDePonto::RegistroDeAgua, parede_norte, Vec::new()),
            )?;
            Ok::<_, modelo::Erro>(())
        })
        .expect("registro sem cano");
    let planta_sem = gerar_planta(&projeto, Escopo::Nivel(Some(nivel)), &params);
    let elev_sem = gerar_elevacao(&projeto, parede_norte, Olhar::ParaEsquerda, &params);

    let caminho = CaminhoDoCano {
        trechos: vec![
            TrechoDoCano {
                sentido: SentidoDoCano::Cima,
                comprimento: Some(500.0),
            },
            TrechoDoCano {
                sentido: SentidoDoCano::Inicio,
                comprimento: Some(800.0),
            },
            TrechoDoCano {
                sentido: SentidoDoCano::Cima,
                comprimento: None,
            },
        ],
    };
    projeto
        .transacao("registro com cano", |tx| {
            tx.substituir(
                id_registro,
                ponto_registro(TipoDePonto::RegistroDeAgua, parede_norte, vec![caminho]),
            )?;
            Ok::<_, modelo::Erro>(())
        })
        .expect("registro com cano");
    let planta_com = gerar_planta(&projeto, Escopo::Nivel(Some(nivel)), &params);
    let elev_com = gerar_elevacao(&projeto, parede_norte, Olhar::ParaEsquerda, &params);

    assert!(
        planta_sem
            .documento
            .modelo
            .iter()
            .eq(planta_com.documento.modelo.iter()),
        "o caminho da tubulação não pode mudar a planta"
    );
    assert!(
        elev_sem
            .documento
            .modelo
            .iter()
            .eq(elev_com.documento.modelo.iter()),
        "o caminho da tubulação não pode mudar a elevação"
    );
}
