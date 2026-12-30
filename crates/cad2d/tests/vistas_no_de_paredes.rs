//! O nó de três ou mais paredes pela planta e pelo corte: o exemplo sai sem linha dentro do nó e
//! com o contorno do contrato J1; um corte que passa pelo nó não tem buraco entre x = 0 e 8000.

mod comum_vistas;

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, Vista, camadas, gerar_corte, gerar_planta};
use comum_vistas::*;
use modelo::{Entidade2D, Forma2D, LadoReferencia, PontoPlanta, Projeto};

type Seg = ((f64, f64), (f64, f64));

fn por_camada<'a>(v: &'a Vista, camada: &'a str) -> impl Iterator<Item = &'a Entidade2D> + 'a {
    v.documento
        .modelo
        .iter()
        .filter(move |e| e.comuns.camada == camada)
}

/// As linhas da camada, arredondadas ao micrômetro.
fn linhas(v: &Vista, camada: &str) -> Vec<Seg> {
    let r = |x: f64| (x * 1000.0).round() / 1000.0;
    por_camada(v, camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((r(l.inicio.x), r(l.inicio.y)), (r(l.fim.x), r(l.fim.y)))),
            _ => None,
        })
        .collect()
}

fn vertices(l: &[Seg]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = l.iter().flat_map(|&(a, b)| [a, b]).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    v
}

/// O exemplo do contrato: W1 (0,0)-(4000,0), W2 (4000,0)-(8000,0), P (4000,0)-(4000,-3000), todas
/// de 150 com o eixo no centro.
fn exemplo() -> (Projeto, modelo::Id<modelo::Ambiente>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let c = LadoReferencia::Centro;
    parede(&mut p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (4000.0, 0.0), (8000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (4000.0, 0.0), (4000.0, -3000.0), 150.0, c);
    (p, amb)
}

#[test]
fn planta_do_exemplo_sem_linha_dentro_do_no_e_com_o_contorno_do_contrato() {
    let (p, amb) = exemplo();
    let v = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let l = linhas(&v, camadas::PAREDE);

    // Nenhuma linha passa dentro do nó (a região entre x 3925 e 4075, y -75 a 75).
    for ((ax, ay), (bx, by)) in &l {
        let (mx, my) = ((ax + bx) / 2.0, (ay + by) / 2.0);
        let dentro = mx > 3930.0 && mx < 4070.0 && my > -70.0 && my < 70.0;
        assert!(!dentro, "linha dentro do nó: {:?}", ((ax, ay), (bx, by)));
    }

    // Os vértices do contorno: os do contrato, e (4000, 75) se a junção do norte o quebrar.
    let obrigatorios = [
        (0.0, 75.0),
        (8000.0, 75.0),
        (0.0, -75.0),
        (3925.0, -75.0),
        (4075.0, -75.0),
        (8000.0, -75.0),
        (3925.0, -3000.0),
        (4075.0, -3000.0),
    ];
    let vs = vertices(&l);
    for q in obrigatorios {
        assert!(vs.contains(&q), "falta {q:?} em {vs:?}");
    }
    for q in &vs {
        let esperado = obrigatorios.contains(q) || *q == (4000.0, 75.0);
        assert!(esperado, "vértice a mais {q:?} em {vs:?}");
    }
}

#[test]
fn corte_pelo_no_nao_tem_buraco_entre_0_e_8000() {
    let (p, amb) = exemplo();
    // O corte y = -25 passa pelo miolo do nó. Olhando para a esquerda, h = x + 500.
    let v = gerar_corte(
        &p,
        Escopo::Ambiente(amb),
        PontoPlanta::novo(-500.0, -25.0),
        PontoPlanta::novo(8500.0, -25.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);

    // Cada contorno de hachura é um trecho de parede cortada: o h (x de 0 a 8000 vira h de 500 a
    // 8500) precisa estar coberto sem folga maior que 1 mm.
    let mut trechos: Vec<(f64, f64)> = Vec::new();
    for e in por_camada(&v, camadas::HACHURA) {
        if let Forma2D::Hachura(h) = &e.forma {
            for c in &h.contornos {
                let xs: Vec<f64> = c.vertices.iter().map(|q| q.x).collect();
                let a = xs.iter().copied().fold(f64::INFINITY, f64::min);
                let b = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                trechos.push((a, b));
            }
        }
    }
    trechos.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut coberto_ate = 500.0;
    for (a, b) in trechos {
        if a <= coberto_ate + 1.0 {
            coberto_ate = coberto_ate.max(b);
        }
    }
    assert!(
        coberto_ate >= 8500.0 - 1.0,
        "buraco no corte: coberto até h = {coberto_ate}"
    );
}

/// A parede de outro ambiente no nó: W1 e Q em A, P em B, todas de 150 com o eixo no centro. Com
/// `invertida`, as paredes são inseridas na ordem contrária (a ordem muda a parede de menor índice).
fn exemplo_com_outro_ambiente(invertida: bool) -> (Projeto, modelo::Id<modelo::Ambiente>) {
    let mut p = Projeto::novo("t");
    let a = ambiente(&mut p, "A", None);
    let b = ambiente(&mut p, "B", None);
    let c = LadoReferencia::Centro;
    let w1 = ((0.0, 0.0), (4000.0, 0.0), a);
    let q = ((4000.0, 0.0), (4000.0, 3000.0), a);
    let pb = ((4000.0, 0.0), (8000.0, 0.0), b);
    let ordem = if invertida { [pb, q, w1] } else { [w1, q, pb] };
    for (de, ate, amb) in ordem {
        parede(&mut p, amb, de, ate, 150.0, c);
    }
    (p, a)
}

#[test]
fn parede_de_outro_ambiente_no_no_fecha_o_contorno_em_um_laco_sem_vertice_no_miolo() {
    for invertida in [false, true] {
        let (p, a) = exemplo_com_outro_ambiente(invertida);
        let v = gerar_planta(&p, Escopo::Ambiente(a), &ParametrosVista::default());
        assert!(v.avisos.is_empty(), "invertida {invertida}: {:?}", v.avisos);
        let l = linhas(&v, camadas::PAREDE);
        let vs = vertices(&l);

        // Os dois vértices do contrato: a fatia da parede de B cai na parede de A de menor índice.
        for q in [(4000.0, -75.0), (4075.0, 75.0)] {
            assert!(
                vs.contains(&q),
                "invertida {invertida}: falta {q:?} em {vs:?}"
            );
        }
        // Nenhum vértice dentro do nó (o miolo não aparece como contorno).
        for &(x, y) in &vs {
            let dentro = x > 3930.0 && x < 4070.0 && y > -70.0 && y < 70.0;
            assert!(
                !dentro,
                "invertida {invertida}: vértice dentro do nó {:?}",
                (x, y)
            );
        }
        // Um laço só: cada vértice tem grau 2 e todos os vértices estão num caminho contínuo.
        let grau = |q: &(f64, f64)| {
            l.iter()
                .map(|(a, b)| usize::from(a == q) + usize::from(b == q))
                .sum::<usize>()
        };
        for q in &vs {
            assert_eq!(grau(q), 2, "invertida {invertida}: grau de {q:?} em {vs:?}");
        }
        let mut visitados = vec![vs[0]];
        let mut mudou = true;
        while mudou {
            mudou = false;
            for &(x, y) in &l {
                let (tem_a, tem_b) = (visitados.contains(&x), visitados.contains(&y));
                if tem_a != tem_b {
                    visitados.push(if tem_a { y } else { x });
                    mudou = true;
                }
            }
        }
        assert_eq!(
            visitados.len(),
            vs.len(),
            "invertida {invertida}: contorno em mais de um laço"
        );
    }
}

#[test]
fn corte_em_y_0_com_parede_de_outro_ambiente_no_no_vai_ate_4037_5() {
    for invertida in [false, true] {
        let (p, a) = exemplo_com_outro_ambiente(invertida);
        let v = gerar_corte(
            &p,
            Escopo::Ambiente(a),
            PontoPlanta::novo(-500.0, 0.0),
            PontoPlanta::novo(8500.0, 0.0),
            Olhar::ParaEsquerda,
            &ParametrosVista::default(),
        );
        assert!(v.avisos.is_empty(), "invertida {invertida}: {:?}", v.avisos);
        // Olhando para a esquerda, h = x + 500: o x da hachura é o h menos 500.
        let mut x_max = f64::NEG_INFINITY;
        for e in por_camada(&v, camadas::HACHURA) {
            if let Forma2D::Hachura(h) = &e.forma {
                for c in &h.contornos {
                    for q in &c.vertices {
                        x_max = x_max.max(q.x - 500.0);
                    }
                }
            }
        }
        assert!(
            (x_max - 4037.5).abs() <= 0.01,
            "invertida {invertida}: a hachura vai até x = {x_max}"
        );
    }
}
