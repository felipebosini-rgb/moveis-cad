//! Juntar com grupo na escolha e Desagrupar com grupo aberto na tela (contrato G6b): com a chave ligada, o Juntar aceita
//! um grupo escolhido e une as peças dele; o Desagrupar com grupo aberto tira de P só as peças escolhidas. Caixas de
//! 600 mm inventadas, em metros, câmera fixa, como em `grupo_ferramentas.rs`, de onde copiamos os auxiliares.

use std::collections::{BTreeMap, BTreeSet};

use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::grupos::GruposDoUsuario;
use modelo_livre::{AlvoRef, DVec3, ModeloLivre, de_geometria, desenho, para_geometria, puxar};
use vista3d::ReferenciaObjeto;

const FRASE_MENOS_DE_DUAS: &str = "Escolha uma face de cada peça: são precisas duas peças ou mais.";
const FRASE_NAO_ENCOSTA: &str =
    "As peças não se encostam todas. Encoste uma na outra por uma face e tente de novo.";
const FRASE_BLOQUEADA: &str = "Há uma peça bloqueada no grupo.";
const FRASE_ESCOLHA_TIRAR: &str =
    "Escolha as peças para tirar do grupo, ou feche o grupo para desagrupar tudo.";

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn ctrl() -> Modificadores {
    Modificadores {
        ctrl: true,
        ..Modificadores::default()
    }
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

/// Uma caixa de 600 mm como peça (grupo automático, sem grupo filho). Devolve o id do grupo.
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

/// Põe `ids` (peças) dentro de um grupo do usuário novo. Devolve o id desse grupo.
fn agrupar_em(m: &mut ModeloLivre, ids: &[u32]) -> u32 {
    m.operar(None, |x| x.group(ids, "Conjunto".to_string()))
        .expect("grupo do usuário")
}

/// P de duas caixas encostadas: A (x 0) e B (x 0,6 m). Devolve o modelo e P.
fn duas_encostadas() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(0.6, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, b]);
    (m, p)
}

/// P de uma caixa só (x 0). Devolve o modelo e P.
fn uma_so() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a]);
    (m, p)
}

/// P de três caixas afastadas: x 0, x 2 m e x 4 m. Devolve o modelo e P.
fn tres_afastadas() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(2.0, 0.0, 0.0));
    let c = peca(&mut m, v(4.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, b, c]);
    (m, p)
}

/// P de três caixas: as duas primeiras encostadas (x 0 e x 0,6 m) e a terceira longe (x 2 m). Devolve o modelo e P.
fn tres_com_uma_longe() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(0.6, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, b, c]);
    (m, p)
}

/// Grupo P com a caixa de x 0 e grupo Q com a caixa de x 0,6 m, encostadas. Devolve o modelo, P e Q.
fn dois_grupos_encostados() -> (ModeloLivre, u32, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a]);
    let b = peca(&mut m, v(0.6, 0.0, 0.0));
    let q = agrupar_em(&mut m, &[b]);
    (m, p, q)
}

/// Sessão com o modelo `m` em edição (como em `grupo_ferramentas.rs`).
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

/// Clica no ponto `p` com a ferramenta de selecionar, com os modificadores `mods`.
fn clicar(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3, mods: Modificadores) {
    let pos = pixel_do_ponto(s, id, p);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(pos.0, pos.1);
    s.clicar_na_edicao_livre(pos, mods, 1);
}

/// A escolha atual, como conjunto.
fn escolha(s: &Sessao) -> BTreeSet<AlvoRef> {
    s.escolhidos_livres().into_iter().collect()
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

/// Uma aresta do que um passo pode mudar: as pontas em nanômetros inteiros e o grupo dela.
type ArestaEmNm = ([i64; 3], [i64; 3], Option<u32>);
/// As arestas do passo, por id.
type ArestasEmNm = BTreeMap<u32, ArestaEmNm>;
/// O pai de cada grupo do passo.
type PaisDosGrupos = BTreeMap<u32, Option<u32>>;
/// O que um passo pode mudar: as faces, as arestas e o pai de cada grupo (ver `assinatura`).
type Assinatura = (BTreeMap<u32, Vec<DVec3>>, ArestasEmNm, PaisDosGrupos);

/// Um ponto em nanômetros inteiros, para comparar sem erro de ponto flutuante.
fn em_nanometros(p: DVec3) -> [i64; 3] {
    [
        (p.x * 1e9).round() as i64,
        (p.y * 1e9).round() as i64,
        (p.z * 1e9).round() as i64,
    ]
}

/// O que um passo pode mudar: a geometria das faces, as arestas (pontas e grupo) e o pai de cada grupo.
fn assinatura(s: &Sessao, id: Id<ObjetoLivre>) -> Assinatura {
    let m = modelo_do(s, id);
    let md = m.modelo();
    let arestas: ArestasEmNm = md
        .edges
        .iter()
        .map(|(k, e)| {
            let a = em_nanometros(md.vertices[&e.a].p);
            let b = em_nanometros(md.vertices[&e.b].p);
            (*k, (a, b, e.group))
        })
        .collect();
    let pais: PaisDosGrupos = md.groups.iter().map(|(k, g)| (*k, g.parent)).collect();
    (faces_em_metros(&m), arestas, pais)
}

/// Quantas peças com geometria há em P (0 se P não existe).
fn pecas_de(s: &Sessao, id: Id<ObjetoLivre>, p: u32) -> usize {
    GruposDoUsuario::de_modelo(modelo_do(s, id).modelo())
        .grupo(p)
        .map_or(0, |g| g.pecas.len())
}

/// Quantos grupos do usuário há no modelo.
fn grupos_de_usuario(s: &Sessao, id: Id<ObjetoLivre>) -> usize {
    GruposDoUsuario::de_modelo(modelo_do(s, id).modelo())
        .iter()
        .count()
}

/// O volume do objeto, em metros cúbicos (soma dos tetraedros das faces).
fn volume_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> f64 {
    let m = modelo_do(s, id);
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

// ----- Juntar (j1 a j7) -----

#[test]
fn j1_juntar_com_grupo_na_escolha_faz_um_passo_e_desfaz_de_uma_vez() {
    let (m, p) = duas_encostadas();
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "P escolhido"
    );
    assert_eq!(s.escolhidos_para_juntar(), 2, "as duas peças de P");
    let antes = assinatura(&s, id);
    assert!(s.juntar_livres(), "o Juntar une as duas");
    assert!(escolha(&s).is_empty(), "a escolha sai");
    assert_eq!(pecas_de(&s, id, p), 1, "a peça nova fica dentro de P");
    assert!((volume_do_objeto(&s, id) - 0.432).abs() < 1e-9, "0,432 m³");
    assert!(s.desfazer().is_some(), "um passo");
    assert_eq!(assinatura(&s, id), antes, "desfazer devolve o modelo");
    assert_eq!(pecas_de(&s, id, p), 2, "P de duas peças de volta");
    assert!(s.desfazer().is_none(), "só um passo");
}

#[test]
fn j2_dois_grupos_escolhidos_com_ctrl_viram_um_sem_pai() {
    let (m, p, q) = dois_grupos_encostados();
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(0.9, 0.3, 0.6), ctrl());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p), AlvoRef::Grupo(q)]),
        "P e Q escolhidos"
    );
    assert_eq!(s.escolhidos_para_juntar(), 2, "uma peça de cada");
    let antes = assinatura(&s, id);
    assert!(s.juntar_livres(), "o Juntar une os dois");
    assert_eq!(
        grupos_de_usuario(&s, id),
        0,
        "P e Q somem: nenhum grupo sobra"
    );
    assert!(s.desfazer().is_some(), "um passo");
    assert_eq!(assinatura(&s, id), antes, "desfazer devolve os dois");
}

#[test]
fn j3_grupo_com_peca_solta_encostada_vira_um_sem_pai() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a]);
    caixa_solta(&mut m, v(0.6, 0.0, 0.0));
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(0.9, 0.3, 0.6), ctrl());
    assert_eq!(s.escolhidos_para_juntar(), 2, "P e a peça solta");
    let antes = assinatura(&s, id);
    assert!(s.juntar_livres(), "o Juntar une as duas");
    assert_eq!(grupos_de_usuario(&s, id), 0, "P some: nenhum grupo sobra");
    assert!(
        !modelo_do(&s, id).modelo().groups.contains_key(&p),
        "P não existe mais"
    );
    assert!(s.desfazer().is_some(), "um passo");
    assert_eq!(
        assinatura(&s, id),
        antes,
        "desfazer devolve P e a peça solta"
    );
    assert!(s.desfazer().is_none(), "só um passo");
}

#[test]
fn j4_grupo_de_uma_peca_recusa_com_a_frase_de_menos_de_duas() {
    let (m, p) = uma_so();
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "P escolhido"
    );
    assert_eq!(s.escolhidos_para_juntar(), 1, "uma peça só");
    let antes = assinatura(&s, id);
    let esc = escolha(&s);
    assert!(!s.juntar_livres(), "uma peça não junta");
    assert_eq!(s.mensagem(), FRASE_MENOS_DE_DUAS);
    assert_eq!(escolha(&s), esc, "a escolha fica");
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
    assert!(s.desfazer().is_none(), "sem passo");
}

#[test]
fn j5_grupo_com_peca_bloqueada_recusa_sem_passo() {
    let (mut m, p) = duas_encostadas();
    let a = *m
        .modelo()
        .groups
        .keys()
        .find(|g| **g != p)
        .expect("uma peça");
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("a").locked = true;
        Ok(())
    })
    .expect("bloqueia a");
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "P escolhido"
    );
    let antes = assinatura(&s, id);
    assert!(!s.juntar_livres(), "com peça bloqueada, não junta");
    assert_eq!(s.mensagem(), FRASE_BLOQUEADA);
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
    assert!(s.desfazer().is_none(), "sem passo");
}

#[test]
fn j6_grupo_com_uma_peca_longe_recusa_com_a_frase_de_nao_encostar() {
    let (m, p) = tres_com_uma_longe();
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "P escolhido"
    );
    let antes = assinatura(&s, id);
    assert!(!s.juntar_livres(), "a peça longe não junta");
    assert_eq!(s.mensagem(), FRASE_NAO_ENCOSTA);
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
    assert!(s.desfazer().is_none(), "sem passo");
}

#[test]
fn j7_grupo_aberto_juntar_duas_faces_fica_dentro_de_p_e_p_segue_aberto() {
    let (m, p) = duas_encostadas();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(0.9, 0.3, 0.6), ctrl());
    assert_eq!(s.escolhidos_para_juntar(), 2, "uma face de cada");
    let antes = assinatura(&s, id);
    assert!(s.juntar_livres(), "o Juntar une as duas");
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
    assert_eq!(pecas_de(&s, id, p), 1, "a peça nova fica em P");
    assert!((volume_do_objeto(&s, id) - 0.432).abs() < 1e-9, "0,432 m³");
    assert!(s.desfazer().is_some(), "um passo");
    assert_eq!(assinatura(&s, id), antes, "desfazer devolve as duas");
    assert!(s.desfazer().is_none(), "só um passo");
}

#[test]
fn j8_grupo_com_peca_oculta_recusa_sem_passo() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(0.6, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, b]);
    // Esconde a peça A: P continua visível pela B, mas A não é escolhível.
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("a").hidden = true;
        Ok(())
    })
    .expect("esconde a");
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.9, 0.3, 0.6), Modificadores::default());
    assert_eq!(
        escolha(&s),
        BTreeSet::from([AlvoRef::Grupo(p)]),
        "P escolhido"
    );
    let antes = assinatura(&s, id);
    assert!(!s.juntar_livres(), "com peça oculta, não junta");
    assert_eq!(s.mensagem(), "Há uma peça oculta no grupo.");
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
    assert!(s.desfazer().is_none(), "sem passo");
}

#[test]
fn j9_juntar_deixa_a_linha_solta_e_o_componente_dentro_de_p() {
    let (mut m, p) = duas_encostadas();
    desenho::desenhar_linha(&mut m, Some(p), v(3.0, 0.0, 0.0), v(3.3, 0.0, 0.0), None)
        .expect("linha longe em P");
    modelo_livre::casos::componente_no_grupo(&mut m, p, v(5.0, 0.0, 0.0));
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert!(s.juntar_livres(), "o Juntar une as duas");
    let depois = modelo_do(&s, id);
    let md = depois.modelo();
    assert!(
        md.edges.values().any(|e| e.group == Some(p)),
        "a linha segue em P"
    );
    assert!(
        md.instances.values().any(|i| i.parent == Some(p)),
        "o componente segue em P"
    );
}

#[test]
fn j11_componente_oculto_em_p_nao_recusa_e_segue_em_p() {
    let (mut m, p) = duas_encostadas();
    let c = modelo_livre::casos::componente_no_grupo(&mut m, p, v(5.0, 0.0, 0.0));
    m.operar(None, |x| {
        x.instances.get_mut(&c).expect("componente").hidden = true;
        Ok(())
    })
    .expect("componente oculto");
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert!(
        s.juntar_livres(),
        "o Juntar une as duas, com o componente oculto em P; deu: {}",
        s.mensagem()
    );
    let depois = modelo_do(&s, id);
    assert!(
        depois
            .modelo()
            .instances
            .get(&c)
            .is_some_and(|i| i.parent == Some(p)),
        "o componente segue em P"
    );
}

#[test]
fn j10_linha_solta_presa_a_peca_de_p_recusa_sem_passo() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(0.6, 0.0, 0.0));
    agrupar_em(&mut m, &[a, b]);
    // Linha do grupo de A apoiada no topo dela (z 0,6 m): é a linha presa do j14 do núcleo. Uma linha que está direto
    // em P, e não no grupo da peça, não a prende (j9).
    desenho::desenhar_linha(&mut m, Some(a), v(0.2, 0.2, 0.6), v(0.4, 0.2, 0.6), None)
        .expect("linha presa em A");
    let (mut s, id) = sessao_com_chave(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    let antes = assinatura(&s, id);
    assert!(!s.juntar_livres(), "linha solta presa não junta");
    assert_eq!(
        s.mensagem(),
        modelo_livre::juntar::ErroJuntar::LinhaSolta.to_string()
    );
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
    assert!(s.desfazer().is_none(), "sem passo");
}

// ----- Desagrupar com grupo aberto (d1 a d5) -----

#[test]
fn d1_tirar_uma_peca_do_grupo_aberto_deixa_as_outras_e_desfaz_de_uma_vez() {
    let (m, p) = tres_afastadas();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.desagrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "1 peça saiu do grupo.");
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
    assert_eq!(pecas_de(&s, id, p), 2, "P fica com duas");
    assert!(escolha(&s).is_empty(), "a escolha sai");
    assert!(s.desfazer().is_some(), "um passo");
    assert_eq!(assinatura(&s, id), antes, "desfazer devolve as três em P");
    assert_eq!(pecas_de(&s, id, p), 3, "as três de volta");
    assert!(s.desfazer().is_none(), "só um passo");
}

#[test]
fn d2_tirar_todas_as_pecas_do_grupo_aberto_fecha_e_desfaz_p() {
    let (m, p) = tres_afastadas();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    s.desagrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "3 peças saíram do grupo.");
    assert_eq!(s.grupo_em_edicao(), None, "P sumiu e o grupo fecha");
    assert!(
        !modelo_do(&s, id).modelo().groups.contains_key(&p),
        "P foi desfeito"
    );
    assert!(s.desfazer().is_some(), "um passo");
    assert_eq!(assinatura(&s, id), antes, "desfazer devolve o modelo");
    assert_eq!(pecas_de(&s, id, p), 3, "P de volta com três peças");
    assert_eq!(s.grupo_em_edicao(), None, "P de volta e fechado");
    assert!(s.desfazer().is_none(), "só um passo");
}

#[test]
fn d6_tirar_a_unica_peca_de_p_com_linha_solta_fecha_p_e_a_frase_fica() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a]);
    desenho::desenhar_linha(&mut m, Some(p), v(2.0, 2.0, 0.0), v(2.3, 2.0, 0.0), None)
        .expect("linha solta em P");
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.desagrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "1 peça saiu do grupo.");
    assert_eq!(s.grupo_em_edicao(), None, "P sumiu e o grupo fecha");
    assert!(escolha(&s).is_empty(), "a escolha sai");
    assert!(s.desfazer().is_some(), "um passo");
    assert_eq!(assinatura(&s, id), antes, "desfazer devolve P");
    assert!(s.desfazer().is_none(), "só um passo");
}

#[test]
fn d3_sem_peca_escolhida_no_grupo_aberto_avisa_e_nada_muda() {
    let (m, p) = tres_afastadas();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    s.desagrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), FRASE_ESCOLHA_TIRAR);
    assert_eq!(s.grupo_em_edicao(), Some(p), "P segue aberto");
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
    assert!(s.desfazer().is_none(), "sem passo");
}

#[test]
fn d4_peca_que_encosta_em_outra_de_p_continua_separada_e_avisa_o_juntar() {
    let (m, p) = duas_encostadas();
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.desagrupar_escolhidos_livres();
    assert_eq!(
        s.mensagem(),
        "1 peça saiu do grupo. 1 peça encosta em outra e continua separada. Para unir, use o Juntar."
    );
    assert_eq!(pecas_de(&s, id, p), 1, "A saiu de P e B ficou");
    assert!(s.desfazer().is_some(), "um passo");
    assert_eq!(assinatura(&s, id), antes, "desfazer devolve o modelo");
    assert!(s.desfazer().is_none(), "só um passo");
}

#[test]
fn d5_peca_bloqueada_escolhida_no_grupo_aberto_recusa_sem_passo() {
    let (mut m, p) = duas_encostadas();
    let a = *m
        .modelo()
        .groups
        .keys()
        .find(|g| **g != p)
        .expect("uma peça");
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("a").locked = true;
        Ok(())
    })
    .expect("bloqueia a");
    let (mut s, id) = sessao_com_chave(&m);
    s.abrir_grupo(p);
    let antes = assinatura(&s, id);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.desagrupar_escolhidos_livres();
    // A peça bloqueada está dentro de P: `tirar_do_grupo` recusa com a frase de peça bloqueada no grupo (G6, correção 1).
    assert_eq!(s.mensagem(), FRASE_BLOQUEADA);
    assert_eq!(assinatura(&s, id), antes, "modelo igual");
    assert!(s.desfazer().is_none(), "sem passo");
}
