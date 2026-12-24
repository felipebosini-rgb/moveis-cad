//! A Trena no modo de edição do modelo livre cria linhas-guia e pontos-guia (2D, PR 2). Aqui ficam as provas pela sessão:
//! o clique, a medida, a guia gravada, a Borracha e o "Apagar guias". As guias se leem do projeto, não da tela.
//!
//! A caixa é de 600 x 560 x 720 mm, com canto em (0, 0, 0) no sistema do objeto. Cada prova roda em dois arranjos: o
//! objeto na origem, e girado 37° em (1234,5; −678,9) mm, na cota 2800 mm.

use editor::fita::EixoMundo;
use editor::inferencia::{TipoCaptura, mundo_de_metros};
use editor::medida::formatar_mm;
use editor::{ErroFita, Ferramenta, Medicao, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::guias::{GuiaLivre, criar_linha_guia, criar_ponto_guia};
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
    let mut m = de_geometria(&caixa_em_mm(LADOS).expect("caixa"))
        .expect("abre")
        .0;
    guias_de(&mut m);
    sessao_com_modelo(m, posicao, cota_mm)
}

/// A mesma sessão de `sessao_com_guias`, com o modelo `m` no lugar da caixa (o passo 11 usa o modelo de 770 caixas).
fn sessao_com_modelo(
    m: ModeloLivre,
    posicao: Transformacao,
    cota_mm: f64,
) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(L, A);
    let id = s.inserir_modelo_livre().expect("inserir");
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
    mover_para(s, id, p_m);
    let t = t_do_objeto(s, id);
    let (x, y) = pixel_da_sessao(s, mundo_de_metros(&t, p_m));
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

/// Move o cursor até o ponto (metros do objeto), sem conferir a captura: para as posições em que a trava a muda.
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

/// Digita a medida no rodapé e dá Enter, como quem usa.
fn digitar_e_enter(s: &mut Sessao, texto: &str) -> Result<Medicao, ErroFita> {
    s.fita_definir_texto(texto);
    s.fita_enter()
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
        clicar_com_desvio(
            &mut s,
            id,
            v(0.6, 0.56, 0.72),
            (0.0, 0.0),
            TipoCaptura::Ponta,
        );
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
        assert!(
            guias[0].ponto.z.abs() < 1e-9,
            "{nome}: z {}",
            guias[0].ponto.z
        );
        let versao = s.versao_do_projeto();
        // O mesmo gesto de novo: a guia já existe, então não há passo novo.
        clicar_com_desvio(
            &mut s,
            id,
            v(0.2, 0.0, 0.0),
            (2.0, 2.0),
            TipoCaptura::Aresta,
        );
        clicar_com_desvio(
            &mut s,
            id,
            v(0.45, 0.0, 0.0),
            (2.0, 2.0),
            TipoCaptura::Aresta,
        );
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
        assert_eq!(
            s.mensagem(),
            format!("Linha-guia: {}", formatar_mm(400.0)),
            "{nome}"
        );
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

/// B5, tabela da digitada, linha 1: sem trava, da aresta até o cursor na face (0,2; 0; 0,4) com 250 dá a guia em z = 0,250,
/// na direção X, e a medida é a digitada.
#[test]
fn digitada_sem_trava_da_aresta_com_cursor_na_face_guia_em_z_250() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.2, 0.0, 0.4));
        let medida = digitar_e_enter(&mut s, "250").expect("mede");
        conferir_guia_da_aresta(&s, id, nome, 0.25);
        conferir_digitada(&medida, nome, 250.0);
    }
}

/// B5, tabela, linha 2: sem trava, cursor (0,35; 0; 0,4) e 250,25 dá a guia em z = 0,25025 e a distância 250,25.
#[test]
fn digitada_sem_trava_com_decimal_sai_em_z_025025() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let medida = digitar_e_enter(&mut s, "250,25").expect("mede");
        conferir_guia_da_aresta(&s, id, nome, 0.25025);
        conferir_digitada(&medida, nome, 250.25);
    }
}

/// B5, tabela, linha 3: cursor quase ao longo da aresta, (0,5; 0; 0,05), com 250: a guia sai em z = 0,250.
#[test]
fn digitada_com_cursor_quase_ao_longo_da_aresta_guia_em_z_250() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.5, 0.0, 0.05));
        let medida = digitar_e_enter(&mut s, "250").expect("mede");
        conferir_guia_da_aresta(&s, id, nome, 0.25);
        conferir_digitada(&medida, nome, 250.0);
    }
}

/// B5, tabela, linha 4: cursor em cima da própria aresta (captura `Aresta`): "Aponte para o lado…"; a caixa e o ponto
/// inicial ficam, e o cursor na face depois faz a medida com o mesmo 250.
#[test]
fn digitada_em_cima_da_propria_aresta_pede_o_lado_e_o_inicio_fica() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mirar(
            &mut s,
            id,
            v(0.45, 0.0, 0.0),
            (0.0, 0.0),
            TipoCaptura::Aresta,
        );
        let erro = digitar_e_enter(&mut s, "250").expect_err("sem lado");
        assert_eq!(erro, ErroFita::SemDirecao, "{nome}");
        assert_eq!(
            s.mensagem(),
            "Aponte para o lado da aresta antes de digitar a medida.",
            "{nome}"
        );
        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}: sem guia");
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let medida = s.fita_enter().expect("a medida segue");
        conferir_guia_da_aresta(&s, id, nome, 0.25);
        conferir_digitada(&medida, nome, 250.0);
    }
}

/// B5, tabela, linha 5: com a trava de X (paralela à aresta), qualquer cursor: "Aponte para o lado…".
#[test]
fn digitada_com_trava_x_paralela_a_aresta_pede_o_lado() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        s.alternar_trava_na_edicao(EixoMundo::X);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let erro = digitar_e_enter(&mut s, "250").expect_err("paralela");
        assert_eq!(erro, ErroFita::SemDirecao, "{nome}");
        assert_eq!(
            s.mensagem(),
            "Aponte para o lado da aresta antes de digitar a medida.",
            "{nome}"
        );
        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}");
    }
}

/// B5, tabela, linha 6: com a trava de Z, cursor (0,35; 0; 0,4) e 250: a guia sai em z = 0,250.
#[test]
fn digitada_com_trava_z_guia_em_z_250() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let medida = digitar_e_enter(&mut s, "250").expect("mede");
        conferir_guia_da_aresta(&s, id, nome, 0.25);
        conferir_digitada(&medida, nome, 250.0);
    }
}

/// B5, prova 3: com a trava de X, da ponta (0; 0; 0,72) e o cursor na face, 300 põe um ponto-guia em (0,3; 0; 0,72).
#[test]
fn digitada_com_trava_x_da_ponta_deixa_ponto_guia_em_x_0_3() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
        s.alternar_trava_na_edicao(EixoMundo::X);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let medida = digitar_e_enter(&mut s, "300").expect("mede");
        conferir_digitada_ou_de_ponto(&medida, nome, 300.0);
        let guias = guias_do_projeto(&s, id);
        assert_eq!(guias.len(), 1, "{nome}");
        assert!(guias[0].direcao.is_none(), "{nome}: ponto-guia");
        assert!(
            mesmo_ponto(guias[0].ponto, v(0.3, 0.0, 0.72)),
            "{nome}: {:?}",
            guias[0].ponto
        );
    }
}

/// B5, prova 7 (só leitura): a digitada de 250 mede 250, a mensagem é a de "Linha-guia: …", a versão não muda e não há guia.
#[test]
fn so_leitura_a_digitada_de_250_mede_e_nao_cria_guia() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        s.definir_somente_leitura(true);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let versao = s.versao_do_projeto();
        let medida = digitar_e_enter(&mut s, "250").expect("mede");
        conferir_digitada(&medida, nome, 250.0);
        assert_eq!(
            s.mensagem(),
            format!("Linha-guia: {}", formatar_mm(250.0)),
            "{nome}"
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}");
        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}: sem guia");
    }
}

/// B5, prova 8: com 200 pontos-guia, a digitada de 250 mede, guarda a medida e avisa "demais"; e um ponto longe demais
/// (2000000 mm, com a trava de X) também mede e avisa.
#[test]
fn limite_de_200_guias_avisa_e_a_medida_existe() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |m| {
            for i in 0..200 {
                criar_ponto_guia(m, v(10.0 + f64::from(i), 500.0, 0.0)).expect("ponto");
            }
        });
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let medida = digitar_e_enter(&mut s, "250").expect("mede");
        conferir_digitada(&medida, nome, 250.0);
        assert_eq!(
            s.mensagem(),
            format!(
                "{}. Há linhas-guia demais neste modelo (200): apague algumas para guardar esta.",
                formatar_mm(250.0)
            ),
            "{nome}"
        );
        assert_eq!(s.guias().len(), 1, "{nome}");
        assert_eq!(guias_do_projeto(&s, id).len(), 200, "{nome}");

        clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
        s.alternar_trava_na_edicao(EixoMundo::X);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let longe = digitar_e_enter(&mut s, "2000000").expect("mede");
        conferir_digitada_ou_de_ponto(&longe, nome, 2_000_000.0);
        assert_eq!(
            s.mensagem(),
            format!(
                "{}. O ponto fica longe demais para guardar a linha-guia.",
                formatar_mm(2_000_000.0)
            ),
            "{nome}"
        );
        assert_eq!(s.guias().len(), 2, "{nome}: o Medicao existe");
        assert_eq!(guias_do_projeto(&s, id).len(), 200, "{nome}");
    }
}

/// Uma guia de aresta (linha em X) no nível `z` (metros), a única do modelo.
fn conferir_guia_da_aresta(s: &Sessao, id: Id<ObjetoLivre>, nome: &str, z: f64) {
    let guias = guias_do_projeto(s, id);
    assert_eq!(guias.len(), 1, "{nome}: uma linha-guia");
    let g = &guias[0];
    assert!(
        (g.ponto.z - z).abs() < 1e-9,
        "{nome}: z {} ≠ {z}",
        g.ponto.z
    );
    let d = g.direcao.expect("linha-guia tem direção");
    assert!(
        (d.x.abs() - 1.0).abs() < 1e-9 && d.y.abs() < 1e-9 && d.z.abs() < 1e-9,
        "{nome}: direção {d:?}"
    );
}

/// A medida digitada: a distância em mm (1e-6), o texto igual ao de `formatar_mm` e a marca de digitada.
fn conferir_digitada(medida: &Medicao, nome: &str, mm: f64) {
    assert!(medida.digitada, "{nome}: marcada como digitada");
    assert!(
        (medida.distancia - mm).abs() < 1e-6,
        "{nome}: distância {} ≠ {mm}",
        medida.distancia
    );
    assert_eq!(medida.texto(), formatar_mm(mm), "{nome}");
}

/// A distância de uma medida, mesmo que ela não seja digitada (1e-6 mm) e o texto igual.
fn conferir_digitada_ou_de_ponto(medida: &Medicao, nome: &str, mm: f64) {
    assert!(
        (medida.distancia - mm).abs() < 1e-6,
        "{nome}: distância {} ≠ {mm}",
        medida.distancia
    );
    assert_eq!(medida.texto(), formatar_mm(mm), "{nome}");
}

/// Correção da sentada 2D-2a, item 3: dois cliques no mesmo lugar da aresta, sem mover, dão a linha-guia sobre a aresta
/// (e não o aviso de "mesmo ponto"), e nenhuma medida.
#[test]
fn dois_cliques_no_mesmo_ponto_da_aresta_dao_linha_sobre_a_aresta() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        assert_eq!(s.mensagem(), "Linha-guia sobre a aresta.", "{nome}");
        assert!(s.guias().is_empty(), "{nome}: sem medida guardada");
        let guias = guias_do_projeto(&s, id);
        assert_eq!(guias.len(), 1, "{nome}");
        assert!(
            guias[0].ponto.z.abs() < 1e-9,
            "{nome}: z {}",
            guias[0].ponto.z
        );
    }
}

/// B5, prova 2 (com a correção da sentada 2D-2a): depois da guia a 250, medir da aresta até a guia dá 250 e não cria
/// outra; da guia até a face em z = 0,400 dá 150 e a segunda guia. O cursor da segunda parte fica em x = 0,45: em
/// x = 0,35 cai na vertical do ponto inicial (captura `Eixo`), não na face.
#[test]
fn medir_ate_a_guia_nao_cria_outra_e_a_guia_ate_a_face_da_150() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        digitar_e_enter(&mut s, "250").expect("guia a 250");
        let versao = s.versao_do_projeto();
        assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}");

        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        clicar_com_desvio(
            &mut s,
            id,
            v(0.35, 0.0, 0.25),
            (2.0, 2.0),
            TipoCaptura::Guia,
        );
        let medida = s.guias().last().copied().expect("medida");
        conferir_digitada_ou_de_ponto(&medida, nome, 250.0);
        assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}: não cria outra");
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: sem passo");

        clicar_com_desvio(
            &mut s,
            id,
            v(0.35, 0.0, 0.25),
            (2.0, 2.0),
            TipoCaptura::Guia,
        );
        clicar_capturando(&mut s, id, v(0.45, 0.0, 0.4), TipoCaptura::Face);
        let medida = s.guias().last().copied().expect("medida");
        conferir_digitada_ou_de_ponto(&medida, nome, 150.0);
        let guias = guias_do_projeto(&s, id);
        assert_eq!(guias.len(), 2, "{nome}: a segunda guia");
        assert!(
            guias.iter().any(|g| (g.ponto.z - 0.4).abs() < 1e-9),
            "{nome}: uma guia em z = 0,400"
        );
    }
}

/// Distância entre dois pontos (mm, no mundo) e se dois pontos são o mesmo a `tol`.
fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// B6, passo 6 (prévia e rodapé): com a Trena, a aresta em (0,2; 0; 0) e o cursor em (0,35; 0; 0,4), o rodapé diz
/// "Distância: 400 mm" (ponto a ponto seria 427,2); o trecho da medida vai de (0,35; 0; 0) a (0,35; 0; 0,4); a reta
/// futura tem 40 000 mm, é paralela ao eixo X do objeto e passa por z = 0,4. Com a Linha, o mesmo cursor mede 427,2 e
/// não há reta futura.
#[test]
fn previa_e_rodape_da_trena_mostram_a_medida_da_reta() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let rodape = s.status();
        assert!(
            rodape.contains(&format!("Distância: {}", formatar_mm(400.0))),
            "{nome}: rodapé {rodape}"
        );
        assert!(
            !rodape.contains(&formatar_mm(427.2)),
            "{nome}: o rodapé não é o ponto a ponto: {rodape}"
        );

        let ob = t_do_objeto(&s, id);
        let ponta = mundo_de_metros(&ob, v(0.35, 0.0, 0.0));
        let topo = mundo_de_metros(&ob, v(0.35, 0.0, 0.4));
        let trecho = s.linha_da_medida_livre().expect("trecho da medida");
        assert!(
            dist3(trecho.a, ponta) < 1e-6 && dist3(trecho.b, topo) < 1e-6,
            "{nome}: trecho {:?} → {:?}",
            trecho.a,
            trecho.b
        );

        let futura = s.linha_da_guia_futura().expect("reta futura");
        assert!(
            (dist3(futura.a, futura.b) - 40_000.0).abs() < 1e-6,
            "{nome}: comprimento {}",
            dist3(futura.a, futura.b)
        );
        let meio = [
            (futura.a[0] + futura.b[0]) / 2.0,
            (futura.a[1] + futura.b[1]) / 2.0,
            (futura.a[2] + futura.b[2]) / 2.0,
        ];
        assert!(dist3(meio, topo) < 1e-6, "{nome}: a reta passa pelo cursor");
        let u = [
            (futura.b[0] - futura.a[0]) / 40_000.0,
            (futura.b[1] - futura.a[1]) / 40_000.0,
            (futura.b[2] - futura.a[2]) / 40_000.0,
        ];
        let eixo_x = ob.aplicar_vetor([1.0, 0.0, 0.0]);
        let paralelo = u[0] * eixo_x[0] + u[1] * eixo_x[1] + u[2] * eixo_x[2];
        assert!(
            paralelo.abs() > 1.0 - 1e-9,
            "{nome}: paralela ao X do objeto"
        );

        // Com a Linha, o mesmo cursor é a distância ponto a ponto, e não há reta futura.
        // Aqui o clique é no pixel exato da aresta: com 2 px o ponto inicial saía em x = 206 mm, e o número não é 427,2.
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_capturando(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        assert!(
            s.status().contains(&formatar_mm(427.2)),
            "{nome}: a Linha mede ponto a ponto: {}",
            s.status()
        );
        assert!(
            s.linha_da_guia_futura().is_none(),
            "{nome}: sem reta futura fora da Trena"
        );
    }
}

/// Cria a linha-guia em z = 0,25 (paralela a X) pela Trena: aresta de baixo, cursor na face, digitada 250.
fn criar_guia_em_250(s: &mut Sessao, id: Id<ObjetoLivre>) {
    clicar_a_2px(s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
    mover_para(s, id, v(0.35, 0.0, 0.4));
    digitar_e_enter(s, "250").expect("guia a 250");
}

/// O pixel, na sessão, do ponto (metros do objeto), para a borracha e os cliques.
fn pixel_de(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3) -> (f64, f64) {
    let t = t_do_objeto(s, id);
    pixel_da_sessao(s, mundo_de_metros(&t, p_m))
}

/// Quantas arestas o modelo gravado tem.
fn arestas_do_projeto(s: &Sessao, id: Id<ObjetoLivre>) -> usize {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    m.modelo().edges.len()
}

/// Se o modelo gravado tem a aresta entre os dois pontos (metros do objeto), em qualquer ordem.
fn tem_aresta_entre(s: &Sessao, id: Id<ObjetoLivre>, a: DVec3, b: DVec3) -> bool {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    let mo = m.modelo();
    mo.edges.values().any(|e| {
        let (pa, pb) = (mo.vertices[&e.a].p, mo.vertices[&e.b].p);
        (pa.distance(a) < 1e-9 && pb.distance(b) < 1e-9)
            || (pa.distance(b) < 1e-9 && pb.distance(a) < 1e-9)
    })
}

/// B7, prova 5 (Borracha e a guia, parte 1): a borracha sobre a guia, fora da caixa, apaga só a guia num passo, as 12
/// arestas ficam, as medidas da sessão saem junto; o Ctrl+Z devolve a guia.
#[test]
fn borracha_sobre_a_guia_apaga_so_ela_num_passo_e_o_ctrl_z_devolve() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        criar_guia_em_250(&mut s, id);
        assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}");
        assert_eq!(
            arestas_do_projeto(&s, id),
            12,
            "{nome}: a caixa tem 12 arestas"
        );
        let versao = s.versao_do_projeto();

        s.definir_ferramenta(Ferramenta::Borracha);
        let (x, y) = pixel_de(&mut s, id, v(-0.3, 0.0, 0.25));
        s.borracha_apertar((x, y));
        s.borracha_soltar();

        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}: a guia saiu");
        assert_eq!(
            arestas_do_projeto(&s, id),
            12,
            "{nome}: as 12 arestas ficam"
        );
        assert!(
            s.guias().is_empty(),
            "{nome}: a medida da sessão saiu junto"
        );
        assert_eq!(s.versao_do_projeto(), versao + 1, "{nome}: um passo");

        s.desfazer();
        assert_eq!(
            guias_do_projeto(&s, id).len(),
            1,
            "{nome}: Ctrl+Z devolve a guia"
        );
    }
}

/// B7, prova 5 (parte 2): a guia deitada sobre a aresta de baixo. Com a borracha sobre a aresta, sai a aresta e a guia
/// fica (a aresta tem prioridade sobre a guia).
#[test]
fn borracha_sobre_aresta_com_guia_por_cima_apaga_so_a_aresta() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        assert_eq!(
            guias_do_projeto(&s, id).len(),
            1,
            "{nome}: a guia sobre a aresta"
        );

        s.definir_ferramenta(Ferramenta::Borracha);
        let (x, y) = pixel_de(&mut s, id, v(0.2, 0.0, 0.0));
        s.borracha_apertar((x, y));
        s.borracha_soltar();

        assert!(
            !tem_aresta_entre(&s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0)),
            "{nome}: a aresta de baixo saiu"
        );
        assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}: a guia fica");
        assert_eq!(arestas_do_projeto(&s, id), 11, "{nome}: só uma aresta saiu");
    }
}

/// B7, prova 5 (parte 3): um arrasto que passa pela guia e pela aresta de baixo apaga as duas num passo.
#[test]
fn arrasto_que_passa_por_aresta_e_guia_apaga_as_duas_num_passo() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        criar_guia_em_250(&mut s, id);
        let versao = s.versao_do_projeto();

        s.definir_ferramenta(Ferramenta::Borracha);
        let de = pixel_de(&mut s, id, v(-0.3, 0.0, 0.25));
        let ate = pixel_de(&mut s, id, v(0.2, 0.0, 0.0));
        s.borracha_apertar(de);
        s.borracha_arrastar(de, ate);
        s.borracha_soltar();

        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}: a guia saiu");
        assert!(
            !tem_aresta_entre(&s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0)),
            "{nome}: a aresta de baixo saiu"
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: as duas num passo"
        );
    }
}

/// B7, prova 5 (parte 4): com a borracha apertada sobre a guia, a guia aparece na cor da borracha; Esc no meio cancela
/// o arrasto, e soltar depois não apaga nada.
#[test]
fn borracha_marca_a_guia_na_cor_da_borracha_e_esc_no_meio_cancela() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        criar_guia_em_250(&mut s, id);
        let versao = s.versao_do_projeto();

        s.definir_ferramenta(Ferramenta::Borracha);
        let (x, y) = pixel_de(&mut s, id, v(-0.3, 0.0, 0.25));
        s.borracha_apertar((x, y));
        assert!(
            s.linhas_das_guias()
                .iter()
                .any(|l| l.cor == [200, 40, 40, 255]),
            "{nome}: a guia marcada sai na cor da borracha"
        );

        s.esc_na_edicao_livre();
        s.borracha_soltar();
        assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}: a guia fica");
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: sem passo");
        assert!(
            !s.linhas_das_guias()
                .iter()
                .any(|l| l.cor == [200, 40, 40, 255]),
            "{nome}: sem marca depois do Esc"
        );
    }
}

/// B8, prova 6 ("Apagar guias"): com três guias (duas linhas e um ponto-guia), o comando tira as três num passo; o
/// Ctrl+Z devolve as três; sem guia, não há passo. `tem_guias_livres` é verdadeiro antes, falso depois e falso fora do
/// modo.
#[test]
fn apagar_guias_tira_as_tres_num_passo_e_o_ctrl_z_devolve() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        criar_guia_em_250(&mut s, id);
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        clicar_capturando(&mut s, id, v(0.45, 0.0, 0.4), TipoCaptura::Face);
        clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
        clicar_capturando(&mut s, id, v(0.5, 0.0, 0.6), TipoCaptura::Face);
        assert_eq!(guias_do_projeto(&s, id).len(), 3, "{nome}: três guias");
        assert!(s.tem_guias_livres(), "{nome}: tem guia antes");

        let versao = s.versao_do_projeto();
        s.apagar_guias_livres();
        assert!(guias_do_projeto(&s, id).is_empty(), "{nome}: as três saem");
        assert!(s.guias().is_empty(), "{nome}: as medidas da sessão saem");
        assert_eq!(s.versao_do_projeto(), versao + 1, "{nome}: um passo");
        assert!(!s.tem_guias_livres(), "{nome}: sem guia depois");

        s.desfazer();
        assert_eq!(
            guias_do_projeto(&s, id).len(),
            3,
            "{nome}: o Ctrl+Z devolve as três"
        );

        s.apagar_guias_livres();
        let versao = s.versao_do_projeto();
        s.apagar_guias_livres();
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: sem guia, sem passo");

        s.fechar_modo();
        assert!(!s.tem_guias_livres(), "{nome}: fora do modo, falso");
    }
}

/// B8, prova 7 (resto, com só leitura): com guia já gravada no modelo, "Apagar guias" não a tira, limpa as medidas da
/// sessão e a frase diz que as guias do modelo ficam; depois disso `tem_guias_livres` é falso.
#[test]
fn so_leitura_apagar_guias_nao_tira_a_guia_do_modelo() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |_| {});
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        criar_guia_em_250(&mut s, id);
        assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}");
        s.definir_somente_leitura(true);
        let versao = s.versao_do_projeto();

        s.apagar_guias_livres();
        assert_eq!(
            guias_do_projeto(&s, id).len(),
            1,
            "{nome}: a guia do modelo fica"
        );
        assert!(s.guias().is_empty(), "{nome}: as medidas da sessão saem");
        assert_eq!(
            s.mensagem(),
            "Projeto só para leitura: as linhas-guia do modelo ficam.",
            "{nome}"
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: sem passo");
        assert!(
            !s.tem_guias_livres(),
            "{nome}: sem medida e só leitura, falso"
        );
    }
}

/// Passo 11 (medição, só faz sentido em release): o clique que cria o ponto-guia, com o modelo de 770 caixas
/// (`casos::caixas_diretas`). Cada medida: a ponta do topo de uma caixa e, depois, o centro do topo da mesma caixa; o
/// segundo clique cria o ponto-guia. São 20 cliques; imprime média e máximo do segundo.
/// `cargo test --release -p editor --test trena_livre -- --ignored --nocapture tempo_do_clique_que_cria_guia`.
#[test]
#[ignore = "medição: rode em release com --ignored --nocapture"]
fn tempo_do_clique_que_cria_guia_com_770_caixas() {
    use std::time::{Duration, Instant};
    let modelo = modelo_livre::casos::caixas_diretas(770);
    let (mut s, id) = sessao_com_modelo(modelo, identidade(), 0.0);
    // Os 770 caixas ocupam 70 m: numa tela de 1000 px, a caixa tem 8 px e a ponta vence o centro do topo. Tela de 8000 px
    // deixa a caixa com uns 70 px, e o clique no centro do topo pega a face.
    s.definir_viewport(8000.0, 6400.0);
    s.entrar_na_edicao_livre(id).expect("entrar");
    s.enquadrar_selecao();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let cid = id_na_cena(&mut s, id);
    let mut tempos = Vec::new();
    for i in 0..20usize {
        let x0 = (i % 100) as f64 * 0.7;
        let y0 = (i / 100) as f64 * 0.7;
        let ponta = v(x0, y0, 0.6);
        let centro = v(x0 + 0.3, y0 + 0.3, 0.6);
        clicar_a_2px(&mut s, id, ponta, TipoCaptura::Ponta);
        mover_para(&mut s, id, centro);
        let (x, y) = pixel_de(&mut s, id, centro);
        let antes = guias_do_projeto(&s, id).len();
        let t = Instant::now();
        s.clicar_em(cid, x, y, Modificadores::default());
        tempos.push(t.elapsed());
        assert_eq!(
            guias_do_projeto(&s, id).len(),
            antes + 1,
            "o clique {i} cria o ponto-guia"
        );
    }
    let total: Duration = tempos.iter().sum();
    let maximo = tempos.iter().max().copied().unwrap_or_default();
    println!(
        "TEMPO clique que cria guia (770 caixas, 20 cliques): média {:?}, máximo {maximo:?}",
        total / 20
    );
}

/// Passo 11, correção 2 (medição, só release): `tem_guias_livres` chamado 1 000 vezes com o modelo de 770 caixas e 3
/// linhas-guia. A média tem de ficar abaixo de 0,05 ms.
/// `cargo test --release -p editor --test trena_livre -- --ignored --nocapture tempo_de_tem_guias_livres`.
#[test]
#[ignore = "medição: rode em release com --ignored --nocapture"]
fn tempo_de_tem_guias_livres_com_770_caixas_e_3_guias() {
    use std::time::{Duration, Instant};
    let mut modelo = modelo_livre::casos::caixas_diretas(770);
    for y in [0.1, 0.2, 0.3] {
        criar_linha_guia(&mut modelo, v(0.0, y, 0.6), v(1.0, 0.0, 0.0)).expect("guia");
    }
    let (mut s, id) = sessao_com_modelo(modelo, identidade(), 0.0);
    s.entrar_na_edicao_livre(id).expect("entrar");
    assert!(
        s.tem_guias_livres(),
        "com 3 guias no modelo, o botão fica habilitado"
    );
    let mut total = Duration::ZERO;
    for _ in 0..1000 {
        let t = Instant::now();
        let _ = s.tem_guias_livres();
        total += t.elapsed();
    }
    let media = total / 1000;
    println!("TEMPO tem_guias_livres (770 caixas, 3 guias): média {media:?} em 1000 chamadas");
    assert!(
        media < Duration::from_micros(50),
        "a média {media:?} passa de 0,05 ms"
    );
}

/// Uma sessão no modo, com a Trena na mão e as guias de `guias_de` já no modelo.
fn com_a_trena(
    t: Transformacao,
    cota: f64,
    guias_de: impl FnOnce(&mut ModeloLivre),
) -> (Sessao, Id<ObjetoLivre>) {
    let (mut s, id) = sessao_com_guias(t, cota, guias_de);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    (s, id)
}

/// Apaga toda a geometria do modelo em edição, como quem usa: Selecionar, a caixa por cima de tudo e Delete.
fn apagar_a_geometria(s: &mut Sessao, id: Id<ObjetoLivre>) {
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.selecionar_caixa_na_edicao((0.0, 0.0), (L, A), Modificadores::default());
    s.apagar_escolhidos_livres();
    assert_eq!(arestas_do_projeto(s, id), 0, "a geometria saiu");
}

/// Apagar a geometria, mexer nas guias do modelo já vazio e sair: o Ctrl+Z traz o objeto de volta **com** a geometria, e
/// o Ctrl+Y o tira de novo. O objeto nunca fica no projeto vazio e fora do modo, onde ninguém o vê.
#[test]
fn desfazer_a_saida_do_modelo_vazio_passa_pelos_passos_de_guia() {
    for (nome, t, cota) in arranjos() {
        for apagar in [true, false] {
            let (mut s, id) = com_a_trena(t, cota, |_| {});
            criar_guia_em_250(&mut s, id);
            apagar_a_geometria(&mut s, id);
            if apagar {
                s.apagar_guias_livres();
            } else {
                // Outra guia, a partir da que ficou no modelo sem geometria.
                s.definir_ferramenta(Ferramenta::FitaMetrica);
                clicar_capturando(&mut s, id, v(0.3, 0.0, 0.25), TipoCaptura::Guia);
                mover_para(&mut s, id, v(0.3, 0.0, 0.6));
                digitar_e_enter(&mut s, "100").expect("mede");
            }
            s.sair_da_edicao_livre();
            let existe = |s: &Sessao| s.projeto().modelos_livres().obter(id).is_some();
            assert!(!existe(&s), "{nome}: o vazio sai do projeto");

            s.desfazer();
            assert!(existe(&s), "{nome}: o objeto volta");
            assert_eq!(arestas_do_projeto(&s, id), 12, "{nome}: com a geometria");
            assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}: e com a guia");

            s.refazer();
            assert!(!existe(&s), "{nome}: refazer tira o objeto de novo");
            s.desfazer();
            assert_eq!(arestas_do_projeto(&s, id), 12, "{nome}: e desfazer o traz");
        }
    }
}

/// Dentro do modo, o modelo vazio é o que se está editando: Ctrl+Z e Ctrl+Y andam um passo por vez.
#[test]
fn no_modo_o_modelo_vazio_desfaz_e_refaz_um_passo_por_vez() {
    let (mut s, id) = com_a_trena(identidade(), 0.0, |_| {});
    criar_guia_em_250(&mut s, id);
    apagar_a_geometria(&mut s, id);
    s.apagar_guias_livres();
    s.desfazer();
    assert_eq!(arestas_do_projeto(&s, id), 0);
    assert_eq!(guias_do_projeto(&s, id).len(), 1);
    s.desfazer();
    assert_eq!(arestas_do_projeto(&s, id), 12);
    s.refazer();
    assert_eq!(arestas_do_projeto(&s, id), 0);
    assert_eq!(
        guias_do_projeto(&s, id).len(),
        1,
        "um passo só: a guia ainda está"
    );
    assert_eq!(s.editando_livre(), Some(id));
}

/// Com a trava, o sentido é o do cursor: da aresta de cima da frente (z = 0,72), o cursor embaixo leva a guia para
/// baixo. A medida guardada é o trecho perpendicular.
#[test]
fn digitada_com_trava_z_para_baixo_guia_em_z_470() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = com_a_trena(t, cota, |_| {});
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.72), TipoCaptura::Aresta);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        mover_para(&mut s, id, v(0.35, 0.0, 0.4));
        let medida = digitar_e_enter(&mut s, "250").expect("mede");
        conferir_digitada(&medida, nome, 250.0);
        conferir_guia_da_aresta(&s, id, nome, 0.47);
    }
}

/// O limite da trava é 15°: contra uma reta a 14° do X, a trava de X não tem lado; a 16°, tem, e a distância é a
/// perpendicular. O trecho não anda no eixo travado, e por isso não sai na cor dele.
#[test]
fn trava_a_14_graus_da_reta_pede_o_lado_e_a_16_mede() {
    for (nome, t, cota) in arranjos() {
        for (graus, mede) in [(14.0_f64, false), (16.0, true)] {
            let (sen, cos) = graus.to_radians().sin_cos();
            let (mut s, id) = com_a_trena(t, cota, |m| {
                criar_linha_guia(m, v(0.2, 0.0, 0.3), v(cos, 0.0, sen)).expect("inclinada");
            });
            let inicio = v(0.2 + 0.1 * cos, 0.0, 0.3 + 0.1 * sen);
            clicar_capturando(&mut s, id, inicio, TipoCaptura::Guia);
            s.alternar_trava_na_edicao(EixoMundo::X);
            mover_para(&mut s, id, v(0.5, 0.0, inicio.z));
            let trecho = s.linha_da_medida_livre().expect("trecho");
            assert_ne!(
                trecho.cor,
                EixoMundo::X.cor(),
                "{nome} {graus}: o trecho é perpendicular à reta, não anda no X"
            );
            match digitar_e_enter(&mut s, "100") {
                Ok(medida) => {
                    assert!(mede, "{nome} {graus}: devia pedir o lado");
                    conferir_digitada(&medida, nome, 100.0);
                    let g = guias_do_projeto(&s, id)[1];
                    let d = g.direcao.expect("reta");
                    let w = g.ponto - v(0.2, 0.0, 0.3);
                    let distancia = (w - d * w.dot(d)).length();
                    assert!((distancia - 0.1).abs() < 1e-9, "{nome}: {distancia}");
                    assert!(w.dot(v(sen, 0.0, -cos)) > 0.0, "{nome}: do lado do cursor");
                }
                Err(erro) => {
                    assert!(!mede, "{nome} {graus}: devia medir");
                    assert_eq!(erro, ErroFita::SemDirecao, "{nome}");
                    assert_eq!(guias_do_projeto(&s, id).len(), 1, "{nome}");
                }
            }
        }
    }
}

/// O meio de uma aresta e o cruzamento de duas linhas-guia são pontos, embora o alvo deles seja a aresta e a guia: a
/// medida é a de ponto a ponto, e o fim deixa um ponto-guia.
#[test]
fn do_meio_e_do_cruzamento_a_medida_e_de_ponto() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = com_a_trena(t, cota, |m| {
            criar_linha_guia(m, v(0.0, 0.0, 0.5), v(1.0, 0.0, 0.0)).expect("deitada");
            criar_linha_guia(m, v(0.2, 0.0, 0.0), v(0.0, 0.0, 1.0)).expect("em pé");
        });
        for (inicio, tipo) in [
            (v(0.3, 0.0, 0.0), TipoCaptura::Meio),
            (v(0.2, 0.0, 0.5), TipoCaptura::PontoGuia),
        ] {
            let fim = v(0.42, 0.0, 0.3);
            let antes = guias_do_projeto(&s, id).len();
            clicar_capturando(&mut s, id, inicio, tipo);
            assert!(s.linha_da_guia_futura().is_none(), "{nome} {tipo:?}");
            clicar_capturando(&mut s, id, fim, TipoCaptura::Face);
            let medida = s.guias().last().copied().expect("medida");
            let esperado = (fim - inicio).length() * 1000.0;
            assert!(
                (medida.distancia - esperado).abs() < 1e-6,
                "{nome} {tipo:?}: {} ≠ {esperado}",
                medida.distancia
            );
            let guias = guias_do_projeto(&s, id);
            assert_eq!(guias.len(), antes + 1, "{nome} {tipo:?}");
            assert!(guias[antes].direcao.is_none(), "{nome} {tipo:?}: é ponto");
            s.desfazer();
        }
        // Terminar no cruzamento não cria um ponto-guia por cima dele.
        let versao = s.versao_do_projeto();
        clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
        clicar_capturando(&mut s, id, v(0.2, 0.0, 0.5), TipoCaptura::PontoGuia);
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: sem passo");
    }
}

/// A medida guardada de uma reta é o trecho perpendicular: de (0,35; 0; 0) a (0,35; 0; 0,4), não do ponto do primeiro
/// clique.
#[test]
fn a_medida_guardada_da_reta_e_o_trecho_perpendicular() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = com_a_trena(t, cota, |_| {});
        clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
        clicar_capturando(&mut s, id, v(0.35, 0.0, 0.4), TipoCaptura::Face);
        let medida = s.guias().last().copied().expect("medida");
        let ob = t_do_objeto(&s, id);
        assert!(
            dist3(medida.inicio, mundo_de_metros(&ob, v(0.35, 0.0, 0.0))) < 1e-6
                && dist3(medida.fim, mundo_de_metros(&ob, v(0.35, 0.0, 0.4))) < 1e-6,
            "{nome}: {medida:?}"
        );
    }
}

/// Em só leitura não nasce guia, e a prévia da reta futura não a promete.
#[test]
fn so_leitura_nao_mostra_a_reta_futura() {
    let (mut s, id) = com_a_trena(identidade(), 0.0, |_| {});
    s.definir_somente_leitura(true);
    clicar_a_2px(&mut s, id, v(0.2, 0.0, 0.0), TipoCaptura::Aresta);
    mover_para(&mut s, id, v(0.35, 0.0, 0.4));
    assert!(s.linha_da_medida_livre().is_some());
    assert!(s.linha_da_guia_futura().is_none());
}

/// Várias guias sob a borracha: sai uma por clique, o ponto-guia antes das linhas, e entre as linhas a de menor id.
#[test]
fn borracha_com_varias_guias_tira_uma_por_clique_e_o_ponto_primeiro() {
    for (nome, t, cota) in arranjos() {
        let p = v(-0.3, 0.0, 0.3);
        let mut ids = [0; 3];
        let (mut s, id) = com_a_trena(t, cota, |m| {
            ids[0] = criar_linha_guia(m, p, v(1.0, 0.0, 0.0)).expect("x").0;
            ids[1] = criar_linha_guia(m, p, v(0.0, 0.0, 1.0)).expect("z").0;
            ids[2] = criar_ponto_guia(m, p).expect("ponto").0;
        });
        s.definir_ferramenta(Ferramenta::Borracha);
        assert!(s.status().contains("linha-guia"), "{nome}: {}", s.status());
        for sobram in [vec![ids[0], ids[1]], vec![ids[1]], vec![]] {
            let pos = pixel_de(&mut s, id, p);
            s.borracha_apertar(pos);
            s.borracha_soltar();
            let restam: Vec<u32> = guias_do_projeto(&s, id).iter().map(|g| g.id).collect();
            assert_eq!(restam, sobram, "{nome}");
            assert_eq!(s.mensagem(), "Apagado: 1 item(ns) do modelo.", "{nome}");
        }
    }
}

/// A Borracha que só tira aresta não mexe nas medidas da sessão: elas saem só com uma guia.
#[test]
fn borracha_so_na_aresta_deixa_as_medidas_da_sessao() {
    let (mut s, id) = com_a_trena(identidade(), 0.0, |_| {});
    clicar_a_2px(&mut s, id, v(0.0, 0.0, 0.72), TipoCaptura::Ponta);
    clicar_a_2px(&mut s, id, v(0.6, 0.0, 0.72), TipoCaptura::Ponta);
    s.definir_ferramenta(Ferramenta::Borracha);
    let pos = pixel_de(&mut s, id, v(0.2, 0.0, 0.0));
    s.borracha_apertar(pos);
    s.borracha_soltar();
    assert_eq!(arestas_do_projeto(&s, id), 11);
    assert_eq!(s.guias().len(), 1);
}
