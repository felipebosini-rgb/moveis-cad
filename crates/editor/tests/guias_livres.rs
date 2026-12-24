//! Linhas-guia e pontos-guia no modo de edição do modelo livre (2D, PR 1): a captura (A4), o que o desenho e o Puxar
//! fazem com elas (A5 e as provas 2 a 6 do A6). As guias são criadas com `modelo_livre::guias` (o PR 2 é que as cria pela
//! tela). A caixa é de 600 x 560 x 720 mm, com canto em (0, 0, 0) no sistema do objeto.

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};
use editor::inferencia::{
    AlvoDaCaptura, Captura, Contexto, EstadoDaInferencia, TipoCaptura, capturar, mundo_de_metros,
};
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Projecao, Transformacao};
use modelo_livre::guias::{criar_linha_guia, criar_ponto_guia, guias};
use modelo_livre::{
    AlvosLivres, DVec3, ModeloLivre, caixa_em_mm, de_geometria, malha_do_modelo, para_geometria,
};
use vista3d::matematica::V3;
use vista3d::{CameraVista, CenaVista, MalhaMundo, ReferenciaObjeto};

const L: f64 = 1000.0;
const A: f64 = 800.0;
const LADOS: [f64; 3] = [600.0, 560.0, 720.0];
const COR_DA_GUIA: [u8; 4] = [230, 120, 0, 255];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// A caixa com as guias que `criar` põe nela (o modelo é o que o editor abre).
fn caixa_com(criar: impl FnOnce(&mut ModeloLivre)) -> ModeloLivre {
    let mut m = de_geometria(&caixa_em_mm(LADOS).expect("caixa"))
        .expect("abre")
        .0;
    criar(&mut m);
    m
}

/// As duas linhas-guia que se cruzam no topo em (x = 150 mm, y = 100 mm): uma em X a 100 mm da frente e uma em Y a
/// 150 mm do lado esquerdo, com o topo em z = 720 mm.
fn cruzamento_do_topo(m: &mut ModeloLivre) {
    criar_linha_guia(m, v(0.0, 0.10, 0.72), v(1.0, 0.0, 0.0)).expect("X");
    criar_linha_guia(m, v(0.15, 0.0, 0.72), v(0.0, 1.0, 0.0)).expect("Y");
}

struct Cena {
    cena: CenaVista,
    t: Transformacao,
    id: u32,
    alvos: AlvosLivres,
}

fn por_modelo(cena: &mut CenaVista, m: &ModeloLivre, t: Transformacao) -> u32 {
    let malha = malha_do_modelo(m);
    let mut sopa = Vec::new();
    for tri in &malha.triangulos {
        let p = tri.vertices.map(|i| t.aplicar(malha.vertices[i as usize]));
        sopa.push((p, [190, 192, 200, 255]));
    }
    cena.adicionar(
        ReferenciaObjeto::ModeloLivre {
            objeto: Id::<ObjetoLivre>::novo(),
        },
        "Caixa".into(),
        MalhaMundo::de_sopa(sopa),
    )
}

fn cena_de(t: Transformacao, m: &ModeloLivre) -> Cena {
    let alvos = AlvosLivres::de_modelo(m);
    let mut cena = CenaVista::vazia();
    let id = por_modelo(&mut cena, m, t);
    Cena { cena, t, id, alvos }
}

/// Câmera de cima, olhando para baixo (a caixa e o topo inteiros).
fn camera_de_cima() -> CameraVista {
    CameraVista {
        olho: [300.0, 280.0, 3000.0],
        alvo: [300.0, 280.0, 0.0],
        cima: [0.0, 1.0, 0.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 10.0,
        longe: 50_000.0,
    }
}

/// Câmera de frente, da face de y mínimo.
fn camera_de_frente() -> CameraVista {
    CameraVista {
        olho: [300.0, -3000.0, 360.0],
        alvo: [300.0, 280.0, 360.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 10.0,
        longe: 50_000.0,
    }
}

fn pixel(cam: &CameraVista, p: V3) -> (f64, f64) {
    let (x, y, _) = cam.projetar(p, L, A).expect("o ponto é visível");
    (x, y)
}

fn capturar_px(c: &Cena, cam: &CameraVista, cursor: (f64, f64)) -> Option<Captura> {
    let ctx = Contexto {
        cena: &c.cena,
        camera: cam,
        largura: L,
        altura: A,
        corte: None,
        id_do_objeto: c.id,
        alvos: &c.alvos,
        transformacao: c.t,
        piso_mm: 0.0,
        escala: 1.0,
    };
    capturar(&ctx, &EstadoDaInferencia::default(), cursor)
}

/// Mundo (mm) de um ponto do objeto (metros), com a transformação do teste.
fn mundo(t: &Transformacao, p_m: DVec3) -> V3 {
    mundo_de_metros(t, p_m)
}

fn dist(a: DVec3, b: DVec3) -> f64 {
    (a - b).length()
}

/// A7 (prova 2): as guias em X e Y do topo se cruzam em x = 150 mm, y = 100 mm. O cursor perto do cruzamento captura
/// `PontoGuia` nesse ponto, a 1e-9 m, e o mesmo resultado sai nos oito desvios de 1e-9 px.
#[test]
fn prova_2_cruzamento_captura_o_ponto_exato_nos_oito_desvios() {
    let m = caixa_com(cruzamento_do_topo);
    let c = cena_de(Transformacao::identidade(), &m);
    let cam = camera_de_cima();
    let alvo = v(0.15, 0.10, 0.72);
    let p = pixel(&cam, mundo(&c.t, alvo));
    let cap = capturar_px(&c, &cam, p).expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::PontoGuia, "{cap:?}");
    assert!(
        dist(cap.ponto_objeto, alvo) < 1e-9,
        "{:?}",
        cap.ponto_objeto
    );
    assert!(matches!(cap.alvo, AlvoDaCaptura::Guia(_)));
    // A linha começada ali começa a 1e-9 m dele: o ponto capturado é o do cruzamento, nos 8 desvios de 1e-9 px.
    let desvios = [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (-1.0, -1.0),
    ];
    for (dx, dy) in desvios {
        let q = (p.0 + dx * 1e-9, p.1 + dy * 1e-9);
        let r = capturar_px(&c, &cam, q).expect("captura");
        assert_eq!(r.tipo, TipoCaptura::PontoGuia, "desvio {dx},{dy}");
        assert!(dist(r.ponto_objeto, alvo) < 1e-9, "desvio {dx},{dy}");
    }
}

/// A6.9: o clique sobre uma linha-guia (fora de cruzamento) dá o mesmo resultado nos oito desvios de 1e-9 px, e o ponto
/// capturado está na reta.
#[test]
fn prova_9_linha_guia_captura_na_reta_nos_oito_desvios() {
    let m = caixa_com(|m| {
        criar_linha_guia(m, v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0)).expect("Z");
        criar_linha_guia(m, v(0.0, 0.8, 0.36), v(1.0, 0.0, 0.0)).expect("X");
    });
    let c = cena_de(Transformacao::identidade(), &m);
    let cam = camera_de_cima();
    // Um ponto da linha em X (y = 800 mm, z = 360 mm), fora da caixa: é visível de cima.
    let p = pixel(&cam, mundo(&c.t, v(0.3, 0.8, 0.36)));
    let cap = capturar_px(&c, &cam, p).expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::Guia, "{cap:?}");
    for (dx, dy) in [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (-1.0, -1.0),
    ] {
        let r = capturar_px(&c, &cam, (p.0 + dx * 1e-9, p.1 + dy * 1e-9)).expect("captura");
        assert_eq!(r.tipo, cap.tipo, "desvio {dx},{dy}");
        assert!((r.ponto_objeto.y - 0.8).abs() < 1e-9 && (r.ponto_objeto.z - 0.36).abs() < 1e-9);
    }
}

/// A6.4 (a): cursor sobre uma ponta por onde passa uma guia captura `Ponta`.
#[test]
fn prova_4_ponta_vence_a_guia_que_passa_por_ela() {
    let m = caixa_com(|m| {
        criar_linha_guia(m, v(0.0, 0.0, 0.72), v(1.0, 0.0, 0.0)).expect("X pela ponta");
    });
    let c = cena_de(Transformacao::identidade(), &m);
    let cam = camera_de_cima();
    let p = pixel(&cam, mundo(&c.t, v(0.0, 0.0, 0.72)));
    let cap = capturar_px(&c, &cam, p).expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::Ponta, "{cap:?}");
}

/// A6.4 (b): ponto-guia no meio de uma aresta vence `Meio`.
#[test]
fn prova_4_ponto_guia_no_meio_da_aresta_vence_o_meio() {
    let m = caixa_com(|m| {
        criar_ponto_guia(m, v(0.3, 0.0, 0.72)).expect("ponto no meio da aresta de cima da frente");
    });
    let c = cena_de(Transformacao::identidade(), &m);
    let cam = camera_de_cima();
    let p = pixel(&cam, mundo(&c.t, v(0.3, 0.0, 0.72)));
    let cap = capturar_px(&c, &cam, p).expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::PontoGuia, "{cap:?}");
    assert!(dist(cap.ponto_objeto, v(0.3, 0.0, 0.72)) < 1e-9);
}

/// A6.5 (a): guia atrás da caixa, vista de frente: o cursor sobre a face da frente, em cima da guia, captura a face.
#[test]
fn prova_5_guia_atras_da_caixa_nao_rouba_a_face_da_frente() {
    let m = caixa_com(|m| {
        criar_linha_guia(m, v(0.0, 0.8, 0.36), v(1.0, 0.0, 0.0)).expect("atrás da caixa");
    });
    let c = cena_de(Transformacao::identidade(), &m);
    let cam = camera_de_frente();
    let p = pixel(&cam, mundo(&c.t, v(0.3, 0.8, 0.36)));
    let cap = capturar_px(&c, &cam, p).expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::Face, "{cap:?}");
}

/// A6.5 (b): a mesma guia vista por cima, descoberta, captura `Guia`.
#[test]
fn prova_5_a_mesma_guia_vista_por_cima_captura_a_guia() {
    let m = caixa_com(|m| {
        criar_linha_guia(m, v(0.0, 0.8, 0.36), v(1.0, 0.0, 0.0)).expect("atrás da caixa");
    });
    let c = cena_de(Transformacao::identidade(), &m);
    let cam = camera_de_cima();
    let p = pixel(&cam, mundo(&c.t, v(0.3, 0.8, 0.36)));
    let cap = capturar_px(&c, &cam, p).expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::Guia, "{cap:?}");
}

/// A6.9 no cruzamento com a origem do objeto girada: o ponto de guia sai em metros do objeto, e o mundo é o da
/// transformação (a prova 6 do A6, sem a cota: ela é da sessão, em `sessao_*`).
#[test]
fn prova_6_objeto_girado_da_os_mesmos_numeros_no_sistema_do_objeto() {
    let m = caixa_com(cruzamento_do_topo);
    let mut t = Transformacao::rotacao_z(37.0);
    t.translacao = [1234.5, -678.9, 0.0];
    let c = cena_de(t, &m);
    let cam = {
        let mut cam = camera_de_cima();
        cam.olho = [1234.5 + 300.0, -678.9 + 280.0, 3000.0];
        cam.alvo = [1234.5 + 300.0, -678.9 + 280.0, 0.0];
        cam
    };
    let alvo = v(0.15, 0.10, 0.72);
    let cap = capturar_px(&c, &cam, pixel(&cam, mundo(&c.t, alvo))).expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::PontoGuia, "{cap:?}");
    assert!(
        dist(cap.ponto_objeto, alvo) < 1e-9,
        "{:?}",
        cap.ponto_objeto
    );
}

/// Tipos e prioridade (A4): as guias têm os rótulos e a ordem dela.
#[test]
fn rotulos_e_prioridade_das_guias() {
    assert_eq!(TipoCaptura::PontoGuia.rotulo(), "Ponto-guia");
    assert_eq!(TipoCaptura::Guia.rotulo(), "Guia");
    assert!(TipoCaptura::Ponta.prioridade() < TipoCaptura::PontoGuia.prioridade());
    assert!(TipoCaptura::PontoGuia.prioridade() < TipoCaptura::Meio.prioridade());
    assert!(TipoCaptura::Aresta.prioridade() < TipoCaptura::Guia.prioridade());
    assert!(TipoCaptura::Guia.prioridade() < TipoCaptura::Alinhado.prioridade());
    assert_eq!(TipoCaptura::Piso.prioridade(), 9);
}

// ----------------------------------------------------------------------------------------------- pela sessão

fn identidade() -> Transformacao {
    Transformacao::identidade()
}

/// Uma sessão com a caixa de `LADOS` (com as guias de `guias_de`), posta com `posicao` e com um nível de cota
/// `cota_mm` no ambiente dela. O objeto é o único da sessão; o modo de edição começa por duplo clique.
fn sessao_com_guias(
    posicao: Transformacao,
    cota_mm: f64,
    guias_de: impl FnOnce(&mut ModeloLivre),
) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(L, A);
    let id = s.inserir_modelo_livre().expect("inserir");
    let mut m = de_geometria(&caixa_em_mm(LADOS).expect("caixa"))
        .expect("abre")
        .0;
    guias_de(&mut m);
    let geometria = para_geometria(&m).expect("geometria");
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).expect("objeto").ambiente;
    projeto
        .transacao("guias de teste", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Piso".into(),
                elevacao: cota_mm,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            tx.alterar(ambiente, |a: &mut Ambiente| a.nivel = Some(nivel))?;
            tx.alterar(id, |o: &mut ObjetoLivre| {
                o.geometria = geometria.clone();
                o.posicao = posicao;
            })?;
            Ok(())
        })
        .expect("transação");
    let mut s = Sessao::com_projeto(projeto);
    s.definir_viewport(L, A);
    s.atualizar_modelos_livres();
    (s, id)
}

fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

fn entrar(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let cid = id_na_cena(s, id);
    s.duplo_clique(cid);
    assert_eq!(s.editando_livre(), Some(id), "o duplo clique entra no modo");
    s.enquadrar_selecao();
}

/// Pixel de um ponto do mundo na vista da sessão.
fn pixel_da_sessao(s: &mut Sessao, p: V3) -> (f64, f64) {
    let (w, h) = s.viewport();
    let m = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
    (x, y)
}

/// A transformação do objeto no mundo, como a sessão a vê (com a cota do nível).
fn t_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> Transformacao {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    vista3d::cena::posicao_do_modelo_livre(s.projeto(), o)
}

/// Move o cursor até o ponto (metros do objeto) e clica nele, como a tela: movimento, depois o clique.
fn clicar_em_metros(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3) {
    let t = t_do_objeto(s, id);
    let mm = mundo(&t, p_m);
    let (x, y) = pixel_da_sessao(s, mm);
    s.fita_mover(x, y);
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// Move o cursor até o ponto (metros do objeto) e confere que a captura é o tipo `esperado`: a prova de que o clique
/// pegou a guia, e não a face que está embaixo dela. Depois clica.
fn clicar_capturando(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3, esperado: TipoCaptura) {
    let t = t_do_objeto(s, id);
    let mm = mundo(&t, p_m);
    let (x, y) = pixel_da_sessao(s, mm);
    s.fita_mover(x, y);
    let cap = s.captura_livre().copied().expect("há captura");
    assert_eq!(
        cap.tipo, esperado,
        "o clique em {p_m:?} pega {:?}",
        cap.tipo
    );
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// Os vértices do objeto, em metros, lidos do projeto (o que a ação deixou).
fn vertices_em_metros(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<DVec3> {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    m.modelo().vertices.values().map(|v| v.p).collect()
}

fn ha_vertice_em(vs: &[DVec3], p: DVec3) -> bool {
    vs.iter().any(|q| dist(*q, p) < 1e-9)
}

/// Os cruzamentos do topo (a caixa de 720 mm de altura): duas guias em X e duas em Y.
fn quatro_guias_do_topo(m: &mut ModeloLivre) {
    criar_linha_guia(m, v(0.0, 0.10, 0.72), v(1.0, 0.0, 0.0)).expect("X1");
    criar_linha_guia(m, v(0.0, 0.40, 0.72), v(1.0, 0.0, 0.0)).expect("X2");
    criar_linha_guia(m, v(0.15, 0.0, 0.72), v(0.0, 1.0, 0.0)).expect("Y1");
    criar_linha_guia(m, v(0.45, 0.0, 0.72), v(0.0, 1.0, 0.0)).expect("Y2");
}

/// A6.3 (retângulo): dois cantos nos cruzamentos de duas guias de X com duas de Y: os quatro cantos saem a 1e-9 m.
#[test]
fn prova_3_retangulo_entre_cruzamentos_de_guias() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, quatro_guias_do_topo);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let a = v(0.15, 0.10, 0.72);
    let b = v(0.45, 0.40, 0.72);
    clicar_capturando(&mut s, id, a, TipoCaptura::PontoGuia);
    clicar_capturando(&mut s, id, b, TipoCaptura::PontoGuia);
    let vs = vertices_em_metros(&s, id);
    for canto in [a, v(0.45, 0.10, 0.72), b, v(0.15, 0.40, 0.72)] {
        assert!(
            ha_vertice_em(&vs, canto),
            "canto {canto:?} não está no modelo"
        );
    }
}

/// A6.3 (retângulo, com o cursor fora do cruzamento): a captura é o cruzamento mesmo com o cursor 3 px ao lado dele, e
/// os cantos saem no cruzamento, não no ponto onde o cursor caiu.
#[test]
fn prova_3_retangulo_com_cursor_3_px_fora_do_cruzamento_pega_o_cruzamento() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, quatro_guias_do_topo);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let a = v(0.15, 0.10, 0.72);
    let b = v(0.45, 0.40, 0.72);
    for (alvo, outro) in [(a, (3.0, -3.0)), (b, (-3.0, 3.0))] {
        let t = t_do_objeto(&s, id);
        let (x, y) = pixel_da_sessao(&mut s, mundo(&t, alvo));
        let (x, y) = (x + outro.0, y + outro.1);
        s.fita_mover(x, y);
        let cap = s.captura_livre().copied().expect("há captura");
        assert_eq!(cap.tipo, TipoCaptura::PontoGuia, "{cap:?}");
        let cid = id_na_cena(&mut s, id);
        s.clicar_em(cid, x, y, Modificadores::default());
    }
    let vs = vertices_em_metros(&s, id);
    for canto in [a, v(0.45, 0.10, 0.72), b, v(0.15, 0.40, 0.72)] {
        assert!(
            ha_vertice_em(&vs, canto),
            "canto {canto:?} não está no modelo"
        );
    }
}

/// A6.3 (círculo): o centro num ponto-guia sai a 1e-9 m. Os vértices do furo têm média igual ao centro.
#[test]
fn prova_3_circulo_com_centro_no_ponto_guia() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
        criar_ponto_guia(m, v(0.30, 0.28, 0.72)).expect("centro");
    });
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Circulo);
    let centro = v(0.30, 0.28, 0.72);
    clicar_capturando(&mut s, id, centro, TipoCaptura::PontoGuia);
    clicar_em_metros(&mut s, id, v(0.35, 0.28, 0.72));
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    let furo = m
        .modelo()
        .faces
        .values()
        .flat_map(|f| f.holes.iter())
        .find(|h| h.len() == 24)
        .expect("o furo do círculo");
    let pontos: Vec<DVec3> = furo.iter().map(|i| m.modelo().vertices[i].p).collect();
    let media = pontos.iter().copied().sum::<DVec3>() / pontos.len() as f64;
    assert!(dist(media, centro) < 1e-9, "centro do furo {media:?}");
}

/// A6.3 (linha): a linha começada no cruzamento começa a 1e-9 m dele.
#[test]
fn prova_3_linha_comeca_no_cruzamento() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, quatro_guias_do_topo);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let ponto = v(0.15, 0.10, 0.72);
    clicar_capturando(&mut s, id, ponto, TipoCaptura::PontoGuia);
    clicar_em_metros(&mut s, id, v(0.45, 0.10, 0.72));
    let vs = vertices_em_metros(&s, id);
    assert!(ha_vertice_em(&vs, ponto), "a linha começa no cruzamento");
}

/// A6.3 (Puxar): o topo puxado até um ponto-guia 250 mm acima fica em 0,970 m (com 1e-9 m).
#[test]
fn prova_3_puxar_ate_ponto_guia_250_mm_acima() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
        criar_ponto_guia(m, v(0.30, 0.28, 0.97)).expect("250 mm acima do topo");
    });
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Puxar);
    clicar_em_metros(&mut s, id, v(0.30, 0.28, 0.72));
    clicar_capturando(&mut s, id, v(0.30, 0.28, 0.97), TipoCaptura::PontoGuia);
    let vs = vertices_em_metros(&s, id);
    let topo = vs.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!((topo - 0.970).abs() < 1e-9, "altura do topo {topo}");
}

/// A6.3 (contorno paralelo): até um ponto-guia a 40 mm da borda, a distância é 0,040 m (com 1e-9 m).
#[test]
fn prova_3_contorno_paralelo_ate_guia_a_40_mm_da_borda() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
        criar_ponto_guia(m, v(0.040, 0.28, 0.72)).expect("40 mm da borda esquerda");
    });
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Offset);
    clicar_em_metros(&mut s, id, v(0.30, 0.28, 0.72));
    clicar_capturando(&mut s, id, v(0.040, 0.28, 0.72), TipoCaptura::PontoGuia);
    let vs = vertices_em_metros(&s, id);
    assert!(
        vs.iter()
            .any(|p| (p.x - 0.040).abs() < 1e-9 && (p.z - 0.72).abs() < 1e-9),
        "o contorno paralelo passa a 0,040 m da borda"
    );
}

/// A6.6: objeto girado 37° em Z, na posição (1234,5; −678,9) mm, com nível de cota 2800 mm: o cruzamento sai com o
/// mesmo ponto no sistema do objeto, e no mundo a cota entra (z = 2800 + 720 mm). Quem soma a cota é o `modelo`.
#[test]
fn prova_6_objeto_girado_com_cota_do_nivel() {
    let mut posicao = Transformacao::rotacao_z(37.0);
    posicao.translacao = [1234.5, -678.9, 0.0];
    let (mut s, id) = sessao_com_guias(posicao, 2800.0, cruzamento_do_topo);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let t = t_do_objeto(&s, id);
    let alvo = v(0.15, 0.10, 0.72);
    let mm = mundo(&t, alvo);
    assert!((mm[2] - 3520.0).abs() < 1e-6, "cota no mundo: {}", mm[2]);
    let (x, y) = pixel_da_sessao(&mut s, mm);
    s.fita_mover(x, y);
    let cap = s.captura_livre().copied().expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::PontoGuia, "{cap:?}");
    assert!(
        dist(cap.ponto_objeto, alvo) < 1e-9,
        "{:?}",
        cap.ponto_objeto
    );
    assert!((cap.ponto[2] - 3520.0).abs() < 1e-6, "{:?}", cap.ponto);
}

/// A6.6 (retângulo girado): o mesmo retângulo entre dois cruzamentos, com o objeto girado 37° e a cota de 2800 mm. Os
/// cantos saem a 1e-9 m no sistema do objeto.
#[test]
fn prova_6_retangulo_girado_com_cota_do_nivel() {
    let mut posicao = Transformacao::rotacao_z(37.0);
    posicao.translacao = [1234.5, -678.9, 0.0];
    let (mut s, id) = sessao_com_guias(posicao, 2800.0, quatro_guias_do_topo);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let a = v(0.15, 0.10, 0.72);
    let b = v(0.45, 0.40, 0.72);
    clicar_capturando(&mut s, id, a, TipoCaptura::PontoGuia);
    clicar_capturando(&mut s, id, b, TipoCaptura::PontoGuia);
    let vs = vertices_em_metros(&s, id);
    for canto in [a, v(0.45, 0.10, 0.72), b, v(0.15, 0.40, 0.72)] {
        assert!(
            ha_vertice_em(&vs, canto),
            "canto {canto:?} não está no modelo"
        );
    }
}

/// A6.7: salvar e abrir pelo `arquivo` (o `.axarq` de verdade, no disco) devolve as mesmas guias, sem reparo.
#[test]
fn prova_7_salvar_e_abrir_pelo_arquivo_devolve_as_mesmas_guias() {
    let (s, id) = sessao_com_guias(identidade(), 0.0, quatro_guias_do_topo);
    let antes = {
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        guias(m.modelo())
    };
    assert_eq!(antes.len(), 4, "as quatro guias entram no objeto");
    let pasta = std::env::temp_dir().join(format!(
        "axiordos-2d1-prova7-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("obra.axarq");
    let mut doc = Documento::novo(s.projeto(), ConfigArquivo::padrao()).expect("doc novo");
    doc.salvar_como(&caminho, s.projeto()).expect("salvar");
    doc.fechar().expect("fechar o documento que gravou");
    let aberto = match Documento::abrir(&caminho, ConfigArquivo::padrao()).expect("abrir") {
        Abertura::Aberto(a) => a,
        _ => panic!("esperava Abertura::Aberto"),
    };
    let o = aberto
        .projeto
        .modelos_livres()
        .obter(id)
        .expect("o objeto volta do arquivo");
    let (m, reparos) = de_geometria(&o.geometria).expect("abre a geometria");
    assert!(reparos.is_empty(), "sem reparo: {reparos:?}");
    assert_eq!(guias(m.modelo()), antes, "as mesmas guias, no mesmo lugar");
    aberto
        .documento
        .fechar()
        .expect("fechar o documento aberto");
    let _ = std::fs::remove_dir_all(&pasta);
}

/// A5: as guias do objeto em edição aparecem na vista (linhas de 40 m, pontos em três marcas de 30 mm, cor da guia); fora
/// do modo, não aparecem.
#[test]
fn guias_aparecem_so_na_edicao_com_o_tamanho_certo() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
        cruzamento_do_topo(m);
        criar_ponto_guia(m, v(0.30, 0.28, 0.72)).expect("ponto");
    });
    assert!(
        s.anotacoes().iter().all(|l| l.cor != COR_DA_GUIA),
        "fora do modo não há guia"
    );
    entrar(&mut s, id);
    let guias: Vec<_> = s
        .anotacoes()
        .into_iter()
        .filter(|l| l.cor == COR_DA_GUIA)
        .collect();
    // 2 linhas (X e Y) + 3 marcas do ponto-guia
    assert_eq!(guias.len(), 2 + 3);
    let linhas: Vec<_> = guias
        .iter()
        .filter(|l| {
            let c = (l.b[0] - l.a[0], l.b[1] - l.a[1], l.b[2] - l.a[2]);
            ((c.0 * c.0 + c.1 * c.1 + c.2 * c.2).sqrt() - 40_000.0).abs() < 1e-3
        })
        .collect();
    assert_eq!(linhas.len(), 2, "as duas linhas-guia têm 40 m");
    let marcas: Vec<_> = guias
        .iter()
        .filter(|l| {
            let c = (l.b[0] - l.a[0], l.b[1] - l.a[1], l.b[2] - l.a[2]);
            ((c.0 * c.0 + c.1 * c.1 + c.2 * c.2).sqrt() - 30.0).abs() < 1e-6
        })
        .collect();
    assert_eq!(marcas.len(), 3, "o ponto-guia tem três marcas de 30 mm");
    s.esc_na_edicao_livre();
    assert!(
        s.anotacoes().iter().all(|l| l.cor != COR_DA_GUIA),
        "fora do modo não há guia"
    );
}

/// Os oito desvios de 1e-9 px, e dois de 2 px (para cima e para baixo da aresta: o raio pega a face de cima ou a da
/// frente).
const DESVIOS: [(f64, f64); 10] = [
    (1e-9, 0.0),
    (-1e-9, 0.0),
    (0.0, 1e-9),
    (0.0, -1e-9),
    (1e-9, 1e-9),
    (-1e-9, 1e-9),
    (1e-9, -1e-9),
    (-1e-9, -1e-9),
    (0.0, 2.0),
    (0.0, -2.0),
];

/// Um ponto-guia em cima de uma aresta (a 150 mm do canto) está em duas faces, e a do primeiro clique depende do
/// arredondamento. O retângulo dele até um ponto-guia do topo sai no topo, seja qual for a face que o raio pegou, como
/// já saía a partir da aresta.
#[test]
fn retangulo_de_ponto_guia_na_aresta_vai_para_a_face_do_segundo_ponto() {
    let a = v(0.15, 0.0, 0.72);
    let b = v(0.45, 0.30, 0.72);
    for desvio in DESVIOS {
        let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
            criar_ponto_guia(m, a).expect("na aresta");
            criar_ponto_guia(m, b).expect("no topo");
        });
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Retangulo);
        let t = t_do_objeto(&s, id);
        let (x, y) = pixel_da_sessao(&mut s, mundo(&t, a));
        let (x, y) = (x + desvio.0, y + desvio.1);
        s.fita_mover(x, y);
        let cap = s.captura_livre().copied().expect("há captura");
        assert_eq!(cap.tipo, TipoCaptura::PontoGuia, "{desvio:?}: {cap:?}");
        let cid = id_na_cena(&mut s, id);
        s.clicar_em(cid, x, y, Modificadores::default());
        clicar_capturando(&mut s, id, b, TipoCaptura::PontoGuia);
        let vs = vertices_em_metros(&s, id);
        for canto in [a, v(0.45, 0.0, 0.72), b, v(0.15, 0.30, 0.72)] {
            assert!(
                ha_vertice_em(&vs, canto),
                "{desvio:?}: falta o canto {canto:?} ({})",
                s.status()
            );
        }
    }
}

/// O mesmo com o círculo: o centro num ponto-guia da aresta e o segundo clique no topo dão um círculo no topo, sem ponto
/// nenhum na face da frente, com o cursor 2 px acima ou abaixo da aresta.
#[test]
fn circulo_de_ponto_guia_na_aresta_vai_para_a_face_do_segundo_ponto() {
    for dy in [-2.0, 2.0] {
        let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
            criar_ponto_guia(m, v(0.30, 0.0, 0.72)).expect("na aresta");
        });
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Circulo);
        let t = t_do_objeto(&s, id);
        let (x, y) = pixel_da_sessao(&mut s, mundo(&t, v(0.30, 0.0, 0.72)));
        s.fita_mover(x, y + dy);
        let cid = id_na_cena(&mut s, id);
        s.clicar_em(cid, x, y + dy, Modificadores::default());
        clicar_em_metros(&mut s, id, v(0.35, 0.10, 0.72));
        let vs = vertices_em_metros(&s, id);
        assert!(vs.len() > 8, "dy {dy}: o círculo entrou");
        assert!(
            vs.iter()
                .all(|p| (p.z - 0.72).abs() < 1e-9 || p.z.abs() < 1e-9),
            "dy {dy}: nenhum ponto na face da frente"
        );
    }
}

/// Com o corte 3D ligado, o que ele retira não captura: nem o ponto-guia, nem a linha, nem o cruzamento. Do lado que
/// fica, a guia captura.
#[test]
fn guia_do_lado_retirado_pelo_corte_nao_captura() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
        cruzamento_do_topo(m);
        criar_ponto_guia(m, v(0.40, 0.30, 0.72)).expect("ponto no topo");
        criar_linha_guia(m, v(0.10, -0.20, 0.0), v(0.0, 0.0, 1.0)).expect("de pé, na frente");
    });
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let t = t_do_objeto(&s, id);
    let tipo_em = |s: &mut Sessao, p: DVec3| {
        let (x, y) = pixel_da_sessao(s, mundo(&t, p));
        s.fita_mover(x, y);
        s.captura_livre().map(|c| c.tipo)
    };
    let da_guia =
        |t: Option<TipoCaptura>| matches!(t, Some(TipoCaptura::PontoGuia | TipoCaptura::Guia));
    let acima = [
        v(0.15, 0.10, 0.72),
        v(0.40, 0.30, 0.72),
        v(0.50, 0.10, 0.72),
        v(0.10, -0.20, 0.60),
    ];
    for p in acima {
        assert!(da_guia(tipo_em(&mut s, p)), "sem corte, {p:?} é da guia");
    }
    s.definir_altura_corte_3d(400.0);
    s.alternar_corte_3d();
    for p in acima {
        assert!(!da_guia(tipo_em(&mut s, p)), "retirado pelo corte: {p:?}");
    }
    assert!(
        da_guia(tipo_em(&mut s, v(0.10, -0.20, 0.20))),
        "o lado que fica"
    );
}

/// A3: a cena (de onde saem o corte, a planta, a Maquete e o Realista) é a mesma com e sem guias, uma delas a 5 m.
#[test]
fn a_cena_e_a_mesma_com_e_sem_guias() {
    let cena = |com: bool| {
        let (mut s, _) = sessao_com_guias(identidade(), 0.0, |m| {
            if com {
                cruzamento_do_topo(m);
                criar_ponto_guia(m, v(5.0, 5.0, 5.0)).expect("a 5 m");
            }
        });
        let objetos: Vec<_> = s
            .cena()
            .objetos
            .iter()
            .map(|o| {
                let triangulos: Vec<_> = (0..o.malha.triangulos.len())
                    .map(|i| o.malha.vertices_do_triangulo(i))
                    .collect();
                (o.id, o.caixa.min, o.caixa.max, triangulos)
            })
            .collect();
        objetos
    };
    let sem = cena(false);
    assert!(!sem.is_empty());
    assert_eq!(cena(true), sem);
}

/// A6.3 (Puxar) com medida quebrada: 250,25 mm até um ponto-guia. O raio do cursor arredonda para 1 mm, e por isso uma
/// medida inteira (a prova dos 250 mm) passa mesmo sem o encosto na guia; esta não.
#[test]
fn prova_3_puxar_ate_ponto_guia_com_fracao_de_milimetro() {
    let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
        criar_ponto_guia(m, v(0.30, 0.28, 0.97025)).expect("250,25 mm acima do topo");
    });
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Puxar);
    clicar_em_metros(&mut s, id, v(0.30, 0.28, 0.72));
    clicar_capturando(&mut s, id, v(0.30, 0.28, 0.97025), TipoCaptura::PontoGuia);
    let vs = vertices_em_metros(&s, id);
    let topo = vs.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!((topo - 0.97025).abs() < 1e-9, "altura do topo {topo}");
}

/// A6.3 (contorno paralelo) com medida quebrada: até um ponto-guia e até uma **linha**-guia do plano, a 40,25 mm da
/// borda, a distância é 0,04025 m (com 1e-9 m). Medida inteira passaria mesmo sem a guia, pelo arredondamento a 1 mm.
#[test]
fn prova_3_contorno_paralelo_ate_guia_com_fracao_de_milimetro() {
    let d = 0.04025;
    for tipo in [TipoCaptura::PontoGuia, TipoCaptura::Guia] {
        let (mut s, id) = sessao_com_guias(identidade(), 0.0, |m| {
            let nasceu = if tipo == TipoCaptura::PontoGuia {
                criar_ponto_guia(m, v(d, 0.28, 0.72))
            } else {
                criar_linha_guia(m, v(d, 0.0, 0.72), v(0.0, 1.0, 0.0))
            };
            nasceu.expect("40,25 mm da esquerda");
        });
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Offset);
        clicar_em_metros(&mut s, id, v(0.30, 0.28, 0.72));
        clicar_capturando(&mut s, id, v(d, 0.28, 0.72), tipo);
        let vs = vertices_em_metros(&s, id);
        for canto in [v(d, d, 0.72), v(0.60 - d, 0.56 - d, 0.72)] {
            assert!(ha_vertice_em(&vs, canto), "{tipo:?}: falta {canto:?}");
        }
    }
}

/// A4: duas linhas-guia que só parecem se cruzar na tela (passam a 5 mm uma da outra) não têm cruzamento: a captura é
/// `Guia`, num ponto de uma delas.
#[test]
fn guias_reversas_nao_tem_cruzamento() {
    let m = caixa_com(|m| {
        criar_linha_guia(m, v(0.0, 0.10, 0.72), v(1.0, 0.0, 0.0)).expect("X no topo");
        criar_linha_guia(m, v(0.15, 0.0, 0.725), v(0.0, 1.0, 0.0)).expect("Y 5 mm acima");
    });
    let c = cena_de(Transformacao::identidade(), &m);
    let cam = camera_de_cima();
    let p = pixel(&cam, mundo(&c.t, v(0.15, 0.10, 0.72)));
    let cap = capturar_px(&c, &cam, p).expect("captura");
    assert_eq!(cap.tipo, TipoCaptura::Guia, "{cap:?}");
}

/// Tempo da captura por movimento (medição, não é teste de regressão), em release:
/// `cargo test --release -p editor --test guias_livres -- --ignored --nocapture --test-threads=1`.
/// Mede a mediana de 5 varreduras de 400 cursores sobre o modelo de 770 caixas (`casos::caixas_diretas`), sem guias e
/// com 200 linhas-guia (o pior caso), e imprime a diferença por movimento.
#[test]
#[ignore]
fn tempo_da_captura_com_200_guias_e_770_caixas() {
    use std::time::{Duration, Instant};
    let sem = modelo_livre::casos::caixas_diretas(770);
    let mut com = modelo_livre::casos::caixas_diretas(770);
    // 200 linhas-guia paralelas a X, de 1 mm em 1 mm em Y (o pior caso: cada uma entra no cálculo do raio).
    for i in 0..200u32 {
        criar_linha_guia(&mut com, v(0.0, 0.001 * i as f64, 0.72), v(1.0, 0.0, 0.0)).expect("guia");
    }
    assert_eq!(modelo_livre::guias::guias(com.modelo()).len(), 200);
    let cam = {
        let mut c = camera_de_cima();
        c.olho = [400.0, 250.0, 6000.0];
        c.alvo = [400.0, 250.0, 0.0];
        c
    };
    let cursores: Vec<(f64, f64)> = (0..400)
        .map(|i| ((i % 20) as f64 * 50.0 + 20.0, (i / 20) as f64 * 40.0 + 20.0))
        .collect();
    // Mediana de 5 varreduras, por captura, de `curs` com a câmera `cam_m` sobre o modelo `m`.
    let medir = |m: &ModeloLivre, cam_m: &CameraVista, curs: &[(f64, f64)]| -> Duration {
        let c = cena_de(identidade(), m);
        let mut tempos = Vec::new();
        for _ in 0..5 {
            let t = Instant::now();
            for cur in curs {
                let _ = capturar_px(&c, cam_m, *cur);
            }
            tempos.push(t.elapsed() / curs.len() as u32);
        }
        tempos.sort();
        tempos[2]
    };
    let t_sem = medir(&sem, &cam, &cursores);
    let t_com = medir(&com, &cam, &cursores);
    println!(
        "TEMPO captura por movimento (770 caixas): sem guias {:?}, com 200 guias {:?}, diferença {:?}",
        t_sem,
        t_com,
        t_com.saturating_sub(t_sem)
    );
    // Caso de grade (briefing): 100 guias em X e 100 em Y sobre o topo (z = 0,6 m), de 5 em 5 mm, e o cursor no meio
    // da grade: 15 cursores a até 6 px do meio, todos dentro dela. Mediana com e sem a grade.
    let mut grade = modelo_livre::casos::caixas_diretas(770);
    for i in 0..100 {
        let d = 0.005 * (i as f64 - 50.0);
        criar_linha_guia(&mut grade, v(0.0, 0.3 + d, 0.6), v(1.0, 0.0, 0.0)).expect("X da grade");
        criar_linha_guia(&mut grade, v(0.3 + d, 0.0, 0.6), v(0.0, 1.0, 0.0)).expect("Y da grade");
    }
    assert_eq!(modelo_livre::guias::guias(grade.modelo()).len(), 200);
    let (mx, my) = pixel(&cam, mundo(&identidade(), v(0.3, 0.3, 0.6)));
    let curs_grade: Vec<(f64, f64)> = (0..15)
        .map(|k| {
            (
                mx + (k % 5) as f64 * 3.0 - 6.0,
                my + (k / 5) as f64 * 3.0 - 3.0,
            )
        })
        .collect();
    // Sem esta conta, o caso poderia medir uma grade que o cursor nunca pega: ao menos um cursor tem de capturar guia.
    let cena_grade = cena_de(identidade(), &grade);
    let com_guia = curs_grade
        .iter()
        .filter(|c| {
            capturar_px(&cena_grade, &cam, **c)
                .is_some_and(|cap| matches!(cap.tipo, TipoCaptura::PontoGuia | TipoCaptura::Guia))
        })
        .count();
    println!("grade: {com_guia} de 15 cursores capturam guia");
    assert!(com_guia > 0, "nenhum cursor da grade capturou guia");
    let g_sem = medir(&sem, &cam, &curs_grade);
    let g_com = medir(&grade, &cam, &curs_grade);
    println!(
        "TEMPO captura por movimento, grade de 5 mm sobre o topo (770 caixas, câmera a 6 m): sem guias {:?}, com 200 guias em grade {:?}, diferença {:?}",
        g_sem,
        g_com,
        g_com.saturating_sub(g_sem)
    );
}
