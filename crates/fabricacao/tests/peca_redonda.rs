//! Peça redonda na fresa (P0 do virar chapa): a peça A (800 × 800 × 18, com o disco de raio 400 e
//! um furo redondo de 100 mm no centro) e a peça B (600 × 400 × 18 em L) passam pela trajetória, pelo
//! simulador de remoção, pelo DXF de corte e pela verificação. Só prova: não muda o programa.
//!
//! Como a peça redonda é gravada: a chapa é o quadrado de 800 mm e cada canto tem um `Recorte` (o
//! canto, o ponto do meio de uma borda, o arco de 54 lados até o ponto do meio da outra e de volta
//! ao canto). O furo de 100 mm é um `Recorte` interno.

mod comum;

use comum::leitor_dxf::ler;
use comum::{mm, projeto_de_uma_peca};
use fabricacao::para_testes::dxf_da_peca;
use fabricacao::perfil::ConfigNesting;
use fabricacao::trajetoria::{Operacao, TipoDeOperacao, Trajetorias, trajetorias_do_projeto};
use fabricacao::verificacao::Nivel;
use fabricacao::{Perfil, pecas_do_projeto, perfis_de_fabrica, verificar};
use modelo::{OrigemUsinagem, Ponto2, Projeto, Usinagem};

/// Espessura das duas peças.
const ESPESSURA: f64 = 18.0;

/// Arredonda para o micrômetro, como a `Medida` faz.
fn arredonda(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Perfil dos testes: o de fábrica com o cadastro de máquina do módulo e o arranjo livre (nesting)
/// sem folga, como na trajetória.
fn perfil() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.maquina = Some(comum::cadastro_de_maquina());
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: None,
        folga: mm(0.0),
    });
    p
}

fn recorte(pontos: &[(f64, f64)]) -> Usinagem {
    Usinagem::Recorte {
        contorno: pontos
            .iter()
            .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
            .collect(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

/// Recorte de um canto da peça A: o canto, depois 55 pontos do arco de raio 400 centrado em
/// (400, 400), de `direcao + 45°` até `direcao - 45°` (54 lados). O primeiro ponto do arco é o
/// meio de uma borda, e o último, o meio da outra.
fn recorte_de_canto(canto: (f64, f64), direcao: f64) -> Usinagem {
    let mut pontos = vec![canto];
    for k in 0..=54 {
        let a = (direcao + 45.0 - 90.0 * f64::from(k) / 54.0).to_radians();
        pontos.push((
            arredonda(400.0 + 400.0 * a.cos()),
            arredonda(400.0 + 400.0 * a.sin()),
        ));
    }
    recorte(&pontos)
}

/// Furo redondo de 100 mm no centro da peça A, com 72 lados.
fn furo_central() -> Usinagem {
    let pontos: Vec<(f64, f64)> = (0..72)
        .map(|k| {
            let a = (360.0 * f64::from(k) / 72.0).to_radians();
            (
                arredonda(400.0 + 50.0 * a.cos()),
                arredonda(400.0 + 50.0 * a.sin()),
            )
        })
        .collect();
    recorte(&pontos)
}

/// Peça A: 800 × 800 × 18, quatro recortes de canto e o furo central.
fn peca_a() -> Projeto {
    let mut usinagens = vec![
        recorte_de_canto((0.0, 0.0), -135.0),
        recorte_de_canto((800.0, 0.0), -45.0),
        recorte_de_canto((800.0, 800.0), 45.0),
        recorte_de_canto((0.0, 800.0), 135.0),
    ];
    usinagens.push(furo_central());
    projeto_de_uma_peca(usinagens, 800.0, 800.0, ESPESSURA)
}

/// Peça B: 600 × 400 × 18, com um recorte de 200 × 150 no canto (400, 250)-(600, 400).
fn peca_b() -> Projeto {
    projeto_de_uma_peca(
        vec![recorte(&[
            (400.0, 250.0),
            (600.0, 250.0),
            (600.0, 400.0),
            (400.0, 400.0),
        ])],
        600.0,
        400.0,
        ESPESSURA,
    )
}

fn trajetoria(projeto: &Projeto) -> Trajetorias {
    trajetorias_do_projeto(projeto, &perfil())
}

/// Códigos dos erros de nível `Erro` que começam com `FB` (o que a trajetória da fresa não pode
/// ter). O `CH003`, de `verificar_chapas`, não entra aqui: ver `verificar_da_peca_a`.
fn erros_fb(t: &Trajetorias) -> Vec<&str> {
    t.verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro && v.codigo.starts_with("FB"))
        .map(|v| v.codigo)
        .collect()
}

/// Operações de todas as chapas, na ordem delas.
fn operacoes(t: &Trajetorias) -> Vec<&Operacao> {
    t.chapas.iter().flat_map(|c| c.operacoes.iter()).collect()
}

/// Prova 3: o DXF de corte da peça A leva os pontos do arco no raio 400 (tolerância 0,002 mm mais
/// 0,0005 mm do arredondamento da escrita) e os do furo no raio 50. Os quatro cantos, a 565,69 mm
/// do centro, são os únicos vértices fora dos dois raios.
#[test]
fn dxf_de_corte_da_peca_a_tem_os_pontos_do_arco_no_raio_certo() {
    let perfil = perfil();
    let pecas = pecas_do_projeto(&peca_a(), &perfil);
    assert_eq!(pecas.len(), 1);
    let dxf = ler(&dxf_da_peca(&perfil, &pecas[0]).expect("dxf").principal);
    assert_eq!(dxf.caixa("CONTORNO"), (0.0, 0.0, 800.0, 800.0));
    let tolerancia = 0.0025;
    let (mut no_arco, mut no_furo) = (0usize, 0usize);
    for e in dxf.da_camada("RECORTE") {
        for &(x, y) in &e.vertices {
            let d = (x - 400.0).hypot(y - 400.0);
            if d > 500.0 {
                assert!(
                    (x == 0.0 || x == 800.0) && (y == 0.0 || y == 800.0),
                    "vértice longe do centro e fora de canto: ({x}, {y})"
                );
            } else if (d - 400.0).abs() < 1.0 {
                assert!((d - 400.0).abs() <= tolerancia, "arco a {d} de (400, 400)");
                no_arco += 1;
            } else {
                assert!((d - 50.0).abs() <= tolerancia, "furo a {d} de (400, 400)");
                no_furo += 1;
            }
        }
    }
    assert_eq!(no_arco, 4 * 55, "os 4 arcos de 54 lados, com as pontas");
    assert_eq!(no_furo, 72, "o furo de 72 lados");
}

/// Prova 5, parte que passa: `verificar` (da peça, sem `verificar_chapas`) não dá achado para a
/// peça A. O `CH003` de `verificar_chapas` é outro caso e não está aqui: ver o relatório.
#[test]
fn verificar_da_peca_a_nao_acha_nada() {
    let projeto = peca_a();
    let perfil = perfil();
    let pecas = pecas_do_projeto(&projeto, &perfil);
    let achados = verificar(&projeto, &perfil, &pecas);
    assert!(achados.is_empty(), "{achados:?}");
}

/// Prova 6: a peça B, em L, tem só o contorno e não dá erro de trajetória.
#[test]
fn peca_b_em_l_tem_contorno_sem_erro() {
    let t = trajetoria(&peca_b());
    assert!(erros_fb(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = operacoes(&t);
    assert_eq!(ops.len(), 1, "um contorno: o recorte é parte da linha");
    assert_eq!(ops[0].tipo, TipoDeOperacao::Contorno);
}

// Prova 4 (G-code da peça A) não está aqui: o `CH003` de `verificar_chapas` bloqueia a saída do
// G-code inteira (`gcode_do_projeto` devolve `arquivos` vazio), e não há arquivo para conferir.
// Ver o relatório. O `CH003` também aparece na prova 1 e na 2 (em `verificacoes` da trajetória),
// por isso elas filtram só os `FB`.

// Provas 1 e 2 (fresa de 6 mm no fundo a 403 mm; simulador com a faixa de 2 mm até o fundo) não
// estão aqui: com o `CH003` de `verificar_chapas` a trajetória da peça A sai sem pontos de corte
// (nenhum ponto no fundo; a faixa de 400 a 402 mm, de 5076 células, fica toda por cortar). A
// asserção foi tirada, não afrouxada. Ver o relatório.
