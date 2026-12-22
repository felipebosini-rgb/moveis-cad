//! Desenho no modo de edição do modelo livre pela sessão (PR 2B, parte B): a linha por cliques e por medida
//! digitada, a gravação como um passo de desfazer, e o que o modo faz fora dela. A câmera é a da sessão (enquadrada no
//! objeto), com vista de 1000 x 800 px. Os pixels dos cantos da caixa são o alvo dos cliques.

use editor::fita::EixoMundo;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Id, ObjetoLivre};
use modelo_livre::de_geometria;
use vista3d::ReferenciaObjeto;
use vista3d::matematica::V3;

fn sessao_com_caixa() -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().expect("inserir");
    s.enquadrar_selecao();
    (s, id)
}

fn entrar(s: &mut Sessao, id: Id<ObjetoLivre>) {
    s.entrar_na_edicao_livre(id).expect("entrar");
}

fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

/// Pixel de um ponto do mundo (mm) na vista atual.
fn pixel(s: &mut Sessao, p: V3) -> (f64, f64) {
    let (w, h) = s.viewport();
    let m = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
    (x, y)
}

/// Os 8 cantos da caixa do objeto (mm no mundo), na ordem de `cantos_da_caixa`: bit 0 = x, bit 1 = y, bit 2 = z.
fn cantos_mm(s: &mut Sessao, id: Id<ObjetoLivre>) -> Vec<V3> {
    let cid = id_na_cena(s, id);
    let caixa = s.cena().objeto(cid).expect("objeto").caixa;
    let mut v = Vec::new();
    for x in [caixa.min[0], caixa.max[0]] {
        for y in [caixa.min[1], caixa.max[1]] {
            for z in [caixa.min[2], caixa.max[2]] {
                v.push([x, y, z]);
            }
        }
    }
    v
}

/// O modelo livre do projeto, lido de volta (faces e arestas), para conferir o que a ação deixou.
fn contagem(s: &Sessao, id: Id<ObjetoLivre>) -> (usize, usize) {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    (m.modelo().faces.len(), m.modelo().edges.len())
}

/// Move o cursor até `p` e clica (o que a tela faz: movimento, depois o aperto e a soltura).
fn clicar_em_mm(s: &mut Sessao, id: Id<ObjetoLivre>, p: V3) {
    let (x, y) = pixel(s, p);
    s.fita_mover(x, y);
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

#[test]
fn linha_fora_do_modo_nao_faz_nada() {
    let (mut s, _) = sessao_com_caixa();
    s.definir_ferramenta(Ferramenta::Linha);
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert!(s.linha_da_medida_livre().is_none());
}

#[test]
fn linha_diagonal_no_topo_divide_a_face_e_acaba_a_sequencia() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let cantos = cantos_mm(&mut s, id);
    // Canto (x mín, y mín, z máx) e (x máx, y máx, z máx): a diagonal do topo, de canto a canto.
    let a = cantos[1];
    let b = cantos[7];
    let (f0, e0) = contagem(&s, id);
    let versao = s.versao_do_projeto();
    clicar_em_mm(&mut s, id, a);
    assert!(
        s.linha_da_medida_livre().is_some(),
        "a linha elástica aparece"
    );
    clicar_em_mm(&mut s, id, b);
    let (f1, e1) = contagem(&s, id);
    assert_eq!(f1, f0 + 1, "a diagonal divide o topo em duas faces");
    assert!(e1 > e0, "a diagonal é uma aresta nova");
    assert!(
        s.versao_do_projeto() > versao,
        "a linha é um passo do projeto"
    );
    assert!(s.status().contains("Face criada"), "{}", s.status());
    assert!(
        s.linha_da_medida_livre().is_none(),
        "a sequência acabou: sem linha elástica"
    );
}

#[test]
fn linha_que_ja_existe_nao_muda_o_projeto_e_a_sequencia_segue() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let cantos = cantos_mm(&mut s, id);
    // Uma aresta de cima da caixa (já existe): nada muda, e o fim vira o início da próxima.
    clicar_em_mm(&mut s, id, cantos[1]);
    let versao = s.versao_do_projeto();
    clicar_em_mm(&mut s, id, cantos[5]);
    assert_eq!(s.versao_do_projeto(), versao, "sem mudança, sem passo");
    assert!(s.status().contains("já existe"), "{}", s.status());
    assert!(
        s.linha_da_medida_livre().is_some(),
        "a sequência segue do fim"
    );
}

#[test]
fn segundo_clique_no_mesmo_ponto_avisa_e_segue() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let cantos = cantos_mm(&mut s, id);
    clicar_em_mm(&mut s, id, cantos[3]);
    let versao = s.versao_do_projeto();
    clicar_em_mm(&mut s, id, cantos[3]);
    assert_eq!(s.versao_do_projeto(), versao);
    assert!(s.status().contains("mesmo do primeiro"), "{}", s.status());
    assert!(s.linha_da_medida_livre().is_some(), "o início segue");
}

#[test]
fn linha_gravada_e_um_passo_de_desfazer_que_volta_ao_que_era() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let cantos = cantos_mm(&mut s, id);
    let antes = contagem(&s, id);
    clicar_em_mm(&mut s, id, cantos[1]);
    clicar_em_mm(&mut s, id, cantos[7]);
    assert_ne!(contagem(&s, id), antes);
    s.desfazer();
    assert_eq!(contagem(&s, id), antes, "desfazer tira a diagonal");
}

#[test]
fn linha_digitada_sai_exata_no_eixo_travado() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let cantos = cantos_mm(&mut s, id);
    let inicio = cantos[1];
    clicar_em_mm(&mut s, id, inicio);
    // Trava no eixo Z do objeto, com o cursor acima do início (o sentido vem da tela).
    s.alternar_trava_na_edicao(EixoMundo::Z);
    let acima = pixel(&mut s, [inicio[0], inicio[1], inicio[2] + 300.0]);
    s.fita_mover(acima.0, acima.1);
    for c in ["3", "0", "0"] {
        s.fita_digitar(c.chars().next().unwrap());
    }
    s.enter_de_desenho();
    let (f, e) = contagem(&s, id);
    assert!(e > 12, "a linha virou aresta do modelo (e={e}, f={f})");
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    // O início é o canto de cima (0, 0, 0,6 m no objeto); a ponta digitada, 0,3 m acima dele, sem erro.
    let fim = m
        .modelo()
        .vertices
        .values()
        .find(|v| v.p.x.abs() < 1e-12 && v.p.y.abs() < 1e-12 && (v.p.z - 0.9).abs() < 1e-12);
    assert!(
        fim.is_some(),
        "a ponta digitada está a 0,3 m do início, exata"
    );
}

#[test]
fn enter_sem_inicio_avisa_e_nao_desenha() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let antes = contagem(&s, id);
    s.fita_definir_texto("300");
    s.enter_de_desenho();
    assert_eq!(contagem(&s, id), antes);
    assert!(
        s.status().contains("Clique no ponto inicial"),
        "{}",
        s.status()
    );
}

#[test]
fn somente_leitura_nao_desenha_nem_muda_o_projeto() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    s.definir_somente_leitura(true);
    let antes = contagem(&s, id);
    let cantos = cantos_mm(&mut s, id);
    clicar_em_mm(&mut s, id, cantos[1]);
    clicar_em_mm(&mut s, id, cantos[7]);
    assert_eq!(contagem(&s, id), antes);
}
