//! Recusas do modelo do arquiteto pela sessão (B2b-a, seção 2): cada caminho de edição recusa a
//! referência (a malha de uma remessa) e, quando está travada no encaixe, também o número e o
//! arrasto. O projeto fica igual depois de cada recusa. O cubo de 300 mm em OBJ é inventado.

use editor::importacao::ComoEntra;
use editor::sessao::TirarDoArquiteto;
use editor::sessao::encaixar::PassoDoEncaixe;
use editor::{DadosDaRemessa, Modificadores, Sessao, TipoProjecao, VistaPronta};
use importador::recursos::SemRecursos;
use modelo::{Id, ObjetoMalha, Remessa};

use modelo::{ParteDaMalha, Recurso};
use vista3d::realista::indireta::ContadoresObjetoGpu;
use vista3d::{CenaVista, MalhaMundo, ReferenciaObjeto};

const CUBO: &str = "o Cubo\n\
    v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
    v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2026-12-31".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Uma sessão com a remessa do cubo importada (a malha é a referência, destravada).
fn sessao_com_referencia() -> (Sessao, Id<Remessa>, Id<ObjetoMalha>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let feito = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto");
    let remessa = feito.remessa.expect("remessa criada");
    let malha = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .malha
        .expect("malha");
    (s, remessa, malha)
}

fn pixel(s: &mut Sessao, p: [f64; 3]) -> (f64, f64) {
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(p, w, h)
        .expect("ponto visível na câmera");
    (x, y)
}

fn clicar_no(s: &mut Sessao, p: [f64; 3]) {
    let (x, y) = pixel(s, p);
    s.fita_mover(x, y);
    s.clicar_em(0, x, y, Modificadores::default());
}

/// Trava a referência: faz o encaixe da remessa na obra (o passo grava `travada`).
fn sessao_com_referencia_travada() -> (Sessao, Id<Remessa>, Id<ObjetoMalha>) {
    let (mut s, remessa, malha) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, [0.0, 0.0, 300.0]);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    clicar_no(&mut s, [300.0, 0.0, 300.0]);
    clicar_no(&mut s, [600.0, 300.0, 0.0]);
    assert_eq!(
        s.encaixando().expect("em curso").passo,
        PassoDoEncaixe::Pronto
    );
    s.confirmar_encaixe(false).expect("confirma");
    (s, remessa, malha)
}

fn projeto_em_texto(s: &Sessao) -> String {
    serde_json::to_string(s.projeto()).expect("projeto em JSON")
}

#[test]
fn referencia_destravada_aceita_posicao_por_numero() {
    let (mut s, _, malha) = sessao_com_referencia();
    assert!(!s.referencia_travada(malha));
    s.posicionar_decoracao(malha, 1000.0, 2000.0, 0.0, 0.0)
        .expect("destravada aceita posição");
}

#[test]
fn travada_e_a_referencia_depois_do_encaixe() {
    let (s, _, malha) = sessao_com_referencia_travada();
    assert!(s.e_do_arquiteto(malha));
    assert!(s.referencia_travada(malha));
}

#[test]
fn linha_arrastar_recusa_referencia_travada() {
    let (mut s, _, malha) = sessao_com_referencia_travada();
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let erro = s
        .iniciar_arrasto_decoracao(malha, 10.0, 10.0)
        .expect_err("travada não arrasta");
    assert!(erro.to_string().contains("travado no lugar"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes);
    assert_eq!(
        passos(&s),
        passos_antes,
        "a recusa não muda os passos de desfazer"
    );
}

#[test]
fn linha_posicao_por_numero_recusa_referencia_travada() {
    let (mut s, _, malha) = sessao_com_referencia_travada();
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let erro = s
        .posicionar_decoracao(malha, 1000.0, 2000.0, 0.0, 0.0)
        .expect_err("travada não muda a posição");
    assert!(erro.to_string().contains("travado no lugar"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes);
    assert_eq!(
        passos(&s),
        passos_antes,
        "a recusa não muda os passos de desfazer"
    );
}

#[test]
fn linha_quarentena_recusa_referencia() {
    let (mut s, _, malha) = sessao_com_referencia();
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let erro = s
        .por_em_quarentena(malha, vec!["B1".into()])
        .expect_err("referência não vai para quarentena");
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes);
    assert_eq!(
        passos(&s),
        passos_antes,
        "a recusa não muda os passos de desfazer"
    );
}

#[test]
fn linha_corrigir_bloco_recusa_referencia() {
    let (s, _, malha) = sessao_com_referencia();
    let erro = s
        .preparar_correcao_bloco(malha)
        .expect_err("referência não se corrige");
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
}

#[test]
fn linha_trocar_por_arquivo_recusa_referencia_antes_de_importar() {
    let (mut s, _, malha) = sessao_com_referencia();
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "outro.obj", &SemRecursos)
        .expect("preparar");
    let erro = s
        .trocar_por_arquivo_importado(malha, &imp, ComoEntra::Decoracao)
        .expect_err("referência não troca de arquivo");
    assert!(matches!(
        erro,
        editor::sessao::ErroImportar::ModeloDoArquiteto
    ));
    assert_eq!(projeto_em_texto(&s), antes);
    assert_eq!(
        passos(&s),
        passos_antes,
        "a recusa não muda os passos de desfazer"
    );
}

#[test]
fn linha_reduzir_texturas_recusa_referencia() {
    let (s, _, malha) = sessao_com_referencia();
    let erro = s
        .pedido_de_reducao_de_texturas_do_bloco(malha)
        .expect_err("referência não reduz texturas");
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
}

#[test]
fn linha_simplificar_recusa_referencia_destravada() {
    let (s, _, malha) = sessao_com_referencia();
    assert!(!s.referencia_travada(malha));
    assert!(
        s.cena_do_bloco_para_simplificar(malha).is_none(),
        "a referência destravada também não simplifica"
    );
}

#[test]
fn linha_excluir_recusa_referencia_sem_excluir_nada() {
    let (mut s, _, malha) = sessao_com_referencia();
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let erro = s
        .excluir_bloco(malha)
        .expect_err("referência não se exclui");
    assert!(erro.to_string().contains("Tirar da obra"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes);
    assert_eq!(
        passos(&s),
        passos_antes,
        "a recusa não muda os passos de desfazer"
    );
}

fn posicao_da_malha(s: &Sessao, malha: Id<ObjetoMalha>) -> modelo::Transformacao {
    s.projeto().malhas().obter(malha).expect("malha").posicao
}

#[test]
fn destravar_solta_a_travada_e_o_encaixe_fica() {
    let (mut s, remessa, malha) = sessao_com_referencia_travada();
    let posicao = posicao_da_malha(&s, malha);
    s.destravar_do_arquiteto(remessa).expect("destravar");
    let r = s.projeto().remessas().obter(remessa).expect("remessa");
    assert!(!r.travada);
    assert!(r.encaixe.is_some(), "o encaixe fica");
    assert_eq!(posicao_da_malha(&s, malha), posicao, "a posição fica");
    assert!(s.desfazer().is_some());
    assert!(
        s.projeto()
            .remessas()
            .obter(remessa)
            .expect("remessa")
            .travada
    );
}

#[test]
fn destravar_ja_destravada_nao_muda_nada() {
    let (mut s, remessa, _) = sessao_com_referencia();
    let antes = projeto_em_texto(&s);
    s.destravar_do_arquiteto(remessa).expect("destravar");
    assert_eq!(projeto_em_texto(&s), antes);
}

#[test]
fn travar_poe_o_encaixe_na_posicao_atual_sem_mover_a_malha() {
    let (mut s, remessa, malha) = sessao_com_referencia();
    let antes = posicao_da_malha(&s, malha);
    s.travar_do_arquiteto(remessa).expect("travar");
    let r = s.projeto().remessas().obter(remessa).expect("remessa");
    assert!(r.travada);
    assert!(r.encaixe.is_some());
    let depois = posicao_da_malha(&s, malha);
    for i in 0..3 {
        assert!(
            (antes.translacao[i] - depois.translacao[i]).abs() < 1e-6,
            "eixo {i}: {:?} -> {:?}",
            antes.translacao,
            depois.translacao
        );
    }
    assert!(s.desfazer().is_some());
    assert!(
        !s.projeto()
            .remessas()
            .obter(remessa)
            .expect("remessa")
            .travada
    );
}

#[test]
fn travar_sem_desenho_da_erro() {
    let (mut s, remessa, _) = sessao_com_referencia();
    s.tirar_do_arquiteto(remessa, TirarDoArquiteto::SoODesenho)
        .expect("tirar o desenho");
    let erro = s.travar_do_arquiteto(remessa).expect_err("sem desenho");
    assert!(erro.to_string().contains("não está no projeto"), "{erro}");
}

#[test]
fn tirar_so_o_desenho_tira_a_malha_fica_o_indice_e_desfaz_exato() {
    let (mut s, remessa, malha) = sessao_com_referencia_travada();
    let indice = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .indice;
    let antes = projeto_em_texto(&s);
    s.tirar_do_arquiteto(remessa, TirarDoArquiteto::SoODesenho)
        .expect("tirar o desenho");
    assert!(s.projeto().malhas().obter(malha).is_none());
    let r = s.projeto().remessas().obter(remessa).expect("remessa fica");
    assert_eq!(r.malha, None);
    assert!(
        s.projeto().recursos().obter(indice).is_some(),
        "o índice fica"
    );
    assert!(s.desfazer().is_some());
    assert_eq!(projeto_em_texto(&s), antes);
}

#[test]
fn tirar_tudo_tira_remessa_malha_e_recursos_so_dela_e_desfaz_exato() {
    let (mut s, remessa, malha) = sessao_com_referencia_travada();
    let indice = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .indice;
    let recurso = s.projeto().malhas().obter(malha).expect("malha").recurso;
    let antes = projeto_em_texto(&s);
    s.tirar_do_arquiteto(remessa, TirarDoArquiteto::Tudo)
        .expect("tirar tudo");
    assert!(s.projeto().remessas().obter(remessa).is_none());
    assert!(s.projeto().malhas().obter(malha).is_none());
    assert!(
        s.projeto().recursos().obter(recurso).is_none(),
        "o recurso da malha"
    );
    assert!(s.projeto().recursos().obter(indice).is_none(), "o índice");
    assert!(s.desfazer().is_some());
    assert_eq!(projeto_em_texto(&s), antes);
}

const CAIXA: &str = "o Caixa\n\
    v 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\n\
    v 0 0 100\nv 100 0 100\nv 100 100 100\nv 0 100 100\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

fn recurso_da(s: &Sessao, m: Id<ObjetoMalha>) -> Id<Recurso> {
    s.projeto().malhas().obter(m).expect("malha").recurso
}

fn json_da_malha(s: &Sessao, m: Id<ObjetoMalha>) -> String {
    serde_json::to_string(s.projeto().malhas().obter(m).expect("malha")).expect("JSON")
}

#[test]
fn faxina_pula_a_referencia_e_conta_as_outras_decoracoes() {
    let (mut s, remessa, referencia) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
        .expect("decoração comum");
    let compartilha = s
        .importar_decoracao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("decoração que usa o recurso da referência");
    assert_eq!(
        recurso_da(&s, compartilha),
        recurso_da(&s, referencia),
        "precondição: a outra decoração usa o mesmo recurso da referência"
    );
    assert_eq!(
        s.estimar_faxina().blocos_para_reexaminar,
        2,
        "a referência fica fora da conta: só as duas decorações"
    );
    let antes = json_da_malha(&s, referencia);
    let recurso_ref = recurso_da(&s, referencia);
    s.executar_faxina().expect("a faxina termina");
    assert_eq!(
        json_da_malha(&s, referencia),
        antes,
        "a referência fica byte a byte igual"
    );
    assert!(
        s.projeto().recursos().obter(recurso_ref).is_some(),
        "o recurso dela fica"
    );
    let indice = s.indice_da_remessa(remessa).expect("o índice fica");
    s.projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .conferir_com_indice(indice)
        .expect("a conferência com o índice continua valendo");
    assert!(s.projeto().malhas().obter(comum).is_some());
    assert!(s.projeto().malhas().obter(compartilha).is_some());
}

/// Uma malha de triângulo para a cena de teste do fusível (o mesmo desenho de `fusivel_render_q7`).
fn malha_triangulo_teste(x0: f64, cor: [u8; 4]) -> MalhaMundo {
    MalhaMundo {
        posicoes: vec![[x0, 0.0, 0.0], [x0 + 300.0, 0.0, 0.0], [x0, 300.0, 0.0]],
        triangulos: vec![[0, 1, 2]],
        cores: vec![cor],
        ..MalhaMundo::default()
    }
}

#[test]
fn fusivel_nao_poe_a_referencia_como_suspeita_e_registra_no_diagnostico() {
    let (mut s, _, referencia) = sessao_com_referencia();
    let mut cena = CenaVista::vazia();
    let id_decor = cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: referencia },
        "Cubo".into(),
        malha_triangulo_teste(0.0, [200, 180, 120, 255]),
    );
    let mut contadores = vec![ContadoresObjetoGpu::default(); (id_decor as usize) + 1];
    contadores[id_decor as usize] = ContadoresObjetoGpu {
        invalidas: 80,
        brilho_anomalo: 0,
        tocadas: 10_000,
    };
    let primeira = s.registrar_leitura_fusivel(&cena, &contadores);
    contadores[id_decor as usize].invalidas = 160;
    let segunda = s.registrar_leitura_fusivel(&cena, &contadores);
    assert!(
        primeira.is_empty() && segunda.is_empty(),
        "a referência não vira suspeita"
    );
    assert!(s.suspeitos_do_render().is_empty());
    assert!(
        s.diagnostico_fusivel_render()
            .iter()
            .any(|m| m.contains("modelo do arquiteto")),
        "o diagnóstico diz que é o modelo do arquiteto"
    );
}

#[test]
fn linha_por_partes_recusa_referencia() {
    let (mut s, _, referencia) = sessao_com_referencia();
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let erro = s
        .por_partes_em_quarentena(referencia, vec![ParteDaMalha { no: 0, corpo: None }])
        .expect_err("referência não vai para quarentena por partes");
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes);
    assert_eq!(
        passos(&s),
        passos_antes,
        "a recusa não muda os passos de desfazer"
    );
}

#[test]
fn linha_trocar_recurso_recusa_referencia() {
    let (mut s, remessa, referencia) = sessao_com_referencia();
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let outro = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .indice;
    let erro = s
        .trocar_recurso(referencia, outro, None)
        .expect_err("referência não troca de recurso");
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes);
    assert_eq!(
        passos(&s),
        passos_antes,
        "a recusa não muda os passos de desfazer"
    );
}

#[test]
fn linha_reduzir_texturas_do_recurso_recusa_referencia() {
    let (s, _, referencia) = sessao_com_referencia();
    let recurso = recurso_da(&s, referencia);
    let erro = match s.pedido_de_reducao_de_texturas_do_recurso(recurso) {
        Err(e) => e,
        Ok(_) => panic!("devia recusar"),
    };
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
}

#[test]
fn linha_simplificar_do_recurso_recusa_referencia() {
    let (s, _, referencia) = sessao_com_referencia();
    let recurso = recurso_da(&s, referencia);
    assert!(
        s.cena_do_recurso_para_simplificar(recurso).is_none(),
        "a referência destravada também não simplifica pelo recurso"
    );
}

#[test]
fn linha_giro_por_r_recusa_travada_e_aceita_destravada() {
    let (mut s, remessa, malha) = sessao_com_referencia_travada();
    assert!(
        s.selecao().contem(editor::Item::Decoracao(malha)),
        "precondição: a referência está selecionada"
    );
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let erro = s.girar_decoracao_ativa(15.0).expect_err("travada não gira");
    assert!(erro.to_string().contains("travado no lugar"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes);
    assert_eq!(
        passos(&s),
        passos_antes,
        "a recusa não muda os passos de desfazer"
    );
    s.destravar_do_arquiteto(remessa).expect("destravar");
    assert!(
        s.selecao().contem(editor::Item::Decoracao(malha)),
        "precondição: continua selecionada"
    );
    assert!(s.girar_decoracao_ativa(15.0).expect("destravada gira"));
}

/// O id do pixel da decoração na cena (o que o clique do mouse devolve).
fn id_do_pixel(s: &mut Sessao, malha: Id<ObjetoMalha>) -> u32 {
    let cena = s.cena();
    cena.objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
        .expect("a decoração está na cena")
        .id
}

#[test]
fn alvo_arrastavel_no_id_recusa_a_travada_e_aceita_a_destravada_e_a_comum() {
    let (mut s, remessa, malha) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
        .expect("decoração comum");
    // Destravada: arrasta.
    s.selecionar_blocos(&[malha]);
    let id_ref = id_do_pixel(&mut s, malha);
    assert!(
        s.alvo_arrastavel_no_id(id_ref).is_some(),
        "destravada arrasta"
    );
    // Travada: não arrasta.
    s.travar_do_arquiteto(remessa).expect("travar");
    s.selecionar_blocos(&[malha]);
    let id_ref = id_do_pixel(&mut s, malha);
    assert!(
        s.alvo_arrastavel_no_id(id_ref).is_none(),
        "travada não arrasta"
    );
    // Decoração comum: arrasta, travada ou não a referência.
    s.selecionar_blocos(&[comum]);
    let id_comum = id_do_pixel(&mut s, comum);
    assert!(s.alvo_arrastavel_no_id(id_comum).is_some(), "comum arrasta");
}

#[test]
fn sem_as_do_arquiteto_tira_so_a_referencia_e_mantem_a_ordem() {
    let (mut s, _, referencia) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
        .expect("decoração comum");
    assert_eq!(s.sem_as_do_arquiteto(&[comum, referencia]), vec![comum]);
    assert_eq!(s.sem_as_do_arquiteto(&[referencia, comum]), vec![comum]);
    assert_eq!(s.sem_as_do_arquiteto(&[referencia]), Vec::new());
    assert_eq!(s.sem_as_do_arquiteto(&[]), Vec::new());
}

/// Quantos passos de desfazer a sessão tem: as recusas não podem mudar esse número.
fn passos(s: &Sessao) -> usize {
    s.historico().passos_desfazer()
}

#[test]
fn encaixar_de_novo_numa_destravada_avisa_que_ja_tem_encaixe() {
    let (mut s, remessa, _) = sessao_com_referencia_travada();
    s.destravar_do_arquiteto(remessa).expect("destravar");
    s.comecar_a_encaixar(remessa).expect("começa");
    let situacao = s.encaixando().expect("em curso");
    assert!(situacao.ja_encaixada, "destravada com encaixe também avisa");
}

#[test]
fn travar_destravar_e_tirar_cancelam_o_arrasto_em_curso() {
    let (mut s, remessa, _) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
        .expect("decoração comum");
    s.iniciar_arrasto_decoracao(comum, 10.0, 10.0)
        .expect("arrasto da comum");
    assert!(s.arrastando_decoracao());
    s.travar_do_arquiteto(remessa).expect("travar");
    assert!(!s.arrastando_decoracao(), "travar cancela o arrasto");

    s.iniciar_arrasto_decoracao(comum, 10.0, 10.0)
        .expect("arrasto da comum de novo");
    s.destravar_do_arquiteto(remessa).expect("destravar");
    assert!(!s.arrastando_decoracao(), "destravar cancela o arrasto");

    s.iniciar_arrasto_decoracao(comum, 10.0, 10.0)
        .expect("arrasto da comum outra vez");
    s.tirar_do_arquiteto(remessa, TirarDoArquiteto::SoODesenho)
        .expect("tirar o desenho");
    assert!(!s.arrastando_decoracao(), "tirar cancela o arrasto");
}

#[test]
fn excluir_com_a_referencia_no_conjunto_recusa_e_a_comum_fica() {
    let (mut s, _, referencia) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
        .expect("decoração comum");
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let erro = s
        .excluir_blocos(&[comum, referencia])
        .expect_err("a referência no conjunto recusa tudo");
    assert!(erro.to_string().contains("Tirar da obra"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes, "nada foi excluído");
    assert_eq!(passos(&s), passos_antes, "nenhum passo novo");
    assert!(
        s.projeto().malhas().obter(comum).is_some(),
        "a comum continua"
    );
}

/// Um pavimento a 2800 mm com um ambiente (a referência entra nele).
fn sessao_no_pavimento_2800() -> Sessao {
    let mut projeto = modelo::Projeto::novo("Teste");
    projeto
        .transacao("Pavimento", |tx| {
            let nivel = tx.inserir(modelo::Nivel {
                nome: "Superior".into(),
                elevacao: 2800.0,
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.inserir(modelo::Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("pavimento");
    Sessao::com_projeto(projeto)
}

/// A posição da malha na obra (com a cota do nível).
fn posicao_na_obra(s: &Sessao, malha: Id<ObjetoMalha>) -> modelo::Transformacao {
    let objeto = s.projeto().malhas().obter(malha).expect("malha");
    s.projeto().posicao_da_malha_na_obra(objeto)
}

fn transformacoes_perto(a: modelo::Transformacao, b: modelo::Transformacao) -> bool {
    (0..3).all(|i| (a.translacao[i] - b.translacao[i]).abs() < 1e-6)
        && (0..3).all(|i| (0..3).all(|j| (a.rotacao[i][j] - b.rotacao[i][j]).abs() < 1e-6))
}

fn caixa_da_malha_na_cena(s: &mut Sessao, malha: Id<ObjetoMalha>) -> ([f64; 3], [f64; 3]) {
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
        .expect("malha na cena");
    (o.caixa.min, o.caixa.max)
}

fn recursos_do_arquivo_da_sessao(s: &Sessao) -> std::collections::BTreeMap<String, Vec<u8>> {
    s.arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect()
}

#[test]
fn travar_com_a_conta_provada_no_pavimento_e_deslocamento_nos_tres_eixos() {
    let mut s = sessao_no_pavimento_2800();
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let remessa = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar")
        .remessa
        .expect("remessa");
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    let malha = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .malha
        .expect("malha");
    // Arquivo com deslocamento nos três eixos (muda só o guardado; a malha na obra não se mexe).
    let d = modelo::Vetor3D {
        x: 1000.0,
        y: -700.0,
        z: 300.0,
    };
    s.aplicar_no_projeto(|p| {
        p.transacao("Deslocar a remessa do teste", |tx| {
            tx.alterar(remessa, |r| r.deslocamento = d)
        })
    })
    .expect("deslocamento");
    // Encaixe pelos dois cantos de cima, como estão na obra.
    let (mn, mx) = caixa_da_malha_na_cena(&mut s, malha);
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, [mn[0], mn[1], mx[2]]);
    clicar_no(&mut s, [100.0, -100.0, mx[2]]);
    clicar_no(&mut s, [mx[0], mn[1], mx[2]]);
    clicar_no(&mut s, [100.0, 200.0, mx[2]]);
    s.confirmar_encaixe(false).expect("confirma");
    // Destravar, mover por número e girar 30 graus.
    s.destravar_do_arquiteto(remessa).expect("destravar");
    s.posicionar_decoracao(malha, 1500.0, 1200.0, 2800.0, 30.0)
        .expect("mover e girar por número");
    // Travar: a posição na obra não muda.
    let antes = posicao_na_obra(&s, malha);
    s.travar_do_arquiteto(remessa).expect("travar");
    let depois = posicao_na_obra(&s, malha);
    assert!(
        transformacoes_perto(antes, depois),
        "travar não move a malha: {antes:?} -> {depois:?}"
    );
    // Um ponto do arquivo levado pelo encaixe cai onde a malha o mostra.
    let r = s.projeto().remessas().obter(remessa).expect("remessa");
    let encaixe = r.encaixe.expect("encaixe");
    for p in [[0.0, 0.0, 0.0], [300.0, 0.0, 300.0], [0.0, 300.0, 300.0]] {
        let na_malha = depois.aplicar([p[0] - d.x, p[1] - d.y, p[2] - d.z]);
        let pelo_encaixe = encaixe.aplicar(p);
        for i in 0..3 {
            assert!(
                (na_malha[i] - pelo_encaixe[i]).abs() < 1e-6,
                "{p:?}: {na_malha:?} != {pelo_encaixe:?}"
            );
        }
    }
    // Salvar e reabrir: a posição na obra continua.
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo_da_sessao(&s);
    let (reaberta, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(
        transformacoes_perto(depois, posicao_na_obra(&reaberta, malha)),
        "reabrir não move a malha"
    );
}

#[test]
fn tirar_tudo_com_recurso_e_indice_compartilhados_fica_o_que_outro_usa_e_o_ctrl_z_devolve_tudo() {
    let (mut s, remessa, referencia) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("decoração comum");
    let recurso = recurso_da(&s, referencia);
    assert_eq!(
        recurso_da(&s, comum),
        recurso,
        "precondição: a comum usa o recurso da referência"
    );
    let indice = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .indice;
    // Outra remessa cita o mesmo índice (sem malha, sem encaixe).
    let outra = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .clone();
    let outra = modelo::Remessa {
        malha: None,
        encaixe: None,
        travada: false,
        ..outra
    };
    s.aplicar_no_projeto(|p| {
        p.transacao("Outra remessa com o mesmo índice", move |tx| {
            tx.inserir(outra);
            Ok(())
        })
    })
    .expect("outra remessa");
    let antes = projeto_em_texto(&s);
    s.tirar_do_arquiteto(remessa, TirarDoArquiteto::Tudo)
        .expect("tirar tudo");
    assert!(s.projeto().remessas().obter(remessa).is_none());
    assert!(s.projeto().malhas().obter(referencia).is_none());
    assert!(
        s.projeto().recursos().obter(recurso).is_some(),
        "o recurso que a comum usa fica"
    );
    assert!(
        s.projeto().recursos().obter(indice).is_some(),
        "o índice que a outra remessa cita fica"
    );
    assert!(s.projeto().malhas().obter(comum).is_some());
    // Ctrl+Z: a malha volta, com a cena, e o índice carregado responde.
    assert!(s.desfazer().is_some());
    assert_eq!(projeto_em_texto(&s), antes, "o desfazer devolve o projeto");
    let cena = s.cena();
    assert!(
        cena.objetos.iter().any(
            |o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == referencia)
        ),
        "a cena tem a malha de volta"
    );
    let indice_carregado = s
        .indice_da_remessa(remessa)
        .expect("o índice carregado responde");
    s.projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .conferir_com_indice(indice_carregado)
        .expect("conferir_com_indice ok depois do Ctrl+Z");
}

#[test]
fn faxina_mantem_o_laudo_pendente_da_referencia_e_limpa_o_das_outras() {
    let (mut s, _, referencia) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
        .expect("decoração comum");
    let regras = inspecao::RegrasDeInspecao::padrao();
    let pendente = |objeto: Id<ObjetoMalha>| editor::LaudoPendente {
        objeto,
        chave: modelo::ChaveDoLaudo {
            hash_recurso: "a".repeat(64),
            mm_por_unidade: 1000.0,
            versao_regras: regras.versao,
        },
        laudo: inspecao::Laudo::arquivo_nao_abre(&regras, "teste", "B18"),
        codigos_novos: Vec::new(),
        era_sem_laudo: true,
    };
    s.receber_laudos_pendentes(vec![pendente(referencia), pendente(comum)]);
    assert!(s.laudos_pendentes().contains_key(&referencia));
    assert!(s.laudos_pendentes().contains_key(&comum));
    s.executar_faxina().expect("a faxina termina");
    assert!(
        s.laudos_pendentes().contains_key(&referencia),
        "o laudo da referência fica"
    );
    assert!(
        !s.laudos_pendentes().contains_key(&comum),
        "o da decoração comum sai"
    );
}
