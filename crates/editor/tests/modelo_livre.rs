//! Modelo livre na sessão (PR 1C): inserir a caixa de 600 mm (um passo de desfazer, selecionada, nome em
//! série), o cache da malha (só se refaz quando a geometria muda), mover pelos números sem tesselar, a recusa
//! em projeto só para leitura e no arquivo cheio, e a geometria que não abre (aviso, objeto no projeto, fora da
//! cena).

use std::collections::BTreeMap;

use arquivo::Limites;
use editor::{ErroModeloLivre, Item, Sessao};
use modelo::{Ambiente, GeometriaLivre, Id, ObjetoLivre, Projeto, Transformacao};
use vista3d::ReferenciaObjeto;

fn tem_modelo_na_cena(s: &mut Sessao) -> bool {
    s.cena_da_obra()
        .objetos
        .iter()
        .any(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. }))
}

fn nomes(s: &Sessao) -> Vec<String> {
    let mut v: Vec<String> = s
        .projeto()
        .modelos_livres()
        .iter()
        .map(|(_, o)| o.nome.clone())
        .collect();
    v.sort();
    v
}

#[test]
fn inserir_cria_caixa_de_600_mm_selecionada_e_aparece_na_cena() {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    let objeto = s.projeto().modelos_livres().obter(id).expect("no projeto");
    assert_eq!(objeto.nome, "Modelo livre");
    assert!(tem_modelo_na_cena(&mut s));
    assert!(s.selecao().contem(Item::ModeloLivre(id)));
    assert_eq!(s.tesselacoes_de_modelos_livres(), 1);
    // A caixa tem 600 mm de lado: a malha vai de 0 a 600 em cada eixo do objeto.
    let malha = s.malha_do_modelo_livre(id).expect("malha");
    let max = malha.malha.posicoes.iter().fold([f64::MIN; 3], |m, p| {
        [m[0].max(p[0]), m[1].max(p[1]), m[2].max(p[2])]
    });
    assert!((max[0] - 600.0).abs() < 1e-6, "{max:?}");
    assert!((max[1] - 600.0).abs() < 1e-6, "{max:?}");
    assert!((max[2] - 600.0).abs() < 1e-6, "{max:?}");
}

#[test]
fn nomes_seguem_a_serie_e_inserir_duas_vezes_da_dois_objetos() {
    let mut s = Sessao::nova();
    s.inserir_modelo_livre().expect("primeira");
    s.inserir_modelo_livre().expect("segunda");
    s.inserir_modelo_livre().expect("terceira");
    assert_eq!(
        nomes(&s),
        vec!["Modelo livre", "Modelo livre 2", "Modelo livre 3"]
    );
}

#[test]
fn inserir_e_um_passo_de_desfazer_e_o_refazer_volta_com_a_malha_nova() {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    assert_eq!(s.tesselacoes_de_modelos_livres(), 1);

    assert!(s.desfazer().is_some());
    assert!(s.projeto().modelos_livres().obter(id).is_none());
    assert!(!tem_modelo_na_cena(&mut s));

    assert!(s.refazer().is_some());
    assert!(s.projeto().modelos_livres().obter(id).is_some());
    assert!(tem_modelo_na_cena(&mut s));
    // Refazer põe a geometria de volta: é uma mudança de geometria, então a malha é refeita uma vez.
    assert_eq!(s.tesselacoes_de_modelos_livres(), 2);
}

#[test]
fn mover_pelos_numeros_nao_tesela_de_novo() {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    let antes = s
        .projeto()
        .modelos_livres()
        .obter(id)
        .expect("objeto")
        .posicao
        .translacao;
    s.posicionar_modelo_livre(id, 2000.0, 1500.0, 300.0, 45.0)
        .expect("mover");
    let depois = s
        .projeto()
        .modelos_livres()
        .obter(id)
        .expect("objeto")
        .posicao
        .translacao;
    assert_ne!(antes, depois, "o objeto saiu do lugar");
    for _ in 0..3 {
        s.cena_da_obra();
    }
    assert_eq!(
        s.tesselacoes_de_modelos_livres(),
        1,
        "mover e remontar a cena não refazem a malha"
    );
}

#[test]
fn projeto_so_para_leitura_recusa_a_insercao_sem_mudar_nada() {
    let mut s = Sessao::nova();
    s.definir_somente_leitura(true);
    let erro = s.inserir_modelo_livre().expect_err("somente leitura");
    assert!(matches!(erro, ErroModeloLivre::SomenteLeitura));
    assert!(nomes(&s).is_empty());
    assert!(s.selecao().e_vazia());
}

#[test]
fn arquivo_cheio_recusa_a_insercao_e_nada_muda() {
    let mut s = Sessao::nova();
    let limites = Limites {
        max_total_json: 1,
        ..Limites::default()
    };
    let erro = s
        .inserir_modelo_livre_com_limites(&limites)
        .expect_err("sem espaço");
    match erro {
        ErroModeloLivre::Espaco(frase) => assert!(frase.contains("Nada foi inserido"), "{frase}"),
        outro => panic!("erro inesperado: {outro}"),
    }
    assert!(nomes(&s).is_empty());
    assert_eq!(s.tesselacoes_de_modelos_livres(), 0);
}

/// Um projeto com um modelo livre (de geometria válida ou não), para abrir como se viesse do arquivo.
fn projeto_com_modelo(geometria: GeometriaLivre, nome: &str) -> (Projeto, Id<ObjetoLivre>) {
    let mut projeto = Projeto::novo("Teste");
    let (id, _) = projeto
        .transacao("Montar", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: nome.into(),
                posicao: Transformacao {
                    translacao: [0.0, 0.0, 0.0],
                    rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                },
                geometria,
                etiquetas: Vec::new(),
            }))
        })
        .expect("montar");
    (projeto, id)
}

#[test]
fn modelo_que_nao_abre_vira_aviso_fica_no_projeto_e_fora_da_cena() {
    // Formato certo, sem seções: o projeto aceita (o formato é o do arquivo), mas a leitura não abre.
    let ruim = GeometriaLivre {
        formato: modelo::FORMATO_GEOMETRIA_LIVRE,
        secoes: BTreeMap::new(),
    };
    let (projeto, id) = projeto_com_modelo(ruim, "Gaveta estragada");
    let (mut s, avisos) = Sessao::de_arquivo(projeto, &BTreeMap::new());

    let texto: Vec<String> = avisos.iter().map(|a| a.to_string()).collect();
    assert!(
        texto
            .iter()
            .any(|t| t.contains("Gaveta estragada") && t.contains("Nada foi apagado")),
        "{texto:?}"
    );
    // O objeto continua no projeto (nada foi apagado) e não aparece na cena.
    assert!(s.projeto().modelos_livres().obter(id).is_some());
    assert!(!tem_modelo_na_cena(&mut s));
}

#[test]
fn modelo_valido_aberto_do_arquivo_aparece_sem_aviso_e_tesela_uma_vez() {
    let caixa = modelo_livre::caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa");
    let (projeto, id) = projeto_com_modelo(caixa, "Caixa");
    let (mut s, avisos) = Sessao::de_arquivo(projeto, &BTreeMap::new());
    assert!(
        !avisos
            .iter()
            .any(|a| a.to_string().contains("modelo livre")),
        "sem aviso de modelo livre"
    );
    assert!(tem_modelo_na_cena(&mut s));
    s.cena_da_obra();
    assert_eq!(s.tesselacoes_de_modelos_livres(), 1);
    assert!(s.malha_do_modelo_livre(id).is_some());
}

// ------------------------------------------------------------------ apagar, girar, selecionar, medidas, aviso

use editor::Alvo;
use editor::mouse::Modificadores;
use editor::planta::TeclaDeComando;
use editor::selecao::Retangulo;
use editor::{TipoProjecao, VistaPronta};

/// A caixa do modelo livre, na tela (vista de cima, paralela), como retângulo.
const LARGURA_TELA: f64 = 1000.0;
const ALTURA_TELA: f64 = 700.0;

fn preparar_vista(s: &mut Sessao) {
    s.definir_viewport(LARGURA_TELA, ALTURA_TELA);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    s.enquadrar_tudo();
}

fn retangulo_na_tela(s: &mut Sessao, id: Id<ObjetoLivre>) -> Retangulo {
    let cena = s.cena();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { objeto } if objeto == id))
        .expect("modelo livre na cena");
    let cam = s.camera_vista();
    Retangulo::de_pontos(objeto.malha.posicoes.iter().map(|p| {
        cam.projetar(*p, LARGURA_TELA, ALTURA_TELA)
            .map(|(x, y, _)| (x, y))
            .expect("projeta")
    }))
    .expect("retângulo")
}

/// Uma sessão nova com a caixa, na vista de cima, e a caixa de seleção `inicio → fim` aplicada. Devolve se a
/// caixa do modelo ficou selecionada.
fn selecionou_com_caixa(inicio: (f64, f64), fim: (f64, f64)) -> bool {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    preparar_vista(&mut s);
    s.selecionar_caixa(inicio, fim, Modificadores::NENHUM);
    s.selecao().contem(Item::ModeloLivre(id))
}

#[test]
fn caixa_de_selecao_da_esquerda_para_a_direita_pega_so_o_que_esta_inteiro() {
    let (x0, y0, x1, y1, meio_x, meio_y) = {
        let mut s = Sessao::nova();
        let _ = s.inserir_modelo_livre().expect("inserir");
        preparar_vista(&mut s);
        let id = s
            .projeto()
            .modelos_livres()
            .iter()
            .next()
            .expect("objeto")
            .0;
        let r = retangulo_na_tela(&mut s, id);
        (
            r.x0,
            r.y0,
            r.x1,
            r.y1,
            (r.x0 + r.x1) / 2.0,
            (r.y0 + r.y1) / 2.0,
        )
    };
    // Da esquerda para a direita (fim à direita do início): a caixa tem que caber inteira.
    assert!(
        selecionou_com_caixa((x0 - 5.0, y0 - 5.0), (x1 + 5.0, y1 + 5.0)),
        "inteira dentro: pega"
    );
    assert!(
        !selecionou_com_caixa((x0 - 5.0, y0 - 5.0), (meio_x, meio_y)),
        "só um pedaço: não pega"
    );
}

#[test]
fn caixa_de_selecao_da_direita_para_a_esquerda_pega_o_que_toca() {
    let (x1, y1) = {
        let mut s = Sessao::nova();
        let _ = s.inserir_modelo_livre().expect("inserir");
        preparar_vista(&mut s);
        let id = s
            .projeto()
            .modelos_livres()
            .iter()
            .next()
            .expect("objeto")
            .0;
        let r = retangulo_na_tela(&mut s, id);
        (r.x1, r.y1)
    };
    // Um retângulo que só encosta no canto de baixo-direita da caixa: da direita para a esquerda, pega.
    assert!(
        selecionou_com_caixa((x1 + 5.0, y1 + 5.0), (x1 - 5.0, y1 - 5.0)),
        "toca no canto: pega"
    );
    // O mesmo retângulo da esquerda para a direita não pega, porque a caixa não está inteira dentro.
    assert!(
        !selecionou_com_caixa((x1 - 5.0, y1 - 5.0), (x1 + 5.0, y1 + 5.0)),
        "só toca: não pega"
    );
}

#[test]
fn apagar_modelo_livre_e_um_passo_de_desfazer_e_some_da_cena() {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    assert!(tem_modelo_na_cena(&mut s));
    s.apagar_modelo_livre(id).expect("apagar");
    assert!(s.projeto().modelos_livres().obter(id).is_none());
    assert!(!tem_modelo_na_cena(&mut s));
    assert!(s.selecao().e_vazia(), "a seleção sai do objeto apagado");

    assert!(s.desfazer().is_some(), "o apagar é um passo");
    assert!(s.projeto().modelos_livres().obter(id).is_some());
    assert!(tem_modelo_na_cena(&mut s));
    assert!(s.desfazer().is_some(), "a inserção é o passo seguinte");
    assert!(s.projeto().modelos_livres().obter(id).is_none());
}

#[test]
fn apagar_recusa_somente_leitura_e_objeto_que_nao_existe_sem_mudar_nada() {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.apagar_modelo_livre(id),
        Err(ErroModeloLivre::SomenteLeitura)
    ));
    assert!(s.projeto().modelos_livres().obter(id).is_some());
    s.definir_somente_leitura(false);
    s.apagar_modelo_livre(id).expect("apagar");
    assert!(matches!(
        s.apagar_modelo_livre(id),
        Err(ErroModeloLivre::Inexistente)
    ));
}

#[test]
fn r_e_shift_r_giram_o_modelo_livre_selecionado_em_passos_de_desfazer() {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    let giro = |s: &Sessao| s.posicao_do_alvo(Alvo::ModeloLivre(id)).expect("posição").3;
    // R gira no sentido positivo; um passo.
    assert!(s.girar_decoracao_ativa(15.0).expect("R"));
    assert!((giro(&s) - 15.0).abs() < 1e-6, "{}", giro(&s));
    assert!(s.desfazer().is_some());
    assert!(giro(&s).abs() < 1e-6, "o desfazer volta o giro");
    // Shift+R gira no sentido contrário: 15 graus a menos dá 345.
    assert!(s.girar_decoracao_ativa(-15.0).expect("Shift+R"));
    assert!((giro(&s) - 345.0).abs() < 1e-6, "{}", giro(&s));
    // Sem seleção, nada gira; somente leitura recusa.
    let mut vazia = Sessao::nova();
    assert!(!vazia.girar_decoracao_ativa(15.0).expect("sem seleção"));
    s.definir_somente_leitura(true);
    assert!(s.girar_decoracao_ativa(15.0).is_err());
}

#[test]
fn medidas_da_caixa_saem_sem_montar_a_cena_depois_de_desfazer_e_ao_abrir() {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    s.desfazer();
    s.refazer();
    s.atualizar_modelos_livres();
    assert_eq!(s.medidas_do_modelo_livre(id), Some([600.0, 600.0, 600.0]));

    // Abrir o arquivo: as medidas já estão, sem montar a cena.
    let caixa = modelo_livre::caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa");
    let (projeto, id_aberto) = projeto_com_modelo(caixa, "Caixa");
    let (s_aberta, _) = Sessao::de_arquivo(projeto, &BTreeMap::new());
    assert_eq!(
        s_aberta.medidas_do_modelo_livre(id_aberto),
        Some([600.0, 600.0, 600.0])
    );
}

#[test]
fn malha_incompleta_vira_aviso_na_abertura_e_o_objeto_fica_no_projeto() {
    let geometria =
        modelo_livre::para_geometria(&modelo_livre::casos::modelo_acima_do_teto_de_cantos())
            .expect("grava");
    let (projeto, id) = projeto_com_modelo(geometria, "Anel grande");
    let (s, avisos) = Sessao::de_arquivo(projeto, &BTreeMap::new());
    let texto: Vec<String> = avisos.iter().map(|a| a.to_string()).collect();
    assert!(
        texto
            .iter()
            .any(|t| t.contains("Anel grande") && t.contains("Nada foi apagado")),
        "{texto:?}"
    );
    assert!(
        s.projeto().modelos_livres().obter(id).is_some(),
        "o objeto fica no projeto"
    );
    assert_eq!(
        s.modelos_livres_com_malha_incompleta(),
        vec!["Anel grande".to_string()]
    );
}

// ---- arrasto e as operações que o cancelam (revisão 1C: B1, I1, I2 e I3)

fn posicao_do_modelo(s: &Sessao, m: Id<ObjetoLivre>) -> [f64; 3] {
    s.projeto()
        .modelos_livres()
        .obter(m)
        .expect("modelo livre no projeto")
        .posicao
        .translacao
}

fn id_do_modelo_na_cena(s: &mut Sessao, m: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { objeto } if objeto == m))
        .expect("modelo livre na cena")
        .id
}

/// A caixa selecionada na vista de cima, com o cursor no centro dela (onde o mouse a acerta).
fn selecionar_pelo_centro(s: &mut Sessao, m: Id<ObjetoLivre>) -> (u32, (f64, f64)) {
    preparar_vista(s);
    let r = retangulo_na_tela(s, m);
    let centro = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    let id = id_do_modelo_na_cena(s, m);
    s.clicar_em(id, centro.0, centro.1, Modificadores::NENHUM);
    assert!(s.selecao().contem(Item::ModeloLivre(m)), "selecionada");
    (id, centro)
}

/// B1: o arrasto que o app faz (`alvo_arrastavel_no_id` no aperto, `iniciar_arrasto` ao mover, a prévia com
/// `atualizar_arrasto_decoracao`, `finalizar_arrasto_decoracao` ao soltar) move o modelo livre num passo só de
/// desfazer. Esc no meio cancela: a posição volta e nenhum passo entra.
#[test]
fn arrasto_pelo_caminho_do_app_move_o_modelo_livre_em_um_passo_e_o_esc_cancela() {
    let mut s = Sessao::nova();
    let m = s.inserir_modelo_livre().expect("inserir");
    let (id, (cx, cy)) = selecionar_pelo_centro(&mut s, m);
    let antes = posicao_do_modelo(&s, m);
    let passos = s.historico().passos_desfazer();

    // O aperto do botão: o app pergunta ao editor qual alvo pode ser arrastado.
    let alvo = s
        .alvo_arrastavel_no_id(id)
        .expect("modelo livre selecionado pode ser arrastado");
    assert_eq!(alvo, Alvo::ModeloLivre(m));

    // Esc no meio do arrasto.
    s.iniciar_arrasto(alvo, cx, cy).expect("inicia o arrasto");
    s.atualizar_arrasto_decoracao(cx + 200.0, cy - 150.0);
    assert_ne!(posicao_do_modelo(&s, m), antes, "a prévia já move a caixa");
    s.tecla_esc();
    assert!(!s.arrastando_decoracao(), "Esc cancela o arrasto");
    assert_eq!(posicao_do_modelo(&s, m), antes, "Esc devolve a posição");
    assert_eq!(
        s.historico().passos_desfazer(),
        passos,
        "Esc não cria passo"
    );

    // Arrasto que solta: um passo, e um só desfazer volta à posição exata de antes.
    s.iniciar_arrasto(alvo, cx, cy).expect("inicia de novo");
    s.atualizar_arrasto_decoracao(cx + 120.0, cy - 80.0);
    s.atualizar_arrasto_decoracao(cx + 200.0, cy - 150.0);
    assert!(s.finalizar_arrasto_decoracao().expect("solta"));
    assert_ne!(posicao_do_modelo(&s, m), antes, "o arrasto moveu a caixa");
    assert_eq!(s.historico().passos_desfazer(), passos + 1, "um passo só");
    assert!(s.desfazer().is_some());
    assert_eq!(
        posicao_do_modelo(&s, m),
        antes,
        "o desfazer volta à posição exata"
    );
    assert_eq!(s.historico().passos_desfazer(), passos);
}

/// I2: apagar no meio do arrasto cancela o arrasto antes. O desfazer do apagar devolve a posição de antes do
/// arrasto, e não a prévia (a prévia nunca foi passo).
#[test]
fn apagar_no_meio_do_arrasto_cancela_o_arrasto_e_o_desfazer_volta_a_posicao_de_antes() {
    let mut s = Sessao::nova();
    let m = s.inserir_modelo_livre().expect("inserir");
    let (id, (cx, cy)) = selecionar_pelo_centro(&mut s, m);
    let antes = posicao_do_modelo(&s, m);
    let alvo = s.alvo_arrastavel_no_id(id).expect("arrastável");
    s.iniciar_arrasto(alvo, cx, cy).expect("inicia");
    s.atualizar_arrasto_decoracao(cx + 200.0, cy - 150.0);

    s.apagar_modelo_livre(m).expect("apagar");
    assert!(!s.arrastando_decoracao(), "apagar cancela o arrasto antes");

    assert!(s.desfazer().is_some(), "o apagar é um passo");
    assert_eq!(
        posicao_do_modelo(&s, m),
        antes,
        "o desfazer devolve a posição de antes do arrasto, não a prévia"
    );
}

/// I2: inserir no meio do arrasto cancela o arrasto antes (a prévia não vira parte do passo de inserir).
#[test]
fn inserir_no_meio_do_arrasto_cancela_o_arrasto_antes() {
    let mut s = Sessao::nova();
    let m = s.inserir_modelo_livre().expect("inserir");
    let (id, (cx, cy)) = selecionar_pelo_centro(&mut s, m);
    let antes = posicao_do_modelo(&s, m);
    let alvo = s.alvo_arrastavel_no_id(id).expect("arrastável");
    s.iniciar_arrasto(alvo, cx, cy).expect("inicia");
    s.atualizar_arrasto_decoracao(cx + 200.0, cy - 150.0);

    s.inserir_modelo_livre().expect("inserir a segunda");
    assert!(!s.arrastando_decoracao(), "inserir cancela o arrasto antes");
    assert_eq!(
        posicao_do_modelo(&s, m),
        antes,
        "a caixa arrastada volta ao lugar"
    );
}

/// I2 (desfazer): desfazer no meio do arrasto cancela o arrasto; o passo desfeito é o último de verdade.
#[test]
fn desfazer_no_meio_do_arrasto_cancela_o_arrasto() {
    let mut s = Sessao::nova();
    let m = s.inserir_modelo_livre().expect("inserir");
    let (id, (cx, cy)) = selecionar_pelo_centro(&mut s, m);
    let alvo = s.alvo_arrastavel_no_id(id).expect("arrastável");
    s.iniciar_arrasto(alvo, cx, cy).expect("inicia");
    s.atualizar_arrasto_decoracao(cx + 200.0, cy - 150.0);

    assert!(s.desfazer().is_some());
    assert!(!s.arrastando_decoracao(), "desfazer cancela o arrasto");
    assert!(
        s.projeto().modelos_livres().obter(m).is_none(),
        "o passo desfeito é a inserção"
    );
}

/// I3: inserir com a edição do móvel aberta sai da edição, como "Inserir móvel" faz, e a caixa aparece na vista.
#[test]
fn inserir_com_a_edicao_do_movel_aberta_sai_dela_e_a_caixa_aparece() {
    let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let movel = s.projeto().moveis().iter().next().expect("móvel").0;
    let id_chapa = s
        .cena()
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel: mm, .. } if mm == movel))
        .expect("chapa do móvel na cena")
        .id;
    s.clicar_em(id_chapa, 1.0, 1.0, Modificadores::NENHUM);
    assert!(s.entrar_na_edicao_do_movel(), "a edição abre");

    let m = s.inserir_modelo_livre().expect("inserir");
    assert!(
        s.edicao_do_movel().is_none(),
        "a inserção sai da edição do móvel"
    );
    assert!(s.selecao().contem(Item::ModeloLivre(m)));
    let na_cena =
        s.cena().objetos.iter().any(
            |o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { objeto } if objeto == m),
        );
    assert!(na_cena, "a caixa aparece na vista");
}

/// I1: a planta não mostra o modelo livre, então não o apaga (a regra R9: só apaga o que mostra). A caixa fica.
#[test]
fn delete_na_planta_nao_apaga_o_modelo_livre_que_ela_nao_mostra() {
    let mut s = Sessao::nova();
    let id = s.inserir_modelo_livre().expect("inserir");
    let antes = s.historico().passos_desfazer();
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Delete));
    assert!(
        s.projeto().modelos_livres().obter(id).is_some(),
        "a planta não apaga o que não mostra"
    );
    assert_eq!(s.historico().passos_desfazer(), antes, "nenhum passo");
}

/// I1: com o modelo livre selecionado no 3D, COPIAR e GIRAR na planta não recusam por causa dele (a recusa é para
/// objeto da planta, que não existe ainda).
#[test]
fn copiar_e_girar_na_planta_nao_recusam_por_causa_do_modelo_livre_selecionado() {
    let mut s = Sessao::nova();
    let _ = s.inserir_modelo_livre().expect("inserir");
    for cmd in ["CO", "RO"] {
        s.planta_com(|p, m| p.linha_enter(m, cmd));
        let linha = format!("{:?}", s.planta().linha_de_comando().ultimas(3));
        assert!(!linha.contains("ainda não existe"), "{cmd}: {linha}");
        s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Esc));
    }
}
