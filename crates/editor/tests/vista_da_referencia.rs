//! Testes do modelo do arquiteto na vista (B2c2-b): travado aparece esmaecido; o menu Exibir liga e
//! desliga; some no encaixe nos passos da obra e no Realista. A malha vem de um cubo de 300 mm em
//! OBJ, inventado. Decoração comum é outro cubo, também inventado.

use std::sync::Arc;

use editor::sessao::encaixar::PassoDoEncaixe;
use editor::{DadosDaRemessa, Ferramenta, Item, Modificadores, Sessao, TipoProjecao, VistaPronta};
use importador::recursos::SemRecursos;
use modelo::{Id, ObjetoMalha, Remessa};
use vista3d::{CenaVista, ModoVista, ObjetoVista, ReferenciaObjeto};

/// Um cubo de 300 mm em OBJ, com a origem no canto de baixo.
const CUBO: &str = "o Cubo\n\
    v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
    v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

const FRASE_DO_REALISTA: &str = "No Realista o modelo do arquiteto não aparece.";

/// Os cantos que o encaixe usa: o topo (não se esconde) e o canto do lado.
const A_NO_ARQUIVO: [f64; 3] = [0.0, 0.0, 300.0];
const B_NO_ARQUIVO: [f64; 3] = [300.0, 0.0, 300.0];

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2027-01-01".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Importa um cubo como remessa do arquiteto.
fn importar_remessa(s: &mut Sessao, nome: &str) -> Id<Remessa> {
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), nome, &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto")
        .remessa
        .expect("remessa criada")
}

/// Uma sessão com a vista de cima, ortogonal, e uma remessa do arquiteto.
fn sessao_com_referencia() -> (Sessao, Id<Remessa>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    let remessa = importar_remessa(&mut s, "arquiteto.obj");
    (s, remessa)
}

fn malha_da_remessa(s: &Sessao, remessa: Id<Remessa>) -> Id<ObjetoMalha> {
    s.projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .malha
        .expect("malha")
}

/// O objeto da cena que é a malha `malha`, se está na cena.
fn objeto_de(cena: &CenaVista, malha: Id<ObjetoMalha>) -> Option<&ObjetoVista> {
    cena.objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
}

/// Se a malha aparece na cena da vista agora.
fn visivel(s: &mut Sessao, malha: Id<ObjetoMalha>) -> bool {
    let cena = s.cena();
    objeto_de(&cena, malha).is_some()
}

/// Pixel de um ponto da obra (mm, Z para cima) na vista da sessão.
fn pixel(s: &mut Sessao, p: [f64; 3]) -> (f64, f64) {
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(p, w, h)
        .expect("ponto visível na câmera");
    (x, y)
}

/// Um clique com a ferramenta de encaixe no ponto (mm).
fn clicar_no(s: &mut Sessao, p: [f64; 3]) {
    let (x, y) = pixel(s, p);
    s.fita_mover(x, y);
    s.clicar_em(0, x, y, Modificadores::default());
}

fn passo(s: &Sessao) -> PassoDoEncaixe {
    s.encaixando().expect("há encaixe em curso").passo
}

/// Um encaixe no passo `ObraB` com a remessa dada (A e B no modelo, A na obra).
fn encaixe_ate_obra_b(s: &mut Sessao, remessa: Id<Remessa>) {
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(s, A_NO_ARQUIVO);
    clicar_no(s, [600.0, 0.0, 0.0]);
    clicar_no(s, B_NO_ARQUIVO);
}

#[test]
fn travada_aparece_esmaecida_e_destravada_nao() {
    let (mut s, remessa) = sessao_com_referencia();
    let malha = malha_da_remessa(&s, remessa);
    let comum = s
        .importar_decoracao(CUBO.as_bytes(), "comum.obj", &SemRecursos)
        .expect("decoração comum");

    let cena = s.cena();
    assert!(!objeto_de(&cena, malha).expect("modelo na cena").esmaecido);

    s.travar_do_arquiteto(remessa).expect("trava");
    let cena = s.cena();
    assert!(objeto_de(&cena, malha).expect("modelo").esmaecido);
    assert!(!objeto_de(&cena, comum).expect("comum").esmaecido);

    // Ctrl+Z desfaz a trava: a cena volta a cor cheia.
    s.desfazer();
    let cena = s.cena();
    assert!(!objeto_de(&cena, malha).expect("modelo").esmaecido);

    s.travar_do_arquiteto(remessa).expect("trava de novo");
    s.destravar_do_arquiteto(remessa).expect("destrava");
    let cena = s.cena();
    assert!(!objeto_de(&cena, malha).expect("modelo").esmaecido);
}

#[test]
fn desligar_tira_da_vista_mas_nao_da_obra_nem_do_projeto() {
    let (mut s, remessa) = sessao_com_referencia();
    let malha = malha_da_remessa(&s, remessa);
    let comum = s
        .importar_decoracao(CUBO.as_bytes(), "comum.obj", &SemRecursos)
        .expect("decoração comum");
    let ligado = s.cena();
    let projeto_antes = s.projeto().clone();
    let versao_antes = s.versao_do_projeto();
    let peso_antes = s.peso_do_projeto();
    let faxina_antes = editor::faxina::estimar_faxina(&s);
    let blocos_antes = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .quantidade_de_blocos;
    s.selecionar_blocos(&[malha, comum]);
    assert!(s.selecao().contem(Item::Decoracao(malha)));

    s.alternar_modelo_do_arquiteto();
    assert!(!s.mostrar_modelo_do_arquiteto());
    assert!(s.malhas_fora_da_vista().contains(&malha));
    assert!(!visivel(&mut s, malha), "o modelo sai da vista");
    assert!(visivel(&mut s, comum), "a decoração comum fica");
    assert!(
        objeto_de(&s.cena_da_obra(), malha).is_some(),
        "a cena da obra continua com o modelo"
    );
    assert!(
        !s.selecao().contem(Item::Decoracao(malha)),
        "a seleção dele sai"
    );
    assert!(
        s.selecao().contem(Item::Decoracao(comum)),
        "a de outro objeto fica"
    );
    assert_eq!(s.projeto(), &projeto_antes, "o projeto não muda");
    assert_eq!(s.versao_do_projeto(), versao_antes);
    assert_eq!(s.peso_do_projeto(), peso_antes, "peso igual");
    assert_eq!(
        editor::faxina::estimar_faxina(&s),
        faxina_antes,
        "faxina igual"
    );
    assert_eq!(
        s.projeto()
            .remessas()
            .obter(remessa)
            .expect("remessa")
            .quantidade_de_blocos,
        blocos_antes,
        "blocos iguais"
    );

    s.alternar_modelo_do_arquiteto();
    assert!(s.mostrar_modelo_do_arquiteto());
    assert!(visivel(&mut s, malha));
    let agora = s.cena();
    assert_eq!(*agora, *ligado, "ligar de novo dá a mesma cena de antes");
}

#[test]
fn cena_sem_mudanca_nao_sobe_a_versao_e_sem_malha_escondida_e_a_da_obra() {
    let (mut s, _remessa) = sessao_com_referencia();
    let v1 = s.versao_da_cena();
    let _ = s.cena();
    let v2 = s.versao_da_cena();
    assert_eq!(v1, v2, "cena() sem mudança não sobe a versão");
    assert!(
        Arc::ptr_eq(&s.cena(), &s.cena_da_obra()),
        "sem malha escondida, a cena é a mesma Arc da obra"
    );

    s.alternar_modelo_do_arquiteto();
    assert!(!Arc::ptr_eq(&s.cena(), &s.cena_da_obra()));
    let v3 = s.versao_da_cena();
    assert!(v3 > v2, "esconder refaz a cena da vista");
    let _ = s.cena();
    assert_eq!(s.versao_da_cena(), v3, "a segunda chamada não sobe");
}

#[test]
fn encaixe_esconde_so_a_remessa_do_encaixe_nos_passos_da_obra() {
    let (mut s, r1) = sessao_com_referencia();
    let r2 = importar_remessa(&mut s, "outro.obj");
    let m1 = malha_da_remessa(&s, r1);
    let m2 = malha_da_remessa(&s, r2);

    s.comecar_a_encaixar(r1).expect("começa");
    assert_eq!(passo(&s), PassoDoEncaixe::ModeloA);
    assert!(visivel(&mut s, m1) && visivel(&mut s, m2));

    clicar_no(&mut s, A_NO_ARQUIVO);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraA);
    assert!(!visivel(&mut s, m1), "a do encaixe sai em ObraA");
    assert!(visivel(&mut s, m2), "a outra continua na vista em ObraA");
    assert!(
        objeto_de(&s.cena_para_posicionar(), m1).is_some(),
        "ainda na obra para posicionar"
    );

    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::ModeloB);
    assert!(visivel(&mut s, m1), "volta em ModeloB");

    clicar_no(&mut s, B_NO_ARQUIVO);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraB);
    assert!(!visivel(&mut s, m1), "sai de novo em ObraB");

    s.voltar_um_ponto_do_encaixe();
    assert_eq!(passo(&s), PassoDoEncaixe::ModeloB);
    assert!(visivel(&mut s, m1), "volta com Voltar um ponto");

    clicar_no(&mut s, B_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 300.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::Pronto);
    assert!(visivel(&mut s, m1), "volta em Pronto");

    s.cancelar_encaixe();
    assert!(visivel(&mut s, m1), "e depois de cancelar");
}

#[test]
fn encaixe_com_a_ferramenta_parada_volta_a_mostrar_o_modelo() {
    let (mut s, r1) = sessao_com_referencia();
    let m1 = malha_da_remessa(&s, r1);
    encaixe_ate_obra_b(&mut s, r1);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraB);
    assert!(!visivel(&mut s, m1));

    // Ferramenta de câmera: o encaixe fica guardado, só parado.
    s.definir_ferramenta(Ferramenta::Orbitar);
    assert!(s.encaixando().expect("em curso").parado);
    assert!(
        visivel(&mut s, m1),
        "com a ferramenta parada, volta a aparecer"
    );
}

#[test]
fn trocar_para_ferramenta_de_edicao_acaba_o_encaixe_e_mostra_o_modelo() {
    let (mut s, r1) = sessao_com_referencia();
    let m1 = malha_da_remessa(&s, r1);
    encaixe_ate_obra_b(&mut s, r1);
    assert!(!visivel(&mut s, m1));

    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(
        s.encaixando().is_none(),
        "trocar de ferramenta acaba o encaixe"
    );
    assert!(visivel(&mut s, m1), "sem encaixe, o modelo volta");
}

#[test]
fn encaixe_comeca_com_o_item_desligado_e_com_realista() {
    let (mut s, r1) = sessao_com_referencia();
    let m1 = malha_da_remessa(&s, r1);
    s.alternar_modelo_do_arquiteto();
    s.definir_modo_vista(ModoVista::Realista);
    assert!(!visivel(&mut s, m1));

    s.comecar_a_encaixar(r1)
        .expect("começa mesmo com o modelo fora da vista");
    assert!(
        s.mostrar_modelo_do_arquiteto(),
        "começar a encaixar liga de novo"
    );
    assert!(visivel(&mut s, m1), "no encaixe, a remessa fica na vista");
    clicar_no(&mut s, A_NO_ARQUIVO);
    assert_eq!(
        passo(&s),
        PassoDoEncaixe::ObraA,
        "o clique no modelo funcionou"
    );
}

#[test]
fn realista_some_e_volta_ao_sair_e_a_mensagem_sai_uma_vez() {
    let (mut s, r1) = sessao_com_referencia();
    let m1 = malha_da_remessa(&s, r1);

    s.definir_modo_vista(ModoVista::Realista);
    assert!(!visivel(&mut s, m1), "no Realista o modelo some");
    assert_eq!(s.mensagem(), FRASE_DO_REALISTA);

    s.definir_modo_vista(ModoVista::Sombreado);
    assert!(visivel(&mut s, m1), "volta ao sair do Realista");

    // Outra mensagem qualquer: a de novo no Realista não sai outra vez.
    s.travar_do_arquiteto(r1).expect("trava");
    let depois = s.mensagem().to_owned();
    s.definir_modo_vista(ModoVista::Realista);
    assert_eq!(s.mensagem(), depois, "a mensagem não volta na segunda vez");
}

#[test]
fn realista_com_encaixe_em_curso_nao_troca_a_mensagem() {
    let (mut s, r1) = sessao_com_referencia();
    s.comecar_a_encaixar(r1).expect("começa");
    let do_passo = s.mensagem().to_owned();
    s.definir_modo_vista(ModoVista::Realista);
    assert_eq!(s.mensagem(), do_passo, "o encaixe mantém a sua mensagem");

    s.cancelar_encaixe();
    s.definir_modo_vista(ModoVista::Sombreado);
    s.definir_modo_vista(ModoVista::Realista);
    assert_eq!(
        s.mensagem(),
        FRASE_DO_REALISTA,
        "o aviso ainda não tinha saído"
    );
}

/// Quantas linhas das anotações ligam os dois pontos (em qualquer ordem). A aresta da caixa do
/// modelo também liga A e B nesta posição: por isso se conta, e não só se existe.
fn linhas_entre(s: &Sessao, a: [f64; 3], b: [f64; 3]) -> usize {
    let perto = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 0.01);
    s.anotacoes()
        .iter()
        .filter(|l| (perto(l.a, a) && perto(l.b, b)) || (perto(l.a, b) && perto(l.b, a)))
        .count()
}

#[test]
fn linha_ab_do_pronto_esta_na_posicao_calculada() {
    let (mut s, r1) = sessao_com_referencia();
    encaixe_ate_obra_b(&mut s, r1);
    clicar_no(&mut s, [600.0, 300.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::Pronto);

    // A aresta da caixa do modelo (uma) mais a linha A-B (outra): duas.
    assert_eq!(
        linhas_entre(&s, [600.0, 0.0, 0.0], [600.0, 300.0, 0.0]),
        2,
        "a linha A-B na posição nova, além da aresta da caixa"
    );
}

#[test]
fn linha_ab_com_giro_digitado_nao_tem_a_linha_do_b() {
    let (mut s, r1) = sessao_com_referencia();
    s.comecar_a_encaixar(r1).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    s.encaixar_pelo_giro(90.0).expect("pelo giro");
    assert_eq!(passo(&s), PassoDoEncaixe::Pronto);
    assert_eq!(
        linhas_entre(&s, [600.0, 0.0, 0.0], [600.0, 300.0, 0.0]),
        1,
        "sem par B, só a aresta da caixa liga A e B"
    );
}

#[test]
fn tem_modelo_e_mostrar_o_padrao_ligado() {
    let mut s = Sessao::nova();
    assert!(
        !s.tem_modelo_do_arquiteto(),
        "sem remessa, o item fica desabilitado"
    );
    assert!(s.mostrar_modelo_do_arquiteto(), "padrão ligado");
    let r1 = importar_remessa(&mut s, "arquiteto.obj");
    assert!(s.tem_modelo_do_arquiteto());
    let _ = r1;
}

/// Quantas cruzes (três linhas com o meio no ponto) estão em `p`.
fn cruzes_em(s: &Sessao, p: [f64; 3]) -> usize {
    let perto = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.01);
    s.anotacoes()
        .iter()
        .filter(|l| {
            let meio = [
                (l.a[0] + l.b[0]) / 2.0,
                (l.a[1] + l.b[1]) / 2.0,
                (l.a[2] + l.b[2]) / 2.0,
            ];
            perto(meio, p)
        })
        .count()
}

#[test]
fn girar_sem_ver_recusa_o_modelo_fora_da_vista_e_nada_muda() {
    let (mut s, r) = sessao_com_referencia();
    let m = malha_da_remessa(&s, r);
    s.selecionar_blocos(&[m]);
    assert!(s.selecao().contem(Item::Decoracao(m)));
    let pos_antes = s.projeto().malhas().obter(m).expect("malha").posicao;
    let proximo_antes = s.historico().proximo_desfazer().map(str::to_owned);
    let pode_antes = s.pode_desfazer();

    s.definir_modo_vista(ModoVista::Realista);
    match s.girar_decoracao_ativa(15.0) {
        Err(editor::sessao::ErroDecoracao::Invalido(texto)) => {
            assert_eq!(texto, "o modelo do arquiteto não está à vista");
        }
        outro => panic!("devia recusar com Invalido: {outro:?}"),
    }
    assert_eq!(
        s.projeto().malhas().obter(m).expect("malha").posicao,
        pos_antes
    );
    assert_eq!(
        s.historico().proximo_desfazer().map(str::to_owned),
        proximo_antes
    );
    assert_eq!(s.pode_desfazer(), pode_antes);

    s.definir_modo_vista(ModoVista::Sombreado);
    assert!(s.girar_decoracao_ativa(15.0).expect("gira"));
    assert_ne!(
        s.projeto().malhas().obter(m).expect("malha").posicao,
        pos_antes
    );
}

#[test]
fn importar_no_realista_junta_o_aviso_uma_vez() {
    let mut s = Sessao::nova();
    s.definir_modo_vista(ModoVista::Realista);
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar");
    assert!(
        s.mensagem()
            .ends_with(". No Realista o modelo do arquiteto não aparece."),
        "mensagem: {}",
        s.mensagem()
    );
    let imp2 = s
        .preparar_importacao(CUBO.as_bytes(), "outro.obj", &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao_do_arquiteto(&imp2, &dados())
        .expect("importar");
    assert!(!s.mensagem().contains("No Realista"), "o aviso não repete");
}

#[test]
fn confirmar_o_encaixe_liga_o_modelo_mesmo_desligado_no_meio() {
    let (mut s, r) = sessao_com_referencia();
    let m = malha_da_remessa(&s, r);
    encaixe_ate_obra_b(&mut s, r);
    clicar_no(&mut s, [600.0, 300.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::Pronto);
    s.alternar_modelo_do_arquiteto();
    assert!(!s.mostrar_modelo_do_arquiteto());
    s.confirmar_encaixe(false).expect("confirma");
    assert!(s.mostrar_modelo_do_arquiteto(), "confirmar liga o item");
    assert!(visivel(&mut s, m));
}

#[test]
fn travar_em_somente_leitura_nao_liga_o_modelo() {
    let (mut s, r) = sessao_com_referencia();
    s.alternar_modelo_do_arquiteto();
    s.definir_somente_leitura(true);
    assert!(
        s.travar_do_arquiteto(r).is_err(),
        "recusa em somente leitura"
    );
    assert!(!s.mostrar_modelo_do_arquiteto(), "a recusa não liga");
}

#[test]
fn destravar_ja_destravada_nao_liga_o_modelo() {
    let (mut s, r) = sessao_com_referencia();
    s.alternar_modelo_do_arquiteto();
    s.destravar_do_arquiteto(r).expect("nada a fazer");
    assert!(!s.mostrar_modelo_do_arquiteto(), "já destravada não liga");
}

#[test]
fn ligar_e_desligar_nao_mudam_o_historico() {
    let (mut s, _r) = sessao_com_referencia();
    let pode = s.pode_desfazer();
    let proximo = s.historico().proximo_desfazer().map(str::to_owned);
    s.alternar_modelo_do_arquiteto();
    s.alternar_modelo_do_arquiteto();
    assert_eq!(s.pode_desfazer(), pode);
    assert_eq!(s.historico().proximo_desfazer().map(str::to_owned), proximo);
}

#[test]
fn giro_digitado_tem_a_cruz_do_a_e_nenhuma_no_b() {
    let (mut s, r1) = sessao_com_referencia();
    s.comecar_a_encaixar(r1).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    s.encaixar_pelo_giro(90.0).expect("pelo giro");
    assert!(
        cruzes_em(&s, [600.0, 0.0, 0.0]) == 9,
        "a cruz do A na posição calculada"
    );
    assert_eq!(cruzes_em(&s, [600.0, 300.0, 0.0]), 0, "sem cruz no B");
}

#[test]
fn em_obra_a_o_clique_no_canto_da_outra_remessa_a_captura() {
    let (mut s, r1) = sessao_com_referencia();
    let r2 = importar_remessa(&mut s, "outro.obj");
    let m2 = malha_da_remessa(&s, r2);
    // A segunda remessa vai 1500 mm ao lado (cubo de 300 mm, centro em (1500, 0), base em 500 mm).
    s.posicionar_decoracao(m2, 1500.0, 0.0, 500.0, 0.0)
        .expect("segunda remessa ao lado");
    s.enquadrar_tudo();
    // O canto de cima da segunda, fora do piso: (1350, -150, 800).
    let canto = [1350.0, -150.0, 800.0];
    s.comecar_a_encaixar(r1).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraA);
    assert_eq!(
        cruzes_em(&s, canto),
        0,
        "antes do clique não há cruz nesse canto"
    );
    clicar_no(&mut s, canto);
    assert_eq!(
        passo(&s),
        PassoDoEncaixe::ModeloB,
        "o clique na obra foi aceito"
    );
    // A cruz do ponto da obra (3 linhas) e a da atração (3 linhas), no canto dela.
    assert_eq!(cruzes_em(&s, canto), 6, "a cruz no canto capturado");
}

// Ajudantes de catálogo copiados de tests/inserir_modulos.rs (mesmas linhas, sem mudança).
use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida};
use modelo::{Material, Medida, TipoMaterial};
fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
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
    }
}

fn item(codigo: &str, regra: modelo::RegraFuracao) -> modelo::ItemFerragem {
    modelo::ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", modelo::RegraFuracao::minifix()),
            item("CAVILHA", modelo::RegraFuracao::cavilha()),
            item("SUPORTE", modelo::RegraFuracao::suporte_prateleira()),
            item("DOB-35", modelo::RegraFuracao::dobradica_caneco()),
            item("PUX-128", modelo::RegraFuracao::puxador()),
            item("COR-45", modelo::RegraFuracao::corredica_telescopica()),
            item("PIS-80", modelo::RegraFuracao::pistao()),
            item("TRILHO-2", modelo::RegraFuracao::trilho()),
            item("ROLDANA", modelo::RegraFuracao::sem_usinagem()),
            item("LIGACAO", modelo::RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", modelo::RegraFuracao::carrossel()),
            item("CANTO-MAGICO", modelo::RegraFuracao::canto_magico()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: Some("LIGACAO".into()),
        ferragem_de_canto: match partida.ferragem_de_canto() {
            Some(modelo::TipoFerragemDeCanto::CantoMagico) => Some("CANTO-MAGICO".into()),
            Some(_) => Some("CARROSSEL".into()),
            None => None,
        },
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

/// Um móvel inserido na obra e a edição dele aberta (o móvel é o selecionado depois de inserir).
fn com_movel_em_edicao(s: &mut Sessao) {
    let c = catalogo();
    s.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .expect("móvel");
    assert!(s.entrar_na_edicao_do_movel(), "a edição do móvel abre");
}

#[test]
fn com_a_edicao_do_movel_aberta_esconder_da_a_mesma_cena_e_fechar_mostra_a_obra_sem_o_modelo() {
    let (mut s, r) = sessao_com_referencia();
    let m = malha_da_remessa(&s, r);
    com_movel_em_edicao(&mut s);
    let antes = s.cena();
    s.alternar_modelo_do_arquiteto();
    assert!(
        *s.cena() == *antes,
        "com a edição aberta, esconder dá a mesma cena"
    );
    s.sair_da_edicao_do_movel();
    assert!(
        !visivel(&mut s, m),
        "fechada a edição, a obra não mostra o modelo"
    );
}

#[test]
fn com_a_edicao_do_movel_aberta_o_realista_nao_gasta_o_aviso() {
    let (mut s, _r) = sessao_com_referencia();
    com_movel_em_edicao(&mut s);
    s.definir_modo_vista(ModoVista::Realista);
    assert_ne!(
        s.mensagem(),
        FRASE_DO_REALISTA,
        "sem aviso com a edição aberta"
    );
    s.sair_da_edicao_do_movel();
    s.definir_modo_vista(ModoVista::Sombreado);
    s.definir_modo_vista(ModoVista::Realista);
    assert_eq!(s.mensagem(), FRASE_DO_REALISTA, "o aviso ainda sai depois");
}

#[test]
fn fita_pega_o_modelo_por_cima_e_o_canto_do_movel_quando_desligado() {
    let (mut s, r) = sessao_com_referencia();
    let m = malha_da_remessa(&s, r);
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    // O canto de cima do móvel (o de menor x + y entre os vértices do topo).
    let (topo, canto) = {
        let cena = s.cena_da_obra();
        let pontos: Vec<[f64; 3]> = cena
            .objetos
            .iter()
            .filter(|o| {
                matches!(o.referencia, ReferenciaObjeto::Chapa { movel: mv, .. } if mv == movel)
            })
            .flat_map(|o| o.malha.posicoes.iter().copied())
            .collect();
        let topo = pontos
            .iter()
            .map(|p| p[2])
            .fold(f64::NEG_INFINITY, f64::max);
        let canto = pontos
            .iter()
            .copied()
            .filter(|p| p[2] > topo - 0.01)
            .min_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])))
            .expect("canto de cima");
        (topo, canto)
    };
    // O modelo do arquiteto (cubo de 300 mm) fica por cima desse canto.
    s.posicionar_decoracao(m, canto[0], canto[1], topo + 100.0, 0.0)
        .expect("o modelo sobre o canto");
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let (x, y) = pixel(&mut s, [canto[0], canto[1], topo]);
    let ligado = s.fita_mover(x, y).expect("a fita acha algo");
    assert!(
        ligado.ponto[2] > topo + 50.0,
        "com o item ligado, a fita pega o modelo por cima: {:?}",
        ligado.ponto
    );
    s.alternar_modelo_do_arquiteto();
    let desligado = s.fita_mover(x, y).expect("a fita acha o móvel");
    assert!(
        (0..3).all(|i| (desligado.ponto[i] - canto[i]).abs() < 0.01),
        "com o item desligado, a fita pega o canto do móvel: {:?} x {:?}",
        desligado.ponto,
        canto
    );
}

/// Uma grade de `n` × `n` quadrados (2·n² triângulos), 10 mm por lado, com ondulação leve em Z para
/// não ser plana. Inventada.
fn grade_obj(n: usize) -> String {
    use std::fmt::Write as _;
    let mut t = String::with_capacity(n * n * 60);
    t.push_str("o Grade\n");
    for j in 0..=n {
        for i in 0..=n {
            let z = 5.0 * ((i as f64) * 0.05).sin() * ((j as f64) * 0.05).cos();
            writeln!(t, "v {} {} {z:.3}", i * 10, j * 10).expect("escreve");
        }
    }
    let linha = n + 1;
    for j in 0..n {
        for i in 0..n {
            let a = j * linha + i + 1;
            let b = a + 1;
            let c = a + linha + 1;
            let d = a + linha;
            writeln!(t, "f {a} {b} {c}").expect("escreve");
            writeln!(t, "f {a} {c} {d}").expect("escreve");
        }
    }
    t
}

#[test]
#[ignore = "mede tempo com 4 milhões de triângulos: rodar em release"]
fn tempo_de_esconder_e_mostrar_com_4_milhoes_de_triangulos() {
    use std::time::Instant;
    let n: usize = 1414;
    let obj = grade_obj(n);
    let mut s = Sessao::nova();
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    let t0 = Instant::now();
    let mut imp = s
        .preparar_importacao(obj.as_bytes(), "grade.obj", &SemRecursos)
        .expect("preparar a grade");
    // A grade pede decisão do laudo: responde "Manter assim" (sem mudar a geometria).
    for i in 0..imp.decisoes().len() {
        imp.responder_decisao(i, false).expect("mantém");
    }
    let feito = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar a grade");
    println!(
        "importar a grade ({} triângulos): {} ms",
        2 * n * n,
        t0.elapsed().as_secs_f64() * 1000.0
    );
    let remessa = feito.remessa.expect("remessa criada");
    let malha = malha_da_remessa(&s, remessa);
    s.enquadrar_tudo();
    let centro = (n as f64) * 5.0;
    let (x, y) = pixel(&mut s, [centro, centro, 0.0]);
    s.definir_ferramenta(Ferramenta::FitaMetrica);

    let t = Instant::now();
    let _ = s.cena();
    println!(
        "primeira cena (com o modelo): {} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let t = Instant::now();
    let _ = s.fita_mover(x, y);
    println!(
        "primeira captura (monta o índice): {} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );

    for ciclo in 1..=2 {
        s.alternar_modelo_do_arquiteto();
        let t = Instant::now();
        let _ = s.cena();
        println!(
            "ciclo {ciclo}, esconder: cena() {} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
        let t = Instant::now();
        let _ = s.fita_mover(x, y);
        println!(
            "ciclo {ciclo}, esconder: captura {} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );

        s.alternar_modelo_do_arquiteto();
        let t = Instant::now();
        let _ = s.cena();
        println!(
            "ciclo {ciclo}, mostrar: cena() {} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
        let t = Instant::now();
        let _ = s.fita_mover(x, y);
        println!(
            "ciclo {ciclo}, mostrar: captura {} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    assert!(visivel(&mut s, malha), "o modelo volta à vista ao mostrar");
}
