//! Peça redonda na marcenaria (T2, sentada B): o disco de 800 × 18 feito de quatro recortes de canto
//! de 54 lados cada, com a forma verdadeira nas vistas externas e na ficha. Cada número vem de uma
//! conta feita à mão no teste.

mod comum_vistas;

use cad2d::vistas::{CodigoDeAviso, ParametrosVista, Vista, camadas, gerar_detalhe_de_marcenaria};
use comum_vistas::*;
use modelo::{
    Chapa, ConteudoDaMarcenaria, Forma2D, Id, Material, Movel, OrigemUsinagem, Papel, Ponto2,
    Projeto, Transformacao, Usinagem,
};

/// Tolerância para comparar coordenadas do desenho (mm).
const TOL: f64 = 1e-6;

const IDENT: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Um segmento do desenho, em mm.
type Seg = ((f64, f64), (f64, f64));

fn p2(x: f64, y: f64) -> Ponto2 {
    Ponto2::novo(mm(x), mm(y))
}

/// O ponto do disco (centro (400, 400), raio 400) no ângulo `graus`.
fn ponto_do_disco(graus: f64) -> (f64, f64) {
    let t = graus.to_radians();
    (400.0 + 400.0 * t.cos(), 400.0 + 400.0 * t.sin())
}

/// Os quatro recortes de canto da chapa de 800 × 800: cada um é o canto, o ponto em que o arco
/// encosta numa borda, os 54 passos do arco de 90 graus e o ponto em que encosta na outra borda.
fn recortes_do_disco() -> Vec<Usinagem> {
    [
        (0.0, 0.0, 225.0),
        (800.0, 0.0, 315.0),
        (800.0, 800.0, 45.0),
        (0.0, 800.0, 135.0),
    ]
    .iter()
    .map(|&(cx, cy, meio)| {
        let mut pontos = vec![p2(cx, cy)];
        for passo in 0..=54 {
            let graus = meio - 45.0 + 90.0 * f64::from(passo) / 54.0;
            let (x, y) = ponto_do_disco(graus);
            pontos.push(p2(x, y));
        }
        Usinagem::Recorte {
            contorno: pontos,
            origem: OrigemUsinagem::Manual,
            fita: None,
        }
    })
    .collect()
}

/// Um móvel só com a chapa do disco: 800 × 800 de chapa deitada na origem, 18 de espessura.
fn movel_com_disco(p: &mut Projeto) -> (Id<Movel>, Id<Chapa>) {
    let amb = ambiente(p, "A", None);
    let mat = material(p);
    let m = inserir(
        p,
        Movel {
            ambiente: amb,
            nome: "Disco".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            proximo_numero_peca: 1,
            bancada: None,
        },
    );
    let mut base = chapa(m, mat, Papel::Base, 800.0, 800.0, rot(IDENT, [0.0; 3]));
    base.usinagens = recortes_do_disco();
    let id = inserir(p, base);
    (m, id)
}

fn externa(p: &Projeto, m: Id<Movel>) -> Vista {
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::Externa,
        &ParametrosVista::default(),
    )
}

/// Os segmentos de uma camada: linhas e os lados das polilinhas.
fn segmentos(v: &Vista, camada: &str) -> Vec<Seg> {
    let mut saida = Vec::new();
    for e in &v.documento.modelo {
        if e.comuns.camada != camada {
            continue;
        }
        match &e.forma {
            Forma2D::Linha(l) => saida.push(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            Forma2D::Polilinha(pl) => {
                let pts: Vec<(f64, f64)> = pl.vertices.iter().map(|v| (v.x, v.y)).collect();
                for w in pts.windows(2) {
                    saida.push((w[0], w[1]));
                }
                if pl.fechada && pts.len() >= 2 {
                    saida.push((pts[pts.len() - 1], pts[0]));
                }
            }
            _ => {}
        }
    }
    saida
}

/// Quantas polilinhas fechadas da camada têm pelo menos `minimo` vértices.
fn polilinhas_fechadas_com_ao_menos(v: &Vista, camada: &str, minimo: usize) -> usize {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter(|e| match &e.forma {
            Forma2D::Polilinha(pl) => pl.fechada && pl.vertices.len() >= minimo,
            _ => false,
        })
        .count()
}

/// A superior do quadro externo: a chapa vista de cima, com a profundidade do móvel (800) e a
/// folga de 12 mm vezes a escala. A coordenada y da chapa é a do desenho mais essa folga mais 800.
fn de_cima_para_chapa(p: (f64, f64)) -> (f64, f64) {
    let folga = 12.0 * ParametrosVista::default().escala_valida();
    (p.0, p.1 + folga + 800.0)
}

#[test]
fn disco_deitado_mostra_de_cima_so_o_contorno_a_400_mm() {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco(&mut p);
    let v = externa(&p, m);
    // A superior são os segmentos com as duas pontas abaixo do eixo do quadro (v < 0).
    let superior: Vec<Seg> = segmentos(&v, camadas::CHAPA)
        .into_iter()
        .filter(|(a, b)| a.1 < 0.0 && b.1 < 0.0)
        .collect();
    // Quatro arcos de 54 passos: 216 lados, sem linha de junção nem o quadrado da chapa inteira.
    assert_eq!(superior.len(), 216, "{superior:?}");
    for (a, b) in &superior {
        for ponto in [a, b] {
            let (x, y) = de_cima_para_chapa(*ponto);
            let raio = ((x - 400.0).powi(2) + (y - 400.0).powi(2)).sqrt();
            assert!(
                (raio - 400.0).abs() <= 0.002,
                "ponto {ponto:?} a {raio} do centro, fora do disco"
            );
        }
    }
}

#[test]
fn disco_deitado_de_frente_e_um_retangulo_800_por_18_sem_linhas_dentro() {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco(&mut p);
    let v = externa(&p, m);
    // A frontal é o quadro com as pontas em x de 0 a 800 e em y de 0 a 18.
    let dentro =
        |(x, y): (f64, f64)| (-TOL..=800.0 + TOL).contains(&x) && (-TOL..=18.0 + TOL).contains(&y);
    let frontal: Vec<Seg> = segmentos(&v, camadas::CHAPA)
        .into_iter()
        .filter(|(a, b)| dentro(*a) && dentro(*b))
        .collect();
    // Só o retângulo: duas arestas verticais (x = 0 e x = 800) e as de cima e de baixo, sem
    // nenhuma linha vertical dentro do retângulo.
    assert_eq!(frontal.len(), 4, "{frontal:?}");
    let verticais = frontal
        .iter()
        .filter(|(a, b)| (a.0 - b.0).abs() <= TOL)
        .count();
    assert_eq!(verticais, 2, "{frontal:?}");
}

#[test]
fn disco_na_ficha_sai_completo_e_sem_aviso_de_recorte() {
    let mut p = Projeto::novo("t");
    // A ficha só sai numerada e com material quando a chapa vem do `movel_em` (como nos outros
    // testes de ficha): a base dele é de 800 × 800, e nela vai o disco.
    let amb = ambiente(&mut p, "A", None);
    let m = movel_em(&mut p, amb, "Disco", 0.0, 0.0, (800.0, 800.0, 800.0));
    let base = p
        .chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == Papel::Base)
        .map(|(id, _)| id)
        .expect("chapa da base");
    p.transacao("disco", |tx| {
        tx.alterar(base, |ch: &mut Chapa| ch.usinagens = recortes_do_disco())
    })
    .expect("usinagens do disco");
    let v = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::FichaDePeca { chapa: base },
        &ParametrosVista::default(),
    );
    // O contorno sai completo: sem o aviso de limite de cálculo, sem peça não desenhada.
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::LimiteDeTrabalho
                && a.codigo != CodigoDeAviso::PecaNaoDesenhada),
        "{:?}",
        v.avisos
    );
    // O recorte não sai como polilinha de 56 pontos (o disco é desenhado pela união, não pelo
    // recorte que a união ignoraria).
    assert_eq!(polilinhas_fechadas_com_ao_menos(&v, camadas::CHAPA, 50), 0);
    // O contorno da união sai na camada do móvel (`ficha.rs`, `fundo.contorno`): os 216 lados do
    // disco, uma vez. A oposta não repete o contorno da união (só o recorte que a união ignora).
    let lados = segmentos(&v, camadas::MOVEL).len();
    assert_eq!(lados, 216, "contorno do disco com {lados} lados");
}

/// Um furo redondo de `raio` mm no centro (400, 400), com `lados` lados: um recorte interno.
fn furo_redondo(raio: f64, lados: u32) -> Usinagem {
    let pontos = (0..lados)
        .map(|k| {
            let t = f64::from(k) * std::f64::consts::TAU / f64::from(lados);
            p2(400.0 + raio * t.cos(), 400.0 + raio * t.sin())
        })
        .collect();
    Usinagem::Recorte {
        contorno: pontos,
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

/// O disco de [`movel_com_disco`] com um furo de 100 mm de diâmetro (72 lados) no centro.
fn movel_com_disco_furado(p: &mut Projeto) -> (Id<Movel>, Id<Chapa>) {
    let (m, id) = movel_com_disco(p);
    p.transacao("furo do disco", |tx| {
        tx.alterar(id, |ch: &mut Chapa| {
            ch.usinagens.push(furo_redondo(50.0, 72))
        })
    })
    .expect("furo do disco");
    (m, id)
}

#[test]
fn disco_com_furo_de_cima_tem_216_do_disco_mais_72_do_furo() {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco_furado(&mut p);
    let v = externa(&p, m);
    let superior: Vec<Seg> = segmentos(&v, camadas::CHAPA)
        .into_iter()
        .filter(|(a, b)| a.1 < 0.0 && b.1 < 0.0)
        .collect();
    // 216 lados do disco e 72 do furo; nenhum vão de 1 µm na reta de cada lado.
    assert_eq!(superior.len(), 288, "{superior:?}");
    for (a, b) in &superior {
        for ponto in [a, b] {
            let (x, y) = de_cima_para_chapa(*ponto);
            let raio = ((x - 400.0).powi(2) + (y - 400.0).powi(2)).sqrt();
            assert!(
                (raio - 400.0).abs() <= 0.002 || (raio - 50.0).abs() <= 0.002,
                "ponto {ponto:?} a {raio} do centro, fora do disco e do furo"
            );
        }
    }
}

#[test]
fn disco_com_furo_de_frente_e_um_retangulo_800_por_18() {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco_furado(&mut p);
    let v = externa(&p, m);
    let dentro =
        |(x, y): (f64, f64)| (-TOL..=800.0 + TOL).contains(&x) && (-TOL..=18.0 + TOL).contains(&y);
    let frontal: Vec<Seg> = segmentos(&v, camadas::CHAPA)
        .into_iter()
        .filter(|(a, b)| dentro(*a) && dentro(*b))
        .collect();
    assert_eq!(frontal.len(), 4, "{frontal:?}");
}

#[test]
fn disco_com_furo_na_ficha_sai_com_288_lados_completo_e_sem_aviso() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_em(&mut p, amb, "Disco", 0.0, 0.0, (800.0, 800.0, 800.0));
    let base = p
        .chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == Papel::Base)
        .map(|(id, _)| id)
        .expect("chapa da base");
    let mut usinagens = recortes_do_disco();
    usinagens.push(furo_redondo(50.0, 72));
    p.transacao("disco com furo", |tx| {
        tx.alterar(base, |ch: &mut Chapa| ch.usinagens = usinagens)
    })
    .expect("usinagens do disco com furo");
    let v = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::FichaDePeca { chapa: base },
        &ParametrosVista::default(),
    );
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::LimiteDeTrabalho
                && a.codigo != CodigoDeAviso::PecaNaoDesenhada),
        "{:?}",
        v.avisos
    );
    // 216 do disco mais 72 do furo, uma vez cada.
    let lados = segmentos(&v, camadas::MOVEL).len();
    assert_eq!(lados, 288, "contorno do disco com furo com {lados} lados");
}

#[test]
fn losango_no_meio_da_chapa_tem_8_segmentos_de_cima() {
    let mut p = Projeto::novo("t");
    let (m, id) = movel_com_disco(&mut p);
    // Losango de diagonais 200 mm, no centro (400, 400): um furo com 4 lados.
    let losango = Usinagem::Recorte {
        contorno: vec![
            p2(400.0, 300.0),
            p2(500.0, 400.0),
            p2(400.0, 500.0),
            p2(300.0, 400.0),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    };
    p.transacao("losango", |tx| {
        tx.alterar(id, |ch: &mut Chapa| ch.usinagens = vec![losango])
    })
    .expect("losango");
    let v = externa(&p, m);
    let superior: Vec<Seg> = segmentos(&v, camadas::CHAPA)
        .into_iter()
        .filter(|(a, b)| a.1 < 0.0 && b.1 < 0.0)
        .collect();
    // As 4 bordas da chapa quadrada e os 4 lados do losango.
    assert_eq!(superior.len(), 8, "{superior:?}");
}

/// Recorte côncavo de 6 pontos no canto (800, 800): tira um L de 400 mm. A chapa que sobra tem 8
/// lados vistos de cima (o degrau do L entra como 3 lados).
fn recorte_em_l() -> Usinagem {
    Usinagem::Recorte {
        contorno: vec![
            p2(800.0, 800.0),
            p2(800.0, 400.0),
            p2(600.0, 400.0),
            p2(600.0, 600.0),
            p2(400.0, 600.0),
            p2(400.0, 800.0),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

/// As vistas de cima do quadro externo, em coordenadas da chapa (o eixo da vista tirado).
fn superior_em_chapa(v: &Vista) -> Vec<Seg> {
    segmentos(v, camadas::CHAPA)
        .into_iter()
        .filter(|(a, b)| a.1 < 0.0 && b.1 < 0.0)
        .map(|(a, b)| (de_cima_para_chapa(a), de_cima_para_chapa(b)))
        .collect()
}

/// Uma chapa quadrada de `lado` mm, com canto em (`x0`, `x0`) e altura `z` (atrás do disco se `z` < 0).
fn inserir_quadrada(p: &mut Projeto, m: Id<Movel>, x0: f64, lado: f64, z: f64) {
    let mat = material(p);
    inserir(
        p,
        chapa(m, mat, Papel::Base, lado, lado, rot(IDENT, [x0, x0, z])),
    );
}

#[test]
fn chapa_em_l_por_recorte_concavo_de_6_pontos_tem_8_lados_de_cima_e_4_de_frente() {
    let mut p = Projeto::novo("t");
    let (m, id) = movel_com_disco(&mut p);
    p.transacao("L", |tx| {
        tx.alterar(id, |ch: &mut Chapa| ch.usinagens = vec![recorte_em_l()])
    })
    .expect("recorte em L");
    let v = externa(&p, m);
    // Vista de cima: as 8 arestas do contorno do L (a de baixo, a da direita em duas partes, o
    // degrau em 3 lados e as duas do fundo e da esquerda).
    assert_eq!(superior_em_chapa(&v).len(), 8);
    let frontal: Vec<Seg> = segmentos(&v, camadas::CHAPA)
        .into_iter()
        .filter(|(a, b)| {
            [a, b]
                .iter()
                .all(|q| (-TOL..=800.0 + TOL).contains(&q.0) && (-TOL..=18.0 + TOL).contains(&q.1))
        })
        .collect();
    // De frente é o retângulo 800 × 18: 4 lados.
    assert_eq!(frontal.len(), 4, "{frontal:?}");
}

#[test]
fn disco_em_pe_com_furo_tem_288_de_frente_e_4_de_lado() {
    let mut p = Projeto::novo("t");
    let (m, id) = movel_com_disco_furado(&mut p);
    // Girado 90 graus em torno do X: o disco fica no plano XZ (altura em z, espessura em -y).
    let em_pe = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
    p.transacao("disco em pé", |tx| {
        tx.alterar(id, |ch: &mut Chapa| ch.posicao = rot(em_pe, [0.0; 3]))
    })
    .expect("disco em pé");
    let v = externa(&p, m);
    let todos = segmentos(&v, camadas::CHAPA);
    // Quadro de frente (x de 0 a 800, z de 0 a 800): o contorno do disco com o furo.
    let frente = todos
        .iter()
        .filter(|(a, b)| {
            [a, b]
                .iter()
                .all(|q| (-TOL..=800.0 + TOL).contains(&q.0) && (-TOL..=800.0 + TOL).contains(&q.1))
        })
        .count();
    assert_eq!(frente, 288);
    // Os três quadros somam 296: 288 de frente, 4 de cima (abaixo do eixo) e 4 de lado.
    assert_eq!(todos.len(), 296, "{todos:?}");
    let de_cima = todos.iter().filter(|(a, b)| a.1 < 0.0 && b.1 < 0.0).count();
    assert_eq!(de_cima, 4);
}

#[test]
fn peca_de_600_atras_do_disco_com_furo_so_aparece_nos_cantos() {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco_furado(&mut p);
    // 600 × 600 de x e y de 100 a 700, 40 mm atrás (z = -40): o disco tapa o meio das bordas.
    inserir_quadrada(&mut p, m, 100.0, 600.0, -40.0);
    let v = externa(&p, m);
    let superior = superior_em_chapa(&v);
    let na_borda = |c: f64| (c - 100.0).abs() <= TOL || (c - 700.0).abs() <= TOL;
    let do_quadrado: Vec<Seg> = superior
        .iter()
        .copied()
        .filter(|(a, b)| [a, b].iter().all(|q| na_borda(q.0) || na_borda(q.1)))
        .collect();
    // Só as 8 pontas de borda que passam fora do disco: 2 em cada um dos 4 lados.
    assert_eq!(do_quadrado.len(), 8, "{do_quadrado:?}");
    for (a, b) in &do_quadrado {
        let meio = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let r = ((meio.0 - 400.0).powi(2) + (meio.1 - 400.0).powi(2)).sqrt();
        assert!(
            r >= 400.0 - 0.002,
            "trecho visível dentro do disco: {meio:?} a {r}"
        );
    }
    let tem_ponto = |alvo: (f64, f64)| {
        do_quadrado.iter().any(|(a, b)| {
            [a, b]
                .iter()
                .any(|q| (q.0 - alvo.0).abs() <= 0.002 && (q.1 - alvo.1).abs() <= 0.002)
        })
    };
    for canto in [
        (100.0, 100.0),
        (700.0, 100.0),
        (700.0, 700.0),
        (100.0, 700.0),
    ] {
        assert!(tem_ponto(canto), "canto {canto:?} sumiu");
    }
    for meio in [
        (100.0, 400.0),
        (700.0, 400.0),
        (400.0, 100.0),
        (400.0, 700.0),
    ] {
        assert!(!tem_ponto(meio), "meio da borda {meio:?} apareceu");
    }
}

#[test]
fn peca_de_40_embaixo_do_furo_aparece_inteira() {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco_furado(&mut p);
    // 40 × 40 centrada no furo, 40 mm atrás: cabe no furo, então nenhum lado é tapado.
    inserir_quadrada(&mut p, m, 380.0, 40.0, -40.0);
    let v = externa(&p, m);
    let dentro = |q: (f64, f64)| {
        (380.0 - TOL..=420.0 + TOL).contains(&q.0) && (380.0 - TOL..=420.0 + TOL).contains(&q.1)
    };
    let pequeno: Vec<Seg> = superior_em_chapa(&v)
        .into_iter()
        .filter(|(a, b)| dentro(*a) && dentro(*b))
        .collect();
    assert_eq!(pequeno.len(), 4, "{pequeno:?}");
    for (a, b) in &pequeno {
        let comp = (b.0 - a.0).hypot(b.1 - a.1);
        assert!((comp - 40.0).abs() <= 0.002, "lado de {comp} mm");
    }
}

#[test]
fn corte_do_disco_com_furo_pelo_meio_da_duas_secoes_de_4_lados() {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco_furado(&mut p);
    // Plano x = 400, pelo centro do furo: sobram dois retângulos, de y 0 a 350 e de y 450 a 800,
    // ambos com 18 de altura. Cada um tem 2 lados de 350 e 2 de 18.
    let v = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: Some(mm(400.0)),
        },
        &ParametrosVista::default(),
    );
    let secoes = segmentos(&v, camadas::MOVEL);
    assert_eq!(secoes.len(), 8, "{secoes:?}");
    let de = |alvo: f64| {
        secoes
            .iter()
            .filter(|(a, b)| ((b.0 - a.0).hypot(b.1 - a.1) - alvo).abs() <= 0.002)
            .count()
    };
    assert_eq!(de(350.0), 4, "{secoes:?}");
    assert_eq!(de(18.0), 4, "{secoes:?}");
}

/// Um furo redondo de `raio` mm com centro em (`cx`, `cy`) e `lados` lados: um recorte interno.
fn furo_em(cx: f64, cy: f64, raio: f64, lados: u32) -> Usinagem {
    let pontos = (0..lados)
        .map(|k| {
            let t = f64::from(k) * std::f64::consts::TAU / f64::from(lados);
            p2(cx + raio * t.cos(), cy + raio * t.sin())
        })
        .collect();
    Usinagem::Recorte {
        contorno: pontos,
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

/// Um móvel sem peça nenhuma (o `movel_com_disco`, sem a chapa do disco).
fn movel_sem_pecas(p: &mut Projeto) -> Id<Movel> {
    let amb = ambiente(p, "A", None);
    inserir(
        p,
        Movel {
            ambiente: amb,
            nome: "Discos".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            proximo_numero_peca: 1,
            bancada: None,
        },
    )
}

/// Um disco de 800 × 800 com os quatro cantos recortados e um furo de 100 mm, na posição `pos`.
fn disco_furado_em(p: &mut Projeto, m: Id<Movel>, mat: Id<Material>, pos: [f64; 3]) {
    let mut c = chapa(m, mat, Papel::Base, 800.0, 800.0, rot(IDENT, pos));
    c.usinagens = recortes_do_disco();
    c.usinagens.push(furo_redondo(50.0, 72));
    inserir(p, c);
}

/// `n` discos furados lado a lado, 1000 mm um do outro em x (o primeiro é o de `movel_com_disco_furado`).
fn movel_com_discos_lado_a_lado(n: u32) -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco_furado(&mut p);
    let mat = material(&mut p);
    for k in 1..n {
        disco_furado_em(&mut p, m, mat, [1000.0 * f64::from(k), 0.0, 0.0]);
    }
    (p, m)
}

/// `n` discos furados empilhados na mesma posição, 100 mm um acima do outro em z.
fn movel_com_discos_empilhados(n: u32) -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco_furado(&mut p);
    let mat = material(&mut p);
    for k in 1..n {
        disco_furado_em(&mut p, m, mat, [0.0, 0.0, 100.0 * f64::from(k)]);
    }
    (p, m)
}

#[test]
fn dez_discos_com_furo_lado_a_lado_saem_sem_aviso() {
    let (p, m) = movel_com_discos_lado_a_lado(10);
    let inicio = std::time::Instant::now();
    let v = externa(&p, m);
    // O tempo sai no relatório (com `--nocapture`); não é asserção.
    eprintln!(
        "dez discos com furo: vista externa em {:?}",
        inicio.elapsed()
    );
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::LimiteDeTrabalho
                && a.codigo != CodigoDeAviso::PecaNaoDesenhada),
        "{:?}",
        v.avisos
    );
    // Cada disco tem 216 lados do contorno e 72 do furo, todos de cima e sem tapar um ao outro.
    assert_eq!(superior_em_chapa(&v).len(), 10 * 288);
}

#[test]
fn seis_discos_empilhados_na_mesma_posicao_saem_sem_aviso() {
    let (p, m) = movel_com_discos_empilhados(6);
    let inicio = std::time::Instant::now();
    let v = externa(&p, m);
    // O tempo sai no relatório (com `--nocapture`); não é asserção.
    eprintln!(
        "seis discos empilhados: vista externa em {:?}",
        inicio.elapsed()
    );
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::LimiteDeTrabalho
                && a.codigo != CodigoDeAviso::PecaNaoDesenhada),
        "{:?}",
        v.avisos
    );
    // Só o disco de cima aparece: os de baixo têm o mesmo contorno e o mesmo furo, e a fronteira
    // conta como tapada. Pelo furo não se vê nada, porque todos têm o furo no mesmo lugar.
    assert_eq!(superior_em_chapa(&v).len(), 288);
}

#[test]
fn tampo_de_2000_com_cinco_furos_de_60_sobre_quatro_laterais_sai_sem_aviso() {
    let mut p = Projeto::novo("t");
    let m = movel_sem_pecas(&mut p);
    let mat = material(&mut p);
    // Tampo 2000 × 700 com cinco furos de 60 mm de diâmetro (raio 30, 72 lados), de y 350 de centro.
    let mut tampo = chapa(m, mat, Papel::Tampo, 2000.0, 700.0, rot(IDENT, [0.0; 3]));
    tampo.usinagens = [250.0, 600.0, 950.0, 1300.0, 1650.0]
        .iter()
        .map(|&x| furo_em(x, 350.0, 30.0, 72))
        .collect();
    inserir(&mut p, tampo);
    // Quatro laterais de 400 × 700, 40 mm atrás do tampo (z = -40), em x de 0, 500, 1000 e 1500.
    for x0 in [0.0, 500.0, 1000.0, 1500.0] {
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::LateralEsquerda,
                400.0,
                700.0,
                rot(IDENT, [x0, 0.0, -40.0]),
            ),
        );
    }
    let inicio = std::time::Instant::now();
    let v = externa(&p, m);
    // O tempo sai no relatório (com `--nocapture`); não é asserção.
    eprintln!(
        "tampo com cinco furos e quatro laterais: vista externa em {:?}",
        inicio.elapsed()
    );
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::LimiteDeTrabalho
                && a.codigo != CodigoDeAviso::PecaNaoDesenhada),
        "{:?}",
        v.avisos
    );
    assert!(!superior_em_chapa(&v).is_empty());
}

#[test]
fn disco_com_furo_deitado_tem_296_linhas_na_camada_movel() {
    // Conta à mão, vista externa, camada MOVEL. O contorno de cima tem 216 arcos do disco e 72 do
    // furo: 288, nenhum na mesma reta que outro. A vista de frente e a de lado são um retângulo de
    // 800 × 18 cada, com 4 lados. Total: 288 + 4 + 4 = 296. Sem a junção de `contorno_geral`, a
    // camada tinha 584: 220 horizontais (216 pedaços a mais) e 360 de outra direção (72 a mais).
    let mut p = Projeto::novo("t");
    let (m, _) = movel_com_disco_furado(&mut p);
    let v = externa(&p, m);
    let movel = segmentos(&v, camadas::MOVEL);
    assert_eq!(movel.len(), 296, "{movel:?}");
    let horizontais = movel
        .iter()
        .filter(|(a, b)| (a.1 - b.1).abs() < TOL)
        .count();
    let verticais = movel
        .iter()
        .filter(|(a, b)| (a.0 - b.0).abs() < TOL)
        .count();
    assert_eq!(horizontais, 4);
    assert_eq!(verticais, 4);
    assert_eq!(movel.len() - horizontais - verticais, 288);
}
