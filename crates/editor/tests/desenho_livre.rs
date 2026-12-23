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

/// Um ponto da face de cima da caixa (fração em x e em y, de 0 a 1), em mm no mundo.
fn no_topo(s: &mut Sessao, id: Id<ObjetoLivre>, fx: f64, fy: f64) -> V3 {
    let c = cantos_mm(s, id);
    let (a, b) = (c[1], c[7]);
    [a[0] + fx * (b[0] - a[0]), a[1] + fy * (b[1] - a[1]), a[2]]
}

/// Um ponto da face da frente (y mínimo) da caixa, na altura de fração `fz` (de 0 a 1).
fn na_frente(s: &mut Sessao, id: Id<ObjetoLivre>, fx: f64, fz: f64) -> V3 {
    let c = cantos_mm(s, id);
    let (a, b) = (c[0], c[5]);
    [a[0] + fx * (b[0] - a[0]), a[1], a[2] + fz * (b[2] - a[2])]
}

#[test]
fn retangulo_no_topo_por_dois_pontos_divide_o_topo_e_vira_um_passo() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let antes = contagem(&s, id);
    let p = no_topo(&mut s, id, 0.25, 0.25);
    let q = no_topo(&mut s, id, 0.75, 0.75);
    clicar_em_mm(&mut s, id, p);
    assert_eq!(
        s.previa_do_desenho_livre().len(),
        0,
        "sem o segundo canto, sem prévia"
    );
    let (x, y) = pixel(&mut s, q);
    s.fita_mover(x, y);
    assert_eq!(
        s.previa_do_desenho_livre().len(),
        4,
        "a prévia é o contorno, com 4 lados"
    );
    clicar_em_mm(&mut s, id, q);
    let depois = contagem(&s, id);
    assert_eq!(
        depois.0,
        antes.0 + 1,
        "um retângulo dentro do topo: uma face nova"
    );
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
    assert!(s.previa_do_desenho_livre().is_empty());
    s.desfazer();
    assert_eq!(contagem(&s, id), antes, "desfazer tira o retângulo");
}

#[test]
fn retangulo_igual_ao_topo_ja_existe_e_nao_muda_nada() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let c = cantos_mm(&mut s, id);
    clicar_em_mm(&mut s, id, c[1]);
    let versao = s.versao_do_projeto();
    clicar_em_mm(&mut s, id, c[7]);
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "o topo já é uma face: nada muda"
    );
    assert!(s.status().contains("já existe"), "{}", s.status());
}

#[test]
fn retangulo_digitado_com_uma_medida_so_avisa() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let p = no_topo(&mut s, id, 0.2, 0.2);
    clicar_em_mm(&mut s, id, p);
    let antes = contagem(&s, id);
    s.fita_definir_texto("600");
    s.enter_de_desenho();
    assert_eq!(contagem(&s, id), antes);
    assert!(
        s.status()
            .contains("Digite as duas medidas, por exemplo 600;400."),
        "{}",
        s.status()
    );
    assert_eq!(
        s.caixa_de_medidas_livre(),
        Some("600"),
        "o texto fica para corrigir"
    );
}

#[test]
fn retangulo_digitado_nas_medidas_sai_no_topo() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let p = no_topo(&mut s, id, 0.2, 0.2);
    clicar_em_mm(&mut s, id, p);
    let q = no_topo(&mut s, id, 0.8, 0.8);
    let (x, y) = pixel(&mut s, q);
    s.fita_mover(x, y);
    let antes = contagem(&s, id);
    s.fita_definir_texto("300;200");
    s.enter_de_desenho();
    assert_eq!(
        contagem(&s, id).0,
        antes.0 + 1,
        "300 x 200 dentro do topo: uma face nova"
    );
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
}

#[test]
fn circulo_no_topo_faz_um_buraco_com_o_numero_de_lados() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Circulo);
    let centro = no_topo(&mut s, id, 0.5, 0.5);
    let borda = no_topo(&mut s, id, 0.7, 0.5);
    let antes = contagem(&s, id);
    clicar_em_mm(&mut s, id, centro);
    clicar_em_mm(&mut s, id, borda);
    let depois = contagem(&s, id);
    assert_eq!(
        depois.0,
        antes.0 + 1,
        "o círculo dentro do topo: uma face nova"
    );
    assert!(
        depois.1 >= antes.1 + 24,
        "24 arestas do contorno, por padrão"
    );
    assert!(s.status().contains("Círculo desenhado"), "{}", s.status());
}

#[test]
fn circulo_digitado_com_32l_muda_os_lados_e_o_raio_digitado_desenha() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Circulo);
    let centro = no_topo(&mut s, id, 0.5, 0.5);
    clicar_em_mm(&mut s, id, centro);
    s.fita_definir_texto("32l");
    s.enter_de_desenho();
    assert!(s.status().contains("32 lados"), "{}", s.status());
    assert_eq!(s.caixa_de_medidas_livre(), Some(""), "a caixa esvazia");
    s.fita_definir_texto("100");
    let antes = contagem(&s, id);
    s.enter_de_desenho();
    assert_eq!(
        contagem(&s, id).0,
        antes.0 + 1,
        "o raio de 100 mm desenha o círculo"
    );
    assert!(s.status().contains("Círculo desenhado"), "{}", s.status());
}

#[test]
fn retangulo_na_parede_da_frente_usa_a_face_sob_o_cursor() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let p = na_frente(&mut s, id, 0.3, 0.3);
    let q = na_frente(&mut s, id, 0.7, 0.7);
    let antes = contagem(&s, id);
    clicar_em_mm(&mut s, id, p);
    clicar_em_mm(&mut s, id, q);
    assert_eq!(
        contagem(&s, id).0,
        antes.0 + 1,
        "um retângulo na parede: uma face nova"
    );
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
}

/// Pixel do meio da aresta do topo que vai de `a` a `b` (mm), na vista atual.
fn meio_da_aresta(s: &mut Sessao, a: V3, b: V3) -> (f64, f64) {
    let m = [
        (a[0] + b[0]) / 2.0,
        (a[1] + b[1]) / 2.0,
        (a[2] + b[2]) / 2.0,
    ];
    pixel(s, m)
}

#[test]
fn borracha_um_clique_apaga_uma_aresta_e_desfazer_volta() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let c = cantos_mm(&mut s, id);
    // A aresta do topo entre (x1,y0,z1) e (x1,y1,z1): índices 5 e 7.
    let p = meio_da_aresta(&mut s, c[5], c[7]);
    let antes = contagem(&s, id);
    let versao = s.versao_do_projeto();
    s.borracha_apertar(p);
    s.borracha_soltar();
    assert!(s.versao_do_projeto() > versao, "um passo gravado");
    assert_ne!(contagem(&s, id), antes, "a aresta saiu");
    assert!(s.status().contains("Apagado"), "{}", s.status());
    s.desfazer();
    assert_eq!(contagem(&s, id), antes, "desfazer põe a aresta de volta");
}

#[test]
fn borracha_arrasto_marca_e_soltar_apaga_num_passo_so() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let c = cantos_mm(&mut s, id);
    let ini = meio_da_aresta(&mut s, c[5], c[7]);
    let fim = meio_da_aresta(&mut s, c[4], c[6]);
    let antes = contagem(&s, id);
    let versao = s.versao_do_projeto();
    s.borracha_apertar(ini);
    s.borracha_arrastar(ini, fim);
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "enquanto arrasta, nada é gravado"
    );
    assert_eq!(contagem(&s, id), antes, "as marcas não mudam o modelo");
    s.borracha_soltar();
    assert_eq!(s.versao_do_projeto(), versao + 1, "soltar é um passo só");
    assert_ne!(contagem(&s, id), antes);
    s.desfazer();
    assert_eq!(contagem(&s, id), antes, "um desfazer tira tudo");
}

#[test]
fn borracha_esc_com_botao_apertado_cancela_e_soltar_nao_apaga() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let c = cantos_mm(&mut s, id);
    let ini = meio_da_aresta(&mut s, c[5], c[7]);
    let fim = meio_da_aresta(&mut s, c[4], c[6]);
    let antes = contagem(&s, id);
    let versao = s.versao_do_projeto();
    s.borracha_apertar(ini);
    s.borracha_arrastar(ini, fim);
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::Borracha, "o Esc é do arrasto");
    s.borracha_arrastar(ini, fim);
    s.borracha_soltar();
    assert_eq!(s.versao_do_projeto(), versao, "nenhum passo gravado");
    assert_eq!(contagem(&s, id), antes);
}

#[test]
fn trocar_de_ferramenta_no_arrasto_cancela_a_borracha() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let c = cantos_mm(&mut s, id);
    let ini = meio_da_aresta(&mut s, c[5], c[7]);
    let fim = meio_da_aresta(&mut s, c[4], c[6]);
    s.borracha_apertar(ini);
    s.borracha_arrastar(ini, fim);
    let versao = s.versao_do_projeto();
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.borracha_soltar();
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "trocar cancela: nada apagado"
    );
    // O Esc seguinte é da camada de sempre (sai da escolha ou do modo), e não do arrasto.
    s.tecla_esc();
    assert!(s.editando_livre().is_none(), "um Esc sai do modo");
}

#[test]
fn delete_com_selecionar_apaga_o_escolhido_num_passo() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    let p = no_topo(&mut s, id, 0.5, 0.5);
    let (x, y) = pixel(&mut s, p);
    s.fita_mover(x, y);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
    let antes = contagem(&s, id);
    let versao = s.versao_do_projeto();
    s.apagar_escolhidos_livres();
    assert_eq!(s.versao_do_projeto(), versao + 1, "um passo só");
    assert_ne!(contagem(&s, id), antes, "o escolhido saiu");
    s.desfazer();
    assert_eq!(contagem(&s, id), antes);
}

#[test]
fn delete_sem_escolha_nao_apaga_nada() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    let antes = contagem(&s, id);
    let versao = s.versao_do_projeto();
    s.apagar_escolhidos_livres();
    assert_eq!(s.versao_do_projeto(), versao);
    assert_eq!(contagem(&s, id), antes);
    assert!(s.editando_livre().is_some(), "o objeto segue no projeto");
}

// --- Rodada 4, item 2: face gravada com espora, aberta com reparo, não perde a face ao reabrir ------------------

/// Uma sessão sobre um projeto com um modelo livre de geometria `geometria` (o que o arquivo traz).
fn sessao_com_geometria(geometria: modelo::GeometriaLivre) -> (Sessao, Id<ObjetoLivre>) {
    let mut projeto = modelo::Projeto::novo("Teste");
    let (id, _) = projeto
        .transacao("Inserir modelo livre", |tx| {
            let ambiente = tx.inserir(modelo::Ambiente {
                codigo: 0,
                nome: "Ambiente 1".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Modelo livre".into(),
                posicao: modelo::Transformacao {
                    translacao: [0.0; 3],
                    rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                },
                geometria: geometria.clone(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("projeto com o modelo livre");
    let mut s = Sessao::com_projeto(projeto);
    s.definir_viewport(1000.0, 800.0);
    s.enquadrar_tudo();
    (s, id)
}

#[test]
fn face_com_espora_aberta_com_reparo_nao_perde_a_face_ao_apagar_a_linha_solta() {
    // A geometria traz a espora na face do topo: abre com reparo, e a tela mostra as 6 faces da caixa.
    let geometria = modelo_livre::casos::geometria_com_espora();
    let (abre, reparos) = de_geometria(&geometria).expect("abre com reparo");
    assert!(!reparos.is_empty(), "o arquivo de teste precisa de reparo");
    assert_eq!(abre.modelo().faces.len(), 6);
    let (mut s, id) = sessao_com_geometria(geometria);
    entrar(&mut s, id);
    // Apaga a linha solta (do canto do topo, em (0, 0, 600) mm, até (-200, -200, 600) mm, fora da caixa).
    s.definir_ferramenta(Ferramenta::Borracha);
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let meio =
        vista3d::cena::posicao_do_modelo_livre(s.projeto(), o).aplicar([-100.0, -100.0, 600.0]);
    let (x, y) = pixel(&mut s, meio);
    s.borracha_apertar((x, y));
    s.borracha_soltar();
    assert_eq!(contagem(&s, id).0, 6, "a tela mostra as 6 faces");
    // Salvo e reaberto: as mesmas 6 faces, e a geometria gravada já não precisa de reparo.
    let salvo = s
        .projeto()
        .modelos_livres()
        .obter(id)
        .expect("objeto")
        .geometria
        .clone();
    let (reaberto, reparos) = de_geometria(&salvo).expect("reabre");
    assert!(
        reparos.is_empty(),
        "o que se gravou não precisa de reparo: {reparos:?}"
    );
    assert_eq!(
        reaberto.modelo().faces.len(),
        6,
        "as 6 faces sobrevivem ao salvar e reabrir"
    );
}

// --- Rodada 4, item 6: o sólido que o corte retira não tapa a linha solta ------------------------------------------

/// A caixa de 600 mm com uma linha solta de pé 300 mm atrás dela (para a câmera inicial), de z 0 a 140 mm.
fn caixa_com_linha_atras() -> modelo::GeometriaLivre {
    use modelo_livre::DVec3;
    let caixa = modelo_livre::caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa");
    let (mut m, _) = de_geometria(&caixa).expect("a caixa abre");
    modelo_livre::desenho::desenhar_linha(
        &mut m,
        None,
        DVec3::new(0.3, 0.9, 0.0),
        DVec3::new(0.3, 0.9, 0.14),
        None,
    )
    .expect("linha atrás da caixa");
    modelo_livre::para_geometria(&m).expect("a geometria grava")
}

#[test]
fn solido_retirado_pelo_corte_nao_tapa_a_linha_e_o_que_ficou_tapa() {
    // O clique é sempre no mesmo pixel, o da linha a 100 mm. O raio atravessa a caixa entre 249 e 600 mm de altura e
    // só depois chega à linha. Sem corte e com o corte a 550 mm, a caixa que ficou tapa a linha. Com o corte a 150 mm,
    // tudo o que o raio atinge na caixa sumiu: a linha está à vista e se clica. Com o corte a 50 mm, o trecho clicado
    // também sumiu.
    let (mut s, id) = sessao_com_geometria(caixa_com_linha_atras());
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let p = vista3d::cena::posicao_do_modelo_livre(s.projeto(), o).aplicar([300.0, 900.0, 100.0]);
    let (x, y) = pixel(&mut s, p);
    for (corte, pega) in [
        (None, false),
        (Some(550.0), false),
        (Some(150.0), true),
        (Some(50.0), false),
    ] {
        if let Some(altura) = corte {
            if s.corte_3d().is_none() {
                s.alternar_corte_3d();
            }
            s.definir_altura_corte_3d(altura);
        }
        s.clicar_em(0, 5.0, 5.0, Modificadores::default());
        s.clicar_em(0, x, y, Modificadores::default());
        assert_eq!(
            s.selecao().contem(editor::Item::ModeloLivre(id)),
            pega,
            "corte {corte:?}: a linha atrás da caixa"
        );
    }
}
