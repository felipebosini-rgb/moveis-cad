//! Grupo aberto na sessão (contrato G4a): duplo clique abre o grupo do usuário, Esc e clique fora fecham. Caixas de
//! 600 mm inventadas, câmera fixa, como em `grupo_fechado.rs`, de onde copiamos os auxiliares. A geometria é em metros;
//! a tela, em mm.

use std::collections::BTreeSet;

use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{AlvoRef, DVec3, ModeloLivre, desenho, para_geometria, puxar};
use vista3d::ReferenciaObjeto;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Uma caixa de 600 mm no ponto `o`, solta na raiz (o mesmo jeito de `caixa_solta` em `grupo_fechado.rs`).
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

/// Sessão com o modelo `m` em edição (como em `grupo_fechado.rs`).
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

/// Clica no ponto `p` com a ferramenta de selecionar, com `contagem` cliques seguidos (o que a tela faz).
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
fn passo1_sem_a_chave_abrir_nao_muda_nada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    let antes = escolha(&s);
    s.abrir_grupo(p);
    assert_eq!(s.grupo_em_edicao(), None, "sem a chave, o grupo não abre");
    assert_eq!(escolha(&s), antes, "a escolha fica como estava");
}

#[test]
fn passo1_abrir_e_fechar_com_a_chave() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, _id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    assert_eq!(s.grupo_em_edicao(), Some(p));
    assert!(escolha(&s).is_empty(), "abrir zera a escolha");
    s.fechar_grupo();
    assert_eq!(s.grupo_em_edicao(), None);
    assert_eq!(escolha(&s), BTreeSet::from([AlvoRef::Grupo(p)]));
    s.fechar_grupo();
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "fechar sem grupo aberto não faz nada"
    );
}

#[test]
fn passo1_abrir_grupo_escolhido_so_abre_um_grupo_escolhido() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(escolha(&s), BTreeSet::from([AlvoRef::Grupo(p)]));
    s.abrir_grupo_escolhido();
    assert_eq!(s.grupo_em_edicao(), Some(p));
}

#[test]
fn passo1_desligar_a_chave_fecha_o_grupo_e_tira_o_grupo_da_escolha() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, _id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    s.definir_clique_em_grupo(false);
    assert_eq!(s.grupo_em_edicao(), None);
    assert!(escolha(&s).is_empty());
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

#[test]
fn passo2_duplo_clique_no_grupo_fechado_abre_o_grupo() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    clicar_n(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default(), 1);
    clicar_n(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default(), 2);
    assert_eq!(s.grupo_em_edicao(), Some(p));
    assert!(escolha(&s).is_empty(), "abrir zera a escolha");
}

#[test]
fn passo2_duplo_com_ctrl_nao_abre() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    clicar_n(&mut s, id, v(0.3, 0.3, 0.6), ctrl(), 1);
    clicar_n(&mut s, id, v(0.3, 0.3, 0.6), ctrl(), 2);
    assert_eq!(s.grupo_em_edicao(), None);
    assert_eq!(escolha(&s), BTreeSet::from([AlvoRef::Grupo(p)]));
}

#[test]
fn passo2_triplo_abre_e_escolhe_a_peca_ligada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    for c in 1..=3 {
        clicar_n(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default(), c);
    }
    assert_eq!(s.grupo_em_edicao(), Some(p));
    let e = escolha(&s);
    assert!(
        e.iter().any(|a| matches!(a, AlvoRef::Face(_))),
        "o triplo escolhe faces de P: {e:?}"
    );
    assert!(
        e.iter()
            .all(|a| matches!(a, AlvoRef::Face(_) | AlvoRef::Aresta(_))),
        "nada de Grupo com o grupo aberto: {e:?}"
    );
}

#[test]
fn passo2_clique_no_vazio_com_grupo_aberto_fecha_e_esvazia_a_escolha() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.clicar_na_edicao_livre((2.0, 2.0), Modificadores::default(), 1);
    assert_eq!(s.grupo_em_edicao(), None);
    assert!(escolha(&s).is_empty());
    let _ = id;
}

#[test]
fn passo2_clique_em_outro_grupo_fecha_o_aberto_e_o_segundo_abre_o_outro() {
    let (m, p, q) = modelo_dois_grupos_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar_n(&mut s, id, v(4.3, 0.3, 0.6), Modificadores::default(), 1);
    assert_eq!(s.grupo_em_edicao(), None);
    assert_eq!(escolha(&s), BTreeSet::from([AlvoRef::Grupo(q)]));
    clicar_n(&mut s, id, v(4.3, 0.3, 0.6), Modificadores::default(), 2);
    assert_eq!(s.grupo_em_edicao(), Some(q));
}

#[test]
fn passo2_clique_em_face_comum_com_grupo_aberto_fecha_e_escolhe_a_face() {
    let (m, p, _q) = modelo_dois_grupos_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar_n(&mut s, id, v(8.3, 0.3, 0.6), Modificadores::default(), 1);
    assert_eq!(s.grupo_em_edicao(), None);
    let e = escolha(&s);
    assert!(
        !e.is_empty() && e.iter().all(|a| matches!(a, AlvoRef::Face(_))),
        "a face comum sai como face: {e:?}"
    );
}

#[test]
fn passo2_shift_em_outro_grupo_ou_no_vazio_nao_muda_nada() {
    let (m, p, _q) = modelo_dois_grupos_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = escolha(&s);
    clicar_n(&mut s, id, v(4.3, 0.3, 0.6), shift(), 1);
    assert_eq!(
        s.grupo_em_edicao(),
        Some(p),
        "Shift em outro grupo não fecha"
    );
    assert_eq!(escolha(&s), antes);
    s.clicar_na_edicao_livre((2.0, 2.0), shift(), 1);
    assert_eq!(s.grupo_em_edicao(), Some(p), "Shift no vazio não fecha");
    assert_eq!(escolha(&s), antes);
}

#[test]
fn a6_esc_com_face_dentro_limpa_fecha_limpa_e_sai() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    s.definir_ferramenta(Ferramenta::Selecionar);
    clicar_n(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default(), 1);
    assert!(!escolha(&s).is_empty(), "uma face de P escolhida");
    s.esc_na_edicao_livre();
    assert!(escolha(&s).is_empty(), "1º Esc: limpa a escolha");
    assert_eq!(s.grupo_em_edicao(), Some(p), "1º Esc: P segue aberto");
    s.esc_na_edicao_livre();
    assert_eq!(s.grupo_em_edicao(), None, "2º Esc: fecha");
    assert_eq!(escolha(&s), BTreeSet::from([AlvoRef::Grupo(p)]));
    s.esc_na_edicao_livre();
    assert!(escolha(&s).is_empty(), "3º Esc: limpa a escolha");
    assert!(s.editando_livre().is_some(), "3º Esc: ainda no modo");
    s.esc_na_edicao_livre();
    assert!(s.editando_livre().is_none(), "4º Esc: sai do modo");
}

#[test]
fn a8_mover_sem_escolha_com_o_cursor_fora_do_grupo_aberto_so_avisa() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    s.definir_ferramenta(Ferramenta::Mover);
    let (x, y) = pixel_do_ponto(&mut s, id, v(4.3, 0.3, 0.6));
    s.fita_mover(x, y);
    s.clicar_em(0, x, y, Modificadores::default());
    assert_eq!(s.grupo_em_edicao(), Some(p), "segue aberto");
    assert_eq!(
        s.mensagem(),
        "Isso está fora do grupo aberto. Para sair dele, feche o grupo."
    );
}

#[test]
fn a10_agrupar_e_desagrupar_com_grupo_aberto_avisam_e_nada_muda() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar_n(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default(), 1);
    let antes = escolha(&s);
    s.agrupar_escolhidos_livres();
    assert_eq!(
        s.mensagem(),
        "Feche o grupo para agrupar. Não há grupo dentro de grupo."
    );
    assert_eq!(escolha(&s), antes);
    assert_eq!(s.grupo_em_edicao(), Some(p));
    assert!(s.desfazer().is_none(), "agrupar recusado não grava passo");
    s.desagrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "Feche o grupo para desagrupar.");
    assert_eq!(escolha(&s), antes);
    assert!(
        s.desfazer().is_none(),
        "desagrupar recusado não grava passo"
    );
}
