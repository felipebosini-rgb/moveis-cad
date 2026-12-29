//! Gerador de desenhos sintéticos (`Documento2D` + `Gabarito` exato) e testes de fronteira
//! do comparador de reconhecimento (etapa D0).

use std::collections::BTreeMap;

use modelo::{
    Arco, Bloco, Camada, Documento2D, Entidade2D, Fase, Folha, Forma2D, Insercao, Janela,
    LadoPorta, LadoReferencia, Linha, PontoPlanta, Propriedades, SentidoAbertura, Texto,
    TipoAbertura, Vetor3D,
};
use reconhecimento::{
    AberturaGabarito, AberturaProposta, Certeza, ClasseCamada, CodigoAviso, CodigoDeMotivo,
    ComodoGabarito, ComodoProposto, Gabarito, Origem, OrigemValor, ParedeGabarito, ParedeProposta,
    PerfilDeReconhecimento, Proposta, area_poligono, comparar_proposta, formatar_tabela_agregada,
    iou_poligonos, reconhecer,
};

/// Um caso sintético de teste: nome curto, documento 2D e gabarito exato.
pub struct CasoSintetico {
    pub nome: &'static str,
    pub documento: Documento2D,
    pub gabarito: Gabarito,
}

fn props_camada(camada: &str) -> Propriedades {
    Propriedades {
        camada: camada.to_string(),
        ..Propriedades::default()
    }
}

fn linha(camada: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x1, y1, 0.0),
            fim: Vetor3D::novo(x2, y2, 0.0),
        }),
        props_camada(camada),
    )
}

fn arco(camada: &str, cx: f64, cy: f64, raio: f64, ang_ini: f64, ang_fim: f64) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Arco(Arco {
            centro: Vetor3D::novo(cx, cy, 0.0),
            raio,
            angulo_inicio: ang_ini,
            angulo_fim: ang_fim,
        }),
        props_camada(camada),
    )
}

fn texto(camada: &str, x: f64, y: f64, valor: &str) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Texto(Texto {
            posicao: Vetor3D::novo(x, y, 0.0),
            altura: 150.0,
            valor: valor.to_string(),
            ..Texto::default()
        }),
        props_camada(camada),
    )
}

fn doc_mm() -> Documento2D {
    let mut doc = Documento2D {
        unidade: 4, // milímetros
        ..Documento2D::default()
    };
    for nome in ["ALVENARIA", "PORTAS", "JANELAS", "TEXTO", "COTAS"] {
        doc.camadas.push(Camada::nova(nome));
    }
    doc
}

/// Desenha duas faces paralelas de uma parede horizontal ou vertical com recorte nas pontas.
#[allow(clippy::too_many_arguments)]
fn adicionar_parede_faces(
    entidades: &mut Vec<Entidade2D>,
    camada: &str,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    espessura: f64,
    ext_inicio_esq: f64,
    ext_fim_esq: f64,
    ext_inicio_dir: f64,
    ext_fim_dir: f64,
) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let meia = espessura * 0.5;

    entidades.push(linha(
        camada,
        x1 - ux * ext_inicio_esq + nx * meia,
        y1 - uy * ext_inicio_esq + ny * meia,
        x2 + ux * ext_fim_esq + nx * meia,
        y2 + uy * ext_fim_esq + ny * meia,
    ));
    entidades.push(linha(
        camada,
        x1 - ux * ext_inicio_dir - nx * meia,
        y1 - uy * ext_inicio_dir - ny * meia,
        x2 + ux * ext_fim_dir - nx * meia,
        y2 + uy * ext_fim_dir - ny * meia,
    ));
}

/// Caso 1: sala retangular fechada de 5000 x 4000 mm (eixos), paredes de 150 mm.
pub fn caso_sala_retangular() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    let m = e * 0.5;
    // Parede sul (eixo y=0, x: 0..5000): esq=interna (+y), dir=externa (-y)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        5000.0,
        0.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    // Parede norte (eixo y=4000, x: 0..5000): esq=externa (+y), dir=interna (-y)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        4000.0,
        5000.0,
        4000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    // Parede oeste (eixo x=0, y: 0..4000): esq=externa (-x), dir=interna (+x)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        0.0,
        4000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    // Parede leste (eixo x=5000, y: 0..4000): esq=interna (-x), dir=externa (+x)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        5000.0,
        0.0,
        5000.0,
        4000.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    doc.modelo.push(texto("TEXTO", 2500.0, 2000.0, "SALA"));

    let contorno = vec![
        PontoPlanta::novo(75.0, 75.0),
        PontoPlanta::novo(4925.0, 75.0),
        PontoPlanta::novo(4925.0, 3925.0),
        PontoPlanta::novo(75.0, 3925.0),
    ];
    let gabarito = Gabarito {
        paredes: vec![
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(5000.0, 0.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 4000.0),
                fim: PontoPlanta::novo(5000.0, 4000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(0.0, 4000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(5000.0, 0.0),
                fim: PontoPlanta::novo(5000.0, 4000.0),
                espessura: e,
            },
        ],
        aberturas: vec![],
        comodos: vec![ComodoGabarito {
            nome: "SALA".to_string(),
            area_m2: area_poligono(&contorno) / 1e6,
            contorno,
        }],
        ..Gabarito::default()
    };
    CasoSintetico {
        nome: "sala_retangular",
        documento: doc,
        gabarito,
    }
}

/// Caso 2: planta em L (6 paredes de 150 mm formando um único cômodo em L).
pub fn caso_planta_em_l() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    let m = e * 0.5;
    // Eixos: (0,0)-(6000,0)-(6000,3000)-(3000,3000)-(3000,6000)-(0,6000)-(0,0)
    // Sul: (0,0)->(6000,0)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        6000.0,
        0.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    // Leste baixa: (6000,0)->(6000,3000)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        6000.0,
        0.0,
        6000.0,
        3000.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    // Degrau horizontal: (3000,3000)->(6000,3000)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        3000.0,
        3000.0,
        6000.0,
        3000.0,
        e,
        -m,
        m,
        m,
        -m,
    );
    // Degrau vertical: (3000,3000)->(3000,6000)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        3000.0,
        3000.0,
        3000.0,
        6000.0,
        e,
        m,
        -m,
        -m,
        m,
    );
    // Norte alta: (0,6000)->(3000,6000)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        6000.0,
        3000.0,
        6000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    // Oeste: (0,0)->(0,6000)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        0.0,
        6000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    doc.modelo.push(texto("TEXTO", 1500.0, 1500.0, "ESTAR"));

    let contorno = vec![
        PontoPlanta::novo(75.0, 75.0),
        PontoPlanta::novo(5925.0, 75.0),
        PontoPlanta::novo(5925.0, 2925.0),
        PontoPlanta::novo(2925.0, 2925.0),
        PontoPlanta::novo(2925.0, 5925.0),
        PontoPlanta::novo(75.0, 5925.0),
    ];
    let gabarito = Gabarito {
        paredes: vec![
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(6000.0, 0.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(6000.0, 0.0),
                fim: PontoPlanta::novo(6000.0, 3000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(3000.0, 3000.0),
                fim: PontoPlanta::novo(6000.0, 3000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(3000.0, 3000.0),
                fim: PontoPlanta::novo(3000.0, 6000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 6000.0),
                fim: PontoPlanta::novo(3000.0, 6000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(0.0, 6000.0),
                espessura: e,
            },
        ],
        aberturas: vec![],
        comodos: vec![ComodoGabarito {
            nome: "ESTAR".to_string(),
            area_m2: area_poligono(&contorno) / 1e6,
            contorno,
        }],
        ..Gabarito::default()
    };
    CasoSintetico {
        nome: "planta_em_l",
        documento: doc,
        gabarito,
    }
}

/// Caso 3: junção em T (sala retangular dividida ao meio por parede interna).
pub fn caso_juncao_em_t() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    let m = e * 0.5;
    // Perímetro 6000 x 4000
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        6000.0,
        0.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        4000.0,
        6000.0,
        4000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        0.0,
        4000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        6000.0,
        0.0,
        6000.0,
        4000.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    // Divisória interna em x=3000, y: 75..3925 (encosta nas faces internas formando dois T)
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        3000.0,
        75.0,
        3000.0,
        3925.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    doc.modelo.push(texto("TEXTO", 1500.0, 2000.0, "QUARTO 1"));
    doc.modelo.push(texto("TEXTO", 4500.0, 2000.0, "QUARTO 2"));

    let c1 = vec![
        PontoPlanta::novo(75.0, 75.0),
        PontoPlanta::novo(2925.0, 75.0),
        PontoPlanta::novo(2925.0, 3925.0),
        PontoPlanta::novo(75.0, 3925.0),
    ];
    let c2 = vec![
        PontoPlanta::novo(3075.0, 75.0),
        PontoPlanta::novo(5925.0, 75.0),
        PontoPlanta::novo(5925.0, 3925.0),
        PontoPlanta::novo(3075.0, 3925.0),
    ];
    let gabarito = Gabarito {
        paredes: vec![
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(6000.0, 0.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 4000.0),
                fim: PontoPlanta::novo(6000.0, 4000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(0.0, 4000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(6000.0, 0.0),
                fim: PontoPlanta::novo(6000.0, 4000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(3000.0, 0.0),
                fim: PontoPlanta::novo(3000.0, 4000.0),
                espessura: e,
            },
        ],
        aberturas: vec![],
        comodos: vec![
            ComodoGabarito {
                nome: "QUARTO 1".to_string(),
                area_m2: area_poligono(&c1) / 1e6,
                contorno: c1,
            },
            ComodoGabarito {
                nome: "QUARTO 2".to_string(),
                area_m2: area_poligono(&c2) / 1e6,
                contorno: c2,
            },
        ],
        ..Gabarito::default()
    };
    CasoSintetico {
        nome: "juncao_em_t",
        documento: doc,
        gabarito,
    }
}

/// Caso 4: junção em X (perímetro 6000 x 6000 com duas paredes cruzadas ao centro, 4 cômodos).
pub fn caso_juncao_em_x() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    let m = e * 0.5;
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        6000.0,
        0.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        6000.0,
        6000.0,
        6000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        0.0,
        6000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        6000.0,
        0.0,
        6000.0,
        6000.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    // Cruzamento interno em x=3000 e y=3000
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        3000.0,
        75.0,
        3000.0,
        2925.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        3000.0,
        3075.0,
        3000.0,
        5925.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        75.0,
        3000.0,
        2925.0,
        3000.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        3075.0,
        3000.0,
        5925.0,
        3000.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );

    let quads = [
        ("Q1", 75.0, 75.0, 2925.0, 2925.0),
        ("Q2", 3075.0, 75.0, 5925.0, 2925.0),
        ("Q3", 75.0, 3075.0, 2925.0, 5925.0),
        ("Q4", 3075.0, 3075.0, 5925.0, 5925.0),
    ];
    let mut comodos = Vec::new();
    for (nome, x0, y0, x1, y1) in quads {
        doc.modelo
            .push(texto("TEXTO", (x0 + x1) * 0.5, (y0 + y1) * 0.5, nome));
        let contorno = vec![
            PontoPlanta::novo(x0, y0),
            PontoPlanta::novo(x1, y0),
            PontoPlanta::novo(x1, y1),
            PontoPlanta::novo(x0, y1),
        ];
        comodos.push(ComodoGabarito {
            nome: nome.to_string(),
            area_m2: area_poligono(&contorno) / 1e6,
            contorno,
        });
    }
    let gabarito = Gabarito {
        paredes: vec![
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(6000.0, 0.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 6000.0),
                fim: PontoPlanta::novo(6000.0, 6000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(0.0, 6000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(6000.0, 0.0),
                fim: PontoPlanta::novo(6000.0, 6000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(3000.0, 0.0),
                fim: PontoPlanta::novo(3000.0, 6000.0),
                espessura: e,
            },
            ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 3000.0),
                fim: PontoPlanta::novo(6000.0, 3000.0),
                espessura: e,
            },
        ],
        aberturas: vec![],
        comodos,
        ..Gabarito::default()
    };
    CasoSintetico {
        nome: "juncao_em_x",
        documento: doc,
        gabarito,
    }
}

/// Caso 5: paredes isoladas com espessuras 90, 140, 190 e 250 mm.
pub fn caso_espessuras_variadas() -> CasoSintetico {
    let mut doc = doc_mm();
    let espessuras = [90.0, 140.0, 190.0, 250.0];
    let mut paredes = Vec::new();
    for (i, &e) in espessuras.iter().enumerate() {
        let y = i as f64 * 1200.0;
        adicionar_parede_faces(
            &mut doc.modelo,
            "ALVENARIA",
            0.0,
            y,
            3000.0,
            y,
            e,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        paredes.push(ParedeGabarito {
            inicio: PontoPlanta::novo(0.0, y),
            fim: PontoPlanta::novo(3000.0, y),
            espessura: e,
        });
    }
    CasoSintetico {
        nome: "espessuras_variadas",
        documento: doc,
        gabarito: Gabarito {
            paredes,
            aberturas: vec![],
            comodos: vec![],
            ..Gabarito::default()
        },
    }
}

/// Caso 6: 4 portas de giro em paredes horizontais cobrindo os 4 sentidos.
pub fn caso_porta_giro_quatro_sentidos() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    let l = 800.0;
    // Dobradiça: a referência é +n (+y) e `Esquerda` é a ponta do fim do eixo (convenção do
    // modelo, docs/cad2d-rastreio.md, D7). Com o centro do arco perto do começo do vão
    // (x = 1000) a dobradiça é `Direita`, e perto do fim (x = 1800), `Esquerda`. O gabarito
    // estava com a convenção invertida e o teste passava só por concordar com o código (I1).
    let casos = [
        // (y, dobradica, abre_para_referencia (+y = true), cx, cy, folha_x2, folha_y2, ang_ini, ang_fim)
        (
            0.0,
            LadoPorta::Direita,
            true,
            1000.0,
            75.0,
            1000.0,
            875.0,
            0.0,
            90.0,
        ),
        (
            2500.0,
            LadoPorta::Esquerda,
            true,
            1800.0,
            2575.0,
            1800.0,
            3375.0,
            90.0,
            180.0,
        ),
        (
            5000.0,
            LadoPorta::Direita,
            false,
            1000.0,
            4925.0,
            1000.0,
            4125.0,
            270.0,
            360.0,
        ),
        (
            7500.0,
            LadoPorta::Esquerda,
            false,
            1800.0,
            7425.0,
            1800.0,
            6625.0,
            180.0,
            270.0,
        ),
    ];
    let mut paredes = Vec::new();
    let mut aberturas = Vec::new();
    for (idx, &(y, dobradica, abre_ref, cx, cy, fx2, fy2, a0, a1)) in casos.iter().enumerate() {
        // Trecho antes do vão (0..1000) e depois do vão (1800..3000)
        adicionar_parede_faces(
            &mut doc.modelo,
            "ALVENARIA",
            0.0,
            y,
            1000.0,
            y,
            e,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        adicionar_parede_faces(
            &mut doc.modelo,
            "ALVENARIA",
            1800.0,
            y,
            3000.0,
            y,
            e,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        // Folha + arco da porta
        doc.modelo.push(linha("PORTAS", cx, cy, fx2, fy2));
        doc.modelo.push(arco("PORTAS", cx, cy, l, a0, a1));

        paredes.push(ParedeGabarito {
            inicio: PontoPlanta::novo(0.0, y),
            fim: PontoPlanta::novo(3000.0, y),
            espessura: e,
        });
        aberturas.push(AberturaGabarito {
            parede: idx,
            tipo: TipoAbertura::Porta,
            posicao: 1000.0,
            largura: l,
            sentido: Some(SentidoAbertura {
                dobradica,
                abre_para_referencia: abre_ref,
            }),
        });
    }
    CasoSintetico {
        nome: "porta_giro_quatro_sentidos",
        documento: doc,
        gabarito: Gabarito {
            paredes,
            aberturas,
            comodos: vec![],
            ..Gabarito::default()
        },
    }
}

/// Caso 7: porta de correr (vão de 1600 mm com 2 folhas paralelas sobrepostas afastadas 40 mm).
pub fn caso_porta_de_correr() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        1000.0,
        0.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        2600.0,
        0.0,
        4000.0,
        0.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    // Duas folhas paralelas afastadas 40 mm e sobrepostas em 100 mm
    doc.modelo.push(linha("PORTAS", 1000.0, 20.0, 1850.0, 20.0));
    doc.modelo
        .push(linha("PORTAS", 1750.0, -20.0, 2600.0, -20.0));

    CasoSintetico {
        nome: "porta_de_correr",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(4000.0, 0.0),
                espessura: e,
            }],
            aberturas: vec![AberturaGabarito {
                parede: 0,
                tipo: TipoAbertura::Porta,
                posicao: 1000.0,
                largura: 1600.0,
                sentido: None,
            }],
            comodos: vec![],
            ..Gabarito::default()
        },
    }
}

/// Caso 8: janela com 2 linhas e janela com 3 linhas de caixilho.
pub fn caso_janelas_duas_e_tres_linhas() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    // Parede 0 (y=0): janela 2 linhas de 1200 mm em x=1000..2200
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        1000.0,
        0.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        2200.0,
        0.0,
        3500.0,
        0.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    doc.modelo
        .push(linha("JANELAS", 1000.0, -15.0, 2200.0, -15.0));
    doc.modelo
        .push(linha("JANELAS", 1000.0, 15.0, 2200.0, 15.0));

    // Parede 1 (y=2000): janela 3 linhas de 1500 mm em x=1000..2500
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        2000.0,
        1000.0,
        2000.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        2500.0,
        2000.0,
        4000.0,
        2000.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    doc.modelo
        .push(linha("JANELAS", 1000.0, 1925.0, 2500.0, 1925.0));
    doc.modelo
        .push(linha("JANELAS", 1000.0, 2000.0, 2500.0, 2000.0));
    doc.modelo
        .push(linha("JANELAS", 1000.0, 2075.0, 2500.0, 2075.0));

    CasoSintetico {
        nome: "janelas_duas_e_tres_linhas",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(3500.0, 0.0),
                    espessura: e,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 2000.0),
                    fim: PontoPlanta::novo(4000.0, 2000.0),
                    espessura: e,
                },
            ],
            aberturas: vec![
                AberturaGabarito {
                    parede: 0,
                    tipo: TipoAbertura::Janela,
                    posicao: 1000.0,
                    largura: 1200.0,
                    sentido: None,
                },
                AberturaGabarito {
                    parede: 1,
                    tipo: TipoAbertura::Janela,
                    posicao: 1000.0,
                    largura: 1500.0,
                    sentido: None,
                },
            ],
            comodos: vec![],
            ..Gabarito::default()
        },
    }
}

/// Caso 9: vão livre sem folha, sem arco e sem caixilho.
pub fn caso_vao_livre() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        1200.0,
        0.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        2400.0,
        0.0,
        4000.0,
        0.0,
        e,
        0.0,
        0.0,
        0.0,
        0.0,
    );

    CasoSintetico {
        nome: "vao_livre",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(4000.0, 0.0),
                espessura: e,
            }],
            aberturas: vec![AberturaGabarito {
                parede: 0,
                tipo: TipoAbertura::Vao,
                posicao: 1200.0,
                largura: 1200.0,
                sentido: None,
            }],
            comodos: vec![],
            ..Gabarito::default()
        },
    }
}

/// Caso 10: linhas duplicadas (mesmas faces repetidas 3 vezes, inclusive invertidas).
pub fn caso_linhas_duplicadas() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    for _ in 0..2 {
        adicionar_parede_faces(
            &mut doc.modelo,
            "ALVENARIA",
            0.0,
            0.0,
            4000.0,
            0.0,
            e,
            0.0,
            0.0,
            0.0,
            0.0,
        );
    }
    // Terceira cópia com sentido invertido e ruído de 0,2 mm
    doc.modelo.push(linha("ALVENARIA", 4000.0, 75.2, 0.0, 75.1));
    doc.modelo
        .push(linha("ALVENARIA", 4000.0, -75.1, 0.0, -75.2));

    CasoSintetico {
        nome: "linhas_duplicadas",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(4000.0, 0.0),
                espessura: e,
            }],
            aberturas: vec![],
            comodos: vec![],
            ..Gabarito::default()
        },
    }
}

/// Caso 11: parede quebrada em 3 pedaços colineares em cada face.
pub fn caso_parede_quebrada_em_pedacos() -> CasoSintetico {
    let mut doc = doc_mm();
    for &(x0, x1) in &[(0.0, 1200.0), (1200.0, 2700.0), (2700.0, 4500.0)] {
        doc.modelo.push(linha("ALVENARIA", x0, 75.0, x1, 75.0));
        doc.modelo.push(linha("ALVENARIA", x0, -75.0, x1, -75.0));
    }
    CasoSintetico {
        nome: "parede_quebrada_em_pedacos",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![ParedeGabarito {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(4500.0, 0.0),
                espessura: 150.0,
            }],
            aberturas: vec![],
            comodos: vec![],
            ..Gabarito::default()
        },
    }
}

/// Caso 12: planta inteira dentro de um bloco inserido com translação (+1000, +500).
pub fn caso_planta_dentro_de_bloco() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    let m = e * 0.5;
    let mut bloco = Bloco::novo("PLANTA_TIPO");
    adicionar_parede_faces(
        &mut bloco.entidades,
        "ALVENARIA",
        0.0,
        0.0,
        3000.0,
        0.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    adicionar_parede_faces(
        &mut bloco.entidades,
        "ALVENARIA",
        0.0,
        2500.0,
        3000.0,
        2500.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut bloco.entidades,
        "ALVENARIA",
        0.0,
        0.0,
        0.0,
        2500.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut bloco.entidades,
        "ALVENARIA",
        3000.0,
        0.0,
        3000.0,
        2500.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    bloco
        .entidades
        .push(texto("TEXTO", 1500.0, 1250.0, "COZINHA"));
    doc.blocos.push(bloco);

    doc.modelo.push(Entidade2D::com_propriedades(
        Forma2D::Insercao(Insercao {
            nome_bloco: "PLANTA_TIPO".to_string(),
            posicao: Vetor3D::novo(1000.0, 500.0, 0.0),
            escala: Vetor3D::novo(1.0, 1.0, 1.0),
            rotacao: 0.0,
            atributos: vec![],
        }),
        props_camada("0"),
    ));

    let contorno = vec![
        PontoPlanta::novo(1075.0, 575.0),
        PontoPlanta::novo(3925.0, 575.0),
        PontoPlanta::novo(3925.0, 2925.0),
        PontoPlanta::novo(1075.0, 2925.0),
    ];
    CasoSintetico {
        nome: "planta_dentro_de_bloco",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![
                ParedeGabarito {
                    inicio: PontoPlanta::novo(1000.0, 500.0),
                    fim: PontoPlanta::novo(4000.0, 500.0),
                    espessura: e,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(1000.0, 3000.0),
                    fim: PontoPlanta::novo(4000.0, 3000.0),
                    espessura: e,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(1000.0, 500.0),
                    fim: PontoPlanta::novo(1000.0, 3000.0),
                    espessura: e,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(4000.0, 500.0),
                    fim: PontoPlanta::novo(4000.0, 3000.0),
                    espessura: e,
                },
            ],
            aberturas: vec![],
            comodos: vec![ComodoGabarito {
                nome: "COZINHA".to_string(),
                area_m2: area_poligono(&contorno) / 1e6,
                contorno,
            }],
            ..Gabarito::default()
        },
    }
}

/// Caso 13: planta desenhada só na prancha (`Layout1`) com janela de escala 1:50 (>200 linhas).
pub fn caso_planta_na_prancha_1_50() -> CasoSintetico {
    let mut doc = doc_mm();
    let mut folha = Folha::nova("Layout1");
    // Janela na folha com escala 1:50 (altura papel 100 mm / altura modelo 5000 mm = 1/50)
    folha
        .entidades
        .push(Entidade2D::nova(Forma2D::Janela(Janela {
            numero: 2,
            estado: 1,
            largura: 200.0,
            altura: 100.0,
            altura_vista: 5000.0,
            ..Janela::default()
        })));
    // Desenho em escala 1:50 na folha: sala de 4000 x 3000 mm vira 80 x 60 mm, espessura 150 -> 3 mm
    let e_papel = 3.0;
    let m_papel = 1.5;
    adicionar_parede_faces(
        &mut folha.entidades,
        "ALVENARIA",
        0.0,
        0.0,
        80.0,
        0.0,
        e_papel,
        -m_papel,
        -m_papel,
        m_papel,
        m_papel,
    );
    adicionar_parede_faces(
        &mut folha.entidades,
        "ALVENARIA",
        0.0,
        60.0,
        80.0,
        60.0,
        e_papel,
        m_papel,
        m_papel,
        -m_papel,
        -m_papel,
    );
    adicionar_parede_faces(
        &mut folha.entidades,
        "ALVENARIA",
        0.0,
        0.0,
        0.0,
        60.0,
        e_papel,
        m_papel,
        m_papel,
        -m_papel,
        -m_papel,
    );
    adicionar_parede_faces(
        &mut folha.entidades,
        "ALVENARIA",
        80.0,
        0.0,
        80.0,
        60.0,
        e_papel,
        -m_papel,
        -m_papel,
        m_papel,
        m_papel,
    );
    // Adiciona >200 linhas de carimbo/moldura em camada ignorada para acionar PRE-02
    doc.camadas.push(Camada::nova("CARIMBO"));
    for i in 0..210 {
        let y = 100.0 + i as f64 * 0.5;
        folha.entidades.push(linha("CARIMBO", 0.0, y, 50.0, y));
    }
    doc.folhas.push(folha);

    let contorno = vec![
        PontoPlanta::novo(75.0, 75.0),
        PontoPlanta::novo(3925.0, 75.0),
        PontoPlanta::novo(3925.0, 2925.0),
        PontoPlanta::novo(75.0, 2925.0),
    ];
    CasoSintetico {
        nome: "planta_na_prancha_1_50",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(4000.0, 0.0),
                    espessura: 150.0,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 3000.0),
                    fim: PontoPlanta::novo(4000.0, 3000.0),
                    espessura: 150.0,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(0.0, 3000.0),
                    espessura: 150.0,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(4000.0, 0.0),
                    fim: PontoPlanta::novo(4000.0, 3000.0),
                    espessura: 150.0,
                },
            ],
            aberturas: vec![],
            comodos: vec![ComodoGabarito {
                nome: "Cômodo 1".to_string(),
                area_m2: area_poligono(&contorno) / 1e6,
                contorno,
            }],
            ..Gabarito::default()
        },
    }
}

/// Caso 14: unidade em metros (`$INSUNITS = 6`).
pub fn caso_unidade_em_metros() -> CasoSintetico {
    let mut doc = doc_mm();
    doc.unidade = 6; // metros
    let e = 0.15;
    let m = 0.075;
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        4.0,
        0.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        3.0,
        4.0,
        3.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        0.0,
        3.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        4.0,
        0.0,
        4.0,
        3.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    doc.modelo.push(texto("TEXTO", 2.0, 1.5, "BANHO"));

    let contorno = vec![
        PontoPlanta::novo(75.0, 75.0),
        PontoPlanta::novo(3925.0, 75.0),
        PontoPlanta::novo(3925.0, 2925.0),
        PontoPlanta::novo(75.0, 2925.0),
    ];
    CasoSintetico {
        nome: "unidade_em_metros",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(4000.0, 0.0),
                    espessura: 150.0,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 3000.0),
                    fim: PontoPlanta::novo(4000.0, 3000.0),
                    espessura: 150.0,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(0.0, 3000.0),
                    espessura: 150.0,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(4000.0, 0.0),
                    fim: PontoPlanta::novo(4000.0, 3000.0),
                    espessura: 150.0,
                },
            ],
            aberturas: vec![],
            comodos: vec![ComodoGabarito {
                nome: "BANHO".to_string(),
                area_m2: area_poligono(&contorno) / 1e6,
                contorno,
            }],
            ..Gabarito::default()
        },
    }
}

/// Caso 15: sala com textos de nome, área (`11,08 m²`), nível (`N.A. +0,15`) e pé-direito (`PD 2,90`).
pub fn caso_texto_area_e_nivel() -> CasoSintetico {
    let mut doc = doc_mm();
    let e = 150.0;
    let m = e * 0.5;
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        4000.0,
        0.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        3000.0,
        4000.0,
        3000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        0.0,
        0.0,
        0.0,
        3000.0,
        e,
        m,
        m,
        -m,
        -m,
    );
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA",
        4000.0,
        0.0,
        4000.0,
        3000.0,
        e,
        -m,
        -m,
        m,
        m,
    );
    // Área interna: 3850 * 2850 / 1e6 = 10,9725 m²
    doc.modelo
        .push(texto("TEXTO", 2000.0, 1700.0, "Área de Serviço"));
    doc.modelo.push(texto("TEXTO", 2000.0, 1450.0, "10,97 m²"));
    doc.modelo
        .push(texto("TEXTO", 2000.0, 1200.0, "N.A. +0,15"));
    doc.modelo.push(texto("TEXTO", 2000.0, 950.0, "PD 2,90"));

    let contorno = vec![
        PontoPlanta::novo(75.0, 75.0),
        PontoPlanta::novo(3925.0, 75.0),
        PontoPlanta::novo(3925.0, 2925.0),
        PontoPlanta::novo(75.0, 2925.0),
    ];
    CasoSintetico {
        nome: "texto_area_e_nivel",
        documento: doc,
        gabarito: Gabarito {
            paredes: vec![
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(4000.0, 0.0),
                    espessura: e,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 3000.0),
                    fim: PontoPlanta::novo(4000.0, 3000.0),
                    espessura: e,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(0.0, 3000.0),
                    espessura: e,
                },
                ParedeGabarito {
                    inicio: PontoPlanta::novo(4000.0, 0.0),
                    fim: PontoPlanta::novo(4000.0, 3000.0),
                    espessura: e,
                },
            ],
            aberturas: vec![],
            comodos: vec![ComodoGabarito {
                nome: "Área de Serviço".to_string(),
                area_m2: area_poligono(&contorno) / 1e6,
                contorno,
            }],
            ..Gabarito::default()
        },
    }
}

/// Retorna todos os casos sintéticos da suíte.
pub fn todos_os_casos_sinteticos() -> Vec<CasoSintetico> {
    vec![
        caso_sala_retangular(),
        caso_planta_em_l(),
        caso_juncao_em_t(),
        caso_juncao_em_x(),
        caso_espessuras_variadas(),
        caso_porta_giro_quatro_sentidos(),
        caso_porta_de_correr(),
        caso_janelas_duas_e_tres_linhas(),
        caso_vao_livre(),
        caso_linhas_duplicadas(),
        caso_parede_quebrada_em_pedacos(),
        caso_planta_dentro_de_bloco(),
        caso_planta_na_prancha_1_50(),
        caso_unidade_em_metros(),
        caso_texto_area_e_nivel(),
    ]
}

fn proposta_de_gabarito(gab: &Gabarito, certeza: Certeza) -> Proposta {
    let mut p = Proposta::vazia();
    for par in &gab.paredes {
        let mut origens = BTreeMap::new();
        origens.insert("espessura".to_string(), OrigemValor::Geometria);
        origens.insert("altura".to_string(), OrigemValor::Perfil);
        p.paredes.push(ParedeProposta {
            inicio: par.inicio,
            fim: par.fim,
            espessura: par.espessura,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            origem: Origem {
                entidades: vec![],
                regra: "PAR-01".to_string(),
            },
            certeza,
            motivos: vec![],
            origem_dos_valores: origens,
        });
    }
    for ab in &gab.aberturas {
        let mut origens = BTreeMap::new();
        origens.insert("largura".to_string(), OrigemValor::Geometria);
        origens.insert("altura".to_string(), OrigemValor::Perfil);
        origens.insert("peitoril".to_string(), OrigemValor::Perfil);
        p.aberturas.push(AberturaProposta {
            parede: ab.parede,
            tipo: ab.tipo,
            posicao: ab.posicao,
            largura: ab.largura,
            altura: 2100.0,
            peitoril: 0.0,
            sentido: ab.sentido,
            fase: Fase::Existente,
            origem: Origem {
                entidades: vec![],
                regra: "ABE-02".to_string(),
            },
            certeza,
            motivos: vec![],
            origem_dos_valores: origens,
        });
    }
    for com in &gab.comodos {
        let mut origens = BTreeMap::new();
        origens.insert("area_m2".to_string(), OrigemValor::Geometria);
        p.comodos.push(ComodoProposto {
            nome: com.nome.clone(),
            contorno: com.contorno.clone(),
            area_m2: com.area_m2,
            nivel_piso: None,
            pe_direito: None,
            origem: Origem {
                entidades: vec![],
                regra: "COM-01".to_string(),
            },
            certeza,
            motivos: vec![],
            origem_dos_valores: origens,
        });
    }
    p
}

// =========================================================================
// Testes D0: suíte sintética, fronteiras do comparador, perfil e limites
// =========================================================================

#[test]
fn suite_sintetica_tem_ao_menos_12_casos_e_gabarito_casa_com_si_mesmo() {
    let casos = todos_os_casos_sinteticos();
    assert!(casos.len() >= 12);

    let mut acumulado = reconhecimento::ResultadoComparacao::default();
    for caso in &casos {
        // Gabarito serializa e desserializa sem perda
        let json = serde_json::to_string(&caso.gabarito).expect("serializar gabarito");
        let volta: Gabarito = serde_json::from_str(&json).expect("desserializar gabarito");
        assert_eq!(caso.gabarito, volta, "round-trip falhou em {}", caso.nome);

        // Proposta idêntica ao gabarito deve dar 100% em tudo
        let prop = proposta_de_gabarito(&caso.gabarito, Certeza::Certo);
        let res = comparar_proposta(&prop, &caso.gabarito);
        assert_eq!(
            res.paredes.casados,
            caso.gabarito.paredes.len(),
            "paredes em {}",
            caso.nome
        );
        assert_eq!(
            res.aberturas.casados,
            caso.gabarito.aberturas.len(),
            "aberturas em {}",
            caso.nome
        );
        assert_eq!(
            res.comodos.casados,
            caso.gabarito.comodos.len(),
            "comodos em {}",
            caso.nome
        );
        assert_eq!(res.total_certos_errados(), 0);
        acumulado.somar(&res);
    }
    assert!((acumulado.paredes.precisao() - 1.0).abs() < 1e-12);
    assert!((acumulado.paredes.revocacao() - 1.0).abs() < 1e-12);
}

#[test]
fn fronteira_parede_distancia_20mm_vs_20_1mm() {
    let gab = Gabarito {
        paredes: vec![ParedeGabarito {
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(4000.0, 0.0),
            espessura: 150.0,
        }],
        ..Gabarito::default()
    };

    let mut prop_ok = proposta_de_gabarito(&gab, Certeza::Certo);
    prop_ok.paredes[0].inicio.y = 20.0;
    prop_ok.paredes[0].fim.y = 20.0;
    assert_eq!(comparar_proposta(&prop_ok, &gab).paredes.casados, 1);

    let mut prop_fora = proposta_de_gabarito(&gab, Certeza::Certo);
    prop_fora.paredes[0].inicio.y = 20.1;
    prop_fora.paredes[0].fim.y = 20.1;
    let r = comparar_proposta(&prop_fora, &gab);
    assert_eq!(r.paredes.casados, 0);
    assert_eq!(r.paredes.certos_errados, 1);
}

#[test]
fn fronteira_parede_espessura_10mm_vs_10_1mm_e_sobreposicao_90pct() {
    let gab = Gabarito {
        paredes: vec![ParedeGabarito {
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(1000.0, 0.0),
            espessura: 150.0,
        }],
        ..Gabarito::default()
    };

    // Espessura +10 mm casa; +10,1 mm não casa
    let mut prop = proposta_de_gabarito(&gab, Certeza::Certo);
    prop.paredes[0].espessura = 160.0;
    assert_eq!(comparar_proposta(&prop, &gab).paredes.casados, 1);

    prop.paredes[0].espessura = 160.1;
    assert_eq!(comparar_proposta(&prop, &gab).paredes.casados, 0);

    // Sobreposição 90% casa (900/1000); 89% não casa (890/1000)
    let mut prop_sob = proposta_de_gabarito(&gab, Certeza::Certo);
    prop_sob.paredes[0].inicio.x = 100.0;
    prop_sob.paredes[0].fim.x = 1100.0;
    assert_eq!(comparar_proposta(&prop_sob, &gab).paredes.casados, 1);

    prop_sob.paredes[0].inicio.x = 110.0;
    prop_sob.paredes[0].fim.x = 1110.0;
    assert_eq!(comparar_proposta(&prop_sob, &gab).paredes.casados, 0);
}

#[test]
fn fronteira_parede_angulo_1_grau() {
    let gab = Gabarito {
        paredes: vec![ParedeGabarito {
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(1000.0, 0.0),
            espessura: 150.0,
        }],
        ..Gabarito::default()
    };

    // Gira 0,9° em torno do centro (500, 0): deslocamento nas pontas = 500 * sin(0.9°) ≈ 7,85 mm <= 20 mm
    let rad_ok = 0.9_f64.to_radians();
    let mut prop_ok = proposta_de_gabarito(&gab, Certeza::Certo);
    prop_ok.paredes[0].inicio =
        PontoPlanta::novo(500.0 - 500.0 * rad_ok.cos(), -500.0 * rad_ok.sin());
    prop_ok.paredes[0].fim = PontoPlanta::novo(500.0 + 500.0 * rad_ok.cos(), 500.0 * rad_ok.sin());
    assert_eq!(comparar_proposta(&prop_ok, &gab).paredes.casados, 1);

    // Gira 1,1° em torno do centro: ângulo > 1° -> não casa
    let rad_fora = 1.1_f64.to_radians();
    let mut prop_fora = proposta_de_gabarito(&gab, Certeza::Certo);
    prop_fora.paredes[0].inicio =
        PontoPlanta::novo(500.0 - 500.0 * rad_fora.cos(), -500.0 * rad_fora.sin());
    prop_fora.paredes[0].fim =
        PontoPlanta::novo(500.0 + 500.0 * rad_fora.cos(), 500.0 * rad_fora.sin());
    assert_eq!(comparar_proposta(&prop_fora, &gab).paredes.casados, 0);
}

#[test]
fn fronteira_abertura_centro_30mm_largura_10mm_e_sentido_com_parede_invertida() {
    let gab = Gabarito {
        paredes: vec![ParedeGabarito {
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(4000.0, 0.0),
            espessura: 150.0,
        }],
        aberturas: vec![AberturaGabarito {
            parede: 0,
            tipo: TipoAbertura::Porta,
            posicao: 1000.0,
            largura: 800.0,
            sentido: Some(SentidoAbertura {
                dobradica: LadoPorta::Esquerda,
                abre_para_referencia: true,
            }),
        }],
        comodos: vec![],
        ..Gabarito::default()
    };

    // Centro deslocado 30 mm casa; 30,1 mm não casa
    let mut prop = proposta_de_gabarito(&gab, Certeza::Certo);
    prop.aberturas[0].posicao = 1030.0;
    assert_eq!(comparar_proposta(&prop, &gab).aberturas.casados, 1);

    prop.aberturas[0].posicao = 1030.1;
    assert_eq!(comparar_proposta(&prop, &gab).aberturas.casados, 0);

    // Largura +10 mm (ajustando posição em -5 mm para manter centro) casa; +10,1 mm não casa
    let mut prop_l = proposta_de_gabarito(&gab, Certeza::Certo);
    prop_l.aberturas[0].posicao = 995.0;
    prop_l.aberturas[0].largura = 810.0;
    assert_eq!(comparar_proposta(&prop_l, &gab).aberturas.casados, 1);

    prop_l.aberturas[0].largura = 810.1;
    assert_eq!(comparar_proposta(&prop_l, &gab).aberturas.casados, 0);

    // Parede proposta com início/fim invertidos: mesma porta no mundo tem posição 2200,
    // dobradiça Direita e abre_para_referencia false
    let mut prop_inv = proposta_de_gabarito(&gab, Certeza::Certo);
    prop_inv.paredes[0].inicio = PontoPlanta::novo(4000.0, 0.0);
    prop_inv.paredes[0].fim = PontoPlanta::novo(0.0, 0.0);
    prop_inv.aberturas[0].posicao = 2200.0;
    prop_inv.aberturas[0].sentido = Some(SentidoAbertura {
        dobradica: LadoPorta::Direita,
        abre_para_referencia: false,
    });
    let r = comparar_proposta(&prop_inv, &gab);
    assert_eq!(r.aberturas.casados, 1);
    assert_eq!(r.sentidos_avaliados, 1);
    assert_eq!(r.sentidos_certos, 1);
}

#[test]
fn fronteira_comodo_iou_95pct_concavo_e_nome_sem_acento() {
    let caso_l = caso_planta_em_l();
    let mut prop = proposta_de_gabarito(&caso_l.gabarito, Certeza::Duvida);
    prop.comodos[0].nome = "estar".to_string(); // minúscula
    let r = comparar_proposta(&prop, &caso_l.gabarito);
    assert_eq!(r.comodos.casados, 1);
    assert_eq!(r.comodos.duvidas_certas, 1);
    assert_eq!(r.comodos.certos_errados, 0);

    // Retângulo 1000 x 1000: deslocar 25 mm dá interseção 975/1025 = 95,12% (>= 95%)
    let a = vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(1000.0, 0.0),
        PontoPlanta::novo(1000.0, 1000.0),
        PontoPlanta::novo(0.0, 1000.0),
    ];
    let b_ok = vec![
        PontoPlanta::novo(25.0, 0.0),
        PontoPlanta::novo(1025.0, 0.0),
        PontoPlanta::novo(1025.0, 1000.0),
        PontoPlanta::novo(25.0, 1000.0),
    ];
    let b_fora = vec![
        PontoPlanta::novo(30.0, 0.0),
        PontoPlanta::novo(1030.0, 0.0),
        PontoPlanta::novo(1030.0, 1000.0),
        PontoPlanta::novo(30.0, 1000.0),
    ];
    assert!(iou_poligonos(&a, &b_ok) >= 0.95);
    assert!(iou_poligonos(&a, &b_fora) < 0.95);

    // Nome com acento vs sem acento
    let gab = Gabarito {
        comodos: vec![ComodoGabarito {
            nome: "Área de Serviço".to_string(),
            contorno: a.clone(),
            area_m2: 1.0,
        }],
        ..Gabarito::default()
    };
    let mut prop_acento = proposta_de_gabarito(&gab, Certeza::Certo);
    prop_acento.comodos[0].nome = "AREA DE SERVICO".to_string();
    prop_acento.comodos[0].contorno = b_ok;
    assert_eq!(comparar_proposta(&prop_acento, &gab).comodos.casados, 1);

    prop_acento.comodos[0].contorno = b_fora;
    assert_eq!(comparar_proposta(&prop_acento, &gab).comodos.casados, 0);
}

#[test]
fn tabela_agregada_nao_vaza_nomes_nem_textos() {
    let caso = caso_texto_area_e_nivel();
    let prop = proposta_de_gabarito(&caso.gabarito, Certeza::Certo);
    let res = comparar_proposta(&prop, &caso.gabarito);
    let tabela = formatar_tabela_agregada(&res, 1);
    assert!(tabela.contains("Paredes"));
    assert!(tabela.contains("Aberturas"));
    assert!(tabela.contains("Cômodos"));
    assert!(tabela.contains("Certo errado"));
    assert!(!tabela.contains("Área de Serviço"));
    assert!(!tabela.contains("ALVENARIA"));
}

#[test]
fn perfil_padrao_classifica_camadas_e_nao_confunde_parapeito() {
    let perfil = PerfilDeReconhecimento::padrao();
    assert!(perfil.validar().is_ok());
    assert_eq!(perfil.classificar_camada("ALVENARIA"), ClasseCamada::Parede);
    assert_eq!(
        perfil.classificar_camada("ARQ-PAR-15"),
        ClasseCamada::Parede
    );
    assert_eq!(perfil.classificar_camada("WALL_EXT"), ClasseCamada::Parede);
    // "PARAPEITO" não pode casar com a palavra curta "PAR"
    assert_eq!(
        perfil.classificar_camada("PARAPEITO"),
        ClasseCamada::Desconhecida
    );
    assert_eq!(perfil.classificar_camada("ESQ_PORTA"), ClasseCamada::Porta);
    assert_eq!(
        perfil.classificar_camada("COTA_GERAL"),
        ClasseCamada::Ignorar
    );
    assert_eq!(
        perfil.classificar_camada("MOBILIARIO"),
        ClasseCamada::Ignorar
    );
}

#[test]
fn limites_de_seguranca_recusam_sem_panico() {
    let perfil = PerfilDeReconhecimento::padrao();

    // NaN
    let mut doc_nan = doc_mm();
    doc_nan
        .modelo
        .push(linha("ALVENARIA", f64::NAN, 0.0, 1000.0, 0.0));
    let p_nan = reconhecer(&doc_nan, &perfil);
    assert!(
        p_nan
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::ValorInvalido)
    );

    // Coordenada > 1e9 mm
    let mut doc_longe = doc_mm();
    doc_longe
        .modelo
        .push(linha("ALVENARIA", 0.0, 0.0, 2e9, 0.0));
    let p_longe = reconhecer(&doc_longe, &perfil);
    assert!(
        p_longe
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::ValorInvalido)
    );

    // Mais de 500 mil entidades
    let mut doc_grande = doc_mm();
    doc_grande.modelo = vec![linha("ALVENARIA", 0.0, 0.0, 10.0, 0.0); 500_001];
    let p_grande = reconhecer(&doc_grande, &perfil);
    assert!(
        p_grande
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::LimiteExcedido)
    );
    // Garante que CodigoDeMotivo está acessível na API pública
    let _ = CodigoDeMotivo::PontaSolta;
}

// =========================================================================
// Testes D1: preparo (PRE-01..PRE-07) e reconhecimento de paredes (PAR-00..PAR-10)
// =========================================================================

#[test]
fn d1_reconhece_100_por_cento_das_paredes_nos_sinteticos_sem_vao() {
    let perfil = PerfilDeReconhecimento::padrao();
    let casos = [
        caso_sala_retangular(),
        caso_planta_em_l(),
        caso_juncao_em_t(),
        caso_juncao_em_x(),
        caso_espessuras_variadas(),
        caso_linhas_duplicadas(),
        caso_parede_quebrada_em_pedacos(),
        caso_planta_dentro_de_bloco(),
        caso_planta_na_prancha_1_50(),
        caso_unidade_em_metros(),
        caso_texto_area_e_nivel(),
    ];

    for caso in &casos {
        let proposta = reconhecer(&caso.documento, &perfil);
        let res = comparar_proposta(&proposta, &caso.gabarito);
        assert_eq!(
            res.paredes.casados,
            caso.gabarito.paredes.len(),
            "caso {}: esperado {} paredes, casou {} (propostas: {})",
            caso.nome,
            caso.gabarito.paredes.len(),
            res.paredes.casados,
            proposta.paredes.len()
        );
        assert_eq!(
            proposta.paredes.len(),
            caso.gabarito.paredes.len(),
            "caso {}: paredes extras propostas",
            caso.nome
        );
        assert_eq!(
            res.paredes.certos_errados, 0,
            "caso {}: teve Certo errado",
            caso.nome
        );
    }
}

#[test]
fn d1_detecta_vaos_candidatos_nos_casos_com_aberturas() {
    let perfil = PerfilDeReconhecimento::padrao();
    for (caso, esperado_vaos) in [
        (caso_porta_giro_quatro_sentidos(), 4usize),
        (caso_porta_de_correr(), 1),
        (caso_janelas_duas_e_tres_linhas(), 2),
        (caso_vao_livre(), 1),
    ] {
        let prop = reconhecer(&caso.documento, &perfil);
        assert_eq!(
            prop.vaos_candidatos.len(),
            esperado_vaos,
            "caso {}: vãos candidatos inesperados",
            caso.nome
        );
    }
}

#[test]
fn d1_determinismo_byte_a_byte_no_json() {
    let perfil = PerfilDeReconhecimento::padrao();
    for caso in todos_os_casos_sinteticos() {
        let p1 = reconhecer(&caso.documento, &perfil);
        let p2 = reconhecer(&caso.documento, &perfil);
        let j1 = serde_json::to_string(&p1).expect("json 1");
        let j2 = serde_json::to_string(&p2).expect("json 2");
        assert_eq!(j1, j2, "saída não determinística em {}", caso.nome);
    }
}

#[test]
fn d1_avisos_camada_oculta_linha_sem_par_e_parede_curva() {
    let perfil = PerfilDeReconhecimento::padrao();
    let mut doc = doc_mm();
    // Camada congelada com parede que deve ser ignorada
    let mut cam_oculta = Camada::nova("ALVENARIA_VELHA");
    cam_oculta.congelada = true;
    doc.camadas.push(cam_oculta);
    adicionar_parede_faces(
        &mut doc.modelo,
        "ALVENARIA_VELHA",
        0.0,
        0.0,
        3000.0,
        0.0,
        150.0,
        0.0,
        0.0,
        0.0,
        0.0,
    );
    // Linha de parede solta > 500 mm
    doc.modelo
        .push(linha("ALVENARIA", 0.0, 2000.0, 1500.0, 2000.0));
    // Par de arcos concêntricos (parede curva)
    doc.modelo
        .push(arco("ALVENARIA", 5000.0, 5000.0, 2000.0, 0.0, 90.0));
    doc.modelo
        .push(arco("ALVENARIA", 5000.0, 5000.0, 2150.0, 0.0, 90.0));

    let prop = reconhecer(&doc, &perfil);
    assert!(
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::CamadasOcultasIgnoradas)
    );
    assert!(
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::LinhasDeParedeSemPar)
    );
    assert!(
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::ParedeCurvaNaoSuportada)
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: mede a velocidade")]
fn d1_desempenho_50_mil_linhas() {
    let perfil = PerfilDeReconhecimento::padrao();
    let mut doc = doc_mm();
    doc.modelo.reserve(50_000);
    // 25.000 pares de linhas paralelas curtas em grade 2D (50.000 linhas)
    for i in 0..25_000 {
        let col = (i % 250) as f64;
        let lin = (i / 250) as f64;
        let x0 = col * 2000.0;
        let y0 = lin * 2000.0;
        doc.modelo.push(linha("ALVENARIA", x0, y0, x0 + 800.0, y0));
        doc.modelo
            .push(linha("ALVENARIA", x0, y0 + 150.0, x0 + 800.0, y0 + 150.0));
    }
    let inicio = std::time::Instant::now();
    let prop = reconhecer(&doc, &perfil);
    let duracao = inicio.elapsed();
    assert!(!prop.paredes.is_empty());
    // No debug aceitamos folga; em --release verificamos < 2s diretamente.
    if !cfg!(debug_assertions) {
        assert!(
            duracao.as_secs_f64() < 2.0,
            "50k linhas demorou {:.3}s (meta < 2s)",
            duracao.as_secs_f64()
        );
    }
}

/// Grade de 25.000 pares de linhas paralelas (50.000 linhas), girada em torno da origem. Comprimento
/// de cada par `800 + (i % 1200)` mm; colunas a cada 2.500 mm e linhas a cada 2.000 mm.
/// `desnivel_da_primeira_mm` é somado só ao Y do fim da primeira linha do par 0, antes do giro.
fn grade_de_pares(giro_graus: f64, desnivel_da_primeira_mm: f64) -> Documento2D {
    let (seno, cosseno) = giro_graus.to_radians().sin_cos();
    let girar = |x: f64, y: f64| (x * cosseno - y * seno, x * seno + y * cosseno);
    let mut doc = doc_mm();
    doc.modelo.reserve(50_000);
    for i in 0..25_000 {
        let col = (i % 250) as f64;
        let lin = (i / 250) as f64;
        let x0 = col * 2500.0;
        let y0 = lin * 2000.0;
        let comp = 800.0 + (i % 1200) as f64;
        let desnivel = if i == 0 { desnivel_da_primeira_mm } else { 0.0 };
        let (ax, ay) = girar(x0, y0);
        let (bx, by) = girar(x0 + comp, y0 + desnivel);
        doc.modelo.push(linha("ALVENARIA", ax, ay, bx, by));
        let (cx, cy) = girar(x0, y0 + 150.0);
        let (dx, dy) = girar(x0 + comp, y0 + 150.0);
        doc.modelo.push(linha("ALVENARIA", cx, cy, dx, dy));
    }
    doc
}

fn conferir_tempo_da_grade(doc: &Documento2D) {
    let perfil = PerfilDeReconhecimento::padrao();
    let inicio = std::time::Instant::now();
    let prop = reconhecer(doc, &perfil);
    let duracao = inicio.elapsed();
    assert!(!prop.paredes.is_empty());
    // No debug aceitamos folga; em --release verificamos < 2s diretamente.
    if !cfg!(debug_assertions) {
        assert!(
            duracao.as_secs_f64() < 2.0,
            "grade de 50k linhas demorou {:.3}s (meta < 2s)",
            duracao.as_secs_f64()
        );
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: mede a velocidade")]
fn d1_desempenho_50_mil_linhas_giradas() {
    conferir_tempo_da_grade(&grade_de_pares(30.0, 0.0));
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: mede a velocidade")]
fn d1_desempenho_50_mil_linhas_uma_torta() {
    conferir_tempo_da_grade(&grade_de_pares(0.0, 0.5));
}

// =========================================================================
// Testes D2: aberturas (ABE-01..09), cômodos/níveis (COM-01..05) e cotas (COT-01)
// =========================================================================

#[test]
fn d2_reconhece_100_por_cento_em_todos_os_15_sinteticos() {
    let perfil = PerfilDeReconhecimento::padrao();
    let casos = todos_os_casos_sinteticos();
    let mut acumulado = reconhecimento::ResultadoComparacao::default();

    for caso in &casos {
        let proposta = reconhecer(&caso.documento, &perfil);
        let res = comparar_proposta(&proposta, &caso.gabarito);

        assert_eq!(
            res.paredes.casados,
            caso.gabarito.paredes.len(),
            "D2 paredes em {}: esperado {}, casou {} (prop {})",
            caso.nome,
            caso.gabarito.paredes.len(),
            res.paredes.casados,
            proposta.paredes.len()
        );
        assert_eq!(
            res.aberturas.casados,
            caso.gabarito.aberturas.len(),
            "D2 aberturas em {}: esperado {}, casou {} (prop {})",
            caso.nome,
            caso.gabarito.aberturas.len(),
            res.aberturas.casados,
            proposta.aberturas.len()
        );
        assert_eq!(
            res.sentidos_certos, res.sentidos_avaliados,
            "D2 sentido de abertura errado em {}",
            caso.nome
        );
        assert_eq!(
            res.comodos.casados,
            caso.gabarito.comodos.len(),
            "D2 cômodos em {}: esperado {}, casou {} (prop {})",
            caso.nome,
            caso.gabarito.comodos.len(),
            res.comodos.casados,
            proposta.comodos.len()
        );
        assert_eq!(
            res.total_certos_errados(),
            0,
            "D2 teve Certo errado em {}",
            caso.nome
        );

        acumulado.somar(&res);
    }

    assert!((acumulado.paredes.precisao() - 1.0).abs() < 1e-12);
    assert!((acumulado.paredes.revocacao() - 1.0).abs() < 1e-12);
    assert!((acumulado.aberturas.precisao() - 1.0).abs() < 1e-12);
    assert!((acumulado.aberturas.revocacao() - 1.0).abs() < 1e-12);
    assert!((acumulado.comodos.precisao() - 1.0).abs() < 1e-12);
    assert!((acumulado.comodos.revocacao() - 1.0).abs() < 1e-12);
    assert_eq!(acumulado.sentidos_certos, acumulado.sentidos_avaliados);
}

#[test]
fn d2_extrai_texto_lxa_peitoril_nivel_e_pe_direito() {
    let perfil = PerfilDeReconhecimento::padrao();

    // Caso 15: texto de nível (+0,15 -> 150 mm) e pé-direito (PD 2,90 -> 2900 mm)
    let caso15 = caso_texto_area_e_nivel();
    let prop15 = reconhecer(&caso15.documento, &perfil);
    assert_eq!(prop15.comodos.len(), 1);
    assert_eq!(prop15.comodos[0].nivel_piso, Some(150.0));
    assert_eq!(prop15.comodos[0].pe_direito, Some(2900.0));
    assert_eq!(
        prop15.comodos[0].origem_dos_valores.get("nivel_piso"),
        Some(&OrigemValor::TextoDoDwg)
    );
    assert_eq!(
        prop15.comodos[0].origem_dos_valores.get("pe_direito"),
        Some(&OrigemValor::TextoDoDwg)
    );
    assert_eq!(prop15.niveis.len(), 1);
    assert_eq!(prop15.niveis[0].nome, "Térreo");

    // Janela com a etiqueta de esquadria "J1 1,20x1,10/1,05" próxima. Sem o prefixo J, P, PT
    // ou JAN, a medida não vale como padrão da esquadria (ABE-06, I6).
    let mut caso_jan = caso_janelas_duas_e_tres_linhas();
    caso_jan
        .documento
        .modelo
        .push(texto("TEXTO", 1600.0, 200.0, "J1 1,20x1,10/1,05"));
    let prop_jan = reconhecer(&caso_jan.documento, &perfil);
    assert_eq!(prop_jan.aberturas.len(), 2);
    let j0 = &prop_jan.aberturas[0];
    assert!((j0.altura - 1100.0).abs() < 1e-6);
    assert!((j0.peitoril - 1050.0).abs() < 1e-6);
    assert_eq!(
        j0.origem_dos_valores.get("altura"),
        Some(&OrigemValor::TextoDoDwg)
    );
    assert_eq!(
        j0.origem_dos_valores.get("peitoril"),
        Some(&OrigemValor::TextoDoDwg)
    );
}

#[test]
fn d2_detecta_cota_com_texto_falso_e_area_escrita_divergente() {
    let perfil = PerfilDeReconhecimento::padrao();
    let mut caso = caso_sala_retangular();
    // Adiciona cota linear de 5000 mm cujo texto foi sobrescrito à mão para "4500"
    let cota = modelo::Cota {
        tipo: modelo::TipoCota::Linear,
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(5000.0, 0.0, 0.0),
        medida: 5000.0,
        texto: "4500".to_string(),
        ..modelo::Cota::default()
    };
    caso.documento.modelo.push(Entidade2D::com_propriedades(
        Forma2D::Cota(cota),
        props_camada("COTAS"),
    ));
    // Adiciona texto de área claramente errado dentro da sala (real ~18,67 m²)
    caso.documento
        .modelo
        .push(texto("TEXTO", 2500.0, 1500.0, "25,00 m²"));

    let prop = reconhecer(&caso.documento, &perfil);
    assert_eq!(prop.resumo_cotas.conferidas, 1);
    assert_eq!(prop.resumo_cotas.texto_falso, 1);
    assert!(
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::CotaComTextoFalso)
    );
    assert!(
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::AreaEscritaDiferente)
    );
}

// =========================================================================
// Testes D3: conferência de planta, reclassificação de camadas, transação única e Ctrl+Z
// =========================================================================

#[test]
fn d3_reclassificacao_duvidas_aplicacao_transacional_e_desfazer() {
    let caso = caso_sala_retangular();
    let mut conf = reconhecimento::EstadoConferenciaPlanta::novo(
        caso.documento.clone(),
        PerfilDeReconhecimento::padrao(),
        "Sala Principal",
    );

    assert_eq!(conf.proposta.paredes.len(), 4);
    assert_eq!(conf.proposta.comodos.len(), 1);
    assert_eq!(conf.total_duvidas_pendentes(), 0);
    assert_eq!(conf.total_aceitos(), 5);

    // Reclassificar ALVENARIA como Ignorar e re-executar reconhecer zera paredes
    conf.alterar_classe_camada("ALVENARIA", ClasseCamada::Ignorar);
    assert_eq!(conf.proposta.paredes.len(), 0);

    // Voltar ALVENARIA para Parede restaura as 4 paredes e 1 cômodo
    conf.alterar_classe_camada("ALVENARIA", ClasseCamada::Parede);
    assert_eq!(conf.proposta.paredes.len(), 4);
    assert_eq!(conf.proposta.comodos.len(), 1);

    // Marca uma parede como Pendente (amarela) e aplica: ela fica de fora
    conf.estado_paredes[0] = reconhecimento::EstadoItem::Pendente;
    assert_eq!(conf.total_duvidas_pendentes(), 1);

    let mut projeto = modelo::Projeto::novo("Teste D3");
    let mut historico = modelo::Historico::novo(100);
    let (resumo, registro) = conf
        .aplicar_no_projeto(&mut projeto)
        .expect("aplicar no projeto");
    historico.registrar(registro);
    assert_eq!(resumo.paredes_criadas.len(), 3);
    assert_eq!(resumo.comodos_criados.len(), 1);
    assert_eq!(resumo.duvidas_deixadas_de_fora, 1);
    assert!(resumo.desenho_referencia.is_some());
    assert!(!resumo.campos_a_definir.is_empty());

    // Confere a camada travada AX-REF-DWG no desenho de referência criado
    let id_des = resumo.desenho_referencia.expect("desenho ref");
    let des = projeto
        .desenhos()
        .obter(id_des)
        .expect("desenho no projeto");
    let cam_ref = des
        .documento
        .camadas
        .iter()
        .find(|c| c.nome == reconhecimento::CAMADA_REFERENCIA_DWG)
        .expect("camada AX-REF-DWG");
    assert!(cam_ref.travada);

    // Um único desfazer (Ctrl+Z) desfaz toda a importação de uma vez
    assert!(
        historico
            .desfazer(&mut projeto)
            .expect("desfazer")
            .is_some()
    );
    assert_eq!(projeto.paredes().len(), 0);
    assert_eq!(projeto.comodos().len(), 0);
    assert_eq!(projeto.desenhos().len(), 0);
}

/// Aplica o caso no projeto (depois de `editar`) e devolve o projeto e o resumo da aplicação.
fn aplicar_caso_com_edicao(
    caso: &CasoSintetico,
    editar: impl FnOnce(&mut reconhecimento::EstadoConferenciaPlanta),
) -> (modelo::Projeto, reconhecimento::ResumoAplicacao) {
    let mut conf = reconhecimento::EstadoConferenciaPlanta::novo(
        caso.documento.clone(),
        PerfilDeReconhecimento::padrao(),
        "Sala Principal",
    );
    editar(&mut conf);
    let mut projeto = modelo::Projeto::novo("Teste marcas do perfil");
    let (resumo, _) = conf
        .aplicar_no_projeto(&mut projeto)
        .expect("aplicar no projeto");
    (projeto, resumo)
}

/// Marca as paredes da conferência como aceitas.
fn aceitar_paredes(conf: &mut reconhecimento::EstadoConferenciaPlanta) {
    for estado in conf.estado_paredes.iter_mut() {
        *estado = reconhecimento::EstadoItem::Aceito;
    }
}

/// Quantas etiquetas do projeto têm o nome `nome`.
fn etiquetas_com_nome(projeto: &modelo::Projeto, nome: &str) -> usize {
    projeto
        .etiquetas()
        .iter()
        .filter(|(_, e)| e.nome == nome)
        .count()
}

#[test]
fn aplicar_marca_o_que_veio_do_perfil_e_o_que_veio_do_dwg() {
    // Sem texto de medida: a altura das paredes e o pé-direito do nível vêm do perfil.
    let (projeto, resumo) = aplicar_caso_com_edicao(&caso_sala_retangular(), |_| {});
    assert_eq!(resumo.paredes_criadas.len(), 4);
    for id in &resumo.paredes_criadas {
        let p = projeto.paredes().obter(*id).expect("parede no projeto");
        assert!(projeto.campo_a_definir(&p.etiquetas, modelo::ETIQUETA_A_DEFINIR_ALTURA));
        assert!(projeto.campo_a_definir(&p.etiquetas, modelo::ETIQUETA_RECONHECIDO_DO_DWG));
        assert_eq!(
            p.etiquetas.len(),
            2,
            "reconhecido do DWG e altura a definir"
        );
    }
    let nivel = projeto
        .niveis()
        .obter(resumo.nivel)
        .expect("nível no projeto");
    assert!(projeto.campo_a_definir(&nivel.etiquetas, modelo::ETIQUETA_A_DEFINIR_PE_DIREITO));
    let ambiente = projeto
        .ambientes()
        .obter(resumo.ambiente)
        .expect("ambiente no projeto");
    // X4: o pé-direito do ambiente vem do perfil, não confirmado: ganha a marca A DEFINIR.
    assert_eq!(
        ambiente.etiquetas.len(),
        2,
        "marca do DWG e pé-direito a definir"
    );
    assert!(projeto.campo_a_definir(&ambiente.etiquetas, modelo::ETIQUETA_A_DEFINIR_PE_DIREITO));
    // Cada marca existe uma única vez, mesmo com várias paredes no mesmo lote.
    assert_eq!(
        etiquetas_com_nome(&projeto, modelo::ETIQUETA_A_DEFINIR_ALTURA),
        1
    );
    assert_eq!(
        etiquetas_com_nome(&projeto, modelo::ETIQUETA_RECONHECIDO_DO_DWG),
        1
    );
}

#[test]
fn marcas_do_reconhecimento_nao_se_duplicam_em_duas_aplicacoes() {
    let caso = caso_sala_retangular();
    let (mut projeto, _) = aplicar_caso_com_edicao(&caso, |_| {});
    let conf = reconhecimento::EstadoConferenciaPlanta::novo(
        caso.documento.clone(),
        PerfilDeReconhecimento::padrao(),
        "Sala Principal",
    );
    conf.aplicar_no_projeto(&mut projeto)
        .expect("segunda aplicação");
    assert_eq!(
        etiquetas_com_nome(&projeto, modelo::ETIQUETA_A_DEFINIR_ALTURA),
        1
    );
    assert_eq!(
        etiquetas_com_nome(&projeto, modelo::ETIQUETA_A_DEFINIR_PE_DIREITO),
        1
    );
    assert_eq!(
        etiquetas_com_nome(&projeto, modelo::ETIQUETA_RECONHECIDO_DO_DWG),
        1
    );
    assert_eq!(
        projeto.paredes().len(),
        8,
        "a segunda aplicação cria as paredes de novo"
    );
}

#[test]
fn abertura_do_perfil_leva_marca_de_altura_e_so_janela_leva_a_de_peitoril() {
    // Porta: a altura vem do perfil, e o peitoril é 0 (piso), não é valor do perfil.
    // As paredes do caso vêm como dúvida: aceitas (como faria o usuário), as aberturas entram.
    let (projeto, resumo) = aplicar_caso_com_edicao(&caso_porta_giro_quatro_sentidos(), |conf| {
        aceitar_paredes(conf);
    });
    assert!(!resumo.aberturas_criadas.is_empty());
    for id in &resumo.aberturas_criadas {
        let a = projeto.aberturas().obter(*id).expect("abertura no projeto");
        assert!(projeto.campo_a_definir(&a.etiquetas, modelo::ETIQUETA_A_DEFINIR_ALTURA));
        assert!(!projeto.campo_a_definir(&a.etiquetas, modelo::ETIQUETA_A_DEFINIR_PEITORIL));
    }
    assert!(
        resumo
            .campos_a_definir
            .iter()
            .all(|c| c.campo != "peitoril"),
        "porta não gera pendência de peitoril no caderno"
    );

    // Janela sem texto de medida: altura e peitoril vêm do perfil, e as duas levam a marca.
    let (projeto, resumo) = aplicar_caso_com_edicao(&caso_janelas_duas_e_tres_linhas(), |conf| {
        aceitar_paredes(conf);
        for estado in conf.estado_aberturas.iter_mut() {
            *estado = reconhecimento::EstadoItem::Aceito;
        }
    });
    assert!(!resumo.aberturas_criadas.is_empty());
    for id in &resumo.aberturas_criadas {
        let a = projeto.aberturas().obter(*id).expect("abertura no projeto");
        assert!(projeto.campo_a_definir(&a.etiquetas, modelo::ETIQUETA_A_DEFINIR_ALTURA));
        assert!(projeto.campo_a_definir(&a.etiquetas, modelo::ETIQUETA_A_DEFINIR_PEITORIL));
    }
}

#[test]
fn campo_confirmado_na_conferencia_nao_leva_a_marca_do_perfil() {
    // Editar a altura da primeira parede na conferência (com valor válido) tira a marca só dela.
    let (projeto, resumo) = aplicar_caso_com_edicao(&caso_sala_retangular(), |conf| {
        conf.editar_parede(0, 150.0, 2950.0);
    });
    let editada = projeto
        .paredes()
        .obter(resumo.paredes_criadas[0])
        .expect("parede editada");
    assert!(!projeto.campo_a_definir(&editada.etiquetas, modelo::ETIQUETA_A_DEFINIR_ALTURA));
    let outra = projeto
        .paredes()
        .obter(resumo.paredes_criadas[1])
        .expect("outra parede");
    assert!(projeto.campo_a_definir(&outra.etiquetas, modelo::ETIQUETA_A_DEFINIR_ALTURA));
    assert_eq!(
        etiquetas_com_nome(&projeto, modelo::ETIQUETA_A_DEFINIR_ALTURA),
        1
    );
}

#[test]
fn salvar_o_mesmo_valor_na_conferencia_confirma_a_altura() {
    // X3: salvar a parede sem mudar a altura já é a confirmação do valor do perfil.
    let (projeto, resumo) = aplicar_caso_com_edicao(&caso_sala_retangular(), |conf| {
        let (espessura, altura) = (
            conf.proposta.paredes[0].espessura,
            conf.proposta.paredes[0].altura,
        );
        conf.editar_parede(0, espessura, altura);
    });
    let confirmada = projeto
        .paredes()
        .obter(resumo.paredes_criadas[0])
        .expect("parede confirmada");
    assert!(!projeto.campo_a_definir(&confirmada.etiquetas, modelo::ETIQUETA_A_DEFINIR_ALTURA));
    assert!(
        resumo
            .campos_a_definir
            .iter()
            .all(|c| c.objeto != "Parede #1" || c.campo != "altura")
    );
}

#[test]
fn peitoril_confirmado_na_conferencia_nao_leva_a_marca_do_perfil() {
    // Janela: só ela tem peitoril vindo do perfil (porta e vão não levam essa marca).
    let (projeto, resumo) = aplicar_caso_com_edicao(&caso_janelas_duas_e_tres_linhas(), |conf| {
        aceitar_paredes(conf);
        let a = conf.proposta.aberturas[0].clone();
        // Altura inválida (NaN): não é editada, continua vinda do perfil.
        conf.editar_abertura(0, a.tipo, a.largura, f64::NAN, 900.0, a.sentido);
    });
    let editada = projeto
        .aberturas()
        .obter(resumo.aberturas_criadas[0])
        .expect("abertura editada");
    assert!(!projeto.campo_a_definir(&editada.etiquetas, modelo::ETIQUETA_A_DEFINIR_PEITORIL));
    assert!(projeto.campo_a_definir(&editada.etiquetas, modelo::ETIQUETA_A_DEFINIR_ALTURA));
}
