//! Desenho no modo de edição do modelo livre pela sessão (PR 2B, parte B): a linha por cliques e por medida
//! digitada, a gravação como um passo de desfazer, e o que o modo faz fora dela. A câmera é a da sessão (enquadrada no
//! objeto), com vista de 1000 x 800 px. Os pixels dos cantos da caixa são o alvo dos cliques.

use editor::camera::TipoProjecao;
use editor::fita::EixoMundo;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Id, ObjetoLivre};
use modelo_livre::{AlvosLivres, DVec3, de_geometria, para_geometria};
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
    // O topo fica com um furo do tamanho do círculo: a face nova não se sobrepõe à de fora.
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    let furos: Vec<usize> = m
        .modelo()
        .faces
        .values()
        .flat_map(|f| f.holes.iter().map(Vec::len))
        .collect();
    assert_eq!(furos, vec![24], "um furo só, com os 24 lados");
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

// --- Rodada 5 (correção pós-mescla do 2B): primeiro clique em volta do canto -----------------------------------------

/// Os 25 deslocamentos (-2 a +2 px em x e em y) do primeiro clique em volta do canto (x mín, y mín, z máx).
fn deslocamentos_do_canto() -> Vec<(f64, f64)> {
    (-2..=2)
        .flat_map(|dy| (-2..=2).map(move |dx| (f64::from(dx), f64::from(dy))))
        .collect()
}

/// A captura do cursor (já movido) é uma ponta do objeto?
fn captura_e_ponta(s: &Sessao) -> bool {
    matches!(
        s.captura_livre().map(|c| c.tipo),
        Some(editor::inferencia::TipoCaptura::Ponta)
    )
}

#[test]
fn retangulo_com_primeiro_clique_em_volta_do_canto_fecha_o_topo_nos_25_pixels() {
    let mut falhas = Vec::new();
    let mut testados = 0;
    for (dx, dy) in deslocamentos_do_canto() {
        let (mut s, id) = sessao_com_caixa();
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Retangulo);
        let c = cantos_mm(&mut s, id);
        let (x, y) = pixel(&mut s, c[1]);
        s.fita_mover(x + dx, y + dy);
        if !captura_e_ponta(&s) {
            continue;
        }
        testados += 1;
        let cid = id_na_cena(&mut s, id);
        s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
        let versao = s.versao_do_projeto();
        clicar_em_mm(&mut s, id, c[7]);
        if s.versao_do_projeto() != versao || !s.status().contains("já existe") {
            falhas.push((dx, dy, s.status().to_owned()));
        }
    }
    assert_eq!(testados, 25, "os 25 deslocamentos capturam a ponta");
    assert!(
        falhas.is_empty(),
        "{} de {testados} deslocamentos falharam: {falhas:?}",
        falhas.len()
    );
}

/// Os vértices do modelo livre, em mm, no sistema do objeto (sem a posição dele).
fn pontos_obj_mm(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<V3> {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    m.modelo()
        .vertices
        .values()
        .map(|v| [v.p.x * 1000.0, v.p.y * 1000.0, v.p.z * 1000.0])
        .collect()
}

/// O ponto do sistema do objeto (mm) no mundo (mm), com a posição do objeto.
fn no_mundo(s: &Sessao, id: Id<ObjetoLivre>, p: V3) -> V3 {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    vista3d::cena::posicao_do_modelo_livre(s.projeto(), o).aplicar(p)
}

fn dist_mm(a: V3, b: V3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Os pontos de `depois` que não estavam em `antes` (1e-6 mm).
fn novos_pontos(antes: &[V3], depois: &[V3]) -> Vec<V3> {
    depois
        .iter()
        .copied()
        .filter(|d| !antes.iter().any(|a| dist_mm(*a, *d) < 1e-6))
        .collect()
}

/// Os 8 cantos da caixa do objeto (mm, no sistema do objeto), na ordem de `cantos_mm`.
fn cantos_obj_mm(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<V3> {
    let pontos = pontos_obj_mm(s, id);
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &pontos {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let mut v = Vec::new();
    for x in [lo[0], hi[0]] {
        for y in [lo[1], hi[1]] {
            for z in [lo[2], hi[2]] {
                v.push([x, y, z]);
            }
        }
    }
    v
}

/// Um ponto do sistema do objeto (mm) no mundo (mm).
fn no_mundo_obj(s: &Sessao, id: Id<ObjetoLivre>, p: V3) -> V3 {
    no_mundo(s, id, p)
}

/// Os 8 cantos da caixa do objeto no mundo (mm), na ordem de `cantos_mm`: o AABB da cena não serve girado.
fn cantos_do_objeto_mm(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<V3> {
    cantos_obj_mm(s, id)
        .into_iter()
        .map(|p| no_mundo(s, id, p))
        .collect()
}

/// Uma sessão sobre a caixa de 600 mm, com o objeto girado `graus` em torno de Z (a posição dele).
fn sessao_com_caixa_girada(graus: f64) -> (Sessao, Id<ObjetoLivre>) {
    let geometria = modelo_livre::caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa");
    let mut projeto = modelo::Projeto::novo("Teste");
    let posicao = modelo::Transformacao::rotacao_z(graus);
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
                posicao,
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
fn circulo_com_primeiro_clique_em_volta_do_canto_nos_25_pixels() {
    let mut falhas = Vec::new();
    let mut testados = 0;
    for (dx, dy) in deslocamentos_do_canto() {
        let (mut s, id) = sessao_com_caixa();
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Circulo);
        let c = cantos_mm(&mut s, id);
        let (x, y) = pixel(&mut s, c[1]);
        s.fita_mover(x + dx, y + dy);
        if !captura_e_ponta(&s) {
            continue;
        }
        testados += 1;
        let cid = id_na_cena(&mut s, id);
        let antes = pontos_obj_mm(&s, id);
        s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
        clicar_em_mm(&mut s, id, c[7]);
        let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
        let no_topo_ok = !novos.is_empty() && novos.iter().all(|p| (p[2] - 600.0).abs() < 1e-6);
        if !s.status().contains("Círculo") || !no_topo_ok {
            falhas.push((dx, dy, s.status().to_owned(), novos.len()));
        }
    }
    assert_eq!(testados, 25, "os 25 deslocamentos capturam a ponta");
    assert!(
        falhas.is_empty(),
        "{} de {testados}: {falhas:?}",
        falhas.len()
    );
}

/// Um primeiro clique que cai na face da frente, e não na de cima: o canto (x mín, y mín, z máx) a 1 px para a
/// direita e para baixo (um dos 25; o plano guardado é o da frente, y = 0).
const DESLOCAMENTO_DA_FRENTE: (f64, f64) = (1.0, 1.0);

#[test]
fn previa_do_retangulo_e_o_que_o_clique_grava_com_o_canto_na_frente() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let c = cantos_mm(&mut s, id);
    let (x, y) = pixel(&mut s, c[1]);
    let (dx, dy) = DESLOCAMENTO_DA_FRENTE;
    s.fita_mover(x + dx, y + dy);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
    let q = no_topo(&mut s, id, 0.75, 0.75);
    let (qx, qy) = pixel(&mut s, q);
    s.fita_mover(qx, qy);
    let previa = s.previa_do_desenho_livre();
    assert_eq!(previa.len(), 4, "a prévia é o contorno, com 4 lados");
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let t = vista3d::cena::posicao_do_modelo_livre(s.projeto(), o);
    let pontos_previa: Vec<V3> = previa.iter().flat_map(|l| [l.a, l.b]).collect();
    let antes = pontos_obj_mm(&s, id);
    clicar_em_mm(&mut s, id, q);
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    // O canto inicial já existe: o retângulo grava 3 cantos novos.
    assert_eq!(novos.len(), 3, "o clique grava 3 cantos novos");
    for n in &novos {
        let mundo = t.aplicar(*n);
        assert!(
            pontos_previa.iter().any(|p| dist_mm(*p, mundo) < 1e-6),
            "o canto gravado {mundo:?} não está na prévia"
        );
    }
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
}

#[test]
fn enter_300_200_do_canto_com_o_cursor_no_topo_sai_no_topo() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let c = cantos_mm(&mut s, id);
    let (x, y) = pixel(&mut s, c[1]);
    let (dx, dy) = DESLOCAMENTO_DA_FRENTE;
    s.fita_mover(x + dx, y + dy);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
    let q = no_topo(&mut s, id, 0.8, 0.8);
    let (qx, qy) = pixel(&mut s, q);
    s.fita_mover(qx, qy);
    let antes = pontos_obj_mm(&s, id);
    s.fita_definir_texto("300;200");
    s.enter_de_desenho();
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
    // O canto inicial já existe: 3 cantos novos.
    assert_eq!(
        novos.len(),
        3,
        "um retângulo a partir do canto: 3 cantos novos"
    );
    assert!(
        novos.iter().all(|p| (p[2] - 600.0).abs() < 1e-6),
        "todos no topo: {novos:?}"
    );
    let (lx, ly) = extensoes(&novos);
    assert!(
        ((lx - 300.0).abs() < 1e-6 && (ly - 200.0).abs() < 1e-6)
            || ((lx - 200.0).abs() < 1e-6 && (ly - 300.0).abs() < 1e-6),
        "300 x 200: {lx} x {ly}"
    );
}

/// As extensões em x e em y dos pontos (mm).
fn extensoes(pontos: &[V3]) -> (f64, f64) {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in pontos {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (hi[0] - lo[0], hi[1] - lo[1])
}

#[test]
fn enter_300_200_a_partir_de_uma_aresta_com_o_cursor_no_topo_sai_no_topo() {
    // Os 25 deslocamentos em volta do meio da aresta da frente do topo (x de 0 a 600, y 0, z 600 mm).
    let mut falhas = Vec::new();
    let mut testados = 0;
    for (dx, dy) in deslocamentos_do_canto() {
        let (mut s, id) = sessao_com_caixa();
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Retangulo);
        let c = cantos_mm(&mut s, id);
        let meio = [
            (c[1][0] + c[5][0]) / 2.0,
            (c[1][1] + c[5][1]) / 2.0,
            (c[1][2] + c[5][2]) / 2.0,
        ];
        let (x, y) = pixel(&mut s, meio);
        s.fita_mover(x + dx, y + dy);
        let tipo = s.captura_livre().map(|c| c.tipo);
        if !matches!(
            tipo,
            Some(editor::inferencia::TipoCaptura::Meio | editor::inferencia::TipoCaptura::Aresta)
        ) {
            continue;
        }
        testados += 1;
        let cid = id_na_cena(&mut s, id);
        s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
        let q = no_topo(&mut s, id, 0.8, 0.8);
        let (qx, qy) = pixel(&mut s, q);
        s.fita_mover(qx, qy);
        let antes = pontos_obj_mm(&s, id);
        s.fita_definir_texto("300;200");
        s.enter_de_desenho();
        let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
        let no_topo_ok = !novos.is_empty() && novos.iter().all(|p| (p[2] - 600.0).abs() < 1e-6);
        if !s.status().contains("Retângulo desenhado") || !no_topo_ok {
            falhas.push((dx, dy, s.status().to_owned(), novos.len()));
        }
    }
    assert_eq!(testados, 25, "os 25 deslocamentos caem na aresta");
    assert!(
        falhas.is_empty(),
        "{} de {testados}: {falhas:?}",
        falhas.len()
    );
}

#[test]
fn trava_de_eixo_continua_mandando_sobre_o_plano_da_face() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let c = cantos_mm(&mut s, id);
    let (x, y) = pixel(&mut s, c[1]);
    let (dx, dy) = DESLOCAMENTO_DA_FRENTE;
    s.fita_mover(x + dx, y + dy);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
    // Trava no eixo X: o plano é o de x = 0, mesmo com o segundo ponto no topo (que daria o plano do topo).
    s.alternar_trava_na_edicao(EixoMundo::X);
    let q = no_topo(&mut s, id, 0.8, 0.8);
    let (qx, qy) = pixel(&mut s, q);
    s.fita_mover(qx, qy);
    let antes = pontos_obj_mm(&s, id);
    s.fita_definir_texto("300;200");
    s.enter_de_desenho();
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
    assert_eq!(novos.len(), 3, "o canto inicial já existe");
    assert!(
        novos.iter().all(|p| p[0].abs() < 1e-6),
        "a trava X manda: todos em x = 0: {novos:?}"
    );
}

#[test]
fn segundo_ponto_no_ar_mantem_o_plano_guardado() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let c = cantos_mm(&mut s, id);
    let (x, y) = pixel(&mut s, c[1]);
    let (dx, dy) = DESLOCAMENTO_DA_FRENTE;
    s.fita_mover(x + dx, y + dy);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
    // Um ponto fora da caixa, no chão: nenhuma face que tenha o canto inicial o contém.
    let (ax, ay) = pixel(&mut s, [-300.0, 300.0, 0.0]);
    s.fita_mover(ax, ay);
    let antes = pontos_obj_mm(&s, id);
    s.fita_definir_texto("300;200");
    s.enter_de_desenho();
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
    assert_eq!(novos.len(), 3, "o canto inicial já existe");
    assert!(
        novos.iter().all(|p| p[1].abs() < 1e-6),
        "o plano guardado (da frente, y = 0) fica: {novos:?}"
    );
}

#[test]
fn retangulo_com_primeiro_clique_em_volta_do_canto_em_objeto_girado_30_graus() {
    let mut falhas = Vec::new();
    let mut testados = 0;
    for (dx, dy) in deslocamentos_do_canto() {
        let (mut s, id) = sessao_com_caixa_girada(30.0);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Retangulo);
        let c = cantos_do_objeto_mm(&s, id);
        let (x, y) = pixel(&mut s, c[1]);
        s.fita_mover(x + dx, y + dy);
        if !captura_e_ponta(&s) {
            continue;
        }
        testados += 1;
        let cid = id_na_cena(&mut s, id);
        s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
        let versao = s.versao_do_projeto();
        clicar_em_mm(&mut s, id, c[7]);
        if s.versao_do_projeto() != versao || !s.status().contains("já existe") {
            falhas.push((dx, dy, s.status().to_owned()));
        }
    }
    assert_eq!(testados, 25, "os 25 deslocamentos capturam a ponta");
    assert!(
        falhas.is_empty(),
        "{} de {testados}: {falhas:?}",
        falhas.len()
    );
}

/// O id da face do objeto cuja normal (no sistema do objeto) é `normal` e que contém o vértice de `ponto` (mm).
fn id_da_face_com_normal(s: &Sessao, id: Id<ObjetoLivre>, normal: [f64; 3]) -> u32 {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    let alvos = AlvosLivres::de_modelo(&m);
    let ids: Vec<u32> = alvos
        .faces
        .iter()
        .filter(|f| {
            (f.normal.x - normal[0]).abs() < 1e-9
                && (f.normal.y - normal[1]).abs() < 1e-9
                && (f.normal.z - normal[2]).abs() < 1e-9
        })
        .map(|f| f.id)
        .collect();
    assert_eq!(ids.len(), 1, "uma face com essa normal: {ids:?}");
    ids[0]
}

#[test]
fn segundo_ponto_ja_no_plano_guardado_nao_muda_o_plano() {
    // Plano guardado da frente (y = 0). O segundo ponto, (300, 0, 600), está no plano da frente e na aresta de cima:
    // a de cima também contém o canto e o ponto. Como já está no plano guardado, nada muda: o círculo fica na frente.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Circulo);
    let c = cantos_mm(&mut s, id);
    let (x, y) = pixel(&mut s, c[1]);
    let (dx, dy) = DESLOCAMENTO_DA_FRENTE;
    s.fita_mover(x + dx, y + dy);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
    let antes = pontos_obj_mm(&s, id);
    clicar_em_mm(&mut s, id, [300.0, 0.0, 600.0]);
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Círculo desenhado"), "{}", s.status());
    assert!(
        novos.iter().all(|p| p[1].abs() < 1e-6),
        "o plano guardado (y = 0) fica: {novos:?}"
    );
}

#[test]
fn aresta_de_pe_so_vale_a_face_que_contem_o_ponto_inicial() {
    // Início no meio da aresta vertical da frente com a esquerda, (0, 0, 300). Na câmera do teste, a esquerda está de
    // costas (a aresta é a silhueta). O primeiro clique cai 2 px para dentro da face da frente, e não na aresta: a
    // captura é o meio da aresta, e o plano guardado é o da frente. A face de cima toca a ponta de cima dessa aresta,
    // mas não contém o início: não vale como plano. Com o cursor sobre o topo, o plano fica o da frente, e não o do topo.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let meio = [0.0, 0.0, 300.0];
    let (x, y) = pixel(&mut s, meio);
    let (x, y) = (x + 2.0, y);
    s.fita_mover(x, y);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
    let q = no_topo(&mut s, id, 0.8, 0.8);
    let (qx, qy) = pixel(&mut s, q);
    s.fita_mover(qx, qy);
    let antes = pontos_obj_mm(&s, id);
    s.fita_definir_texto("300;200");
    s.enter_de_desenho();
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
    assert!(
        novos.iter().all(|p| p[1].abs() < 1e-6),
        "o plano é o da frente (o guardado), não o do topo: {novos:?}"
    );
}

#[test]
fn ponto_inicial_na_aresta_do_furo_vale_a_face_com_o_furo() {
    // Uma folha vertical de 600 mm no plano y = 0, com um furo de 100 x 98 mm (x de 300 a 400, z de 2 a 100 mm). O furo
    // sai de desenhar primeiro o retângulo pequeno e depois o grande em volta dele: a face grande fica com o furo. O
    // lado de baixo do furo (z = 2 mm) está junto da borda da folha. Sem a folha no plano XY do canto, o plano guardado
    // seria o horizontal, e a conta só cai na folha se a regra achar a face do furo pelos vértices da aresta do furo.
    let mut m = modelo_livre::ModeloLivre::novo();
    modelo_livre::desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            DVec3::new(0.3, 0.0, 0.002),
            DVec3::new(0.4, 0.0, 0.002),
            DVec3::new(0.4, 0.0, 0.1),
            DVec3::new(0.3, 0.0, 0.1),
        ],
        None,
    )
    .expect("o retângulo do furo");
    modelo_livre::desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.6, 0.0, 0.0),
            DVec3::new(0.6, 0.0, 0.6),
            DVec3::new(0.0, 0.0, 0.6),
        ],
        None,
    )
    .expect("a folha em volta");
    assert!(
        m.modelo().faces.values().any(|f| !f.holes.is_empty()),
        "a face grande tem o furo"
    );
    let (mut s, id) = sessao_com_geometria(para_geometria(&m).expect("geometria"));
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    // O cursor no meio da aresta de baixo do furo, 2 mm abaixo da folha: o raio não acerta face, e a captura é essa
    // aresta do furo (o meio dela), e não a ponta: a aresta do furo é o ponto inicial.
    let fora = no_mundo_obj(&s, id, [350.0, 0.0, -2.0]);
    let (x, y) = pixel(&mut s, fora);
    s.fita_mover(x, y);
    let tipo = s.captura_livre().map(|c| c.tipo);
    assert!(
        matches!(
            tipo,
            Some(editor::inferencia::TipoCaptura::Meio | editor::inferencia::TipoCaptura::Aresta)
        ),
        "a captura é a aresta do furo: {tipo:?}"
    );
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
    let antes = pontos_obj_mm(&s, id);
    clicar_em_mm(&mut s, id, [480.0, 0.0, 480.0]);
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
    assert!(
        novos.iter().all(|p| p[1].abs() < 1e-6),
        "o retângulo do canto do furo sai no plano da folha (y = 0): {novos:?}"
    );
}

#[test]
fn segundo_ponto_na_aresta_de_pe_vale_a_face_de_frente_com_a_camera_girada() {
    // O canto (x mín, y mín, z máx) tem duas faces de pé: a da frente (y mín) e a da esquerda (x mín). Nos azimutes em
    // que só uma delas está de frente para a câmera (0, 45, 225 e 270 graus), o segundo ponto, no meio da aresta de pé,
    // está nas duas: vale a de frente, e não a de costas, que tem o menor id em 225 graus. O primeiro clique cai junto
    // do canto, no topo.
    for azimute in [0.0, 45.0, 225.0, 270.0] {
        for ferramenta in [Ferramenta::Circulo, Ferramenta::Retangulo] {
            let (mut s, id) = sessao_com_caixa();
            entrar(&mut s, id);
            s.definir_azimute_da_camera(azimute);
            s.definir_ferramenta(ferramenta);
            let c = cantos_mm(&mut s, id);
            let (lo, hi) = (c[0], c[7]);
            let meio_do_pe = [lo[0], lo[1], (lo[2] + hi[2]) / 2.0];
            let olho = s.camera_vista().olho;
            let frente_vista = olho[1] < lo[1];
            let esquerda_vista = olho[0] < lo[0];
            assert!(
                frente_vista != esquerda_vista,
                "az {azimute}: precisa de uma só face de pé de frente (olho {olho:?}, canto {lo:?})"
            );
            let no_topo_junto = no_topo(&mut s, id, 0.005, 0.005);
            let (x, y) = pixel(&mut s, no_topo_junto);
            s.fita_mover(x, y);
            assert!(captura_e_ponta(&s), "az {azimute}: o canto é a captura");
            let cid = id_na_cena(&mut s, id);
            s.clicar_em(cid, x, y, Modificadores::default());
            let antes = pontos_obj_mm(&s, id);
            let (ex, ey) = pixel(&mut s, meio_do_pe);
            s.fita_mover(ex, ey);
            let (eixo, valor) = if frente_vista { (1, lo[1]) } else { (0, lo[0]) };
            let (nome, texto) = match ferramenta {
                Ferramenta::Circulo => {
                    s.clicar_em(cid, ex, ey, Modificadores::default());
                    ("Círculo desenhado", "círculo")
                }
                _ => {
                    s.fita_definir_texto("300;200");
                    s.enter_de_desenho();
                    ("Retângulo desenhado", "retângulo")
                }
            };
            assert!(
                s.status().contains(nome),
                "az {azimute}, {texto}: {}",
                s.status()
            );
            let novos: Vec<V3> = novos_pontos(&antes, &pontos_obj_mm(&s, id))
                .into_iter()
                .map(|p| no_mundo(&s, id, p))
                .collect();
            assert!(!novos.is_empty(), "az {azimute}, {texto}: nada gravado");
            assert!(
                novos.iter().all(|p| (p[eixo] - valor).abs() < 1e-6),
                "az {azimute}, {texto}: o plano é o da face de frente (eixo {eixo} = {valor}): {novos:?}"
            );
        }
    }
}

/// Dá `passos` passos de roda para aproximar, com o cursor sobre `px` (pixels), como a roda do mouse faria.
fn aproximar_no_pixel(s: &mut Sessao, px: (f64, f64), passos: usize) {
    for _ in 0..passos {
        s.roda(1.0, px);
    }
}

/// Na paralela, a direção do mundo até o observador: o contrário da direção de visão. O olho é só um ponto de partida
/// do raio, e a distância dele não conta.
fn para_fora_na_paralela(s: &mut Sessao) -> V3 {
    let d = s.camera_vista().direcao_de_visao();
    [-d[0], -d[1], -d[2]]
}

#[test]
fn segundo_ponto_na_aresta_de_pe_em_paralela_com_zoom_vale_a_face_de_frente() {
    // Paralela com 17 passos de zoom no canto (o alvo fica a uns 100 mm do olho, e o canto pode ficar atrás do olho). A
    // face de frente é a de pé cuja normal aponta para o observador. O segundo ponto, 50 mm abaixo do canto, está na
    // aresta de pé, nas duas faces de pé: vale a de frente. A conta antiga (`olho - origem`) inverte o sinal aqui.
    for azimute in [45.0, 225.0] {
        for ferramenta in [Ferramenta::Circulo, Ferramenta::Retangulo] {
            let (mut s, id) = sessao_com_caixa();
            entrar(&mut s, id);
            s.definir_projecao(TipoProjecao::Paralela);
            s.definir_azimute_da_camera(azimute);
            s.definir_ferramenta(ferramenta);
            let c = cantos_mm(&mut s, id);
            let (x, y) = pixel(&mut s, c[1]);
            aproximar_no_pixel(&mut s, (x, y), 17);
            let para_fora = para_fora_na_paralela(&mut s);
            // Uma só das faces de pé (y mínimo e x mínimo) está de frente.
            assert!(
                (para_fora[1] < 0.0) != (para_fora[0] < 0.0),
                "az {azimute}: uma face de pé de frente ({para_fora:?})"
            );
            let (eixo, valor) = if para_fora[1] < 0.0 {
                (1, c[0][1])
            } else {
                (0, c[0][0])
            };
            let (x, y) = pixel(&mut s, c[1]);
            s.fita_mover(x + 1.0, y + 1.0);
            assert!(captura_e_ponta(&s), "az {azimute}: o canto é a captura");
            let cid = id_na_cena(&mut s, id);
            s.clicar_em(cid, x + 1.0, y + 1.0, Modificadores::default());
            let q = [c[0][0], c[0][1], c[7][2] - 50.0];
            let (ex, ey) = pixel(&mut s, q);
            s.fita_mover(ex, ey);
            let antes = pontos_obj_mm(&s, id);
            let nome = match ferramenta {
                Ferramenta::Circulo => {
                    s.clicar_em(cid, ex, ey, Modificadores::default());
                    "Círculo desenhado"
                }
                _ => {
                    s.fita_definir_texto("300;200");
                    s.enter_de_desenho();
                    "Retângulo desenhado"
                }
            };
            assert!(
                s.status().contains(nome),
                "az {azimute}, {ferramenta:?}: {}",
                s.status()
            );
            let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
            assert!(
                !novos.is_empty(),
                "az {azimute}, {ferramenta:?}: nada gravado"
            );
            assert!(
                novos.iter().all(|p| (p[eixo] - valor).abs() < 1e-6),
                "az {azimute}, {ferramenta:?}: o plano é o da face de frente (eixo {eixo} = {valor}): {novos:?}"
            );
        }
    }
}

#[test]
fn primeiro_clique_vertical_em_paralela_com_zoom_escolhe_o_plano_pela_vista() {
    // Vista rasante (3 graus), paralela e zoom de 17 passos no canto. Com o cursor 4 px acima do canto, fora da caixa,
    // não há face sob o cursor, e o plano do primeiro clique é vertical: o do lado de mais frente, pela direção até o
    // observador. A conta antiga (`olho - origem`) erra aqui: com o alvo levado ao canto, o olho sai da linha de visão e
    // a vista inclina tanto que, a 30 graus, o plano sai horizontal. A forma vai para fora da caixa, para não se fundir
    // com a face que a caixa tem no mesmo plano. Só o plano é conferido: o sentido da normal, com a forma para o lado
    // negativo do eixo, fica de fora (`cantos_do_retangulo` corrige o sentido só pelo produto u x v).
    for azimute in [30.0, 120.0, 210.0] {
        let (mut s, id) = sessao_com_caixa();
        entrar(&mut s, id);
        s.definir_projecao(TipoProjecao::Paralela);
        s.definir_elevacao_da_camera(3.0);
        s.definir_azimute_da_camera(azimute);
        s.definir_ferramenta(Ferramenta::Retangulo);
        let c = cantos_mm(&mut s, id);
        let (x, y) = pixel(&mut s, c[1]);
        aproximar_no_pixel(&mut s, (x, y), 17);
        let (x, y) = pixel(&mut s, c[1]);
        let (px, py) = (x, y - 4.0);
        s.fita_mover(px, py);
        assert!(captura_e_ponta(&s), "az {azimute}: o canto é a captura");
        let cid = id_na_cena(&mut s, id);
        s.clicar_em(cid, px, py, Modificadores::default());
        // O plano que a regra pede: vertical, com a normal Y se o observador está mais na direção de Y, senão X. O lado
        // de fora da caixa nesse plano: a caixa vai de 0 a 600 mm, então é o sentido negativo do outro eixo.
        let para_fora = para_fora_na_paralela(&mut s);
        let (eixo, fora) = if para_fora[1].abs() >= para_fora[0].abs() {
            (1, [-1.0, 0.0, 0.0])
        } else {
            (0, [0.0, -1.0, 0.0])
        };
        // O segundo ponto: 40 mm para fora e 20 mm acima do canto (no plano esperado), com a medida 30 x 20 mm.
        let fora_do_canto = [
            c[1][0] + 40.0 * fora[0],
            c[1][1] + 40.0 * fora[1],
            c[1][2] + 20.0,
        ];
        let (sx, sy) = pixel(&mut s, fora_do_canto);
        s.fita_mover(sx, sy);
        s.fita_definir_texto("30;20");
        s.enter_de_desenho();
        assert!(
            s.status().contains("Retângulo desenhado"),
            "az {azimute}: {}",
            s.status()
        );
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        let alvos = AlvosLivres::de_modelo(&m);
        // A face nova é a que tem um canto a 20 mm acima do topo (a caixa vai até 600 mm).
        let novas: Vec<_> = alvos
            .faces
            .iter()
            .filter(|f| f.triangulos.iter().flatten().any(|v| v.z > 0.61))
            .collect();
        assert_eq!(
            novas.len(),
            1,
            "az {azimute}: a forma não saiu acima do topo, num plano vertical (o plano saiu horizontal?)"
        );
        let n = novas[0].normal;
        assert!(
            n[eixo].abs() > 0.999,
            "az {azimute}: o plano é o vertical esperado (eixo {eixo}): {n:?}"
        );
    }
}

#[test]
fn segundo_ponto_em_duas_faces_de_frente_vale_a_de_menor_id() {
    // Azimute 315 graus: a câmera vê as faces de cima (+Z) e da esquerda (-X), e as duas contêm o canto (0, 0, 600) e o
    // segundo ponto (0, 300, 600), na aresta de cima do lado esquerdo. Com o plano guardado da frente (y = 0), o
    // desempate é só pelo id: vale a de menor id, e não a visibilidade.
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_azimute_da_camera(315.0);
    s.definir_ferramenta(Ferramenta::Circulo);
    let c = cantos_mm(&mut s, id);
    let (x, y) = pixel(&mut s, c[1]);
    let (dx, dy) = DESLOCAMENTO_DA_FRENTE;
    s.fita_mover(x + dx, y + dy);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
    let topo = id_da_face_com_normal(&s, id, [0.0, 0.0, 1.0]);
    let esquerda = id_da_face_com_normal(&s, id, [-1.0, 0.0, 0.0]);
    assert!(
        topo < esquerda,
        "a de cima tem o menor id ({topo} < {esquerda}): o teste prova o desempate"
    );
    let q = [0.0, 300.0, 600.0];
    let antes = pontos_obj_mm(&s, id);
    clicar_em_mm(&mut s, id, q);
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Círculo desenhado"), "{}", s.status());
    assert!(!novos.is_empty());
    assert!(
        novos.iter().all(|p| (p[2] - 600.0).abs() < 1e-6),
        "a de cima (menor id, {topo}) vale: {novos:?}"
    );
}

#[test]
fn segundo_ponto_na_aresta_de_pe_em_objeto_girado_vale_a_face_de_frente_no_mundo() {
    // Objeto girado 30 graus em torno de Z. A face de frente é a de pé (do sistema do objeto) cuja normal, no mundo,
    // aponta para o olho. A conta é feita aqui no mundo, independente do código. Só alguns azimutes têm uma só face de pé
    // de frente: 45, 90, 225, 270, 280 e 290 (em 0, 135, 180 e 315 a regra cai no desempate ou em nenhuma face). De 270 a
    // 300, a conta com o olho do mundo (sem passar para o objeto) escolhe outra face: é o que este trecho pega.
    for azimute in [45.0, 90.0, 225.0, 270.0, 280.0, 290.0] {
        let (mut s, id) = sessao_com_caixa_girada(30.0);
        entrar(&mut s, id);
        s.definir_azimute_da_camera(azimute);
        s.definir_ferramenta(Ferramenta::Circulo);
        let c = cantos_do_objeto_mm(&s, id);
        let olho = s.camera_vista().olho;
        let canto_w = c[1];
        // Normais das duas faces de pé do canto (x mínimo e y mínimo), no mundo, e a da frente: a que vê o olho.
        let normal_w = |n: V3| {
            let a = no_mundo(&s, id, n);
            let b = no_mundo(&s, id, [0.0; 3]);
            [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
        };
        let para_o_olho = |n: V3| {
            let v = [
                olho[0] - canto_w[0],
                olho[1] - canto_w[1],
                olho[2] - canto_w[2],
            ];
            n[0] * v[0] + n[1] * v[1] + n[2] * v[2]
        };
        let frente_y = para_o_olho(normal_w([0.0, -1.0, 0.0])) > 0.0;
        let frente_x = para_o_olho(normal_w([-1.0, 0.0, 0.0])) > 0.0;
        assert!(
            frente_y != frente_x,
            "az {azimute}: uma só face de pé de frente (y {frente_y}, x {frente_x})"
        );
        let (eixo, valor) = if frente_y { (1, 0.0) } else { (0, 0.0) };
        let (x, y) = pixel(&mut s, canto_w);
        s.fita_mover(x + 1.0, y + 1.0);
        if !captura_e_ponta(&s) {
            panic!("az {azimute}: o canto girado é a captura");
        }
        let cid = id_na_cena(&mut s, id);
        s.clicar_em(cid, x + 1.0, y + 1.0, Modificadores::default());
        let antes = pontos_obj_mm(&s, id);
        // O segundo ponto, 50 mm abaixo do canto, na aresta de pé (no objeto).
        let q = no_mundo(&s, id, [0.0, 0.0, 550.0]);
        let (ex, ey) = pixel(&mut s, q);
        s.fita_mover(ex, ey);
        s.clicar_em(cid, ex, ey, Modificadores::default());
        let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
        assert!(
            s.status().contains("Círculo desenhado"),
            "az {azimute}: {}",
            s.status()
        );
        assert!(!novos.is_empty(), "az {azimute}: nada gravado");
        assert!(
            novos.iter().all(|p| (p[eixo] - valor).abs() < 1e-6),
            "az {azimute}: o plano é o da face de frente no mundo (eixo {eixo}): {novos:?}"
        );
    }
}

#[test]
fn folha_solta_vista_pelo_avesso_vale_o_seu_plano() {
    // Uma folha vertical de 600 mm no plano y = 0, sem caixa: é a única face que contém o canto e o segundo ponto. O
    // plano guardado seria o horizontal (XY) pelo canto, que não contém o segundo ponto: a folha só vale se a regra a
    // achar, mesmo vista pelo avesso (a câmera do lado de trás da normal).
    let mut m = modelo_livre::ModeloLivre::novo();
    modelo_livre::desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.6, 0.0, 0.0),
            DVec3::new(0.6, 0.0, 0.6),
            DVec3::new(0.0, 0.0, 0.6),
        ],
        None,
    )
    .expect("a folha");
    let alvos = AlvosLivres::de_modelo(&m);
    assert_eq!(alvos.faces.len(), 1, "uma folha só");
    let normal = alvos.faces[0].normal;
    let (mut s, id) = sessao_com_geometria(para_geometria(&m).expect("geometria"));
    entrar(&mut s, id);
    // A câmera do lado de trás da normal: o produto da normal pelo olho (a origem da folha é (0, 0, 0)) dá negativo.
    s.definir_azimute_da_camera(if normal.y > 0.0 { 0.0 } else { 180.0 });
    let olho = s.camera_vista().olho;
    assert!(
        normal.y * olho[1] < 0.0,
        "a câmera vê o avesso da folha (olho {olho:?}, normal {normal:?})"
    );
    s.definir_ferramenta(Ferramenta::Retangulo);
    // O primeiro clique é 3 mm abaixo do canto (0, 0, 0): o raio não acerta a folha, e a captura é o canto.
    let fora = pixel(&mut s, [0.0, 0.0, -3.0]);
    s.fita_mover(fora.0, fora.1);
    assert!(captura_e_ponta(&s), "o canto da folha é a captura");
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, fora.0, fora.1, Modificadores::default());
    let antes = pontos_obj_mm(&s, id);
    clicar_em_mm(&mut s, id, [300.0, 0.0, 300.0]);
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
    assert!(
        novos.iter().all(|p| p[1].abs() < 1e-6),
        "o retângulo fica no plano da folha (y = 0): {novos:?}"
    );
}

#[test]
fn arrasto_a_partir_do_canto_grava_o_retangulo_do_aperto_a_soltura() {
    let (mut s, id) = sessao_com_caixa();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let cid = id_na_cena(&mut s, id);
    let p_aperto = no_topo(&mut s, id, 0.005, 0.005);
    let (ax, ay) = pixel(&mut s, p_aperto);
    let q = no_topo(&mut s, id, 0.8, 0.8);
    let (bx, by) = pixel(&mut s, q);
    s.fita_mover(ax, ay);
    s.desenho_apertar((ax, ay));
    s.fita_mover(bx, by);
    let antes = pontos_obj_mm(&s, id);
    s.soltar_com_desenho(cid, (ax, ay), (bx, by), Modificadores::default(), 4.0);
    let novos = novos_pontos(&antes, &pontos_obj_mm(&s, id));
    assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
    assert_eq!(
        novos.len(),
        3,
        "o canto do aperto já existe: 3 cantos novos"
    );
    assert!(
        novos.iter().all(|p| (p[2] - 600.0).abs() < 1e-6),
        "todos no topo: {novos:?}"
    );
    let (lx, ly) = extensoes(&novos);
    assert!(
        (lx - 480.0).abs() < 1e-3 && (ly - 480.0).abs() < 1e-3,
        "do canto (0, 0) ao ponto de soltura (480, 480): {lx} x {ly}"
    );
}

/// A caixa de 600 mm com `n` linhas soltas acima dela (o peso de 20 mil entidades da medida de tempo).
fn caixa_com_linhas(n: usize) -> modelo::GeometriaLivre {
    let caixa = modelo_livre::caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa");
    let (mut m, _) = de_geometria(&caixa).expect("a caixa abre");
    m.operar(None, |modelo| {
        for i in 0..n {
            let y = 0.01 + (i as f64) * (0.58 / n as f64);
            modelo.draw_line(DVec3::new(0.02, y, 1.0), DVec3::new(0.58, y, 1.0))?;
        }
        Ok(())
    })
    .expect("linhas");
    para_geometria(&m).expect("geometria")
}

#[test]
#[ignore = "medida de tempo com 20 mil entidades: rodar com --release --ignored"]
fn medida_movimento_do_retangulo_com_20_mil_entidades() {
    use std::time::Instant;
    let (mut s, id) = sessao_com_geometria(caixa_com_linhas(20_000));
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let canto = no_mundo_obj(&s, id, [0.0, 0.0, 600.0]);
    let (x, y) = pixel(&mut s, canto);
    let (dx, dy) = DESLOCAMENTO_DA_FRENTE;
    s.fita_mover(x + dx, y + dy);
    let cid = id_na_cena(&mut s, id);
    s.clicar_em(cid, x + dx, y + dy, Modificadores::default());
    let topo = no_mundo_obj(&s, id, [480.0, 480.0, 600.0]);
    let (tx, ty) = pixel(&mut s, topo);
    let frente = no_mundo_obj(&s, id, [480.0, 0.0, 300.0]);
    let (fx, fy) = pixel(&mut s, frente);
    let mut busca = Vec::new();
    let mut sem_busca = Vec::new();
    for j in 0..30usize {
        let t = Instant::now();
        s.fita_mover(tx + (j % 3) as f64 * 0.5, ty + (j / 3) as f64 * 0.5);
        busca.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        s.fita_mover(fx + (j % 3) as f64 * 0.5, fy + (j / 3) as f64 * 0.5);
        sem_busca.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let resumo = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() - 1])
    };
    let (m1, p1, x1) = resumo(&mut busca);
    let (m2, p2, x2) = resumo(&mut sem_busca);
    println!(
        "MOVIMENTO RETANGULO (busca, cursor no topo): mediana {m1:.2} ms, p95 {p1:.2} ms, máx {x1:.2} ms"
    );
    println!(
        "MOVIMENTO RETANGULO (sem busca, cursor na frente): mediana {m2:.2} ms, p95 {p2:.2} ms, máx {x2:.2} ms"
    );
}

#[test]
fn conta_nos_dois_lados_do_retangulo() {
    for (texto, altura) in [("600-18 x 400+20", 0.420), ("600-18;400", 0.400)] {
        let (mut s, id) = sessao_com_caixa();
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Retangulo);
        let inicio = cantos_mm(&mut s, id)[1];
        clicar_em_mm(&mut s, id, inicio);
        let q = no_topo(&mut s, id, 0.8, 0.8);
        let (x, y) = pixel(&mut s, q);
        s.fita_mover(x, y);
        let antes = s.projeto().clone();
        s.fita_definir_texto("18-18;400");
        s.enter_de_desenho();
        assert!(
            s.status()
                .contains(&editor::ErroMedida::NaoPositiva.to_string()),
            "{}",
            s.status()
        );
        assert_eq!(*s.projeto(), antes);
        s.fita_definir_texto(texto);
        s.enter_de_desenho();
        let objeto = s.projeto().modelos_livres().obter(id).unwrap();
        let (modelo, _) = de_geometria(&objeto.geometria).unwrap();
        let oposto = DVec3::new(0.582, altura, 0.6);
        assert!(
            modelo
                .modelo()
                .vertices
                .values()
                .any(|v| v.p.distance(oposto) < 1e-9),
            "{texto}: {}",
            s.status()
        );
    }
}
