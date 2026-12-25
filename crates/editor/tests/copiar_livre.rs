//! A cópia no Mover (2D, parte D, sessão): o Ctrl solto liga a cópia, o destino grava uma cópia num passo "Copiar", o
//! original fica no lugar, a prévia e o rodapé dizem "Copiar". Os arranjos são os do aceite: a origem sem giro, e
//! girado 37° e 30° em (1234,5; −678,9) mm, na cota 2800 mm; cada um em perspectiva e paralela. A caixa é de 600 x 560
//! x 720 mm, com canto em (0, 0, 0) no sistema do objeto.

use editor::fita::EixoMundo;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{
    AlvoRef, DVec3, ModeloLivre, caixa_em_mm, de_geometria, desenho, para_geometria, puxar,
};
use vista3d::ReferenciaObjeto;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn caixa_de_prova() -> ModeloLivre {
    de_geometria(&caixa_em_mm([600.0, 560.0, 720.0]).unwrap())
        .unwrap()
        .0
}

/// Os seis arranjos: parado, girado 37° e girado 30°, cada um em perspectiva e paralela.
fn arranjos() -> Vec<(String, Transformacao, f64, bool)> {
    let girado = |angulo: f64| {
        let mut t = Transformacao::rotacao_z(angulo);
        t.translacao = [1234.5, -678.9, 0.0];
        t
    };
    let mut todos = Vec::new();
    for (nome, t, cota) in [
        ("parado", Transformacao::identidade(), 0.0),
        ("girado 37", girado(37.0), 2800.0),
        ("girado 30", girado(30.0), 2800.0),
    ] {
        for par in [false, true] {
            todos.push((format!("{nome} paralela={par}"), t, cota, par));
        }
    }
    todos
}

/// Uma sessão com o modelo livre `m` posto na posição dada, no nível de `cota` (mm), em perspectiva ou paralela,
/// já em edição.
fn sessao(
    posicao: Transformacao,
    cota: f64,
    par: bool,
    m: &ModeloLivre,
) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().unwrap();
    let geometria = para_geometria(m).unwrap();
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).unwrap().ambiente;
    projeto
        .transacao("t", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "P".into(),
                elevacao: cota,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.alterar(ambiente, |a: &mut Ambiente| a.nivel = Some(nivel))?;
            tx.alterar(id, |o: &mut ObjetoLivre| {
                o.geometria = geometria.clone();
                o.posicao = posicao;
            })?;
            Ok(())
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.definir_viewport(1000.0, 800.0);
    s.atualizar_modelos_livres();
    let cena = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap();
    s.duplo_clique(cena);
    assert_eq!(s.editando_livre(), Some(id));
    if par {
        s.alternar_projecao();
    }
    s.enquadrar_selecao();
    (s, id)
}

/// O pixel (lógico) onde o ponto `p` (metros, no objeto) aparece na vista.
fn pixel_do_ponto(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) -> (f64, f64) {
    let t = vista3d::cena::posicao_do_modelo_livre(
        s.projeto(),
        s.projeto().modelos_livres().obter(id).unwrap(),
    );
    let (w, h) = s.viewport();
    let matriz = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) =
        vista3d::projetar_com(&matriz, editor::inferencia::mundo_de_metros(&t, p), w, h).unwrap();
    (x, y)
}

fn geometria_de(s: &Sessao, id: Id<ObjetoLivre>) -> modelo::GeometriaLivre {
    s.projeto()
        .modelos_livres()
        .obter(id)
        .unwrap()
        .geometria
        .clone()
}

/// Vértices, arestas, faces e grupos do objeto, e o volume (metros cúbicos).
fn estado(s: &Sessao, id: Id<ObjetoLivre>) -> String {
    let m = de_geometria(&geometria_de(s, id)).unwrap().0;
    let md = m.modelo();
    format!(
        "{}/{}/{} g{} vol {:.6}",
        md.vertices.len(),
        md.edges.len(),
        md.faces.len(),
        md.groups.len(),
        volume_do_objeto(s, id)
    )
}

fn volume_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> f64 {
    let m = de_geometria(&geometria_de(s, id)).unwrap().0;
    let md = m.modelo();
    let mut total = 0.0;
    for f in md.faces.values() {
        let p: Vec<DVec3> = f.outer.iter().map(|i| md.vertices[i].p).collect();
        for k in 1..p.len() - 1 {
            total += p[0].dot(p[k].cross(p[k + 1])) / 6.0;
        }
    }
    total
}

/// Quantas faces, arestas e pontas há na escolha (nesta ordem).
fn tipos(s: &Sessao) -> (usize, usize, usize) {
    let e = s.escolhidos_livres();
    let conta = |f: fn(&AlvoRef) -> bool| e.iter().filter(|a| f(a)).count();
    (
        conta(|a| matches!(a, AlvoRef::Face(_))),
        conta(|a| matches!(a, AlvoRef::Aresta(_))),
        conta(|a| matches!(a, AlvoRef::Vertice(_))),
    )
}

/// O que a previa desenha, no objeto (metros): cada segmento como par de pontas.
fn previa_no_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<(DVec3, DVec3)> {
    let t = vista3d::cena::posicao_do_modelo_livre(
        s.projeto(),
        s.projeto().modelos_livres().obter(id).unwrap(),
    );
    s.previa_do_desenho_livre()
        .iter()
        .map(|l| {
            (
                editor::inferencia::ponto_objeto_de_mundo(&t, l.a),
                editor::inferencia::ponto_objeto_de_mundo(&t, l.b),
            )
        })
        .collect()
}

/// Digita `texto` na caixa, letra por letra.
fn digitar(s: &mut Sessao, texto: &str) {
    for c in texto.chars() {
        s.fita_digitar(c);
    }
}

/// Escolhe tudo o que há na caixa de prova (18 alvos: 6 faces e 12 arestas) com o Selecionar.
fn escolher_tudo(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let topo = pixel_do_ponto(s, id, v(0.3, 0.28, 0.72));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(topo.0, topo.1);
    for k in 1..=3 {
        s.clicar_na_edicao_livre(topo, Modificadores::default(), k);
    }
    assert_eq!(
        s.escolhidos_livres().len(),
        18,
        "a caixa não ficou toda escolhida"
    );
}

/// Escolhe o topo da caixa de prova (uma face) com o Selecionar.
fn escolher_o_topo(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let topo = pixel_do_ponto(s, id, v(0.3, 0.28, 0.72));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(topo.0, topo.1);
    s.clicar_na_edicao_livre(topo, Modificadores::default(), 1);
    assert_eq!(s.escolhidos_livres().len(), 1, "o topo não ficou escolhido");
}

/// Escolhe a face sob o ponto `p` (metros, no objeto) com um clique do Selecionar, e deixa o Mover pronto.
fn escolher_a_face_em(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let q = pixel_do_ponto(s, id, p);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(q.0, q.1);
    s.clicar_na_edicao_livre(q, Modificadores::default(), 1);
    assert_eq!(
        s.escolhidos_livres().len(),
        1,
        "a face em {p:?} não ficou escolhida"
    );
    s.definir_ferramenta(Ferramenta::Mover);
}

/// Com o Mover, pega a ponta (0; 0; 0,72) da caixa de prova no clique (com ou sem escolha, conforme o estado).
fn pegar_a_ponta_do_topo(s: &mut Sessao, id: Id<ObjetoLivre>) -> (f64, f64) {
    let q = pixel_do_ponto(s, id, v(0.0, 0.0, 0.72));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a partida não foi marcada");
    q
}

/// A caixa de prova com um retângulo de 0,1 x 0,1 m no topo, canto em (0,05; 0,2; 0,72). Cena "Rs" dos testes.
fn com_retangulo() -> ModeloLivre {
    let mut m = caixa_de_prova();
    let g = *m.modelo().groups.keys().next().unwrap();
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            v(0.05, 0.2, 0.72),
            v(0.15, 0.2, 0.72),
            v(0.15, 0.3, 0.72),
            v(0.05, 0.3, 0.72),
        ],
        None,
    )
    .unwrap();
    m
}

/// Uma caixa solta de `w x d x h` metros em `o`, feita como o desenho do usuário: o retângulo e o puxar.
fn caixa_solta(m: &mut ModeloLivre, o: DVec3, w: f64, d: f64, h: f64) {
    let r = [o, o + v(w, 0.0, 0.0), o + v(w, d, 0.0), o + v(0.0, d, 0.0)];
    let f = desenho::desenhar_retangulo(m, None, r, None).unwrap().faces[0];
    let sinal = m.modelo().normal(f).z.signum();
    puxar::puxar(m, f, h * sinal, None).unwrap();
}

/// Duas caixas soltas de 600 mm, a segunda a 700 mm da primeira em X (sem encostar).
fn duas_caixas() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0), 0.6, 0.6, 0.6);
    caixa_solta(&mut m, v(0.7, 0.0, 0.0), 0.6, 0.6, 0.6);
    m
}

fn escolher_a_segunda(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let topo = pixel_do_ponto(s, id, v(1.0, 0.3, 0.6));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(topo.0, topo.1);
    for k in 1..=3 {
        s.clicar_na_edicao_livre(topo, Modificadores::default(), k);
    }
    assert_eq!(
        s.escolhidos_livres().len(),
        18,
        "a segunda caixa não ficou toda escolhida"
    );
    s.definir_ferramenta(Ferramenta::Mover);
}

fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

#[test]
fn prova_9_tudo_com_a_copia_antes_do_clique_e_1000_com_um_passo() {
    // Caixa inteira escolhida; a cópia ligada antes do primeiro clique; partida na ponta, trava em X, destino em 350 mm;
    // digita 1000 e tecla Enter. O original fica; a cópia nasce ao lado (+1000 mm), num passo só.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        let versao = s.versao_do_projeto();
        let antes = geometria_de(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_copia_livre();
        assert_eq!(
            s.status(),
            "Copiar: clique no ponto de partida. Esc sai. Ctrl: mover.",
            "{nome}: o rodapé antes da partida"
        );
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::X);
        let q = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
        s.fita_mover(q.0, q.1);
        assert!(
            s.status().contains("Copiar: 350 mm"),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            12,
            "{nome}: a prévia da cópia"
        );
        digitar(&mut s, "1000");
        s.enter_do_rodape();
        assert!(
            s.status().contains("Copiado a 1000 mm."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            estado(&s, id).split(" g").next().unwrap(),
            "16/24/12",
            "{nome}"
        );
        assert!(
            estado(&s, id).contains("vol 0.483840"),
            "{nome}: {}",
            estado(&s, id)
        );
        assert!(
            estado(&s, id).contains(" g2 "),
            "{nome}: {}",
            estado(&s, id)
        );
        assert_eq!(tipos(&s), (6, 0, 0), "{nome}: a escolha não é a cópia");
        assert!(!s.copia_ligada(), "{nome}: a cópia ficou ligada");
        assert!(s.trava_livre().is_none(), "{nome}: a trava ficou");
        assert!(
            s.caixa_de_medidas_livre().is_none_or(|c| c.is_empty()),
            "{nome}: a caixa ficou"
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: não foi um passo"
        );
        assert!(
            s.previa_do_desenho_livre().is_empty(),
            "{nome}: a prévia ficou"
        );
        assert!(
            !s.destaques_livres().is_empty(),
            "{nome}: sem destaque da escolha"
        );
        s.desfazer();
        assert_eq!(geometria_de(&s, id), antes, "{nome}: o desfazer não voltou");
        s.refazer();
        assert!(
            estado(&s, id).starts_with("16/24/12"),
            "{nome}: {}",
            estado(&s, id)
        );
    }
}

#[test]
fn prova_9b_tudo_com_a_copia_depois_do_primeiro_clique() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_copia_livre();
        s.alternar_trava_na_edicao(EixoMundo::X);
        let q = pixel_do_ponto(&mut s, id, v(0.6, 0.56, 0.72));
        s.fita_mover(q.0, q.1);
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(
            s.status().contains("Copiado a 600 mm."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            estado(&s, id).starts_with("16/24/12"),
            "{nome}: {}",
            estado(&s, id)
        );
        assert!(
            estado(&s, id).contains(" g2 "),
            "{nome}: {}",
            estado(&s, id)
        );
    }
}

#[test]
fn prova_9c_topo_com_z_a_previa_encolhe_e_500_grava_a_face() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let q = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.95));
        s.fita_mover(q.0, q.1);
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            8,
            "{nome}: prévia do Mover"
        );
        s.alternar_copia_livre();
        let ligada = previa_no_objeto(&s, id);
        assert_eq!(ligada.len(), 4, "{nome}: prévia da cópia");
        assert!(
            ligada
                .iter()
                .all(|(a, b)| (a.z - 0.95).abs() < 1e-6 && (b.z - 0.95).abs() < 1e-6),
            "{nome}: a prévia da cópia tem segmento que não está no destino"
        );
        assert!(
            s.status().contains("Copiar: 230 mm"),
            "{nome}: {}",
            s.status()
        );
        s.alternar_copia_livre();
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            8,
            "{nome}: prévia desligada de novo"
        );
        s.alternar_copia_livre();
        digitar(&mut s, "500");
        s.enter_do_rodape();
        assert_eq!(
            estado(&s, id).split(" g").next().unwrap(),
            "12/16/7",
            "{nome}"
        );
        assert_eq!(
            tipos(&s),
            (1, 0, 0),
            "{nome}: a escolha não é a face copiada"
        );
    }
}

#[test]
fn prova_9d_a_face_copiada_tres_vezes_e_a_escolha_segue_a_copia() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &com_retangulo());
        escolher_a_face_em(&mut s, id, v(0.1, 0.25, 0.72));
        let esperados = ["16/20/8", "20/24/9", "24/29/10"];
        for (k, esperado) in esperados.iter().enumerate() {
            let x0 = 0.05 + 0.15 * k as f64;
            s.definir_ferramenta(Ferramenta::Mover);
            let c = pixel_do_ponto(&mut s, id, v(x0, 0.2, 0.72));
            s.fita_mover(c.0, c.1);
            s.clicar_em(0, c.0, c.1, Modificadores::default());
            s.alternar_copia_livre();
            s.alternar_trava_na_edicao(EixoMundo::X);
            let q = pixel_do_ponto(&mut s, id, v(x0 + 0.3, 0.2, 0.72));
            s.fita_mover(q.0, q.1);
            assert_eq!(
                s.previa_do_desenho_livre().len(),
                4,
                "{nome}/{k}: prévia da face"
            );
            digitar(&mut s, "150");
            s.enter_do_rodape();
            assert!(
                estado(&s, id).starts_with(esperado),
                "{nome}/{k}: {}",
                estado(&s, id)
            );
            assert!(!s.copia_ligada(), "{nome}/{k}: a cópia ficou ligada");
            assert_eq!(
                tipos(&s),
                (1, 0, 0),
                "{nome}/{k}: a escolha não seguiu a cópia"
            );
        }
    }
}

#[test]
fn prova_9e_a_copia_repetida_nao_grava_e_o_esc_solta_em_camadas() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &com_retangulo());
        escolher_a_face_em(&mut s, id, v(0.1, 0.25, 0.72));
        // Duas cópias, como na 9d, para a face de x 0,20 existir. A primeira face (x 0,05) copiada 150 cai em cima dela.
        for k in 0..2 {
            let x0 = 0.05 + 0.15 * k as f64;
            s.definir_ferramenta(Ferramenta::Mover);
            let c = pixel_do_ponto(&mut s, id, v(x0, 0.2, 0.72));
            s.fita_mover(c.0, c.1);
            s.clicar_em(0, c.0, c.1, Modificadores::default());
            s.alternar_copia_livre();
            s.alternar_trava_na_edicao(EixoMundo::X);
            let q = pixel_do_ponto(&mut s, id, v(x0 + 0.3, 0.2, 0.72));
            s.fita_mover(q.0, q.1);
            digitar(&mut s, "150");
            s.enter_do_rodape();
        }
        // A primeira face de volta, escolhida de novo pelo Selecionar.
        escolher_a_face_em(&mut s, id, v(0.1, 0.25, 0.72));
        let versao = s.versao_do_projeto();
        let antes = geometria_de(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        let c = pixel_do_ponto(&mut s, id, v(0.05, 0.2, 0.72));
        s.fita_mover(c.0, c.1);
        s.clicar_em(0, c.0, c.1, Modificadores::default());
        s.alternar_copia_livre();
        s.alternar_trava_na_edicao(EixoMundo::X);
        let q = pixel_do_ponto(&mut s, id, v(0.35, 0.2, 0.72));
        s.fita_mover(q.0, q.1);
        digitar(&mut s, "150");
        s.enter_do_rodape();
        assert!(
            s.status()
                .contains("Já existe um desenho igual nesse lugar. Nada foi copiado."),
            "{nome}: a frase da repetida: {}",
            s.status()
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: gravou a repetida");
        assert_eq!(geometria_de(&s, id), antes, "{nome}: mexeu no modelo");
        assert!(s.mover_tem_pegada(), "{nome}: a pegada saiu");
        assert!(s.copia_ligada(), "{nome}: a cópia desligou");
        assert_eq!(
            s.caixa_de_medidas_livre(),
            Some("150"),
            "{nome}: a caixa saiu"
        );
        // Esc: a trava; Esc: a caixa; Esc: a pegada e a cópia.
        s.esc_na_edicao_livre();
        assert!(
            s.trava_livre().is_none(),
            "{nome}: o primeiro Esc não soltou a trava"
        );
        assert!(
            s.mover_tem_pegada(),
            "{nome}: o Esc da trava soltou a pegada"
        );
        s.esc_na_edicao_livre();
        assert!(
            s.caixa_de_medidas_livre().is_none_or(|c| c.is_empty()),
            "{nome}: o Esc da caixa"
        );
        assert!(
            s.mover_tem_pegada(),
            "{nome}: o Esc da caixa soltou a pegada"
        );
        s.esc_na_edicao_livre();
        assert!(!s.mover_tem_pegada(), "{nome}: a pegada ficou");
        assert!(
            !s.copia_ligada(),
            "{nome}: a cópia ficou ligada depois de soltar a pegada"
        );
    }
}

#[test]
fn prova_9f_distancia_zero_com_a_copia_e_a_frase_do_mesmo_lugar() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &com_retangulo());
        escolher_a_face_em(&mut s, id, v(0.1, 0.25, 0.72));
        let versao = s.versao_do_projeto();
        s.definir_ferramenta(Ferramenta::Mover);
        let c = pixel_do_ponto(&mut s, id, v(0.05, 0.2, 0.72));
        s.fita_mover(c.0, c.1);
        s.clicar_em(0, c.0, c.1, Modificadores::default());
        s.alternar_copia_livre();
        s.alternar_trava_na_edicao(EixoMundo::X);
        let q = pixel_do_ponto(&mut s, id, v(0.35, 0.2, 0.72));
        s.fita_mover(q.0, q.1);
        digitar(&mut s, "0");
        s.enter_do_rodape();
        assert!(
            s.status().contains("A cópia ficaria em cima do original."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: gravou");
        assert!(s.mover_tem_pegada(), "{nome}: a pegada saiu");
        assert!(s.copia_ligada(), "{nome}: a cópia desligou");
    }
}

#[test]
fn prova_9g_um_ponto_so_nao_se_copia() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        // Nada escolhido: a ponta (0; 0; 0,72) sob o cursor vira a pegada temporária.
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_copia_livre();
        s.alternar_trava_na_edicao(EixoMundo::X);
        let q = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
        s.fita_mover(q.0, q.1);
        assert!(
            s.previa_do_desenho_livre().is_empty(),
            "{nome}: a prévia de um ponto não é vazia"
        );
        let versao = s.versao_do_projeto();
        digitar(&mut s, "100");
        s.enter_do_rodape();
        assert!(
            s.status().contains(
                "Um ponto só não se copia: escolha uma face, uma aresta ou a peça inteira."
            ),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: gravou um ponto");
    }
}

#[test]
fn prova_9h_aresta_sem_escolha_copiada_com_a_trava_y() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_copia_livre();
        let c = pixel_do_ponto(&mut s, id, v(0.2, 0.0, 0.72));
        s.fita_mover(c.0, c.1);
        s.clicar_em(0, c.0, c.1, Modificadores::default());
        s.alternar_trava_na_edicao(EixoMundo::Y);
        let q = pixel_do_ponto(&mut s, id, v(0.2, 0.3, 0.72));
        s.fita_mover(q.0, q.1);
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            1,
            "{nome}: a prévia da aresta"
        );
        digitar(&mut s, "100");
        s.enter_do_rodape();
        assert!(
            estado(&s, id).starts_with("10/15/7"),
            "{nome}: {}",
            estado(&s, id)
        );
        assert_eq!(tipos(&s), (0, 1, 0), "{nome}: a escolha não é 1 aresta");
    }
}

#[test]
fn prova_9i_circulo_pelas_arestas_sem_escolha_copiado_inteiro() {
    // Só um círculo de raio 0,15 m na origem. O meio de um lado (a 7,5°) pega as 24 arestas, e a cópia vai 200 mm em X
    // e digitada 400: a prévia do círculo inteiro, e a cópia é um disco novo com as duas voltas.
    let mut circulo = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut circulo,
        None,
        v(0.0, 0.0, 0.0),
        DVec3::Z,
        DVec3::X,
        0.15,
        24,
        None,
    )
    .unwrap();
    let a = 7.5f64.to_radians();
    let meio = v(0.15 * a.cos() * a.cos(), 0.15 * a.cos() * a.sin(), 0.0);
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &circulo);
        let q = pixel_do_ponto(&mut s, id, meio);
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_copia_livre();
        s.fita_mover(q.0, q.1);
        assert_eq!(
            s.pegos_para_mover().len(),
            24,
            "{nome}: o círculo não veio inteiro"
        );
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        s.alternar_trava_na_edicao(EixoMundo::X);
        let ad = pixel_do_ponto(&mut s, id, meio + v(0.2, 0.0, 0.0));
        s.fita_mover(ad.0, ad.1);
        digitar(&mut s, "400");
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            24,
            "{nome}: a prévia do círculo"
        );
        s.enter_do_rodape();
        assert!(
            estado(&s, id).starts_with("48/48/2"),
            "{nome}: {}",
            estado(&s, id)
        );
        assert_eq!(tipos(&s), (1, 0, 0), "{nome}: a escolha não é 1 face");
        let m = de_geometria(&geometria_de(&s, id)).unwrap().0;
        let mut por_curva = std::collections::BTreeMap::new();
        for e in m.modelo().edges.values() {
            *por_curva.entry(e.curve).or_insert(0) += 1;
        }
        let contagens: Vec<usize> = por_curva.values().copied().collect();
        assert_eq!(
            contagens,
            vec![24, 24],
            "{nome}: as curvas não são duas de 24"
        );
    }
}

#[test]
fn prova_9j_arrasto_com_a_copia_mostra_a_previa_e_grava_uma_vez() {
    // Duas caixas soltas; a segunda escolhida; a cópia ligada; arrasto de 600 mm em X. Antes de soltar, a prévia e o
    // rodapé "Copiar: 600 mm"; soltar grava um passo, com um grupo "Peça" para a cópia.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        s.alternar_copia_livre();
        let cid = id_na_cena(&mut s, id);
        let versao = s.versao_do_projeto();
        let aperto = pixel_do_ponto(&mut s, id, v(0.7, 0.0, 0.6));
        let ate = pixel_do_ponto(&mut s, id, v(1.3, 0.0, 0.6));
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.fita_mover(ate.0, ate.1);
        s.arrastar_puxar(ate, 4.0 * s.escala());
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            12,
            "{nome}: a prévia do arrasto não é a caixa inteira"
        );
        assert!(
            s.status().contains("Copiar: 600 mm"),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao,
            "{nome}: gravou antes de soltar"
        );
        s.soltar_com_desenho(cid, aperto, ate, Modificadores::default(), 4.0);
        assert!(
            s.status().contains("Copiado a 600 mm."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: não foi um passo"
        );
        assert!(
            estado(&s, id).starts_with("24/36/18"),
            "{nome}: {}",
            estado(&s, id)
        );
        let m = de_geometria(&geometria_de(&s, id)).unwrap().0;
        let nomes: Vec<&str> = m
            .modelo()
            .groups
            .values()
            .map(|g| g.name.as_str())
            .collect();
        assert_eq!(
            nomes.iter().filter(|n| **n == "Peça").count(),
            1,
            "{nome}: {nomes:?}"
        );
    }
}

#[test]
fn prova_9k_onde_a_copia_desliga_e_onde_nao_liga() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_copia_livre();
        s.definir_ferramenta(Ferramenta::Mover);
        assert!(
            s.copia_ligada(),
            "{nome}: escolher Mover com o Mover ativo desligou a cópia"
        );
        s.definir_ferramenta(Ferramenta::Selecionar);
        s.definir_ferramenta(Ferramenta::Mover);
        assert!(
            !s.copia_ligada(),
            "{nome}: trocar para Selecionar e voltar não desligou"
        );
        s.alternar_copia_livre();
        s.desfazer();
        assert!(!s.copia_ligada(), "{nome}: o desfazer não desligou");
        s.definir_ferramenta(Ferramenta::Selecionar);
        s.alternar_copia_livre();
        assert!(!s.copia_ligada(), "{nome}: a cópia ligou em Selecionar");
        s.sair_da_edicao_livre();
        s.alternar_copia_livre();
        assert!(!s.copia_ligada(), "{nome}: a cópia ligou fora do modo");
    }
}

#[test]
fn prova_9l_o_corpo_do_alternar_da_previa_e_do_rodape_nao_abre_o_modelo() {
    let fonte = include_str!("../src/sessao/transformar_livre.rs");
    let corpo = |assinatura: &str| -> &str {
        let inicio = fonte
            .find(assinatura)
            .unwrap_or_else(|| panic!("{assinatura} não existe"));
        let resto = &fonte[inicio..];
        let fim = resto.find("\n    }\n").expect("o fim da função");
        &resto[..fim]
    };
    let proibidos = [
        "copiar(",
        "transformar(",
        "de_geometria",
        "modelo_da_edicao",
        "modelo_livre_do_projeto",
    ];
    for assinatura in [
        "pub fn alternar_copia_livre",
        "pub(crate) fn atualizar_previa_do_mover",
        "pub(crate) fn texto_do_passo_do_mover",
    ] {
        let texto = corpo(assinatura);
        for proibido in proibidos {
            assert!(
                !texto.contains(proibido),
                "{assinatura} abre o modelo: contém `{proibido}`"
            );
        }
    }
}

// ----------------------------------------------------------------- revisão independente (24/12/2026)

/// Três lados do topo escolhidos: a prévia da cópia tem os três, e não o quarto, que liga duas pontas marcadas e não é
/// copiado. A do Mover mostra o quarto, porque ele anda.
#[test]
fn a_previa_da_copia_nao_mostra_a_aresta_que_nao_e_copiada() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        s.definir_ferramenta(Ferramenta::Selecionar);
        let mais = Modificadores {
            ctrl: true,
            ..Default::default()
        };
        for p in [v(0.2, 0.0, 0.72), v(0.6, 0.2, 0.72), v(0.0, 0.2, 0.72)] {
            let q = pixel_do_ponto(&mut s, id, p);
            s.fita_mover(q.0, q.1);
            s.clicar_na_edicao_livre(q, mais, 1);
        }
        assert_eq!(tipos(&s), (0, 3, 0), "{nome}: os três lados");
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let q = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.95));
        s.fita_mover(q.0, q.1);
        s.alternar_copia_livre();
        let previa = previa_no_objeto(&s, id);
        assert_eq!(previa.len(), 3, "{nome}: {previa:?}");
        digitar(&mut s, "500");
        s.enter_do_rodape();
        assert!(
            estado(&s, id).starts_with("12/15/6"),
            "{nome}: {}",
            estado(&s, id)
        );
        assert_eq!(tipos(&s), (0, 3, 0), "{nome}: a escolha são as três cópias");
    }
}

/// Três cópias seguidas da peça, cada uma da anterior: três passos "Copiar". Desfazer e refazer voltam a cada geometria,
/// e a geometria gravada aos pedaços é a mesma de uma gravação completa.
#[test]
fn tres_copias_seguidas_desfazem_e_refazem_uma_a_uma() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        let mut geometrias = vec![geometria_de(&s, id)];
        for k in 1..=3 {
            s.definir_ferramenta(Ferramenta::Mover);
            s.alternar_copia_livre();
            pegar_a_ponta_do_topo(&mut s, id);
            s.alternar_trava_na_edicao(EixoMundo::X);
            let q = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
            s.fita_mover(q.0, q.1);
            digitar(&mut s, "700");
            s.enter_do_rodape();
            assert_eq!(tipos(&s), (6, 0, 0), "{nome}: cópia {k}");
            let g = geometria_de(&s, id);
            let completa = para_geometria(&de_geometria(&g).unwrap().0).unwrap();
            assert_eq!(completa, g, "{nome}: cópia {k}: gravação incompleta");
            geometrias.push(g);
        }
        assert!(estado(&s, id).starts_with("32/48/24 g4"), "{nome}");
        for k in (0..3).rev() {
            assert_eq!(s.desfazer().as_deref(), Some("Copiar"), "{nome}: o passo");
            assert_eq!(geometria_de(&s, id), geometrias[k], "{nome}: desfazer {k}");
        }
        for (k, g) in geometrias.iter().enumerate().skip(1) {
            s.refazer();
            assert_eq!(&geometria_de(&s, id), g, "{nome}: refazer {k}");
        }
    }
}

/// O clique que volta à partida, com a cópia ligada, recusa com a frase da cópia; e ligar a cópia apaga a recusa do
/// Mover que estava no rodapé.
#[test]
fn clique_na_partida_com_a_copia_diz_que_ficaria_em_cima_do_original() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        let q = pegar_a_ponta_do_topo(&mut s, id);
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(
            s.status().contains("nada foi movido"),
            "{nome}: {}",
            s.status()
        );
        s.alternar_copia_livre();
        assert!(
            !s.status().contains("nada foi movido"),
            "{nome}: a frase do Mover ficou: {}",
            s.status()
        );
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(
            s.status().contains("A cópia ficaria em cima do original."),
            "{nome}: {}",
            s.status()
        );
        assert!(s.copia_ligada() && s.mover_tem_pegada(), "{nome}");
    }
}

/// Recusada pelo cálculo (a cópia sairia do limite de 1000 m), a pegada, a caixa e a cópia ficam.
#[test]
fn copia_recusada_pelo_calculo_mantem_a_pegada_a_caixa_e_a_copia() {
    let (_, posicao, cota, par) = arranjos().remove(0);
    let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
    escolher_tudo(&mut s, id);
    pegar_a_ponta_do_topo(&mut s, id);
    s.alternar_copia_livre();
    s.alternar_trava_na_edicao(EixoMundo::X);
    let q = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
    s.fita_mover(q.0, q.1);
    let (versao, antes) = (s.versao_do_projeto(), geometria_de(&s, id));
    digitar(&mut s, "2000000");
    s.enter_do_rodape();
    assert!(s.status().contains("fora do limite"), "{}", s.status());
    assert_eq!(s.versao_do_projeto(), versao);
    assert_eq!(geometria_de(&s, id), antes);
    assert!(s.mover_tem_pegada() && s.copia_ligada());
    assert_eq!(s.caixa_de_medidas_livre(), Some("2000000"));
}

#[test]
fn copia_que_cai_em_parte_sobre_o_original_fica_escolhida_inteira() {
    // Círculo solto de raio 0,15 m copiado `mm` em X por cima dele mesmo: a cópia nasce em duas partes (a lente e a lua) e as
    // duas ficam escolhidas. Sem sobra (400 mm), uma parte.
    let mut circulo = ModeloLivre::novo();
    let (o, r) = (v(0.0, 0.0, 0.0), 0.15);
    desenho::desenhar_circulo(&mut circulo, None, o, DVec3::Z, DVec3::X, r, 24, None).unwrap();
    for (mm, partes) in [("100", 2), ("200", 2), ("400", 1)] {
        for (nome, posicao, cota, par) in arranjos() {
            let (mut s, id) = sessao(posicao, cota, par, &circulo);
            escolher_a_face_em(&mut s, id, o);
            let q = pixel_do_ponto(&mut s, id, v(0.15, 0.0, 0.0));
            s.fita_mover(q.0, q.1);
            s.alternar_copia_livre();
            s.clicar_em(0, q.0, q.1, Modificadores::default());
            s.alternar_trava_na_edicao(EixoMundo::X);
            let ad = pixel_do_ponto(&mut s, id, v(0.4, 0.0, 0.0));
            s.fita_mover(ad.0, ad.1);
            digitar(&mut s, mm);
            s.enter_do_rodape();
            assert!(
                s.status().contains(&format!("Copiado a {mm} mm.")),
                "{nome}: {}",
                s.status()
            );
            assert_eq!(tipos(&s), (partes, 0, 0), "{nome} {mm}: a escolha");
        }
    }
}
