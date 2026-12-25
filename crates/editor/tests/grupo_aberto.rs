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
