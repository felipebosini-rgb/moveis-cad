//! Testes do ponto de vista da foto 360°. Os números vêm do contrato P2b1 e da correção 1, com
//! cena e projeto inventados (nada de cliente). O teste de tempo fica em `tests/foto_360_tempo.rs`.

use modelo::{Erro, Movel, Projecao, Transformacao};
use vista3d::cena::{MalhaMundo, ReferenciaObjeto};

use super::obstaculos::fecho_convexo;
use super::*;

fn p(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta { x, y }
}

fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

/// Um projeto com os níveis `(nome, elevação, pé-direito)` e os cômodos `(nome, índice do nível,
/// contorno)`. Devolve os ids dos cômodos, na ordem dada.
fn projeto_com(
    niveis: &[(&str, f64, f64)],
    comodos: &[(&str, usize, Vec<PontoPlanta>)],
) -> (Projeto, Vec<Id<Comodo>>) {
    let mut projeto = Projeto::novo("Teste");
    let (ids, _) = projeto
        .transacao("obra", |tx| {
            let ids_niveis: Vec<Id<Nivel>> = niveis
                .iter()
                .enumerate()
                .map(|(i, (nome, elevacao, pe))| {
                    tx.inserir(Nivel {
                        nome: nome.to_string(),
                        elevacao: *elevacao,
                        pe_direito: *pe,
                        ordem: i as u32,
                        etiquetas: vec![],
                    })
                })
                .collect();
            let ids: Vec<Id<Comodo>> = comodos
                .iter()
                .map(|(nome, n, contorno)| {
                    tx.inserir(Comodo {
                        nome: nome.to_string(),
                        nivel: ids_niveis[*n],
                        ambiente: None,
                        contorno: contorno.clone(),
                        pe_direito: None,
                        etiquetas: vec![],
                        medidas_travadas: vec![],
                    })
                })
                .collect();
            Ok::<_, Erro>(ids)
        })
        .unwrap();
    (projeto, ids)
}

/// Uma sala só, no térreo (elevação 0, pé-direito 2700).
fn sala(contorno: Vec<PontoPlanta>) -> (Projeto, Id<Comodo>) {
    let (projeto, ids) = projeto_com(&[("Térreo", 0.0, 2700.0)], &[("Sala", 0, contorno)]);
    (projeto, ids[0])
}

/// Uma caixa alinhada aos eixos, como a malha de um objeto da cena.
fn caixa(min: V3, max: V3) -> MalhaMundo {
    MalhaMundo::caixa_orientada(
        &Transformacao::translacao(min[0], min[1], min[2]),
        max[0] - min[0],
        max[1] - min[1],
        max[2] - min[2],
        [200, 200, 200, 255],
    )
}

/// Uma caixa girada no plano (graus) e deslocada: o canto mínimo da caixa local vai a `origem`.
fn caixa_girada(origem: [f64; 2], graus: f64, c: f64, l: f64, e: f64) -> MalhaMundo {
    let mut t = Transformacao::rotacao_z(graus);
    t.translacao = [origem[0], origem[1], 0.0];
    MalhaMundo::caixa_orientada(&t, c, l, e, [200, 200, 200, 255])
}

/// Junta malhas num objeto só (um modelo importado), com os índices deslocados.
fn juntar(partes: Vec<MalhaMundo>) -> MalhaMundo {
    let mut m = MalhaMundo::default();
    for parte in partes {
        let base = m.posicoes.len() as u32;
        m.posicoes.extend(parte.posicoes);
        m.triangulos
            .extend(parte.triangulos.into_iter().map(|t| t.map(|i| i + base)));
        m.cores.extend(parte.cores);
    }
    m
}

fn cena_com(objetos: Vec<(ReferenciaObjeto, MalhaMundo)>) -> CenaVista {
    let mut cena = CenaVista::vazia();
    for (referencia, malha) in objetos {
        cena.adicionar(referencia, "objeto".to_string(), malha);
    }
    cena
}

fn chapa() -> ReferenciaObjeto {
    ReferenciaObjeto::Chapa {
        chapa: Id::novo(),
        movel: Id::novo(),
    }
}

/// Um armário de chapas de 18 mm, todas do mesmo móvel: laterais, fundo, base (abaixo de 300),
/// porta e tampo (acima de 1900). `avanca` é o quanto o tampo passa da frente da porta.
fn armario(
    x0: f64,
    y0: f64,
    largura: f64,
    profundidade: f64,
    avanca: f64,
) -> Vec<(ReferenciaObjeto, MalhaMundo)> {
    let movel: Id<Movel> = Id::novo();
    let (x1, y1) = (x0 + largura, y0 + profundidade);
    let partes = [
        ([x0, y0, 0.0], [x0 + 18.0, y1, 2100.0]),
        ([x1 - 18.0, y0, 0.0], [x1, y1, 2100.0]),
        ([x0 + 18.0, y0, 100.0], [x1 - 18.0, y0 + 18.0, 2000.0]),
        ([x0 + 18.0, y0 + 18.0, 0.0], [x1 - 18.0, y1, 100.0]),
        ([x0, y1, 100.0], [x1, y1 + 18.0, 2000.0]),
        ([x0, y0, 2082.0], [x1, y1 + avanca, 2100.0]),
    ];
    partes
        .iter()
        .map(|(min, max)| {
            (
                ReferenciaObjeto::Chapa {
                    chapa: Id::novo(),
                    movel,
                },
                caixa(*min, *max),
            )
        })
        .collect()
}

fn camera(olho: V3, alvo: V3) -> CameraVista {
    camera_com_cima(olho, alvo, [0.0, 0.0, 1.0])
}

fn camera_com_cima(olho: V3, alvo: V3, cima: V3) -> CameraVista {
    CameraVista {
        olho,
        alvo,
        cima,
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 10.0,
        longe: 100_000.0,
    }
}

/// Distância de um ponto a um segmento, escrita de novo aqui para conferir a conta.
fn dist_segmento(a: PontoPlanta, b: PontoPlanta, x: f64, y: f64) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let c2 = dx * dx + dy * dy;
    let t = (((x - a.x) * dx + (y - a.y) * dy) / c2).clamp(0.0, 1.0);
    (x - (a.x + t * dx)).hypot(y - (a.y + t * dy))
}

/// Distância de um ponto às arestas de um contorno fechado.
fn dist_arestas(contorno: &[PontoPlanta], x: f64, y: f64) -> f64 {
    (0..contorno.len())
        .map(|i| dist_segmento(contorno[i], contorno[(i + 1) % contorno.len()], x, y))
        .fold(f64::INFINITY, f64::min)
}

/// Distância de um ponto a um retângulo `[x0, y0, x1, y1]`.
fn dist_retangulo(r: [f64; 4], x: f64, y: f64) -> f64 {
    let dx = (r[0] - x).max(x - r[2]).max(0.0);
    let dy = (r[1] - y).max(y - r[3]).max(0.0);
    dx.hypot(dy)
}

fn dentro(contorno: &[PontoPlanta], x: f64, y: f64) -> bool {
    ponto_no_poligono(PontoPlanta { x, y }, contorno)
}

#[test]
fn retangulo_vazio_com_camera_fora_usa_o_meio() {
    let (projeto, comodo) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cena = CenaVista::vazia();
    let cam = camera([-2000.0, 1500.0, 1600.0], [-1000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
    assert_eq!(ponto.comodo, Some(comodo));
    // Valor (1950, 1450): é o centro da malha de 100 mm mais perto do centro do cômodo. Os centros
    // da malha ficam em 50 + 100 i, então não há centro exato em (2000, 1500). Os quatro pontos
    // empatados a 1450 mm das arestas ficam a 70,7 mm do centro; o desempate (menor y, depois menor
    // x) leva a (1950, 1450).
    assert_eq!((ponto.olho[0], ponto.olho[1]), (1950.0, 1450.0));
    assert!(((ponto.olho[0] - 2000.0).hypot(ponto.olho[1] - 1500.0)) <= 70.8);
    assert_eq!(ponto.olho[2], 1600.0);
    // Direção igual ao giro da câmera (de -2000 para -1000, isto é, +x).
    assert!((ponto.alvo[0] - ponto.olho[0] - 1000.0).abs() < 1e-9);
    assert!((ponto.alvo[1] - ponto.olho[1]).abs() < 1e-9);
    assert_eq!(ponto.alvo[2], 1600.0);
}

#[test]
fn comodo_em_l_deixa_o_ponto_a_300_ou_mais_das_arestas() {
    let contorno = vec![
        p(0.0, 0.0),
        p(4000.0, 0.0),
        p(4000.0, 1500.0),
        p(2000.0, 1500.0),
        p(2000.0, 3000.0),
        p(0.0, 3000.0),
    ];
    let (projeto, _) = sala(contorno.clone());
    let cam = camera([-1000.0, 500.0, 1600.0], [-500.0, 500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert!(dentro(&contorno, ponto.olho[0], ponto.olho[1]));
    assert!(dist_arestas(&contorno, ponto.olho[0], ponto.olho[1]) >= 300.0);
}

#[test]
fn ilha_no_centro_deixa_o_ponto_a_300_ou_mais_dela() {
    let contorno = retangulo(0.0, 0.0, 4000.0, 3000.0);
    let (projeto, _) = sala(contorno.clone());
    let cena = cena_com(vec![(
        chapa(),
        caixa([1400.0, 1100.0, 0.0], [2600.0, 1900.0, 900.0]),
    )]);
    let cam = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert!(dentro(&contorno, ponto.olho[0], ponto.olho[1]));
    let ilha = [1400.0, 1100.0, 2600.0, 1900.0];
    assert!(dist_retangulo(ilha, ponto.olho[0], ponto.olho[1]) >= 300.0);
}

#[test]
fn parede_divisoria_conta_e_o_ponto_fica_a_300_ou_mais_dela() {
    // Divisória de 2700 mm de altura: cruza a faixa, então conta.
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cena = cena_com(vec![(
        ReferenciaObjeto::Parede { parede: Id::novo() },
        caixa([1900.0, 0.0, 0.0], [2000.0, 2000.0, 2700.0]),
    )]);
    let cam = camera([-2000.0, 2500.0, 1600.0], [-1000.0, 2500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
    assert!(dist_retangulo([1900.0, 0.0, 2000.0, 2000.0], ponto.olho[0], ponto.olho[1]) >= 300.0);
}

#[test]
fn mureta_de_250_mm_nao_conta() {
    // Mureta de 250 mm: não cruza a faixa (300 a 1900), então o ponto é o do cômodo vazio.
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cena = cena_com(vec![(
        ReferenciaObjeto::Parede { parede: Id::novo() },
        caixa([1400.0, 1100.0, 0.0], [2600.0, 1900.0, 250.0]),
    )]);
    let cam = camera([-2000.0, 1500.0, 1600.0], [-1000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!((ponto.olho[0], ponto.olho[1]), (1950.0, 1450.0));
}

#[test]
fn pilar_conta_como_parede() {
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cena = cena_com(vec![(
        ReferenciaObjeto::Pilar { pilar: Id::novo() },
        caixa([1900.0, 1400.0, 0.0], [2100.0, 1600.0, 2700.0]),
    )]);
    let cam = camera([-2000.0, 1500.0, 1600.0], [-1000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert!(
        dist_retangulo(
            [1900.0, 1400.0, 2100.0, 1600.0],
            ponto.olho[0],
            ponto.olho[1]
        ) >= 300.0
    );
}

#[test]
fn paredes_do_perimetro_nao_mudam_o_comodo_vazio() {
    // Paredes por fora, com a face interna no contorno: o resultado é o do cômodo vazio, e o olho
    // a 300 exatos da parede ainda vale.
    let paredes = vec![
        caixa([-100.0, -100.0, 0.0], [0.0, 3100.0, 2700.0]),
        caixa([4000.0, -100.0, 0.0], [4100.0, 3100.0, 2700.0]),
        caixa([-100.0, -100.0, 0.0], [4100.0, 0.0, 2700.0]),
        caixa([-100.0, 3000.0, 0.0], [4100.0, 3100.0, 2700.0]),
    ];
    let cena = cena_com(
        paredes
            .into_iter()
            .map(|m| (ReferenciaObjeto::Parede { parede: Id::novo() }, m))
            .collect(),
    );
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([-2000.0, 1500.0, 1600.0], [-1000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!((ponto.olho[0], ponto.olho[1]), (1950.0, 1450.0));

    let cam = camera([300.0, 1500.0, 1600.0], [1300.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert_eq!((ponto.olho[0], ponto.olho[1]), (300.0, 1500.0));
}

#[test]
fn comodo_girado_45_com_bancada_encostada_olho_no_centro_vale() {
    // Cômodo de 4000 x 3000 girado 45° em torno de (2000, 1500). Bancada de 2900 x 620 encostada
    // no lado de 4000, por dentro: o centro fica a 880 mm dela.
    let c = [2000.0, 1500.0];
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let em_mundo = |u: f64, v: f64| [c[0] + s * (u - v), c[1] + s * (u + v)];
    let contorno: Vec<PontoPlanta> = [
        (2000.0, 1500.0),
        (-2000.0, 1500.0),
        (-2000.0, -1500.0),
        (2000.0, -1500.0),
    ]
    .iter()
    .map(|&(u, v)| {
        let q = em_mundo(u, v);
        p(q[0], q[1])
    })
    .collect();
    let (projeto, _) = sala(contorno.clone());
    // Origem local da bancada: (-1450, 880) em (u, v), que vira a origem do caixa girado.
    let origem = em_mundo(-1450.0, 880.0);
    let cena = cena_com(vec![(
        ReferenciaObjeto::Bancada { movel: Id::novo() },
        caixa_girada(origem, 45.0, 2900.0, 620.0, 900.0),
    )]);
    let cam = camera([c[0], c[1], 1600.0], [c[0] + 1000.0, c[1], 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert_eq!((ponto.olho[0], ponto.olho[1]), (c[0], c[1]));
}

#[test]
fn sem_comodo_canto_vazio_da_caixa_da_bancada_nao_da_camera_no_movel() {
    // A bancada girada: o canto da caixa em planta (AABB) fica fora dela. Só o fecho conta.
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let em_mundo = |u: f64, v: f64| [2000.0 + s * (u - v), 1500.0 + s * (u + v)];
    let origem = em_mundo(-1450.0, 880.0);
    let cena = cena_com(vec![(
        ReferenciaObjeto::Bancada { movel: Id::novo() },
        caixa_girada(origem, 45.0, 2900.0, 620.0, 900.0),
    )]);
    // Cantos da bancada em planta: o mínimo em x e em y é um canto da caixa que não pertence a ela.
    let cantos: Vec<[f64; 2]> = [(0.0, 0.0), (2900.0, 0.0), (2900.0, 620.0), (0.0, 620.0)]
        .iter()
        .map(|&(a, b)| {
            let q = em_mundo(-1450.0 + a, 880.0 + b);
            [q[0], q[1]]
        })
        .collect();
    let min_x = cantos.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min);
    let min_y = cantos.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
    let cam = camera([min_x, min_y, 1600.0], [min_x + 1000.0, min_y, 1600.0]);
    let resultado = ponto_de_vista(&Projeto::novo("Vazio"), &cena, &cam, None);
    assert!(
        resultado.is_ok(),
        "o canto vazio da caixa não é dentro do móvel: {resultado:?}"
    );
}

#[test]
fn sofa_em_l_olho_no_vao_vale() {
    // Sofá de 2400 x 2400 com braços de 800 (em L, como um objeto só). O vão fica a 800 dos braços.
    let sofa = juntar(vec![
        caixa([0.0, 0.0, 0.0], [2400.0, 800.0, 800.0]),
        caixa([0.0, 0.0, 0.0], [800.0, 2400.0, 800.0]),
    ]);
    let cena = cena_com(vec![(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        sofa,
    )]);
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([1600.0, 1600.0, 1600.0], [2600.0, 1600.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert!(dist_retangulo([0.0, 0.0, 800.0, 2400.0], 1600.0, 1600.0) >= 400.0);
    assert!(dist_retangulo([0.0, 0.0, 2400.0, 800.0], 1600.0, 1600.0) >= 400.0);
}

#[test]
fn armario_de_chapas_deixa_o_ponto_no_corredor() {
    // Armário de 2000 x 1100 de chapas de 18 mm, tampo que passa 300 mm da frente, em cômodo de
    // 2000 x 2100: o ponto sai no corredor (y de 1400 para cima), a 300 ou mais do armário.
    let cena = cena_com(armario(0.0, 0.0, 2000.0, 1100.0, 300.0));
    let (projeto, _) = sala(retangulo(0.0, 0.0, 2000.0, 2100.0));
    let cam = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert!(
        ponto.olho[1] >= 1400.0,
        "saiu dentro do armário: {:?}",
        ponto.olho
    );
    assert!(dist_retangulo([0.0, 0.0, 2000.0, 1400.0], ponto.olho[0], ponto.olho[1]) >= 300.0);
}

#[test]
fn l_de_chapas_deixa_o_ponto_no_vao_livre() {
    // Dois armários em L, cada um de chapas separadas do seu móvel.
    let mut objetos = armario(0.0, 0.0, 2000.0, 600.0, 0.0);
    objetos.extend(armario(0.0, 600.0, 600.0, 1500.0, 0.0));
    let cena = cena_com(objetos);
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert!(dentro(
        &retangulo(0.0, 0.0, 4000.0, 3000.0),
        ponto.olho[0],
        ponto.olho[1]
    ));
    assert!(dist_retangulo([0.0, 0.0, 2000.0, 618.0], ponto.olho[0], ponto.olho[1]) >= 300.0);
    assert!(dist_retangulo([0.0, 600.0, 600.0, 2118.0], ponto.olho[0], ponto.olho[1]) >= 300.0);
}

#[test]
fn olho_a_menos_de_300_de_movel_vai_ao_meio() {
    // Caixa de móvel a 100 mm do olho: o olho não vale, e o ponto sai do meio.
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cena = cena_com(vec![(
        chapa(),
        caixa([0.0, 1000.0, 0.0], [1000.0, 2000.0, 2000.0]),
    )]);
    let cam = camera([1100.0, 1500.0, 1600.0], [2100.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
}

#[test]
fn olho_livre_dentro_do_comodo_vira_camera() {
    let (projeto, comodo) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([2000.0, 1500.0, 1600.0], [3000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert_eq!(ponto.olho, [2000.0, 1500.0, 1600.0]);
    assert_eq!(ponto.comodo, Some(comodo));
}

#[test]
fn olho_a_200_da_parede_vai_ao_meio() {
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([200.0, 1500.0, 1600.0], [1200.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
    assert_ne!((ponto.olho[0], ponto.olho[1]), (200.0, 1500.0));
}

#[test]
fn olho_a_300_exatos_usa_o_olho() {
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([300.0, 1500.0, 1600.0], [1300.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert_eq!((ponto.olho[0], ponto.olho[1]), (300.0, 1500.0));
}

#[test]
fn olho_acima_do_pe_direito_vai_ao_meio() {
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([2000.0, 1500.0, 3000.0], [3000.0, 1500.0, 3000.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
}

#[test]
fn olhando_reto_para_baixo_usa_a_direcao_do_cima() {
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    // Alvo logo abaixo do olho: a direção em planta é nula, vale o "cima" em planta, (1, 0).
    let cam = camera_com_cima(
        [2000.0, 1500.0, 1600.0],
        [2000.0, 1500.0, 0.0],
        [1.0, 0.0, 0.0],
    );
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert!((ponto.alvo[0] - ponto.olho[0] - 1000.0).abs() < 1e-9);
    assert!((ponto.alvo[1] - ponto.olho[1]).abs() < 1e-9);
}

#[test]
fn olhando_reto_para_baixo_sem_cima_em_planta_usa_norte() {
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([2000.0, 1500.0, 1600.0], [2000.0, 1500.0, 0.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert!((ponto.alvo[0] - ponto.olho[0]).abs() < 1e-9);
    assert!((ponto.alvo[1] - ponto.olho[1] - 1000.0).abs() < 1e-9);
}

#[test]
fn dois_niveis_o_olho_cai_no_de_cima_e_o_rotulo_traz_o_nivel() {
    let contorno = retangulo(0.0, 0.0, 4000.0, 3000.0);
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0), ("Pavimento 2", 2700.0, 2700.0)],
        &[("Sala", 0, contorno.clone()), ("Sala", 1, contorno)],
    );
    let cam = camera([2000.0, 1500.0, 4300.0], [3000.0, 1500.0, 4300.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert_eq!(ponto.comodo, Some(ids[1]));
    assert_eq!(ponto.olho[2], 4300.0);
    let rotulos: Vec<String> = comodos_da_foto(&projeto)
        .into_iter()
        .map(|c| c.rotulo)
        .collect();
    assert_eq!(rotulos, vec!["Sala (Térreo)", "Sala (Pavimento 2)"]);
}

#[test]
fn olho_entre_dois_niveis_usa_o_nivel_abaixo_de_z() {
    let contorno = retangulo(0.0, 0.0, 4000.0, 3000.0);
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0), ("Pavimento 2", 2700.0, 2700.0)],
        &[("Sala", 0, contorno.clone()), ("Sala", 1, contorno)],
    );
    // z 1600: o de cima (elevação 2700) passa de z, então vale o de baixo.
    let cam = camera([2000.0, 1500.0, 1600.0], [3000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert_eq!(ponto.comodo, Some(ids[0]));
}

#[test]
fn todos_acima_de_z_cai_no_de_menor_elevacao_e_vai_ao_meio() {
    let (projeto, ids) = projeto_com(
        &[("Pavimento 2", 2700.0, 2700.0)],
        &[("Sala", 0, retangulo(0.0, 0.0, 4000.0, 3000.0))],
    );
    let cam = camera([2000.0, 1500.0, 1600.0], [3000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
    assert_eq!(ponto.comodo, Some(ids[0]));
}

#[test]
fn alvo_fora_dois_andares_iguais_escolhe_pela_elevacao() {
    // Dois andares com o mesmo contorno, câmera e alvo fora de tudo: a distância empata, e a
    // elevação do alvo decide (alvo em z 1000 fica no térreo; em z 3000, no de cima).
    let contorno = retangulo(0.0, 0.0, 4000.0, 3000.0);
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0), ("Pavimento 2", 2700.0, 2700.0)],
        &[("Sala", 0, contorno.clone()), ("Sala", 1, contorno)],
    );
    let baixo = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 1000.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &baixo, None).unwrap();
    assert_eq!(ponto.comodo, Some(ids[0]));
    let cima = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 3000.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cima, None).unwrap();
    assert_eq!(ponto.comodo, Some(ids[1]));
}

#[test]
fn meio_do_comodo_no_andar_de_cima_tem_z_4300() {
    let contorno = retangulo(0.0, 0.0, 4000.0, 3000.0);
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0), ("Pavimento 2", 2700.0, 2700.0)],
        &[("Sala", 0, contorno.clone()), ("Sala", 1, contorno)],
    );
    let cam = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 3000.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
    assert_eq!(ponto.comodo, Some(ids[1]));
    assert_eq!(ponto.olho[2], 4300.0);
}

#[test]
fn escolhido_diferente_do_olho_vai_ao_meio_do_escolhido() {
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0)],
        &[
            ("A", 0, retangulo(0.0, 0.0, 4000.0, 3000.0)),
            ("B", 0, retangulo(4000.0, 0.0, 8000.0, 3000.0)),
        ],
    );
    let cam = camera([2000.0, 1500.0, 1600.0], [3000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, Some(ids[1])).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
    assert_eq!(ponto.comodo, Some(ids[1]));
    assert!(ponto.olho[0] >= 4000.0);
}

#[test]
fn escolhido_igual_ao_do_olho_usa_o_olho() {
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0)],
        &[
            ("A", 0, retangulo(0.0, 0.0, 4000.0, 3000.0)),
            ("B", 0, retangulo(4000.0, 0.0, 8000.0, 3000.0)),
        ],
    );
    let cam = camera([2000.0, 1500.0, 1600.0], [3000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, Some(ids[0])).unwrap();
    assert_eq!(ponto.origem, Origem::Camera);
    assert_eq!(ponto.comodo, Some(ids[0]));
}

#[test]
fn escolhido_que_nao_existe_vale_como_none() {
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([2000.0, 1500.0, 1600.0], [3000.0, 1500.0, 1600.0]);
    let cena = CenaVista::vazia();
    let sem = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    let inexistente = ponto_de_vista(&projeto, &cena, &cam, Some(Id::novo())).unwrap();
    assert_eq!(sem, inexistente);
}

#[test]
fn alvo_fora_de_todos_os_comodos_usa_o_mais_proximo() {
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0)],
        &[
            ("A", 0, retangulo(0.0, 0.0, 4000.0, 3000.0)),
            ("B", 0, retangulo(6000.0, 0.0, 10000.0, 3000.0)),
        ],
    );
    // Câmera e alvo fora de tudo, perto de A (a aresta esquerda de A fica a 1000 mm).
    let cam = camera([-1000.0, 2500.0, 1600.0], [-1000.0, 2900.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.comodo, Some(ids[0]));
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
}

/// As paredes de uma casa de 8000 x 6000 (espessura 100), em um objeto só com o que se passe.
fn paredes_da_casa() -> Vec<MalhaMundo> {
    vec![
        caixa([0.0, 0.0, 0.0], [8000.0, 100.0, 2700.0]),
        caixa([0.0, 5900.0, 0.0], [8000.0, 6000.0, 2700.0]),
        caixa([0.0, 0.0, 0.0], [100.0, 6000.0, 2700.0]),
        caixa([7900.0, 0.0, 0.0], [8000.0, 6000.0, 2700.0]),
    ]
}

#[test]
fn casa_importada_num_objeto_so_nao_cai_no_balcao() {
    let mut partes = paredes_da_casa();
    partes.push(caixa([1000.0, 1000.0, 0.0], [2200.0, 1800.0, 900.0]));
    let cena = cena_com(vec![(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        juntar(partes),
    )]);
    let (projeto, _) = sala(retangulo(100.0, 100.0, 7900.0, 5900.0));
    let cam = camera([-2000.0, 3000.0, 1600.0], [-1000.0, 3000.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
    let balcao = [1000.0, 1000.0, 2200.0, 1800.0];
    assert!(dist_retangulo(balcao, ponto.olho[0], ponto.olho[1]) >= 300.0);
}

#[test]
fn casa_com_laje_e_cobertura_tem_ponto() {
    // Laje (z -100 a 0) e cobertura (z 2700 a 2800) no mesmo objeto: fora da faixa, não contam;
    // só as paredes bloqueiam. Se o filtro por triângulo sumir, a laje tapa o cômodo inteiro.
    let mut partes = paredes_da_casa();
    partes.push(caixa([0.0, 0.0, -100.0], [8000.0, 6000.0, 0.0]));
    partes.push(caixa([0.0, 0.0, 2700.0], [8000.0, 6000.0, 2800.0]));
    let cena = cena_com(vec![(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        juntar(partes),
    )]);
    let (projeto, _) = sala(retangulo(100.0, 100.0, 7900.0, 5900.0));
    let cam = camera([-2000.0, 3000.0, 1600.0], [-1000.0, 3000.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None);
    assert!(
        ponto.is_ok(),
        "a casa com laje e cobertura tem de ter ponto: {ponto:?}"
    );
    assert_eq!(ponto.unwrap().origem, Origem::MeioDoComodo);
}

#[test]
fn roupeiro_macico_importado_sai_no_corredor() {
    // Roupeiro de 2000 x 1100 x 2200, um objeto só, encostado em y 0, em cômodo de 2000 x 2100.
    // Os dois lados até 3000: conta pela silhueta toda, com as tampas. O ponto sai no corredor.
    let roupeiro = caixa([0.0, 0.0, 0.0], [2000.0, 1100.0, 2200.0]);
    let cena = cena_com(vec![(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        roupeiro,
    )]);
    let (projeto, _) = sala(retangulo(0.0, 0.0, 2000.0, 2100.0));
    let cam = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert!(
        ponto.olho[1] >= 1400.0,
        "saiu dentro do roupeiro: {:?}",
        ponto.olho
    );
}

#[test]
fn sofa_em_l_sem_comodo_camera_no_braco_da_no_movel_e_no_vao_nao() {
    // Sem cômodo, a câmera dentro de um braço do sofá em L está num móvel. No vão, não.
    let sofa = juntar(vec![
        caixa([0.0, 0.0, 0.0], [2400.0, 800.0, 800.0]),
        caixa([0.0, 0.0, 0.0], [800.0, 2400.0, 800.0]),
    ]);
    let cena = cena_com(vec![(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        sofa,
    )]);
    let projeto = Projeto::novo("Vazio");
    let no_braco = camera([400.0, 1600.0, 1600.0], [1400.0, 1600.0, 1600.0]);
    assert_eq!(
        ponto_de_vista(&projeto, &cena, &no_braco, None).unwrap_err(),
        SemPonto::CameraNoMovel
    );
    let no_vao = camera([1600.0, 1600.0, 1600.0], [2600.0, 1600.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &no_vao, None);
    assert!(
        ponto.is_ok(),
        "no vão do L a câmera não está num móvel: {ponto:?}"
    );
}

#[test]
fn armario_original_sem_avanco_do_tampo_sai_no_corredor() {
    // Armário original: chapas de 18 mm, 2000 x 1100, tampo sem avanço, cômodo de 2000 x 2100.
    // O ponto sai no corredor, perto de (950, 1650): folga 532 do fecho e 450 da parede do fundo.
    let cena = cena_com(armario(0.0, 0.0, 2000.0, 1100.0, 0.0));
    let (projeto, _) = sala(retangulo(0.0, 0.0, 2000.0, 2100.0));
    let cam = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!((ponto.olho[0], ponto.olho[1]), (950.0, 1650.0));
    assert!(dist_retangulo([0.0, 0.0, 2000.0, 1118.0], ponto.olho[0], ponto.olho[1]) >= 300.0);
    assert!(2100.0 - ponto.olho[1] >= 300.0);
}

#[test]
fn comodo_lotado_e_sem_espaco() {
    // Bloco de chapa do tamanho do cômodo (2800 mm): chapa conta pelo fecho convexo, sem limite de
    // lado. O limite de 3000 mm é só de decoração, escada e modelo livre.
    let (projeto, comodo) = sala(retangulo(0.0, 0.0, 2800.0, 2800.0));
    let cena = cena_com(vec![(
        chapa(),
        caixa([0.0, 0.0, 0.0], [2800.0, 2800.0, 2700.0]),
    )]);
    let cam = camera([-1000.0, 1400.0, 1600.0], [-500.0, 1400.0, 1600.0]);
    let erro = ponto_de_vista(&projeto, &cena, &cam, None).unwrap_err();
    assert_eq!(erro, SemPonto::SemEspaco { comodo });
}

#[test]
fn objeto_so_acima_de_1900_ou_so_abaixo_de_300_da_o_ponto_do_meio() {
    // Faixa fora do obstáculo: o ponto é o do cômodo vazio, (1950, 1450), e não só "é Ok".
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cam = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 1600.0]);
    for (min_z, max_z) in [(1900.0, 2700.0), (0.0, 300.0)] {
        let cena = cena_com(vec![(
            chapa(),
            caixa([0.0, 0.0, min_z], [4000.0, 3000.0, max_z]),
        )]);
        let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
        assert_eq!(
            (ponto.olho[0], ponto.olho[1]),
            (1950.0, 1450.0),
            "faixa {min_z}..{max_z} não devia contar"
        );
    }
}

#[test]
fn pe_direito_1800_da_altura_1440_e_frase_1_44() {
    let (projeto, _) = projeto_com(
        &[("Térreo", 0.0, 1800.0)],
        &[("Sala", 0, retangulo(0.0, 0.0, 4000.0, 3000.0))],
    );
    let cam = camera([-1000.0, 1500.0, 1600.0], [-500.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.altura_mm, 1440.0);
    assert_eq!(ponto.olho[2], 1440.0);
    assert!(frase_do_ponto(&ponto).contains("(1,44 m)"));
}

#[test]
fn frases_do_ponto() {
    let base = PontoDeVista {
        olho: [0.0, 0.0, 1600.0],
        alvo: [1000.0, 0.0, 1600.0],
        comodo: None,
        origem: Origem::Camera,
        altura_mm: 1600.0,
    };
    assert_eq!(
        frase_do_ponto(&base),
        "A foto será tirada de onde a câmera está, na altura dos olhos (1,60 m)."
    );
    let meio = PontoDeVista {
        origem: Origem::MeioDoComodo,
        ..base.clone()
    };
    assert_eq!(
        frase_do_ponto(&meio),
        "A foto será tirada do meio do cômodo, na altura dos olhos (1,60 m)."
    );
    let sem = PontoDeVista {
        origem: Origem::SemComodo,
        ..base
    };
    assert_eq!(
        frase_do_ponto(&sem),
        "Este projeto não tem cômodo desenhado. A foto será tirada de onde a câmera está, na altura dos olhos (1,60 m)."
    );
}

#[test]
fn textos_de_erro() {
    assert_eq!(
        SemPonto::CameraNoMovel.to_string(),
        "A câmera está dentro de um móvel. Afaste a câmera e abra de novo."
    );
    let comodo: Id<Comodo> = Id::novo();
    assert_eq!(
        SemPonto::SemEspaco { comodo }.to_string(),
        "Não há espaço livre neste cômodo para a foto 360°. Escolha outro cômodo ou afaste os móveis."
    );
}

#[test]
fn sem_comodo_usa_a_camera_e_dentro_de_caixa_da_camera_no_movel() {
    let projeto = Projeto::novo("Vazio");
    let cam = camera([1000.0, 1000.0, 1600.0], [2000.0, 1000.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &CenaVista::vazia(), &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::SemComodo);
    assert_eq!(ponto.comodo, None);
    assert_eq!(ponto.olho, [1000.0, 1000.0, 1600.0]);
    assert_eq!(ponto.alvo, [2000.0, 1000.0, 1600.0]);
    assert!(frase_do_ponto(&ponto).starts_with("Este projeto não tem cômodo desenhado."));

    let cena = cena_com(vec![(
        chapa(),
        caixa([0.0, 0.0, 0.0], [2000.0, 2000.0, 2000.0]),
    )]);
    assert_eq!(
        ponto_de_vista(&projeto, &cena, &cam, None).unwrap_err(),
        SemPonto::CameraNoMovel
    );
}

#[test]
fn camera_com_nan_nao_entra_em_panico() {
    let (projeto, _) = sala(retangulo(0.0, 0.0, 4000.0, 3000.0));
    let cena = CenaVista::vazia();
    let nan = f64::NAN;
    // Olho com NaN: fora de todo cômodo, então o ponto sai do meio.
    let cam = camera([nan, 1500.0, 1600.0], [3000.0, 1500.0, 1600.0]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert_eq!(ponto.origem, Origem::MeioDoComodo);
    // Alvo com NaN: a direção cai no "cima" e depois em (0, 1), e o alvo sai finito.
    let cam = camera([2000.0, 1500.0, 1600.0], [nan, nan, nan]);
    let ponto = ponto_de_vista(&projeto, &cena, &cam, None).unwrap();
    assert!(ponto.alvo.iter().all(|c| c.is_finite()));
    // Tudo NaN, sem cômodo: a posição vira 0.
    let cam = camera([nan, nan, nan], [nan, nan, nan]);
    let ponto = ponto_de_vista(&Projeto::novo("Vazio"), &cena, &cam, None).unwrap();
    assert_eq!(ponto.olho, [0.0, 0.0, 1600.0]);
}

#[test]
fn lista_so_traz_comodo_com_nivel_e_contorno_validos() {
    // Cômodo de 2 pontos e cômodo sem nível não entram na lista, mas o modelo recusa os dois
    // pela API (ContornoComPoucosPontos e ReferenciaInexistente): não há como montá-los aqui.
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0)],
        &[("Sala", 0, retangulo(0.0, 0.0, 4000.0, 3000.0))],
    );
    let lista = comodos_da_foto(&projeto);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].id, ids[0]);
    assert_eq!(lista[0].rotulo, "Sala");
}

#[test]
fn rotulo_tira_espacos_e_vazio_vira_sem_nome() {
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0)],
        &[
            ("  Cozinha  ", 0, retangulo(0.0, 0.0, 1000.0, 1000.0)),
            ("   ", 0, retangulo(2000.0, 0.0, 3000.0, 1000.0)),
        ],
    );
    let lista = comodos_da_foto(&projeto);
    assert_eq!(lista.len(), 2);
    // A ordem é pelo rótulo limpo: "Cômodo sem nome" vem antes de "Cozinha". Confere-se por id.
    let rotulo_de = |id: Id<Comodo>| lista.iter().find(|c| c.id == id).unwrap().rotulo.clone();
    assert_eq!(rotulo_de(ids[0]), "Cozinha");
    assert_eq!(rotulo_de(ids[1]), "Cômodo sem nome");
}

#[test]
fn rotulos_repetidos_no_mesmo_nivel_ganham_numero() {
    let (projeto, ids) = projeto_com(
        &[("Térreo", 0.0, 2700.0)],
        &[
            ("Quarto", 0, retangulo(0.0, 0.0, 1000.0, 1000.0)),
            (" Quarto ", 0, retangulo(2000.0, 0.0, 3000.0, 1000.0)),
            ("   ", 0, retangulo(0.0, 2000.0, 1000.0, 3000.0)),
            ("", 0, retangulo(2000.0, 2000.0, 3000.0, 3000.0)),
        ],
    );
    let lista = comodos_da_foto(&projeto);
    let rotulo_de = |id: Id<Comodo>| lista.iter().find(|c| c.id == id).unwrap().rotulo.clone();
    let quartos = [rotulo_de(ids[0]), rotulo_de(ids[1])];
    assert!(quartos.contains(&"Quarto (1)".to_string()), "{quartos:?}");
    assert!(quartos.contains(&"Quarto (2)".to_string()), "{quartos:?}");
    let sem_nome = [rotulo_de(ids[2]), rotulo_de(ids[3])];
    assert!(
        sem_nome.contains(&"Cômodo sem nome (1)".to_string()),
        "{sem_nome:?}"
    );
    assert!(
        sem_nome.contains(&"Cômodo sem nome (2)".to_string()),
        "{sem_nome:?}"
    );
}

#[test]
fn quarto_em_dois_niveis_fica_sem_numero_e_com_o_nivel() {
    let quarto = retangulo(0.0, 0.0, 1000.0, 1000.0);
    let (projeto, _) = projeto_com(
        &[("Térreo", 0.0, 2700.0), ("Pavimento 2", 2700.0, 2700.0)],
        &[("Quarto", 0, quarto.clone()), ("Quarto", 1, quarto)],
    );
    let rotulos: Vec<String> = comodos_da_foto(&projeto)
        .into_iter()
        .map(|c| c.rotulo)
        .collect();
    assert_eq!(rotulos, vec!["Quarto (Térreo)", "Quarto (Pavimento 2)"]);
}

#[test]
fn rotulo_repetido_com_varios_niveis_numera_dentro_do_nivel() {
    let quarto = retangulo(0.0, 0.0, 1000.0, 1000.0);
    let (projeto, _) = projeto_com(
        &[("Térreo", 0.0, 2700.0), ("Pavimento 2", 2700.0, 2700.0)],
        &[
            ("Quarto", 0, quarto.clone()),
            ("Quarto", 0, retangulo(2000.0, 0.0, 3000.0, 1000.0)),
            ("Quarto", 1, quarto),
        ],
    );
    let mut rotulos: Vec<String> = comodos_da_foto(&projeto)
        .into_iter()
        .map(|c| c.rotulo)
        .collect();
    rotulos.sort();
    assert_eq!(
        rotulos,
        vec![
            "Quarto (1) (Térreo)",
            "Quarto (2) (Térreo)",
            "Quarto (Pavimento 2)"
        ]
    );
}

#[test]
fn fecho_convexo_de_quadrado_com_ponto_no_meio_sao_os_quatro_cantos() {
    let pontos = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0], [2.0, 2.0]];
    let fecho = fecho_convexo(&pontos);
    assert_eq!(fecho.len(), 4);
    for canto in [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]] {
        assert!(fecho.contains(&canto), "falta {canto:?} em {fecho:?}");
    }
}

#[test]
fn fecho_convexo_ignora_pontos_repetidos() {
    let fecho = fecho_convexo(&[[0.0, 0.0], [0.0, 0.0], [1.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    assert_eq!(fecho.len(), 3);
}

#[test]
fn fecho_convexo_de_pontos_em_linha_sao_os_extremos() {
    let fecho = fecho_convexo(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]]);
    assert_eq!(fecho, vec![[0.0, 0.0], [3.0, 3.0]]);
}

#[test]
fn fecho_convexo_de_um_ou_dois_pontos() {
    assert_eq!(fecho_convexo(&[[5.0, 5.0]]), vec![[5.0, 5.0]]);
    assert_eq!(fecho_convexo(&[[5.0, 5.0], [5.0, 5.0]]), vec![[5.0, 5.0]]);
    assert_eq!(fecho_convexo(&[[1.0, 1.0], [2.0, 2.0]]).len(), 2);
}

#[test]
fn distancia_ao_fecho_zero_dentro_e_na_borda_e_fora_a_menor_aresta() {
    let quadrado = fecho_convexo(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]);
    assert_eq!(distancia_ao_fecho(&quadrado, [2.0, 2.0]), 0.0);
    assert_eq!(distancia_ao_fecho(&quadrado, [4.0, 2.0]), 0.0);
    assert_eq!(distancia_ao_fecho(&quadrado, [6.0, 2.0]), 2.0);
}

#[test]
fn malha_tem_centros_em_min_mais_meio_passo() {
    // Os centros da malha ficam em min + passo/2 + i*passo: 50, 150, ... (passo 100).
    let grade = Grade::do_contorno(&retangulo(0.0, 0.0, 4000.0, 3000.0));
    assert_eq!(grade.passo, 100.0);
    assert_eq!(grade.centro(0, 0), [50.0, 50.0]);
    assert_eq!(grade.centro(19, 14), [1950.0, 1450.0]);
    assert_eq!((grade.nx, grade.ny), (40, 30));
}
