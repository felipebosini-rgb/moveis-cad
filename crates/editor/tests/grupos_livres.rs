//! Agrupar, desagrupar e escolher o grupo pelo clique na sessão (contrato 2E-6b): os casos S1 a S9.
//! Caixas de 600 mm, inventadas. A geometria é em metros; a tela, em mm.

use std::collections::{BTreeMap, BTreeSet};

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};
use editor::fita::EixoMundo;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::grupos::{GruposDoUsuario, expandir_grupo};
use modelo_livre::{AlvoRef, DVec3, ModeloLivre, de_geometria, desenho, para_geometria, puxar};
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

/// Uma caixa de 600 mm no ponto `o`, solta na raiz (o mesmo jeito de `caixa_solta` em `mover_livre.rs`).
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

/// Uma caixa de 600 mm como grupo automático (peça): as faces dela, postas num grupo na raiz. Devolve o id do grupo.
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

/// Duas peças separadas: uma em x 0 e outra em x 2 (metros), cada uma no próprio grupo automático.
fn duas_pecas_separadas() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    peca(&mut m, v(0.0, 0.0, 0.0));
    peca(&mut m, v(2.0, 0.0, 0.0));
    m
}

/// As duas peças separadas, já dentro de um grupo do usuário. Devolve também o id desse grupo.
fn modelo_com_um_grupo_com_id() -> (ModeloLivre, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    (m, p)
}

fn modelo_com_um_grupo() -> ModeloLivre {
    modelo_com_um_grupo_com_id().0
}

/// Sessão com o modelo `m` em edição (como `sessao` de `copiar_livre.rs`, sem giro e sem cota).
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
fn clicar(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3, mods: Modificadores) {
    let pos = pixel_do_ponto(s, id, p);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(pos.0, pos.1);
    s.clicar_na_edicao_livre(pos, mods, 1);
}

/// Vértices, arestas, faces e grupos do objeto, e o volume (metros cúbicos): o que um passo muda.
fn estado(s: &Sessao, id: Id<ObjetoLivre>) -> String {
    let o = s.projeto().modelos_livres().obter(id).unwrap();
    let m = de_geometria(&o.geometria).unwrap().0;
    let md = m.modelo();
    let mut volume = 0.0;
    for f in md.faces.values() {
        let p: Vec<DVec3> = f.outer.iter().map(|i| md.vertices[i].p).collect();
        for k in 1..p.len() - 1 {
            volume += p[0].dot(p[k].cross(p[k + 1])) / 6.0;
        }
    }
    format!(
        "{}/{}/{} g{} vol {:.6}",
        md.vertices.len(),
        md.edges.len(),
        md.faces.len(),
        md.groups.len(),
        volume
    )
}

/// Confere a linha do grupo e o botão Agrupar do painel.
fn conferir_painel(s: &Sessao, esperado: Option<&str>, pode_agrupar: bool, caso: &str) {
    let p = s.painel_da_escolha().expect("o modo está aberto");
    let grupo = p.grupo.as_ref().map(|g| g.texto.as_str());
    assert_eq!(grupo, esperado, "{caso}: linha do grupo");
    assert_eq!(p.pode_agrupar, pode_agrupar, "{caso}: pode agrupar");
}

/// A escolha é um grupo do usuário só, e esse grupo tem as 12 faces das duas caixas. Devolve o id do grupo.
fn grupo_inteiro_na_escolha(s: &Sessao, id: Id<ObjetoLivre>) -> u32 {
    let escolha = s.escolhidos_livres();
    let [AlvoRef::Grupo(p)] = escolha.as_slice() else {
        panic!("a escolha é um grupo só: {escolha:?}");
    };
    let md = modelo_do(s, id);
    let faces = expandir_grupo(md.modelo(), *p)
        .iter()
        .filter(|a| matches!(a, AlvoRef::Face(_)))
        .count();
    assert_eq!(faces, 12, "o grupo tem as 12 faces");
    *p
}

#[test]
fn s1_agrupar_duas_pecas_separadas_e_um_passo_de_historico() {
    let (mut s, id) = sessao_com(&duas_pecas_separadas());
    let antes = estado(&s, id);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    assert_eq!(s.escolhidos_livres().len(), 2, "duas faces escolhidas");
    s.agrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "Grupo criado com 2 peças inteiras.");
    grupo_inteiro_na_escolha(&s, id);
    let depois = estado(&s, id);
    assert_ne!(depois, antes, "agrupar muda o modelo");
    assert!(s.desfazer().is_some(), "agrupar é um passo");
    assert_eq!(estado(&s, id), antes, "desfazer volta ao modelo de antes");
    assert!(s.refazer().is_some(), "refazer existe");
    assert_eq!(estado(&s, id), depois, "refazer refaz o agrupar");
}

#[test]
fn s2_um_clique_numa_face_escolhe_o_grupo_inteiro_e_nao_cria_passo() {
    let (mut s, id) = sessao_com(&modelo_com_um_grupo());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    grupo_inteiro_na_escolha(&s, id);
    assert!(s.desfazer().is_none(), "escolher não é passo de histórico");
}

#[test]
fn s6_agrupar_sem_escolha_avisa_e_nao_cria_passo() {
    let (mut s, _) = sessao_com(&duas_pecas_separadas());
    s.agrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "Escolha uma peça para agrupar.");
    assert!(s.desfazer().is_none());
}

#[test]
fn s6_desagrupar_sem_escolha_avisa_e_nao_cria_passo() {
    let (mut s, _) = sessao_com(&duas_pecas_separadas());
    s.desagrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "Escolha um grupo para desagrupar.");
    assert!(s.desfazer().is_none());
}

#[test]
fn s6_agrupar_um_grupo_que_ja_e_inteiro_diz_ja_e_um_grupo() {
    let (mut s, id) = sessao_com(&modelo_com_um_grupo());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.agrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "Já é um grupo.");
    assert!(s.desfazer().is_none(), "a recusa não cria passo");
}

#[test]
fn s6_so_uma_linha_solta_escolhida_avisa_que_falta_peca() {
    let mut m = duas_pecas_separadas();
    desenho::desenhar_linha(&mut m, None, v(4.0, 0.0, 0.0), v(5.0, 0.0, 0.0), None)
        .expect("linha solta");
    let (mut s, id) = sessao_com(&m);
    clicar(&mut s, id, v(4.5, 0.0, 0.0), Modificadores::default());
    assert_eq!(s.escolhidos_livres().len(), 1, "a linha escolhida");
    s.agrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "Escolha uma peça para agrupar.");
    assert!(s.desfazer().is_none());
}

#[test]
fn s6_desagrupar_com_escolha_sem_grupo_avisa() {
    let (mut s, id) = sessao_com(&duas_pecas_separadas());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.desagrupar_escolhidos_livres();
    assert_eq!(s.mensagem(), "Escolha um grupo para desagrupar.");
    assert!(s.desfazer().is_none());
}

#[test]
fn s6_desagrupar_duas_pecas_encostadas_diz_que_continuam_separadas() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(0.6, 0.0, 0.0));
    agrupar_em(&mut m, &[a, b]);
    let (mut s, id) = sessao_com(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.desagrupar_escolhidos_livres();
    assert_eq!(
        s.mensagem(),
        "Grupo desfeito. 2 peças encostam em outras e continuam separadas. Para unir, use o Juntar."
    );
    assert!(s.escolhidos_livres().is_empty(), "a escolha fica vazia");
}

#[test]
fn s7_com_pegada_do_mover_em_andamento_agrupar_nao_faz_nada() {
    let (mut s, id) = sessao_com(&duas_pecas_separadas());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    let escolha = s.escolhidos_livres();
    let antes = estado(&s, id);
    s.definir_ferramenta(Ferramenta::Mover);
    let pos = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap();
    s.fita_mover(pos.0, pos.1);
    s.clicar_em(cid, pos.0, pos.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a pegada do Mover começou");
    assert!(
        s.status().contains("destino"),
        "o rodapé pede o destino: {}",
        s.status()
    );
    let mensagem = s.mensagem().to_owned();
    s.agrupar_escolhidos_livres();
    assert_eq!(estado(&s, id), antes, "o modelo não muda");
    assert_eq!(s.escolhidos_livres(), escolha, "a escolha não muda");
    assert_eq!(s.mensagem(), mensagem, "nenhuma mensagem nova");
    assert!(s.desfazer().is_none(), "nenhum passo");
}

/// S10: com o Puxar ativo, a frase do Agrupar fica no rodapé depois do movimento do cursor, como a do Juntar.
#[test]
fn s10_com_o_puxar_ativo_a_frase_do_agrupar_fica_depois_do_cursor() {
    let (mut s, id) = sessao_com(&duas_pecas_separadas());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    s.definir_ferramenta(Ferramenta::Puxar);
    let perto = pixel_do_ponto(&mut s, id, v(1.0, 0.0, 0.0));
    s.fita_mover(perto.0, perto.1);
    s.agrupar_escolhidos_livres();
    assert!(
        s.mensagem().contains("Grupo criado"),
        "a mensagem: {}",
        s.mensagem()
    );
    let _ = s.marca_da_edicao_livre();
    let outro = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.0));
    s.fita_mover(outro.0, outro.1);
    assert!(
        s.status().contains("Grupo criado"),
        "o movimento do cursor apagou a frase: {}",
        s.status()
    );
}

#[test]
fn s9_painel_do_grupo_nos_casos_da_escolha() {
    // P1 com duas peças (x 0 e x 2), P2 com uma (x 4) e uma caixa solta (x 6).
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p1 = agrupar_em(&mut m, &[a, c]);
    let b = peca(&mut m, v(4.0, 0.0, 0.0));
    agrupar_em(&mut m, &[b]);
    caixa_solta(&mut m, v(6.0, 0.0, 0.0));
    let (mut s, id) = sessao_com(&m);
    conferir_painel(&s, None, false, "nada escolhido");
    clicar(&mut s, id, v(6.3, 0.3, 0.6), Modificadores::default());
    conferir_painel(&s, None, true, "uma face solta");
    // Com P1 fechado, uma face de P1 escolhe o grupo inteiro: não tem o que agrupar.
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    conferir_painel(
        &s,
        Some("Grupo: 2 peças"),
        false,
        "uma face de P1 com P1 fechado",
    );
    // Com P1 aberto, a face é só a face: sem linha de grupo, e o painel mostra o grupo aberto.
    s.abrir_grupo_escolhido();
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    conferir_painel(&s, None, false, "uma face de P1 com P1 aberto");
    assert_eq!(
        s.painel_da_escolha()
            .expect("o modo está aberto")
            .aberto
            .as_deref(),
        Some("Grupo aberto: 2 peças"),
        "P1 aberto: a linha do grupo aberto"
    );
    s.fechar_grupo();
    // P1 inteiro: o clique já escolhe o grupo.
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    conferir_painel(&s, Some("Grupo: 2 peças"), false, "P1 inteiro");
    // P1 inteiro e um vértice dele (Ctrl): o canto de P1 não acrescenta nada.
    clicar(&mut s, id, v(0.0, 0.0, 0.6), ctrl());
    assert_eq!(
        s.escolhidos_livres(),
        vec![AlvoRef::Grupo(p1)],
        "o Ctrl num canto de P1 não acrescenta nada"
    );
    conferir_painel(
        &s,
        Some("Grupo: 2 peças"),
        false,
        "P1 inteiro e um vértice dele",
    );
    clicar(&mut s, id, v(6.3, 0.3, 0.6), ctrl());
    conferir_painel(&s, Some("Na escolha: 1 grupo"), true, "P1 e solta");
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(4.3, 0.3, 0.6), ctrl());
    conferir_painel(&s, Some("Na escolha: 2 grupos"), true, "dois grupos");
}

// ----- sentada 2: copiar o grupo inteiro (S3)

/// Digita `texto` no rodapé, letra por letra.
fn digitar(s: &mut Sessao, texto: &str) {
    for c in texto.chars() {
        s.fita_digitar(c);
    }
}

/// Com o Mover, pega o canto (0; 0; 0,6) do que está escolhido e anda `mm` em X: a trava em X, a direção pelo mouse e a
/// distância digitada com Enter (como em `copiar_livre.rs`, prova 9). A cópia, se ligada antes, vale aqui também.
fn mover_em_x(s: &mut Sessao, id: Id<ObjetoLivre>, mm: &str) {
    let canto = pixel_do_ponto(s, id, v(0.0, 0.0, 0.6));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(canto.0, canto.1);
    s.clicar_em(0, canto.0, canto.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a partida não foi marcada");
    s.alternar_trava_na_edicao(EixoMundo::X);
    let destino = pixel_do_ponto(s, id, v(0.5, 0.0, 0.6));
    s.fita_mover(destino.0, destino.1);
    digitar(s, mm);
    s.enter_do_rodape();
}

/// Quantas peças tem cada grupo do usuário do modelo, em ordem (o que o painel conta).
fn pecas_dos_grupos(m: &ModeloLivre) -> Vec<usize> {
    GruposDoUsuario::de_modelo(m.modelo())
        .iter()
        .map(|g| g.numero_de_pecas())
        .collect()
}

/// O modelo do objeto, como o núcleo o tem agora.
fn modelo_do(s: &Sessao, id: Id<ObjetoLivre>) -> ModeloLivre {
    let o = s.projeto().modelos_livres().obter(id).unwrap();
    de_geometria(&o.geometria).unwrap().0
}

/// Cada face do modelo, pelo id, com as posições (metros) dos vértices do contorno.
fn faces_em_metros(m: &ModeloLivre) -> BTreeMap<u32, Vec<DVec3>> {
    let md = m.modelo();
    md.faces
        .iter()
        .map(|(id, f)| (*id, f.outer.iter().map(|i| md.vertices[i].p).collect()))
        .collect()
}

#[test]
fn s3_copiar_o_grupo_todo_pela_caixa_do_rodape_faz_dois_grupos_de_duas_pecas() {
    let (mut s, id) = sessao_com(&duas_pecas_separadas());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    s.agrupar_escolhidos_livres();
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    grupo_inteiro_na_escolha(&s, id);
    let antes = faces_em_metros(&modelo_do(&s, id));
    s.definir_ferramenta(Ferramenta::Mover);
    s.alternar_copia_livre();
    mover_em_x(&mut s, id, "1000");
    assert_eq!(s.mensagem(), "Copiado a 1000 mm.");
    let depois = faces_em_metros(&modelo_do(&s, id));
    for (face, pontos) in &antes {
        assert_eq!(
            depois.get(face),
            Some(pontos),
            "a face {face} original ficou igual"
        );
    }
    assert_eq!(
        pecas_dos_grupos(&modelo_do(&s, id)),
        vec![2, 2],
        "dois grupos com duas peças cada"
    );
}

#[test]
fn s3_copiar_so_as_seis_faces_de_uma_peca_fica_no_grupo_com_tres_pecas() {
    let (m, p) = modelo_com_um_grupo_com_id();
    let (mut s, id) = sessao_com(&m);
    s.abrir_grupo(p);
    // A peça da esquerda, toda: três cliques no topo, como a caixa de prova do `copiar_livre.rs`.
    let topo = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(topo.0, topo.1);
    for k in 1..=3 {
        s.clicar_na_edicao_livre(topo, Modificadores::default(), k);
    }
    let faces = s
        .escolhidos_livres()
        .iter()
        .filter(|a| matches!(a, AlvoRef::Face(_)))
        .count();
    assert_eq!(faces, 6, "as seis faces da peça");
    s.definir_ferramenta(Ferramenta::Mover);
    s.alternar_copia_livre();
    mover_em_x(&mut s, id, "1000");
    assert_eq!(
        pecas_dos_grupos(&modelo_do(&s, id)),
        vec![3],
        "continua um grupo do usuário só, com três peças"
    );
}

#[test]
fn s4_mover_o_grupo_todo_500_mm_segue_as_duas_pecas() {
    let (mut s, id) = sessao_com(&modelo_com_um_grupo());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    grupo_inteiro_na_escolha(&s, id);
    mover_em_x(&mut s, id, "500");
    let m = modelo_do(&s, id);
    assert_eq!(
        pecas_dos_grupos(&m),
        vec![2],
        "o grupo segue com duas peças"
    );
    let pontos: Vec<DVec3> = faces_em_metros(&m).into_values().flatten().collect();
    let minimo = pontos.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    let maximo = pontos.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    assert!(
        (minimo - 0.5).abs() < 1e-9,
        "a peça da esquerda foi a 0,5 m: {minimo}"
    );
    assert!(
        (maximo - 3.1).abs() < 1e-9,
        "a peça da direita foi a 3,1 m: {maximo}"
    );
}

/// S5 (decisão do gerente sobre o S5): duas caixas encostadas, em x 0 e x 600 mm, num grupo. Puxa 200 mm o topo da
/// primeira pela sessão: não é recusado, o grupo continua com duas peças, a segunda fica igual e desfazer volta.
#[test]
fn s5_puxar_o_topo_de_uma_peca_do_grupo_nao_e_recusado() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let antes_da_segunda: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    let c = peca(&mut m, v(0.6, 0.0, 0.0));
    let faces_da_segunda: BTreeSet<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes_da_segunda.contains(f))
        .collect();
    let p = agrupar_em(&mut m, &[a, c]);
    let (mut s, id) = sessao_com(&m);
    let antes = faces_em_metros(&modelo_do(&s, id));
    let estado_antes = estado(&s, id);
    assert_eq!(
        pecas_dos_grupos(&modelo_do(&s, id)),
        vec![2],
        "um grupo com duas peças"
    );
    assert!(
        faces_da_segunda.iter().all(|f| antes.contains_key(f)),
        "as faces da segunda peça estão na sessão"
    );
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap();
    // Com o grupo fechado, o Puxar recusa o clique e avisa; depois abre o grupo e puxa.
    let pos = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
    s.definir_ferramenta(Ferramenta::Puxar);
    s.fita_mover(pos.0, pos.1);
    s.clicar_em(cid, pos.0, pos.1, Modificadores::default());
    assert_eq!(
        s.mensagem(),
        "Grupo fechado: com Selecionar, duplo clique abre o grupo.",
        "o Puxar recusa o grupo fechado"
    );
    assert_eq!(
        faces_em_metros(&modelo_do(&s, id)),
        antes,
        "a recusa não muda o modelo"
    );
    s.abrir_grupo(p);
    let pos = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
    s.definir_ferramenta(Ferramenta::Puxar);
    s.fita_mover(pos.0, pos.1);
    s.clicar_em(cid, pos.0, pos.1, Modificadores::default());
    s.fita_definir_texto("200");
    s.enter_de_desenho();
    let depois = faces_em_metros(&modelo_do(&s, id));
    let topo = depois
        .values()
        .flatten()
        .map(|p| p.z)
        .fold(f64::MIN, f64::max);
    assert!((topo - 0.8).abs() < 1e-9, "o topo foi a 200 mm: {topo}");
    assert_eq!(
        pecas_dos_grupos(&modelo_do(&s, id)),
        vec![2],
        "o grupo continua com duas peças"
    );
    for f in &faces_da_segunda {
        assert!(depois.contains_key(f), "a face {f} existe depois");
        assert_eq!(
            depois.get(f),
            antes.get(f),
            "a segunda peça ficou igual (face {f})"
        );
    }
    assert!(s.desfazer().is_some(), "o puxar tem passo de histórico");
    assert_eq!(
        estado(&s, id),
        estado_antes,
        "desfazer volta ao modelo de antes"
    );
}

#[test]
fn s8_salvar_e_abrir_o_grupo_continua_sem_reparo() {
    let (s, id) = sessao_com(&modelo_com_um_grupo());
    let pasta = std::env::temp_dir().join(format!(
        "axiordos-2e-6b-s8-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("grupo.axarq");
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
    let (m, reparos) = de_geometria(&o.geometria).expect("abre a geometria");
    assert!(reparos.is_empty(), "sem reparo: {reparos:?}");
    assert_eq!(
        pecas_dos_grupos(&m),
        vec![2],
        "o grupo continua com as duas peças"
    );
    aberto
        .documento
        .fechar()
        .expect("fechar o documento aberto");
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn s15_painel_da_sessao_muda_com_a_escolha_e_volta_ao_mesmo() {
    // P1 com duas peças (x 0 e x 2) e uma caixa solta (x 6): o painel guardado não pode ficar velho.
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    agrupar_em(&mut m, &[a, c]);
    caixa_solta(&mut m, v(6.0, 0.0, 0.0));
    let (mut s, id) = sessao_com(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    let so_p1 = s.painel_da_escolha().expect("o modo está aberto");
    clicar(&mut s, id, v(6.3, 0.3, 0.6), ctrl());
    let com_solta = s.painel_da_escolha().expect("o modo está aberto");
    assert_ne!(com_solta, so_p1, "a escolha nova muda o painel");
    let shift = Modificadores {
        shift: true,
        ..Modificadores::default()
    };
    clicar(&mut s, id, v(6.3, 0.3, 0.6), shift);
    assert_eq!(
        s.painel_da_escolha().expect("o modo está aberto"),
        so_p1,
        "de volta à escolha de antes, o mesmo painel"
    );
}

#[test]
fn s12_juntar_duas_pecas_encostadas_agrupadas_fica_uma_peca_no_mesmo_grupo() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let b = peca(&mut m, v(0.6, 0.0, 0.0));
    let g = agrupar_em(&mut m, &[a, b]);
    let (mut s, id) = sessao_com(&m);
    // Juntar atua nas peças dentro de um grupo aberto: as duas faces são de peças diferentes.
    s.abrir_grupo(g);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(0.9, 0.3, 0.6), ctrl());
    assert_eq!(s.escolhidos_livres().len(), 2, "uma face de cada peça");
    // O Juntar também une um grupo fechado (j1 de grupo_juntar.rs); aqui, as peças dentro do grupo aberto.
    assert!(s.juntar_livres(), "o Juntar une as duas peças");
    assert_eq!(
        pecas_dos_grupos(&modelo_do(&s, id)),
        vec![1],
        "uma peça, no único grupo"
    );
}

#[test]
fn s13_desagrupar_com_uma_peca_que_encosta_em_outra_avisa_do_juntar() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    peca(&mut m, v(0.6, 0.0, 0.0));
    agrupar_em(&mut m, &[a]);
    let (mut s, id) = sessao_com(&m);
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    s.desagrupar_escolhidos_livres();
    assert_eq!(
        s.mensagem(),
        "Grupo desfeito. 1 peça encosta em outra e continua separada. Para unir, use o Juntar."
    );
}

#[test]
fn s14_com_a_trena_com_o_primeiro_ponto_agrupar_nao_muda_nada() {
    let (mut s, id) = sessao_com(&duas_pecas_separadas());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let (x, y) = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.0));
    s.fita_mover(x, y);
    s.clicar_em(0, x, y, Modificadores::default());
    let antes = estado(&s, id);
    s.agrupar_escolhidos_livres();
    assert_eq!(
        estado(&s, id),
        antes,
        "agrupar não muda o modelo com a medida começada"
    );
    assert!(s.desfazer().is_none(), "e não cria passo");
}

// ----- sentada 3: o que faltava do S1 e do S11 (copiar o grupo girado e escalado)

/// As duas peças, agrupadas e com o grupo inteiro escolhido (12 faces).
fn grupo_inteiro_escolhido() -> (Sessao, Id<ObjetoLivre>) {
    let (mut s, id) = sessao_com(&duas_pecas_separadas());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    s.agrupar_escolhidos_livres();
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    grupo_inteiro_na_escolha(&s, id);
    (s, id)
}

/// Depois da cópia do grupo: as faces originais estão iguais e há dois grupos de duas peças cada.
fn conferir_copia_do_grupo(s: &Sessao, id: Id<ObjetoLivre>, antes: &BTreeMap<u32, Vec<DVec3>>) {
    let depois = faces_em_metros(&modelo_do(s, id));
    for (face, pontos) in antes {
        assert_eq!(
            depois.get(face),
            Some(pontos),
            "a face {face} original ficou igual"
        );
    }
    assert_eq!(
        pecas_dos_grupos(&modelo_do(s, id)),
        vec![2, 2],
        "dois grupos com duas peças cada"
    );
}

/// S1 ampliado: desfeito o agrupar, a escolha só tem alvos que existem e não tem grupo; refazer devolve o grupo.
#[test]
fn s1_desfazer_e_refazer_o_agrupar_escolha_valida_e_grupo_volta() {
    let (mut s, id) = sessao_com(&duas_pecas_separadas());
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    clicar(&mut s, id, v(2.3, 0.3, 0.6), ctrl());
    s.agrupar_escolhidos_livres();
    assert!(s.desfazer().is_some(), "agrupar é um passo");
    assert!(
        s.escolhidos_livres().is_empty(),
        "o grupo desfeito sai da escolha"
    );
    // Uma face das peças separadas, para a escolha ter o que conferir.
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    assert!(!s.escolhidos_livres().is_empty(), "a escolha sobrou");
    let modelo = modelo_do(&s, id);
    let md = modelo.modelo();
    for alvo in s.escolhidos_livres() {
        let existe = match alvo {
            AlvoRef::Face(f) => md.faces.contains_key(&f),
            AlvoRef::Aresta(a) => md.edges.contains_key(&a),
            AlvoRef::Vertice(p) => md.vertices.contains_key(&p),
            AlvoRef::Grupo(g) => md.groups.contains_key(&g),
            AlvoRef::Instancia(_) => false,
        };
        assert!(existe, "a escolha tem um alvo que não existe: {alvo:?}");
    }
    let painel = s.painel_da_escolha().expect("o modo está aberto");
    assert!(
        painel.grupo.is_none(),
        "desfeito o grupo, a escolha não tem grupo"
    );
    assert!(s.refazer().is_some(), "refazer existe");
    // Depois do refazer, com a chave ligada, a escolha é o grupo que voltou, e não as peças soltas.
    assert!(
        matches!(s.escolhidos_livres().as_slice(), [AlvoRef::Grupo(_)]),
        "depois do refazer, a escolha é Grupo: {:?}",
        s.escolhidos_livres()
    );
    assert_eq!(
        pecas_dos_grupos(&modelo_do(&s, id)),
        vec![2],
        "refazer devolve o grupo com as 2 peças"
    );
    clicar(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::default());
    conferir_painel(
        &s,
        Some("Grupo: 2 peças"),
        false,
        "depois de refazer, um clique no grupo",
    );
}

/// S11a: girar o grupo inteiro 90° com a cópia ligada: dois grupos de duas peças e o original igual.
#[test]
fn s11a_girar_o_grupo_todo_com_copia_faz_dois_grupos_e_o_original_fica_igual() {
    let (mut s, id) = grupo_inteiro_escolhido();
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
    assert!(!s.copia_ligada(), "a cópia ficou ligada");
    conferir_copia_do_grupo(&s, id, &antes);
}

/// S11b: escalar o grupo inteiro por 2 com a cópia ligada: dois grupos de duas peças e o original igual.
#[test]
fn s11b_escalar_o_grupo_todo_com_copia_faz_dois_grupos_e_o_original_fica_igual() {
    let (mut s, id) = grupo_inteiro_escolhido();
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
    assert!(!s.copia_ligada(), "a cópia ficou ligada");
    conferir_copia_do_grupo(&s, id, &antes);
}

/// Clica no ponto `p` com a ferramenta que já está ativa (Girar, Escala), sem trocar para Selecionar como `clicar`.
fn clicar_na_ferramenta(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let q = pixel_do_ponto(s, id, p);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, Modificadores::default());
}
