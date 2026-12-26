//! Quem está sob o cursor, com grupo (contrato G3a): `RegraDeGrupo::Fechados` e `Aberto(P)` com caixas de 600 mm
//! inventadas, em câmera fixa. Cada caso confere o alvo que a regra devolve.

use editor::escolha::{Escolha, RegraDeGrupo, escolher_com_captura, escolher_com_regra};
use editor::inferencia::{AlvoDaCaptura, Captura, Contexto, TipoCaptura};
use modelo::{Id, ObjetoLivre, Projecao, Transformacao};
use modelo_livre::agrupar::desagrupar;
use modelo_livre::{AlvoRef, AlvosLivres, DVec3, ModeloLivre, desenho, malha_do_modelo, puxar};
use vista3d::matematica::V3;
use vista3d::{CameraVista, CenaVista, MalhaMundo, PlanoDeCorte, ReferenciaObjeto};

const L: f64 = 1000.0;
const A: f64 = 800.0;

type Par = (Escolha, Option<Captura>);
type Assinatura = (Escolha, Option<(V3, TipoCaptura, AlvoDaCaptura, f64)>);

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Ponto em metros, como mm no mundo (a cena está em mm).
fn mm(x: f64, y: f64, z: f64) -> V3 {
    [x * 1000.0, y * 1000.0, z * 1000.0]
}

/// Uma caixa de 600 mm no ponto `o`, solta na raiz (o mesmo jeito de `caixa_solta` em `grupos_livres.rs`).
fn caixa_solta(m: &mut ModeloLivre, o: DVec3) {
    let r = [
        o,
        o + v(0.6, 0.0, 0.0),
        o + v(0.6, 0.6, 0.0),
        o + v(0.0, 0.6, 0.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, r, None)
        .expect("retângulo da caixa")
        .faces[0];
    let sinal = m.modelo().normal(f).z.signum();
    puxar::puxar(m, f, 0.6 * sinal, None).expect("caixa");
}

/// Uma caixa de 600 mm como grupo automático (peça). Devolve o id do grupo.
fn peca(m: &mut ModeloLivre, o: DVec3) -> u32 {
    let antes: std::collections::BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    caixa_solta(m, o);
    let novas: Vec<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    m.operar(None, |x| x.group(&novas, "Peça".to_string()))
        .expect("peça")
}

/// Põe `ids` (grupos de peça) dentro de um grupo do usuário novo.
fn agrupar_em(m: &mut ModeloLivre, ids: &[u32]) -> u32 {
    m.operar(None, |x| x.group(ids, "Conjunto".to_string()))
        .expect("grupo do usuário")
}

/// Uma caixa dentro de um grupo do usuário próprio. Devolve o id desse grupo.
fn grupo_de_caixa(m: &mut ModeloLivre, o: DVec3) -> u32 {
    let p = peca(m, o);
    agrupar_em(m, &[p])
}

/// Modelo de duas caixas encostadas (A em x 0, B em x 0,6 m), cada uma no próprio grupo. `trocada` cria B antes.
/// Devolve o modelo e os grupos de A e de B.
fn modelo_encostados(trocada: bool) -> (ModeloLivre, u32, u32) {
    let mut m = ModeloLivre::novo();
    if trocada {
        let pb = grupo_de_caixa(&mut m, v(0.6, 0.0, 0.0));
        let pa = grupo_de_caixa(&mut m, v(0.0, 0.0, 0.0));
        (m, pa, pb)
    } else {
        let pa = grupo_de_caixa(&mut m, v(0.0, 0.0, 0.0));
        let pb = grupo_de_caixa(&mut m, v(0.6, 0.0, 0.0));
        (m, pa, pb)
    }
}

/// Duas caixas no grupo P (em x 0 e x 2 m) e uma caixa comum (em x 4 m). Devolve o modelo e o grupo P.
fn modelo_t1() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, b]);
    caixa_solta(&mut m, v(4.0, 0.0, 0.0));
    (m, p)
}

/// A cena com o modelo livre inteiro, como objeto em edição de id `id`.
struct Cena {
    cena: CenaVista,
    t: Transformacao,
    id: u32,
    alvos: AlvosLivres,
}

fn cena_de(m: &ModeloLivre) -> Cena {
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let malha = malha_do_modelo(m);
    let mut sopa = Vec::new();
    for tri in &malha.triangulos {
        let vs = tri.vertices.map(|i| t.aplicar(malha.vertices[i as usize]));
        sopa.push((vs, [190, 192, 200, 255]));
    }
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar(
        ReferenciaObjeto::ModeloLivre {
            objeto: Id::<ObjetoLivre>::novo(),
        },
        "Caixa".into(),
        MalhaMundo::de_sopa(sopa),
    );
    Cena {
        cena,
        t,
        id,
        alvos: AlvosLivres::de_modelo(m),
    }
}

fn ctx<'a>(c: &'a Cena, cam: &'a CameraVista, corte: Option<PlanoDeCorte>) -> Contexto<'a> {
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

fn sob(c: &Cena, cam: &CameraVista, regra: RegraDeGrupo, cursor: (f64, f64)) -> Par {
    escolher_com_regra(&ctx(c, cam, None), regra, cursor)
}

fn px(cam: &CameraVista, p: V3) -> (f64, f64) {
    let (x, y, _) = cam.projetar(p, L, A).expect("o ponto é visível");
    (x, y)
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

/// Vista de cima, paralela: a aresta comum de duas caixas encostadas aparece como uma linha só.
fn camera_topo() -> CameraVista {
    CameraVista {
        olho: [300.0, 300.0, 5000.0],
        alvo: [300.0, 300.0, 0.0],
        cima: [0.0, 1.0, 0.0],
        projecao: Projecao::Ortogonal { altura: 2000.0 },
        perto: -10_000.0,
        longe: 20_000.0,
    }
}

/// Sorteio de semente fixa (xorshift), para os cursores dos testes de muitos pontos.
struct Sorteio(u64);

impl Sorteio {
    /// Um número entre 0 e 1.
    fn prox(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn assinatura((e, cap): Par) -> Assinatura {
    (e, cap.map(|k| (k.ponto, k.tipo, k.alvo, k.distancia_px)))
}

#[test]
fn t1_fechados_pega_o_grupo_inteiro_e_o_comum_fica_comum() {
    let (m, p) = modelo_t1();
    let c = cena_de(&m);
    let cam = camera_perspectiva();
    // Face, aresta e ponta de dentro do grupo dão o grupo, com captura de face.
    for ponto in [mm(0.3, 0.3, 0.6), mm(0.3, 0.0, 0.6), mm(0.0, 0.0, 0.6)] {
        let (e, cap) = sob(&c, &cam, RegraDeGrupo::Fechados, px(&cam, ponto));
        assert_eq!(
            e,
            Escolha::Alvo(AlvoRef::Grupo(p)),
            "no grupo, em {ponto:?}"
        );
        assert_eq!(cap.map(|k| k.tipo), Some(TipoCaptura::Face));
    }
    // A caixa comum dá a face, a aresta e a ponta dela.
    let (e, _) = sob(
        &c,
        &cam,
        RegraDeGrupo::Fechados,
        px(&cam, mm(4.3, 0.3, 0.6)),
    );
    assert!(matches!(e, Escolha::Alvo(AlvoRef::Face(_))), "{e:?}");
    let (e, _) = sob(
        &c,
        &cam,
        RegraDeGrupo::Fechados,
        px(&cam, mm(4.3, 0.0, 0.6)),
    );
    assert!(matches!(e, Escolha::Alvo(AlvoRef::Aresta(_))), "{e:?}");
    let (e, _) = sob(
        &c,
        &cam,
        RegraDeGrupo::Fechados,
        px(&cam, mm(4.0, 0.0, 0.6)),
    );
    assert!(matches!(e, Escolha::Alvo(AlvoRef::Vertice(_))), "{e:?}");
    // Aberto(P): as mesmas posições dão as peças do grupo, nunca o grupo.
    let (e, _) = sob(
        &c,
        &cam,
        RegraDeGrupo::Aberto(p),
        px(&cam, mm(0.3, 0.3, 0.6)),
    );
    assert!(matches!(e, Escolha::Alvo(AlvoRef::Face(_))), "{e:?}");
    let (e, _) = sob(
        &c,
        &cam,
        RegraDeGrupo::Aberto(p),
        px(&cam, mm(0.3, 0.0, 0.6)),
    );
    assert!(matches!(e, Escolha::Alvo(AlvoRef::Aresta(_))), "{e:?}");
    let (e, _) = sob(
        &c,
        &cam,
        RegraDeGrupo::Aberto(p),
        px(&cam, mm(0.0, 0.0, 0.6)),
    );
    assert!(matches!(e, Escolha::Alvo(AlvoRef::Vertice(_))), "{e:?}");
}

#[test]
fn t2_encostados_o_lado_do_cursor_escolhe_o_grupo_dele() {
    for trocada in [false, true] {
        let (m, pa, pb) = modelo_encostados(trocada);
        let c = cena_de(&m);
        let cam = camera_topo();
        let aresta = px(&cam, mm(0.6, 0.3, 0.6));
        let (esq, _) = sob(&c, &cam, RegraDeGrupo::Fechados, (aresta.0 - 2.0, aresta.1));
        assert_eq!(
            esq,
            Escolha::Alvo(AlvoRef::Grupo(pa)),
            "lado de A, trocada={trocada}"
        );
        let (dir, _) = sob(&c, &cam, RegraDeGrupo::Fechados, (aresta.0 + 2.0, aresta.1));
        assert_eq!(
            dir,
            Escolha::Alvo(AlvoRef::Grupo(pb)),
            "lado de B, trocada={trocada}"
        );
    }
}

/// Um grupo de uma caixa (A, em x 0) e uma caixa comum (em x 0,6 m), com a ordem de criação dada por `comum_primeiro`
/// (a ordem muda os ids, e o desempate tem de valer nas duas). A comum é uma peça (grupo automático): solta, ela e a
/// caixa de A dividiriam as pontas ao nascer. Devolve o modelo e o grupo de A.
fn modelo_grupo_e_comum(comum_primeiro: bool) -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    if comum_primeiro {
        peca(&mut m, v(0.6, 0.0, 0.0));
        let pa = grupo_de_caixa(&mut m, v(0.0, 0.0, 0.0));
        (m, pa)
    } else {
        let pa = grupo_de_caixa(&mut m, v(0.0, 0.0, 0.0));
        peca(&mut m, v(0.6, 0.0, 0.0));
        (m, pa)
    }
}

#[test]
fn t2b_encostado_numa_caixa_comum_o_lado_do_cursor_escolhe_o_dono_da_face() {
    for comum_primeiro in [false, true] {
        let (m, pa) = modelo_grupo_e_comum(comum_primeiro);
        let c = cena_de(&m);
        let cam = camera_topo();
        let aresta = px(&cam, mm(0.6, 0.3, 0.6));
        // Do lado do grupo: o grupo de A.
        let (esq, _) = sob(&c, &cam, RegraDeGrupo::Fechados, (aresta.0 - 2.0, aresta.1));
        assert_eq!(
            esq,
            Escolha::Alvo(AlvoRef::Grupo(pa)),
            "lado do grupo, comum_primeiro={comum_primeiro}"
        );
        // Do lado da caixa comum, a 2 px da aresta comum: a aresta da caixa comum (aresta ganha de face), sem grupo.
        let (dir, _) = sob(&c, &cam, RegraDeGrupo::Fechados, (aresta.0 + 2.0, aresta.1));
        match dir {
            Escolha::Alvo(a @ AlvoRef::Aresta(_)) => assert_eq!(
                c.alvos.grupo_de_cima(a),
                None,
                "a aresta é da caixa comum, comum_primeiro={comum_primeiro}"
            ),
            outro => panic!(
                "lado da caixa comum, comum_primeiro={comum_primeiro}: esperava a aresta dela, veio {outro:?}"
            ),
        }
    }
}

#[test]
fn t3_aberto_so_escolhe_o_que_e_do_grupo_aberto() {
    for trocada in [false, true] {
        let (m, pa, pb) = modelo_encostados(trocada);
        let c = cena_de(&m);
        let cam = camera_topo();
        let regra = RegraDeGrupo::Aberto(pa);
        let aresta = px(&cam, mm(0.6, 0.3, 0.6));
        // Na aresta comum, a até 2 px dos dois lados: a aresta de P.
        for dx in [-2.0, 2.0] {
            let (e, _) = sob(&c, &cam, regra, (aresta.0 + dx, aresta.1));
            match e {
                Escolha::Alvo(a @ AlvoRef::Aresta(_)) => {
                    assert_eq!(c.alvos.grupo_de_cima(a), Some(pa), "aresta de P, dx={dx}");
                }
                outro => panic!("esperava a aresta de P, veio {outro:?}"),
            }
        }
        // No meio da face do vizinho: fora.
        let (e, _) = sob(&c, &cam, regra, px(&cam, mm(0.9, 0.3, 0.6)));
        assert!(
            matches!(e, Escolha::Fora(a @ AlvoRef::Face(_)) if c.alvos.grupo_de_cima(a) == Some(pb)),
            "{e:?}"
        );
        // No meio de uma face de P: a face.
        let (e, _) = sob(&c, &cam, regra, px(&cam, mm(0.3, 0.3, 0.6)));
        assert!(
            matches!(e, Escolha::Alvo(a @ AlvoRef::Face(_)) if c.alvos.grupo_de_cima(a) == Some(pa)),
            "{e:?}"
        );
        // Na aresta de fora do vizinho, com o cursor 3 px para fora da silhueta: fora.
        let borda = px(&cam, mm(1.2, 0.3, 0.6));
        let (e, _) = sob(&c, &cam, regra, (borda.0 + 3.0, borda.1));
        assert!(
            matches!(e, Escolha::Fora(a @ AlvoRef::Aresta(_)) if c.alvos.grupo_de_cima(a) == Some(pb)),
            "{e:?}"
        );
        // Longe de tudo: nada.
        let (e, _) = sob(&c, &cam, regra, (50.0, 50.0));
        assert_eq!(e, Escolha::Nada);
    }
}

#[test]
fn t4_face_solta_sobre_o_grupo_fechado_ganha_em_200_cursores() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    agrupar_em(&mut m, &[a]);
    // Retângulo solto de 0,3 x 0,3 m, coplanar com a face de cima da caixa do grupo (z = 0,6 m).
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            v(0.2, 0.2, 0.6),
            v(0.5, 0.2, 0.6),
            v(0.5, 0.5, 0.6),
            v(0.2, 0.5, 0.6),
        ],
        None,
    )
    .expect("retângulo solto");
    let c = cena_de(&m);
    let solta = c
        .alvos
        .faces
        .iter()
        .find(|f| f.grupo.is_none() && (f.area_m2 - 0.09).abs() < 1e-6)
        .map(|f| f.id)
        .expect("a face solta de 0,3 x 0,3 m");
    // Margem de 60 mm das bordas, para não cair em ponta nem em aresta.
    let mut rng = Sorteio(0x9E37_79B9_7F4A_7C15);
    for cam in [camera_perspectiva(), camera_paralela()] {
        for _ in 0..200 {
            let x = 0.26 + 0.18 * rng.prox();
            let y = 0.26 + 0.18 * rng.prox();
            let cursor = px(&cam, mm(x, y, 0.6));
            let (e, _) = sob(&c, &cam, RegraDeGrupo::Fechados, cursor);
            assert_eq!(e, Escolha::Alvo(AlvoRef::Face(solta)), "em ({x}, {y}) m");
        }
    }
}

#[test]
fn t5_tampa_do_corte_tapa_com_e_sem_grupo() {
    let (m, pa, _pb) = modelo_encostados(false);
    let c = cena_de(&m);
    let cam = camera_topo();
    let cursor = px(&cam, mm(0.3, 0.3, 0.0));
    let com_corte = || Some(PlanoDeCorte::horizontal(300.0));
    let (e, _) = escolher_com_regra(&ctx(&c, &cam, com_corte()), RegraDeGrupo::Fechados, cursor);
    assert_eq!(e, Escolha::Tampa);
    let (e, _) = escolher_com_regra(
        &ctx(&c, &cam, com_corte()),
        RegraDeGrupo::Aberto(pa),
        cursor,
    );
    assert_eq!(e, Escolha::Tampa);
    // Sem grupo nenhum, a tampa do corte também aparece como Tampa.
    let mut so = ModeloLivre::novo();
    caixa_solta(&mut so, v(0.0, 0.0, 0.0));
    let c3 = cena_de(&so);
    let (e, _) = escolher_com_regra(&ctx(&c3, &cam, com_corte()), RegraDeGrupo::Fechados, cursor);
    assert_eq!(e, Escolha::Tampa);
}

#[test]
fn t6_sem_regra_e_fechados_e_sem_grupo_fechados_da_o_mesmo_que_o_grupo_aberto() {
    let (m, _p) = modelo_t1();
    let c = cena_de(&m);
    let cam = camera_perspectiva();
    let mut rng = Sorteio(0x2545_F491_4F6C_DD1D);
    for _ in 0..100 {
        let cursor = (rng.prox() * L, rng.prox() * A);
        let antes = escolher_com_captura(&ctx(&c, &cam, None), cursor);
        let depois = escolher_com_regra(&ctx(&c, &cam, None), RegraDeGrupo::Fechados, cursor);
        assert_eq!(assinatura(antes), assinatura(depois), "em {cursor:?}");
    }
    // Dois caminhos de código: o grupo aberto em `com`, e o mesmo modelo sem o grupo (`sem`) pelo grupo fechado.
    let mut com = ModeloLivre::novo();
    let a = peca(&mut com, v(0.0, 0.0, 0.0));
    let b = peca(&mut com, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut com, &[a, b]);
    let mut sem = com.clone();
    desagrupar(&mut sem, &[p], None).unwrap();
    let c_com = cena_de(&com);
    let c_sem = cena_de(&sem);
    let mut com_alvo = 0;
    for _ in 0..400 {
        let cursor = (rng.prox() * L, rng.prox() * A);
        let fechados = sob(&c_sem, &cam, RegraDeGrupo::Fechados, cursor);
        let aberto = sob(&c_com, &cam, RegraDeGrupo::Aberto(p), cursor);
        if matches!(fechados.0, Escolha::Alvo(_)) {
            com_alvo += 1;
        }
        assert_eq!(assinatura(fechados), assinatura(aberto), "em {cursor:?}");
    }
    assert!(
        com_alvo >= 10,
        "só {com_alvo} de 400 cursores acertaram uma peça"
    );
}
