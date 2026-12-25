//! O clique em face curva pega a superfície inteira (2E, PR 2): o Selecionar, a caixa de seleção, o Mover sem escolha,
//! o Delete. O cilindro tem raio 0,15 m, 24 lados e altura 0,3 m, com a base na origem do objeto. Os arranjos são os
//! do aceite: a origem sem giro, e girado 37° e 30° em (1234,5; −678,9) mm, na cota 2800 mm; cada um em perspectiva e
//! paralela. A caixa de prova é de 600 x 560 x 720 mm, com canto em (0, 0, 0) no sistema do objeto.

use std::collections::BTreeSet;
use std::time::Instant;

use editor::fita::EixoMundo;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{
    AlvoRef, AlvosLivres, DMat4, DVec3, ModeloLivre, caixa_em_mm, de_geometria, desenho,
    para_geometria, puxar,
};
use vista3d::ReferenciaObjeto;

const LADOS: usize = 24;
const RAIO: f64 = 0.15;
const ALTURA: f64 = 0.3;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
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

/// O cilindro de 24 lados: o círculo desenhado e puxado 0,3 m para cima, como o desenho do usuário.
fn cilindro() -> ModeloLivre {
    cilindro_com(LADOS)
}

/// O cilindro de `lados` lados (raio e altura do `cilindro()`).
fn cilindro_com(lados: usize) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let antes: BTreeSet<u32> = AlvosLivres::de_modelo(&m)
        .faces
        .iter()
        .map(|f| f.id)
        .collect();
    desenho::desenhar_circulo(
        &mut m,
        None,
        DVec3::ZERO,
        v(0.0, 0.0, 1.0),
        v(1.0, 0.0, 0.0),
        RAIO,
        lados,
        None,
    )
    .expect("o círculo entra");
    let tampa = AlvosLivres::de_modelo(&m)
        .faces
        .iter()
        .map(|f| f.id)
        .find(|id| !antes.contains(id))
        .expect("a face do círculo");
    puxar::puxar(&mut m, tampa, ALTURA, None).expect("o puxar cabe");
    m
}

/// A caixa de 600 x 560 x 720 mm com o canto do topo (0,6; 0,56; 0,72) dobrado 100 mm para cima (Z).
fn caixa_com_canto_dobrado() -> ModeloLivre {
    let mut m = de_geometria(&caixa_em_mm([600.0, 560.0, 720.0]).unwrap())
        .unwrap()
        .0;
    let canto = AlvosLivres::de_modelo(&m)
        .vertices
        .iter()
        .find(|x| (x.ponto - v(0.6, 0.56, 0.72)).length() < 1e-9)
        .expect("o canto do topo")
        .id;
    modelo_livre::transformar::transformar(
        &mut m,
        &[AlvoRef::Vertice(canto)],
        DMat4::from_translation(v(0.0, 0.0, 0.1)),
        None,
    )
    .expect("o canto anda");
    m
}

/// O meio do cilindro a meia altura. O raio da câmera que passa por ali entra pela faixa da frente, que é uma face.
fn no_eixo() -> DVec3 {
    v(0.0, 0.0, ALTURA / 2.0)
}

/// O meio de uma face: o centro do triângulo dela, em metros.
fn centro_do_triangulo(t: [DVec3; 3]) -> DVec3 {
    (t[0] + t[1] + t[2]) / 3.0
}

/// Um clique com o Selecionar (`contagem` de 1 a 3) no pixel `q`.
fn clicar(s: &mut Sessao, q: (f64, f64), contagem: u8, mods: Modificadores) {
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(q.0, q.1);
    s.clicar_na_edicao_livre(q, mods, contagem);
}

/// Quantos alvos a escolha tem: (faces, arestas, pontas).
fn tipos(s: &Sessao) -> (usize, usize, usize) {
    let e = s.escolhidos_livres();
    let faces = e.iter().filter(|a| matches!(a, AlvoRef::Face(_))).count();
    let arestas = e.iter().filter(|a| matches!(a, AlvoRef::Aresta(_))).count();
    let pontas = e
        .iter()
        .filter(|a| matches!(a, AlvoRef::Vertice(_)))
        .count();
    (faces, arestas, pontas)
}

/// As faces da escolha, por id.
fn faces_escolhidas(s: &Sessao) -> BTreeSet<u32> {
    s.escolhidos_livres()
        .into_iter()
        .filter_map(|a| match a {
            AlvoRef::Face(id) => Some(id),
            _ => None,
        })
        .collect()
}

/// O modelo livre do objeto, como está na sessão.
fn modelo_de(s: &Sessao, id: Id<ObjetoLivre>) -> ModeloLivre {
    let geometria = s
        .projeto()
        .modelos_livres()
        .obter(id)
        .unwrap()
        .geometria
        .clone();
    de_geometria(&geometria).unwrap().0
}

/// Os vértices do objeto, em metros.
fn vertices_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<DVec3> {
    modelo_de(s, id)
        .modelo()
        .vertices
        .values()
        .map(|x| x.p)
        .collect()
}

/// Cada vértice de `antes` tem um igual a ele mais `delta` em `depois` (1e-9 m), e os dois têm a mesma contagem.
fn deslocados(antes: &[DVec3], depois: &[DVec3], delta: DVec3) -> bool {
    antes.len() == depois.len()
        && antes
            .iter()
            .all(|a| depois.iter().any(|d| (*d - (*a + delta)).length() < 1e-9))
}

/// O retângulo da tela que envolve o cilindro, com 10 px de folga.
fn retangulo_na_tela(s: &mut Sessao, id: Id<ObjetoLivre>) -> ((f64, f64), (f64, f64)) {
    let mut pontos = Vec::new();
    for x in [-RAIO, RAIO] {
        for y in [-RAIO, RAIO] {
            for z in [0.0, ALTURA] {
                pontos.push(pixel_do_ponto(s, id, v(x, y, z)));
            }
        }
    }
    let minx = pontos.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let miny = pontos.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let maxx = pontos.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let maxy = pontos.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    ((minx - 10.0, miny - 10.0), (maxx + 10.0, maxy + 10.0))
}

#[test]
fn e1_clique_na_lateral_pega_as_24_faces_e_a_area_total() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        clicar(&mut s, q, 1, Modificadores::default());
        assert_eq!(tipos(&s), (24, 0, 0), "{nome}: a lateral");
        let painel = s.painel_da_escolha().expect("o painel da lateral");
        assert!(
            painel.linhas.iter().any(|(_, valor)| valor == "0,28 m²"),
            "{nome}: a área total não é 0,28 m²: {:?}",
            painel.linhas
        );
    }
}

#[test]
fn e2_clique_na_tampa_de_cima_pega_1_face() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, v(0.0, 0.0, ALTURA));
        clicar(&mut s, q, 1, Modificadores::default());
        assert_eq!(tipos(&s), (1, 0, 0), "{nome}: a tampa");
    }
}

#[test]
fn e3_duplo_clique_na_lateral_pega_24_faces_e_48_arestas() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        clicar(&mut s, q, 2, Modificadores::default());
        assert_eq!(tipos(&s), (24, 48, 0), "{nome}: duplo clique na lateral");
    }
}

#[test]
fn e4_triplo_clique_na_lateral_pega_26_faces_e_48_arestas() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        clicar(&mut s, q, 3, Modificadores::default());
        assert_eq!(tipos(&s), (26, 48, 0), "{nome}: triplo clique na lateral");
    }
}

#[test]
fn e5_shift_na_lateral_ja_escolhida_tira_tudo() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        clicar(&mut s, q, 1, Modificadores::default());
        assert_eq!(tipos(&s).0, 24, "{nome}: a lateral");
        clicar(
            &mut s,
            q,
            1,
            Modificadores {
                shift: true,
                ..Modificadores::default()
            },
        );
        assert!(s.escolhidos_livres().is_empty(), "{nome}: sobrou escolha");
    }
}

#[test]
fn e6_mover_sem_escolha_na_lateral_pega_24_e_anda_100_em_x() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        s.definir_ferramenta(Ferramenta::Mover);
        s.fita_mover(q.0, q.1);
        assert_eq!(s.pegos_para_mover().len(), 24, "{nome}: o que o Mover pega");
        let antes = vertices_do_objeto(&s, id);
        assert_eq!(antes.len(), 48, "{nome}: pontas do cilindro");
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(s.mover_tem_pegada(), "{nome}: a partida não foi marcada");
        s.alternar_trava_na_edicao(EixoMundo::X);
        let destino = pixel_do_ponto(&mut s, id, v(0.5, 0.0, ALTURA / 2.0));
        s.fita_mover(destino.0, destino.1);
        for c in "100".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: {}",
            s.status()
        );
        let depois = vertices_do_objeto(&s, id);
        assert!(
            deslocados(&antes, &depois, v(0.1, 0.0, 0.0)),
            "{nome}: nem toda ponta andou +0,1 em X"
        );
    }
}

#[test]
fn e7_caixa_da_esquerda_para_a_direita_pega_as_26_faces_ou_nenhuma() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let (inicio, fim) = retangulo_na_tela(&mut s, id);
        s.definir_ferramenta(Ferramenta::Selecionar);
        s.selecionar_caixa_na_edicao(inicio, fim, Modificadores::default());
        assert_eq!(modelo_de(&s, id).modelo().faces.len(), 26, "{nome}: faces");
        assert_eq!(
            faces_escolhidas(&s).len(),
            26,
            "{nome}: a caixa em volta de tudo"
        );

        // Meia largura: nenhuma face entra, porque a superfície da lateral não cabe inteira na caixa.
        let meio_x = pixel_do_ponto(&mut s, id, no_eixo()).0;
        s.selecionar_caixa_na_edicao(inicio, (meio_x, fim.1), Modificadores::default());
        assert!(
            faces_escolhidas(&s).is_empty(),
            "{nome}: a caixa de meia largura pegou face"
        );
    }
}

#[test]
fn e8_caixa_da_direita_para_a_esquerda_que_toca_a_lateral_pega_a_lateral_inteira() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        clicar(&mut s, q, 1, Modificadores::default());
        let lateral = faces_escolhidas(&s);
        assert_eq!(lateral.len(), 24, "{nome}: a lateral pelo clique");
        s.esc_na_edicao_livre();
        assert!(faces_escolhidas(&s).is_empty(), "{nome}: o Esc não limpou");

        // Da direita para a esquerda: basta uma face tocar a caixa, e a superfície inteira entra.
        s.selecionar_caixa_na_edicao(
            (q.0 + 4.0, q.1 + 4.0),
            (q.0 - 4.0, q.1 - 4.0),
            Modificadores::default(),
        );
        assert_eq!(faces_escolhidas(&s), lateral, "{nome}: a caixa que toca");
    }
}

#[test]
fn e9_delete_com_a_lateral_escolhida_tira_24_faces_num_passo_e_o_desfazer_devolve() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        clicar(&mut s, q, 1, Modificadores::default());
        assert_eq!(tipos(&s).0, 24, "{nome}: a lateral");
        assert_eq!(modelo_de(&s, id).modelo().faces.len(), 26, "{nome}: antes");
        let versao = s.versao_do_projeto();
        s.apagar_escolhidos_livres();
        assert_eq!(
            modelo_de(&s, id).modelo().faces.len(),
            2,
            "{nome}: depois do Delete"
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: não foi um passo"
        );
        s.desfazer();
        assert_eq!(
            modelo_de(&s, id).modelo().faces.len(),
            26,
            "{nome}: o desfazer"
        );
    }
}

#[test]
fn e10_caixa_com_canto_do_topo_dobrado_o_triangulo_pega_2_faces_e_a_lateral_1() {
    let m = caixa_com_canto_dobrado();
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &m);
        let alvos = AlvosLivres::de_modelo(&modelo_de(&s, id));
        let topo: BTreeSet<u32> = alvos
            .faces
            .iter()
            .filter(|f| f.normal.z > 0.5)
            .map(|f| f.id)
            .collect();
        assert_eq!(topo.len(), 2, "{nome}: triângulos do topo");

        let do_topo = alvos
            .faces
            .iter()
            .find(|f| f.normal.z > 0.5)
            .expect("uma face do topo");
        let q = pixel_do_ponto(&mut s, id, centro_do_triangulo(do_topo.triangulos[0]));
        clicar(&mut s, q, 1, Modificadores::default());
        assert_eq!(faces_escolhidas(&s), topo, "{nome}: o triângulo do topo");
        s.esc_na_edicao_livre();

        let lateral = alvos
            .faces
            .iter()
            .find(|f| f.normal.z.abs() < 0.5)
            .expect("uma face lateral");
        let q = pixel_do_ponto(&mut s, id, centro_do_triangulo(lateral.triangulos[0]));
        clicar(&mut s, q, 1, Modificadores::default());
        assert_eq!(faces_escolhidas(&s).len(), 1, "{nome}: a lateral");
    }
}

#[test]
fn e11_puxar_com_o_cursor_na_lateral_destaca_uma_face_so() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        s.definir_ferramenta(Ferramenta::Puxar);
        s.fita_mover(q.0, q.1);
        assert!(s.escolhidos_livres().is_empty(), "{nome}: o Puxar escolheu");
        // Uma face lateral é um quadrilátero: dois triângulos, e nenhum da superfície inteira.
        assert_eq!(s.destaques_livres().len(), 2, "{nome}: o destaque do Puxar");
    }
}

/// A caixa da esquerda para a direita cobre a metade da direita da silhueta, com 5 px de folga nas outras direções.
/// Ao menos uma faixa lateral cabe inteira nela, mas a lateral não cabe toda: nenhuma face da lateral entra.
#[test]
fn caixa_da_esquerda_para_a_direita_com_faixa_inteira_nao_pega_lateral_que_nao_cabe() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let mut telas = Vec::new();
        for p in vertices_do_objeto(&s, id) {
            telas.push(pixel_do_ponto(&mut s, id, p));
        }
        let minx = telas.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
        let maxx = telas.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
        let miny = telas.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
        let maxy = telas.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
        let inicio = ((minx + maxx) / 2.0, miny - 5.0);
        let fim = (maxx + 5.0, maxy + 5.0);

        let alvos = AlvosLivres::de_modelo(&modelo_de(&s, id));
        let laterais: Vec<u32> = alvos
            .faces
            .iter()
            .filter(|f| f.normal.z.abs() < 1e-9)
            .map(|f| f.id)
            .collect();
        assert_eq!(laterais.len(), LADOS, "{nome}: faixas laterais");
        let mut inteiras = 0;
        for f in alvos.faces.iter().filter(|f| laterais.contains(&f.id)) {
            let mut toda_dentro = true;
            for tri in &f.triangulos {
                for p in tri {
                    let (x, y) = pixel_do_ponto(&mut s, id, *p);
                    if x < inicio.0 || x > fim.0 || y < inicio.1 || y > fim.1 {
                        toda_dentro = false;
                    }
                }
            }
            if toda_dentro {
                inteiras += 1;
            }
        }
        assert!(
            (1..LADOS).contains(&inteiras),
            "{nome}: faixas inteiras na caixa: {inteiras}"
        );

        s.definir_ferramenta(Ferramenta::Selecionar);
        s.selecionar_caixa_na_edicao(inicio, fim, Modificadores::default());
        let pegas: Vec<u32> = faces_escolhidas(&s)
            .into_iter()
            .filter(|f| laterais.contains(f))
            .collect();
        assert!(
            pegas.is_empty(),
            "{nome}: a caixa pegou faces da lateral: {pegas:?}"
        );
    }
}

/// A caixa de prova sem dobra, 600 x 560 x 720 mm.
fn caixa_plana() -> ModeloLivre {
    de_geometria(&caixa_em_mm([600.0, 560.0, 720.0]).unwrap())
        .unwrap()
        .0
}

/// A caixa de prova com um retângulo desenhado no topo (0,2 a 0,4 em X; 0,2 a 0,36 em Y), no grupo da caixa: a face
/// de cima tem um furo.
fn caixa_com_retangulo_no_topo() -> ModeloLivre {
    let mut m = caixa_plana();
    let g = *m.modelo().groups.keys().next().unwrap();
    modelo_livre::desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            v(0.2, 0.2, 0.72),
            v(0.4, 0.2, 0.72),
            v(0.4, 0.36, 0.72),
            v(0.2, 0.36, 0.72),
        ],
        None,
    )
    .expect("o retângulo entra no topo");
    m
}

/// O cilindro deitado: o eixo em Y e o centro em z = 300 mm. Gira o `cilindro()` com `transformar::transformar`.
fn cilindro_deitado() -> ModeloLivre {
    let mut m = cilindro();
    let todas: Vec<AlvoRef> = AlvosLivres::de_modelo(&m)
        .faces
        .iter()
        .map(|f| AlvoRef::Face(f.id))
        .collect();
    // Gira -90° em X (o eixo Z vai para Y) e sobe o centro para z = 0,3 m.
    let giro = DMat4::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let t = DMat4::from_translation(v(0.0, 0.0, 0.3)) * giro;
    modelo_livre::transformar::transformar(&mut m, &todas, t, None).expect("o cilindro gira");
    m
}

/// A caixa da tela em volta de todos os vértices do objeto, com 10 px de folga.
fn caixa_dos_vertices(s: &mut Sessao, id: Id<ObjetoLivre>) -> ((f64, f64), (f64, f64)) {
    let telas: Vec<(f64, f64)> = vertices_do_objeto(s, id)
        .into_iter()
        .map(|p| pixel_do_ponto(s, id, p))
        .collect();
    let minx = telas.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
    let miny = telas.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
    let maxx = telas.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
    let maxy = telas.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
    ((minx - 10.0, miny - 10.0), (maxx + 10.0, maxy + 10.0))
}

/// As faixas laterais do cilindro deitado (normal sem componente em Y).
fn faixas_do_deitado(a: &AlvosLivres) -> BTreeSet<u32> {
    a.faces
        .iter()
        .filter(|f| f.normal.y.abs() < 1e-9)
        .map(|f| f.id)
        .collect()
}

/// E13: a caixa em volta do cilindro deitado, com o corte em 300 mm, pega as 24 faixas. A metade de baixo sai pelo
/// corte: ela conta como retirada, e não como faixa fora da caixa. Só o arranjo parado, o corte é em mm do mundo.
#[test]
fn e13_caixa_com_corte_no_cilindro_deitado_pega_as_24_faixas() {
    for (nome, posicao, cota, par) in arranjos().into_iter().filter(|a| a.0.starts_with("parado")) {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro_deitado());
        s.definir_altura_corte_3d(300.0);
        s.alternar_corte_3d();
        let laterais = faixas_do_deitado(&AlvosLivres::de_modelo(&modelo_de(&s, id)));
        assert_eq!(laterais.len(), LADOS, "{nome}: faixas do cilindro");
        let (inicio, fim) = caixa_dos_vertices(&mut s, id);
        s.definir_ferramenta(Ferramenta::Selecionar);
        s.selecionar_caixa_na_edicao(inicio, fim, Modificadores::default());
        let pegas = faces_escolhidas(&s).intersection(&laterais).count();
        assert_eq!(
            pegas, LADOS,
            "{nome}: faixas escolhidas pela caixa com corte"
        );
    }
}

/// E14: o duplo clique na borda de cima do cilindro leva a tampa e as 24 faixas, e as 24 arestas do círculo. O Shift
/// na lateral tira as faixas e deixa a tampa.
#[test]
fn e14_duplo_clique_na_borda_leva_a_superficie_inteira() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let alvos = AlvosLivres::de_modelo(&modelo_de(&s, id));
        let meios: Vec<DVec3> = alvos
            .arestas_escolheveis()
            .filter(|a| (a.a.z - ALTURA).abs() < 1e-9 && (a.b.z - ALTURA).abs() < 1e-9)
            .map(|a| (a.a + a.b) / 2.0)
            .collect();
        assert_eq!(meios.len(), LADOS, "{nome}: arestas da borda de cima");
        // A borda que o clique pega como aresta (a visível): a primeira cujo meio, clicado, escolhe uma aresta.
        let mut q = None;
        for meio in meios {
            let p = pixel_do_ponto(&mut s, id, meio);
            clicar(&mut s, p, 1, Modificadores::default());
            if s.escolhidos_livres()
                .iter()
                .any(|a| matches!(a, AlvoRef::Aresta(_)))
            {
                q = Some(p);
                break;
            }
        }
        let q = q.expect("alguma borda de cima é pega como aresta");
        s.esc_na_edicao_livre();
        clicar(&mut s, q, 2, Modificadores::default());
        assert_eq!(tipos(&s), (25, 24, 0), "{nome}: duplo clique na borda");

        let lateral = pixel_do_ponto(&mut s, id, no_eixo());
        clicar(
            &mut s,
            lateral,
            1,
            Modificadores {
                shift: true,
                ..Modificadores::default()
            },
        );
        assert_eq!(tipos(&s), (1, 24, 0), "{nome}: Shift na lateral");
    }
}

/// E15: face plana com furo (a caixa com um retângulo desenhado no topo, no grupo da caixa). O duplo clique numa face do
/// topo dá 1 face e 8 arestas (4 do contorno e 4 do furo), as que `ligados` dá para a face.
#[test]
fn e15_duplo_clique_na_face_com_furo_da_1_face_e_8_arestas() {
    for (nome, posicao, cota, par) in arranjos() {
        let modelo = caixa_com_retangulo_no_topo();
        let (mut s, id) = sessao(posicao, cota, par, &modelo);
        let alvos = AlvosLivres::de_modelo(&modelo_de(&s, id));
        let topo: Vec<[DVec3; 3]> = alvos
            .faces
            .iter()
            .filter(|f| f.normal.z > 0.5)
            .flat_map(|f| f.triangulos.iter().copied())
            .collect();
        // O primeiro triângulo do topo que o clique pega como face (os outros caem em vértice ou aresta).
        let mut achou = None;
        for tri in topo {
            let p = pixel_do_ponto(&mut s, id, centro_do_triangulo(tri));
            clicar(&mut s, p, 1, Modificadores::default());
            if tipos(&s) == (1, 0, 0) {
                achou = Some(p);
                break;
            }
        }
        let q = achou.expect("um triângulo do topo que o clique pega como face");
        let face = *faces_escolhidas(&s).iter().next().expect("a face clicada");
        let do_modelo = modelo_de(&s, id);
        assert_eq!(
            do_modelo.modelo().faces[&face].holes.len(),
            1,
            "{nome}: a face do topo tem o furo"
        );
        clicar(&mut s, q, 2, Modificadores::default());
        assert_eq!(
            tipos(&s),
            (1, 8, 0),
            "{nome}: duplo clique na face com furo"
        );
        let ligadas = alvos
            .ligados(&do_modelo, AlvoRef::Face(face), false)
            .expect("a face é alvo do modelo");
        let mut arestas_do_nucleo = ligadas.arestas;
        arestas_do_nucleo.sort_unstable();
        let mut arestas_escolhidas: Vec<u32> = s
            .escolhidos_livres()
            .into_iter()
            .filter_map(|a| match a {
                AlvoRef::Aresta(id) => Some(id),
                _ => None,
            })
            .collect();
        arestas_escolhidas.sort_unstable();
        assert_eq!(
            arestas_escolhidas, arestas_do_nucleo,
            "{nome}: as arestas são as que o núcleo liga à face"
        );
    }
}

/// E16: o canto do topo dobrado pelo Mover (um passo, que se desfaz). Clique no topo (2 faces), desfazer, refazer:
/// 2 faces escolhidas ou nenhuma, nunca 1.
#[test]
fn e16_desfazer_e_refazer_com_o_topo_dobrado_nao_deixam_uma_face_so() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_plana());
        let canto = v(0.6, 0.56, 0.72);
        let q = pixel_do_ponto(&mut s, id, canto);
        s.definir_ferramenta(Ferramenta::Mover);
        s.fita_mover(q.0, q.1);
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(s.mover_tem_pegada(), "{nome}: a ponta não foi pega");
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let destino = pixel_do_ponto(&mut s, id, canto + v(0.0, 0.0, 0.1));
        s.fita_mover(destino.0, destino.1);
        for c in "100".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm"),
            "{nome}: {}",
            s.status()
        );

        let alvos = AlvosLivres::de_modelo(&modelo_de(&s, id));
        let do_topo = alvos
            .faces
            .iter()
            .find(|f| f.normal.z > 0.5)
            .expect("uma face do topo");
        let q = pixel_do_ponto(&mut s, id, centro_do_triangulo(do_topo.triangulos[0]));
        clicar(&mut s, q, 1, Modificadores::default());
        assert_eq!(faces_escolhidas(&s).len(), 2, "{nome}: o clique no topo");

        s.desfazer();
        s.refazer();
        let n = faces_escolhidas(&s).len();
        assert!(
            n == 2 || n == 0,
            "{nome}: depois de desfazer e refazer, {n} faces"
        );
    }
}

/// E17: o Girar e a Escala sem escolha pegam a lateral inteira, pelo cursor e pelo primeiro clique.
#[test]
fn e17_girar_e_escala_sem_escolha_pegam_as_24_faces_da_lateral() {
    for f in [Ferramenta::Girar, Ferramenta::Escala] {
        for (nome, posicao, cota, par) in arranjos() {
            let (mut s, id) = sessao(posicao, cota, par, &cilindro());
            let q = pixel_do_ponto(&mut s, id, no_eixo());
            s.definir_ferramenta(f);
            s.fita_mover(q.0, q.1);
            assert_eq!(s.pegos_para_mover().len(), 24, "{nome} {f:?}: o cursor");
            s.clicar_em(0, q.0, q.1, Modificadores::default());
            assert_eq!(
                s.pegos_para_mover().len(),
                24,
                "{nome} {f:?}: o primeiro clique"
            );
        }
    }
}

/// E18: copiar a lateral 1 m para o lado pelo Mover: de 26 faces para 50, com 24 escolhidas. Um clique numa faixa da
/// cópia escolhe as 24 dela.
#[test]
fn e18_copiar_a_lateral_um_metro_para_o_lado_e_clicar_na_copia() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &cilindro());
        let q = pixel_do_ponto(&mut s, id, no_eixo());
        clicar(&mut s, q, 1, Modificadores::default());
        assert_eq!(tipos(&s).0, 24, "{nome}: a lateral");
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_copia_livre();
        s.fita_mover(q.0, q.1);
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        s.alternar_trava_na_edicao(EixoMundo::X);
        let destino = pixel_do_ponto(&mut s, id, no_eixo() + v(1.0, 0.0, 0.0));
        s.fita_mover(destino.0, destino.1);
        for c in "1000".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert_eq!(
            modelo_de(&s, id).modelo().faces.len(),
            50,
            "{nome}: as faces"
        );
        assert_eq!(
            faces_escolhidas(&s).len(),
            24,
            "{nome}: a escolha depois da cópia"
        );

        let alvos = AlvosLivres::de_modelo(&modelo_de(&s, id));
        let copia = faixas_do_deitado_ou_de_pe(&alvos)
            .into_iter()
            .find(|f| f.triangulos[0].iter().all(|p| p.x > 0.5))
            .expect("uma faixa da cópia");
        let q2 = pixel_do_ponto(&mut s, id, centro_do_triangulo(copia.triangulos[0]));
        clicar(&mut s, q2, 1, Modificadores::default());
        assert_eq!(faces_escolhidas(&s).len(), 24, "{nome}: o clique na cópia");
    }
}

/// As faixas laterais de um cilindro de pé (normal sem componente em Z), com a face inteira.
fn faixas_do_deitado_ou_de_pe(a: &AlvosLivres) -> Vec<&modelo_livre::alvos::AlvoFace> {
    a.faces.iter().filter(|f| f.normal.z.abs() < 1e-9).collect()
}

/// Prova de tempo, não regra (`#[ignore]`): o movimento do mouse no Selecionar com a lateral de um cilindro de 360
/// lados escolhida, 200 movimentos. Mede a mediana e o máximo de cada `fita_mover`, em milissegundos.
/// Rodar em release: `cargo test --release --locked -j 2 -p editor --test face_curva -- --ignored --nocapture tempo_do_movimento_na_lateral_de_360_lados`.
#[test]
#[ignore]
fn tempo_do_movimento_na_lateral_de_360_lados() {
    const LADOS_360: usize = 360;
    const MOVIMENTOS: usize = 200;
    // O ponto no meio de um lado (não num vértice), a meia altura: dentro de uma face da lateral.
    let lateral = |k: usize| {
        let a = std::f64::consts::TAU * (k as f64 + 0.5) / LADOS_360 as f64;
        v(RAIO * a.cos(), RAIO * a.sin(), ALTURA / 2.0)
    };
    let (_, posicao, cota, par) = arranjos().into_iter().next().unwrap();
    let (mut s, id) = sessao(posicao, cota, par, &cilindro_com(LADOS_360));
    let q = pixel_do_ponto(&mut s, id, lateral(0));
    clicar(&mut s, q, 1, Modificadores::default());
    assert_eq!(tipos(&s).0, LADOS_360, "a lateral inteira entra na escolha");
    let pixels: Vec<(f64, f64)> = (0..MOVIMENTOS)
        .map(|i| pixel_do_ponto(&mut s, id, lateral((i * 37) % LADOS_360)))
        .collect();
    let mut tempos = Vec::with_capacity(MOVIMENTOS);
    for (x, y) in pixels {
        let inicio = Instant::now();
        s.fita_mover(x, y);
        tempos.push(inicio.elapsed().as_secs_f64() * 1000.0);
    }
    assert_eq!(
        tipos(&s).0,
        LADOS_360,
        "os movimentos não tiram a lateral da escolha"
    );
    tempos.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mediana = (tempos[MOVIMENTOS / 2 - 1] + tempos[MOVIMENTOS / 2]) / 2.0;
    let maximo = tempos[MOVIMENTOS - 1];
    println!(
        "tempo do movimento, cilindro de {LADOS_360} lados, lateral escolhida, {MOVIMENTOS} movimentos: \
         mediana {mediana:.3} ms, máximo {maximo:.3} ms"
    );
}
