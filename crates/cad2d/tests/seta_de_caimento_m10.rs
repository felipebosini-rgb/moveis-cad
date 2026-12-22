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

/// Distância de um segmento a uma caixa `[xmin, ymin, xmax, ymax]` (0 se toca ou entra).
fn dist_segmento_caixa(a: (f64, f64), b: (f64, f64), c: [f64; 4]) -> f64 {
    let dentro = |q: (f64, f64)| q.0 >= c[0] && q.0 <= c[2] && q.1 >= c[1] && q.1 <= c[3];
    if dentro(a) || dentro(b) {
        return 0.0;
    }
    let cantos = [(c[0], c[1]), (c[2], c[1]), (c[2], c[3]), (c[0], c[3])];
    (0..4)
        .map(|i| dist_entre_segmentos(a, b, cantos[i], cantos[(i + 1) % 4]))
        .fold(f64::INFINITY, f64::min)
}

/// Distância entre dois segmentos (0 se cruzam).
fn dist_entre_segmentos(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> f64 {
    let orientacao = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (o1, o2) = (orientacao(a, b, c), orientacao(a, b, d));
    let (o3, o4) = (orientacao(c, d, a), orientacao(c, d, b));
    if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
        return 0.0;
    }
    [
        dist_ao_segmento(a, c, d),
        dist_ao_segmento(b, c, d),
        dist_ao_segmento(c, a, b),
        dist_ao_segmento(d, a, b),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

/// Item 6 da revisão do PR 3: o rótulo "i = X%" fica ao lado da haste da seta, com folga de meia altura
/// de texto, em qualquer direção. Antes ficava a 3 mm de escala do meio da haste, e com a seta na vertical
/// a caixa do texto cruzava a haste. Teste por caixa do texto (a de `caixa_texto`) contra o segmento.
#[test]
fn rotulo_do_caimento_fica_ao_lado_da_haste_com_folga_em_qualquer_direcao() {
    let l_de_braco_metade = [
        (0.0, 0.0),
        (8000.0, 0.0),
        (8000.0, 4000.0),
        (4000.0, 4000.0),
        (4000.0, 8000.0),
        (0.0, 8000.0),
    ];
    let formas = [TRAPEZIO.to_vec(), l_de_braco_metade.to_vec()];
    for forma in &formas {
        for graus in (0..360).step_by(30) {
            let (seno, cosseno) = f64::from(graus).to_radians().sin_cos();
            let contorno: Vec<(f64, f64)> = forma
                .iter()
                .map(|&(x, y)| (x * cosseno - y * seno, x * seno + y * cosseno))
                .collect();
            let p = projeto_com(
                &contorno,
                vec![Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                }],
                0.0,
            );
            let vista = gerar_cobertura(&p, &ParametrosVista::default());
            let da_cobertura = || {
                vista
                    .documento
                    .modelo
                    .iter()
                    .filter(|e| e.comuns.camada == camadas::COBERTURA)
            };
            let linhas: Vec<((f64, f64), (f64, f64))> = da_cobertura()
                .filter_map(|e| match &e.forma {
                    Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
                    _ => None,
                })
                .collect();
            let textos: Vec<((f64, f64), f64, String)> = vista
                .documento
                .modelo
                .iter()
                .filter(|e| e.comuns.camada == camadas::TEXTO)
                .filter_map(|e| match &e.forma {
                    Forma2D::Texto(t) if t.valor.starts_with("i = ") => {
                        Some(((t.posicao.x, t.posicao.y), t.altura, t.valor.clone()))
                    }
                    _ => None,
                })
                .collect();
            let (_, cob) = p.coberturas().iter().next().expect("cobertura");
            let regiao = cob.regiao_da_agua(0).expect("região da água");
            let (nx, ny) = cob.normal_da_agua(0).expect("normal da água");
            let dentro = |q: (f64, f64)| {
                ponto_no_poligono(PontoPlanta::novo(q.0, q.1), &regiao)
                    && dist_a_borda(q, &regiao) > 1.0
            };
            // A haste: a linha paralela à normal, com as duas pontas dentro da região.
            let hastes: Vec<_> = linhas
                .iter()
                .filter(|(a, b)| {
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    dx.hypot(dy) > 1.0
                        && (dx * ny - dy * nx).abs() <= 1e-6 * dx.hypot(dy)
                        && dentro(*a)
                        && dentro(*b)
                })
                .collect();
            assert_eq!(hastes.len(), 1, "uma haste (giro {graus}): {hastes:?}");
            assert_eq!(textos.len(), 1, "um rótulo (giro {graus}): {textos:?}");
            let (a, b) = *hastes[0];
            let ((x, y), altura, valor) = &textos[0];
            let caixa = cad2d::vistas::rotulos::caixa_texto((*x, *y), valor, *altura, 0.0);
            let folga = dist_segmento_caixa(a, b, caixa);
            assert!(
                folga >= altura / 2.0 - 1e-6,
                "rótulo {valor:?} a {folga:.3} mm da haste (giro {graus}), esperado ao menos {:.3}",
                altura / 2.0
            );
        }
    }
}

/// Como a vista escreve o caimento no rótulo: até 2 casas, com vírgula e sem zeros do fim.
fn texto_do_caimento(v: f64) -> String {
    let t = format!("{v:.2}");
    t.trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

/// Os rótulos "i = X%" da vista, por texto, com a posição do centro.
fn rotulos_do_caimento(vista: &cad2d::vistas::Vista) -> Vec<(String, (f64, f64))> {
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::TEXTO)
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) if t.valor.starts_with("i = ") => {
                Some((t.valor.clone(), (t.posicao.x, t.posicao.y)))
            }
            _ => None,
        })
        .collect()
}

/// MEN-1 (revisão do PR 3): em água estreita o rótulo do caimento tem de ficar dentro da própria água. Antes
/// (b215b083) ele ia sempre para um lado da haste, e em telhado de 1,5 a 2 m de largura caía na água vizinha ou
/// fora do telhado. Telhados de 1, 2 e 4 águas, quadrados e retangulares, em 1:50 e 1:100: o centro de cada
/// rótulo cai dentro da água dele. Os de 2 x 6 m e 1,5 x 4 m (4 águas) já estavam dentro; ficam como teste.
#[test]
fn rotulo_do_caimento_em_agua_estreita_fica_dentro_da_propria_agua() {
    let configuracoes: [&[(usize, usize)]; 3] = [
        &[(0, 1)],
        &[(0, 1), (2, 3)],
        &[(0, 1), (1, 2), (2, 3), (3, 0)],
    ];
    // (largura, comprimento) em mm: 1,5 x 1,5 m; 1,5 x 4 m; 2 x 6 m; 2 x 2 m.
    let medidas = [
        (1500.0, 1500.0),
        (1500.0, 4000.0),
        (2000.0, 6000.0),
        (2000.0, 2000.0),
    ];
    for (largura, comprimento) in medidas {
        let contorno = [
            (0.0, 0.0),
            (comprimento, 0.0),
            (comprimento, largura),
            (0.0, largura),
        ];
        for escala in [50.0, 100.0] {
            for arestas in configuracoes {
                let aguas: Vec<Agua> = arestas
                    .iter()
                    .enumerate()
                    .map(|(k, &aresta_baixa)| Agua {
                        aresta_baixa,
                        caimento: Some(8.33 + k as f64),
                    })
                    .collect();
                let p = projeto_com(&contorno, aguas, 0.0);
                let parametros = ParametrosVista {
                    escala,
                    ..ParametrosVista::default()
                };
                let vista = gerar_cobertura(&p, &parametros);
                let rotulos = rotulos_do_caimento(&vista);
                let (_, cob) = p.coberturas().iter().next().expect("cobertura");
                let desenho = cob.para_o_desenho();
                for k in 0..arestas.len() {
                    let rotulo = format!("i = {}%", texto_do_caimento(8.33 + k as f64));
                    let (_, centro) = rotulos
                        .iter()
                        .find(|(texto, _)| *texto == rotulo)
                        .unwrap_or_else(|| {
                            panic!("rótulo {rotulo:?} ({largura} x {comprimento}, 1:{escala})")
                        });
                    let regiao = desenho.regiao_da_agua(k).expect("região da água");
                    assert!(
                        ponto_no_poligono(PontoPlanta::novo(centro.0, centro.1), &regiao),
                        "rótulo {rotulo:?} fora da própria água: {largura} x {comprimento}, \
                         {} águas, 1:{escala}, centro {centro:?}",
                        arestas.len()
                    );
                }
            }
        }
    }
}

/// MEN-1: onde o lado de hoje já cabe, o rótulo fica onde estava. Telhado grande (8 x 6 m, 4 águas): as
/// posições (centro do texto) de antes da correção, em 1:50 e 1:100.
#[test]
fn rotulo_de_telhado_grande_fica_no_lugar_de_hoje() {
    let contorno = [(0.0, 0.0), (8000.0, 0.0), (8000.0, 6000.0), (0.0, 6000.0)];
    let esperado = [
        (
            50.0,
            [
                (4333.75, 2250.0),
                (7250.0, 3140.625),
                (3666.25, 5250.0),
                (375.0, 2859.375),
            ],
        ),
        (
            100.0,
            [
                (4667.5, 2250.0),
                (7250.0, 3281.25),
                (3332.5, 5250.0),
                (375.0, 2718.75),
            ],
        ),
    ];
    for (escala, posicoes) in esperado {
        let aguas: Vec<Agua> = [(0, 1), (1, 2), (2, 3), (3, 0)]
            .iter()
            .zip([10.0, 20.0, 30.0, 40.0])
            .map(|(&aresta_baixa, caimento)| Agua {
                aresta_baixa,
                caimento: Some(caimento),
            })
            .collect();
        let p = projeto_com(&contorno, aguas, 0.0);
        let vista = gerar_cobertura(
            &p,
            &ParametrosVista {
                escala,
                ..ParametrosVista::default()
            },
        );
        let rotulos = rotulos_do_caimento(&vista);
        for (k, (x, y)) in posicoes.iter().enumerate() {
            let rotulo = format!("i = {}%", 10 * (k + 1));
            let (_, centro) = rotulos
                .iter()
                .find(|(texto, _)| *texto == rotulo)
                .unwrap_or_else(|| panic!("rótulo {rotulo:?} em 1:{escala}"));
            assert!(
                (centro.0 - x).abs() < 1e-3 && (centro.1 - y).abs() < 1e-3,
                "rótulo {rotulo:?} em 1:{escala} saiu em {centro:?}, era ({x}, {y})"
            );
        }
    }
}
