//! Modo de edição do modelo livre pela sessão (PR 2A, item 2 e 3): duplo clique entra, escolha por clique e caixa,
//! Esc em camadas, somente leitura, bloqueios (apagar, girar, arrastar), desfazer que apaga o objeto, e a fita
//! dentro do modo. A câmera é a da sessão (enquadrada no objeto) com vista de 1000 x 800 px.

use editor::inferencia::{AlvoDaCaptura, TipoCaptura};
use editor::{ErroDecoracao, ErroEdicaoLivre, ErroModeloLivre, Ferramenta, Item, Sessao};
use modelo::{Id, ObjetoLivre};
use modelo_livre::AlvoRef;
use vista3d::ReferenciaObjeto;
use vista3d::matematica::V3;

fn sessao_com_caixa() -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().expect("inserir");
    s.enquadrar_selecao();
    (s, id)
}

fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

/// Pixel de um ponto do mundo na vista atual da sessão.
fn pixel(s: &mut Sessao, p: V3) -> (f64, f64) {
    let (w, h) = s.viewport();
    let m = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
    (x, y)
}

/// Os oito cantos da caixa do objeto, em pixels.
fn cantos_em_pixels(s: &mut Sessao, id: Id<ObjetoLivre>) -> Vec<(f64, f64)> {
    let cid = id_na_cena(s, id);
    let caixa = s.cena().objeto(cid).expect("objeto").caixa;
    let (a, b) = (caixa.min, caixa.max);
    let mut v = Vec::new();
    for x in [a[0], b[0]] {
        for y in [a[1], b[1]] {
            for z in [a[2], b[2]] {
                v.push(pixel(s, [x, y, z]));
            }
        }
    }
    v
}

/// Pixel no centro de uma face visível da caixa, longe dos cantos (o centro da caixa cai sobre um canto quando a
/// câmera olha pela diagonal, e o teste não quer um vértice).
fn centro_em_pixels(s: &mut Sessao, id: Id<ObjetoLivre>) -> (f64, f64) {
    let cid = id_na_cena(s, id);
    let caixa = s.cena().objeto(cid).expect("objeto").caixa;
    let (a, b) = (caixa.min, caixa.max);
    let olho = s.camera_vista().olho;
    let mut melhor: Option<((f64, f64), f64)> = None;
    let cantos = cantos_em_pixels(s, id);
    let meio = |i: usize| (a[i] + b[i]) / 2.0;
    let faces = [
        ([a[0], meio(1), meio(2)], [-1.0, 0.0, 0.0]),
        ([b[0], meio(1), meio(2)], [1.0, 0.0, 0.0]),
        ([meio(0), a[1], meio(2)], [0.0, -1.0, 0.0]),
        ([meio(0), b[1], meio(2)], [0.0, 1.0, 0.0]),
        ([meio(0), meio(1), a[2]], [0.0, 0.0, -1.0]),
        ([meio(0), meio(1), b[2]], [0.0, 0.0, 1.0]),
    ];
    for (c, n) in faces {
        let visivel =
            n[0] * (olho[0] - c[0]) + n[1] * (olho[1] - c[1]) + n[2] * (olho[2] - c[2]) > 0.0;
        if !visivel {
            continue;
        }
        let px = pixel(s, c);
        let longe = cantos
            .iter()
            .map(|q| ((q.0 - px.0).powi(2) + (q.1 - px.1).powi(2)).sqrt())
            .fold(f64::MAX, f64::min);
        if melhor.is_none_or(|(_, d)| longe > d) {
            melhor = Some((px, longe));
        }
    }
    let (px, longe) = melhor.expect("alguma face visível");
    assert!(
        longe > 25.0,
        "a face visível fica longe dos cantos: {longe}"
    );
    px
}

fn entrar(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let cid = id_na_cena(s, id);
    s.duplo_clique(cid);
    assert_eq!(s.editando_livre(), Some(id), "o duplo clique entra no modo");
}

#[test]
fn duplo_clique_no_modelo_livre_entra_no_modo_e_seleciona_o_objeto() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    assert!(s.selecao().contem(Item::ModeloLivre(id)));
    assert!(
        s.status().starts_with("Editando: Modelo livre."),
        "rodapé: {}",
        s.status()
    );
}

#[test]
fn entrar_escolher_e_sair_nao_mudam_o_projeto_nem_o_historico() {
    let (mut s, id) = sessao_com_caixa();
    let versao = s.versao_do_projeto();
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    assert_eq!(s.escolhidos_livres().len(), 1);
    s.esc_na_edicao_livre();
    s.esc_na_edicao_livre();
    s.esc_na_edicao_livre();
    assert_eq!(s.editando_livre(), None);
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "entrar, escolher e sair não mudam o projeto"
    );
    // O único passo de desfazer é a inserção: ele é o que sai, e o modo não criou nenhum.
    assert!(s.desfazer().is_some());
    assert!(s.projeto().modelos_livres().obter(id).is_none());
    assert!(!s.pode_desfazer(), "não sobrou passo do modo");
}

#[test]
fn clique_escolhe_uma_face_e_o_status_diz_o_que_foi_escolhido() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    let escolhidos = s.escolhidos_livres();
    assert_eq!(escolhidos.len(), 1, "{escolhidos:?}");
    assert!(matches!(escolhidos[0], AlvoRef::Face(_)), "{escolhidos:?}");
    assert!(s.status().contains("Escolhido: 1 face"), "{}", s.status());
}

#[test]
fn clique_no_vazio_limpa_e_ctrl_soma_sem_limpar() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    assert_eq!(s.escolhidos_livres().len(), 1);
    // Canto da tela, longe do objeto: nada.
    let vazio = (2.0, 2.0);
    let ctrl = editor::Modificadores {
        ctrl: true,
        ..Default::default()
    };
    s.clicar_na_edicao_livre(vazio, ctrl, 1);
    assert_eq!(s.escolhidos_livres().len(), 1, "Ctrl no vazio não limpa");
    s.clicar_na_edicao_livre(vazio, editor::Modificadores::default(), 1);
    assert!(s.escolhidos_livres().is_empty(), "clique no vazio limpa");
}

#[test]
fn duplo_e_triplo_clique_levam_o_que_esta_ligado() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    let um = s.escolhidos_livres().len();
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 2);
    let dois = s.escolhidos_livres().len();
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 3);
    let tres = s.escolhidos_livres().len();
    assert_eq!(um, 1);
    assert!(dois > um, "duplo clique leva o ligado: {um} -> {dois}");
    assert!(
        tres >= dois,
        "triplo clique não tira nada: {dois} -> {tres}"
    );
}

#[test]
fn caixa_da_esquerda_para_a_direita_pega_o_inteiro_e_fora_dela_nada() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let cantos = cantos_em_pixels(&mut s, id);
    let x0 = cantos.iter().map(|p| p.0).fold(f64::MAX, f64::min) - 60.0;
    let x1 = cantos.iter().map(|p| p.0).fold(f64::MIN, f64::max) + 60.0;
    let y0 = cantos.iter().map(|p| p.1).fold(f64::MAX, f64::min) - 60.0;
    let y1 = cantos.iter().map(|p| p.1).fold(f64::MIN, f64::max) + 60.0;
    s.selecionar_caixa_na_edicao((x0, y0), (x1, y1), editor::Modificadores::default());
    let e = s.escolhidos_livres();
    let faces = e.iter().filter(|a| matches!(a, AlvoRef::Face(_))).count();
    let arestas = e.iter().filter(|a| matches!(a, AlvoRef::Aresta(_))).count();
    let pontas = e
        .iter()
        .filter(|a| matches!(a, AlvoRef::Vertice(_)))
        .count();
    assert_eq!(faces, 6, "as seis faces da caixa: {e:?}");
    assert_eq!(arestas, 12, "as doze arestas: {e:?}");
    assert_eq!(pontas, 8, "os oito cantos: {e:?}");

    // Caixa sobre o canto da tela, sem nada dentro: esvazia a escolha (sem modificador).
    s.selecionar_caixa_na_edicao((2.0, 2.0), (10.0, 10.0), editor::Modificadores::default());
    assert!(s.escolhidos_livres().is_empty());
}

#[test]
fn caixa_da_direita_para_a_esquerda_pega_o_que_toca() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let cantos = cantos_em_pixels(&mut s, id);
    // Uma caixa pequena no canto da frente: da esquerda para a direita pega só o que está inteiro dentro (o
    // vértice); da direita para a esquerda pega também as arestas e faces que encostam nela.
    let (cx, cy) = cantos[0];
    s.selecionar_caixa_na_edicao(
        (cx - 3.0, cy - 3.0),
        (cx + 3.0, cy + 3.0),
        editor::Modificadores::default(),
    );
    let janela = s.escolhidos_livres();
    assert!(
        !janela.is_empty() && janela.iter().all(|a| matches!(a, AlvoRef::Vertice(_))),
        "da esquerda para a direita: só pontas inteiras dentro: {janela:?}"
    );
    s.selecionar_caixa_na_edicao(
        (cx + 3.0, cy + 3.0),
        (cx - 3.0, cy - 3.0),
        editor::Modificadores::default(),
    );
    let toca = s.escolhidos_livres();
    assert!(
        toca.iter()
            .any(|a| matches!(a, AlvoRef::Aresta(_) | AlvoRef::Face(_))),
        "da direita para a esquerda: também o que toca: {toca:?}"
    );
    assert!(toca.len() > janela.len(), "{janela:?} vs {toca:?}");
}

#[test]
fn esc_sai_em_camadas_escolha_depois_modo() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    s.esc_na_edicao_livre();
    assert!(
        s.escolhidos_livres().is_empty(),
        "primeiro Esc limpa a escolha"
    );
    assert_eq!(s.editando_livre(), Some(id), "ainda no modo");
    s.esc_na_edicao_livre();
    assert_eq!(s.editando_livre(), None, "o segundo Esc sai");
    assert!(
        s.selecao().contem(Item::ModeloLivre(id)),
        "o objeto fica selecionado"
    );
}

#[test]
fn esc_da_fita_com_ponto_em_andamento_cancela_o_ponto_antes_de_sair_da_fita() {
    let (mut s, id) = sessao_com_caixa();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    s.entrar_na_edicao_livre(id).expect("entrar");
    let p1 = centro_em_pixels(&mut s, id);
    s.fita_mover(p1.0, p1.1);
    s.clicar_em(0, p1.0, p1.1, editor::Modificadores::default());
    assert!(s.status().contains("segundo ponto"), "{}", s.status());
    s.esc_na_edicao_livre();
    assert!(s.status().contains("primeiro ponto"), "{}", s.status());
    assert_eq!(s.editando_livre(), Some(id), "o Esc cancela só o ponto");
    s.esc_na_edicao_livre();
    assert_eq!(
        s.ferramenta(),
        Ferramenta::Selecionar,
        "o segundo Esc sai da fita"
    );
    assert_eq!(s.editando_livre(), Some(id));
    s.esc_na_edicao_livre();
    assert_eq!(s.editando_livre(), None);
}

#[test]
fn medida_em_andamento_no_modo_desenha_a_linha_e_a_trava_pinta_na_cor_do_eixo() {
    use editor::fita::EixoMundo;
    let (mut s, id) = sessao_com_caixa();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    s.entrar_na_edicao_livre(id).expect("entrar");
    assert!(
        s.linha_da_medida_livre().is_none(),
        "sem ponto inicial não há linha"
    );
    let p1 = centro_em_pixels(&mut s, id);
    s.fita_mover(p1.0, p1.1);
    s.clicar_em(0, p1.0, p1.1, editor::Modificadores::default());
    let p2 = (p1.0 + 120.0, p1.1 + 40.0);
    s.fita_mover(p2.0, p2.1);
    let livre = s
        .linha_da_medida_livre()
        .expect("a linha da medida em andamento");
    assert_eq!(livre.cor, [20, 90, 220, 255], "sem trava, a cor da fita");
    let fim = s.marca_da_edicao_livre().expect("marca").0.ponto;
    assert_eq!(
        livre.b, fim,
        "a linha vai até o ponto capturado, onde está a marca"
    );
    assert!(
        s.anotacoes()
            .iter()
            .any(|l| l.cor == livre.cor && l.a == livre.a && l.b == livre.b)
    );

    s.alternar_trava_na_edicao(EixoMundo::X);
    s.fita_mover(p2.0 + 30.0, p2.1 + 5.0);
    let travada = s.linha_da_medida_livre().expect("a linha com a trava");
    assert_eq!(
        travada.cor,
        EixoMundo::X.cor(),
        "com a trava X, a linha sai vermelha"
    );
    assert_eq!(travada.a, livre.a, "o ponto inicial é o mesmo");
    assert!(
        (travada.b[1] - travada.a[1]).abs() < 1e-6 && (travada.b[2] - travada.a[2]).abs() < 1e-6,
        "a linha travada em X anda só no eixo X: {:?} -> {:?}",
        travada.a,
        travada.b
    );
    assert!(
        s.anotacoes()
            .iter()
            .any(|l| l.cor == EixoMundo::X.cor() && l.a == travada.a && l.b == travada.b),
        "a linha da trava vai para as anotações"
    );

    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(
        s.linha_da_medida_livre().is_none(),
        "com Selecionar não há linha da fita"
    );
}

#[test]
fn medida_digitada_na_edicao_sai_exata_na_direcao_do_cursor() {
    let (mut s, id) = sessao_com_caixa();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    s.entrar_na_edicao_livre(id).expect("entrar");
    let p1 = centro_em_pixels(&mut s, id);
    s.fita_mover(p1.0, p1.1);
    s.clicar_em(0, p1.0, p1.1, editor::Modificadores::default());
    let p2 = (p1.0 + 120.0, p1.1 + 40.0);
    s.fita_mover(p2.0, p2.1);
    s.fita_definir_texto("1234,5");
    let m = s.fita_enter().expect("a medida digitada");
    assert!(m.digitada);
    assert!((m.distancia - 1234.5).abs() < 1e-9, "{}", m.distancia);
    assert!((vista3d::matematica::distancia(m.inicio, m.fim) - 1234.5).abs() < 1e-9);
}

#[test]
fn somente_leitura_deixa_entrar_e_escolher_mas_nao_apagar_nem_mover() {
    let (mut s, id) = sessao_com_caixa();
    s.definir_somente_leitura(true);
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    assert_eq!(s.escolhidos_livres().len(), 1, "a escolha funciona");
    assert!(matches!(
        s.apagar_modelo_livre(id),
        Err(ErroModeloLivre::SomenteLeitura)
    ));
    assert!(matches!(
        s.posicionar_modelo_livre(id, 0.0, 0.0, 0.0, 0.0),
        Err(ErroDecoracao::SomenteLeitura)
    ));
}

#[test]
fn no_modo_apagar_mover_girar_e_arrastar_o_objeto_sao_recusados() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let cid = id_na_cena(&mut s, id);
    assert!(matches!(
        s.apagar_modelo_livre(id),
        Err(ErroModeloLivre::NaEdicao)
    ));
    assert!(s.projeto().modelos_livres().obter(id).is_some());
    assert!(matches!(
        s.posicionar_modelo_livre(id, 100.0, 100.0, 0.0, 0.0),
        Err(ErroDecoracao::NaEdicaoLivre)
    ));
    assert!(matches!(
        s.girar_decoracao_ativa(15.0),
        Err(ErroDecoracao::NaEdicaoLivre)
    ));
    assert!(s.alvo_arrastavel_no_id(cid).is_none());
    assert_eq!(s.editando_livre(), Some(id), "as recusas não tiram do modo");
}

#[test]
fn desfazer_que_apaga_o_objeto_sai_do_modo() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    assert!(s.desfazer().is_some(), "a inserção é o passo a desfazer");
    assert!(s.projeto().modelos_livres().obter(id).is_none());
    assert_eq!(s.editando_livre(), None, "o modo sai com o objeto");
}

#[test]
fn entrar_em_objeto_que_nao_existe_avisa_e_nao_abre() {
    let (mut s, id) = sessao_com_caixa();
    s.apagar_modelo_livre(id).expect("apagar");
    assert_eq!(
        s.entrar_na_edicao_livre(id),
        Err(ErroEdicaoLivre::Inexistente)
    );
    assert_eq!(s.editando_livre(), None);
}

#[test]
fn destaques_so_existem_com_escolha_e_face_escolhida_vira_dois_triangulos_translucidos() {
    let (mut s, id) = sessao_com_caixa();
    assert!(
        s.destaques_livres().is_empty(),
        "fora do modo não há destaque"
    );
    entrar(&mut s, id);
    assert!(
        s.destaques_livres().is_empty(),
        "no modo, sem escolha, também não"
    );
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    let d = s.destaques_livres();
    assert_eq!(d.len(), 2, "uma face do cubo são dois triângulos: {d:?}");
    assert!(
        d.iter().all(|t| t.cor[3] < 255 && t.cor[2] > t.cor[0]),
        "azul translúcido: {d:?}"
    );
    // A escolha some com o Esc, e com ela o destaque.
    s.esc_na_edicao_livre();
    assert!(s.destaques_livres().is_empty());
}

#[test]
fn ponta_escolhida_vira_uma_marca_de_dois_triangulos_e_o_corte_tira_o_que_retira() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    // A caixa inteira: 6 faces, 12 arestas e 8 pontas. Escolhidas, geram destaques de cada tipo.
    let cantos = cantos_em_pixels(&mut s, id);
    let x0 = cantos.iter().map(|p| p.0).fold(f64::MAX, f64::min) - 60.0;
    let x1 = cantos.iter().map(|p| p.0).fold(f64::MIN, f64::max) + 60.0;
    let y0 = cantos.iter().map(|p| p.1).fold(f64::MAX, f64::min) - 60.0;
    let y1 = cantos.iter().map(|p| p.1).fold(f64::MIN, f64::max) + 60.0;
    s.selecionar_caixa_na_edicao((x0, y0), (x1, y1), editor::Modificadores::default());
    let todos = s.destaques_livres();
    // 6 faces x 2 triângulos + 12 arestas x 2 triângulos + 8 pontas x 2 triângulos.
    assert_eq!(
        todos.len(),
        6 * 2 + 12 * 2 + 8 * 2,
        "um destaque por triângulo"
    );
    // Com um corte que tira a metade de cima, as faces e arestas dessa metade somem.
    s.definir_altura_corte_3d(300.0);
    s.alternar_corte_3d();
    let cortado = s.destaques_livres();
    assert!(
        cortado.len() < todos.len(),
        "o corte tira o que retira: {} -> {}",
        todos.len(),
        cortado.len()
    );
    // As faces (translúcidas, alfa 70) são cortadas: a parte que fica acende e a que sai some.
    // Caixa de 0 a 600 mm, corte em 300 mm: a parte de baixo (z <= 300) fica, a de cima sai.
    let faces_antes = todos.iter().filter(|t| t.cor[3] == 70).count();
    let faces: Vec<&vista3d::Destaque3d> = cortado.iter().filter(|t| t.cor[3] == 70).collect();
    assert_eq!(faces_antes, 12, "seis faces em dois triângulos");
    assert!(
        faces.len() >= 2,
        "a face de baixo continua acesa: {}",
        faces.len()
    );
    let zs = |t: &vista3d::Destaque3d| [t.a[2], t.b[2], t.c[2]];
    assert!(
        faces
            .iter()
            .all(|t| zs(t).iter().any(|z| *z <= 300.0 + 1e-6)),
        "nenhuma face fica só do lado removido"
    );
    assert!(
        faces.iter().all(|t| {
            let z = zs(t);
            z.iter().all(|v| *v <= 300.0 + 1e-6) || z.iter().all(|v| *v >= 300.0 - 1e-6)
        }),
        "nenhuma face atravessa o plano do corte"
    );
}

#[test]
fn caixa_tracejada_segue_o_objeto_em_edicao_e_so_existe_no_modo() {
    let (mut s, id) = sessao_com_caixa();
    let anotacoes_antes = s.anotacoes().len();
    assert!(
        s.caixa_tracejada_da_edicao().is_empty(),
        "fora do modo não há caixa tracejada"
    );
    entrar(&mut s, id);
    let linhas = s.caixa_tracejada_da_edicao();
    assert!(!linhas.is_empty(), "no modo, a caixa tracejada aparece");
    assert_eq!(
        s.anotacoes().len(),
        anotacoes_antes + linhas.len(),
        "a caixa vai para as anotações da cena"
    );
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for l in &linhas {
        for p in [l.a, l.b] {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let cid = id_na_cena(&mut s, id);
    let caixa = s.cena().objeto(cid).expect("objeto").caixa;
    for k in 0..3 {
        assert!(
            (lo[k] - caixa.min[k]).abs() < 1e-3 && (hi[k] - caixa.max[k]).abs() < 1e-3,
            "eixo {k}: a caixa tracejada vai de {} a {}, o objeto de {} a {}",
            lo[k],
            hi[k],
            caixa.min[k],
            caixa.max[k]
        );
    }
    s.sair_da_edicao_livre();
    assert!(
        s.caixa_tracejada_da_edicao().is_empty(),
        "ao sair, a caixa some"
    );
}

#[test]
fn clicar_em_outro_objeto_sai_do_modo_e_o_seleciona() {
    let (mut s, id) = sessao_com_caixa();
    let outro = s.inserir_modelo_livre().expect("segundo modelo livre");
    s.posicionar_modelo_livre(outro, 3600.0, 300.0, 0.0, 0.0)
        .expect("posicionar o segundo modelo");
    s.enquadrar_tudo();
    entrar(&mut s, id);
    let (x, y) = centro_em_pixels(&mut s, outro);
    let cid_outro = id_na_cena(&mut s, outro);
    s.clicar_em(cid_outro, x, y, editor::Modificadores::default());
    assert_eq!(
        s.editando_livre(),
        None,
        "clicar em outro objeto sai do modo"
    );
    assert!(
        s.selecao().contem(Item::ModeloLivre(outro)),
        "o outro objeto fica selecionado"
    );
    assert!(!s.selecao().contem(Item::ModeloLivre(id)));
}

fn distancia_px(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// A tipo de captura que a marca do cursor mostra para um alvo do objeto (a mesma regra da escolha do clique).
fn esperado_para(alvo: AlvoRef) -> editor::inferencia::TipoCaptura {
    use editor::inferencia::TipoCaptura;
    match alvo {
        AlvoRef::Vertice(_) => TipoCaptura::Ponta,
        AlvoRef::Aresta(_) => TipoCaptura::Aresta,
        AlvoRef::Face(_) | AlvoRef::Instancia(_) => TipoCaptura::Face,
        AlvoRef::Grupo(_) => unreachable!("a tela ainda não escolhe grupo"),
    }
}

#[test]
fn marca_da_fita_fica_em_cima_do_ponto_capturado() {
    let (mut s, id) = sessao_com_caixa();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    s.entrar_na_edicao_livre(id).expect("entrar");
    let mut pontas = 0;
    for c in cantos_em_pixels(&mut s, id) {
        s.fita_mover(c.0, c.1);
        let Some(captura) = s.captura_livre().copied() else {
            continue;
        };
        if captura.tipo != editor::inferencia::TipoCaptura::Ponta {
            continue;
        }
        let (cap, marca) = s
            .marca_da_edicao_livre()
            .expect("a marca aparece sobre a ponta capturada");
        assert_eq!(cap.tipo, captura.tipo);
        assert!(
            distancia_px(marca, c) < 1e-6,
            "a marca {marca:?} fica no pixel do cursor {c:?}, não 14 px ao lado"
        );
        pontas += 1;
    }
    assert!(pontas >= 1, "algum canto visível foi capturado como ponta");
}

#[test]
fn marca_acompanha_o_cursor_quando_a_camera_gira_e_mostra_o_que_o_clique_pega() {
    let (mut s, id) = sessao_com_caixa();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    s.entrar_na_edicao_livre(id).expect("entrar");
    let cantos = cantos_em_pixels(&mut s, id);
    let mut cursor = None;
    for c in cantos {
        s.fita_mover(c.0, c.1);
        if s.captura_livre()
            .is_some_and(|cap| cap.tipo == editor::inferencia::TipoCaptura::Ponta)
        {
            cursor = Some(c);
            break;
        }
    }
    let cursor = cursor.expect("um canto capturado como ponta");
    let azimute = s.camera().azimute + 25.0;
    s.definir_azimute_da_camera(azimute);
    // Com a câmera nova e o cursor parado, a captura refaz-se no pixel do cursor (I3): o que a marca mostra é o que o
    // clique pega. A marca fica sobre esse ponto, e o ponto fica perto do cursor.
    let (captura, depois) = s
        .marca_da_edicao_livre()
        .expect("há algo sob o cursor depois de girar");
    assert!(
        distancia_px(depois, pixel(&mut s, captura.ponto)) < 1e-6,
        "a marca fica sobre o ponto capturado com a câmera nova"
    );
    assert!(
        distancia_px(depois, cursor) <= 7.0 + 1e-6,
        "o ponto capturado fica dentro da tolerância do cursor"
    );
}

#[test]
fn selecionar_mostra_o_que_o_clique_pega_varrendo_a_tela() {
    let (mut s, id) = sessao_com_caixa();
    s.definir_ferramenta(Ferramenta::Selecionar);
    entrar(&mut s, id);
    let (w, h) = s.viewport();
    let mut com_alvo = 0;
    let mut sem_alvo = 0;
    let mut y = 4.0;
    while y < h {
        let mut x = 4.0;
        while x < w {
            let cursor = (x, y);
            if s.editando_livre().is_none() {
                entrar(&mut s, id);
            }
            s.fita_mover(x, y);
            let marca = s.captura_livre().copied();
            s.clicar_na_edicao_livre(cursor, editor::Modificadores::default(), 1);
            match marca {
                Some(cap) => {
                    let AlvoDaCaptura::DoObjeto(alvo) = cap.alvo else {
                        panic!("com Selecionar, a marca só aparece sobre alvo do objeto: {cap:?}");
                    };
                    assert_eq!(
                        cap.tipo,
                        esperado_para(alvo),
                        "a marca diz o que o clique pega em {cursor:?}"
                    );
                    assert_eq!(
                        s.escolhidos_livres(),
                        vec![alvo],
                        "o clique em {cursor:?} pega o que a marca mostra"
                    );
                    com_alvo += 1;
                }
                None => {
                    assert!(
                        s.marca_da_edicao_livre().is_none(),
                        "sem alvo, a marca some em {cursor:?}"
                    );
                    sem_alvo += 1;
                }
            }
            x += 9.0;
        }
        y += 9.0;
    }
    assert!(com_alvo > 100, "a varredura pegou alvos: {com_alvo}");
    assert!(sem_alvo > 0, "a varredura passou por fundo: {sem_alvo}");
}

#[test]
fn no_modo_o_objeto_em_edicao_nao_leva_o_contorno_so_a_caixa_tracejada() {
    let (mut s, id) = sessao_com_caixa();
    let cid = id_na_cena(&mut s, id);
    assert!(
        s.ids_destacados().contains(&cid),
        "fora do modo, o contorno aparece"
    );
    entrar(&mut s, id);
    assert!(
        !s.ids_destacados().contains(&cid),
        "no modo, o contorno laranja some: fica só a caixa tracejada"
    );
    assert!(!s.caixa_tracejada_da_edicao().is_empty());
    s.sair_da_edicao_livre();
    assert!(
        s.ids_destacados().contains(&cid),
        "ao sair, o objeto volta a ser selecionado por fora"
    );
}

#[test]
fn painel_do_modo_mostra_o_que_esta_escolhido_e_as_medidas_da_face_e_da_aresta() {
    let (mut s, id) = sessao_com_caixa();
    assert!(
        s.painel_da_escolha().is_none(),
        "fora do modo não há painel"
    );
    entrar(&mut s, id);
    let p = s.painel_da_escolha().expect("o painel do modo");
    assert_eq!(p.titulo, "Nada escolhido");
    assert!(p.linhas.is_empty());
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    let p = s.painel_da_escolha().expect("o painel do modo");
    assert_eq!(p.titulo, "Escolhido: 1 face");
    assert_eq!(p.linhas[0].0, "Área");
    assert!(p.linhas[0].1.ends_with(" m²"), "{:?}", p.linhas);
    assert_eq!(
        p.linhas
            .iter()
            .find(|(r, _)| r == "Lados")
            .map(|(_, v)| v.as_str()),
        Some("600 mm × 600 mm"),
        "a face da caixa de 600 mm é um quadrado de 600 mm: {:?}",
        p.linhas
    );
    s.sair_da_edicao_livre();
    assert!(s.painel_da_escolha().is_none(), "ao sair, o painel some");
}

#[test]
fn destaques_reusados_entre_quadros_iguais_e_refeitos_quando_muda_a_escolha_ou_a_camera() {
    use std::sync::Arc;
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    let d1 = s.destaques_livres();
    let d2 = s.destaques_livres();
    assert!(
        Arc::ptr_eq(&d1, &d2),
        "um quadro igual reusa a lista pronta"
    );
    s.definir_azimute_da_camera(s.camera().azimute + 20.0);
    let d3 = s.destaques_livres();
    assert!(!Arc::ptr_eq(&d1, &d3), "a câmera mudou: a lista refaz");
    assert_eq!(
        *d1, *d3,
        "os destaques são do mundo: a câmera nova refaz a lista e dá o mesmo conteúdo"
    );
    let d4 = s.destaques_livres();
    assert!(Arc::ptr_eq(&d3, &d4), "sem mudança, reusa de novo");
    // Ctrl soma o que está no pixel: procura um pixel que acrescente um alvo à escolha.
    let antes = s.escolhidos_livres().len();
    'achar: for x in (40..1000).step_by(40) {
        for y in (40..800).step_by(40) {
            s.clicar_na_edicao_livre(
                (f64::from(x), f64::from(y)),
                editor::Modificadores {
                    ctrl: true,
                    ..Default::default()
                },
                1,
            );
            if s.escolhidos_livres().len() != antes {
                break 'achar;
            }
        }
    }
    assert_ne!(s.escolhidos_livres().len(), antes, "a escolha cresceu");
    let d5 = s.destaques_livres();
    assert!(!Arc::ptr_eq(&d3, &d5), "a escolha mudou: a lista refaz");
}

#[test]
fn inserir_modelo_livre_inserir_decoracao_e_importar_saem_do_modo() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.inserir_modelo_livre()
        .expect("o segundo modelo livre entra");
    assert_eq!(s.editando_livre(), None, "inserir modelo livre sai do modo");

    entrar(&mut s, id);
    s.importar_decoracao(
        b"o tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n",
        "tri.obj",
        &importador::recursos::SemRecursos,
    )
    .expect("o OBJ entra como decoração");
    assert_eq!(s.editando_livre(), None, "importar sai do modo");
}

/// Catálogo mínimo para inserir um balcão sem ferragens: só os materiais que o pedido usa.
fn catalogo_so_de_materiais() -> catalogo::CatalogoDaEmpresa {
    use modelo::{Material, Medida, TipoMaterial};
    let chapa = |codigo: &str, espessura_mm: i32| Material {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    };
    let fita = Material {
        nome: "Fita branca".into(),
        codigo: "FITA-B".into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    };
    catalogo::CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", 18),
            chapa("MDF-B06", 6),
            chapa("MDF-M18", 18),
            fita,
        ],
        ..catalogo::CatalogoDaEmpresa::default()
    }
}

#[test]
fn inserir_movel_sai_do_modo_de_edicao_do_modelo_livre() {
    use editor::{PedidoDeInsercao, PontoDePartida};
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let pedido = PedidoDeInsercao {
        partida: PontoDePartida::Balcao,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: None,
        cavilha: None,
        parafuso: None,
        suporte_prateleira: None,
        dobradica: None,
        puxador: None,
        pistao: None,
        corredica: None,
        trilho: None,
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: None,
        larguras: [None; 3],
    };
    s.inserir_movel_de_partida(&pedido, &catalogo_so_de_materiais())
        .expect("o balcão entra");
    assert_eq!(s.editando_livre(), None, "inserir móvel sai do modo");
}

#[test]
fn inserir_no_canto_com_o_modelo_livre_apagado_sai_do_modo_e_um_desfazer_tira_so_o_movel() {
    use editor::{PedidoDeInsercao, PontoDePartida};
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    // Apaga o objeto inteiro com o modo aberto: o clique triplo no centro, e a caixa em volta do objeto
    // (como no teste da caixa da esquerda para a direita) para pegar tudo.
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 3);
    let cantos = cantos_em_pixels(&mut s, id);
    let x0 = cantos.iter().map(|p| p.0).fold(f64::MAX, f64::min) - 60.0;
    let x1 = cantos.iter().map(|p| p.0).fold(f64::MIN, f64::max) + 60.0;
    let y0 = cantos.iter().map(|p| p.1).fold(f64::MAX, f64::min) - 60.0;
    let y1 = cantos.iter().map(|p| p.1).fold(f64::MIN, f64::max) + 60.0;
    s.selecionar_caixa_na_edicao((x0, y0), (x1, y1), editor::Modificadores::default());
    s.apagar_escolhidos_livres();
    let geometria = |s: &Sessao| {
        s.projeto()
            .modelos_livres()
            .obter(id)
            .unwrap()
            .geometria
            .clone()
    };
    // Vazio: sem face, aresta, vértice nem instância. O grupo "Caixa" fica, como em qualquer apagar.
    let sem_pecas = |g: &modelo::GeometriaLivre| {
        ["faces", "edges", "vertices", "instances"]
            .iter()
            .all(|k| g.secoes.get(*k).is_none_or(|sec| sec.elementos() == 0))
    };
    assert_eq!(s.editando_livre(), Some(id), "apagar não sai do modo");
    assert!(sem_pecas(&geometria(&s)), "o modelo ficou vazio");
    let pedido = PedidoDeInsercao {
        partida: PontoDePartida::Balcao,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: None,
        cavilha: None,
        parafuso: None,
        suporte_prateleira: None,
        dobradica: None,
        puxador: None,
        pistao: None,
        corredica: None,
        trilho: None,
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: None,
        larguras: [None; 3],
    };
    s.inserir_primeiro_no_canto(&pedido, &catalogo_so_de_materiais(), [None; 2])
        .expect("o balcão entra");
    assert_eq!(s.editando_livre(), None, "inserir no canto sai do modo");
    // Sair do modo com o modelo vazio o tira da tabela, num passo próprio (não é o "Inserir Balcão").
    assert!(
        s.projeto().modelos_livres().obter(id).is_none(),
        "o modelo vazio saiu ao sair do modo"
    );
    assert_eq!(s.projeto().moveis().len(), 1, "o balcão entrou");
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Inserir Balcão"),
        "um desfazer só desfaz a inserção"
    );
    assert!(s.projeto().moveis().is_empty(), "o móvel saiu no desfazer");
    assert!(
        s.projeto().modelos_livres().is_empty(),
        "o modelo livre continua vazio depois do desfazer"
    );
}

/// O canto da caixa do objeto mais perto do olho (sempre visível), no mundo.
fn canto_perto_do_olho(s: &mut Sessao, id: Id<ObjetoLivre>) -> (V3, [V3; 3]) {
    let cid = id_na_cena(s, id);
    let caixa = s.cena().objeto(cid).expect("objeto").caixa;
    let olho = s.camera_vista().olho;
    let mut p = [0.0; 3];
    let mut o = [0.0; 3];
    for k in 0..3 {
        let perto_min = (olho[k] - caixa.min[k]).abs() < (olho[k] - caixa.max[k]).abs();
        p[k] = if perto_min {
            caixa.min[k]
        } else {
            caixa.max[k]
        };
        o[k] = if perto_min {
            caixa.max[k]
        } else {
            caixa.min[k]
        };
    }
    (
        p,
        [[o[0], p[1], p[2]], [p[0], o[1], p[2]], [p[0], p[1], o[2]]],
    )
}

/// Modo com a fita, o primeiro ponto marcado no canto perto do olho. Devolve o canto e os três vizinhos.
fn medida_no_canto(s: &mut Sessao, id: Id<ObjetoLivre>) -> (V3, [V3; 3]) {
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    s.entrar_na_edicao_livre(id).expect("entrar");
    let (p, viz) = canto_perto_do_olho(s, id);
    let q = pixel(s, p);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, editor::Modificadores::default());
    (p, viz)
}

#[test]
fn trava_no_vazio_responde_pela_reta_do_eixo_e_nao_pelo_piso() {
    use editor::fita::EixoMundo;
    // B2, efeito 1: travado em Z, com o cursor no vazio acima do canto, a captura é a reta do eixo (não o piso).
    let (mut s, id) = sessao_com_caixa();
    let (p, _) = medida_no_canto(&mut s, id);
    s.alternar_trava_na_edicao(EixoMundo::Z);
    let acima = [p[0], p[1], p[2] + 300.0];
    let q = pixel(&mut s, acima);
    s.fita_mover(q.0 + 4.0, q.1 + 1.0);
    let c = *s.captura_livre().expect("captura");
    assert_ne!(c.tipo, TipoCaptura::Piso, "o piso não entra com a trava");
    assert!(
        (c.ponto[0] - p[0]).abs() < 1e-6 && (c.ponto[1] - p[1]).abs() < 1e-6,
        "o ponto fica na reta do eixo Z que passa pelo ponto inicial: {:?}",
        c.ponto
    );
}

#[test]
fn trava_com_cursor_acima_mede_para_cima_e_abaixo_para_baixo() {
    use editor::fita::EixoMundo;
    // B2, efeito 2: o sentido da medida digitada vem do cursor na tela, nunca da projeção.
    for (acima, sinal) in [(true, 1.0), (false, -1.0)] {
        let (mut s, id) = sessao_com_caixa();
        let (p, _) = medida_no_canto(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let alvo = [p[0], p[1], p[2] + sinal * 300.0];
        let q = pixel(&mut s, alvo);
        s.fita_mover(q.0, q.1);
        s.fita_definir_texto("300");
        let m = s.fita_enter().expect("a medida digitada vale");
        let delta = m.fim[2] - m.inicio[2];
        assert!(
            (delta - sinal * 300.0).abs() < 1e-6,
            "cursor {} o ponto inicial: a medida de 300 vai {}",
            if acima { "acima de" } else { "abaixo de" },
            if acima { "para cima" } else { "para baixo" }
        );
    }
}

#[test]
fn trava_com_referencia_alinhada_nao_sai_do_eixo() {
    use editor::fita::EixoMundo;
    // I2: travado em X e alinhado a uma referência (o vértice de baixo, na vertical), a captura fica na reta
    // do eixo X que passa pelo ponto inicial, não na reta da referência.
    let (mut s, id) = sessao_com_caixa();
    let (p, viz) = medida_no_canto(&mut s, id);
    // A referência é o vizinho de baixo (z = 0): o cursor passa por ele e ele vira referência.
    let q_ref = pixel(&mut s, viz[2]);
    s.fita_mover(q_ref.0, q_ref.1);
    s.alternar_trava_na_edicao(EixoMundo::X);
    let alem = [viz[2][0] + 200.0, viz[2][1], viz[2][2]];
    let q = pixel(&mut s, alem);
    s.fita_mover(q.0, q.1);
    let c = *s.captura_livre().expect("captura");
    assert_ne!(
        c.tipo,
        TipoCaptura::Alinhado,
        "sem alinhado com a trava e um ponto inicial"
    );
    assert!(
        (c.ponto[1] - p[1]).abs() < 1e-6 && (c.ponto[2] - p[2]).abs() < 1e-6,
        "o ponto fica na reta X que passa pelo ponto inicial {p:?}: {:?}",
        c.ponto
    );
}

#[test]
fn trava_com_o_cursor_sobre_a_propria_face_responde_pelo_eixo_e_mede_para_cima() {
    use editor::fita::EixoMundo;
    // B2, efeito 3: travado em Z a partir do canto de cima, com o cursor sobre a face de cima do próprio objeto (que
    // contém o ponto inicial), a projeção da face na reta cai no ponto inicial. A captura é a reta do eixo, e a
    // medida de 300 digitada vai para cima (o cursor está acima do canto na tela).
    // Varredura de cursores 45 a 185 px acima do canto, sobre a face de cima (como a sonda P18, que dava 9 de 40 para
    // baixo com a regra antiga).
    for i in 0..40 {
        let (mut s, id) = sessao_com_caixa();
        let (p, _) = medida_no_canto(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let q = pixel(&mut s, p);
        let (dx, dy) = (-60.0 + (i % 8) as f64 * 17.0, -45.0 - (i / 8) as f64 * 20.0);
        s.fita_mover(q.0 + dx, q.1 + dy);
        let c = *s.captura_livre().expect("captura");
        assert_eq!(
            c.tipo,
            TipoCaptura::Eixo(EixoMundo::Z),
            "a reta do eixo, não a face ({i})"
        );
        assert!(
            (c.ponto[0] - p[0]).abs() < 1e-6 && (c.ponto[1] - p[1]).abs() < 1e-6,
            "o ponto sai do eixo Z que passa pelo canto ({i}): {:?}",
            c.ponto
        );
        s.fita_definir_texto("300");
        let m = s.fita_enter().expect("a medida digitada vale");
        assert!(
            (m.fim[2] - m.inicio[2] - 300.0).abs() < 1e-6,
            "o cursor está acima do canto na tela ({i}): a medida vai para cima, {:?} -> {:?}",
            m.inicio,
            m.fim
        );
    }
}

#[test]
fn trava_com_o_cursor_no_proprio_canto_mede_pelo_lado_da_tela() {
    use editor::fita::EixoMundo;
    // A ponta do próprio canto, travada em Z, projeta no ponto inicial: o sentido não pode sair dessa projeção
    // (sinal zero). Com o cursor 3 px abaixo do canto, a medida de 300 vai para baixo.
    let (mut s, id) = sessao_com_caixa();
    let (p, _) = medida_no_canto(&mut s, id);
    s.alternar_trava_na_edicao(EixoMundo::Z);
    let q = pixel(&mut s, p);
    s.fita_mover(q.0 + 2.0, q.1 + 3.0);
    let c = *s.captura_livre().expect("captura");
    assert_eq!(c.tipo, TipoCaptura::Ponta, "o canto é a ponta capturada");
    s.fita_definir_texto("300");
    let m = s.fita_enter().expect("a medida digitada vale");
    assert!(
        (m.fim[2] - m.inicio[2] + 300.0).abs() < 1e-6,
        "o cursor está abaixo do canto na tela: a medida vai para baixo, {:?} -> {:?}",
        m.inicio,
        m.fim
    );
}

#[test]
fn referencia_nao_muda_quando_a_captura_e_projetada_pela_trava() {
    use editor::fita::EixoMundo;
    // A referência é o vértice que o cursor passou (sem trava). Uma captura projetada pela trava não a troca: depois de
    // soltar a trava, o alinhado sai da referência de verdade.
    let (mut s, id) = sessao_com_caixa();
    let (p, viz) = medida_no_canto(&mut s, id);
    let q_ref = pixel(&mut s, viz[2]);
    s.fita_mover(q_ref.0, q_ref.1);
    s.alternar_trava_na_edicao(EixoMundo::X);
    let sobre_o_eixo = [p[0] + 100.0, p[1], p[2]];
    let q_eixo = pixel(&mut s, sobre_o_eixo);
    s.fita_mover(q_eixo.0, q_eixo.1);
    s.soltar_trava_na_edicao();
    let alem = [viz[2][0] + 200.0, viz[2][1], viz[2][2]];
    let q = pixel(&mut s, alem);
    s.fita_mover(q.0, q.1);
    let c = *s.captura_livre().expect("captura");
    assert_eq!(
        c.tipo,
        TipoCaptura::Alinhado,
        "alinhado à referência verdadeira (o vértice de baixo)"
    );
    assert!(
        (c.ponto[2] - viz[2][2]).abs() < 1e-6,
        "a reta do alinhado passa pelo vértice de baixo: {:?}",
        c.ponto
    );
}

#[test]
fn trocar_de_ferramenta_no_meio_da_medida_zera_o_ponto_e_a_trava() {
    use editor::fita::EixoMundo;
    // I8: o primeiro ponto marcado não sobrevive a uma troca de ferramenta: o clique seguinte marca um ponto novo,
    // não fecha uma guia com o ponto velho.
    let (mut s, id) = sessao_com_caixa();
    let (_, viz) = medida_no_canto(&mut s, id);
    s.alternar_trava_na_edicao(EixoMundo::Z);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    assert!(s.trava_livre().is_none(), "a trava sai com a troca");
    let q = pixel(&mut s, viz[2]);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, editor::Modificadores::default());
    assert!(
        s.guias().is_empty(),
        "nenhuma guia: o primeiro ponto é o novo"
    );
    let linha = s
        .linha_da_medida_livre()
        .expect("o novo ponto inicial tem linha");
    assert!(
        (linha.a[0] - viz[2][0]).abs() < 1e-6 && (linha.a[2] - viz[2][2]).abs() < 1e-6,
        "o ponto inicial é o último clicado, não o velho: {:?}",
        linha.a
    );
}

#[test]
fn entrar_no_modo_com_a_fita_de_fora_em_andamento_nao_leva_a_medida_para_dentro() {
    // I8: a medida em andamento da fita de fora fica de fora. Dentro do modo, não há linha presa nem ponto inicial.
    let (mut s, id) = sessao_com_caixa();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let (p, _) = canto_perto_do_olho(&mut s, id);
    let q = pixel(&mut s, p);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, editor::Modificadores::default());
    assert!(
        s.fita().ponto_inicial().is_some(),
        "a fita de fora tem um ponto inicial"
    );
    s.entrar_na_edicao_livre(id).expect("entrar");
    assert!(
        s.fita().ponto_inicial().is_none(),
        "entrar zera a fita de fora"
    );
    assert!(
        s.linha_da_medida_livre().is_none(),
        "sem ponto inicial dentro, sem linha"
    );
}

#[test]
fn desfazer_no_meio_da_medida_zera_o_ponto_a_trava_e_a_caixa() {
    use editor::fita::EixoMundo;
    // O passo a desfazer é um movimento feito antes de entrar (dentro do modo ele não se faz, ver `no_modo_...`).
    let (mut s, id) = sessao_com_caixa();
    s.posicionar_modelo_livre(id, 3000.0, 0.0, 0.0, 0.0)
        .expect("mover");
    s.enquadrar_selecao();
    let _ = medida_no_canto(&mut s, id);
    s.alternar_trava_na_edicao(EixoMundo::X);
    s.fita_digitar('5');
    s.desfazer();
    assert_eq!(
        s.editando_livre(),
        Some(id),
        "o desfazer de mover não sai do modo"
    );
    assert!(s.trava_livre().is_none(), "a trava sai com o desfazer");
    assert_eq!(
        s.caixa_de_medidas_livre(),
        Some(""),
        "a caixa de texto esvazia"
    );
    assert!(
        s.linha_da_medida_livre().is_none(),
        "sem ponto inicial, sem linha"
    );
}

#[test]
fn o_segundo_clique_no_mesmo_ponto_nao_faz_guia_de_zero_mm() {
    // M6: a medida segue com o primeiro ponto, e o rodapé pede outro ponto.
    let (mut s, id) = sessao_com_caixa();
    let (p, _) = medida_no_canto(&mut s, id);
    let q = pixel(&mut s, p);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, editor::Modificadores::default());
    assert!(s.guias().is_empty(), "sem guia de zero mm");
    assert!(
        s.linha_da_medida_livre().is_some(),
        "a medida segue com o primeiro ponto"
    );
    assert!(
        s.status().contains("outro") || s.mensagem().contains("outro"),
        "{}",
        s.status()
    );
}

#[test]
fn fechar_a_medida_solta_a_trava() {
    use editor::fita::EixoMundo;
    // M7: a trava vale para a medida que está em andamento; ao fechá-la, a próxima começa livre.
    let (mut s, id) = sessao_com_caixa();
    let (p, viz) = medida_no_canto(&mut s, id);
    s.alternar_trava_na_edicao(EixoMundo::Z);
    let alvo = [p[0], p[1], viz[2][2]];
    let q = pixel(&mut s, alvo);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, editor::Modificadores::default());
    assert_eq!(s.guias().len(), 1, "a medida fechou");
    assert!(s.trava_livre().is_none(), "fechar a medida solta a trava");
}

#[test]
fn a_direcao_de_um_eixo_a_partir_de_uma_ponta_e_eixo_e_nao_alinhado() {
    use editor::fita::EixoMundo;
    // B3: a ponta do canto é a referência e o ponto inicial ao mesmo tempo. O prolongamento do eixo X a partir dela é
    // "No eixo X", não "alinhado", e a linha sai na cor do eixo mesmo sem trava.
    let (mut s, id) = sessao_com_caixa();
    let (p, viz) = medida_no_canto(&mut s, id);
    let fora = [
        p[0] + (p[0] - viz[0][0]) * 0.5,
        p[1] + (p[1] - viz[0][1]) * 0.5,
        p[2] + (p[2] - viz[0][2]) * 0.5,
    ];
    let q = pixel(&mut s, fora);
    s.fita_mover(q.0, q.1);
    let c = *s.captura_livre().expect("captura");
    assert_eq!(
        c.tipo,
        TipoCaptura::Eixo(EixoMundo::X),
        "o eixo X, não o alinhado"
    );
    let linha = s.linha_da_medida_livre().expect("a linha da medida");
    assert_eq!(
        linha.cor,
        EixoMundo::X.cor(),
        "alinhada ao eixo X, a linha sai vermelha sem trava"
    );
}

#[test]
fn o_alinhado_a_referencia_sai_tracejado_ate_ela() {
    // B3: a captura alinhada à referência (sem trava) traz uma linha pontilhada da referência até o cursor.
    let (mut s, id) = sessao_com_caixa();
    let (_, viz) = medida_no_canto(&mut s, id);
    let q_ref = pixel(&mut s, viz[2]);
    s.fita_mover(q_ref.0, q_ref.1);
    // Do canto (o ponto inicial), o cursor vai ao alinhado: no eixo X que passa pela referência de baixo.
    let alem = [viz[2][0] + 300.0, viz[2][1], viz[2][2]];
    let q = pixel(&mut s, alem);
    s.fita_mover(q.0, q.1);
    let c = *s.captura_livre().expect("captura");
    assert_eq!(
        c.tipo,
        TipoCaptura::Alinhado,
        "alinhado à referência de baixo"
    );
    let tracos = s.linha_de_referencia_livre();
    assert!(!tracos.is_empty(), "uma linha pontilhada até a referência");
    assert!(
        tracos
            .iter()
            .any(|l| (l.a[0] - viz[2][0]).abs() < 1e-6 && (l.a[2] - viz[2][2]).abs() < 1e-6),
        "a pontilhada começa na referência"
    );
    // Os traços da referência entram nas anotações (a caixa tracejada do objeto também tem traços: a comparação é
    // pelo traço inteiro, cor e pontas).
    let anotadas = s.anotacoes();
    for t in &tracos {
        assert!(
            anotadas
                .iter()
                .any(|l| l.a == t.a && l.b == t.b && l.cor == t.cor),
            "o traço {:?} -> {:?} está nas anotações",
            t.a,
            t.b
        );
    }
}

#[test]
fn o_rodape_mostra_a_distancia_corrente_e_a_trava() {
    use editor::fita::EixoMundo;
    let (mut s, id) = sessao_com_caixa();
    let (_, viz) = medida_no_canto(&mut s, id);
    // O cursor sobre o vizinho de 600 mm (a aresta do canto).
    let q = pixel(&mut s, viz[0]);
    s.fita_mover(q.0, q.1);
    assert!(s.status().contains("Distância: 600 mm"), "{}", s.status());
    s.alternar_trava_na_edicao(EixoMundo::Z);
    assert!(
        s.status().contains("Eixo Z travado") && s.status().contains("Distância:"),
        "a trava aparece junto do próximo passo: {}",
        s.status()
    );
}

#[test]
fn shift_com_duplo_clique_na_face_soma_a_face_e_as_arestas_sobre_o_que_havia() {
    // I9: o duplo clique com Shift aplica o grupo (a face e o que está ligado a ela) sobre a seleção de antes do
    // primeiro clique da sequência. Partindo de nada, o resultado é a face e as quatro arestas dela, não só as arestas.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    let shift = editor::Modificadores {
        shift: true,
        ..Default::default()
    };
    s.clicar_na_edicao_livre(centro, shift, 1);
    s.clicar_na_edicao_livre(centro, shift, 2);
    let escolhidos = s.escolhidos_livres();
    let faces = escolhidos
        .iter()
        .filter(|a| matches!(a, AlvoRef::Face(_)))
        .count();
    let arestas = escolhidos
        .iter()
        .filter(|a| matches!(a, AlvoRef::Aresta(_)))
        .count();
    assert_eq!(faces, 1, "a face fica: {escolhidos:?}");
    assert_eq!(arestas, 4, "e as quatro arestas dela: {escolhidos:?}");
}

#[test]
fn shift_com_triplo_clique_parte_da_selecao_que_havia_antes() {
    // I9: a face que já estava escolhida sai com o triplo clique com Shift (alterna o grupo inteiro), e a outra
    // escolha de antes continua.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let centro = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre(centro, editor::Modificadores::default(), 1);
    let antes = s.escolhidos_livres();
    assert_eq!(antes.len(), 1, "uma face escolhida: {antes:?}");
    let shift = editor::Modificadores {
        shift: true,
        ..Default::default()
    };
    s.clicar_na_edicao_livre(centro, shift, 1);
    s.clicar_na_edicao_livre(centro, shift, 2);
    s.clicar_na_edicao_livre(centro, shift, 3);
    let depois = s.escolhidos_livres();
    // A seleção de antes ({a face}) alterna com o grupo do triplo (as 6 faces e as 12 arestas do objeto): sobram 5
    // faces e 12 arestas, sem a face de antes.
    let faces = depois
        .iter()
        .filter(|a| matches!(a, AlvoRef::Face(_)))
        .count();
    let arestas = depois
        .iter()
        .filter(|a| matches!(a, AlvoRef::Aresta(_)))
        .count();
    assert!(
        !depois.contains(&antes[0]),
        "a face de antes sai: {depois:?}"
    );
    assert_eq!(
        (faces, arestas),
        (5, 12),
        "o triplo alterna sobre a seleção de antes: {depois:?}"
    );
}

#[test]
fn a_tolerancia_da_ponta_segue_a_escala_da_tela() {
    // I6: 7 px são lógicos. Com 200%, a ponta se pega até 14 px físicos (7 lógicos), não 7 físicos (3,5 lógicos).
    for (escala, dentro_do_lugar) in [(1.0, true), (2.0, true)] {
        let (mut s, id) = sessao_com_caixa();
        s.definir_escala(escala);
        s.definir_viewport(1000.0 * escala, 800.0 * escala);
        s.enquadrar_selecao();
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        s.entrar_na_edicao_livre(id).expect("entrar");
        let (p, _) = canto_perto_do_olho(&mut s, id);
        let q = pixel(&mut s, p);
        let ponta_a = |s: &mut Sessao, dy_logico: f64| -> bool {
            s.fita_mover(q.0, q.1 + dy_logico * escala);
            s.captura_livre()
                .is_some_and(|c| c.tipo == TipoCaptura::Ponta)
        };
        assert!(
            ponta_a(&mut s, 6.5) == dentro_do_lugar,
            "a escala {escala}: a 6,5 px lógicos do canto a ponta se pega"
        );
        assert!(
            !ponta_a(&mut s, 7.5),
            "a escala {escala}: a 7,5 px lógicos já não se pega"
        );
    }
}

#[test]
fn a_aresta_escolhida_tem_3_px_logicos_de_largura_em_qualquer_escala() {
    // I6: o destaque da aresta escolhida tem 3 px lógicos (6 físicos a 200%), e não metade disso.
    for escala in [1.0, 2.0] {
        let (mut s, id) = sessao_com_caixa();
        s.definir_escala(escala);
        s.definir_viewport(1000.0 * escala, 800.0 * escala);
        s.enquadrar_selecao();
        entrar(&mut s, id);
        let (p, viz) = canto_perto_do_olho(&mut s, id);
        let meio = [
            (p[0] + viz[0][0]) / 2.0,
            (p[1] + viz[0][1]) / 2.0,
            (p[2] + viz[0][2]) / 2.0,
        ];
        let q = pixel(&mut s, meio);
        s.clicar_na_edicao_livre(q, editor::Modificadores::default(), 1);
        assert!(
            matches!(s.escolhidos_livres()[..], [AlvoRef::Aresta(_)]),
            "a escala {escala}: a aresta é a escolha: {:?}",
            s.escolhidos_livres()
        );
        let destaques = s.destaques_livres();
        let (w, h) = s.viewport();
        let cam = s.camera_vista();
        let largura_em = |a: V3, b: V3| {
            let (x1, y1, _) = cam.projetar(a, w, h).expect("visível");
            let (x2, y2, _) = cam.projetar(b, w, h).expect("visível");
            ((x1 - x2).powi(2) + (y1 - y2).powi(2)).sqrt()
        };
        // A faixa tem dois triângulos: (a1, a2, b1) e (a2, b2, b1). A largura de cada ponta é a distância entre as
        // duas linhas que saem dela (a1-a2 no começo; b1-b2 no fim).
        let no_comeco = largura_em(destaques[0].a, destaques[0].b);
        let no_fim = largura_em(destaques[1].b, destaques[1].c);
        for (nome, largura) in [("começo", no_comeco), ("fim", no_fim)] {
            assert!(
                (largura - 3.0 * escala).abs() < 0.5,
                "a escala {escala}: a faixa da aresta no {nome} mede {largura:.2} px físicos"
            );
        }
    }
}

#[test]
fn corte_que_atravessa_a_face_e_a_aresta_escolhidas_acende_o_que_fica() {
    // I5 (sonda P13): o corte em 300 mm atravessa o objeto de 600 mm. A face e a aresta escolhidas abaixo do corte
    // acendem (com a parte que fica), e a caixa de seleção que toca a aresta a pega pela parte visível.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_altura_corte_3d(300.0);
    s.alternar_corte_3d();
    let (p, viz) = canto_perto_do_olho(&mut s, id);
    let meio_y = (p[1] + viz[1][1]) / 2.0;
    let q = pixel(&mut s, [p[0], meio_y, 150.0]);
    s.clicar_na_edicao_livre(q, editor::Modificadores::default(), 1);
    assert!(
        matches!(s.escolhidos_livres()[..], [AlvoRef::Face(_)]),
        "a face lateral abaixo do corte é a escolha: {:?}",
        s.escolhidos_livres()
    );
    assert!(
        !s.destaques_livres().is_empty(),
        "a face escolhida acende na parte que fica"
    );

    let q = pixel(&mut s, [p[0], p[1], 150.0]);
    s.clicar_na_edicao_livre(q, editor::Modificadores::default(), 1);
    assert!(
        matches!(s.escolhidos_livres()[..], [AlvoRef::Aresta(_)]),
        "a aresta vertical abaixo do corte é a escolha: {:?}",
        s.escolhidos_livres()
    );
    assert!(
        !s.destaques_livres().is_empty(),
        "a aresta acende na parte que fica"
    );

    // Caixa que toca a aresta entre 100 e 200 mm (abaixo do corte, e a outra ponta, acima, retirada).
    let a = pixel(&mut s, [p[0], p[1], 100.0]);
    let b = pixel(&mut s, [p[0], p[1], 200.0]);
    s.selecionar_caixa_na_edicao(
        (a.0.max(b.0) + 4.0, a.1.max(b.1)),
        (a.0.min(b.0) - 4.0, a.1.min(b.1)),
        editor::Modificadores::default(),
    );
    assert!(
        s.escolhidos_livres()
            .iter()
            .any(|e| matches!(e, AlvoRef::Aresta(_))),
        "a caixa que toca a aresta pega a parte visível dela: {:?}",
        s.escolhidos_livres()
    );
}

#[test]
fn editar_movel_sem_movel_para_abrir_nao_sai_do_modo_do_modelo_livre() {
    // M8: "Editar móvel" só fecha o modo de edição do modelo livre se há móvel para abrir.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    assert!(!s.entrar_na_edicao_do_movel(), "não há móvel para abrir");
    assert_eq!(
        s.editando_livre(),
        Some(id),
        "sem móvel para abrir, o modelo livre segue em edição"
    );
}

#[test]
fn clique_em_outro_no_modo_sai_e_o_duplo_seguinte_passa_a_editar_o_outro() {
    // M9: a sessão devolve que o clique saiu para outro objeto; o duplo clique seguinte (fora do modo) edita o outro.
    let (mut s, id) = sessao_com_caixa();
    let outro = s.inserir_modelo_livre().expect("segundo modelo livre");
    s.posicionar_modelo_livre(outro, 3600.0, 300.0, 0.0, 0.0)
        .expect("posicionar o segundo modelo");
    s.enquadrar_tudo();
    entrar(&mut s, id);
    let (x, y) = centro_em_pixels(&mut s, outro);
    let cid_outro = id_na_cena(&mut s, outro);
    let saiu = s.clicar_na_edicao_livre((x, y), editor::Modificadores::default(), 1);
    assert!(saiu, "o clique foi em outro objeto");
    assert_eq!(s.editando_livre(), None);
    s.duplo_clique(cid_outro);
    assert_eq!(
        s.editando_livre(),
        Some(outro),
        "o duplo clique no outro passa a editar o outro"
    );
}

#[test]
fn esc_com_ferramenta_de_camera_no_modo_volta_para_selecionar_e_e_uma_camada() {
    // M5: com Orbitar, Panorâmica ou Zoom, o Esc volta para Selecionar e não mexe na escolha nem sai do modo.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let (x, y) = centro_em_pixels(&mut s, id);
    s.clicar_na_edicao_livre((x, y), editor::Modificadores::default(), 1);
    assert!(!s.escolhidos_livres().is_empty(), "uma face escolhida");
    s.definir_ferramenta(Ferramenta::Orbitar);
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert!(
        !s.escolhidos_livres().is_empty(),
        "o Esc só tirou a ferramenta de câmera: a escolha segue"
    );
    assert_eq!(s.editando_livre(), Some(id), "e o modo segue aberto");
}

// I4: cada ação que põe algo no projeto sai do modo antes de agir. O projeto fica só para leitura, então a ação é
// recusada, e a saída do modo tem de acontecer mesmo assim (ela vem antes da conferência).

fn sai_do_modo_antes_de_agir(acao: impl FnOnce(&mut Sessao)) {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_somente_leitura(true);
    acao(&mut s);
    assert_eq!(
        s.editando_livre(),
        None,
        "a ação saiu do modo antes de agir"
    );
}

#[test]
fn i4_inserir_modelo_livre_sai_do_modo_antes_de_agir() {
    sai_do_modo_antes_de_agir(|s| {
        let _ = s.inserir_modelo_livre();
    });
}

#[test]
fn i4_inserir_movel_sai_do_modo_antes_de_agir() {
    use editor::{PedidoDeInsercao, PontoDePartida};
    sai_do_modo_antes_de_agir(|s| {
        let pedido = PedidoDeInsercao {
            partida: PontoDePartida::Balcao,
            nome: None,
            ambiente: None,
            material_caixa: "MDF-B18".into(),
            material_fundo: "MDF-B06".into(),
            material_frente: "MDF-M18".into(),
            fita_caixa: Some("FITA-B".into()),
            fita_frente: Some("FITA-B".into()),
            minifix: None,
            cavilha: None,
            parafuso: None,
            suporte_prateleira: None,
            dobradica: None,
            puxador: None,
            pistao: None,
            corredica: None,
            trilho: None,
            ligacao: None,
            ferragem_de_canto: None,
            roldanas: None,
            larguras: [None; 3],
        };
        let _ = s.inserir_movel_de_partida(&pedido, &catalogo_so_de_materiais());
    });
}

#[test]
fn i4_inserir_eletrodomestico_sai_do_modo_antes_de_agir() {
    sai_do_modo_antes_de_agir(|s| {
        let geladeira = objetos::padrao(&modelo::TipoParametrico::Geladeira {
            portas: modelo::PortasDaGeladeira::Duplex,
        });
        let _ = s.inserir_objeto_parametrico(geladeira, None);
    });
}

#[test]
fn i4_importar_decoracao_sai_do_modo_antes_de_agir() {
    sai_do_modo_antes_de_agir(|s| {
        let _ = s.importar_decoracao(
            b"isto nao e um OBJ",
            "ruim.obj",
            &importador::recursos::SemRecursos,
        );
    });
}

#[test]
fn i4_objeto_do_acervo_sai_do_modo_antes_de_agir() {
    sai_do_modo_antes_de_agir(|s| {
        let _ = s.inserir_objeto_do_acervo(&acervo::Acervos::vazio(), "nao/existe", None);
    });
}

#[test]
fn i4_trocar_recurso_sai_do_modo_antes_de_agir() {
    // Primeiro um eletrodoméstico (com o recurso dele), depois o modelo livre para entrar no modo.
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let geladeira = objetos::padrao(&modelo::TipoParametrico::Geladeira {
        portas: modelo::PortasDaGeladeira::Duplex,
    });
    let objeto = s
        .inserir_objeto_parametrico(geladeira, None)
        .expect("a geladeira entra");
    let recurso = s
        .projeto()
        .recursos()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("o recurso da geladeira");
    let id = s.inserir_modelo_livre().expect("modelo livre");
    s.enquadrar_selecao();
    entrar(&mut s, id);
    s.definir_somente_leitura(true);
    let _ = s.trocar_recurso(objeto, recurso, None);
    assert_eq!(s.editando_livre(), None, "trocar recurso sai do modo");
}

#[test]
fn i4_sair_do_ponto_unico_fecha_o_modo_sem_mexer_no_projeto() {
    // O ponto único que abrir e criar projeto usam: fecha o modo, não cria passo de desfazer nem muda a versão.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let passos = s.pode_desfazer();
    s.sair_do_modo_antes_de_agir();
    assert_eq!(s.editando_livre(), None);
    assert_eq!(s.pode_desfazer(), passos);
}

#[test]
fn i4_confirmar_importacao_sai_do_modo_antes_de_agir() {
    // O caminho público de confirmação: a importação já preparada, com o projeto só para leitura.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let importacao = s
        .preparar_importacao(
            b"o tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n",
            "tri.obj",
            &importador::recursos::SemRecursos,
        )
        .expect("o OBJ prepara");
    s.definir_somente_leitura(true);
    let _ = s.confirmar_importacao(&importacao, editor::ComoEntra::Decoracao);
    assert_eq!(s.editando_livre(), None, "confirmar importação sai do modo");
}

#[test]
fn piso_capturado_e_o_do_ambiente_e_nao_a_base_do_objeto() {
    // M2: objeto levantado 500 mm. O piso capturado é o do ambiente (z = 0), 500 mm abaixo da base dele.
    let (mut s, id) = sessao_com_caixa();
    s.posicionar_modelo_livre(id, 0.0, 0.0, 500.0, 0.0)
        .expect("levantar o objeto");
    s.enquadrar_selecao();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    // Um ponto do chão, longe do objeto, sem nada na frente: a captura é o piso.
    let px = pixel(&mut s, [1500.0, -1500.0, 0.0]);
    s.fita_mover(px.0, px.1);
    let captura = s.captura_livre().copied().expect("uma captura no chão");
    assert_eq!(captura.tipo, TipoCaptura::Piso, "{captura:?}");
    assert!(
        captura.ponto[2].abs() < 1e-6,
        "o piso é a cota do ambiente (0), não a base do objeto (500): {}",
        captura.ponto[2]
    );
}

#[test]
fn caixa_que_nao_pega_nada_limpa_a_mensagem_da_acao_anterior() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    // A recusa de girar (R) fica na barra; uma caixa sobre o vazio troca a recusa pelo passo, como o clique.
    s.definir_mensagem("Não foi possível girar o objeto: saia da edição do modelo livre (Esc)");
    assert!(s.status().starts_with("Não foi possível girar"));
    s.selecionar_caixa_na_edicao((2.0, 2.0), (6.0, 6.0), editor::Modificadores::default());
    assert!(
        s.escolhidos_livres().is_empty(),
        "a caixa no canto vazio não pega nada"
    );
    assert!(
        !s.status().contains("Não foi possível"),
        "a recusa anterior não pode ficar no rodapé: {}",
        s.status()
    );
    assert!(
        s.status().contains("Nada escolhido"),
        "status: {}",
        s.status()
    );
}

#[test]
fn t_com_o_mouse_parado_sobre_o_meio_da_aresta_marca_o_meio() {
    // N1: o mouse parado sobre o meio da aresta, T (a fita) e o clique. A captura da seleção (a aresta) não vale para a
    // fita: o clique marca o meio, não um ponto qualquer da aresta.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let (p, viz) = canto_perto_do_olho(&mut s, id);
    let meio = [
        (p[0] + viz[0][0]) / 2.0,
        (p[1] + viz[0][1]) / 2.0,
        (p[2] + viz[0][2]) / 2.0,
    ];
    let q = pixel(&mut s, meio);
    s.fita_mover(q.0, q.1);
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let captura = s.marca_da_edicao_livre().expect("a fita acha o meio").0;
    assert_eq!(captura.tipo, TipoCaptura::Meio, "{captura:?}");
    s.clicar_em(0, q.0, q.1, editor::Modificadores::default());
    let linha = s
        .linha_da_medida_livre()
        .expect("o primeiro ponto está marcado");
    assert!(
        (0..3).all(|k| (linha.a[k] - meio[k]).abs() < 1e-6),
        "o primeiro ponto é o meio da aresta: {:?}",
        linha.a
    );
}

#[test]
fn volta_para_selecionar_com_o_mouse_parado_larga_a_marca_da_fita() {
    // N1, o contrário: a fita mostra o piso; trocada para Selecionar com o mouse parado, a marca some, porque
    // Selecionar não escolhe o piso.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    // Um ponto do chão que caia na vista e que a fita pegue como piso.
    let mut achado = None;
    'busca: for y in (400..750).step_by(25) {
        for x in (100..900).step_by(50) {
            let (x, y) = (x as f64, y as f64);
            s.fita_mover(x, y);
            if s.captura_livre()
                .is_some_and(|c| c.tipo == TipoCaptura::Piso)
            {
                achado = Some((x, y));
                break 'busca;
            }
        }
    }
    let q = achado.expect("um ponto do chão na vista");
    s.fita_mover(q.0, q.1);
    let antes = s.marca_da_edicao_livre().expect("a fita mostra o piso").0;
    assert_eq!(antes.tipo, TipoCaptura::Piso, "{antes:?}");
    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(
        s.marca_da_edicao_livre().is_none(),
        "Selecionar não pega o piso, e a marca da fita não pode ficar"
    );
}

#[test]
fn primeiro_clique_da_medida_seguinte_limpa_a_linha_guia_anterior() {
    // N6: a mensagem da medida anterior ("Linha-guia: ...") sai do rodapé no primeiro clique da seguinte.
    let (mut s, id) = sessao_com_caixa();
    let (_, viz) = medida_no_canto(&mut s, id);
    let q = pixel(&mut s, viz[0]);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, editor::Modificadores::default());
    assert!(s.status().contains("Linha-guia"), "{}", s.status());
    let q2 = pixel(&mut s, viz[1]);
    s.fita_mover(q2.0, q2.1);
    s.clicar_em(0, q2.0, q2.1, editor::Modificadores::default());
    assert!(
        !s.status().contains("Linha-guia"),
        "a guia da medida anterior não fica no rodapé: {}",
        s.status()
    );
}
