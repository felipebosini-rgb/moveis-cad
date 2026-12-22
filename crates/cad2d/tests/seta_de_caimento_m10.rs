//! M10: a seta de caimento de uma água sai perpendicular à aresta baixa, apontando para ela, e passa
//! por dentro da região da água. Antes, ia do centro do contorno até o meio da aresta, o que fica torto
//! quando o contorno não é simétrico.

use cad2d::vistas::{ParametrosVista, camadas, gerar_cobertura};
use modelo::{Agua, Cobertura, Fase, Forma2D, Nivel, PontoPlanta, Projeto, ponto_no_poligono};

/// Trapézio de 8000 na base e 6000 no topo, 4000 de altura, com uma água só na aresta de baixo (0, 1).
/// O centro dos vértices fica em x = 3500, e o meio da aresta em x = 4000: a seta antiga sai torta.
const TRAPEZIO: [(f64, f64); 4] = [
    (0.0, 0.0),
    (8_000.0, 0.0),
    (6_000.0, 4_000.0),
    (0.0, 4_000.0),
];

fn projeto() -> Projeto {
    let mut p = Projeto::novo("M10 seta");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    p.transacao("cobertura", |tx| {
        Ok(tx.inserir(Cobertura {
            nivel,
            contorno: TRAPEZIO
                .iter()
                .map(|&(x, y)| PontoPlanta::novo(x, y))
                .collect(),
            aguas: vec![Agua {
                aresta_baixa: (0, 1),
                caimento: Some(30.0),
            }],
            beiral: 0.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        }))
    })
    .expect("cobertura");
    p
}

/// Distância de `p` ao segmento `a`-`b`.
fn dist_ao_segmento(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * ex + (p.1 - a.1) * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
    (p.0 - a.0 - ex * t).hypot(p.1 - a.1 - ey * t)
}

/// Dentro do trapézio e a mais de 1 mm das bordas.
fn dentro_da_regiao(p: (f64, f64)) -> bool {
    let n = TRAPEZIO.len();
    let borda_proxima =
        (0..n).any(|i| dist_ao_segmento(p, TRAPEZIO[i], TRAPEZIO[(i + 1) % n]) <= 1.0);
    let contorno: Vec<PontoPlanta> = TRAPEZIO
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
    !borda_proxima && modelo::ponto_no_poligono(PontoPlanta::novo(p.0, p.1), &contorno)
}

#[test]
fn seta_de_caimento_e_perpendicular_a_aresta_baixa_e_aponta_para_ela() {
    let vista = gerar_cobertura(&projeto(), &ParametrosVista::default());
    // Linhas da cobertura com as duas pontas dentro da região da água (as bordas ficam de fora).
    let dentro: Vec<((f64, f64), (f64, f64))> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::COBERTURA)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        .filter(|(a, b)| dentro_da_regiao(*a) && dentro_da_regiao(*b))
        .collect();

    // A aresta baixa é horizontal (y = 0), então a seta é vertical. Só uma linha vertical passa por dentro.
    let verticais: Vec<_> = dentro
        .iter()
        .filter(|(a, b)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() > 1.0)
        .collect();
    assert_eq!(
        verticais.len(),
        1,
        "a seta devia ser uma linha vertical só: {dentro:?}"
    );
    let (a, b) = *verticais[0];
    // A ponta fica mais perto da aresta baixa (y = 0) do que a cauda, e dentro da região.
    let (ponta, cauda) = if a.1 < b.1 { (a, b) } else { (b, a) };
    assert!(
        ponta.1 < cauda.1,
        "a ponta devia apontar para a aresta baixa"
    );
    assert!(
        ponta.1 > 0.0,
        "a ponta fica dentro da região, não na aresta"
    );
}

/// Projeto com uma cobertura de `contorno`, as águas dadas e o beiral.
fn projeto_com(contorno: &[(f64, f64)], aguas: Vec<Agua>, beiral: f64) -> Projeto {
    let mut p = Projeto::novo("IMP-2 seta");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    p.transacao("cobertura", |tx| {
        Ok(tx.inserir(Cobertura {
            nivel,
            contorno: contorno
                .iter()
                .map(|&(x, y)| PontoPlanta::novo(x, y))
                .collect(),
            aguas,
            beiral,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        }))
    })
    .expect("cobertura");
    p
}

/// Distância de `q` à borda mais próxima da região `r`.
fn dist_a_borda(q: (f64, f64), r: &[PontoPlanta]) -> f64 {
    (0..r.len())
        .map(|i| {
            let a = (r[i].x, r[i].y);
            let b = (r[(i + 1) % r.len()].x, r[(i + 1) % r.len()].y);
            dist_ao_segmento(q, a, b)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Os erros da seta de cada água: tem de haver uma só seta dentro da região (paralela à normal da
/// água, com as duas pontas dentro e a mais de 1 mm das bordas), e a ponta (onde saem as asas) tem de
/// estar mais perto da aresta baixa que a cauda. Quem confere é a própria vista gerada.
fn erros_das_setas(p: &Projeto) -> Vec<String> {
    let vista = gerar_cobertura(p, &ParametrosVista::default());
    let linhas: Vec<((f64, f64), (f64, f64))> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::COBERTURA)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        .collect();
    let mut erros = Vec::new();
    for (_, cob) in p.coberturas().iter() {
        for ai in 0..cob.aguas.len() {
            let Some(regiao) = cob.regiao_da_agua(ai) else {
                erros.push(format!("água {ai}: sem região"));
                continue;
            };
            let Some((nx, ny)) = cob.normal_da_agua(ai) else {
                erros.push(format!("água {ai}: sem normal"));
                continue;
            };
            let Some(&pa) = cob.contorno.get(cob.aguas[ai].aresta_baixa.0) else {
                erros.push(format!("água {ai}: sem aresta baixa"));
                continue;
            };
            let poligono: Vec<(f64, f64)> = regiao.iter().map(|q| (q.x, q.y)).collect();
            let dentro = |q: (f64, f64)| {
                ponto_no_poligono(PontoPlanta::novo(q.0, q.1), &regiao)
                    && dist_a_borda(q, &regiao) > 1.0
            };
            let setas: Vec<_> = linhas
                .iter()
                .filter(|(a, b)| {
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let comp = dx.hypot(dy);
                    comp > 1.0
                        && (dx * ny - dy * nx).abs() <= 1e-6 * comp
                        && dentro(*a)
                        && dentro(*b)
                })
                .collect();
            if setas.len() != 1 {
                erros.push(format!(
                    "água {ai}: {} setas dentro da região (esperada 1), região {poligono:?}",
                    setas.len()
                ));
                continue;
            }
            let (a, b) = *setas[0];
            // A ponta é a extremidade de onde saem as asas (outras linhas que começam nela).
            let asas = |e: (f64, f64)| {
                linhas
                    .iter()
                    .filter(|(u, v)| {
                        let toca =
                            |q: (f64, f64)| (q.0 - e.0).abs() < 1e-6 && (q.1 - e.1).abs() < 1e-6;
                        (toca(*u) || toca(*v)) && !((u == &a && v == &b) || (u == &b && v == &a))
                    })
                    .count()
            };
            let (ponta, cauda) = if asas(a) >= 2 { (a, b) } else { (b, a) };
            let altura = |q: (f64, f64)| (q.0 - pa.x) * nx + (q.1 - pa.y) * ny;
            if altura(ponta) >= altura(cauda) {
                erros.push(format!(
                    "água {ai}: a seta sobe (ponta a {:.1} da aresta, cauda a {:.1})",
                    altura(ponta),
                    altura(cauda)
                ));
            }
        }
    }
    erros
}

/// Telhado de 4 águas (8000 de comprimento, `largura` de largura, caimento de 20%), com e sem beiral.
/// As duas águas das pontas (aresta baixa na largura) davam seta morro acima com o beiral de 600.
#[test]
fn seta_de_4_aguas_estreitas_morro_abaixo_com_e_sem_beiral() {
    for largura in [2000.0, 3000.0] {
        for beiral in [0.0, 600.0] {
            let contorno = [(0.0, 0.0), (8000.0, 0.0), (8000.0, largura), (0.0, largura)];
            let aguas = [(0, 1), (1, 2), (2, 3), (3, 0)]
                .iter()
                .map(|&aresta_baixa| Agua {
                    aresta_baixa,
                    caimento: Some(20.0),
                })
                .collect();
            let p = projeto_com(&contorno, aguas, beiral);
            let erros = erros_das_setas(&p);
            assert!(
                erros.is_empty(),
                "4 águas, largura {largura}, beiral {beiral}:\n{}",
                erros.join("\n")
            );
        }
    }
}

/// L de 9000 x 9000 com braços de 2000 e uma água só, na aresta de baixo. A seta antiga saía a 3,5 m
/// fora do contorno. Com e sem beiral, a seta fica dentro da região e desce.
#[test]
fn seta_de_l_de_uma_agua_fica_dentro_da_regiao_e_desce_com_e_sem_beiral() {
    for beiral in [0.0, 600.0] {
        let contorno = [
            (0.0, 0.0),
            (9000.0, 0.0),
            (9000.0, 2000.0),
            (2000.0, 2000.0),
            (2000.0, 9000.0),
            (0.0, 9000.0),
        ];
        let aguas = vec![Agua {
            aresta_baixa: (0, 1),
            caimento: Some(30.0),
        }];
        let p = projeto_com(&contorno, aguas, beiral);
        let erros = erros_das_setas(&p);
        assert!(
            erros.is_empty(),
            "L, beiral {beiral}:\n{}",
            erros.join("\n")
        );
    }
}

/// U de uma água só, na aresta de baixo (3000 de largura, braços de 2000). Com e sem beiral.
#[test]
fn seta_de_u_de_uma_agua_fica_dentro_da_regiao_e_desce_com_e_sem_beiral() {
    for beiral in [0.0, 600.0] {
        let contorno = [
            (0.0, 0.0),
            (3000.0, 0.0),
            (3000.0, 6000.0),
            (2000.0, 6000.0),
            (2000.0, 2000.0),
            (1000.0, 2000.0),
            (1000.0, 6000.0),
            (0.0, 6000.0),
        ];
        let aguas = vec![Agua {
            aresta_baixa: (0, 1),
            caimento: Some(30.0),
        }];
        let p = projeto_com(&contorno, aguas, beiral);
        let erros = erros_das_setas(&p);
        assert!(
            erros.is_empty(),
            "U, beiral {beiral}:\n{}",
            erros.join("\n")
        );
    }
}

/// IMP-A: L de 8000 x 8000 com braço de 4000 (o meio do lance de baixo cai na aresta reentrante, x = 4000),
/// uma água na aresta de baixo, com beiral de 0 a 2000, em giros de 30 graus (com seno e cosseno, como o
/// projeto gira) e nos 2 sentidos. Com giro exato a conta cai certa por sorte; com seno e cosseno a perpendicular
/// corria por cima da aresta reentrante e a seta saía a 0 mm da borda, só a ponta aparecia.
#[test]
fn seta_de_l_com_braco_de_metade_nao_cai_sobre_o_contorno() {
    let base = [
        (0.0, 0.0),
        (8000.0, 0.0),
        (8000.0, 4000.0),
        (4000.0, 4000.0),
        (4000.0, 8000.0),
        (0.0, 8000.0),
    ];
    for espelhado in [false, true] {
        for graus in (0..360).step_by(30) {
            let (seno, cosseno) = (graus as f64).to_radians().sin_cos();
            let contorno: Vec<(f64, f64)> = base
                .iter()
                .map(|&(x, y)| {
                    let x = if espelhado { -x } else { x };
                    (x * cosseno - y * seno, x * seno + y * cosseno)
                })
                .collect();
            for beiral in [0.0, 300.0, 600.0, 1000.0, 2000.0] {
                let aguas = vec![Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                }];
                let p = projeto_com(&contorno, aguas, beiral);
                let erros = erros_das_setas(&p);
                assert!(
                    erros.is_empty(),
                    "L de braço 4000, espelhado {espelhado}, giro {graus}, beiral {beiral}:\n{}",
                    erros.join("\n")
                );
            }
        }
    }
}
