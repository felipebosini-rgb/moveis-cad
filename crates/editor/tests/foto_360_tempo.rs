//! Tempo da foto 360°: uma casa importada de uns 20 mil triângulos, num cômodo de 10 x 10 m, tem
//! de sair em menos de 2 s. Fica num alvo próprio (SOZINHOS) porque mede tempo.

use std::time::Instant;

use editor::foto_360::ponto_de_vista;
use modelo::{Comodo, Erro, Id, Nivel, PontoPlanta, Projecao, Projeto, Transformacao};
use vista3d::CameraVista;
use vista3d::cena::{CenaVista, MalhaMundo, ReferenciaObjeto};

/// Uma casa de 1700 caixas de 100 x 100 x 2700 mm, em um objeto só (como um modelo importado):
/// 850 num anel em volta do cômodo e 850 dentro dele, na faixa de altura, para marcar células.
/// São 20400 triângulos.
fn casa_de_20_mil_triangulos() -> MalhaMundo {
    const TOTAL: usize = 1700;
    const NO_ANEL: usize = 850;
    const LADO: f64 = 10200.0;
    let perimetro = 4.0 * LADO;
    let mut casa = MalhaMundo::default();
    for k in 0..TOTAL {
        let (x, y) = if k < NO_ANEL {
            let s = perimetro * k as f64 / NO_ANEL as f64;
            let lado = (s / LADO).floor().min(3.0);
            let t = s - lado * LADO;
            match lado as u32 {
                0 => (-100.0 + t, -100.0),
                1 => (10100.0, -100.0 + t),
                2 => (10100.0 - t, 10100.0),
                _ => (-100.0, 10100.0 - t),
            }
        } else {
            let idx = k - NO_ANEL;
            let coluna = idx % 29;
            let linha = idx / 29;
            (300.0 + coluna as f64 * 330.0, 300.0 + linha as f64 * 330.0)
        };
        let parte = MalhaMundo::caixa_orientada(
            &Transformacao::translacao(x - 50.0, y - 50.0, 0.0),
            100.0,
            100.0,
            2700.0,
            [200, 200, 200, 255],
        );
        let base = casa.posicoes.len() as u32;
        casa.posicoes.extend(parte.posicoes);
        casa.triangulos
            .extend(parte.triangulos.into_iter().map(|t| t.map(|i| i + base)));
        casa.cores.extend(parte.cores);
    }
    casa
}

#[test]
fn casa_de_20_mil_triangulos_em_comodo_de_10_por_10_sai_em_menos_de_2_s() {
    let mut projeto = Projeto::novo("Tempo");
    projeto
        .transacao("obra", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".to_string(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.inserir(Comodo {
                nome: "Sala".to_string(),
                nivel,
                ambiente: None,
                contorno: vec![
                    PontoPlanta { x: 0.0, y: 0.0 },
                    PontoPlanta { x: 10000.0, y: 0.0 },
                    PontoPlanta {
                        x: 10000.0,
                        y: 10000.0,
                    },
                    PontoPlanta { x: 0.0, y: 10000.0 },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            });
            Ok::<_, Erro>(())
        })
        .unwrap();

    let casa = casa_de_20_mil_triangulos();
    let triangulos = casa.triangulos.len();
    assert_eq!(triangulos, 20400);
    let mut cena = CenaVista::vazia();
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "casa".to_string(),
        casa,
    );
    let cam = CameraVista {
        olho: [-5000.0, 5000.0, 1600.0],
        alvo: [-4000.0, 5000.0, 1600.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 10.0,
        longe: 100_000.0,
    };

    let inicio = Instant::now();
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None);
    let decorrido = inicio.elapsed().as_secs_f64();
    eprintln!("foto 360, casa de {triangulos} triângulos, cômodo de 10 x 10 m: {decorrido:.3} s");

    assert!(
        ponto.is_ok(),
        "a casa de 20 mil triângulos tem de ter ponto: {ponto:?}"
    );
    assert!(decorrido < 2.0, "levou {decorrido:.3} s, o limite é 2 s");
}
