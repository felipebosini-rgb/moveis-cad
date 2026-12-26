//! Grupo nas ferramentas de Puxar, Contorno e borracha (contrato G5b): com a chave ligada, o grupo fechado e o aberto
//! deixam ou recusam o que é de cada um, com a frase da regra. Caixas de 600 mm inventadas, câmera fixa, como em
//! `grupo_desenho.rs`, de onde copiamos os auxiliares. A geometria é em metros; a tela, em mm.

use std::collections::{BTreeMap, BTreeSet};

use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::casos::componente_no_grupo;
use modelo_livre::guias::criar_linha_guia;
use modelo_livre::{
    AlvoRef, AlvosLivres, DVec3, ModeloLivre, de_geometria, desenho, para_geometria, puxar,
};
use vista3d::ReferenciaObjeto;

const FRASE_FECHADO: &str = "Grupo fechado: com Selecionar, duplo clique abre o grupo.";
const FRASE_FORA: &str = "Isso está fora do grupo aberto. Para sair dele, feche o grupo.";
const FRASE_APAGA: &str =
    "Grupo fechado: com Selecionar, duplo clique abre o grupo. Delete apaga o grupo inteiro.";

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Uma caixa de 600 mm no ponto `o`, solta na raiz, sem grupo.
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

/// Uma caixa de 600 mm dentro de um grupo do usuário de uma peça só. Devolve o id desse grupo.
fn grupo_de_caixa(m: &mut ModeloLivre, o: DVec3) -> u32 {
    let p = peca(m, o);
    agrupar_em(m, &[p])
}

/// Cena: P (grupo do usuário) com as peças A (x 0) e C (x 2 m); B, caixa comum sem grupo, em x 0,6 m, encostada em
/// A (criada antes de A se `b_primeiro`, para os ids invertirem); Q, grupo do usuário, em x 3 m. Devolve modelo, P e Q.
fn cena(b_primeiro: bool) -> (ModeloLivre, u32, u32) {
    let mut m = ModeloLivre::novo();
    if b_primeiro {
        peca(&mut m, v(0.6, 0.0, 0.0));
    }
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    if !b_primeiro {
        peca(&mut m, v(0.6, 0.0, 0.0));
    }
    let q = grupo_de_caixa(&mut m, v(3.0, 0.0, 0.0));
    (m, p, q)
}

/// Sessão com o modelo `m` em edição (como em `grupo_desenho.rs`).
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

/// Os pontos (id e posição) dos vértices dos contornos das faces de `p`.
fn pontos_de_p(m: &ModeloLivre, p: u32) -> BTreeMap<u32, DVec3> {
    let md = m.modelo();
    faces_de(m, p)
        .into_iter()
        .flat_map(|f| md.faces[&f].outer.iter().copied())
        .map(|i| (i, md.vertices[&i].p))
        .collect()
}

/// O volume da caixa envolvente dos pontos de `p`, em metros cúbicos (as peças de P são caixas).
fn volume_de_p(m: &ModeloLivre, p: u32) -> f64 {
    let pontos: Vec<DVec3> = pontos_de_p(m, p).into_values().collect();
    let min = pontos.iter().fold(DVec3::splat(f64::MAX), |a, b| a.min(*b));
    let max = pontos.iter().fold(DVec3::splat(f64::MIN), |a, b| a.max(*b));
    let d = max - min;
    d.x * d.y * d.z
}

/// Os grupos de cima (`None` se comum) das arestas que vão de `x` a `y`, em qualquer ordem: uma entrada por aresta.
fn arestas_entre(m: &ModeloLivre, x: DVec3, y: DVec3) -> Vec<Option<u32>> {
    let alvos = AlvosLivres::de_modelo(m);
    let mut grupos: Vec<Option<u32>> = alvos
        .arestas_escolheveis()
        .filter(|e| {
            (e.a.distance(x) < 1e-9 && e.b.distance(y) < 1e-9)
                || (e.a.distance(y) < 1e-9 && e.b.distance(x) < 1e-9)
        })
        .map(|e| alvos.grupo_de_cima(AlvoRef::Aresta(e.id)))
        .collect();
    grupos.sort();
    grupos
}

/// Algum ponto de `pontos` está na altura `z` (m).
fn ha_ponto_em_z(pontos: &BTreeMap<u32, DVec3>, z: f64) -> bool {
    pontos.values().any(|q| (q.z - z).abs() < 1e-9)
}

/// Quantas linhas-guia o objeto `id` tem agora.
fn quantas_guias(s: &Sessao, id: Id<ObjetoLivre>) -> usize {
    modelo_livre::guias::guias(modelo_do(s, id).modelo()).len()
}

/// Retângulo de 0,30 m sobre a face de cima de A (z 0,6), aberto pelo primeiro e o segundo canto.
fn retangulo_no_topo_de_a(s: &mut Sessao, id: Id<ObjetoLivre>) {
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_no(s, id, v(0.15, 0.15, 0.6));
    mover_para(s, id, v(0.45, 0.45, 0.6));
    clicar_no(s, id, v(0.45, 0.45, 0.6));
}

/// Puxa a face de cima de A 100 mm, por número.
fn puxar_topo_de_a_100(s: &mut Sessao, id: Id<ObjetoLivre>) {
    s.definir_ferramenta(Ferramenta::Puxar);
    clicar_no(s, id, v(0.55, 0.55, 0.6));
    digitar(s, "100");
    s.enter_de_desenho();
}

/// Contorno de 50 mm na face de cima de A, por número.
fn contorno_50_no_topo_de_a(s: &mut Sessao, id: Id<ObjetoLivre>) {
    s.definir_ferramenta(Ferramenta::Offset);
    clicar_no(s, id, v(0.55, 0.55, 0.6));
    digitar(s, "50");
    s.enter_de_desenho();
}

#[test]
fn f1_puxar_e_contorno_recusam_a_face_de_p_fechado_com_a_frase_a() {
    let (mut m, p, _) = cena(false);
    // Uma face solta no chão, fora de qualquer grupo (com P aberto ela também é recusada).
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            v(0.0, 1.0, 0.0),
            v(0.3, 1.0, 0.0),
            v(0.3, 1.3, 0.0),
            v(0.0, 1.3, 0.0),
        ],
        None,
    )
    .unwrap();
    let (mut s, id) = sessao_com_chave(&m);
    let antes = modelo_do(&s, id);
    for (nome, ferramenta) in [
        ("Puxar", Ferramenta::Puxar),
        ("Contorno", Ferramenta::Offset),
    ] {
        let versao = s.versao_do_projeto();
        s.definir_ferramenta(ferramenta);
        clicar_no(&mut s, id, v(0.3, 0.3, 0.6));
        assert_eq!(s.mensagem(), FRASE_FECHADO, "{nome}: a frase de P fechado");
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: sem passo");
        // O programa manda o movimento do cursor logo depois do clique: a frase tem de ficar no rodapé.
        mover_para(&mut s, id, v(0.31, 0.3, 0.6));
        assert!(
            s.status().contains(FRASE_FECHADO),
            "{nome}: o cursor apagou a frase: {}",
            s.status()
        );
    }
    let depois = modelo_do(&s, id);
    assert_eq!(
        faces_em_metros(&depois),
        faces_em_metros(&antes),
        "o modelo igual"
    );
    assert_eq!(pontos_de_p(&depois, p), pontos_de_p(&antes, p), "P igual");

    // Com P aberto: a face comum (B), a solta e a de Q (outro grupo) são recusadas com a frase B.
    s.abrir_grupo(p);
    for ponto in [v(0.9, 0.3, 0.6), v(0.15, 1.15, 0.0), v(3.3, 0.3, 0.6)] {
        for (nome, ferramenta) in [
            ("Puxar", Ferramenta::Puxar),
            ("Contorno", Ferramenta::Offset),
        ] {
            let versao = s.versao_do_projeto();
            s.definir_ferramenta(ferramenta);
            clicar_no(&mut s, id, ponto);
            assert_eq!(
                s.mensagem(),
                FRASE_FORA,
                "{nome} em {ponto:?}: a frase do grupo aberto"
            );
            assert_eq!(
                s.versao_do_projeto(),
                versao,
                "{nome} em {ponto:?}: sem passo"
            );
        }
    }
    let depois = modelo_do(&s, id);
    assert_eq!(
        faces_em_metros(&depois),
        faces_em_metros(&antes),
        "o modelo igual com P aberto"
    );
}

#[test]
fn f2_com_p_aberto_puxar_e_contorno_gravam_como_numa_caixa_comum() {
    let (m, p, _) = cena(false);
    // Controle: a mesma cena com a chave desligada, que é o de sempre.
    let (mut c, id_c) = sessao_com(&m);
    puxar_topo_de_a_100(&mut c, id_c);
    let controle = modelo_do(&c, id_c);

    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    puxar_topo_de_a_100(&mut s, id);
    let depois = modelo_do(&s, id);
    assert!(!s.mensagem().contains("fora do grupo") && !s.mensagem().contains("Grupo fechado"));
    assert_eq!(
        depois.modelo().faces.len(),
        controle.modelo().faces.len(),
        "as faces"
    );
    assert_eq!(
        faces_em_metros(&depois),
        faces_em_metros(&controle),
        "a geometria do Puxar"
    );
    assert_eq!(
        volume_de_p(&depois, p),
        volume_de_p(&controle, p),
        "o volume de P"
    );
    assert!(
        ha_ponto_em_z(&pontos_de_p(&depois, p), 0.7),
        "o Puxar mexeu em P"
    );
    assert!(volume_de_p(&depois, p) > 0.0);

    // O Contorno de 50 mm, do mesmo jeito.
    let (mut c2, id_c2) = sessao_com(&m);
    contorno_50_no_topo_de_a(&mut c2, id_c2);
    let (mut s2, id2) = sessao_com_chave(&m);
    s2.abrir_grupo(p);
    contorno_50_no_topo_de_a(&mut s2, id2);
    let (depois2, controle2) = (modelo_do(&s2, id2), modelo_do(&c2, id_c2));
    assert_eq!(
        depois2.modelo().faces.len(),
        controle2.modelo().faces.len(),
        "as faces do Contorno"
    );
    assert_eq!(
        faces_em_metros(&depois2),
        faces_em_metros(&controle2),
        "a geometria do Contorno"
    );
}

#[test]
fn f3_retangulo_solto_sobre_p_fechado_e_pego_pelo_puxar_com_nenhum_aberto() {
    let (m, p, _) = cena(false);
    for x in [0.2, 0.3, 0.4] {
        for y in [0.2, 0.3, 0.4] {
            let (mut s, id) = sessao_com_chave(&m);
            let antes = modelo_do(&s, id);
            retangulo_no_topo_de_a(&mut s, id);
            assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
            let com_retangulo = modelo_do(&s, id);
            assert_eq!(
                faces_de(&com_retangulo, p),
                faces_de(&antes, p),
                "P igual antes do Puxar"
            );

            s.definir_ferramenta(Ferramenta::Puxar);
            clicar_no(&mut s, id, v(x, y, 0.6));
            digitar(&mut s, "100");
            s.enter_de_desenho();

            let depois = modelo_do(&s, id);
            assert_eq!(
                pontos_de_p(&depois, p),
                pontos_de_p(&antes, p),
                "P idêntico em ({x}, {y})"
            );
            assert_eq!(
                faces_de(&depois, p),
                faces_de(&antes, p),
                "as faces de P em ({x}, {y})"
            );
            assert!(
                !ha_ponto_em_z(&pontos_de_p(&depois, p), 0.7),
                "P não tem ponto a 0,7 m em ({x}, {y})"
            );
            let alto = |m: &ModeloLivre| {
                m.modelo()
                    .vertices
                    .values()
                    .filter(|q| (q.p.z - 0.7).abs() < 1e-9)
                    .count()
            };
            assert_eq!(alto(&com_retangulo), 0, "antes do Puxar, nada a 0,7 m");
            assert!(alto(&depois) >= 4, "o retângulo subiu 100 mm em ({x}, {y})");
        }
    }
}

#[test]
fn f4_duas_pecas_de_p_aberto_a_200_mm_puxar_uma_contra_a_outra_funciona() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(0.8, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = modelo_do(&s, id);
    let faces_antes = faces_de(&antes, p);

    // A face da direita de A (x 0,6 m) puxada 100 mm, contra C (x 0,8 m).
    s.definir_ferramenta(Ferramenta::Puxar);
    // Perto da frente (y 0,05): mais atrás, C tapa a face para quem olha da câmera do teste.
    clicar_no(&mut s, id, v(0.6, 0.05, 0.3));
    digitar(&mut s, "100");
    s.enter_de_desenho();

    let depois = modelo_do(&s, id);
    assert!(!s.mensagem().contains("Grupo fechado") && !s.mensagem().contains("fora do grupo"));
    let xs: Vec<f64> = pontos_de_p(&depois, p).values().map(|q| q.x).collect();
    assert!(
        xs.iter().any(|x| (x - 0.7).abs() < 1e-9),
        "a face de A foi a 0,7 m: xs {xs:?} (msg {:?})",
        s.mensagem()
    );
    assert!(
        faces_antes.is_subset(&faces_de(&depois, p)),
        "as faces de P seguem de P"
    );
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
}

#[test]
fn f5_destaque_do_puxar_nao_acende_em_grupo_fechado_e_acende_na_face_comum() {
    let (m, _, _) = cena(false);
    let (mut s, id) = sessao_com_chave(&m);
    s.definir_ferramenta(Ferramenta::Puxar);
    mover_para(&mut s, id, v(0.3, 0.3, 0.6));
    assert!(
        s.destaques_livres().is_empty(),
        "a face de P fechado não acende"
    );
    mover_para(&mut s, id, v(0.9, 0.3, 0.6));
    assert!(!s.destaques_livres().is_empty(), "a face comum acende");
}

#[test]
fn f6_borracha_sobre_p_fechado_recusa_com_a_frase_de_delete_e_na_aresta_comum_apaga_so_a_de_b() {
    for b_primeiro in [false, true] {
        // Arrasto por cima da aresta do topo de A (de P fechado): nada marcado.
        let (m, _, _) = cena(b_primeiro);
        let (mut s, id) = sessao_com_chave(&m);
        let antes = modelo_do(&s, id);
        let versao = s.versao_do_projeto();
        s.definir_ferramenta(Ferramenta::Borracha);
        let de = pixel_do_ponto(&mut s, id, v(0.1, 0.0, 0.6));
        let ate = pixel_do_ponto(&mut s, id, v(0.5, 0.0, 0.6));
        s.borracha_apertar(de);
        s.borracha_arrastar(de, ate);
        s.borracha_soltar();
        assert_eq!(
            s.mensagem(),
            FRASE_APAGA,
            "ordem {b_primeiro}: a frase de Delete"
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao,
            "ordem {b_primeiro}: sem passo"
        );
        assert_eq!(
            faces_em_metros(&modelo_do(&s, id)),
            faces_em_metros(&antes),
            "ordem {b_primeiro}: igual"
        );

        // Na aresta comum de A (de P) e B (comum): com P fechado, só a de B sai.
        let (m, p2, _) = cena(b_primeiro);
        let (mut s, id) = sessao_com_chave(&m);
        let (x, y) = (v(0.6, 0.0, 0.0), v(0.6, 0.0, 0.6));
        let antes = arestas_entre(&modelo_do(&s, id), x, y);
        assert_eq!(antes.len(), 2, "ordem {b_primeiro}: duas arestas no lugar");
        let at = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.3));
        s.definir_ferramenta(Ferramenta::Borracha);
        s.borracha_apertar(at);
        s.borracha_soltar();
        assert_eq!(
            arestas_entre(&modelo_do(&s, id), x, y),
            vec![Some(p2)],
            "ordem {b_primeiro}: só a de B saiu"
        );

        // Com P aberto, na mesma aresta: só a de A sai.
        let (mut s, id) = sessao_com_chave(&m);
        s.abrir_grupo(p2);
        let at = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.3));
        s.definir_ferramenta(Ferramenta::Borracha);
        s.borracha_apertar(at);
        s.borracha_soltar();
        assert_eq!(
            arestas_entre(&modelo_do(&s, id), x, y),
            vec![None],
            "ordem {b_primeiro}: com P aberto só a de A saiu"
        );

        // Com P aberto, sobre a aresta comum longe (a direita de B): a frase do grupo aberto, sem passo.
        let (mut s, id) = sessao_com_chave(&m);
        s.abrir_grupo(p2);
        let versao = s.versao_do_projeto();
        let at = pixel_do_ponto(&mut s, id, v(1.2, 0.0, 0.3));
        s.definir_ferramenta(Ferramenta::Borracha);
        s.borracha_apertar(at);
        s.borracha_soltar();
        assert_eq!(s.mensagem(), FRASE_FORA, "ordem {b_primeiro}: frase B");
        assert_eq!(
            s.versao_do_projeto(),
            versao,
            "ordem {b_primeiro}: sem passo"
        );
    }
}

#[test]
fn f7_linha_guia_sobre_a_aresta_de_p_fechado_a_borracha_apaga_a_guia() {
    let (mut m, _, _) = cena(false);
    criar_linha_guia(&mut m, v(0.0, 0.0, 0.6), v(1.0, 0.0, 0.0)).expect("guia");
    let (mut s, id) = sessao_com_chave(&m);
    let antes = modelo_do(&s, id);
    let guias = quantas_guias(&s, id);
    assert_eq!(guias, 1, "a guia está no objeto");

    s.definir_ferramenta(Ferramenta::Borracha);
    let de = pixel_do_ponto(&mut s, id, v(0.2, 0.0, 0.6));
    let ate = pixel_do_ponto(&mut s, id, v(0.4, 0.0, 0.6));
    s.borracha_apertar(de);
    s.borracha_arrastar(de, ate);
    s.borracha_soltar();
    assert_eq!(quantas_guias(&s, id), guias - 1, "a guia sai");
    assert_eq!(
        faces_em_metros(&modelo_do(&s, id)),
        faces_em_metros(&antes),
        "P igual"
    );
}

#[test]
fn f8_com_a_chave_desligada_o_puxar_pega_a_face_de_p_e_a_borracha_apaga_a_aresta() {
    let (m, p, _) = cena(false);
    let (mut s, id) = sessao_com(&m);
    assert!(!ha_ponto_em_z(&pontos_de_p(&modelo_do(&s, id), p), 0.7));
    puxar_topo_de_a_100(&mut s, id);
    let depois = modelo_do(&s, id);
    assert!(
        ha_ponto_em_z(&pontos_de_p(&depois, p), 0.7),
        "o Puxar pega a face de P, como hoje (msg {:?})",
        s.mensagem()
    );

    let (mut s2, id2) = sessao_com(&m);
    let (x, y) = (v(0.6, 0.0, 0.0), v(0.6, 0.0, 0.6));
    let antes2 = arestas_entre(&modelo_do(&s2, id2), x, y).len();
    let versao = s2.versao_do_projeto();
    let at = pixel_do_ponto(&mut s2, id2, v(0.6, 0.0, 0.3));
    s2.definir_ferramenta(Ferramenta::Borracha);
    s2.borracha_apertar(at);
    s2.borracha_soltar();
    assert!(s2.versao_do_projeto() > versao, "um passo gravado");
    assert_eq!(
        arestas_entre(&modelo_do(&s2, id2), x, y).len(),
        antes2 - 1,
        "a borracha apaga uma aresta, como hoje"
    );
}

/// P (grupo do usuário) com a peça A em (0; 0; 0) e um componente (instância de caixa de 0,6 m) em (2,0; 0; 0).
fn cena_com_componente() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a]);
    componente_no_grupo(&mut m, p, v(2.0, 0.0, 0.0));
    (m, p)
}

#[test]
fn f9_face_solta_sobre_componente_de_p_fechado_se_puxa_e_o_componente_nao() {
    let (mut m, p) = cena_com_componente();
    // Retângulo solto no topo do componente (z 0,6 m), de (2,1; 0,1) a (2,5; 0,5).
    let topo = desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            v(2.1, 0.1, 0.6),
            v(2.5, 0.1, 0.6),
            v(2.5, 0.5, 0.6),
            v(2.1, 0.5, 0.6),
        ],
        None,
    )
    .unwrap()
    .faces[0];
    assert_eq!(
        AlvosLivres::de_modelo(&m).grupo_de_cima(AlvoRef::Face(topo)),
        None,
        "o retângulo solto fica sem grupo"
    );
    let grade_x = [2.14, 2.22, 2.30, 2.38, 2.46];
    let grade_y = [0.14, 0.22, 0.30, 0.38, 0.46];
    let alto = |m: &ModeloLivre| {
        m.modelo()
            .vertices
            .values()
            .filter(|q| (q.p.z - 0.7).abs() < 1e-9)
            .count()
    };

    // P fechado: em cada ponto do retângulo, a face pega é a dele, que sobe 100 mm.
    for x in grade_x {
        for y in grade_y {
            let (mut s, id) = sessao_com_chave(&m);
            let antes = modelo_do(&s, id);
            s.definir_ferramenta(Ferramenta::Puxar);
            clicar_no(&mut s, id, v(x, y, 0.6));
            digitar(&mut s, "100");
            s.enter_de_desenho();
            let depois = modelo_do(&s, id);
            assert_eq!(
                pontos_de_p(&depois, p),
                pontos_de_p(&antes, p),
                "P idêntico em ({x}, {y})"
            );
            assert!(alto(&depois) >= 4, "o retângulo subiu 100 mm em ({x}, {y})");
        }
    }

    // P fechado, fora do retângulo, sobre o topo do componente: a instância não se puxa; a frase é a de P fechado.
    let (mut s, id) = sessao_com_chave(&m);
    let antes = modelo_do(&s, id);
    let versao = s.versao_do_projeto();
    s.definir_ferramenta(Ferramenta::Puxar);
    clicar_no(&mut s, id, v(2.05, 0.05, 0.6));
    assert_eq!(s.mensagem(), FRASE_FECHADO, "o componente de P fechado");
    assert_eq!(s.versao_do_projeto(), versao, "sem passo");
    assert_eq!(
        faces_em_metros(&modelo_do(&s, id)),
        faces_em_metros(&antes),
        "o modelo igual"
    );

    // P aberto: no empate vale o que é de P, o componente, que não se puxa; o retângulo de fora fica como está.
    for x in grade_x {
        for y in grade_y {
            let (mut s, id) = sessao_com_chave(&m);
            s.abrir_grupo(p);
            let versao = s.versao_do_projeto();
            s.definir_ferramenta(Ferramenta::Puxar);
            clicar_no(&mut s, id, v(x, y, 0.6));
            assert_eq!(
                s.mensagem(),
                "Clique numa face deste modelo para puxar.",
                "no empate vale o componente em ({x}, {y})"
            );
            assert_eq!(s.versao_do_projeto(), versao, "sem passo em ({x}, {y})");
        }
    }
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let versao = s.versao_do_projeto();
    s.definir_ferramenta(Ferramenta::Puxar);
    clicar_no(&mut s, id, v(2.05, 0.05, 0.6));
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "o componente com P aberto: sem passo"
    );
}

#[test]
fn f10_a_frase_de_recusa_da_borracha_sai_no_aperto_seguinte() {
    let (m, p, _) = cena(false);
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    // Aresta comum longe de P aberto: a frase de recusa do grupo aberto.
    let longe = pixel_do_ponto(&mut s, id, v(1.2, 0.0, 0.3));
    s.definir_ferramenta(Ferramenta::Borracha);
    s.borracha_apertar(longe);
    s.borracha_soltar();
    assert_eq!(s.mensagem(), FRASE_FORA, "a frase de recusa");

    // Um aperto sem aresta nenhuma: a frase velha não pode sobrar sobre ele.
    let vazio = pixel_do_ponto(&mut s, id, v(1.5, 1.5, 0.0));
    s.borracha_apertar(vazio);
    s.borracha_soltar();
    assert_ne!(
        s.mensagem(),
        FRASE_FORA,
        "a frase velha saiu no aperto novo"
    );
}
