//! Testes obrigatórios da vista 2D do corte 3D (roteiro das linhas ocultas, PR 1, itens 1 a 6).
//! As coordenadas são em mm do projeto; na vista de frente o eixo horizontal é X e o vertical é Z.

use std::time::Instant;

use modelo::Forma2D;
use vista_corte::{
    CAMADA_CORTADO, CAMADA_OCULTA, CAMADA_VISTA, ErroCorte, MalhaCorte, OpcoesCorte, Plano,
    VistaDeCorte, gerar_vista_corte,
};

/// Tolerância do roteiro: escala x 0,05 mm (no papel), com a escala padrão 1:50, são 2,5 mm do modelo.
const TOL: f64 = 50.0 * 0.05;

/// Uma caixa alinhada aos eixos, com triângulos e arestas como a `caixa_orientada` da vista 3D.
fn caixa(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> MalhaCorte {
    MalhaCorte {
        posicoes: vec![
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
        ],
        triangulos: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ],
        arestas: vec![
            [0, 1],
            [1, 2],
            [2, 3],
            [3, 0],
            [4, 5],
            [5, 6],
            [6, 7],
            [7, 4],
            [0, 4],
            [1, 5],
            [2, 6],
            [3, 7],
        ],
    }
}

fn opcoes(beyond: bool) -> OpcoesCorte {
    OpcoesCorte {
        beyond,
        ..OpcoesCorte::default()
    }
}

fn gerar(malhas: &[MalhaCorte], plano: &Plano, beyond: bool) -> VistaDeCorte {
    gerar_vista_corte(malhas, plano, &opcoes(beyond)).expect("a vista deveria sair")
}

/// As linhas de uma camada, como pares de pontos (mm do projeto).
fn linhas(v: &VistaDeCorte, camada: &str) -> Vec<[[f64; 2]; 2]> {
    v.vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some([[l.inicio.x, l.inicio.y], [l.fim.x, l.fim.y]]),
            _ => None,
        })
        .collect()
}

/// Os trechos verticais (x quase constante, z variando) em torno de `x`, como intervalos de z.
fn verticais_em(ls: &[[[f64; 2]; 2]], x: f64) -> Vec<(f64, f64)> {
    ls.iter()
        .filter(|l| l.iter().all(|p| (p[0] - x).abs() <= TOL) && (l[0][1] - l[1][1]).abs() > TOL)
        .map(|l| (l[0][1].min(l[1][1]), l[0][1].max(l[1][1])))
        .collect()
}

/// Plano de frente: visto do lado -Y, olhando para +Y. Em y = -10 m não tira nada.
fn frente_sem_corte() -> Plano {
    Plano::novo([0.0, 1.0, 0.0], [0.0, -10_000.0, 0.0]).unwrap()
}

/// Duas caixas: A na frente (y 0..100, x 0..400, z 0..700) e B atrás (y 500..600, x 250..1000, z 0..800).
fn duas_caixas() -> [MalhaCorte; 2] {
    [
        caixa(0.0, 400.0, 0.0, 100.0, 0.0, 700.0),
        caixa(250.0, 1000.0, 500.0, 600.0, 0.0, 800.0),
    ]
}

#[test]
fn duas_caixas_as_arestas_de_tras_somem_no_trecho_tapado() {
    // A tapa B até z = 700. A aresta de B em x = 250 (a da frente) fica tapada de z 0 a 700 e aparece de 700 a 800.
    let v = gerar(&duas_caixas(), &frente_sem_corte(), false);
    let vis = verticais_em(&linhas(&v, CAMADA_VISTA), 250.0);
    assert!(
        !vis.is_empty(),
        "a aresta de trás deveria aparecer acima de z = 700"
    );
    let zmin = vis.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
    let zmax = vis.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (zmin - 700.0).abs() <= TOL,
        "começa em z = {zmin}, esperado 700"
    );
    assert!(
        (zmax - 800.0).abs() <= TOL,
        "termina em z = {zmax}, esperado 800"
    );
    assert!(
        vis.iter().all(|s| s.0 >= 700.0 - TOL),
        "trecho tapado apareceu: {vis:?}"
    );
}

#[test]
fn plano_cortando_caixa_da_contorno_retangular_e_nao_desenha_o_lado_descartado() {
    // Caixa A (x 0..1000, y 0..600, z 0..800) cortada em y = 300, fica y >= 300. A caixa C (x 1200..1500)
    // está inteira do lado que sai. Visto de frente, o contorno cortado é o retângulo x 0..1000, z 0..800.
    let a = caixa(0.0, 1000.0, 0.0, 600.0, 0.0, 800.0);
    let c = caixa(1200.0, 1500.0, 0.0, 100.0, 0.0, 800.0);
    let plano = Plano::novo([0.0, 1.0, 0.0], [0.0, 300.0, 0.0]).unwrap();
    let v = gerar(&[a, c], &plano, false);

    let cortes = linhas(&v, CAMADA_CORTADO);
    let perimetro: f64 = cortes
        .iter()
        .map(|l| ((l[0][0] - l[1][0]).powi(2) + (l[0][1] - l[1][1]).powi(2)).sqrt())
        .sum();
    assert!(
        (perimetro - 3600.0).abs() < 1e-6,
        "perímetro {perimetro}, esperado 3600"
    );
    let (xs, zs): (Vec<f64>, Vec<f64>) = cortes
        .iter()
        .flat_map(|l| [l[0], l[1]])
        .map(|p| (p[0], p[1]))
        .unzip();
    let intervalo = |v: &[f64]| {
        (
            v.iter().copied().fold(f64::INFINITY, f64::min),
            v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let (x0, x1) = intervalo(&xs);
    let (z0, z1) = intervalo(&zs);
    assert!(
        x0.abs() < 1e-6 && (x1 - 1000.0).abs() < 1e-6,
        "x do corte {x0}..{x1}"
    );
    assert!(
        z0.abs() < 1e-6 && (z1 - 800.0).abs() < 1e-6,
        "z do corte {z0}..{z1}"
    );

    // Nada do lado descartado: a caixa C (x 1200..1500) não aparece em nenhuma camada.
    for camada in [CAMADA_VISTA, CAMADA_CORTADO] {
        for l in linhas(&v, camada) {
            for p in l {
                assert!(
                    p[0] <= 1000.0 + TOL,
                    "traço do lado descartado em {camada}: {p:?}"
                );
            }
        }
    }
}

/// Os pares de pontos de um desenho, cada par ordenado e a lista ordenada: compara desenhos, não a ordem.
fn normalizadas(ls: Vec<[[f64; 2]; 2]>) -> Vec<[f64; 4]> {
    let mut out: Vec<[f64; 4]> = ls
        .into_iter()
        .map(|l| {
            let (p, q) = if (l[0][0], l[0][1]) <= (l[1][0], l[1][1]) {
                (l[0], l[1])
            } else {
                (l[1], l[0])
            };
            [p[0], p[1], q[0], q[1]]
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

#[test]
fn cover_ligado_e_desligado_dao_o_mesmo_desenho() {
    let mut cena = duas_caixas().to_vec();
    cena.push(caixa(1100.0, 1400.0, 300.0, 900.0, 0.0, 1200.0));
    let plano = frente_sem_corte();
    let com = gerar_vista_corte(
        &cena,
        &plano,
        &OpcoesCorte {
            beyond: true,
            cover: true,
            ..OpcoesCorte::default()
        },
    )
    .unwrap();
    let sem = gerar_vista_corte(
        &cena,
        &plano,
        &OpcoesCorte {
            beyond: true,
            cover: false,
            ..OpcoesCorte::default()
        },
    )
    .unwrap();
    for camada in [CAMADA_VISTA, CAMADA_OCULTA] {
        let a = normalizadas(linhas(&com, camada));
        let b = normalizadas(linhas(&sem, camada));
        assert!(!a.is_empty(), "a camada {camada} deveria ter traços");
        assert_eq!(a.len(), b.len(), "número de traços em {camada}");
        for (p, q) in a.iter().zip(&b) {
            for i in 0..4 {
                assert!(
                    (p[i] - q[i]).abs() < 1e-9,
                    "traço diferente em {camada}: {p:?} e {q:?}"
                );
            }
        }
    }
}

#[test]
fn cena_vazia_plano_sem_nada_e_malha_com_nan_sem_panico() {
    let plano = Plano::horizontal(1500.0).unwrap();
    let sem_nada = |v: &VistaDeCorte| {
        [CAMADA_VISTA, CAMADA_OCULTA, CAMADA_CORTADO]
            .iter()
            .all(|c| linhas(v, c).is_empty())
    };

    // Cena vazia: sai uma vista sem linhas.
    let vazia =
        gerar_vista_corte(&[], &plano, &OpcoesCorte::default()).expect("cena vazia não é erro");
    assert!(sem_nada(&vazia));

    // Plano sem nada: a caixa (z 0..800) está toda do lado que sai (o plano fica abaixo de z = -5000).
    let abaixo = Plano::horizontal(-5000.0).unwrap();
    let nada = gerar_vista_corte(
        &[caixa(0.0, 1000.0, 0.0, 600.0, 0.0, 800.0)],
        &abaixo,
        &OpcoesCorte::default(),
    )
    .expect("plano sem peças não é erro");
    assert!(sem_nada(&nada));

    // Malha com NaN: erro claro, sem pânico.
    let mut ruim = caixa(0.0, 1000.0, 0.0, 600.0, 0.0, 800.0);
    ruim.posicoes[3][1] = f64::NAN;
    match gerar_vista_corte(&[ruim], &plano, &OpcoesCorte::default()) {
        Err(ErroCorte::NumeroInvalido(msg)) => assert!(msg.contains("malha 1"), "{msg}"),
        outro => panic!("esperado erro de número inválido, veio {outro:?}"),
    }

    // Índice fora da lista de posições: erro claro, sem pânico.
    let mut fora = caixa(0.0, 1000.0, 0.0, 600.0, 0.0, 800.0);
    fora.triangulos[0] = [0, 1, 99];
    assert!(matches!(
        gerar_vista_corte(&[fora], &plano, &OpcoesCorte::default()),
        Err(ErroCorte::NumeroInvalido(_))
    ));

    // Plano inválido não se monta: normal nula ou NaN.
    assert!(Plano::novo([0.0; 3], [0.0; 3]).is_none());
    assert!(Plano::novo([f64::NAN, 0.0, 1.0], [0.0; 3]).is_none());
}

#[test]
fn ocultas_com_beyond_aparecem_tracejadas() {
    // Com `beyond`, o trecho tapado aparece na camada tracejada. A aresta da frente de B (y = 500, x = 250) fica
    // tapada de z 0 a 700 pela caixa A. A aresta de trás de B (y = 600, mesmo x) fica tapada em toda a altura pela
    // face da frente de B, então o tracejado vai de z 0 a 800 (é o que a geometria pede, não um erro).
    let v = gerar(&duas_caixas(), &frente_sem_corte(), true);
    let ocultas = verticais_em(&linhas(&v, CAMADA_OCULTA), 250.0);
    assert!(
        !ocultas.is_empty(),
        "o trecho tapado deveria aparecer com beyond"
    );
    let zmin = ocultas.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
    let zmax = ocultas
        .iter()
        .map(|s| s.1)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        zmin.abs() <= TOL,
        "trecho tapado começa em {zmin}, esperado 0"
    );
    assert!(
        (zmax - 800.0).abs() <= TOL,
        "trecho tapado termina em {zmax}, esperado 800"
    );
    assert!(
        ocultas
            .iter()
            .any(|s| s.0.abs() <= TOL && s.1 >= 700.0 - TOL),
        "o trecho tapado da aresta da frente (z 0 a 700) deveria estar inteiro: {ocultas:?}"
    );

    let camada = v
        .vista
        .documento
        .camadas
        .iter()
        .find(|c| c.nome == CAMADA_OCULTA)
        .expect("a camada CORTE-OCULTA existe");
    assert_eq!(camada.tipo_linha, "DASHED");

    // Sem `beyond`, a camada existe, mas nenhum trecho tapado sai.
    let sem = gerar(&duas_caixas(), &frente_sem_corte(), false);
    assert!(linhas(&sem, CAMADA_OCULTA).is_empty());
}

/// Cozinha típica: 100 peças de balcão (5 fileiras de 20 módulos de 600 mm, 900 mm de altura) e 100 aéreos
/// (5 fileiras de 20, de z 1500 a 2200, 330 mm de profundidade). Visão de frente, com ocultas, em 1:50.
/// Roda em release: `cargo test --release -p vista_corte -- --ignored --nocapture`.
#[test]
#[ignore = "desempenho: rodar em release (cargo test --release -p vista_corte -- --ignored --nocapture)"]
fn cozinha_tipica_1_50_abaixo_de_2_segundos() {
    let mut cena = Vec::new();
    for r in 0..5 {
        for c in 0..20 {
            let (x, y) = (c as f64 * 600.0, r as f64 * 600.0);
            cena.push(caixa(x, x + 560.0, y, y + 560.0, 0.0, 900.0));
            cena.push(caixa(x, x + 560.0, y, y + 330.0, 1500.0, 2200.0));
        }
    }
    let opcoes = OpcoesCorte {
        beyond: true,
        ..OpcoesCorte::default()
    };
    let inicio = Instant::now();
    let v = gerar_vista_corte(&cena, &frente_sem_corte(), &opcoes).expect("a cozinha deveria sair");
    let segundos = inicio.elapsed().as_secs_f64();
    let linhas_total: usize = [CAMADA_VISTA, CAMADA_OCULTA, CAMADA_CORTADO]
        .iter()
        .map(|c| linhas(&v, c).len())
        .sum();
    eprintln!("cozinha 200 peças, 1:50, com ocultas: {segundos:.3} s, {linhas_total} linhas");
    assert!(
        segundos < 2.0,
        "levou {segundos:.3} s (limite 2 s em release)"
    );
}
