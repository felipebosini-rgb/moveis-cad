//! Grupo fechado na sessão (contrato G3b): a chave do clique e da caixa, com caixas de 600 mm inventadas. Câmera
//! fixa, como em `grupos_livres.rs`, de onde copiamos os auxiliares. A geometria é em metros; a tela, em mm.

use std::collections::{BTreeMap, BTreeSet};

use editor::fita::EixoMundo;
use editor::inferencia::AlvoDaCaptura;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::grupos::expandir_grupo;
use modelo_livre::{
    AlvoRef, AlvosLivres, DVec3, ModeloLivre, de_geometria, desenho, para_geometria, puxar,
};
use vista3d::ReferenciaObjeto;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn ctrl() -> Modificadores {
    Modificadores {
        ctrl: true,
        ..Modificadores::default()
    }
}

fn shift() -> Modificadores {
    Modificadores {
        shift: true,
        ..Modificadores::default()
    }
}

fn ctrl_shift() -> Modificadores {
    Modificadores {
        ctrl: true,
        shift: true,
        ..Modificadores::default()
    }
}

/// Uma caixa de 600 mm no ponto `o`, solta na raiz (o mesmo jeito de `caixa_solta` em `grupos_livres.rs`).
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

/// Uma caixa de 600 mm como grupo automático (peça). Devolve o id do grupo.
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

/// Grupo P com duas peças (x 0 e x 2 m) e uma caixa comum (x 4 m). Devolve o modelo e o id de P.
fn modelo_com_grupo_e_comum() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    caixa_solta(&mut m, v(4.0, 0.0, 0.0));
    (m, p)
}

/// Grupo P (x 0 e x 2 m), grupo Q (x 4 e x 6 m) e uma caixa comum (x 8 m). Devolve o modelo e os ids de P e Q.
fn modelo_dois_grupos_e_comum() -> (ModeloLivre, u32, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    let e = peca(&mut m, v(4.0, 0.0, 0.0));
    let g = peca(&mut m, v(6.0, 0.0, 0.0));
    let q = agrupar_em(&mut m, &[e, g]);
    caixa_solta(&mut m, v(8.0, 0.0, 0.0));
    (m, p, q)
}

/// Sessão com o modelo `m` em edição (como em `grupos_livres.rs`).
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

/// Clica no ponto `p` com a ferramenta de selecionar (o que a tela faz: movimento, depois o clique).
fn clicar_n(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3, mods: Modificadores, contagem: u8) {
    let pos = pixel_do_ponto(s, id, p);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(pos.0, pos.1);
    s.clicar_na_edicao_livre(pos, mods, contagem);
}

fn clicar(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3, mods: Modificadores) {
    clicar_n(s, id, p, mods, 1);
}

/// A escolha inteira do modo, como conjunto.
fn escolha(s: &Sessao) -> BTreeSet<AlvoRef> {
    s.escolhidos_livres().into_iter().collect()
}

#[test]
fn f1_com_a_chave_face_aresta_e_ponta_do_grupo_escolhem_o_grupo_inteiro() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com(&m);
    s.definir_clique_em_grupo(true);
    assert!(s.clique_em_grupo());
    let grupo = BTreeSet::from([AlvoRef::Grupo(p)]);
    for ponto in [v(0.3, 0.3, 0.6), v(0.3, 0.0, 0.6), v(0.0, 0.0, 0.6)] {
        clicar(&mut s, id, ponto, Modificadores::default());
        assert_eq!(escolha(&s), grupo, "clique em {ponto:?} com a chave ligada");
    }
    clicar(&mut s, id, v(4.3, 0.3, 0.6), Modificadores::default());
    let comum = escolha(&s);
    assert!(
        !comum.is_empty() && comum.iter().all(|a| matches!(a, AlvoRef::Face(_))),
        "a caixa comum dá a face, sem Grupo"
    );
    // Com a chave desligada, a face do grupo dá a face (o de sempre).
    s.definir_clique_em_grupo(false);
    assert!(!s.clique_em_grupo());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    let sem_chave = escolha(&s);
    assert!(
        !sem_chave.is_empty() && sem_chave.iter().all(|a| matches!(a, AlvoRef::Face(_))),
        "com a chave desligada, a face do grupo dá a face: {sem_chave:?}"
    );
}

#[test]
fn f2_com_a_chave_ctrl_soma_shift_alterna_e_ctrl_shift_tira() {
    let (m, p, q) = modelo_dois_grupos_e_comum();
    let (mut s, id) = sessao_com(&m);
    s.definir_clique_em_grupo(true);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "1: o clique sem modificador escolhe P"
    );
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p), AlvoRef::Grupo(q)]),
        "2: Ctrl soma Q"
    );
    clicar(&mut s, id, v(8.3, 0.3, 0.6), ctrl());
    let faces: Vec<AlvoRef> = escolha(&s)
        .into_iter()
        .filter(|a| matches!(a, AlvoRef::Face(_)))
        .collect();
    assert_eq!(faces.len(), 1, "3: a face comum entra");
    let comum = faces[0];
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p), AlvoRef::Grupo(q), comum]),
        "3: Ctrl soma a face comum"
    );
    clicar(&mut s, id, v(0.3, 0.3, 0.6), shift());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(q), comum]),
        "4: Shift alterna P (tira)"
    );
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl_shift());
    assert_eq!(escolha(&s), BTreeSet::from([comum]), "5: Ctrl+Shift tira Q");
}

#[test]
fn f3_duplo_abre_o_grupo_e_shift_duplo_nao_zera() {
    let (m, p, _q) = modelo_dois_grupos_e_comum();
    let (mut s, id) = sessao_com(&m);
    s.definir_clique_em_grupo(true);
    let grupo_p = BTreeSet::from([AlvoRef::Grupo(p)]);
    let ponto = v(0.3, 0.3, 0.6);
    clicar_n(&mut s, id, ponto, Modificadores::default(), 1);
    assert_eq!(escolha(&s), grupo_p, "simples");
    clicar_n(&mut s, id, ponto, Modificadores::default(), 2);
    assert_eq!(s.grupo_em_edicao(), Some(p), "duplo: abre P");
    assert!(escolha(&s).is_empty(), "duplo: abrir zera a escolha");
    clicar_n(&mut s, id, ponto, Modificadores::default(), 3);
    assert_eq!(s.grupo_em_edicao(), Some(p), "triplo: P continua aberto");
    let e = escolha(&s);
    assert!(
        e.iter().any(|a| matches!(a, AlvoRef::Face(_))),
        "triplo: escolhe face de P: {e:?}"
    );
    assert!(
        e.iter()
            .all(|a| matches!(a, AlvoRef::Face(_) | AlvoRef::Aresta(_))),
        "triplo: só faces e arestas, sem Grupo: {e:?}"
    );

    // Shift num grupo ainda não escolhido: o duplo parte da base (vazia) e alterna P, sem zerar.
    let (mut s, id) = sessao_com(&m);
    s.definir_clique_em_grupo(true);
    clicar_n(&mut s, id, ponto, shift(), 1);
    assert_eq!(escolha(&s), grupo_p, "shift simples alterna P");
    clicar_n(&mut s, id, ponto, shift(), 2);
    assert_eq!(
        escolha(&s),
        grupo_p,
        "shift duplo em grupo não escolhido: não fica vazio"
    );
}

/// Os oito cantos da caixa de 600 mm que começa em `o` (metros).
fn pontos_da_caixa(o: DVec3) -> Vec<DVec3> {
    let mut pontos = Vec::new();
    for dx in [0.0, 0.6] {
        for dy in [0.0, 0.6] {
            for dz in [0.0, 0.6] {
                pontos.push(o + v(dx, dy, dz));
            }
        }
    }
    pontos
}

/// O retângulo de pixels (com 2 px de folga) em volta dos `pontos` (metros) na vista.
fn retangulo_de(s: &mut Sessao, id: Id<ObjetoLivre>, pontos: &[DVec3]) -> ((f64, f64), (f64, f64)) {
    let mut minimo = (f64::MAX, f64::MAX);
    let mut maximo = (f64::MIN, f64::MIN);
    for p in pontos {
        let (x, y) = pixel_do_ponto(s, id, *p);
        minimo = (minimo.0.min(x), minimo.1.min(y));
        maximo = (maximo.0.max(x), maximo.1.max(y));
    }
    (
        (minimo.0 - 2.0, minimo.1 - 2.0),
        (maximo.0 + 2.0, maximo.1 + 2.0),
    )
}

#[test]
fn f4_caixa_com_a_chave_so_escolhe_o_grupo_inteiro_ou_nada_dele() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com(&m);
    s.definir_clique_em_grupo(true);
    let a = pontos_da_caixa(v(0.0, 0.0, 0.0));
    let b = pontos_da_caixa(v(2.0, 0.0, 0.0));
    let c = pontos_da_caixa(v(4.0, 0.0, 0.0));
    let ab: Vec<DVec3> = a.iter().chain(b.iter()).copied().collect();
    let tudo: Vec<DVec3> = ab.iter().chain(c.iter()).copied().collect();
    let (ini_a, fim_a) = retangulo_de(&mut s, id, &a);
    let (ini_ab, fim_ab) = retangulo_de(&mut s, id, &ab);
    let (ini_t, fim_t) = retangulo_de(&mut s, id, &tudo);
    let grupo = BTreeSet::from([AlvoRef::Grupo(p)]);

    // i) Da esquerda para a direita, só uma das caixas de P dentro: nada de P.
    s.selecionar_caixa_na_edicao(ini_a, fim_a, Modificadores::default());
    assert!(
        escolha(&s).is_empty(),
        "uma caixa de P, inteira: nada do grupo: {:?}",
        escolha(&s)
    );

    // ii) Da esquerda para a direita, as duas caixas de P dentro: Grupo(P).
    s.selecionar_caixa_na_edicao(ini_ab, fim_ab, Modificadores::default());
    assert_eq!(escolha(&s), grupo, "as duas caixas de P: Grupo(P)");

    // iii) Da direita para a esquerda, tocando P: Grupo(P), e nunca face ou aresta de P.
    s.selecionar_caixa_na_edicao(fim_a, ini_a, Modificadores::default());
    assert_eq!(
        escolha(&s),
        grupo,
        "da direita para a esquerda, tocando P: Grupo(P)"
    );

    // iv) Em volta de tudo: Grupo(P) mais o que a caixa comum escolhe com a chave desligada.
    s.selecionar_caixa_na_edicao(ini_t, fim_t, Modificadores::default());
    let com_chave = escolha(&s);
    let (mut s2, id2) = sessao_com(&m);
    let (ini_c, fim_c) = retangulo_de(&mut s2, id2, &c);
    s2.selecionar_caixa_na_edicao(ini_c, fim_c, Modificadores::default());
    let mut esperado = escolha(&s2);
    esperado.insert(AlvoRef::Grupo(p));
    assert_eq!(
        com_chave, esperado,
        "caixa em volta de tudo: Grupo(P) e a parte da comum"
    );
}

#[test]
fn f6_cem_cursores_a_marca_e_o_clique_combinam_com_a_chave() {
    let (m, _p) = modelo_com_grupo_e_comum();
    let (mut s, _id) = sessao_com(&m);
    s.definir_clique_em_grupo(true);
    let mut semente: u64 = 0x2E_6B_3A;
    let mut sorteio = |limite: f64| -> f64 {
        semente = semente
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((semente >> 11) as f64 / (1u64 << 53) as f64) * limite
    };
    for _ in 0..100 {
        let pos = (sorteio(1000.0), sorteio(800.0));
        s.definir_ferramenta(Ferramenta::Selecionar);
        s.fita_mover(pos.0, pos.1);
        let marca = s.marca_da_edicao_livre();
        s.clicar_na_edicao_livre(pos, Modificadores::default(), 1);
        let esc = escolha(&s);
        match marca {
            Some((captura, _)) => {
                assert!(!esc.is_empty(), "marca sem escolha em {pos:?}");
                assert!(
                    matches!(captura.alvo, AlvoDaCaptura::DoObjeto(a) if esc.contains(&a)),
                    "o alvo da marca não está na escolha em {pos:?}: {esc:?}"
                );
            }
            None => assert!(esc.is_empty(), "escolha sem marca em {pos:?}: {esc:?}"),
        }
    }
}

/// O primeiro `Grupo` da escolha, se há.
fn grupo_da_escolha(s: &Sessao) -> Option<u32> {
    escolha(s).iter().find_map(|a| match a {
        AlvoRef::Grupo(p) => Some(*p),
        _ => None,
    })
}

#[test]
fn f7_faces_escolhidas_com_a_chave_desligada_viram_o_grupo_ao_refazer_com_a_chave() {
    let mut m = ModeloLivre::novo();
    peca(&mut m, v(0.0, 0.0, 0.0));
    peca(&mut m, v(2.0, 0.0, 0.0));
    let (mut s, id) = sessao_com(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    s.agrupar_escolhidos_livres();
    assert!(s.desfazer().is_some(), "agrupar é um passo");
    s.definir_clique_em_grupo(true);
    assert!(s.refazer().is_some(), "refazer existe");
    let p = grupo_da_escolha(&s).expect("refazer com a chave: a escolha tem o grupo");
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "as faces do grupo viram Grupo(P)"
    );
    assert!(s.desfazer().is_some(), "desfazer o agrupar");
    assert_eq!(
        grupo_da_escolha(&s),
        None,
        "desfazer o agrupar tira o Grupo da escolha"
    );
}

#[test]
fn f5_corte_que_retira_uma_caixa_do_grupo_nao_impede_a_caixa_da_outra() {
    // A (no chão) fica; B (de 1000 a 1600 mm) é retirada inteira pelo corte em 800 mm, que mantém o lado de baixo.
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(2.0, 0.0, 1.0));
    let p = agrupar_em(&mut m, &[a, b]);
    let (mut s, id) = sessao_com(&m);
    s.definir_clique_em_grupo(true);
    s.alternar_corte_3d();
    assert!(s.definir_altura_corte_3d(800.0));
    let pontos_de_a = pontos_da_caixa(v(0.0, 0.0, 0.0));
    let (ini, fim) = retangulo_de(&mut s, id, &pontos_de_a);
    s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "a caixa de A, com B retirada pelo corte: entra Grupo(P)"
    );
}

// ---- Contrato G3c: mover, girar, escalar, copiar, apagar, agrupar, desagrupar e juntar com `Grupo` na escolha ----

fn digitar(s: &mut Sessao, texto: &str) {
    for c in texto.chars() {
        s.fita_digitar(c);
    }
}

fn modelo_do(s: &Sessao, id: Id<ObjetoLivre>) -> ModeloLivre {
    let o = s.projeto().modelos_livres().obter(id).unwrap();
    de_geometria(&o.geometria).unwrap().0
}

fn faces_em_metros(m: &ModeloLivre) -> BTreeMap<u32, Vec<DVec3>> {
    let md = m.modelo();
    md.faces
        .iter()
        .map(|(id, f)| (*id, f.outer.iter().map(|i| md.vertices[i].p).collect()))
        .collect()
}

/// O que um passo pode mudar: as faces com as pontas (metros) e a quantidade de grupos.
fn assinatura(s: &Sessao, id: Id<ObjetoLivre>) -> (BTreeMap<u32, Vec<DVec3>>, usize) {
    let m = modelo_do(s, id);
    (faces_em_metros(&m), m.modelo().groups.len())
}

/// As faces de `p` (com as ocultas), pelo id.
fn faces_de(m: &ModeloLivre, p: u32) -> BTreeSet<u32> {
    expandir_grupo(m.modelo(), p)
        .into_iter()
        .filter_map(|a| match a {
            AlvoRef::Face(f) => Some(f),
            _ => None,
        })
        .collect()
}

fn perto(a: &[DVec3], b: &[DVec3]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (*x - *y).length() < 1e-6)
}

/// Grupo de cima de cada face (`None` se a face é comum).
fn grupo_de_cada_face(m: &ModeloLivre) -> BTreeMap<u32, Option<u32>> {
    let alvos = AlvosLivres::de_modelo(m);
    m.modelo()
        .faces
        .keys()
        .map(|f| (*f, alvos.grupo_de_cima(AlvoRef::Face(*f))))
        .collect()
}

/// As faces de `de_p` estão em `f` (metros); as outras ficaram iguais. Quantidade de faces e grupo de cada face não mudam.
fn conferir_movimento(
    antes: &ModeloLivre,
    depois: &ModeloLivre,
    de_p: &BTreeSet<u32>,
    f: impl Fn(DVec3) -> DVec3,
) {
    let (pa, pd) = (faces_em_metros(antes), faces_em_metros(depois));
    assert_eq!(pd.len(), pa.len(), "quantidade de faces");
    assert_eq!(
        grupo_de_cada_face(depois),
        grupo_de_cada_face(antes),
        "grupo de cada face"
    );
    for (face, pontos) in &pa {
        let esperado: Vec<DVec3> = if de_p.contains(face) {
            pontos.iter().map(|q| f(*q)).collect()
        } else {
            pontos.clone()
        };
        assert!(
            perto(&pd[face], &esperado),
            "face {face}: {:?} != {:?}",
            pd[face],
            esperado
        );
    }
}

/// Os dois conjuntos de pontas são iguais (tolerância de `perto`), sem contar repetição.
fn mesmo_conjunto(a: &[DVec3], b: &[DVec3]) -> bool {
    let no_outro = |x: &DVec3, lista: &[DVec3]| lista.iter().any(|y| (*x - *y).length() < 1e-6);
    a.iter().all(|x| no_outro(x, b)) && b.iter().all(|y| no_outro(y, a))
}

/// Sessão com o modelo `m` e a chave do grupo fechado ligada.
fn sessao_com_chave(m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
    let (mut s, id) = sessao_com(m);
    s.definir_clique_em_grupo(true);
    (s, id)
}

/// Sessão com a chave, e `Grupo(p)` escolhido por um clique numa face de P.
fn sessao_com_p_escolhido(m: &ModeloLivre, p: u32) -> (Sessao, Id<ObjetoLivre>) {
    let (mut s, id) = sessao_com_chave(m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "P escolhido"
    );
    (s, id)
}

/// P com a caixa de x 0 m (`a`) e a de x 2 m (`c`), `c` oculta; uma caixa comum encostada em `c` (x 2,6 m).
fn modelo_com_oculta_e_comum() -> (ModeloLivre, u32, u32, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    m.operar(None, |x| x.set_hidden(&[c], true))
        .expect("oculta c");
    caixa_solta(&mut m, v(2.6, 0.0, 0.0));
    (m, p, a, c)
}

/// Com o Mover, pega o canto (0; 0; 0,6) do escolhido (ou do que está sob o cursor) e anda `mm` em X (trava em X).
fn mover_em_x(s: &mut Sessao, id: Id<ObjetoLivre>, mm: &str) {
    let canto = pixel_do_ponto(s, id, v(0.0, 0.0, 0.6));
    s.fita_mover(canto.0, canto.1);
    s.clicar_em(0, canto.0, canto.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a partida não foi marcada");
    s.alternar_trava_na_edicao(EixoMundo::X);
    let destino = pixel_do_ponto(s, id, v(0.5, 0.0, 0.6));
    s.fita_mover(destino.0, destino.1);
    digitar(s, mm);
    s.enter_do_rodape();
}

/// Clica no ponto `p` com a ferramenta que já está ativa (Girar, Escala), sem trocar para Selecionar.
fn clicar_na_ferramenta(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let q = pixel_do_ponto(s, id, p);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, Modificadores::default());
}

/// Depois da cópia de P: a escolha é um grupo novo `Grupo(n)` com 2 peças, cujas pontas são as de P passadas por `f`; o original ficou igual.
fn conferir_copia_de_p(
    s: &Sessao,
    id: Id<ObjetoLivre>,
    p: u32,
    antes: &BTreeMap<u32, Vec<DVec3>>,
    f: impl Fn(DVec3) -> DVec3,
) -> u32 {
    let esc = escolha(s);
    assert_eq!(esc.len(), 1, "a escolha é só o grupo novo: {esc:?}");
    let n = match esc.iter().next() {
        Some(AlvoRef::Grupo(n)) => *n,
        outro => panic!("a escolha devia ser um grupo novo: {outro:?}"),
    };
    assert_ne!(n, p, "o grupo novo não é P");
    let m = modelo_do(s, id);
    assert_eq!(
        faces_de(&m, n).len(),
        faces_de(&m, p).len(),
        "o grupo novo tem as peças de P"
    );
    let depois = faces_em_metros(&m);
    let pecas: BTreeSet<u32> = faces_de(&m, n)
        .iter()
        .filter_map(|x| m.modelo().faces[x].group)
        .collect();
    assert_eq!(pecas.len(), 2, "o grupo novo tem 2 peças");
    let pontas_do_novo: Vec<DVec3> = faces_de(&m, n)
        .iter()
        .flat_map(|x| depois[x].clone())
        .collect();
    let esperadas: Vec<DVec3> = faces_de(&m, p)
        .iter()
        .flat_map(|x| antes[x].iter().map(|q| f(*q)))
        .collect();
    assert!(
        mesmo_conjunto(&pontas_do_novo, &esperadas),
        "as pontas do grupo novo são as de P passadas por f: {pontas_do_novo:?} != {esperadas:?}"
    );
    for face in faces_de(&m, p) {
        assert!(
            perto(&depois[&face], &antes[&face]),
            "face {face} do original ficou igual"
        );
    }
    n
}

#[test]
fn m1_mover_digitado_anda_o_grupo_com_a_oculta_e_a_comum_fica() {
    let (m, p, _a, c) = modelo_com_oculta_e_comum();
    // Prova de que `c` está oculta: tem faces, e nenhuma delas é alvo.
    let alvos = AlvosLivres::de_modelo(&m);
    assert!(!faces_de(&m, c).is_empty(), "c tem faces");
    for f in faces_de(&m, c) {
        assert!(!alvos.contem(AlvoRef::Face(f)), "face {f} de c é alvo");
    }
    let (mut s, id) = sessao_com_chave(&m);
    let antes = faces_em_metros(&modelo_do(&s, id));
    let antes_m = modelo_do(&s, id);
    let de_p = faces_de(&modelo_do(&s, id), p);
    s.definir_ferramenta(Ferramenta::Mover);
    mover_em_x(&mut s, id, "300");
    assert_eq!(s.mensagem(), "Movido 300 mm.");
    let depois_m = modelo_do(&s, id);
    conferir_movimento(&antes_m, &depois_m, &de_p, |q| q + v(0.3, 0.0, 0.0));
    assert_eq!(
        faces_de(&depois_m, p),
        de_p,
        "P continua com as mesmas faces"
    );
    assert!(s.desfazer().is_some(), "mover é passo");
    assert_eq!(
        faces_em_metros(&modelo_do(&s, id)),
        antes,
        "desfazer devolve tudo"
    );
}

#[test]
fn m2_mover_sem_escolha_com_o_cursor_no_grupo_pega_o_grupo_inteiro() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    let antes = modelo_do(&s, id);
    let de_p = faces_de(&antes, p);
    let canto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.6));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(canto.0, canto.1);
    assert_eq!(s.pegos_para_mover(), BTreeSet::from([AlvoRef::Grupo(p)]));
    mover_em_x(&mut s, id, "300");
    conferir_movimento(&antes, &modelo_do(&s, id), &de_p, |q| q + v(0.3, 0.0, 0.0));
}

#[test]
fn m3_copiar_o_mover_de_p_faz_um_grupo_novo_e_o_original_fica_igual() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    let antes = faces_em_metros(&modelo_do(&s, id));
    s.definir_ferramenta(Ferramenta::Mover);
    s.alternar_copia_livre();
    mover_em_x(&mut s, id, "1000");
    assert_eq!(s.mensagem(), "Copiado a 1000 mm.");
    assert!(!s.copia_ligada(), "a cópia ficou ligada");
    conferir_copia_de_p(&s, id, p, &antes, |q| q + v(1.0, 0.0, 0.0));
}

#[test]
fn m3_copiar_girando_p_90_faz_um_grupo_novo_e_o_original_fica_igual() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    let antes = faces_em_metros(&modelo_do(&s, id));
    s.definir_ferramenta(Ferramenta::Girar);
    s.alternar_copia_livre();
    clicar_na_ferramenta(&mut s, id, v(0.0, 0.0, 0.0));
    s.alternar_trava_na_edicao(EixoMundo::Z);
    clicar_na_ferramenta(&mut s, id, v(0.6, 0.0, 0.0));
    digitar(&mut s, "90");
    s.enter_do_rodape();
    assert!(
        s.status().contains("Copiado com giro de 90°."),
        "{}",
        s.status()
    );
    conferir_copia_de_p(&s, id, p, &antes, |q| DVec3::new(-q.y, q.x, q.z));
}

#[test]
fn m3_copiar_escalando_p_2_faz_um_grupo_novo_e_o_original_fica_igual() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    let antes = faces_em_metros(&modelo_do(&s, id));
    s.definir_ferramenta(Ferramenta::Escala);
    s.alternar_copia_livre();
    clicar_na_ferramenta(&mut s, id, v(-0.4, 0.0, 0.0));
    clicar_na_ferramenta(&mut s, id, v(0.0, 0.0, 0.0));
    digitar(&mut s, "2");
    s.enter_do_rodape();
    assert!(
        s.status().contains("Copiado com escala de 2."),
        "{}",
        s.status()
    );
    conferir_copia_de_p(&s, id, p, &antes, |q| q * 2.0 + v(0.4, 0.0, 0.0));
}

#[test]
fn m4_girar_90_e_escalar_2_sem_copia_mantem_p_com_as_pontas_contas_a_mao() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    let antes = modelo_do(&s, id);
    let de_p = faces_de(&antes, p);
    s.definir_ferramenta(Ferramenta::Girar);
    clicar_na_ferramenta(&mut s, id, v(0.0, 0.0, 0.0));
    s.alternar_trava_na_edicao(EixoMundo::Z);
    clicar_na_ferramenta(&mut s, id, v(0.6, 0.0, 0.0));
    digitar(&mut s, "90");
    s.enter_do_rodape();
    // Giro de 90 graus em torno de Z pela origem: (x, y, z) vira (-y, x, z).
    let gira = |q: DVec3| DVec3::new(-q.y, q.x, q.z);
    let girado = modelo_do(&s, id);
    conferir_movimento(&antes, &girado, &de_p, gira);
    s.definir_ferramenta(Ferramenta::Escala);
    clicar_na_ferramenta(&mut s, id, v(0.0, 0.0, 0.0));
    clicar_na_ferramenta(&mut s, id, v(0.6, 0.0, 0.0));
    digitar(&mut s, "2");
    s.enter_do_rodape();
    conferir_movimento(&girado, &modelo_do(&s, id), &de_p, |q| q * 2.0);
    assert_eq!(
        faces_de(&modelo_do(&s, id), p),
        de_p,
        "P continua um grupo com as mesmas faces"
    );
}

#[test]
fn m5_apagar_grupo_p_leva_as_pecas_com_a_oculta_e_desfazer_devolve() {
    let (m, p, _a, _c) = modelo_com_oculta_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    let antes = assinatura(&s, id);
    let de_p = faces_de(&modelo_do(&s, id), p);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(escolha(&s), BTreeSet::from([AlvoRef::Grupo(p)]));
    s.apagar_escolhidos_livres();
    let depois = modelo_do(&s, id);
    assert!(!depois.modelo().groups.contains_key(&p), "o pai de P saiu");
    let faces = faces_em_metros(&depois);
    for f in &de_p {
        assert!(!faces.contains_key(f), "face {f} de P saiu");
    }
    assert_eq!(faces.len(), antes.0.len() - de_p.len(), "a comum fica");
    assert!(s.mensagem().starts_with("Apagado: "), "{}", s.mensagem());
    assert!(s.desfazer().is_some(), "apagar é passo");
    assert_eq!(
        assinatura(&s, id),
        antes,
        "desfazer devolve o pai com as peças"
    );
}

#[test]
fn m6_peca_bloqueada_dentro_de_p_recusa_mover_copiar_apagar_e_desagrupar() {
    let frase = "Há uma peça bloqueada no grupo.";
    let (mut m, p, a, _c) = modelo_com_oculta_e_comum();
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("a").locked = true;
        Ok(())
    })
    .expect("bloqueia a");
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        mover_em_x(&mut s, id, "300");
        assert_eq!(s.mensagem(), frase, "mover");
        assert_eq!(assinatura(&s, id), antes, "mover recusado: modelo igual");
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_copia_livre();
        mover_em_x(&mut s, id, "1000");
        assert_eq!(s.mensagem(), frase, "copiar");
        assert_eq!(assinatura(&s, id), antes, "copiar recusado: modelo igual");
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.apagar_escolhidos_livres();
        assert_eq!(s.mensagem(), frase, "apagar");
        assert_eq!(assinatura(&s, id), antes, "apagar recusado: modelo igual");
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.desagrupar_escolhidos_livres();
        assert_eq!(s.mensagem(), frase, "desagrupar");
        assert_eq!(
            assinatura(&s, id),
            antes,
            "desagrupar recusado: modelo igual"
        );
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.definir_ferramenta(Ferramenta::Girar);
        clicar_na_ferramenta(&mut s, id, v(0.0, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::Z);
        clicar_na_ferramenta(&mut s, id, v(0.6, 0.0, 0.0));
        digitar(&mut s, "90");
        s.enter_do_rodape();
        assert_eq!(s.mensagem(), frase, "girar");
        assert_eq!(assinatura(&s, id), antes, "girar recusado: modelo igual");
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.definir_ferramenta(Ferramenta::Escala);
        clicar_na_ferramenta(&mut s, id, v(0.0, 0.0, 0.0));
        clicar_na_ferramenta(&mut s, id, v(0.6, 0.0, 0.0));
        digitar(&mut s, "2");
        s.enter_do_rodape();
        assert_eq!(s.mensagem(), frase, "escala");
        assert_eq!(assinatura(&s, id), antes, "escala recusada: modelo igual");
    }
}

#[test]
fn m6_p_bloqueado_recusa_com_a_frase_de_grupo_bloqueado_e_o_clique_escolhe_p() {
    let (mut m, p) = modelo_com_grupo_e_comum();
    m.operar(None, |x| {
        x.groups.get_mut(&p).expect("P").locked = true;
        Ok(())
    })
    .expect("bloqueia P");
    // A frase inteira que o programa dá para o grupo bloqueado: `MENSAGEM_GRUPO_BLOQUEADO` mais o aviso do modelo.
    let frase = "o grupo está bloqueado; o modelo continua como estava";
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        mover_em_x(&mut s, id, "300");
        assert_eq!(s.mensagem(), frase, "mover");
        assert_eq!(assinatura(&s, id), antes, "mover recusado: modelo igual");
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_copia_livre();
        mover_em_x(&mut s, id, "1000");
        assert_eq!(s.mensagem(), frase, "copiar");
        assert_eq!(assinatura(&s, id), antes, "copiar recusado: modelo igual");
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.apagar_escolhidos_livres();
        assert_eq!(s.mensagem(), frase, "apagar");
        assert_eq!(assinatura(&s, id), antes, "apagar recusado: modelo igual");
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.desagrupar_escolhidos_livres();
        // O Desagrupar tem erro próprio para o bloqueio, sem o complemento do modelo: a frase dele é a curta.
        assert_eq!(s.mensagem(), "o grupo está bloqueado", "desagrupar");
        assert_eq!(
            assinatura(&s, id),
            antes,
            "desagrupar recusado: modelo igual"
        );
    }
}

#[test]
fn m7_agrupar_com_p_e_uma_face_comum_faz_um_grupo_novo_com_tres_pecas() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    s.agrupar_escolhidos_livres();
    let esc = escolha(&s);
    let n = match esc.iter().next() {
        Some(AlvoRef::Grupo(n)) if esc.len() == 1 => *n,
        outro => panic!("a escolha devia ser {{Grupo(novo)}}: {outro:?}"),
    };
    let m2 = modelo_do(&s, id);
    assert!(!m2.modelo().groups.contains_key(&p), "A (P) some");
    assert!(
        faces_de(&m2, n).len() > faces_de(&m, p).len(),
        "o grupo novo leva a face comum"
    );
}

#[test]
fn m7_agrupar_so_com_p_recusa_ja_e_grupo_e_nada_muda() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    let antes = assinatura(&s, id);
    s.agrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "Já é um grupo.");
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "a escolha fica"
    );
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
}

#[test]
fn m7_desagrupar_p_mais_uma_face_comum_desfaz_p_e_esvazia_a_escolha() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    s.desagrupar_escolhidos_livres();
    assert!(
        !modelo_do(&s, id).modelo().groups.contains_key(&p),
        "P foi desfeito"
    );
    assert!(s.escolhidos_livres().is_empty(), "a escolha fica vazia");
}

#[test]
fn m8_juntar_com_grupo_na_escolha_recusa_e_nada_muda() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    let antes = assinatura(&s, id);
    let esc = escolha(&s);
    assert!(!s.juntar_livres(), "juntar recusa");
    assert_eq!(
        s.mensagem(),
        "As peças não se encostam todas. Encoste uma na outra por uma face e tente de novo."
    );
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
    assert_eq!(escolha(&s), esc, "a escolha igual");
}

// Contrato G3d, passo 1: o painel e o rodapé com o grupo fechado.

#[test]
fn p1_um_grupo_mostra_as_medidas_de_p_e_nao_pode_agrupar() {
    let (m, p) = modelo_com_grupo_e_comum();
    // P vai de x 0 a x 2,6 m, com 0,6 m de fundo e 0,6 m de altura (medidas escritas à mão).
    let (s, _id) = sessao_com_p_escolhido(&m, p);
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(painel.titulo, "Escolhido: 1 grupo");
    assert_eq!(
        painel.linhas,
        vec![
            ("Largura".to_owned(), "2600 mm".to_owned()),
            ("Profundidade".to_owned(), "600 mm".to_owned()),
            ("Altura".to_owned(), "600 mm".to_owned()),
        ]
    );
    let grupo = painel.grupo.expect("linha do grupo");
    assert_eq!(grupo.texto, "Grupo: 2 peças");
    assert!(!grupo.pode_escolher_todo);
    assert!(!painel.pode_agrupar);
    assert!(s.status().contains("Escolhido: 1 grupo"), "{}", s.status());
}

#[test]
fn p1_dois_grupos_so_contam_os_grupos_sem_medida_e_podem_agrupar() {
    let (m, p, q) = modelo_dois_grupos_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p), AlvoRef::Grupo(q)]),
        "P e Q escolhidos"
    );
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(painel.titulo, "Escolhido: 2 grupos");
    assert!(painel.linhas.is_empty(), "sem medida: {:?}", painel.linhas);
    let grupo = painel.grupo.expect("linha do grupo");
    assert_eq!(grupo.texto, "Na escolha: 2 grupos");
    assert!(painel.pode_agrupar);
    assert!(s.status().contains("Escolhido: 2 grupos"), "{}", s.status());
}

#[test]
fn p1_grupo_mais_face_mostra_a_contagem_antes_das_medidas() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    // A caixa comum do x 4 m é a face de cima do lado direito.
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(painel.titulo, "Escolhido: 1 grupo, 1 face");
    assert_eq!(painel.linhas[0], ("Grupos".to_owned(), "1".to_owned()));
    let grupo = painel.grupo.expect("linha do grupo");
    assert_eq!(grupo.texto, "Na escolha: 1 grupo");
    assert!(painel.pode_agrupar);
    assert!(
        s.status().contains("Escolhido: 1 grupo, 1 face"),
        "{}",
        s.status()
    );
}

#[test]
fn p1_nada_escolhido_nao_tem_grupo_nem_medida() {
    let (m, _p) = modelo_com_grupo_e_comum();
    let (s, _id) = sessao_com_chave(&m);
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(painel.titulo, "Nada escolhido");
    assert!(painel.linhas.is_empty());
    assert!(painel.grupo.is_none());
    assert!(!painel.pode_agrupar);
}

// Contrato G3d, passos 2 e 3 (testes P2 e P3): a caixa do grupo fechado e os destaques.

fn perto_pt(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6)
}

fn linhas_da_cor(linhas: &[vista3d::Linha3d], cor: [u8; 4]) -> usize {
    linhas.iter().filter(|l| l.cor == cor).count()
}

/// Os extremos, em mm no mundo, de todas as pontas das linhas.
fn extremos_mm(linhas: &[vista3d::Linha3d]) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for l in linhas {
        for p in [l.a, l.b] {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
    }
    (min, max)
}

/// Como `sessao_com`, com o objeto na obra girado `graus` em torno de z (a origem fica no lugar).
fn sessao_girada(m: &ModeloLivre, graus: f64) -> (Sessao, Id<ObjetoLivre>) {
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
                o.posicao = Transformacao::rotacao_z(graus);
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
    s.enquadrar_selecao();
    (s, id)
}

#[test]
fn p2_sem_a_chave_ou_sem_grupo_nao_ha_caixa() {
    let (m, _p) = modelo_com_grupo_e_comum();
    let (s, _id) = sessao_com(&m);
    assert!(s.linhas_dos_grupos().is_empty(), "sem a chave");
    let (s, _id) = sessao_com_chave(&m);
    assert!(s.linhas_dos_grupos().is_empty(), "com a chave, sem escolha");
}

#[test]
fn p2_grupo_escolhido_tem_as_doze_arestas_da_caixa_de_p_mais_1_mm() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (s, _id) = sessao_com_p_escolhido(&m, p);
    let linhas = s.linhas_dos_grupos();
    assert_eq!(linhas.len(), 12);
    assert_eq!(linhas_da_cor(&linhas, [30, 100, 255, 255]), 12);
    // P vai de 0 a 2600 mm em x e de 0 a 600 mm em y e z: com 1 mm para cada lado.
    let (min, max) = extremos_mm(&linhas);
    assert!(perto_pt(min, [-1.0, -1.0, -1.0]), "mínimo {min:?}");
    assert!(perto_pt(max, [2601.0, 601.0, 601.0]), "máximo {max:?}");
}

#[test]
fn p2_cursor_sobre_outro_grupo_soma_doze_linhas_mais_claras() {
    let (m, p, _q) = modelo_dois_grupos_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    let pos = pixel_do_ponto(&mut s, id, v(4.3, 0.3, 0.6));
    s.fita_mover(pos.0, pos.1);
    let linhas = s.linhas_dos_grupos();
    assert_eq!(linhas.len(), 24, "P escolhido e Q sob o cursor");
    assert_eq!(linhas_da_cor(&linhas, [30, 100, 255, 255]), 12);
    assert_eq!(linhas_da_cor(&linhas, [130, 170, 255, 255]), 12);
}

#[test]
fn p2_cursor_sobre_o_proprio_escolhido_nao_repete_a_caixa() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    let pos = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
    s.fita_mover(pos.0, pos.1);
    assert_eq!(s.linhas_dos_grupos().len(), 12);
}

#[test]
fn p3_grupo_escolhido_nao_se_pinta_nos_destaques() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, _id) = sessao_com_p_escolhido(&m, p);
    assert!(s.destaques_livres().is_empty(), "grupo não se pinta");
}

#[test]
fn p3_objeto_girado_30_graus_gira_a_caixa_com_ele() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_girada(&m, 30.0);
    s.definir_clique_em_grupo(true);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "P escolhido"
    );
    let linhas = s.linhas_dos_grupos();
    assert_eq!(linhas.len(), 12);
    // O canto (-1, -1, -1) mm do objeto, girado 30° em torno de z: x' = -cos + sen, y' = -sen - cos.
    let (c, sen) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let esperado = [-c + sen, -sen - c, -1.0];
    let achado = linhas
        .iter()
        .flat_map(|l| [l.a, l.b])
        .any(|pt| perto_pt(pt, esperado));
    assert!(achado, "o canto girado {esperado:?} não está nas linhas");
}

// Correção C1 (G3): o duplo com a chave usa a base da sequência normalizada. Um passo entre o clique simples e o
// duplo (agrupar, apagar) pode ter deixado na base faces que já são de P, ou um Grupo que já não existe.

#[test]
fn c1a_duplo_com_a_chave_nao_traz_face_que_agora_e_de_p() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    caixa_solta(&mut m, v(2.0, 0.0, 0.0));
    caixa_solta(&mut m, v(4.0, 0.0, 0.0));
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), ctrl());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    s.agrupar_escolhidos_livres();
    clicar_n(&mut s, id, v(4.3, 0.3, 0.6), ctrl(), 2);
    let depois = modelo_do(&s, id);
    let de_p: BTreeSet<u32> = depois
        .modelo()
        .groups
        .keys()
        .flat_map(|g| faces_de(&depois, *g))
        .collect();
    assert!(!de_p.is_empty(), "o agrupar fez P");
    assert!(
        escolha(&s)
            .iter()
            .all(|a| !matches!(a, AlvoRef::Face(f) if de_p.contains(f))),
        "a escolha não tem face de P: {:?}",
        escolha(&s)
    );
    assert!(
        matches!(
            escolha(&s).iter().collect::<Vec<_>>()[..],
            [AlvoRef::Grupo(_)]
        ),
        "a escolha é P: {:?}",
        escolha(&s)
    );
}

#[test]
fn c1b_duplo_com_a_chave_nao_traz_grupo_que_foi_apagado() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_p_escolhido(&m, p);
    clicar(&mut s, id, v(4.3, 0.3, 0.6), shift());
    clicar(&mut s, id, v(4.3, 0.3, 0.6), shift());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "só P antes de apagar"
    );
    s.apagar_escolhidos_livres();
    clicar_n(&mut s, id, v(4.3, 0.3, 0.6), shift(), 2);
    assert!(
        !escolha(&s).contains(&AlvoRef::Grupo(p)),
        "o Grupo apagado não volta: {:?}",
        escolha(&s)
    );
}

// Correção C4 (G3): a prévia do Mover de P tem as arestas das duas peças, não só de uma.
#[test]
fn c4_previa_do_mover_de_p_tem_as_arestas_das_duas_pecas() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    let canto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.6));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(canto.0, canto.1);
    assert_eq!(s.pegos_para_mover(), BTreeSet::from([AlvoRef::Grupo(p)]));
    s.clicar_em(0, canto.0, canto.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a partida não foi marcada");
    let destino = pixel_do_ponto(&mut s, id, v(0.5, 0.0, 0.6));
    s.fita_mover(destino.0, destino.1);
    assert_eq!(
        s.previa_do_desenho_livre().len(),
        24,
        "a prévia tem as 12 arestas de cada caixa de P"
    );
    // A cópia tem conta própria para a prévia: também leva as duas peças.
    s.alternar_copia_livre();
    s.fita_mover(destino.0, destino.1);
    assert_eq!(
        s.previa_do_desenho_livre().len(),
        24,
        "a prévia da cópia tem as 12 arestas de cada caixa de P"
    );
}

/// Desfazer volta ao `antes`, refazer dá de novo o `depois`, e a escolha só tem alvo que existe no modelo.
fn conferir_desfazer_refazer(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    antes: &(BTreeMap<u32, Vec<DVec3>>, usize),
    depois: &(BTreeMap<u32, Vec<DVec3>>, usize),
) {
    assert!(s.desfazer().is_some(), "desfazer existe");
    assert_eq!(assinatura(s, id), *antes, "desfazer volta ao de antes");
    conferir_escolha_existe(s, id);
    assert!(s.refazer().is_some(), "refazer existe");
    assert_eq!(assinatura(s, id), *depois, "refazer dá de novo o de depois");
    conferir_escolha_existe(s, id);
}

/// Todo alvo da escolha existe no modelo.
fn conferir_escolha_existe(s: &Sessao, id: Id<ObjetoLivre>) {
    let alvos = AlvosLivres::de_modelo(&modelo_do(s, id));
    for a in escolha(s) {
        assert!(alvos.contem(a), "a escolha tem alvo que não existe: {a:?}");
    }
}

#[test]
fn m9_desfazer_e_refazer_de_mover_copiar_e_apagar_de_p_voltam_ao_mesmo_modelo() {
    let (m, p) = modelo_com_grupo_e_comum();
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        mover_em_x(&mut s, id, "300");
        let depois = assinatura(&s, id);
        assert_ne!(antes, depois, "o mover mudou o modelo");
        conferir_desfazer_refazer(&mut s, id, &antes, &depois);
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_copia_livre();
        mover_em_x(&mut s, id, "1000");
        let depois = assinatura(&s, id);
        assert_ne!(antes, depois, "a cópia mudou o modelo");
        conferir_desfazer_refazer(&mut s, id, &antes, &depois);
    }
    {
        let (mut s, id) = sessao_com_p_escolhido(&m, p);
        let antes = assinatura(&s, id);
        s.apagar_escolhidos_livres();
        let depois = assinatura(&s, id);
        assert_ne!(antes, depois, "o apagar mudou o modelo");
        conferir_desfazer_refazer(&mut s, id, &antes, &depois);
    }
}
