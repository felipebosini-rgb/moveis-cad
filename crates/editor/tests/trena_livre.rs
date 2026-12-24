//! A Trena no modo de edição do modelo livre cria linhas-guia e pontos-guia (2D, PR 2). Aqui ficam as provas pela sessão:
//! o clique, a medida, a guia gravada, a Borracha e o "Apagar guias". As guias se leem do projeto, não da tela.
//!
//! A caixa é de 600 x 560 x 720 mm, com canto em (0, 0, 0) no sistema do objeto. Cada prova roda em dois arranjos: o
//! objeto na origem, e girado 37° em (1234,5; −678,9) mm, na cota 2800 mm.

use editor::fita::EixoMundo;
use editor::inferencia::{TipoCaptura, mundo_de_metros};
use editor::medida::formatar_mm;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::guias::{GuiaLivre, criar_linha_guia};
use modelo_livre::{DVec3, ModeloLivre, caixa_em_mm, de_geometria, para_geometria};
use vista3d::ReferenciaObjeto;

const L: f64 = 1000.0;
const A: f64 = 800.0;
const LADOS: [f64; 3] = [600.0, 560.0, 720.0];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn identidade() -> Transformacao {
    Transformacao::identidade()
}

/// Os dois arranjos de cada prova: o objeto na origem, sem giro; e girado 37° em (1234,5; −678,9) mm, na cota 2800 mm.
fn arranjos() -> [(&'static str, Transformacao, f64); 2] {
    let mut girado = Transformacao::rotacao_z(37.0);
    girado.translacao = [1234.5, -678.9, 0.0];
    [("origem", identidade(), 0.0), ("girado", girado, 2800.0)]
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
fn pixel_da_sessao(s: &mut Sessao, p: vista3d::matematica::V3) -> (f64, f64) {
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

/// Move o cursor até o ponto (metros do objeto) e confere que a captura é o tipo `esperado`: a prova de que o clique
/// pegou a guia, e não a face que está embaixo dela. Depois clica.
fn clicar_capturando(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3, esperado: TipoCaptura) {
    let t = t_do_objeto(s, id);
    let mm = mundo_de_metros(&t, p_m);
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

/// Move o cursor até o ponto (metros do objeto) e clica nele, como a tela: movimento, depois o clique.
fn clicar_em_metros(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3) {
    let t = t_do_objeto(s, id);
    let mm = mundo_de_metros(&t, p_m);
    let (x, y) = pixel_da_sessao(s, mm);
    s.fita_mover(x, y);
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// A altura (metros, no sistema do objeto) do ponto mais alto da geometria gravada.
fn topo_em_metros(s: &Sessao, id: Id<ObjetoLivre>) -> f64 {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    m.modelo()
        .vertices
        .values()
        .map(|v| v.p.z)
        .fold(f64::MIN, f64::max)
}

/// Puxar até uma linha-guia em pé (direção Z) não é encosto exato: a face cai no milímetro, perto do cursor.
#[test]
fn puxar_ate_linha_em_pe_cai_no_milimetro() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |m| {
            criar_linha_guia(m, v(0.7, 0.0, 0.72), v(0.0, 0.0, 1.0)).expect("em pé");
        });
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Puxar);
        clicar_em_metros(&mut s, id, v(0.3, 0.28, 0.72));
        clicar_capturando(&mut s, id, v(0.7, 0.0, 0.97037), TipoCaptura::Guia);
        let topo = topo_em_metros(&s, id);
        let mm = topo * 1000.0;
        assert!(
            (mm - mm.round()).abs() < 1e-6,
            "{nome}: o topo {topo} não é múltiplo de 1 mm"
        );
        assert!(
            (0.969..=0.972).contains(&topo),
            "{nome}: o topo {topo} longe do cursor"
        );
    }
}

/// Puxar até uma linha-guia deitada, no plano da puxada (direção X, perpendicular à normal Z), é encosto exato: o topo
/// sai na altura da reta, a 1e-9 m.
#[test]
fn puxar_ate_linha_deitada_no_plano_e_exato() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |m| {
            criar_linha_guia(m, v(0.0, 0.28, 0.97025), v(1.0, 0.0, 0.0)).expect("deitada");
        });
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Puxar);
        clicar_em_metros(&mut s, id, v(0.3, 0.28, 0.72));
        clicar_capturando(&mut s, id, v(0.3, 0.28, 0.97025), TipoCaptura::Guia);
        let topo = topo_em_metros(&s, id);
        assert!(
            (topo - 0.97025).abs() < 1e-9,
            "{nome}: altura do topo {topo}"
        );
    }
}

/// Move o cursor até o ponto (metros do objeto), deslocado `desvio` px, e clica. Confere o tipo da captura antes: a prova
/// de que o clique pegou o alvo, e não a face que está embaixo dele.
fn clicar_com_desvio(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    p_m: DVec3,
    desvio: (f64, f64),
    tipo: TipoCaptura,
) {
    let t = t_do_objeto(s, id);
    let (x, y) = pixel_da_sessao(s, mundo_de_metros(&t, p_m));
    let (x, y) = (x + desvio.0, y + desvio.1);
    s.fita_mover(x, y);
    let cap = s.captura_livre().copied().expect("há captura");
    assert_eq!(cap.tipo, tipo, "o clique em {p_m:?} pega {:?}", cap.tipo);
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// O clique 2 px ao lado do alvo (aresta, ponta ou guia), com o tipo conferido.
fn clicar_a_2px(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3, tipo: TipoCaptura) {
    clicar_com_desvio(s, id, p_m, (2.0, 2.0), tipo);
}

/// As linhas-guia e os pontos-guia do modelo gravado, lidos do projeto (não da tela).
fn guias_do_projeto(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<GuiaLivre> {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    modelo_livre::guias::guias(m.modelo())
}

/// Os oito desvios de 1e-9 px em volta do pixel (direções de 45° e de 90°).
fn oito_desvios() -> Vec<(f64, f64)> {
    let e = 1e-9;
    vec![
        (e, 0.0),
        (-e, 0.0),
        (0.0, e),
        (0.0, -e),
        (e, e),
        (e, -e),
        (-e, e),
        (-e, -e),
    ]
}

/// Duas posições (metros do objeto) são a mesma com 1e-9 m.
fn mesmo_ponto(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-9
}

/// B2 (medida da reta), prova 1: da aresta de baixo da frente até a face, sem digitar, mede a perpendicular entre as duas
/// retas paralelas (400 mm) e deixa uma linha-guia por ela, na direção X, em z = 0,400.
#[test]
fn trena_da_aresta_a_face_sem_digitar_mede_400_e_deixa_a_guia_em_z_400() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        let versao = s.versao_do_projeto();
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        clicar_capturando(&mut s, id, v(0.35, 0.0, 0.4), TipoCaptura::Face);
        let medida = s.guias().last().copied().expect("há medida");
        assert!(
            (medida.distancia - 400.0).abs() < 1e-6,
            "{nome}: distância {}",
            medida.distancia
        );
        assert_eq!(medida.texto(), formatar_mm(400.0), "{nome}");
        let guias = guias_do_projeto(&s, id);
        assert_eq!(guias.len(), 1, "{nome}: uma linha-guia");
        let g = &guias[0];
        assert!((g.ponto.z - 0.4).abs() < 1e-9, "{nome}: z {}", g.ponto.z);
        let d = g.direcao.expect("linha-guia tem direção");
        assert!(
            (d.x.abs() - 1.0).abs() < 1e-9 && d.y.abs() < 1e-9 && d.z.abs() < 1e-9,
            "{nome}: direção {d:?}"
        );
        assert!(s.versao_do_projeto() > versao, "{nome}: a guia é um passo");
    }
}

/// B3, prova 3: de uma ponta a outra ponta, mede 600 e não cria nada no modelo.
#[test]
fn medida_de_ponta_a_ponta_mede_600_e_nao_cria_guia() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        let versao = s.versao_do_projeto();
        clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
        clicar_a_2px(&mut s, id, v(0.6, 0.0, 0.72), TipoCaptura::Ponta);
        let medida = s.guias().last().copied().expect("há medida");
        assert!(
            (medida.distancia - 600.0).abs() < 1e-6,
            "{nome}: {}",
            medida.distancia
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: sem passo");
        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}: zero guias");
    }
}

/// B3, prova 3: de uma ponta até um ponto da face, a medida deixa um ponto-guia ali.
#[test]
fn medida_de_ponta_ate_a_face_deixa_ponto_guia_no_fim() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
        clicar_capturando(&mut s, id, v(0.35, 0.0, 0.4), TipoCaptura::Face);
        let guias = guias_do_projeto(&s, id);
        assert_eq!(guias.len(), 1, "{nome}: um ponto-guia");
        assert!(guias[0].direcao.is_none(), "{nome}: é ponto, não reta");
        assert!(
            mesmo_ponto(guias[0].ponto, v(0.35, 0.0, 0.4)),
            "{nome}: ponto {:?}",
            guias[0].ponto
        );
    }
}

/// B3, prova 3: com a trava de X, o clique sobre o vértice (0,6; 0,56; 0,72) é projetado na reta da trava; o ponto-guia sai
/// em (0,6; 0; 0,72), e não no vértice.
#[test]
fn ponta_com_trava_x_ate_vertice_projetado_deixa_ponto_guia_na_reta() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
        s.alternar_trava_na_edicao(EixoMundo::X);
        clicar_com_desvio(&mut s, id, v(0.6, 0.56, 0.72), (0.0, 0.0), TipoCaptura::Ponta);
        assert!(
            s.captura_livre().is_some_and(|c| c.projetada),
            "{nome}: a captura é projetada"
        );
        let guias = guias_do_projeto(&s, id);
        assert_eq!(guias.len(), 1, "{nome}");
        assert!(
            mesmo_ponto(guias[0].ponto, v(0.6, 0.0, 0.72)),
            "{nome}: ponto {:?}",
            guias[0].ponto
        );
    }
}

/// B4, prova 4: dois cliques na mesma aresta dão "Linha-guia sobre a aresta.", uma linha-guia em z = 0 e nenhuma medida. O
/// mesmo gesto de novo dá a mesma mensagem e não faz outro passo.
#[test]
fn dois_cliques_na_mesma_aresta_dao_linha_sobre_a_aresta_sem_medida() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        clicar_a_2px(&mut s, id, v(0.45, 0.0, 0.0), TipoCaptura::Aresta);
        assert_eq!(s.mensagem(), "Linha-guia sobre a aresta.", "{nome}");
        assert!(s.guias().is_empty(), "{nome}: sem medida guardada");
        let guias = guias_do_projeto(&s, id);
        assert_eq!(guias.len(), 1, "{nome}");
        assert!(guias[0].ponto.z.abs() < 1e-9, "{nome}: z {}", guias[0].ponto.z);
        let versao = s.versao_do_projeto();
        // O mesmo gesto de novo: a guia já existe, então não há passo novo.
        clicar_com_desvio(&mut s, id, v(0.2, 0.0, 0.0), (2.0, 2.0), TipoCaptura::Aresta);
        clicar_com_desvio(&mut s, id, v(0.45, 0.0, 0.0), (2.0, 2.0), TipoCaptura::Aresta);
        assert_eq!(s.mensagem(), "Linha-guia sobre a aresta.", "{nome}");
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: sem passo");
        assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}");
    }
}

/// B4, prova 7 (só leitura, segundo clique sobre a aresta): a frase diz por que não cria a guia, e a medida segue: o
/// próximo ponto mede (em só leitura a medida da reta mede igual, com "Linha-guia: …").
#[test]
fn so_leitura_clique_sobre_a_propria_aresta_diz_a_frase_e_a_medida_segue() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        s.definir_somente_leitura(true);
        let versao = s.versao_do_projeto();
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        clicar_a_2px(&mut s, id, v(0.45, 0.0, 0.0), TipoCaptura::Aresta);
        assert_eq!(
            s.mensagem(),
            "Esse ponto fica sobre a própria aresta: escolha outro, ou comece numa ponta para medir ao longo dela.",
            "{nome}"
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}");
        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}: sem guia");
        // A medida segue: o ponto na face mede 400 e, em só leitura, não cria guia.
        clicar_capturando(&mut s, id, v(0.35, 0.0, 0.4), TipoCaptura::Face);
        let medida = s.guias().last().copied().expect("há medida");
        assert!((medida.distancia - 400.0).abs() < 1e-6, "{nome}");
        assert_eq!(s.mensagem(), format!("Linha-guia: {}", formatar_mm(400.0)), "{nome}");
        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}: sem guia");
    }
}

/// B4, prova 9: o clique 1e-9 px fora da aresta, em cada uma das oito direções, dá a mesma linha-guia (± 1e-9).
#[test]
fn clique_na_aresta_com_desvio_de_1e9_px_da_a_mesma_guia_nas_oito_direcoes() {
    for (nome, t, cota) in arranjos() {
        let mut primeira: Option<(DVec3, DVec3)> = None;
        for desvio in oito_desvios() {
            let (mut s, id) = sessao_com_guias(t, cota, |_| {});
            entrar(&mut s, id);
            s.definir_ferramenta(Ferramenta::FitaMetrica);
            clicar_com_desvio(&mut s, id, v(0.2, 0.0, 0.0), desvio, TipoCaptura::Aresta);
            clicar_capturando(&mut s, id, v(0.35, 0.0, 0.4), TipoCaptura::Face);
            let guias = guias_do_projeto(&s, id);
            assert_eq!(guias.len(), 1, "{nome} {desvio:?}");
            let g = (guias[0].ponto, guias[0].direcao.expect("reta"));
            match primeira {
                None => primeira = Some(g),
                Some((p, d)) => {
                    assert!(mesmo_ponto(g.0, p), "{nome} {desvio:?}: {:?} ≠ {p:?}", g.0);
                    assert!(mesmo_ponto(g.1, d), "{nome} {desvio:?}: {:?} ≠ {d:?}", g.1);
                }
            }
        }
    }
}

