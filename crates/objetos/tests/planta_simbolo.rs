//! O símbolo 2D (planta) dos eletrodomésticos: o contorno é o retângulo exato, o símbolo cabe nele,
//! as bocas e zonas estão nas posições do 3D, e a frente fica em −Y.

use importador::cena::Cena;
use modelo::{
    AberturaDaLavadora, AcabamentoDoObjeto, FormaDaCuba, ObjetoParametrico, PortasDaGeladeira,
    TipoParametrico,
};
use objetos::{ClasseDoTraco, Traco, simbolo_planta};

type P2 = [f64; 2];

fn todas_as_receitas() -> Vec<ObjetoParametrico> {
    objetos::todas_as_familias()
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

/// As peças de contorno retangular (L × P): os eletrodomésticos, a pia, a cuba embutida e o box reto. As
/// outras (redondas e de forma própria) desenham o contorno da forma delas (PR 7, I7).
fn de_contorno_retangular(tipo: &TipoParametrico) -> bool {
    !matches!(
        tipo,
        TipoParametrico::Bacia { .. }
            | TipoParametrico::CubaDeBanheiro {
                forma: FormaDaCuba::ApoioRedonda | FormaDaCuba::ApoioRetangular,
            }
            | TipoParametrico::Lavatorio { .. }
            | TipoParametrico::Torneira { .. }
            | TipoParametrico::Chuveiro { .. }
            | TipoParametrico::BoxDeVidro { de_canto: true }
            | TipoParametrico::Banheira { .. }
            | TipoParametrico::PiaDeCozinha { .. }
            | TipoParametrico::CubaDeBanheiro {
                forma: FormaDaCuba::Embutir,
            }
    )
}

#[test]
fn contorno_e_o_retangulo_exato_em_todas_as_variantes() {
    for r in todas_as_receitas()
        .into_iter()
        .filter(|r| de_contorno_retangular(&r.tipo))
    {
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
fn as_loucas_de_forma_propria_tem_contorno_de_forma_real() {
    // I7: as que não são retangulares desenham um contorno (Contorno) que não é o retângulo L × P.
    for r in todas_as_receitas()
        .into_iter()
        .filter(|r| !de_contorno_retangular(&r.tipo))
    {
        let tem_contorno = simbolo_planta(&r).iter().any(|t| {
            matches!(
                t,
                Traco::Polilinha {
                    classe: ClasseDoTraco::Contorno,
                    ..
                } | Traco::Circulo {
                    classe: ClasseDoTraco::Contorno,
                    ..
                }
            )
        });
        assert!(tem_contorno, "{:?}: falta o contorno da forma", r.tipo);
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

#[test]
fn box_de_canto_no_simbolo_fica_na_frente_e_a_esquerda_como_no_3d() {
    // Menor 3: o L do box é o do 3D, com o canto no cruzamento do vidro da lateral (à esquerda) com o
    // vidro da frente, e as duas pernas para a direita e para trás. Espelhado para a direita, falha.
    let r = objetos::padrao(&TipoParametrico::BoxDeVidro { de_canto: true });
    let cena = objetos::gerar(&r).unwrap();
    let lateral = centros_do_3d(&cena, "Vidro da lateral");
    let frente = centros_do_3d(&cena, "Vidro fixo da frente");
    let l = simbolo_planta(&r)
        .iter()
        .find_map(|t| match t {
            Traco::Polilinha {
                pontos,
                fechada: false,
                classe: ClasseDoTraco::Contorno,
            } if pontos.len() == 3 => Some(pontos.clone()),
            _ => None,
        })
        .expect("o L de contorno do box");
    let canto = l[1];
    assert!(
        (canto[0] - lateral[0][0]).abs() < 1.0,
        "canto {canto:?}, vidro da lateral em x {}",
        lateral[0][0]
    );
    assert!(
        (canto[1] - frente[0][1]).abs() < 1.0,
        "canto {canto:?}, vidro da frente em y {}",
        frente[0][1]
    );
    assert!(l[2][0] > canto[0], "a perna da frente vai para a direita");
    assert!(l[0][1] > canto[1], "a perna da lateral vai para trás");
}

#[test]
fn bacia_com_caixa_desenha_a_caixa_acoplada_no_fundo_do_simbolo() {
    // Menor 3: o retângulo da caixa, de um lado ao outro, do fim do vaso (180 mm antes da parede) até a
    // parede, é contorno no símbolo. Sem ele, falha.
    let r = objetos::padrao(&TipoParametrico::Bacia { com_caixa: true });
    let (hl, hp) = (r.medida_mm[0] / 2.0, r.medida_mm[1] / 2.0);
    let fim = hp - 180.0;
    let achou = simbolo_planta(&r).iter().any(|t| match t {
        Traco::Polilinha {
            pontos,
            fechada: true,
            classe: ClasseDoTraco::Contorno,
        } if pontos.len() == 4 => {
            let xs: Vec<f64> = pontos.iter().map(|p| p[0]).collect();
            let ys: Vec<f64> = pontos.iter().map(|p| p[1]).collect();
            let (x0, x1) = (
                xs.iter().cloned().fold(f64::INFINITY, f64::min),
                xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
            );
            let (y0, y1) = (
                ys.iter().cloned().fold(f64::INFINITY, f64::min),
                ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
            );
            (x0 + hl).abs() < 1e-9
                && (x1 - hl).abs() < 1e-9
                && (y0 - fim).abs() < 1e-9
                && (y1 - hp).abs() < 1e-9
        }
        _ => false,
    });
    assert!(achou, "o retângulo da caixa, de −hl a hl e de {fim} a {hp}");
}

#[test]
fn bacia_tem_o_corpo_traseiro_no_contorno_do_simbolo_nas_duas() {
    // Menor 1: o contorno da bacia é a planta em D do 3D, com os dois cantos de trás na parede, nas
    // duas bacias. Só a elipse do vaso deixa esses cantos de fora (falha).
    for com_caixa in [true, false] {
        let r = objetos::padrao(&TipoParametrico::Bacia { com_caixa });
        let (hl, hp) = (r.medida_mm[0] / 2.0, r.medida_mm[1] / 2.0);
        let contorno = simbolo_planta(&r)
            .iter()
            .find_map(|t| match t {
                Traco::Polilinha {
                    pontos,
                    fechada: true,
                    classe: ClasseDoTraco::Contorno,
                } if pontos.len() > 4 => Some(pontos.clone()),
                _ => None,
            })
            .expect("o contorno da bacia");
        for canto in [[-hl, hp], [hl, hp]] {
            assert!(
                contorno
                    .iter()
                    .any(|p| (p[0] - canto[0]).abs() < 1e-9 && (p[1] - canto[1]).abs() < 1e-9),
                "com_caixa={com_caixa}: o contorno não passa pelo canto {canto:?}"
            );
        }
    }
}

#[test]
fn chuveiro_de_parede_desenha_a_placa_na_parede() {
    // Menor 2: o braço chega à placa de 80 × 20, encostada na parede, como no 3D. Sem a placa, falha.
    let r = objetos::padrao(&TipoParametrico::Chuveiro { de_parede: true });
    let hp = r.medida_mm[1] / 2.0;
    let achou = simbolo_planta(&r).iter().any(|t| match t {
        Traco::Polilinha {
            pontos,
            fechada: true,
            classe: ClasseDoTraco::Contorno,
        } if pontos.len() == 4 => {
            let x0 = pontos.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
            let x1 = pontos
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let y0 = pontos.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            let y1 = pontos
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max);
            (x0 + 40.0).abs() < 1e-9
                && (x1 - 40.0).abs() < 1e-9
                && (y0 - (hp - 20.0)).abs() < 1e-9
                && (y1 - hp).abs() < 1e-9
        }
        _ => false,
    });
    assert!(
        achou,
        "a placa de 80 × 20 encostada na parede (y de {} a {hp})",
        hp - 20.0
    );
}
