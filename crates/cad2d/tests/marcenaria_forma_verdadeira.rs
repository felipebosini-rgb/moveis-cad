//! Peça redonda na marcenaria (T2, sentada B): o disco de 800 × 18 feito de quatro recortes de canto
//! de 54 lados cada, com a forma verdadeira nas vistas externas e na ficha. Cada número vem de uma
//! conta feita à mão no teste.

mod comum_vistas;

use cad2d::vistas::{CodigoDeAviso, ParametrosVista, Vista, camadas, gerar_detalhe_de_marcenaria};
use comum_vistas::*;
use modelo::{
    Chapa, ConteudoDaMarcenaria, Forma2D, Id, Movel, OrigemUsinagem, Papel, Ponto2, Projeto,
    Transformacao, Usinagem,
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
