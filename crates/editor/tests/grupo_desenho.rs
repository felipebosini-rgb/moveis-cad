//! Desenho e cópia com o filtro de grupo na sessão (contrato G5a, passo 2): a chave do grupo fechado ligada, o desenho
//! sobre P fechado não corta P, e com P aberto a linha e a peça nova ficam em P. Caixas de 600 mm inventadas, câmera
//! fixa, como em `grupo_aberto.rs`, de onde copiamos os auxiliares. A geometria é em metros; a tela, em mm.

use std::collections::{BTreeMap, BTreeSet};

use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{
    AlvoRef, AlvosLivres, DVec3, ModeloLivre, de_geometria, desenho, para_geometria, puxar,
};
use vista3d::ReferenciaObjeto;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Uma caixa de 600 mm no ponto `o`, solta na raiz (o mesmo jeito de `caixa_solta` em `grupo_aberto.rs`).
fn caixa_solta(m: &mut ModeloLivre, o: DVec3) {
    let r = [
        o,
        o + v(0.6, 0.0, 0.0),
        o + v(0.6, 0.6, 0.0),
        o + v(0.0, 0.6, 0.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, r, None).unwrap().faces[0];
    let sinal = m.modelo().normal(f).z.signum();
    puxar::puxar(m, f, 0.6 * sinal, None).unwrap();
}

/// Uma caixa de 600 mm como grupo automático (peça, sem grupo filho). Devolve o id do grupo.
fn peca(m: &mut ModeloLivre, o: DVec3) -> u32 {
    let antes: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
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

/// Cena: P (grupo do usuário) com as peças A (x 0) e C (x 2 m); B, peça comum, em x 0,6 m, encostada em A. `b_primeiro`:
/// B é criada antes de A (os ids invertem). Devolve o modelo, P, A e B.
fn cena(b_primeiro: bool) -> (ModeloLivre, u32, u32, u32) {
    let mut m = ModeloLivre::novo();
    let (a, b) = if b_primeiro {
        let b = peca(&mut m, v(0.6, 0.0, 0.0));
        let a = peca(&mut m, v(0.0, 0.0, 0.0));
        (a, b)
    } else {
        let a = peca(&mut m, v(0.0, 0.0, 0.0));
        let b = peca(&mut m, v(0.6, 0.0, 0.0));
        (a, b)
    };
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    (m, p, a, b)
}

/// Sessão com o modelo `m` em edição (como em `grupo_aberto.rs`).
fn sessao_com(m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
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
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.alterar(ambiente, |a: &mut Ambiente| a.nivel = Some(nivel))?;
            tx.alterar(id, |o: &mut ObjetoLivre| {
                o.geometria = geometria.clone();
                o.posicao = Transformacao::identidade();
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
    s.enquadrar_selecao();
    (s, id)
}

/// Sessão com o modelo `m` e a chave do grupo fechado ligada.
fn sessao_com_chave(m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
    let (mut s, id) = sessao_com(m);
    s.definir_clique_em_grupo(true);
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

fn cid_do(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap_or(0)
}

/// Move o cursor até `p` (o que a tela faz antes do aperto).
fn mover_para(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let pos = pixel_do_ponto(s, id, p);
    s.fita_mover(pos.0, pos.1);
}

/// Move o cursor até `p` e clica com a ferramenta atual.
fn clicar_no(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let pos = pixel_do_ponto(s, id, p);
    s.fita_mover(pos.0, pos.1);
    let cid = cid_do(s, id);
    s.clicar_em(cid, pos.0, pos.1, Modificadores::default());
}

/// Digita `texto` na caixa de medidas, uma tecla por caractere.
fn digitar(s: &mut Sessao, texto: &str) {
    for c in texto.chars() {
        s.fita_digitar(c);
    }
}

/// O modelo gravado do objeto `id`.
fn modelo_do(s: &Sessao, id: Id<ObjetoLivre>) -> ModeloLivre {
    let o = s.projeto().modelos_livres().obter(id).unwrap();
    de_geometria(&o.geometria).unwrap().0
}

/// A geometria de cada face, em metros (pelos vértices do contorno).
fn faces_em_metros(m: &ModeloLivre) -> BTreeMap<u32, Vec<DVec3>> {
    let md = m.modelo();
    md.faces
        .iter()
        .map(|(id, f)| (*id, f.outer.iter().map(|i| md.vertices[i].p).collect()))
        .collect()
}

/// As faces de `p` (com as ocultas), pelo id.
fn faces_de(m: &ModeloLivre, p: u32) -> BTreeSet<u32> {
    modelo_livre::grupos::expandir_grupo(m.modelo(), p)
        .into_iter()
        .filter_map(|a| match a {
            AlvoRef::Face(f) => Some(f),
            _ => None,
        })
        .collect()
}

/// O grupo de cima de um alvo (`None` se é comum).
fn grupo_de(m: &ModeloLivre, a: AlvoRef) -> Option<u32> {
    AlvosLivres::de_modelo(m).grupo_de_cima(a)
}

/// As faces de `p`, com a geometria: o que P tem de superfície, para ver se o desenho não cortou nada de P.
fn faces_de_p(m: &ModeloLivre, p: u32) -> BTreeMap<u32, Vec<DVec3>> {
    let todas = faces_em_metros(m);
    faces_de(m, p)
        .into_iter()
        .map(|f| (f, todas[&f].clone()))
        .collect()
}

/// As arestas de `p` (id e pontas), para ver se o desenho não cortou nada de P. Vale o que `expandir_grupo` dá: a
/// aresta de uma peça de P tem o grupo da peça, não o de P.
fn arestas_de_p(m: &ModeloLivre, p: u32) -> Vec<(u32, DVec3, DVec3)> {
    let dentro = modelo_livre::grupos::expandir_grupo(m.modelo(), p);
    AlvosLivres::de_modelo(m)
        .arestas_escolheveis()
        .filter(|e| dentro.contains(&AlvoRef::Aresta(e.id)))
        .map(|e| (e.id, e.a, e.b))
        .collect()
}

/// Os pontos (id e posição) dos vértices dos contornos das faces de `p`.
fn pontos_de_p(m: &ModeloLivre, p: u32) -> BTreeMap<u32, DVec3> {
    let md = m.modelo();
    faces_de(m, p)
        .into_iter()
        .flat_map(|f| md.faces[&f].outer.iter().copied())
        .map(|i| (i, md.vertices[&i].p))
        .collect()
}

/// Os contornos das faces de `p`, em nanômetros inteiros e ordenados: compara a geometria de P sem depender dos ids.
fn contornos_de(m: &ModeloLivre, p: u32) -> Vec<Vec<[i64; 3]>> {
    let todas = faces_em_metros(m);
    let mut contornos: Vec<Vec<[i64; 3]>> = faces_de(m, p)
        .into_iter()
        .map(|f| {
            todas[&f]
                .iter()
                .map(|q| {
                    [
                        (q.x * 1e9).round() as i64,
                        (q.y * 1e9).round() as i64,
                        (q.z * 1e9).round() as i64,
                    ]
                })
                .collect()
        })
        .collect();
    contornos.sort();
    contornos
}

/// O volume da caixa envolvente dos pontos de `p`, em metros cúbicos (as peças de P são caixas).
fn volume_de_p(m: &ModeloLivre, p: u32) -> f64 {
    let pontos: Vec<DVec3> = pontos_de_p(m, p).into_values().collect();
    let min = pontos.iter().fold(DVec3::splat(f64::MAX), |a, b| a.min(*b));
    let max = pontos.iter().fold(DVec3::splat(f64::MIN), |a, b| a.max(*b));
    let d = max - min;
    d.x * d.y * d.z
}

/// Os grupos que existem agora (id e nome), para achar a peça que um desenho criou.
fn grupos_com_nome(m: &ModeloLivre) -> BTreeMap<u32, (String, Option<u32>)> {
    m.modelo()
        .groups
        .iter()
        .map(|(id, g)| (*id, (g.name.clone(), g.parent)))
        .collect()
}

/// O id do grupo que aparece em `depois` e não estava em `antes`.
fn grupo_novo(antes: &ModeloLivre, depois: &ModeloLivre) -> u32 {
    let antigos = grupos_com_nome(antes);
    let novos: Vec<u32> = grupos_com_nome(depois)
        .keys()
        .filter(|g| !antigos.contains_key(g))
        .copied()
        .collect();
    assert_eq!(novos.len(), 1, "um grupo novo: {novos:?}");
    novos[0]
}

/// A aresta de `m` com as pontas `x` e `y` (em qualquer ordem), se existe.
fn aresta_entre(m: &ModeloLivre, x: DVec3, y: DVec3) -> Option<(u32, Option<u32>)> {
    AlvosLivres::de_modelo(m)
        .arestas_escolheveis()
        .find(|e| {
            (e.a.distance(x) < 1e-9 && e.b.distance(y) < 1e-9)
                || (e.a.distance(y) < 1e-9 && e.b.distance(x) < 1e-9)
        })
        .map(|e| (e.id, e.grupo))
}

/// Retângulo de 0,30 m sobre a face de cima de A (z 0,6), aberto pelo primeiro e o segundo canto.
fn retangulo_no_topo_de_a(s: &mut Sessao, id: Id<ObjetoLivre>) {
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_no(s, id, v(0.15, 0.15, 0.6));
    mover_para(s, id, v(0.45, 0.45, 0.6));
    clicar_no(s, id, v(0.45, 0.45, 0.6));
}

/// Puxa a face de cima de A 100 mm, por número, com P aberto (ou fechado, se a sessão não o tem aberto).
fn puxar_topo_de_a_100(s: &mut Sessao, id: Id<ObjetoLivre>) {
    s.definir_ferramenta(Ferramenta::Puxar);
    clicar_no(s, id, v(0.55, 0.55, 0.6));
    digitar(s, "100");
    s.enter_de_desenho();
}

#[test]
fn d1_retangulo_sobre_a_face_de_p_fechado_fica_solto_e_p_nao_muda() {
    let (m, p, _, _) = cena(false);
    let (mut s, id) = sessao_com_chave(&m);
    let antes = modelo_do(&s, id);
    let (faces_p, arestas_p, pontos_p) = (
        faces_de_p(&antes, p),
        arestas_de_p(&antes, p),
        pontos_de_p(&antes, p),
    );
    let (faces_antes, arestas_antes) = (antes.modelo().faces.len(), antes.modelo().edges.len());
    assert!(
        !arestas_p.is_empty(),
        "P tem arestas (a lista não pode vir vazia)"
    );

    retangulo_no_topo_de_a(&mut s, id);

    let depois = modelo_do(&s, id);
    assert_eq!(
        faces_de_p(&depois, p),
        faces_p,
        "as faces de P ficam iguais"
    );
    assert_eq!(
        arestas_de_p(&depois, p),
        arestas_p,
        "as arestas de P ficam iguais"
    );
    assert_eq!(
        pontos_de_p(&depois, p),
        pontos_p,
        "os pontos de P ficam iguais"
    );
    assert_eq!(depois.modelo().faces.len(), faces_antes + 1, "nasce 1 face");
    assert_eq!(
        depois.modelo().edges.len(),
        arestas_antes + 4,
        "nascem 4 arestas"
    );
    let novas_soltas = faces_em_metros(&depois)
        .keys()
        .filter(|f| !faces_em_metros(&antes).contains_key(f))
        .filter(|f| grupo_de(&depois, AlvoRef::Face(**f)).is_none())
        .count();
    assert_eq!(novas_soltas, 1, "a face nova é solta");
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());

    // Depois, P aberto e o Puxar da face de cima, por número: o mesmo volume de P que sem o retângulo.
    s.abrir_grupo(p);
    puxar_topo_de_a_100(&mut s, id);
    let com_modelo = modelo_do(&s, id);
    let com_retangulo = volume_de_p(&com_modelo, p);

    let (m_sem, p_sem, _, _) = cena(false);
    let (mut controle, id_c) = sessao_com_chave(&m_sem);
    controle.abrir_grupo(p_sem);
    puxar_topo_de_a_100(&mut controle, id_c);
    let controle_modelo = modelo_do(&controle, id_c);
    let sem_retangulo = volume_de_p(&controle_modelo, p_sem);

    assert!(
        (com_retangulo - sem_retangulo).abs() < 1e-12,
        "o mesmo volume: {com_retangulo} e {sem_retangulo}"
    );
    assert_eq!(
        faces_de(&com_modelo, p).len(),
        faces_de(&controle_modelo, p_sem).len(),
        "P tem o mesmo número de faces que no controle"
    );
    assert_eq!(
        contornos_de(&com_modelo, p),
        contornos_de(&controle_modelo, p_sem),
        "P tem os mesmos contornos que no controle"
    );
    // P vai de x 0 a 2,6 m (A e C), y 0 a 0,6 m e z 0 a 0,7 m (o topo de A foi puxado 100 mm).
    assert!(
        (com_retangulo - 2.6 * 0.6 * 0.7).abs() < 1e-9,
        "o volume de P: {com_retangulo}"
    );
}

#[test]
fn d3_p_aberto_linha_de_ponta_entra_na_peca_e_no_ar_nasce_peca_nova() {
    for b_primeiro in [false, true] {
        let (m, p, a, _) = cena(b_primeiro);
        let (mut s, id) = sessao_com_chave(&m);
        s.abrir_grupo(p);

        // a linha vai de uma ponta de A a outra ponta dela: fica em A
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_no(&mut s, id, v(0.0, 0.0, 0.6));
        clicar_no(&mut s, id, v(0.6, 0.6, 0.6));
        let depois = modelo_do(&s, id);
        let (_, grupo) =
            aresta_entre(&depois, v(0.0, 0.0, 0.6), v(0.6, 0.6, 0.6)).expect("a diagonal existe");
        assert_eq!(grupo, Some(a), "a diagonal entra em A (ordem {b_primeiro})");

        // retângulo no ar, no piso e longe: uma peça nova filha de P, num passo só
        let antes_ar = modelo_do(&s, id);
        s.definir_ferramenta(Ferramenta::Retangulo);
        clicar_no(&mut s, id, v(1.0, 1.5, 0.0));
        mover_para(&mut s, id, v(1.5, 2.0, 0.0));
        clicar_no(&mut s, id, v(1.5, 2.0, 0.0));
        let com_peca = modelo_do(&s, id);
        let nova = grupo_novo(&antes_ar, &com_peca);
        let (nome, pai) = grupos_com_nome(&com_peca)[&nova].clone();
        assert_eq!(nome, "Peça", "a peça nova se chama Peça");
        assert_eq!(
            pai,
            Some(p),
            "a peça nova é filha de P (ordem {b_primeiro})"
        );
        assert_eq!(
            faces_de(&com_peca, nova).len(),
            1,
            "o retângulo é a face da peça nova"
        );
        s.desfazer();
        assert_eq!(
            faces_em_metros(&modelo_do(&s, id)),
            faces_em_metros(&antes_ar),
            "desfazer tira o retângulo"
        );
        assert_eq!(
            grupos_com_nome(&modelo_do(&s, id)),
            grupos_com_nome(&antes_ar),
            "desfazer tira a peça nova"
        );

        // linha de duas partes longe da geometria: as duas na mesma peça nova. A ferramenta de desenho capta no piso
        // (z 0), então os pontos ficam no piso: o clique com z 0,3 cairia no piso, não no ar.
        let antes_linha = modelo_do(&s, id);
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_no(&mut s, id, v(1.0, 1.5, 0.0));
        clicar_no(&mut s, id, v(1.5, 1.5, 0.0));
        clicar_no(&mut s, id, v(1.5, 2.0, 0.0));
        let depois_linha = modelo_do(&s, id);
        let nova_linha = grupo_novo(&antes_linha, &depois_linha);
        let parte1 = aresta_entre(&depois_linha, v(1.0, 1.5, 0.0), v(1.5, 1.5, 0.0));
        let parte2 = aresta_entre(&depois_linha, v(1.5, 1.5, 0.0), v(1.5, 2.0, 0.0));
        assert_eq!(parte1.map(|x| x.1), Some(Some(nova_linha)), "a 1ª parte");
        assert_eq!(parte2.map(|x| x.1), Some(Some(nova_linha)), "a 2ª parte");
    }
}

/// Foto de um grupo, para ver que ele ficou igual: as faces (com a geometria), as arestas (id e pontas) e os pontos.
type Foto = (
    BTreeMap<u32, Vec<DVec3>>,
    Vec<(u32, DVec3, DVec3)>,
    BTreeMap<u32, DVec3>,
);

fn foto_de(m: &ModeloLivre, g: u32) -> Foto {
    (faces_de_p(m, g), arestas_de_p(m, g), pontos_de_p(m, g))
}

/// As faces que existem em `depois` e não existiam em `antes`.
fn faces_novas(antes: &ModeloLivre, depois: &ModeloLivre) -> Vec<u32> {
    let velhas = faces_em_metros(antes);
    faces_em_metros(depois)
        .keys()
        .filter(|f| !velhas.contains_key(*f))
        .copied()
        .collect()
}

/// As arestas que existem em `depois` e não existiam em `antes` (id).
fn arestas_novas(antes: &ModeloLivre, depois: &ModeloLivre) -> Vec<u32> {
    let velhas: BTreeSet<u32> = AlvosLivres::de_modelo(antes)
        .arestas_escolheveis()
        .map(|e| e.id)
        .collect();
    AlvosLivres::de_modelo(depois)
        .arestas_escolheveis()
        .map(|e| e.id)
        .filter(|id| !velhas.contains(id))
        .collect()
}

/// Quantas faces de `m` estão no plano do topo de A (z 0,6 m) e entre x 0 e x 0,6 m.
fn faces_no_topo_de_a(m: &ModeloLivre) -> usize {
    faces_em_metros(m)
        .values()
        .filter(|pts| {
            pts.iter()
                .all(|q| (q.z - 0.6).abs() < 1e-9 && (-1e-9..=0.6 + 1e-9).contains(&q.x))
        })
        .count()
}

#[test]
fn d2_linha_da_aresta_comum_com_p_fechado_entra_em_b_nas_duas_ordens() {
    for b_primeiro in [false, true] {
        let (m, _, a, b) = cena(b_primeiro);
        let (mut s, id) = sessao_com_chave(&m);
        let foto_a = foto_de(&modelo_do(&s, id), a);

        // a linha começa na aresta comum de A e B (x 0,6 m, y 0, z 0,3 m) e termina na face de cima de B
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_no(&mut s, id, v(0.6, 0.0, 0.3));
        clicar_no(&mut s, id, v(0.9, 0.3, 0.6));

        let depois = modelo_do(&s, id);
        let (_, grupo) =
            aresta_entre(&depois, v(0.6, 0.0, 0.3), v(0.9, 0.3, 0.6)).expect("a linha existe");
        assert_eq!(grupo, Some(b), "a linha entra em B (ordem {b_primeiro})");
        assert_eq!(
            foto_de(&depois, a),
            foto_a,
            "A fica igual (ordem {b_primeiro})"
        );
    }
}

#[test]
fn d4_p_aberto_linha_de_peca_de_p_ate_peca_de_fora_fica_em_p_e_a_de_fora_igual() {
    for b_primeiro in [false, true] {
        let (m, p, a, b) = cena(b_primeiro);
        let (mut s, id) = sessao_com_chave(&m);
        s.abrir_grupo(p);
        let foto_b = foto_de(&modelo_do(&s, id), b);

        // a linha começa no topo de A (peça de P) e termina no topo de B (peça de fora, encostada)
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_no(&mut s, id, v(0.3, 0.3, 0.6));
        clicar_no(&mut s, id, v(0.9, 0.3, 0.6));

        let depois = modelo_do(&s, id);
        // a linha cruza a borda do topo de A em x 0,6 m e se parte ali, como em qualquer peça: os dois trechos são de A
        for (de, ate) in [(0.3, 0.6), (0.6, 0.9)] {
            let (linha, grupo) =
                aresta_entre(&depois, v(de, 0.3, 0.6), v(ate, 0.3, 0.6)).expect("o trecho existe");
            assert_eq!(grupo, Some(a), "o trecho entra em A (ordem {b_primeiro})");
            assert_eq!(
                grupo_de(&depois, AlvoRef::Aresta(linha)),
                Some(p),
                "o trecho fica em P (ordem {b_primeiro})"
            );
        }
        assert_eq!(
            foto_de(&depois, b),
            foto_b,
            "B, a peça de fora, fica igual (ordem {b_primeiro})"
        );
    }
}

#[test]
fn d5_p_aberto_retangulo_no_ar_puxado_200_mm_e_peca_filha_de_p_fechada() {
    for b_primeiro in [false, true] {
        let (m, p, _, _) = cena(b_primeiro);
        let (mut s, id) = sessao_com_chave(&m);
        s.abrir_grupo(p);
        let antes = modelo_do(&s, id);

        // o retângulo no ar, no piso e longe de tudo, como em D3: uma peça nova filha de P
        s.definir_ferramenta(Ferramenta::Retangulo);
        clicar_no(&mut s, id, v(1.0, 1.5, 0.0));
        mover_para(&mut s, id, v(1.5, 2.0, 0.0));
        clicar_no(&mut s, id, v(1.5, 2.0, 0.0));
        let com_peca = modelo_do(&s, id);
        let nova = grupo_novo(&antes, &com_peca);

        // o Puxar da face da peça nova, 200 mm por número
        s.definir_ferramenta(Ferramenta::Puxar);
        clicar_no(&mut s, id, v(1.25, 1.75, 0.0));
        digitar(&mut s, "200");
        s.enter_de_desenho();

        let depois = modelo_do(&s, id);
        assert_eq!(
            grupos_com_nome(&depois)[&nova].1,
            Some(p),
            "a peça segue filha de P (ordem {b_primeiro})"
        );
        assert_eq!(
            faces_de(&depois, nova).len(),
            6,
            "a peça está fechada: 6 faces (ordem {b_primeiro})"
        );
        let volume = volume_de_p(&depois, nova);
        assert!(
            (volume - 0.5 * 0.5 * 0.2).abs() < 1e-9,
            "o volume da peça nova: {volume}"
        );
    }
}

#[test]
fn d6_copia_de_retangulo_solto_sobre_p_fechado_fica_solta_e_p_igual() {
    let (m, p, _, _) = cena(false);
    let (mut s, id) = sessao_com_chave(&m);

    // retângulo solto no piso, longe de tudo
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_no(&mut s, id, v(1.0, 1.5, 0.0));
    mover_para(&mut s, id, v(1.5, 2.0, 0.0));
    clicar_no(&mut s, id, v(1.5, 2.0, 0.0));
    let antes = modelo_do(&s, id);
    let foto_p = foto_de(&antes, p);

    // Mover com cópia: pega o retângulo no centro e solta sobre a face de cima de C (x 2,3 m, y 0,3 m)
    s.definir_ferramenta(Ferramenta::Selecionar);
    clicar_no(&mut s, id, v(1.25, 1.75, 0.0));
    s.definir_ferramenta(Ferramenta::Mover);
    s.alternar_copia_livre();
    clicar_no(&mut s, id, v(1.25, 1.75, 0.0));
    mover_para(&mut s, id, v(2.3, 0.3, 0.6));
    clicar_no(&mut s, id, v(2.3, 0.3, 0.6));

    let depois = modelo_do(&s, id);
    let novas = faces_novas(&antes, &depois);
    assert_eq!(novas.len(), 1, "a cópia é 1 face nova");
    assert_eq!(
        grupo_de(&depois, AlvoRef::Face(novas[0])),
        None,
        "a cópia fica solta"
    );
    // A cópia cai em cima da peça de C (z 0,6 m; x de 2,0 a 2,6 m), não no piso nem fora de P.
    let md = depois.modelo();
    let pontos_da_copia: Vec<DVec3> = md.faces[&novas[0]]
        .outer
        .iter()
        .map(|i| md.vertices[i].p)
        .collect();
    assert!(
        pontos_da_copia.iter().all(|q| (q.z - 0.6).abs() < 1e-9),
        "a cópia está em z 0,6 m: {pontos_da_copia:?}"
    );
    assert!(
        pontos_da_copia.iter().all(|q| (2.0..=2.6).contains(&q.x)),
        "a cópia está em x de 2,0 a 2,6 m: {pontos_da_copia:?}"
    );
    assert_eq!(foto_de(&depois, p), foto_p, "P fica igual");
}

#[test]
fn d6_com_p_aberto_linha_de_p_copiada_para_o_ar_fica_em_p() {
    let (m, p, _, _) = cena(false);
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = modelo_do(&s, id);

    // a aresta da frente do topo de A (x 0 a 0,6 m, y 0, z 0,6 m), copiada 900 mm para cima, no ar
    s.definir_ferramenta(Ferramenta::Selecionar);
    clicar_no(&mut s, id, v(0.3, 0.0, 0.6));
    s.definir_ferramenta(Ferramenta::Mover);
    s.alternar_copia_livre();
    clicar_no(&mut s, id, v(0.3, 0.0, 0.6));
    mover_para(&mut s, id, v(0.3, 0.0, 1.5));
    clicar_no(&mut s, id, v(0.3, 0.0, 1.5));

    let depois = modelo_do(&s, id);
    let novas = arestas_novas(&antes, &depois);
    assert_eq!(novas.len(), 1, "a cópia é 1 aresta nova");
    assert_eq!(
        grupo_de(&depois, AlvoRef::Aresta(novas[0])),
        Some(p),
        "a linha copiada fica em P"
    );
    assert_eq!(s.grupo_em_edicao(), Some(p), "segue aberto");
}

#[test]
fn d7_com_a_chave_desligada_o_retangulo_corta_a_face_de_cima_como_hoje() {
    let (m, p, _, _) = cena(false);
    let (mut s, id) = sessao_com(&m);
    let antes = modelo_do(&s, id);
    assert_eq!(
        faces_no_topo_de_a(&antes),
        1,
        "antes, o topo de A é uma face"
    );
    let faces_antes = antes.modelo().faces.len();
    let foto_p = foto_de(&antes, p);

    retangulo_no_topo_de_a(&mut s, id);

    let depois = modelo_do(&s, id);
    assert_eq!(
        faces_no_topo_de_a(&depois),
        2,
        "com a chave desligada, a face de cima vira duas"
    );
    assert_eq!(
        depois.modelo().faces.len(),
        faces_antes + 1,
        "uma face a mais no total"
    );
    assert_ne!(
        foto_de(&depois, p),
        foto_p,
        "as faces de P mudam, como hoje"
    );
}

#[test]
fn linha_no_ar_desfeita_nao_deixa_sobra_e_a_proxima_nasce_peca_nova() {
    let (m, p, _, _) = cena(false);
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = modelo_do(&s, id);

    // a primeira parte da linha, longe da geometria, e desfazer logo depois dela
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_no(&mut s, id, v(1.0, 1.5, 0.0));
    clicar_no(&mut s, id, v(1.5, 1.5, 0.0));
    assert!(
        aresta_entre(&modelo_do(&s, id), v(1.0, 1.5, 0.0), v(1.5, 1.5, 0.0)).is_some(),
        "a 1ª parte existe"
    );
    s.desfazer();
    let desfeito = modelo_do(&s, id);
    assert_eq!(
        faces_em_metros(&desfeito),
        faces_em_metros(&antes),
        "desfazer tira a 1ª parte"
    );
    assert_eq!(
        grupos_com_nome(&desfeito),
        grupos_com_nome(&antes),
        "desfazer tira a peça nova"
    );

    // outra linha no ar, em outro lugar: uma peça nova filha de P, e nada da primeira sobra
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_no(&mut s, id, v(1.0, 2.2, 0.0));
    clicar_no(&mut s, id, v(1.5, 2.2, 0.0));
    let depois = modelo_do(&s, id);
    let nova = grupo_novo(&antes, &depois);
    let (nome, pai) = grupos_com_nome(&depois)[&nova].clone();
    assert_eq!(nome, "Peça", "a peça nova se chama Peça");
    assert_eq!(pai, Some(p), "a peça nova é filha de P");
    assert_eq!(
        aresta_entre(&depois, v(1.0, 2.2, 0.0), v(1.5, 2.2, 0.0)).map(|x| x.1),
        Some(Some(nova)),
        "a linha nova está na peça nova"
    );
    assert!(
        aresta_entre(&depois, v(1.0, 1.5, 0.0), v(1.5, 1.5, 0.0)).is_none(),
        "nada da 1ª parte sobra"
    );
}

#[test]
fn retangulo_recusado_com_medida_zero_nao_cria_grupo() {
    let (m, p, _, _) = cena(false);
    for (caso, segundo) in [
        ("dois cliques no mesmo lugar", v(1.0, 1.5, 0.0)),
        ("medida zero", v(1.5, 1.5, 0.0)),
    ] {
        let (mut s, id) = sessao_com_chave(&m);
        s.abrir_grupo(p);
        let antes = modelo_do(&s, id);
        s.definir_ferramenta(Ferramenta::Retangulo);
        clicar_no(&mut s, id, v(1.0, 1.5, 0.0));
        clicar_no(&mut s, id, segundo);
        let depois = modelo_do(&s, id);
        assert_eq!(
            grupos_com_nome(&depois),
            grupos_com_nome(&antes),
            "{caso}: nenhum grupo novo"
        );
        assert_eq!(
            faces_em_metros(&depois),
            faces_em_metros(&antes),
            "{caso}: nenhuma face nova"
        );
    }
}

#[test]
fn p_fechado_no_meio_da_linha_faz_a_proxima_linha_nascer_solta() {
    let (m, p, _, _) = cena(false);
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_no(&mut s, id, v(1.0, 2.2, 0.0));
    s.fechar_grupo();
    assert_eq!(s.grupo_em_edicao(), None, "P fechado");
    // uma linha inteira, desenhada depois de fechar P
    clicar_no(&mut s, id, v(1.0, 2.2, 0.0));
    clicar_no(&mut s, id, v(1.5, 2.2, 0.0));
    let depois = modelo_do(&s, id);
    assert_eq!(
        aresta_entre(&depois, v(1.0, 2.2, 0.0), v(1.5, 2.2, 0.0)).map(|x| x.1),
        Some(None),
        "a linha nasce solta, fora de P"
    );
}
