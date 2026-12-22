//! Inferência 3D e escolha do modo de edição do modelo livre (etapa 2A), com câmera fixa. O objeto é uma caixa de
//! 600 mm (canto em 0,0,0) no sistema dele, posta na cena com a transformação que o teste escolhe. Cada captura é
//! conferida contra o ponto que a câmera projeta para o alvo, em perspectiva e em paralela.

use editor::escolha::{Escolha, escolher};
use editor::fita::EixoMundo;
use editor::inferencia::{
    AlvoDaCaptura, Captura, Contexto, EstadoDaInferencia, TipoCaptura, capturar, direcao_do_eixo,
    mundo_de_metros, ponto_objeto_de_mundo, rotulo_do_eixo,
};
use modelo::{Id, ObjetoLivre, Projecao, Transformacao};
use modelo_livre::{
    AlvoRef, AlvosLivres, DVec3, ModeloLivre, caixa_em_mm, de_geometria, malha_do_modelo,
};
use vista3d::matematica::V3;
use vista3d::{CameraVista, CenaVista, MalhaMundo, PlanoDeCorte, ReferenciaObjeto};

const L: f64 = 1000.0;
const A: f64 = 800.0;

/// Caixa de 600 mm como modelo livre (no sistema dela).
fn caixa() -> ModeloLivre {
    let g = caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa");
    de_geometria(&g).expect("abre").0
}

/// Põe o modelo livre na cena com `t` (do sistema dele para o mundo). Devolve o id da cena.
fn por_modelo(cena: &mut CenaVista, m: &ModeloLivre, t: Transformacao) -> u32 {
    let malha = malha_do_modelo(m);
    let mut sopa = Vec::new();
    for tri in &malha.triangulos {
        let v = tri.vertices.map(|i| t.aplicar(malha.vertices[i as usize]));
        sopa.push((v, [190, 192, 200, 255]));
    }
    cena.adicionar(
        ReferenciaObjeto::ModeloLivre {
            objeto: Id::<ObjetoLivre>::novo(),
        },
        "Caixa".into(),
        MalhaMundo::de_sopa(sopa),
    )
}

/// Caixa de parede (mm, no mundo), na frente da caixa do objeto para o teste de oclusão.
fn parede(cena: &mut CenaVista, x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> u32 {
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Parede".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(x, y, z),
            w,
            d,
            h,
            [200, 200, 200, 255],
        ),
    )
}

fn camera_perspectiva() -> CameraVista {
    CameraVista {
        olho: [1500.0, -1800.0, 1400.0],
        alvo: [300.0, 300.0, 300.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 10.0,
        longe: 50_000.0,
    }
}

/// Paralela vista de cima e um pouco de frente, para ver as faces de cima e da frente.
fn camera_paralela() -> CameraVista {
    CameraVista {
        olho: [300.0, -4000.0, 3000.0],
        alvo: [300.0, 300.0, 300.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Ortogonal { altura: 2000.0 },
        perto: -10_000.0,
        longe: 20_000.0,
    }
}

fn px(cam: &CameraVista, p: V3) -> (f64, f64) {
    let (x, y, _) = cam.projetar(p, L, A).expect("o ponto é visível");
    (x, y)
}

struct Cenario {
    cena: CenaVista,
    t: Transformacao,
    id: u32,
    alvos: AlvosLivres,
}

fn cenario(t: Transformacao) -> Cenario {
    let m = caixa();
    let alvos = AlvosLivres::de_modelo(&m);
    let mut cena = CenaVista::vazia();
    let id = por_modelo(&mut cena, &m, t);
    Cenario { cena, t, id, alvos }
}

fn contexto<'a>(c: &'a Cenario, cam: &'a CameraVista, corte: Option<PlanoDeCorte>) -> Contexto<'a> {
    Contexto {
        cena: &c.cena,
        camera: cam,
        largura: L,
        altura: A,
        corte,
        id_do_objeto: c.id,
        alvos: &c.alvos,
        transformacao: c.t,
        piso_mm: 0.0,
        escala: 1.0,
    }
}

/// Vértice do objeto pelo ponto local (metros), com o id do núcleo.
fn vertice_em(c: &Cenario, local_m: [f64; 3]) -> u32 {
    let alvo = DVec3::from(local_m);
    c.alvos
        .vertices
        .iter()
        .find(|v| (v.ponto - alvo).length() < 1e-9)
        .map(|v| v.id)
        .expect("vértice do objeto")
}

/// Mundo (mm) de um ponto local do objeto, metros.
fn no_mundo(t: &Transformacao, local_m: [f64; 3]) -> V3 {
    mundo_de_metros(t, DVec3::from(local_m))
}

fn capturar_em(
    c: &Cenario,
    cam: &CameraVista,
    p: V3,
    estado: &EstadoDaInferencia,
) -> Option<Captura> {
    capturar(&contexto(c, cam, None), estado, px(cam, p))
}

/// Menor distância, em pixels, do cursor até um vértice ou um ponto de aresta do objeto (amostrado). Pré-condição
/// dos testes que querem o eixo ou a face sem uma aresta por perto.
fn distancia_as_arestas_px(c: &Cenario, cam: &CameraVista, cursor: (f64, f64)) -> f64 {
    let mut menor = f64::MAX;
    for v in &c.alvos.vertices {
        let (x, y) = px(cam, mundo_de_metros(&c.t, v.ponto));
        menor = menor.min(((x - cursor.0).powi(2) + (y - cursor.1).powi(2)).sqrt());
    }
    for a in c.alvos.arestas_escolheveis() {
        for i in 0..=50 {
            let f = i as f64 / 50.0;
            let p = [
                a.a.x + (a.b.x - a.a.x) * f,
                a.a.y + (a.b.y - a.a.y) * f,
                a.a.z + (a.b.z - a.a.z) * f,
            ];
            let (x, y) = px(cam, mundo_de_metros(&c.t, DVec3::from(p)));
            menor = menor.min(((x - cursor.0).powi(2) + (y - cursor.1).powi(2)).sqrt());
        }
    }
    menor
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn perto3(a: V3, b: V3) -> bool {
    (0..3).all(|i| perto(a[i], b[i]))
}

const CAMERAS: [fn() -> CameraVista; 2] = [camera_perspectiva, camera_paralela];

/// Os cenários que o briefing pede: parado, girado 30° e em nível elevado.
fn transformacoes() -> Vec<Transformacao> {
    let parado = Transformacao::translacao(0.0, 0.0, 0.0);
    let girado =
        Transformacao::translacao(100.0, 50.0, 0.0).compor(&Transformacao::rotacao_z(30.0));
    let elevado = Transformacao::translacao(0.0, 0.0, 2800.0);
    vec![parado, girado, elevado]
}

#[test]
fn ponta_devolve_o_ponto_do_nucleo_bit_a_bit() {
    for cam in CAMERAS {
        let cam = cam();
        for t in transformacoes() {
            let c = cenario(t);
            let v = vertice_em(&c, [0.6, 0.0, 0.6]);
            let p = no_mundo(&t, [0.6, 0.0, 0.6]);
            let r = capturar_em(&c, &cam, p, &EstadoDaInferencia::default()).expect("captura");
            assert_eq!(r.tipo, TipoCaptura::Ponta, "ponta, com {:?}", t.translacao);
            assert_eq!(r.alvo, AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(v)));
            let exato = c.alvos.vertice(v).expect("vértice").ponto;
            for (x, y) in r.ponto_objeto.to_array().iter().zip(exato.to_array()) {
                assert_eq!(x.to_bits(), y.to_bits(), "a ponta volta bit a bit");
            }
        }
    }
}

#[test]
fn meio_de_aresta_e_aresta_no_lugar_certo() {
    for cam in CAMERAS {
        let cam = cam();
        for t in transformacoes() {
            let c = cenario(t);
            // Aresta de cima, na frente, de (0,0,0,6) a (0,6,0,0,0,6) em metros: o meio é (0,3, 0, 0,6).
            let meio = capturar_em(
                &c,
                &cam,
                no_mundo(&t, [0.3, 0.0, 0.6]),
                &EstadoDaInferencia::default(),
            )
            .expect("meio");
            assert_eq!(meio.tipo, TipoCaptura::Meio, "meio, com {:?}", t.translacao);
            assert!(perto3(meio.ponto, no_mundo(&t, [0.3, 0.0, 0.6])));
            // Um quarto do caminho: aresta, não meio.
            let aresta = capturar_em(
                &c,
                &cam,
                no_mundo(&t, [0.15, 0.0, 0.6]),
                &EstadoDaInferencia::default(),
            )
            .expect("aresta");
            assert_eq!(
                aresta.tipo,
                TipoCaptura::Aresta,
                "aresta, com {:?}",
                t.translacao
            );
            assert!(matches!(
                aresta.alvo,
                AlvoDaCaptura::DoObjeto(AlvoRef::Aresta(_))
            ));
            // A aresta capturada cai na reta da aresta (y = 0, z = 0,6 m), no sistema do objeto.
            assert!(
                perto(aresta.ponto_objeto.y, 0.0) && perto(aresta.ponto_objeto.z, 0.6),
                "{:?}",
                aresta.ponto_objeto
            );
        }
    }
}

#[test]
fn face_no_meio_dela_e_face_do_objeto() {
    for cam in CAMERAS {
        let cam = cam();
        for t in transformacoes() {
            let c = cenario(t);
            let r = capturar_em(
                &c,
                &cam,
                no_mundo(&t, [0.3, 0.0, 0.3]),
                &EstadoDaInferencia::default(),
            )
            .expect("face");
            assert_eq!(r.tipo, TipoCaptura::Face, "face, com {:?}", t.translacao);
            assert!(matches!(r.alvo, AlvoDaCaptura::DoObjeto(AlvoRef::Face(_))));
            // O ponto no objeto está sobre a face da frente (y = 0).
            assert!(perto(r.ponto_objeto.y, 0.0), "y {}", r.ponto_objeto.y);
        }
    }
}

#[test]
fn eixo_do_objeto_vence_a_face_quando_o_cursor_esta_na_reta() {
    for cam in CAMERAS {
        let cam = cam();
        for t in transformacoes() {
            let c = cenario(t);
            // Ponto inicial no ar, 500 mm na frente da caixa (y = -500 no sistema dela), a meia altura. A reta do eixo
            // X dele passa por ali: o cursor sobre ela, sobre a face da frente, tem de capturar o eixo, não a face.
            let inicio = no_mundo(&t, [0.3, -0.5, 0.3]);
            let estado = EstadoDaInferencia {
                ponto_inicial: Some(inicio),
                ..Default::default()
            };
            let dir = direcao_do_eixo(&t, EixoMundo::X);
            // Um ponto da reta, longe de toda aresta e vértice (ali, só a face e o eixo disputam; a aresta vence o
            // eixo de propósito, por prioridade, e isso tem teste à parte). A varredura procura o primeiro.
            let sobre = [250.0, 200.0, 150.0, 300.0, 120.0, 350.0, 400.0]
                .into_iter()
                .map(|d| {
                    [
                        inicio[0] + dir[0] * d,
                        inicio[1] + dir[1] * d,
                        inicio[2] + dir[2] * d,
                    ]
                })
                .find(|p| distancia_as_arestas_px(&c, &cam, px(&cam, *p)) > 7.0)
                .expect("algum ponto da reta longe das arestas");
            let r = capturar_em(&c, &cam, sobre, &estado).expect("captura");
            assert_eq!(
                r.tipo,
                TipoCaptura::Eixo(EixoMundo::X),
                "o eixo X do objeto, com {:?}",
                t.translacao
            );
            assert_eq!(rotulo_do_eixo(EixoMundo::X), "No eixo vermelho (X)");
            assert!(r.ponto.iter().all(|x| x.is_finite()));
        }
    }
}

#[test]
fn piso_quando_nada_mais_responde() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    // Um ponto no chão, longe da caixa, sem nada atrás.
    let r = capturar_em(
        &c,
        &cam,
        [1500.0, 1500.0, 0.0],
        &EstadoDaInferencia::default(),
    )
    .expect("piso");
    assert_eq!(r.tipo, TipoCaptura::Piso);
    assert!(perto(r.ponto[2], 0.0));
}

#[test]
fn oclusao_pela_parede_da_frente_tira_a_ponta_de_tras() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let mut c = cenario(t);
    // Parede de 2000 mm na frente da caixa, em y de -400 a -200 mm: esconde o canto (0,0,0) pela câmera.
    let parede_id = parede(&mut c.cena, -500.0, -400.0, -100.0, 1500.0, 200.0, 2000.0);
    let v = vertice_em(&c, [0.0, 0.0, 0.0]);
    let r = capturar_em(
        &c,
        &cam,
        no_mundo(&t, [0.0, 0.0, 0.0]),
        &EstadoDaInferencia::default(),
    )
    .expect("captura");
    assert_ne!(
        r.alvo,
        AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(v)),
        "o canto escondido não conta"
    );
    assert_ne!(r.tipo, TipoCaptura::Ponta);
    assert_eq!(
        r.alvo,
        AlvoDaCaptura::OutroObjeto(parede_id),
        "a parede da frente responde"
    );
}

#[test]
fn escolha_pega_o_que_esta_na_frente_do_objeto_inclusive_outro_objeto() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let mut c = cenario(t);
    let parede_id = parede(&mut c.cena, -500.0, -400.0, -100.0, 1500.0, 200.0, 2000.0);
    // O canto de trás (escondido pela parede) não é escolhido: a parede é.
    let e = escolher(
        &contexto(&c, &cam, None),
        px(&cam, no_mundo(&t, [0.0, 0.0, 0.0])),
    );
    assert_eq!(e, Escolha::Outro(parede_id));
    // A face da frente da caixa, sem a parede (fundo longe): face do objeto.
    let sem_parede = cenario(t);
    let f = escolher(
        &contexto(&sem_parede, &cam, None),
        px(&cam, no_mundo(&t, [0.3, 0.0, 0.3])),
    );
    assert!(matches!(f, Escolha::Alvo(AlvoRef::Face(_))), "{f:?}");
    // Fundo: nada.
    let n = escolher(
        &contexto(&sem_parede, &cam, None),
        px(&cam, [5000.0, 5000.0, 4000.0]),
    );
    assert_eq!(n, Escolha::Nada);
}

#[test]
fn escolha_pega_ponta_antes_de_aresta_e_aresta_antes_de_face() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    let ctx = contexto(&c, &cam, None);
    let v = vertice_em(&c, [0.6, 0.0, 0.6]);
    assert_eq!(
        escolher(&ctx, px(&cam, no_mundo(&t, [0.6, 0.0, 0.6]))),
        Escolha::Alvo(AlvoRef::Vertice(v)),
        "a ponta vence a aresta e a face"
    );
    let e = escolher(&ctx, px(&cam, no_mundo(&t, [0.15, 0.0, 0.6])));
    assert!(matches!(e, Escolha::Alvo(AlvoRef::Aresta(_))), "{e:?}");
}

#[test]
fn trava_projeta_a_ponta_na_reta_do_eixo_a_partir_do_ponto_inicial() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    // Ponto inicial no canto (0,0,0). Trava Z. Cursor sobre o canto de cima e de lado, (0.6, 0.6, 0.6).
    let estado = EstadoDaInferencia {
        ponto_inicial: Some(no_mundo(&t, [0.0, 0.0, 0.0])),
        trava: Some(EixoMundo::Z),
        referencia: None,
    };
    let r = capturar_em(&c, &cam, no_mundo(&t, [0.6, 0.6, 0.6]), &estado).expect("captura");
    assert!(r.projetada, "a captura foi projetada");
    assert_eq!(r.tipo, TipoCaptura::Ponta, "o tipo continua o da ponta");
    // A projeção: x e y do ponto inicial, z do vértice.
    assert!(
        perto(r.ponto[0], 0.0) && perto(r.ponto[1], 0.0),
        "{:?}",
        r.ponto
    );
    assert!(perto(r.ponto[2], 600.0), "z {}", r.ponto[2]);
}

#[test]
fn trava_sem_ponto_inicial_nao_projeta() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    let estado = EstadoDaInferencia {
        ponto_inicial: None,
        trava: Some(EixoMundo::Z),
        referencia: None,
    };
    let r = capturar_em(&c, &cam, no_mundo(&t, [0.6, 0.6, 0.6]), &estado).expect("captura");
    assert!(!r.projetada);
    assert!(perto3(r.ponto, no_mundo(&t, [0.6, 0.6, 0.6])));
}

#[test]
fn trava_no_eixo_que_nao_e_o_da_face_projeta_a_face_na_reta() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    let inicio = no_mundo(&t, [0.0, 0.0, 0.0]);
    let estado = EstadoDaInferencia {
        ponto_inicial: Some(inicio),
        trava: Some(EixoMundo::X),
        referencia: None,
    };
    // Cursor sobre a face de cima; travado em X, a face cai na reta X que passa pela origem.
    let r = capturar_em(&c, &cam, no_mundo(&t, [0.3, 0.2, 0.6]), &estado).expect("captura");
    assert!(r.projetada);
    assert!(
        perto(r.ponto[1], 0.0) && perto(r.ponto[2], 0.0),
        "{:?}",
        r.ponto
    );
}

#[test]
fn referencia_alinhado_no_eixo_captura_a_linha_ate_o_ponto() {
    let cam = camera_paralela();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    // A referência é o meio da aresta de cima da frente, (0.3, 0, 0.6). Com o eixo Y travado, o alinhado é a reta
    // (0.3, y, 0.6), que corta a face de cima sem seguir nenhuma aresta.
    let referencia = no_mundo(&t, [0.3, 0.0, 0.6]);
    let estado = EstadoDaInferencia {
        ponto_inicial: None,
        trava: Some(EixoMundo::Y),
        referencia: Some(referencia),
    };
    let alvo = no_mundo(&t, [0.3, 0.3, 0.6]);
    let r = capturar_em(&c, &cam, alvo, &estado).expect("captura");
    assert_eq!(r.tipo, TipoCaptura::Alinhado);
    assert!(
        perto(r.ponto[0], referencia[0]) && perto(r.ponto[2], referencia[2]),
        "{:?}",
        r.ponto
    );
    assert!(perto(r.ponto[1], alvo[1]), "y {}", r.ponto[1]);
}

#[test]
fn empate_de_pixel_entre_eixos_vai_para_o_mais_perto_da_camera() {
    // Câmera paralela inclinada: a reta de Z que passa pela referência e a reta de Y caem no mesmo pixel do alvo.
    // Sem trava, o empate é desfeito pela profundidade: a captura é a de Z, que está mais perto da câmera.
    let cam = camera_paralela();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    let referencia = no_mundo(&t, [0.3, 0.0, 0.6]);
    let estado = EstadoDaInferencia {
        ponto_inicial: None,
        trava: None,
        referencia: Some(referencia),
    };
    let alvo = no_mundo(&t, [0.3, 0.3, 0.6]);
    let r = capturar_em(&c, &cam, alvo, &estado).expect("captura");
    assert_eq!(r.tipo, TipoCaptura::Alinhado);
    assert!(
        perto(r.ponto[0], referencia[0]) && perto(r.ponto[1], referencia[1]),
        "fica na reta da referência: {:?}",
        r.ponto
    );
    let dist = |p: V3| {
        let d = [p[0] - cam.olho[0], p[1] - cam.olho[1], p[2] - cam.olho[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    };
    assert!(
        dist(r.ponto) < dist(alvo),
        "o escolhido está mais perto da câmera que o outro empate"
    );
}

#[test]
fn observar_guarda_so_ponta_ou_meio_como_referencia() {
    let mut estado = EstadoDaInferencia::default();
    let captura = |tipo| Captura {
        ponto: [1.0, 2.0, 3.0],
        ponto_objeto: DVec3::ZERO,
        tipo,
        alvo: AlvoDaCaptura::Nenhum,
        distancia_px: 0.0,
        projetada: false,
    };
    estado.observar(&captura(TipoCaptura::Face));
    assert_eq!(estado.referencia, None, "face não vira referência");
    estado.observar(&captura(TipoCaptura::Ponta));
    assert_eq!(estado.referencia, Some([1.0, 2.0, 3.0]));
    estado.observar(&captura(TipoCaptura::Meio));
    assert_eq!(estado.referencia, Some([1.0, 2.0, 3.0]));
}

#[test]
fn corte_retira_o_que_esta_do_outro_lado() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    let v = vertice_em(&c, [0.0, 0.0, 0.6]);
    // Corte horizontal em 300 mm: fica abaixo; o canto de cima (z = 600) é retirado.
    let corte = Some(PlanoDeCorte::horizontal(300.0));
    let r = capturar(
        &contexto(&c, &cam, corte),
        &EstadoDaInferencia::default(),
        px(&cam, no_mundo(&t, [0.0, 0.0, 0.6])),
    );
    assert!(
        r.is_none_or(|r| r.alvo != AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(v))),
        "o canto retirado não conta"
    );
    // O canto de baixo continua.
    let baixo = vertice_em(&c, [0.0, 0.0, 0.0]);
    let r = capturar(
        &contexto(&c, &cam, corte),
        &EstadoDaInferencia::default(),
        px(&cam, no_mundo(&t, [0.0, 0.0, 0.0])),
    )
    .expect("captura");
    assert_eq!(r.alvo, AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(baixo)));
}

#[test]
fn estavel_cursor_parado_mesma_resposta() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    let estado = EstadoDaInferencia::default();
    let p = px(&cam, no_mundo(&t, [0.3, 0.0, 0.6]));
    let primeira = capturar(&contexto(&c, &cam, None), &estado, p);
    for _ in 0..20 {
        assert_eq!(capturar(&contexto(&c, &cam, None), &estado, p), primeira);
    }
}

#[test]
fn modelo_vazio_e_camera_degenerada_nao_dao_panico() {
    let cam = camera_perspectiva();
    let vazio = Cenario {
        cena: CenaVista::vazia(),
        t: Transformacao::translacao(0.0, 0.0, 0.0),
        id: 1,
        alvos: AlvosLivres::default(),
    };
    let r = capturar(
        &contexto(&vazio, &cam, None),
        &EstadoDaInferencia::default(),
        (400.0, 300.0),
    );
    // Sem nada na cena, o que sobra é o piso.
    assert!(r.is_none_or(|r| r.tipo == TipoCaptura::Piso));
    // Câmera degenerada: olho igual ao alvo.
    let mut ruim = camera_perspectiva();
    ruim.alvo = ruim.olho;
    let c = cenario(Transformacao::translacao(0.0, 0.0, 0.0));
    let _ = capturar(
        &contexto(&c, &ruim, None),
        &EstadoDaInferencia::default(),
        (400.0, 300.0),
    );
}

#[test]
fn escolha_do_objeto_girado_pela_malha_certa() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(100.0, 50.0, 0.0).compor(&Transformacao::rotacao_z(30.0));
    let c = cenario(t);
    let v = vertice_em(&c, [0.6, 0.0, 0.6]);
    assert_eq!(
        escolher(
            &contexto(&c, &cam, None),
            px(&cam, no_mundo(&t, [0.6, 0.0, 0.6]))
        ),
        Escolha::Alvo(AlvoRef::Vertice(v))
    );
    // A ponto de objeto de uma captura de mundo é a inversa da transformação.
    let p = no_mundo(&t, [0.2, 0.4, 0.1]);
    let local = ponto_objeto_de_mundo(&t, p);
    assert!(
        perto(local.x, 0.2) && perto(local.y, 0.4) && perto(local.z, 0.1),
        "{local:?}"
    );
}

#[test]
fn nivel_elevado_mantem_a_base_na_cota() {
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 2800.0);
    let c = cenario(t);
    let v = vertice_em(&c, [0.0, 0.0, 0.0]);
    let r = capturar_em(
        &c,
        &cam,
        no_mundo(&t, [0.0, 0.0, 0.0]),
        &EstadoDaInferencia::default(),
    )
    .expect("captura");
    assert_eq!(r.alvo, AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(v)));
    assert!(perto(r.ponto[2], 2800.0));
}

#[test]
fn ponta_de_medida_nao_redonda_volta_bit_a_bit() {
    // Caixa de 611,123456789 mm: as pontas em metros não são múltiplos de 1e-6. Arredondar a ponta muda os bits.
    let g = caixa_em_mm([611.123_456_789, 600.0, 600.0]).expect("caixa");
    let m = de_geometria(&g).expect("abre").0;
    let alvos = AlvosLivres::de_modelo(&m);
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let mut cena = CenaVista::vazia();
    let id = por_modelo(&mut cena, &m, t);
    let c = Cenario { cena, t, id, alvos };
    let cam = camera_perspectiva();
    let v = c
        .alvos
        .vertices
        .iter()
        .find(|v| v.ponto.x > 0.6 && v.ponto.y == 0.0 && v.ponto.z == 0.6)
        .expect("canto de frente, de cima, da medida não redonda")
        .clone();
    let r = capturar_em(
        &c,
        &cam,
        no_mundo(&t, v.ponto.to_array()),
        &EstadoDaInferencia::default(),
    )
    .expect("captura");
    assert_eq!(r.tipo, TipoCaptura::Ponta);
    assert_eq!(r.alvo, AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(v.id)));
    for (x, y) in r.ponto_objeto.to_array().iter().zip(v.ponto.to_array()) {
        assert_eq!(
            x.to_bits(),
            y.to_bits(),
            "a ponta de medida não redonda volta bit a bit"
        );
    }
}

#[test]
fn trava_descarta_os_outros_eixos() {
    // Trava X: o cursor sobre a reta do eixo Y (que passa pelo ponto inicial) não captura eixo Y. A captura é o que
    // mais responde ao X travado (aqui, a face ou o piso, projetados na reta X).
    let cam = camera_perspectiva();
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let c = cenario(t);
    let inicio = no_mundo(&t, [0.3, -0.5, 0.3]);
    let estado = EstadoDaInferencia {
        ponto_inicial: Some(inicio),
        trava: Some(EixoMundo::X),
        referencia: None,
    };
    let dir_y = direcao_do_eixo(&t, EixoMundo::Y);
    let sobre = [
        inicio[0] + dir_y[0] * 250.0,
        inicio[1] + dir_y[1] * 250.0,
        inicio[2] + dir_y[2] * 250.0,
    ];
    let r = capturar_em(&c, &cam, sobre, &estado).expect("captura");
    assert!(
        !matches!(
            r.tipo,
            TipoCaptura::Eixo(EixoMundo::Y) | TipoCaptura::Eixo(EixoMundo::Z)
        ),
        "{:?}",
        r.tipo
    );
    assert!(r.projetada || matches!(r.tipo, TipoCaptura::Eixo(EixoMundo::X)));
}

/// Varre uma grade de cursores pela vista: a captura e a escolha não dão pânico, e o ponto capturado é finito (sem
/// NaN). Devolve quantas capturas existem, para o teste dizer se algo foi visto.
fn varrer_sem_nan(c: &Cenario, cam: &CameraVista, estado: &EstadoDaInferencia) -> usize {
    let ctx = contexto(c, cam, None);
    let mut com_captura = 0;
    for ix in 0..24 {
        for iy in 0..18 {
            let cursor = (ix as f64 * L / 23.0, iy as f64 * A / 17.0);
            if let Some(r) = capturar(&ctx, estado, cursor) {
                assert!(
                    r.ponto.iter().all(|v| v.is_finite()),
                    "ponto finito em {cursor:?}: {:?}",
                    r.ponto
                );
                assert!(
                    r.ponto_objeto.is_finite(),
                    "ponto do objeto finito em {cursor:?}"
                );
                com_captura += 1;
            }
            // A escolha do clique passa pela mesma geometria: não pode dar pânico nem ficar sem resposta.
            let _ = escolher(&ctx, cursor);
        }
    }
    com_captura
}

#[test]
fn raio_paralelo_ao_eixo_com_trava_nao_da_nan() {
    // Olho em cima do objeto, olhando para baixo: o raio do centro é paralelo ao eixo Z do objeto (a reta da trava).
    let c = cenario(Transformacao::translacao(0.0, 0.0, 0.0));
    let mut cam = camera_perspectiva();
    cam.olho = [300.0, 300.0, 4000.0];
    cam.alvo = [300.0, 300.0, 0.0];
    let estado = EstadoDaInferencia {
        ponto_inicial: Some([0.0, 0.0, 0.0]),
        trava: Some(EixoMundo::Z),
        referencia: Some([0.0, 0.0, 600.0]),
    };
    let com = varrer_sem_nan(&c, &cam, &estado);
    assert!(com > 0, "a varredura pegou alguma captura: {com}");
    // Com a câmera paralela olhando de cima, a reta do eixo Z é um ponto na tela: também não dá nada estranho.
    let mut paralela = camera_paralela();
    paralela.olho = [300.0, 300.0, 4000.0];
    paralela.alvo = [300.0, 300.0, 0.0];
    varrer_sem_nan(&c, &paralela, &estado);
}

#[test]
fn objeto_atras_da_camera_nao_da_panico_nem_nan() {
    // A câmera está no lado de +Y olhando para +Y: o objeto (y de 0 a 600) fica atrás dela.
    let c = cenario(Transformacao::translacao(0.0, 0.0, 0.0));
    let mut cam = camera_perspectiva();
    cam.olho = [300.0, 2000.0, 300.0];
    cam.alvo = [300.0, 3000.0, 300.0];
    let estado = EstadoDaInferencia {
        ponto_inicial: Some([0.0, 0.0, 0.0]),
        trava: Some(EixoMundo::X),
        referencia: None,
    };
    varrer_sem_nan(&c, &cam, &estado);
    let mut paralela = camera_paralela();
    paralela.olho = [300.0, 2000.0, 300.0];
    paralela.alvo = [300.0, 3000.0, 300.0];
    varrer_sem_nan(&c, &paralela, &estado);
}

#[test]
fn olhar_rasante_nao_da_nan() {
    // A câmera quase deitada: o olhar sai quase paralelo ao piso e aos eixos horizontais do objeto.
    let c = cenario(Transformacao::translacao(0.0, 0.0, 0.0));
    let mut cam = camera_perspectiva();
    cam.olho = [300.0, -4000.0, 1.0];
    cam.alvo = [300.0, 300.0, 0.5];
    let estado = EstadoDaInferencia {
        ponto_inicial: Some([0.0, 0.0, 0.0]),
        trava: None,
        referencia: Some([600.0, 0.0, 0.0]),
    };
    let com = varrer_sem_nan(&c, &cam, &estado);
    assert!(com > 0, "a varredura pegou alguma captura: {com}");
}

/// Gira e posta duas caixas encostadas, com cantos coincidentes (como dois móveis encostados), e pede a ponta do objeto
/// em edição pelo cursor. A captura tem de ser do objeto em edição, bit a bit no vértice dele, em qualquer caso.
#[test]
fn empate_de_ponta_com_vizinho_encostado_ganha_o_objeto_em_edicao() {
    let mut semente: u64 = 77;
    let mut aleatorio = |a: f64, b: f64| {
        semente ^= semente << 13;
        semente ^= semente >> 7;
        semente ^= semente << 17;
        a + (b - a) * ((semente >> 11) as f64 / (1u64 << 53) as f64)
    };
    let l = [600.1, 450.3, 720.7];
    let m = de_geometria(&caixa_em_mm(l).expect("caixa"))
        .expect("abre")
        .0;
    let (mut total, mut do_vizinho, mut bits_diferentes) = (0, 0, 0);
    for _ in 0..300 {
        // Giro em torno de Z (graus) e posição; o vizinho é a mesma caixa, virada de costas e encostada do lado +X.
        let giro = |graus: f64, tr: [f64; 3]| {
            let (sn, cs) = graus.to_radians().sin_cos();
            Transformacao {
                translacao: tr,
                rotacao: [[cs, -sn, 0.0], [sn, cs, 0.0], [0.0, 0.0, 1.0]],
            }
        };
        let ang = aleatorio(0.0, 360.0);
        let t = giro(
            ang,
            [
                aleatorio(-9000.0, 9000.0),
                aleatorio(-9000.0, 9000.0),
                aleatorio(0.0, 3000.0),
            ],
        );
        let mut t2 = giro(ang + 180.0, [0.0; 3]);
        t2.translacao = t.aplicar([2.0 * l[0], l[1], 0.0]);
        let mut cena = CenaVista::vazia();
        let id = por_modelo(&mut cena, &m, t);
        por_modelo(&mut cena, &m, t2);
        let alvos = AlvosLivres::de_modelo(&m);
        let c = Cenario { cena, t, id, alvos };
        let alvo = t.aplicar([l[0], l[1] / 2.0, l[2] / 2.0]);
        let olho = [
            alvo[0] + aleatorio(-3000.0, 3000.0),
            alvo[1] + aleatorio(-3000.0, 3000.0),
            alvo[2] + aleatorio(500.0, 3000.0),
        ];
        let cam = CameraVista {
            olho,
            alvo,
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 50_000.0,
        };
        let v = c
            .alvos
            .vertices
            .iter()
            .find(|v| v.ponto.x > 0.5 && v.ponto.z > 0.5)
            .expect("vértice");
        let p = no_mundo(&t, [v.ponto.x, v.ponto.y, v.ponto.z]);
        let Some((x, y, _)) = cam.projetar(p, L, A) else {
            continue;
        };
        let ctx = contexto(&c, &cam, None);
        let Some(cap) = capturar(&ctx, &EstadoDaInferencia::default(), (x + 1.0, y + 1.0)) else {
            continue;
        };
        if cap.tipo != TipoCaptura::Ponta {
            continue;
        }
        total += 1;
        if matches!(cap.alvo, AlvoDaCaptura::OutroObjeto(_)) {
            do_vizinho += 1;
        }
        if cap.ponto_objeto.to_array().map(f64::to_bits) != v.ponto.to_array().map(f64::to_bits) {
            bits_diferentes += 1;
        }
    }
    assert!(total > 100, "pontas capturadas: {total}");
    assert_eq!(
        do_vizinho, 0,
        "o vizinho encostado não ganha a ponta do objeto em edição"
    );
    assert_eq!(bits_diferentes, 0, "a ponta é a do núcleo bit a bit");
}

/// O raio (origem e direção) toca a caixa `[min, max]`? Método das lâminas.
fn raio_toca_a_caixa(origem: V3, dir: V3, min: V3, max: V3) -> bool {
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for k in 0..3 {
        if dir[k].abs() < 1e-12 {
            if origem[k] < min[k] || origem[k] > max[k] {
                return false;
            }
            continue;
        }
        let (a, b) = ((min[k] - origem[k]) / dir[k], (max[k] - origem[k]) / dir[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return false;
        }
    }
    true
}

#[test]
fn trava_em_z_com_parede_atras_a_previa_fica_do_lado_que_o_cursor_esta_na_tela() {
    // N3: a caixa encostada numa parede de 2700 mm atrás dela, trava em Z a partir do canto de cima da frente. A parede
    // é vertical, então a altura do toque não diz onde parar: a prévia tem de ficar do lado em que o cursor está na tela
    // (o mesmo lado em que o valor digitado vai). Só os cursores cujo raio acerta a parede por cima da caixa.
    let cam = CameraVista {
        olho: [3300.0, -2700.0, 3000.0],
        alvo: [300.0, 300.0, 300.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 10.0,
        longe: 50_000.0,
    };
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let mut c = cenario(t);
    parede(&mut c.cena, -3000.0, 600.0, 0.0, 8000.0, 150.0, 2700.0);
    let p0 = no_mundo(&t, [0.6, 0.0, 0.6]);
    let (x0, y0) = px(&cam, p0);
    let mut com_previa = 0usize;
    for sinal in [1.0, -1.0] {
        for dx in -10..=10 {
            for k in 1..=60 {
                let cursor = (x0 + dx as f64 * 5.0, y0 - sinal * k as f64 * 4.0);
                // O raio tem de acertar a parede (y = 600, z até 2700, x entre -3000 e 5000) sem tocar a caixa.
                let raio = cam.raio_do_pixel(cursor.0, cursor.1, L, A).expect("raio");
                let t_parede = (600.0 - cam.olho[1]) / raio.direcao[1];
                let z_parede = cam.olho[2] + raio.direcao[2] * t_parede;
                let x_parede = cam.olho[0] + raio.direcao[0] * t_parede;
                let na_parede = (0.0..=2700.0).contains(&z_parede)
                    && (-3000.0..=5000.0).contains(&x_parede)
                    && !raio_toca_a_caixa(cam.olho, raio.direcao, [0.0; 3], [600.0; 3]);
                if !na_parede {
                    continue;
                }
                let estado = EstadoDaInferencia {
                    ponto_inicial: Some(p0),
                    trava: Some(EixoMundo::Z),
                    referencia: None,
                };
                let Some(cap) = capturar(&contexto(&c, &cam, None), &estado, cursor) else {
                    continue;
                };
                com_previa += 1;
                let dz = cap.ponto[2] - p0[2];
                // Zero é aceito: a aresta do próprio canto dá z igual ao do ponto inicial. O que não pode é o lado errado.
                assert!(
                    dz * sinal >= -1e-6,
                    "cursor {} px {} do ponto inicial na tela (dx {dx}, k {k}): a prévia foi a z={:.1} ({:?}, projetada {})",
                    k * 4,
                    if sinal > 0.0 { "acima" } else { "abaixo" },
                    cap.ponto[2],
                    cap.tipo,
                    cap.projetada
                );
            }
        }
    }
    assert!(
        com_previa >= 60,
        "capturas com o raio na parede: {com_previa}"
    );
}
