//! O símbolo 2D (planta) dos eletrodomésticos: o contorno é o retângulo exato, o símbolo cabe nele,
//! as bocas e zonas estão nas posições do 3D, e a frente fica em −Y.

use importador::cena::Cena;
use modelo::{
    AberturaDaLavadora, AcabamentoDoObjeto, ObjetoParametrico, PortasDaGeladeira, TipoParametrico,
};
use objetos::{ClasseDoTraco, Traco, simbolo_planta};

type P2 = [f64; 2];

fn todas_as_receitas() -> Vec<ObjetoParametrico> {
    objetos::familias()
        .iter()
        .flat_map(objetos::variantes)
        .map(|t| objetos::padrao(&t))
        .collect()
}

/// Os pontos que o traço ocupa, para conferir que ele cabe no contorno: os vértices da polilinha,
/// os extremos do círculo e os pontos inicial, final e do meio do arco.
fn pontos(t: &Traco) -> Vec<P2> {
    match t {
        Traco::Polilinha { pontos, .. } => pontos.clone(),
        Traco::Circulo { centro, raio, .. } => vec![
            [centro[0] - raio, centro[1]],
            [centro[0] + raio, centro[1]],
            [centro[0], centro[1] - raio],
            [centro[0], centro[1] + raio],
        ],
        Traco::Arco {
            centro,
            raio,
            inicio_graus,
            fim_graus,
            ..
        } => {
            let meio = (inicio_graus + fim_graus) / 2.0;
            [*inicio_graus, meio, *fim_graus]
                .iter()
                .map(|g| {
                    let a = g.to_radians();
                    [centro[0] + raio * a.cos(), centro[1] + raio * a.sin()]
                })
                .collect()
        }
    }
}

/// O centro de cada peça de `nome` da cena, pela caixa da peça (o cilindro é simétrico).
fn centros_do_3d(cena: &Cena, nome: &str) -> Vec<P2> {
    let mut saida = Vec::new();
    for m in cena
        .malhas
        .iter()
        .filter(|m| m.nome.as_deref() == Some(nome))
    {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for p in m.triangulos.iter().flat_map(|t| t.posicoes) {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        saida.push([(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]);
    }
    saida
}

fn ordenados(mut v: Vec<P2>) -> Vec<P2> {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v
}

#[test]
fn contorno_e_o_retangulo_exato_em_todas_as_variantes() {
    for r in todas_as_receitas() {
        let simbolo = simbolo_planta(&r);
        let [l, p, _] = r.medida_mm;
        let (hl, hp) = (l / 2.0, p / 2.0);
        match &simbolo[0] {
            Traco::Polilinha {
                pontos,
                fechada: true,
                classe: ClasseDoTraco::Contorno,
            } => {
                let esperado = [[-hl, -hp], [hl, -hp], [hl, hp], [-hl, hp]];
                assert_eq!(pontos, &esperado, "{:?}", r.tipo);
            }
            outro => panic!(
                "{:?}: o primeiro traço deve ser o contorno, veio {outro:?}",
                r.tipo
            ),
        }
        // Só o contorno é Contorno: o resto são detalhes.
        for t in &simbolo[1..] {
            let classe = match t {
                Traco::Polilinha { classe, .. }
                | Traco::Circulo { classe, .. }
                | Traco::Arco { classe, .. } => *classe,
            };
            assert_eq!(classe, ClasseDoTraco::Detalhe, "{:?}", r.tipo);
        }
    }
}

#[test]
fn o_simbolo_cabe_dentro_do_contorno() {
    for r0 in todas_as_receitas() {
        let limites = objetos::limites(&r0.tipo);
        for pick in 0..8u32 {
            let mut medida = [0.0; 3];
            for k in 0..3 {
                let [min, max] = limites[k];
                medida[k] = if pick & (1 << k) == 0 { min } else { max };
            }
            let r = ObjetoParametrico {
                medida_mm: medida,
                ..r0
            };
            let [l, p, _] = medida;
            let (hl, hp) = (l / 2.0, p / 2.0);
            for t in simbolo_planta(&r) {
                for q in pontos(&t) {
                    assert!(q[0].is_finite() && q[1].is_finite(), "{:?}", r.tipo);
                    assert!(
                        q[0].abs() <= hl + 0.01 && q[1].abs() <= hp + 0.01,
                        "{:?} {medida:?}: {q:?} sai do contorno",
                        r.tipo
                    );
                }
            }
        }
    }
}

#[test]
fn bocas_do_fogao_e_do_cooktop_estao_nas_posicoes_do_3d() {
    for bocas in [4u8, 5, 6] {
        let r = objetos::padrao(&TipoParametrico::Fogao { bocas });
        let cena = objetos::gerar(&r).unwrap();
        let simbolo: Vec<P2> = simbolo_planta(&r)
            .iter()
            .filter_map(|t| match t {
                Traco::Circulo { centro, .. } => Some(*centro),
                _ => None,
            })
            .collect();
        assert_eq!(simbolo.len(), bocas as usize, "um círculo por boca");
        let no_3d = centros_do_3d(&cena, "Boca");
        let (a, b) = (ordenados(simbolo), ordenados(no_3d));
        assert_eq!(a.len(), b.len());
        for (p, q) in a.iter().zip(&b) {
            assert!(
                (p[0] - q[0]).abs() < 0.5 && (p[1] - q[1]).abs() < 0.5,
                "{p:?} x {q:?}"
            );
        }
    }
    for inducao in [false, true] {
        let r = objetos::padrao(&TipoParametrico::Cooktop { bocas: 5, inducao });
        let cena = objetos::gerar(&r).unwrap();
        let simbolo: Vec<P2> = simbolo_planta(&r)
            .iter()
            .filter_map(|t| match t {
                Traco::Circulo { centro, .. } => Some(*centro),
                _ => None,
            })
            .collect();
        let nome = if inducao { "Zona de indução" } else { "Boca" };
        let no_3d = centros_do_3d(&cena, nome);
        assert_eq!(simbolo.len(), no_3d.len(), "inducao {inducao}");
        let (a, b) = (ordenados(simbolo), ordenados(no_3d));
        for (p, q) in a.iter().zip(&b) {
            assert!(
                (p[0] - q[0]).abs() < 0.5 && (p[1] - q[1]).abs() < 0.5,
                "{p:?} x {q:?}"
            );
        }
    }
}

#[test]
fn a_frente_do_objeto_fica_em_menos_y() {
    // A linha da face das portas da geladeira duplex (700 × 700) fica 25 mm atrás da frente, em −Y.
    let geladeira = objetos::padrao(&TipoParametrico::Geladeira {
        portas: PortasDaGeladeira::Duplex,
    });
    let frente_y = simbolo_planta(&geladeira)
        .iter()
        .find_map(|t| match t {
            Traco::Polilinha {
                pontos,
                fechada: false,
                ..
            } if pontos[0][1] == pontos[1][1] && pontos[0][0] < 0.0 => Some(pontos[0][1]),
            _ => None,
        })
        .expect("a linha da frente");
    assert!((frente_y - (-350.0 + 25.0)).abs() < 1e-9, "{frente_y}");

    // A frente do ar-condicionado é reta na planta (a curva do 3D é no perfil, não na planta): uma
    // linha em −hp, de um lado ao outro da largura, e nenhum arco.
    let ar = objetos::padrao(&TipoParametrico::ArCondicionado);
    let (hl, hp) = (ar.medida_mm[0] / 2.0, ar.medida_mm[1] / 2.0);
    let simbolo = simbolo_planta(&ar);
    assert!(
        !simbolo.iter().any(|t| matches!(t, Traco::Arco { .. })),
        "sem arco na planta"
    );
    let frente = simbolo
        .iter()
        .find_map(|t| match t {
            Traco::Polilinha {
                pontos,
                fechada: false,
                ..
            } if pontos.len() == 2 && pontos[0][1] == -hp && pontos[1][1] == -hp => Some(pontos),
            _ => None,
        })
        .expect("a linha reta da frente, em −hp");
    assert!((frente[0][0] + hl).abs() < 1e-9 && (frente[1][0] - hl).abs() < 1e-9);
}

#[test]
fn coifa_de_ilha_tem_chamine_centrada_e_a_de_parede_encostada_atras() {
    let ilha = objetos::padrao(&TipoParametrico::Coifa { ilha: true });
    let chamine = simbolo_planta(&ilha)[2].clone();
    let Traco::Polilinha { pontos, .. } = chamine else {
        panic!("a chaminé é um retângulo")
    };
    let cx = (pontos[0][0] + pontos[1][0]) / 2.0;
    let cy = (pontos[0][1] + pontos[2][1]) / 2.0;
    assert!(cx.abs() < 1e-9 && cy.abs() < 1e-9, "centrada");
    let parede = objetos::padrao(&TipoParametrico::Coifa { ilha: false });
    let chamine = simbolo_planta(&parede)[2].clone();
    let Traco::Polilinha { pontos, .. } = chamine else {
        panic!("a chaminé é um retângulo")
    };
    let [_, p, _] = parede.medida_mm;
    assert!(
        (pontos[2][1] - p / 2.0).abs() < 1e-9,
        "encostada na parede de trás"
    );
}

#[test]
fn lava_loucas_tem_duas_linhas_e_nenhum_circulo() {
    let r = objetos::padrao(&TipoParametrico::LavaLoucas);
    let simbolo = simbolo_planta(&r);
    let linhas = simbolo
        .iter()
        .filter(|t| matches!(t, Traco::Polilinha { fechada: false, .. }))
        .count();
    assert_eq!(linhas, 2);
    assert!(!simbolo.iter().any(|t| matches!(t, Traco::Circulo { .. })));
}

#[test]
fn lavadora_e_secadora_tem_cesto_redondo_e_o_tanque_tem_ralo() {
    for tipo in [
        TipoParametrico::Lavadora {
            abertura: AberturaDaLavadora::Frontal,
        },
        TipoParametrico::Secadora,
    ] {
        let simbolo = simbolo_planta(&objetos::padrao(&tipo));
        assert!(
            simbolo
                .iter()
                .any(|t| matches!(t, Traco::Circulo { centro, .. } if *centro == [0.0, 0.0]))
        );
    }
    let tanque = objetos::padrao(&TipoParametrico::Tanque { com_coluna: true });
    let ralo = simbolo_planta(&tanque)
        .into_iter()
        .filter(|t| matches!(t, Traco::Circulo { .. }))
        .count();
    assert_eq!(ralo, 1);
    // A cuba é de cantos arredondados: quatro arcos de um quarto de volta.
    let arcos = simbolo_planta(&tanque)
        .iter()
        .filter(|t| matches!(t, Traco::Arco { .. }))
        .count();
    assert_eq!(arcos, 4);
}

#[test]
fn acabamento_nao_muda_o_simbolo() {
    // O símbolo é o da planta: a cor fica com a camada, não com o traço.
    let a = objetos::padrao(&TipoParametrico::Forno);
    let b = ObjetoParametrico {
        acabamento: AcabamentoDoObjeto::Preto,
        ..a
    };
    assert_eq!(simbolo_planta(&a), simbolo_planta(&b));
}
