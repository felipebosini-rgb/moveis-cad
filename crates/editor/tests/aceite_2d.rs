//! O aceite do 2D: para cada ferramenta, a medida digitada é a que a Trena mede depois, pela sessão, nos pixels dos
//! pontos. Cada caso roda em dois arranjos: o objeto na origem, sem giro; e girado 37° em (1234,5; −678,9) mm, na cota
//! 2800 mm. A caixa é de 600 x 560 x 720 mm, com canto em (0, 0, 0) no sistema do objeto.

use editor::fita::EixoMundo;
use editor::inferencia::{TipoCaptura, mundo_de_metros};
use editor::medida::formatar_mm;
use editor::{Ferramenta, Medicao, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::guias::criar_ponto_guia;
use modelo_livre::{DVec3, ModeloLivre, caixa_em_mm, de_geometria, desenho, para_geometria, puxar};
use vista3d::ReferenciaObjeto;

const L: f64 = 1000.0;
const A: f64 = 800.0;
const LADOS: [f64; 3] = [600.0, 560.0, 720.0];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Os dois arranjos de cada caso: o objeto na origem, sem giro; e girado 37° em (1234,5; −678,9) mm, na cota 2800 mm.
fn arranjos() -> [(&'static str, Transformacao, f64); 2] {
    let mut girado = Transformacao::rotacao_z(37.0);
    girado.translacao = [1234.5, -678.9, 0.0];
    [
        ("origem", Transformacao::identidade(), 0.0),
        ("girado", girado, 2800.0),
    ]
}

/// Uma sessão com a caixa de `LADOS`, posta com `posicao` e com um nível de cota `cota_mm` no ambiente dela.
fn sessao_com_caixa(posicao: Transformacao, cota_mm: f64) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(L, A);
    let id = s.inserir_modelo_livre().expect("inserir");
    let geometria = para_geometria(
        &de_geometria(&caixa_em_mm(LADOS).expect("caixa"))
            .expect("abre")
            .0,
    )
    .expect("geometria");
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).expect("objeto").ambiente;
    projeto
        .transacao("aceite 2D", |tx| {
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

/// A transformação do objeto no mundo, como a sessão a vê (com a cota do nível).
fn t_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> Transformacao {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    vista3d::cena::posicao_do_modelo_livre(s.projeto(), o)
}

/// Pixel de um ponto do mundo na vista da sessão.
fn pixel_da_sessao(s: &mut Sessao, p: vista3d::matematica::V3) -> (f64, f64) {
    let (w, h) = s.viewport();
    let m = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
    (x, y)
}

/// Move o cursor até o ponto (metros do objeto), deslocado `desvio` px, e confere o tipo da captura. Devolve o pixel.
fn mirar(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    p_m: DVec3,
    desvio: (f64, f64),
    tipo: TipoCaptura,
) -> (f64, f64) {
    let t = t_do_objeto(s, id);
    let (x, y) = pixel_da_sessao(s, mundo_de_metros(&t, p_m));
    let (x, y) = (x + desvio.0, y + desvio.1);
    s.fita_mover(x, y);
    let cap = s.captura_livre().copied().expect("há captura");
    assert_eq!(cap.tipo, tipo, "o cursor em {p_m:?} pega {:?}", cap.tipo);
    (x, y)
}

/// Move o cursor até o ponto (metros do objeto), sem conferir a captura.
fn mover_para(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3) {
    let t = t_do_objeto(s, id);
    let (x, y) = pixel_da_sessao(s, mundo_de_metros(&t, p_m));
    s.fita_mover(x, y);
}

/// Move o cursor até o ponto, deslocado `desvio` px, confere o tipo da captura e clica.
fn clicar_com_desvio(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    p_m: DVec3,
    desvio: (f64, f64),
    tipo: TipoCaptura,
) {
    let (x, y) = mirar(s, id, p_m, desvio, tipo);
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// O clique 2 px ao lado do alvo (aresta, ponta, face ou guia), com o tipo conferido.
fn clicar_a_2px(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3, tipo: TipoCaptura) {
    clicar_com_desvio(s, id, p_m, (2.0, 2.0), tipo);
}

/// Move o cursor até o ponto e clica nele, como a tela: movimento, depois o clique (sem desvio).
fn clicar_em_metros(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3) {
    mover_para(s, id, p_m);
    let t = t_do_objeto(s, id);
    let (x, y) = pixel_da_sessao(s, mundo_de_metros(&t, p_m));
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// A Trena, pela sessão: dois cliques com o tipo conferido, e a medida que ela guardou.
fn trena(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    a: DVec3,
    tipo_a: TipoCaptura,
    b: DVec3,
    tipo_b: TipoCaptura,
) -> Medicao {
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    clicar_a_2px(s, id, a, tipo_a);
    clicar_a_2px(s, id, b, tipo_b);
    *s.guias().last().expect("a trena guardou a medida")
}

/// A medida da Trena: a distância a 1e-6 mm e o texto igual ao de `formatar_mm`.
fn conferir(m: &Medicao, nome: &str, mm: f64) {
    assert!(
        (m.distancia - mm).abs() < 1e-6,
        "{nome}: a trena mede {} e devia ser {mm}",
        m.distancia
    );
    assert_eq!(m.texto(), formatar_mm(mm), "{nome}");
}

/// Linha: 437,5 mm no eixo Z, a partir da ponta do topo. A Trena entre as duas pontas dá 437,5.
#[test]
fn aceite_linha_437_5_no_eixo_mede_437_5() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_caixa(t, cota);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        mover_para(&mut s, id, v(0.0, 0.0, 0.95));
        s.fita_definir_texto("437,5");
        s.enter_de_desenho();
        s.enquadrar_selecao();
        let m = trena(
            &mut s,
            id,
            v(0.0, 0.0, 0.72),
            TipoCaptura::Ponta,
            v(0.0, 0.0, 1.1575),
            TipoCaptura::Ponta,
        );
        conferir(&m, nome, 437.5);
    }
}

/// Puxar: o topo sobe 250 mm. Antes, a Trena de uma ponta da base à ponta do topo mede 720; depois, 970.
#[test]
fn aceite_puxar_250_faz_o_topo_medir_970() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_caixa(t, cota);
        entrar(&mut s, id);
        let antes = trena(
            &mut s,
            id,
            v(0.0, 0.0, 0.0),
            TipoCaptura::Ponta,
            v(0.0, 0.0, 0.72),
            TipoCaptura::Ponta,
        );
        conferir(&antes, nome, 720.0);

        s.definir_ferramenta(Ferramenta::Puxar);
        clicar_em_metros(&mut s, id, v(0.3, 0.28, 0.72));
        s.fita_definir_texto("250");
        s.enter_de_desenho();
        s.enquadrar_selecao();
        let depois = trena(
            &mut s,
            id,
            v(0.0, 0.0, 0.0),
            TipoCaptura::Ponta,
            v(0.0, 0.0, 0.97),
            TipoCaptura::Ponta,
        );
        conferir(&depois, nome, 970.0);
    }
}

/// Contorno paralelo com 40 mm no topo: a Trena da aresta de fora até a aresta nova mede 40. (O x = 0,3 é o Meio da
/// aresta: por isso as arestas medidas ficam em x = 0,2 e x = 0,4.)
#[test]
fn aceite_contorno_40_mede_40() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_caixa(t, cota);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Offset);
        clicar_em_metros(&mut s, id, v(0.3, 0.28, 0.72));
        mover_para(&mut s, id, v(0.3, 0.1, 0.72));
        s.fita_definir_texto("40");
        s.enter_de_desenho();
        s.enquadrar_selecao();
        let m = trena(
            &mut s,
            id,
            v(0.2, 0.0, 0.72),
            TipoCaptura::Aresta,
            v(0.4, 0.04, 0.72),
            TipoCaptura::Aresta,
        );
        conferir(&m, nome, 40.0);
    }
}

/// Guia com 75 mm: a Trena da aresta de baixo até a linha-guia nova mede 75.
#[test]
fn aceite_guia_75_mede_75() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_caixa(t, cota);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        s.fita_definir_texto("75");
        assert!(s.fita_enter().is_ok(), "{nome}: a guia de 75 mm entra");
        let m = trena(
            &mut s,
            id,
            v(0.2, 0.0, 0.0),
            TipoCaptura::Aresta,
            v(0.35, 0.0, 0.075),
            TipoCaptura::Guia,
        );
        conferir(&m, nome, 75.0);
    }
}

/// A caixa de `LADOS` mais um retângulo solto no piso, de (0,9; 0; 0) a (1,3; 0,3; 0), e um ponto-guia em (1,3; 0; 0),
/// postos antes de abrir a sessão. O retângulo continua plano, então mover uma ponta dele não é recusado.
fn sessao_com_caixa_retangulo_e_ponto_guia(
    posicao: Transformacao,
    cota_mm: f64,
) -> (Sessao, Id<ObjetoLivre>) {
    let mut m = de_geometria(&caixa_em_mm(LADOS).expect("caixa"))
        .expect("abre")
        .0;
    let o = v(0.9, 0.0, 0.0);
    let cantos = [
        o,
        o + v(0.4, 0.0, 0.0),
        o + v(0.4, 0.3, 0.0),
        o + v(0.0, 0.3, 0.0),
    ];
    desenho::desenhar_retangulo(&mut m, None, cantos, None).expect("retângulo");
    criar_ponto_guia(&mut m, v(1.3, 0.0, 0.0)).expect("ponto-guia");
    let geometria = para_geometria(&m).expect("geometria");
    let mut s = Sessao::nova();
    s.definir_viewport(L, A);
    let id = s.inserir_modelo_livre().expect("inserir");
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).expect("objeto").ambiente;
    projeto
        .transacao("aceite 2D", |tx| {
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

/// Mover: a ponta (1,3; 0; 0) do retângulo vai 123,4 mm em X (sem escolha, com a trava X), e a Trena entre o ponto-guia
/// posto antes e a ponta nova mede 123,4. A partida pode ser PontoGuia ou Ponta: é o mesmo ponto.
#[test]
fn aceite_mover_a_ponta_123_4_mede_123_4() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_caixa_retangulo_e_ponto_guia(t, cota);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        clicar_em_metros(&mut s, id, v(1.3, 0.0, 0.0));
        assert!(s.mover_tem_pegada(), "{nome}: a ponta não foi pega");
        let tipo_da_partida = s.captura_livre().map(|c| c.tipo);
        assert!(
            matches!(
                tipo_da_partida,
                Some(TipoCaptura::Ponta | TipoCaptura::PontoGuia)
            ),
            "{nome}: a partida é {tipo_da_partida:?}"
        );
        s.alternar_trava_na_edicao(EixoMundo::X);
        mover_para(&mut s, id, v(1.45, 0.0, 0.0));
        s.fita_definir_texto("123,4");
        s.enter_de_desenho();
        assert!(
            s.status().contains("Movido 123,4 mm."),
            "{nome}: {}",
            s.status()
        );
        let m = trena(
            &mut s,
            id,
            v(1.3, 0.0, 0.0),
            TipoCaptura::PontoGuia,
            v(1.4234, 0.0, 0.0),
            TipoCaptura::Ponta,
        );
        conferir(&m, nome, 123.4);
    }
}

/// Uma sessão com o modelo `m` posto com `posicao`, no nível de `cota_mm` do ambiente dele, já aberta na sessão.
fn sessao_com_modelo(
    m: &ModeloLivre,
    posicao: Transformacao,
    cota_mm: f64,
) -> (Sessao, Id<ObjetoLivre>) {
    let geometria = para_geometria(m).expect("geometria");
    let mut s = Sessao::nova();
    s.definir_viewport(L, A);
    let id = s.inserir_modelo_livre().expect("inserir");
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).expect("objeto").ambiente;
    projeto
        .transacao("aceite 2D", |tx| {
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

/// Girar: a caixa mais um retângulo solto de (0,9; 0) a (1,3; 0,3) no piso, com pontos-guia em (0,9; 0; 0) e (1,3; 0; 0),
/// postos antes de abrir a sessão. Escolhe a face do retângulo, gira 30° pelo centro (0,9; 0; 0), com a trava Z e a
/// direção (1,3; 0; 0). A Trena mede as duas retas (uma guia-ponta, a outra ponta-ponta): o ângulo entre elas é 30°.
#[test]
fn aceite_girar_30_o_angulo_entre_duas_medidas_e_30() {
    for (nome, t, cota) in arranjos() {
        let mut m = de_geometria(&caixa_em_mm(LADOS).expect("caixa"))
            .expect("abre")
            .0;
        let o = v(0.9, 0.0, 0.0);
        let cantos = [
            o,
            o + v(0.4, 0.0, 0.0),
            o + v(0.4, 0.3, 0.0),
            o + v(0.0, 0.3, 0.0),
        ];
        desenho::desenhar_retangulo(&mut m, None, cantos, None).expect("retângulo");
        criar_ponto_guia(&mut m, v(0.9, 0.0, 0.0)).expect("ponto-guia do centro");
        criar_ponto_guia(&mut m, v(1.3, 0.0, 0.0)).expect("ponto-guia da direção");
        let (mut s, id) = sessao_com_modelo(&m, t, cota);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Selecionar);
        clicar_em_metros(&mut s, id, v(1.1, 0.15, 0.0));
        assert_eq!(
            s.escolhidos_livres().len(),
            1,
            "{nome}: a face não ficou escolhida"
        );
        s.definir_ferramenta(Ferramenta::Girar);
        clicar_em_metros(&mut s, id, v(0.9, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::Z);
        clicar_em_metros(&mut s, id, v(1.3, 0.0, 0.0));
        s.fita_definir_texto("30");
        s.enter_de_desenho();
        assert!(s.status().contains("Girado 30°."), "{nome}: {}", s.status());
        s.enquadrar_selecao();
        // O centro (0,9; 0; 0) é a quina do retângulo e o ponto-guia: a captura é a Ponta (é o mesmo ponto, como no Mover).
        let antes = trena(
            &mut s,
            id,
            v(0.9, 0.0, 0.0),
            TipoCaptura::Ponta,
            v(1.3, 0.0, 0.0),
            TipoCaptura::PontoGuia,
        );
        let depois = trena(
            &mut s,
            id,
            v(0.9, 0.0, 0.0),
            TipoCaptura::Ponta,
            v(0.9 + 0.4 * 30f64.to_radians().cos(), 0.2, 0.0),
            TipoCaptura::Ponta,
        );
        let u = [
            antes.fim[0] - antes.inicio[0],
            antes.fim[1] - antes.inicio[1],
        ];
        let w = [
            depois.fim[0] - depois.inicio[0],
            depois.fim[1] - depois.inicio[1],
        ];
        let angulo = (u[0] * w[1] - u[1] * w[0])
            .atan2(u[0] * w[0] + u[1] * w[1])
            .to_degrees();
        assert!((angulo - 30.0).abs() < 1e-9, "{nome}: o ângulo é {angulo}");
    }
}

/// Escala: uma caixa solta de 300 mm (o retângulo e o puxar), toda escolhida com três cliques no topo. Ponto fixo
/// (0; 0; 0,3), referência (0,3; 0; 0,3) e 600 mm: a Trena entre as duas pontas mede 600.
#[test]
fn aceite_escala_600_mede_600() {
    for (nome, t, cota) in arranjos() {
        let mut m = ModeloLivre::novo();
        let r = [
            v(0.0, 0.0, 0.0),
            v(0.3, 0.0, 0.0),
            v(0.3, 0.3, 0.0),
            v(0.0, 0.3, 0.0),
        ];
        let f = desenho::desenhar_retangulo(&mut m, None, r, None)
            .expect("retângulo")
            .faces[0];
        let sinal = m.modelo().normal(f).z.signum();
        puxar::puxar(&mut m, f, 0.3 * sinal, None).expect("puxar");
        let (mut s, id) = sessao_com_modelo(&m, t, cota);
        entrar(&mut s, id);
        let t_mundo = t_do_objeto(&s, id);
        let topo = pixel_da_sessao(&mut s, mundo_de_metros(&t_mundo, v(0.15, 0.15, 0.3)));
        s.definir_ferramenta(Ferramenta::Selecionar);
        for k in 1..=3 {
            s.clicar_na_edicao_livre(topo, Modificadores::default(), k);
        }
        assert_eq!(
            s.escolhidos_livres().len(),
            18,
            "{nome}: a caixa não ficou toda escolhida"
        );
        s.definir_ferramenta(Ferramenta::Escala);
        clicar_em_metros(&mut s, id, v(0.0, 0.0, 0.3));
        clicar_em_metros(&mut s, id, v(0.3, 0.0, 0.3));
        s.fita_definir_texto("600mm");
        s.enter_de_desenho();
        assert!(
            s.status().contains("Escala de 2 aplicada."),
            "{nome}: {}",
            s.status()
        );
        s.enquadrar_selecao();
        let m = trena(
            &mut s,
            id,
            v(0.0, 0.0, 0.3),
            TipoCaptura::Ponta,
            v(0.6, 0.0, 0.3),
            TipoCaptura::Ponta,
        );
        conferir(&m, nome, 600.0);
    }
}

/// A dobra: a ponta (0,6; 0; 0,72) da caixa vai 123,4 mm em Z (sem escolha, com a trava Z), uma face dobra, e a Trena
/// entre a ponta de baixo e a ponta nova mede 843,4.
#[test]
fn aceite_dobra_o_canto_da_caixa_sobe_123_4_e_mede_843_4() {
    let canto = v(0.6, 0.0, 0.72);
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_caixa(t, cota);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        clicar_em_metros(&mut s, id, canto);
        assert!(s.mover_tem_pegada(), "{nome}: a ponta não foi pega");
        s.alternar_trava_na_edicao(EixoMundo::Z);
        mover_para(&mut s, id, canto + v(0.0, 0.0, 0.15));
        s.fita_definir_texto("123,4");
        s.enter_de_desenho();
        assert!(
            s.status().contains("Movido 123,4 mm (1 face dobrada)."),
            "{nome}: {}",
            s.status()
        );
        let m = trena(
            &mut s,
            id,
            v(0.6, 0.0, 0.0),
            TipoCaptura::Ponta,
            v(0.6, 0.0, 0.8434),
            TipoCaptura::Ponta,
        );
        conferir(&m, nome, 843.4);
    }
}
