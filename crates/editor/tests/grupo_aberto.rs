//! Grupo aberto na sessão (contrato G4a): duplo clique abre o grupo do usuário, Esc e clique fora fecham. Caixas de
//! 600 mm inventadas, câmera fixa, como em `grupo_fechado.rs`, de onde copiamos os auxiliares. A geometria é em metros;
//! a tela, em mm.

use std::collections::BTreeSet;

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{AlvoRef, DVec3, ModeloLivre, de_geometria, desenho, para_geometria, puxar};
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
    let (s, id) = sessao_com(m);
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
    s.definir_clique_em_grupo(false);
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
fn a10_agrupar_com_grupo_aberto_recusa_e_desagrupar_tira_so_a_escolhida() {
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
    // Com grupo aberto, desagrupar tira de P só a peça escolhida (G6b): a face de A sai de P.
    s.desagrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "1 peça saiu do grupo.");
    assert!(escolha(&s).is_empty(), "a escolha sai");
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
    assert!(s.desfazer().is_some(), "tirar grava um passo");
}

// ----- Testes A1 a A9 (o que faltava do contrato G4a) -----

/// Quantas faces e quantas arestas há na escolha: (faces, arestas).
fn contar(s: &Sessao) -> (usize, usize) {
    let e = escolha(s);
    (
        e.iter().filter(|a| matches!(a, AlvoRef::Face(_))).count(),
        e.iter().filter(|a| matches!(a, AlvoRef::Aresta(_))).count(),
    )
}

/// O modelo gravado do objeto `id`.
fn modelo_do(s: &Sessao, id: Id<ObjetoLivre>) -> ModeloLivre {
    let o = s.projeto().modelos_livres().obter(id).unwrap();
    modelo_livre::de_geometria(&o.geometria).unwrap().0
}

/// A geometria de cada face, em metros (pelos vértices do contorno).
fn faces_em_metros(m: &ModeloLivre) -> std::collections::BTreeMap<u32, Vec<DVec3>> {
    let md = m.modelo();
    md.faces
        .iter()
        .map(|(id, f)| (*id, f.outer.iter().map(|i| md.vertices[i].p).collect()))
        .collect()
}

/// O que um passo pode mudar: a geometria das faces e a quantidade de grupos.
fn assinatura(
    s: &Sessao,
    id: Id<ObjetoLivre>,
) -> (std::collections::BTreeMap<u32, Vec<DVec3>>, usize) {
    let m = modelo_do(s, id);
    (faces_em_metros(&m), m.modelo().groups.len())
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

/// O grupo de cima de cada face (`None` se a face é comum).
fn grupo_de_cada_face(m: &ModeloLivre) -> std::collections::BTreeMap<u32, Option<u32>> {
    let alvos = modelo_livre::AlvosLivres::de_modelo(m);
    m.modelo()
        .faces
        .keys()
        .map(|f| (*f, alvos.grupo_de_cima(AlvoRef::Face(*f))))
        .collect()
}

/// O grupo de cima de um alvo (`None` se é comum).
fn grupo_de(m: &ModeloLivre, a: AlvoRef) -> Option<u32> {
    modelo_livre::AlvosLivres::de_modelo(m).grupo_de_cima(a)
}

fn perto(a: &[DVec3], b: &[DVec3]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (*x - *y).length() < 1e-6)
}

/// As faces de `de_p` estão em `f` (metros); as outras ficaram iguais; nenhuma troca de grupo.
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

/// A caixa de tela que envolve os 8 cantos de `lo`..`hi` (metros): (inicio, fim) no sentido de cima à esquerda.
fn caixa_da_tela(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    lo: DVec3,
    hi: DVec3,
) -> ((f64, f64), (f64, f64)) {
    let mut pontos = Vec::new();
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                pontos.push(pixel_do_ponto(s, id, v(x, y, z)));
            }
        }
    }
    let xs: Vec<f64> = pontos.iter().map(|p| p.0).collect();
    let ys: Vec<f64> = pontos.iter().map(|p| p.1).collect();
    let menor = |vals: &[f64]| vals.iter().copied().fold(f64::INFINITY, f64::min);
    let maior = |vals: &[f64]| vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    ((menor(&xs), menor(&ys)), (maior(&xs), maior(&ys)))
}

/// Clica sem trocar a ferramenta ativa (o `clicar_n` de cima chama Selecionar).
fn clicar_sem_trocar(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let pos = pixel_do_ponto(s, id, p);
    s.fita_mover(pos.0, pos.1);
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap_or(0);
    s.clicar_em(cid, pos.0, pos.1, Modificadores::default());
}

/// Digita `texto` na caixa de medidas, uma tecla por caractere.
fn digitar(s: &mut Sessao, texto: &str) {
    for c in texto.chars() {
        s.fita_digitar(c);
    }
}

/// Com o Mover, pega o canto (0; 0; 0,6) do escolhido e anda `mm` em X (trava em X).
fn mover_em_x(s: &mut Sessao, id: Id<ObjetoLivre>, mm: &str) {
    let canto = pixel_do_ponto(s, id, v(0.0, 0.0, 0.6));
    s.fita_mover(canto.0, canto.1);
    s.clicar_em(0, canto.0, canto.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a partida não foi marcada");
    s.alternar_trava_na_edicao(editor::fita::EixoMundo::X);
    let destino = pixel_do_ponto(s, id, v(0.5, 0.0, 0.6));
    s.fita_mover(destino.0, destino.1);
    digitar(s, mm);
    s.enter_do_rodape();
}

/// Um grupo do usuário com uma caixa (peça) em `o`. Devolve o id do grupo.
fn grupo_de_caixa(m: &mut ModeloLivre, o: DVec3) -> u32 {
    let p = peca(m, o);
    agrupar_em(m, &[p])
}

/// Dois armários de uma caixa cada, encostados (A em x 0 e B em x 0,6 m). `trocada` cria B antes, então os ids
/// invertem. Devolve o modelo e os grupos de A e de B.
fn armarios_encostados(trocada: bool) -> (ModeloLivre, u32, u32) {
    let mut m = ModeloLivre::novo();
    if trocada {
        let b = grupo_de_caixa(&mut m, v(0.6, 0.0, 0.0));
        let a = grupo_de_caixa(&mut m, v(0.0, 0.0, 0.0));
        (m, a, b)
    } else {
        let a = grupo_de_caixa(&mut m, v(0.0, 0.0, 0.0));
        let b = grupo_de_caixa(&mut m, v(0.6, 0.0, 0.0));
        (m, a, b)
    }
}

#[test]
fn a1_grupo_bloqueado_nao_abre_e_diz_a_frase() {
    let (mut m, p) = modelo_com_grupo_e_comum();
    m.operar(None, |x| {
        x.groups.get_mut(&p).expect("P").locked = true;
        Ok(())
    })
    .expect("bloqueia P");
    let (mut s, id) = sessao_com_chave(&m);
    clicar_n(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default(), 1);
    clicar_n(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default(), 2);
    assert_eq!(s.grupo_em_edicao(), None, "o duplo não abre o bloqueado");
    assert_eq!(escolha(&s), BTreeSet::from([AlvoRef::Grupo(p)]));
    assert_eq!(s.mensagem(), "Grupo bloqueado.");
    s.abrir_grupo(p);
    assert_eq!(s.grupo_em_edicao(), None, "abrir direto também não abre");
    assert_eq!(s.mensagem(), "Grupo bloqueado.");
}

#[test]
fn a2_com_o_grupo_aberto_1_2_e_3_cliques_numa_face_dao_o_que_numa_caixa_comum() {
    // Caixa comum (fora de grupo) e face de P com o grupo aberto: cada clique seguido é o mesmo tipo de clique.
    let (m_comum, _) = modelo_com_grupo_e_comum();
    let (mut sc, idc) = sessao_com_chave(&m_comum);
    let (m_p, p) = modelo_com_grupo_e_comum();
    let (mut sp, idp) = sessao_com_chave(&m_p);
    sp.abrir_grupo(p);
    for k in 1..=3u8 {
        clicar_n(&mut sc, idc, v(4.3, 0.3, 0.6), Modificadores::default(), k);
        clicar_n(&mut sp, idp, v(0.3, 0.3, 0.6), Modificadores::default(), k);
        assert!(
            contar(&sc).0 > 0,
            "a caixa comum escolhe faces no {k}º clique"
        );
        assert_eq!(contar(&sp), contar(&sc), "no {k}º clique");
    }
}

#[test]
fn a3_entrar_em_outro_objeto_com_grupo_aberto_sai_do_modo_e_fecha() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, _id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let segundo = s.inserir_modelo_livre().expect("segundo objeto");
    s.entrar_na_edicao_livre(segundo)
        .expect("entrar no segundo");
    assert_eq!(s.editando_livre(), Some(segundo));
    assert_eq!(s.grupo_em_edicao(), None, "o grupo fecha com o modo");
}

#[test]
fn a4_corte_ligado_clique_na_tampa_nao_fecha_so_limpa_a_escolha() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert!(
        !escolha(&s).is_empty(),
        "uma face de P escolhida antes do corte"
    );
    s.definir_altura_corte_3d(300.0);
    s.alternar_corte_3d();
    assert!(s.corte_3d().is_some(), "o corte está ligado");
    // Ponto do topo cortado de P (z 0,3 m): a tampa.
    clicar(&mut s, id, v(0.3, 0.3, 0.3), Modificadores::default());
    assert!(escolha(&s).is_empty(), "a tampa limpa a escolha");
    assert_eq!(s.grupo_em_edicao(), Some(p), "a tampa não fecha o grupo");
}

#[test]
fn a5_dois_armarios_encostados_a_aresta_comum_e_do_aberto_nas_duas_ordens_de_id() {
    for trocada in [false, true] {
        for abrir_a in [true, false] {
            let (m, a, b) = armarios_encostados(trocada);
            let aberto = if abrir_a { a } else { b };
            let (mut s, id) = sessao_com_chave(&m);
            s.abrir_grupo(aberto);
            // Aresta vertical comum a A e B (x 0,6 m, y 0).
            clicar(&mut s, id, v(0.6, 0.0, 0.3), Modificadores::default());
            assert_eq!(
                s.grupo_em_edicao(),
                Some(aberto),
                "trocada {trocada}, aberto {aberto}: segue aberto"
            );
            let e = escolha(&s);
            assert!(contar(&s).1 > 0, "trocada {trocada}: a aresta comum: {e:?}");
            for alvo in &e {
                assert_eq!(
                    grupo_de(&m, *alvo),
                    Some(aberto),
                    "trocada {trocada}: {alvo:?} não é do aberto"
                );
            }
        }
    }
}

#[test]
fn a6_linha_comecada_o_primeiro_esc_cancela_a_linha_e_o_grupo_segue() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_sem_trocar(&mut s, id, v(0.3, 0.3, 0.6));
    assert!(!s.desenho_esperando_inicio(), "a linha começou");
    let antes = assinatura(&s, id);
    s.esc_na_edicao_livre();
    assert!(s.desenho_esperando_inicio(), "o Esc cancela a linha");
    assert_eq!(s.grupo_em_edicao(), Some(p), "o grupo segue aberto");
    assert_eq!(assinatura(&s, id), antes, "o modelo fica igual");
    assert!(s.desfazer().is_none(), "nenhum passo gravado");
}

#[test]
fn a6_fechar_grupo_no_meio_da_linha_nao_grava_nada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_sem_trocar(&mut s, id, v(0.3, 0.3, 0.6));
    assert!(!s.desenho_esperando_inicio(), "a linha começou");
    let antes = assinatura(&s, id);
    s.fechar_grupo();
    assert_eq!(s.grupo_em_edicao(), None, "fechou");
    assert!(s.desenho_esperando_inicio(), "nada começado");
    assert_eq!(assinatura(&s, id), antes, "o modelo fica igual");
    assert!(s.desfazer().is_none(), "sem passo novo no histórico");
}

#[test]
fn a7_caixa_em_volta_de_tudo_com_grupo_aberto_so_pega_alvos_de_p_nos_dois_sentidos() {
    for da_esquerda in [true, false] {
        let (m, p) = modelo_com_grupo_e_comum();
        let (mut s, id) = sessao_com_chave(&m);
        s.abrir_grupo(p);
        // A caixa pega o comum de x 4 m também, então o filtro é o que se testa.
        let (ini, fim) = caixa_da_tela(&mut s, id, v(-0.1, -0.1, -0.1), v(4.7, 0.7, 0.7));
        if da_esquerda {
            s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
        } else {
            s.selecionar_caixa_na_edicao(fim, ini, Modificadores::default());
        }
        let e = escolha(&s);
        assert!(
            !e.is_empty(),
            "da esquerda {da_esquerda}: a caixa pega algo de P"
        );
        for alvo in &e {
            assert_eq!(
                grupo_de(&m, *alvo),
                Some(p),
                "da esquerda {da_esquerda}: {alvo:?} fora de P"
            );
        }
        assert_eq!(s.grupo_em_edicao(), Some(p), "a caixa não fecha o grupo");
    }
}

#[test]
fn a8_mover_uma_peca_de_p_ate_encostar_numa_comum_deixa_a_comum_e_o_pai() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    // A caixa em volta da peça de x 0 m pega só as faces e arestas dela, que são de P.
    let (ini, fim) = caixa_da_tela(&mut s, id, v(-0.1, -0.1, -0.1), v(0.7, 0.7, 0.7));
    s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
    assert!(!escolha(&s).is_empty(), "a peça de P escolhida");
    let antes = modelo_do(&s, id);
    let pa = faces_em_metros(&antes);
    let de_p: BTreeSet<u32> = faces_de(&antes, p)
        .into_iter()
        .filter(|f| pa[f].iter().all(|q| q.x < 1.0))
        .collect();
    assert!(!de_p.is_empty(), "a peça de x 0 m tem faces de P");
    s.definir_ferramenta(Ferramenta::Mover);
    // 3,4 m: a peça de 0,6 m fica de x 3,4 a 4,0 m, encostada na caixa comum (x 4 m).
    mover_em_x(&mut s, id, "3400");
    let depois = modelo_do(&s, id);
    conferir_movimento(&antes, &depois, &de_p, |q| q + v(3.4, 0.0, 0.0));
    assert_eq!(s.grupo_em_edicao(), Some(p), "segue aberto");
}

#[test]
fn a8_copiar_todas_as_pecas_de_p_com_o_grupo_aberto_nao_cria_grupo() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = modelo_do(&s, id);
    // A caixa pega as duas peças de P (x 0 e x 2 m) e não a comum (x 4 m).
    let (ini, fim) = caixa_da_tela(&mut s, id, v(-0.1, -0.1, -0.1), v(2.7, 0.7, 0.7));
    s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
    s.definir_ferramenta(Ferramenta::Mover);
    s.alternar_copia_livre();
    mover_em_x(&mut s, id, "1000");
    let depois = modelo_do(&s, id);
    assert_eq!(
        faces_de(&depois, p).len(),
        2 * faces_de(&antes, p).len(),
        "P tem o dobro de faces, ou seja, o dobro de peças"
    );
    assert!(
        grupo_de_cada_face(&depois)
            .values()
            .all(|g| g.is_none() || *g == Some(p)),
        "nenhum grupo do usuário novo: {:?}",
        grupo_de_cada_face(&depois)
    );
    for alvo in escolha(&s) {
        assert_eq!(grupo_de(&depois, alvo), Some(p), "{alvo:?} fora de P");
    }
    assert_eq!(s.grupo_em_edicao(), Some(p), "segue aberto");
}

#[test]
fn a9_desfazer_o_agrupar_com_o_grupo_aberto_fecha() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    let antes = assinatura(&s, id);
    s.agrupar_escolhidos_livres();
    let n = match escolha(&s).iter().next() {
        Some(AlvoRef::Grupo(n)) if escolha(&s).len() == 1 => *n,
        outro => panic!("a escolha devia ser {{Grupo(novo)}}: {outro:?}"),
    };
    assert_ne!(n, p, "o Agrupar fez um grupo novo");
    s.abrir_grupo(n);
    assert_eq!(s.grupo_em_edicao(), Some(n), "o grupo novo abre");
    assert!(s.desfazer().is_some(), "desfaz o Agrupar");
    assert_eq!(s.grupo_em_edicao(), None, "o grupo some e o modo fecha");
    assert_eq!(assinatura(&s, id), antes, "o modelo volta ao de antes");
}

#[test]
fn a9_apagar_tudo_dentro_do_grupo_aberto_tira_o_pai_e_o_desfazer_devolve_fechado() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    let (ini, fim) = caixa_da_tela(&mut s, id, v(-0.1, -0.1, -0.1), v(2.7, 0.7, 0.7));
    s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
    s.apagar_escolhidos_livres();
    assert_eq!(s.grupo_em_edicao(), None, "o pai sumiu e o modo fecha");
    assert_eq!(s.mensagem(), "O grupo ficou vazio e foi removido.");
    assert!(
        !modelo_do(&s, id).modelo().groups.contains_key(&p),
        "P sumiu do modelo"
    );
    assert!(s.desfazer().is_some(), "desfaz o apagar");
    assert_eq!(
        s.grupo_em_edicao(),
        None,
        "desfazer devolve o grupo fechado"
    );
    assert_eq!(assinatura(&s, id), antes, "o modelo volta ao de antes");
}

#[test]
fn a5_ids_invertidos_nao_mudam_qual_grupo_e_o_da_aresta_comum() {
    // Mesmo que `a5`, mas o clique vem depois de abrir o grupo do lado B (o de id menor quando `trocada`).
    let (m, a, b) = armarios_encostados(true);
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(b);
    clicar(&mut s, id, v(0.6, 0.0, 0.3), Modificadores::default());
    assert_eq!(s.grupo_em_edicao(), Some(b));
    for alvo in escolha(&s) {
        assert_eq!(grupo_de(&m, alvo), Some(b), "{alvo:?} não é de B");
    }
    assert_ne!(a, b);
}

// G4b, passo 1 (B1): o painel com o grupo aberto e o cache dele.

#[test]
fn g4b_b1_painel_aberto_sem_escolha_diz_clique_na_peca() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, _id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(painel.aberto.as_deref(), Some("Grupo aberto: 2 peças"));
    assert_eq!(painel.dica, "Clique numa peça do grupo. Esc fecha o grupo.");
    assert!(painel.grupo.is_none());
    assert!(!painel.pode_agrupar);
    assert!(!painel.pode_abrir_grupo);
}

#[test]
fn g4b_b1_painel_aberto_com_uma_face_mostra_a_medida_sem_agrupar() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(painel.titulo, "Escolhido: 1 face");
    assert_eq!(painel.aberto.as_deref(), Some("Grupo aberto: 2 peças"));
    assert!(painel.grupo.is_none());
    assert!(!painel.pode_agrupar);
    assert!(!painel.pode_abrir_grupo);
    assert_eq!(painel.linhas[0], ("Área".to_owned(), "0,36 m²".to_owned()));
}

#[test]
fn g4b_b1_grupo_fechado_escolhido_pode_abrir_e_diz_o_duplo_clique() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(escolha(&s), BTreeSet::from([AlvoRef::Grupo(p)]));
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(painel.aberto, None);
    assert!(painel.pode_abrir_grupo);
    assert_eq!(
        painel.dica,
        "Duplo clique abre o grupo. Ctrl soma, Shift alterna. Esc limpa a escolha."
    );
}

#[test]
fn g4b_b1_com_a_chave_desligada_abrir_nao_muda_o_painel() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com(&m);
    s.definir_clique_em_grupo(false);
    s.abrir_grupo(p);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(painel.aberto, None);
    assert!(!painel.pode_abrir_grupo);
    assert_eq!(
        painel.dica,
        "Ctrl soma, Shift alterna. Esc limpa a escolha, e de novo sai do modo."
    );
}

#[test]
fn g4b_b1_abrir_com_a_escolha_vazia_nao_reusa_o_painel_de_antes() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, _id) = sessao_com_chave(&m);
    let antes = s.painel_da_escolha().expect("há painel");
    assert_eq!(antes.aberto, None);
    s.abrir_grupo(p);
    let depois = s.painel_da_escolha().expect("há painel");
    assert_eq!(depois.aberto.as_deref(), Some("Grupo aberto: 2 peças"));
    s.fechar_grupo();
    assert_eq!(s.painel_da_escolha().expect("há painel").aberto, None);
}

// G4b, passo 2 (B1): o rodapé com o grupo aberto e com um grupo escolhido.

#[test]
fn g4b_b1_rodape_com_grupo_aberto_comeca_pelo_grupo() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    assert_eq!(
        s.status(),
        "Grupo aberto (2 peças). Nada escolhido. Clique escolhe; Ctrl soma, Shift alterna, duplo clique leva a face. Esc fecha o grupo."
    );
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        s.status(),
        "Grupo aberto (2 peças). Escolhido: 1 face. Clique escolhe; Ctrl soma, Shift alterna, duplo clique leva a face. Esc fecha o grupo."
    );
}

#[test]
fn g4b_b1_rodape_com_grupo_fechado_escolhido_diz_o_duplo_clique_abre() {
    let (m, _p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        s.status(),
        "Escolhido: 1 grupo. Clique escolhe; Ctrl soma, Shift alterna, duplo clique abre o grupo. Esc sai."
    );
}

#[test]
fn g4b_b1_rodape_com_a_chave_desligada_e_o_de_antes() {
    let (m, _p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com(&m);
    s.definir_clique_em_grupo(false);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        s.status(),
        "Escolhido: 1 face. Clique escolhe; Ctrl soma, Shift alterna, duplo clique leva a face. Esc sai."
    );
}

// G4b, passo 3 (B2): a caixa tracejada é a de P com o grupo aberto, e volta quando fecha.

/// Os extremos em X das linhas da caixa tracejada, e as cores que ela usa.
fn caixa_x(s: &Sessao) -> (f64, f64, BTreeSet<[u8; 4]>) {
    let linhas = s.caixa_tracejada_da_edicao();
    assert!(!linhas.is_empty(), "no modo, há caixa tracejada");
    let xs: Vec<f64> = linhas.iter().flat_map(|l| [l.a[0], l.b[0]]).collect();
    let min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (min, max, linhas.iter().map(|l| l.cor).collect())
}

#[test]
fn g4b_b2_caixa_fechada_e_a_do_objeto_aberta_e_a_de_p_e_fechou_volta() {
    // P vai de x 0 a x 2,6 m; o objeto, de x 0 a x 4,6 m (a caixa comum). A razão dos extremos é a das medidas.
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, _id) = sessao_com_chave(&m);
    let (min_objeto, max_objeto, cores) = caixa_x(&s);
    assert_eq!(
        cores,
        BTreeSet::from([[40, 60, 80, 255]]),
        "fechado: a cor do objeto"
    );
    s.abrir_grupo(p);
    let (min_p, max_p, cores) = caixa_x(&s);
    assert_eq!(
        cores,
        BTreeSet::from([[214, 120, 20, 255]]),
        "aberto: a cor do grupo"
    );
    assert!((min_p - min_objeto).abs() < 1e-9, "{min_p} e {min_objeto}");
    assert!(
        max_p < max_objeto,
        "a caixa de P é menor: {max_p} e {max_objeto}"
    );
    assert!(
        (max_p / max_objeto - 2.6 / 4.6).abs() < 1e-9,
        "{max_p} / {max_objeto}"
    );
    s.fechar_grupo();
    let (_, max_depois, cores) = caixa_x(&s);
    assert_eq!(
        cores,
        BTreeSet::from([[40, 60, 80, 255]]),
        "fechou: a cor do objeto de novo"
    );
    assert!(
        (max_depois - max_objeto).abs() < 1e-9,
        "{max_depois} e {max_objeto}"
    );
}

// G4b, passo 5 (B3): salvar com o grupo aberto e reabrir (imita `s8_` de `grupos_livres.rs`).

#[test]
fn g4b_b3_salvar_com_o_grupo_aberto_e_reabrir_leva_o_grupo_e_nada_fica_aberto() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    assert_eq!(s.grupo_em_edicao(), Some(p));
    let pasta = std::env::temp_dir().join(format!(
        "axiordos-g4b-b3-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("grupo-aberto.axarq");
    let mut doc = Documento::novo(s.projeto(), ConfigArquivo::padrao()).expect("doc novo");
    doc.salvar_como(&caminho, s.projeto()).expect("salvar");
    doc.fechar().expect("fechar o documento que gravou");
    let aberto = match Documento::abrir(&caminho, ConfigArquivo::padrao()).expect("abrir") {
        Abertura::Aberto(a) => a,
        _ => panic!("esperava Abertura::Aberto"),
    };
    let o = aberto
        .projeto
        .modelos_livres()
        .obter(id)
        .expect("o objeto volta do arquivo");
    let (m2, reparos) = de_geometria(&o.geometria).expect("abre a geometria");
    assert!(reparos.is_empty(), "sem reparo: {reparos:?}");
    assert!(
        !faces_de(&m2, p).is_empty(),
        "P tem faces depois de reabrir"
    );
    assert_eq!(faces_de(&m2, p), faces_de(&m, p), "as faces de P voltam");
    assert_eq!(
        grupo_de_cada_face(&m2),
        grupo_de_cada_face(&m),
        "o pai de cada face voltou igual"
    );
    let nova = Sessao::com_projeto(aberto.projeto.clone());
    assert_eq!(
        nova.grupo_em_edicao(),
        None,
        "sessão nova: nenhum grupo aberto"
    );
    assert_eq!(
        nova.editando_livre(),
        None,
        "sessão nova: nenhum objeto em edição"
    );
    aberto
        .documento
        .fechar()
        .expect("fechar o documento aberto");
    let _ = std::fs::remove_dir_all(&pasta);
}

// ----- Correções do G4 (revisão do Opus, correcoes-G4.md) -----

/// Sessão como `sessao_com`, com um segundo objeto (`outro`, no mesmo nível, com posição identidade) e a edição no
/// primeiro. Devolve (sessão, id do primeiro, id do segundo).
fn sessao_com_dois_objetos(
    m: &ModeloLivre,
    outro: &ModeloLivre,
) -> (Sessao, Id<ObjetoLivre>, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().unwrap();
    let segundo = s.inserir_modelo_livre().unwrap();
    let geometria = para_geometria(m).unwrap();
    let geometria_outro = para_geometria(outro).unwrap();
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).unwrap().ambiente;
    let ambiente_outro = projeto.modelos_livres().obter(segundo).unwrap().ambiente;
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
            tx.alterar(ambiente_outro, |a: &mut Ambiente| a.nivel = Some(nivel))?;
            tx.alterar(id, |o: &mut ObjetoLivre| {
                o.geometria = geometria.clone();
                o.posicao = Transformacao::identidade();
            })?;
            tx.alterar(segundo, |o: &mut ObjetoLivre| {
                o.geometria = geometria_outro.clone();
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
    (s, id, segundo)
}

/// Item 1: o painel com grupo aberto e uma face escolhida diz a frase com "fecha o grupo".
#[test]
fn c1_painel_aberto_com_uma_face_diz_que_esc_de_novo_fecha_o_grupo() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    let painel = s.painel_da_escolha().expect("há painel");
    assert_eq!(
        painel.dica,
        "Ctrl soma, Shift alterna. Esc limpa a escolha, e de novo fecha o grupo."
    );
}

/// Item 2: fechar o grupo limpa a mensagem que ficou (o G com P aberto deixa uma).
#[test]
fn c2_fechar_grupo_limpa_a_mensagem_do_grupo_aberto() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.agrupar_escolhidos_livres();
    assert_eq!(
        s.mensagem(),
        "Feche o grupo para agrupar. Não há grupo dentro de grupo."
    );
    s.fechar_grupo();
    assert_eq!(s.grupo_em_edicao(), None);
    assert_eq!(s.mensagem(), "", "fechar o grupo limpa a mensagem");
}

/// Item 2: o Esc que fecha o grupo também limpa a mensagem.
#[test]
fn c2_esc_que_fecha_o_grupo_limpa_a_mensagem() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.agrupar_escolhidos_livres();
    s.esc_na_edicao_livre();
    s.esc_na_edicao_livre();
    assert_eq!(s.grupo_em_edicao(), None, "o 2º Esc fecha");
    assert_eq!(s.mensagem(), "", "o fechar limpa a mensagem");
}

/// Item 3: com uma face pega no Puxar, G e Shift+G não mudam a mensagem nem soltam a face (a operação vem antes).
#[test]
fn c3_agrupar_e_desagrupar_com_puxar_pego_e_grupo_aberto_nao_mudam_nada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap();
    let pos = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
    s.definir_ferramenta(Ferramenta::Puxar);
    s.fita_mover(pos.0, pos.1);
    s.clicar_em(cid, pos.0, pos.1, Modificadores::default());
    let antes = s.mensagem().to_owned();
    s.agrupar_escolhidos_livres();
    assert_eq!(
        s.mensagem(),
        antes,
        "G com o Puxar pego: a mensagem não muda"
    );
    s.desagrupar_escolhidos_livres();
    assert_eq!(
        s.mensagem(),
        antes,
        "Shift+G com o Puxar pego: a mensagem não muda"
    );
    assert!(!s.desenho_esperando_inicio(), "a face segue pega");
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
}

/// Item 5: triplo clique com o grupo aberto escolhe só o que é de P (as faces que a face clicada liga, de fora, ficam
/// de fora).
#[test]
fn c5_triplo_com_grupo_aberto_so_escolhe_o_que_e_de_p() {
    for trocada in [false, true] {
        let (m, a, _b) = armarios_encostados(trocada);
        let (mut s, id) = sessao_com_chave(&m);
        s.abrir_grupo(a);
        clicar_n(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default(), 3);
        assert_eq!(
            s.grupo_em_edicao(),
            Some(a),
            "trocada {trocada}: segue aberto"
        );
        assert!(!escolha(&s).is_empty(), "trocada {trocada}: algo escolhido");
        for alvo in escolha(&s) {
            assert_eq!(
                grupo_de(&m, alvo),
                Some(a),
                "trocada {trocada}: {alvo:?} não é de A"
            );
        }
    }
}

/// Item 6 (A3): clique em outro objeto com P aberto: devolve true, sai do modo, fecha P e deixa o outro selecionado.
#[test]
fn a3_clique_em_outro_objeto_com_p_aberto_sai_do_modo_e_seleciona_o_outro() {
    let (m, p) = modelo_com_grupo_e_comum();
    let mut outro = ModeloLivre::novo();
    caixa_solta(&mut outro, v(6.0, 0.0, 0.0));
    let (mut s, id, segundo) = sessao_com_dois_objetos(&m, &outro);
    s.abrir_grupo(p);
    assert_eq!(s.grupo_em_edicao(), Some(p));
    s.definir_ferramenta(Ferramenta::Selecionar);
    let pos = pixel_do_ponto(&mut s, id, v(6.3, 0.3, 0.6));
    assert!(
        pos.0 >= 0.0 && pos.0 <= 1000.0 && pos.1 >= 0.0 && pos.1 <= 800.0,
        "o outro objeto aparece na vista: {pos:?}"
    );
    s.fita_mover(pos.0, pos.1);
    let saiu = s.clicar_na_edicao_livre(pos, Modificadores::default(), 1);
    assert!(saiu, "o clique em outro objeto devolve true");
    assert_eq!(s.editando_livre(), None, "o modo fecha");
    assert_eq!(s.grupo_em_edicao(), None, "P fecha");
    assert!(
        s.selecao().contem(editor::Item::ModeloLivre(segundo)),
        "o outro objeto fica selecionado"
    );
}

/// Item 7: Shift em face comum com P aberto não muda nada: P segue aberto e a escolha fica como estava.
#[test]
fn c7_shift_em_face_comum_com_p_aberto_nao_muda_nada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = escolha(&s);
    clicar(&mut s, id, v(4.3, 0.3, 0.6), shift());
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
    assert_eq!(escolha(&s), antes, "Shift em face comum não escolhe nada");
}

/// Sessão 2, item 4a: apagar só uma peça de P (P ainda tem a outra) não fecha o grupo; a frase é a de apagado.
#[test]
fn g4s2_4a_apagar_uma_peca_de_p_com_p_aberto_segue_aberto() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = faces_de(&m, p);
    let (ini, fim) = caixa_da_tela(&mut s, id, v(-0.1, -0.1, -0.1), v(0.7, 0.7, 0.7));
    s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
    s.apagar_escolhidos_livres();
    assert_eq!(
        s.grupo_em_edicao(),
        Some(p),
        "P ainda tem a outra peça: segue aberto"
    );
    assert!(
        s.mensagem().starts_with("Apagado:"),
        "frase de apagado, sem 'ficou vazio': {}",
        s.mensagem()
    );
    let m2 = modelo_do(&s, id);
    assert!(m2.modelo().groups.contains_key(&p), "P continua no modelo");
    let depois = faces_de(&m2, p);
    assert!(
        !depois.is_empty() && depois.len() < antes.len(),
        "a outra peça segue em P: antes {} depois {}",
        antes.len(),
        depois.len()
    );
}

/// Sessão 2, item 7: Girar sem escolha, com o cursor fora do grupo aberto, não muda o modelo e P segue aberto.
#[test]
fn g4s2_7_girar_sem_escolha_com_cursor_fora_nao_muda_nada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    s.definir_ferramenta(Ferramenta::Girar);
    clicar_sem_trocar(&mut s, id, v(4.3, 0.3, 0.6));
    assert!(!s.mover_tem_pegada(), "nada pego");
    assert_eq!(
        s.mensagem(),
        "Isso está fora do grupo aberto. Para sair dele, feche o grupo."
    );
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
    assert_eq!(
        assinatura(&s, id),
        antes,
        "girar sem escolha não muda o modelo"
    );
}

/// Sessão 2, item 7: Escala sem escolha, com o cursor fora do grupo aberto, não muda o modelo e P segue aberto.
#[test]
fn g4s2_7_escala_sem_escolha_com_cursor_fora_nao_muda_nada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    s.definir_ferramenta(Ferramenta::Escala);
    clicar_sem_trocar(&mut s, id, v(4.3, 0.3, 0.6));
    assert!(!s.mover_tem_pegada(), "nada pego");
    assert_eq!(
        s.mensagem(),
        "Isso está fora do grupo aberto. Para sair dele, feche o grupo."
    );
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
    assert_eq!(
        assinatura(&s, id),
        antes,
        "escala sem escolha não muda o modelo"
    );
}

/// Sessão 2, item 7: fechar o grupo com o Mover pego não grava nada e não deixa passo no histórico.
#[test]
fn g4s2_7_fechar_grupo_com_mover_pego_nao_grava_nada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let (ini, fim) = caixa_da_tela(&mut s, id, v(-0.1, -0.1, -0.1), v(0.7, 0.7, 0.7));
    s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
    s.definir_ferramenta(Ferramenta::Mover);
    let pos = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
    s.fita_mover(pos.0, pos.1);
    s.clicar_em(0, pos.0, pos.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "o Mover pegou a peça");
    let antes = assinatura(&s, id);
    s.fechar_grupo();
    assert_eq!(s.grupo_em_edicao(), None, "fechou");
    assert!(!s.mover_tem_pegada(), "nada pego depois de fechar");
    assert_eq!(assinatura(&s, id), antes, "modelo idêntico: nada gravado");
    assert!(s.desfazer().is_none(), "sem passo novo no histórico");
}

/// Sessão 2, item 7: fechar o grupo com o Puxar pego não grava nada e não deixa passo no histórico.
#[test]
fn g4s2_7_fechar_grupo_com_puxar_pego_nao_grava_nada() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap();
    let pos = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
    s.definir_ferramenta(Ferramenta::Puxar);
    s.fita_mover(pos.0, pos.1);
    s.clicar_em(cid, pos.0, pos.1, Modificadores::default());
    assert!(!s.desenho_esperando_inicio(), "o Puxar pegou a face");
    let antes = assinatura(&s, id);
    s.fechar_grupo();
    assert_eq!(s.grupo_em_edicao(), None, "fechou");
    assert!(s.desenho_esperando_inicio(), "nada pego depois de fechar");
    assert_eq!(assinatura(&s, id), antes, "modelo idêntico: nada gravado");
    assert!(s.desfazer().is_none(), "sem passo novo no histórico");
}

/// Sessão 2, item 7: com P reaberto, refazer o apagar do grupo fecha o modo e tira P do modelo.
#[test]
fn g4s2_7_refazer_o_apagar_com_p_reaberto_fecha_de_novo() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let (ini, fim) = caixa_da_tela(&mut s, id, v(-0.1, -0.1, -0.1), v(2.7, 0.7, 0.7));
    s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
    s.apagar_escolhidos_livres();
    assert_eq!(s.grupo_em_edicao(), None, "o pai sumiu");
    assert!(s.desfazer().is_some(), "desfaz o apagar");
    s.abrir_grupo(p);
    assert_eq!(s.grupo_em_edicao(), Some(p), "P reaberto");
    assert!(s.pode_refazer(), "há o apagar para refazer");
    assert!(s.refazer().is_some(), "refaz o apagar");
    // O desenho seguinte refaz a malha, e é aí que a sessão vê que P sumiu.
    s.cena();
    assert_eq!(s.grupo_em_edicao(), None, "refazer o apagar fecha o grupo");
    assert!(
        !modelo_do(&s, id).modelo().groups.contains_key(&p),
        "P sumiu de novo"
    );
}

/// Sessão 2, item 7: grupo do usuário com uma peça bloqueada dentro abre normalmente (só P conta para bloqueio).
#[test]
fn g4s2_7_grupo_livre_com_peca_bloqueada_dentro_abre() {
    let (mut m, p) = modelo_com_grupo_e_comum();
    let filho = m
        .modelo()
        .groups
        .iter()
        .find(|(_, g)| g.parent == Some(p))
        .map(|(k, _)| *k)
        .expect("uma peça de P");
    m.operar(None, |x| {
        x.groups.get_mut(&filho).expect("peça").locked = true;
        Ok(())
    })
    .expect("bloqueia a peça");
    let (mut s, _id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    assert_eq!(
        s.grupo_em_edicao(),
        Some(p),
        "P com peça bloqueada dentro abre"
    );
}

/// Sessão 2, item 7: com a sessão só de leitura, o grupo abre e fecha, e o Delete é recusado com P aberto.
#[test]
fn g4s2_7_so_leitura_abre_fecha_e_recusa_o_delete_com_p_aberto() {
    let (m, p) = modelo_com_grupo_e_comum();
    let (mut s, id) = sessao_com_chave(&m);
    s.definir_somente_leitura(true);
    s.abrir_grupo(p);
    assert_eq!(s.grupo_em_edicao(), Some(p), "abre na leitura");
    s.fechar_grupo();
    assert_eq!(s.grupo_em_edicao(), None, "fecha na leitura");
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    let (ini, fim) = caixa_da_tela(&mut s, id, v(-0.1, -0.1, -0.1), v(0.7, 0.7, 0.7));
    s.selecionar_caixa_na_edicao(ini, fim, Modificadores::default());
    assert!(!escolha(&s).is_empty(), "há o que apagar");
    s.apagar_escolhidos_livres();
    assert_eq!(
        assinatura(&s, id),
        antes,
        "Delete recusado: o modelo não muda"
    );
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
}
