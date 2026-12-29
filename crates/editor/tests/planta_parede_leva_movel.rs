//! A parede movida leva junto o móvel encostado nela (D3). Cenário e ajudantes de
//! `planta_movel_comum`: sala de 4000 × 3000 com paredes de 150 no eixo e o balcão de 800 × 560
//! encaixado no canto da origem, fundo na parede de baixo (`sul`) e lateral na da esquerda
//! (`oeste`). Os seis exemplos do contrato vêm primeiro; depois a Parte 2 (S, casos-limite,
//! elevação e a conta dos avisos).

mod planta_movel_comum;

use cad2d::vistas::{Olhar, ParametrosVista, gerar_elevacao};
use editor::planta::TeclaDeComando;
use editor::{Item, Modificadores, PontoDePartida, Sessao};
use modelo::{Ambiente, Id, Movel, Parede, Ponto2D};
use planta_movel_comum::*;

/// Os cantos (início e fim) de uma parede do projeto.
fn cantos(s: &Sessao, id: Id<Parede>) -> ((f64, f64), (f64, f64)) {
    let w = s.projeto().paredes().obter(id).expect("parede");
    ((w.inicio.x, w.inicio.y), (w.fim.x, w.fim.y))
}

/// A parede que vai de `a` até `b` (os cantos exatos, como a cena os põe).
fn parede_entre(s: &Sessao, a: (f64, f64), b: (f64, f64)) -> Id<Parede> {
    s.projeto()
        .paredes()
        .iter()
        .find(|(_, w)| (w.inicio.x, w.inicio.y) == a && (w.fim.x, w.fim.y) == b)
        .map(|(id, _)| id)
        .expect("a parede da cena")
}

/// Tira a seleção da cena (o balcão) com Esc e põe só a parede (x, y) na seleção: o teste move a
/// parede sem o móvel selecionado junto.
fn so_a_parede(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Esc));
    clicar(s, x, y);
}

/// Põe um móvel de teste, com a posição `t` e o vínculo dados. A forma vem do pedido da cena
/// (`partida`); a posição, da conta do teste.
fn copia(
    s: &mut Sessao,
    partida: PontoDePartida,
    ambiente: Id<Ambiente>,
    base: Id<Movel>,
    t: [f64; 3],
    encostado: Option<Id<Parede>>,
) -> Id<Movel> {
    let novo = s
        .inserir_movel_de_partida(&pedido(partida, ambiente), &catalogo())
        .expect("insere o móvel de teste");
    let mut posicao = s.projeto().moveis().obter(base).expect("o balcão").posicao;
    posicao.translacao = t;
    s.aplicar_no_projeto(|pr| {
        pr.transacao("posiciona o móvel de teste", |tx| {
            tx.alterar(novo, |mv: &mut Movel| {
                mv.posicao = posicao;
                mv.encostado_em = encostado;
            })
        })
    })
    .expect("posiciona o móvel de teste");
    novo
}

/// Quantos móveis a elevação da parede mostra, de qualquer lado.
fn vistos(s: &Sessao, parede: Id<Parede>) -> usize {
    let par = ParametrosVista::default();
    [Olhar::ParaDireita, Olhar::ParaEsquerda]
        .into_iter()
        .map(|o| gerar_elevacao(s.projeto(), parede, o, &par).moveis)
        .sum()
}

/// `M` na parede de baixo, `@0,-300`: o balcão anda -300 em Y, continua encostado; um desfazer
/// volta os dois.
#[test]
fn m_na_parede_de_baixo_leva_o_balcao_e_um_desfazer_volta_os_dois() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    so_a_parede(&mut c.s, 1000.0, 0.0);
    assert!(c.s.selecao().contem(Item::Parede(c.sul)));
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    let depois = translacao(&c.s, c.balcao);
    assert!(
        perto(depois[0], antes[0]) && perto(depois[1], antes[1] - 300.0),
        "o balcão anda -300 em Y: {depois:?}"
    );
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
    assert_eq!(cantos(&c.s, c.sul), ((0.0, -300.0), (4000.0, -300.0)));

    desfazer(&mut c.s);
    assert!(perto(translacao(&c.s, c.balcao)[1], antes[1]));
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
    assert_eq!(cantos(&c.s, c.sul), ((0.0, 0.0), (4000.0, 0.0)));
}

/// `M` na parede da esquerda, `@-300,0`: o balcão fica, com o aviso de que ele encostava; a de
/// baixo só cresce para a esquerda e o vínculo continua.
#[test]
fn m_na_parede_da_esquerda_300_para_fora_deixa_o_balcao_e_avisa() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    so_a_parede(&mut c.s, 0.0, 1500.0);
    assert!(c.s.selecao().contem(Item::Parede(c.oeste)));
    linhas(&mut c.s, &["M", "0,0", "@-300,0"]);

    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
    assert_eq!(cantos(&c.s, c.sul), ((-300.0, 0.0), (4000.0, 0.0)));
    let msgs = mensagens(&c.s);
    assert!(
        msgs.contains("encostava na parede movida e ficou onde estava: confira."),
        "{msgs}"
    );
}

/// `M` na parede da esquerda, `@1000,0`: a de baixo passa a ir de 1000 a 4000; as costas (75 a
/// 875) não cabem mais, então o balcão fica sem encosto, com o aviso "não cabe mais".
#[test]
fn m_na_parede_da_esquerda_1000_para_dentro_solta_o_balcao_que_nao_cabe() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    so_a_parede(&mut c.s, 0.0, 1500.0);
    linhas(&mut c.s, &["M", "0,0", "@1000,0"]);

    assert_eq!(cantos(&c.s, c.sul), ((1000.0, 0.0), (4000.0, 0.0)));
    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), None);
    let msgs = mensagens(&c.s);
    assert!(msgs.contains("ele não cabe mais na parede."), "{msgs}");
}

/// `M` na parede da esquerda, `@0,200`: a ponta esquerda da de baixo sobe 200 e ela gira; o
/// balcão fica sem encosto, com o aviso "mudou de direção".
#[test]
fn m_na_parede_da_esquerda_0_200_gira_a_de_baixo_e_solta_o_balcao() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    so_a_parede(&mut c.s, 0.0, 1500.0);
    linhas(&mut c.s, &["M", "0,0", "@0,200"]);

    assert_eq!(cantos(&c.s, c.sul), ((0.0, 200.0), (4000.0, 0.0)));
    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), None);
    let msgs = mensagens(&c.s);
    assert!(msgs.contains("a parede dele mudou de direção."), "{msgs}");
}

/// `S` na ponta direita da parede de baixo, +500: a parede vai até 4500; o balcão não muda e
/// não sai nenhum aviso dele. A janela vai da direita para a esquerda (toque) e cobre a ponta
/// (4000, 0); a parede da direita, que tem essa ponta, entorta (é esperado).
#[test]
fn s_na_ponta_direita_da_parede_de_baixo_nao_mexe_no_balcao() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    c.s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Esc));
    linhas(&mut c.s, &["S"]);
    c.s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            Ponto2D::novo(4300.0, -300.0),
            Ponto2D::novo(3700.0, 300.0),
            Modificadores::NENHUM,
        )
    });
    c.s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
    linhas(&mut c.s, &["4000,0", "@500,0"]);

    assert_eq!(cantos(&c.s, c.sul), ((0.0, 0.0), (4500.0, 0.0)));
    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
    let msgs = mensagens(&c.s);
    assert!(
        !msgs.contains("encostava") && !msgs.contains("não está mais encostado"),
        "o balcão não avisa: {msgs}"
    );
}

/// Parede de baixo e balcão selecionados juntos, `@0,-300`: o par anda 300, não 600. O vínculo
/// fica (o móvel só anda `d`, como no caso de um móvel selecionado com a parede).
#[test]
fn parede_de_baixo_e_balcao_juntos_andam_300_e_nao_600() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    // O balcão já está selecionado; o Ctrl-clique soma a parede de baixo.
    c.s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(1000.0, 0.0), Modificadores::CTRL));
    assert!(c.s.selecao().contem(Item::Parede(c.sul)));
    assert!(c.s.selecao().contem(Item::Movel(c.balcao)));
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    let depois = translacao(&c.s, c.balcao);
    assert!(
        perto(depois[1], antes[1] - 300.0),
        "anda 300, não 600: {depois:?}"
    );
    assert_eq!(cantos(&c.s, c.sul), ((0.0, -300.0), (4000.0, -300.0)));
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
}

// ------------------------------------------------------------------------- Parte 2

/// Parede de baixo com o balcão dela selecionado: o `M` anda uma vez só, e o texto não diz que
/// o móvel deixou de acompanhar.
#[test]
fn m_da_parede_de_baixo_com_o_balcao_selecionado_anda_uma_vez_so() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    clicar(&mut c.s, 1000.0, 0.0);
    assert!(c.s.selecao().contem(Item::Parede(c.sul)));
    assert!(c.s.selecao().contem(Item::Movel(c.balcao)));
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    let depois = translacao(&c.s, c.balcao);
    assert!(
        perto(depois[1], antes[1] - 300.0),
        "anda uma vez: {depois:?}"
    );
    let msgs = mensagens(&c.s);
    assert!(
        !msgs.contains("não está mais encostado") && !msgs.contains("encostava"),
        "{msgs}"
    );
}

/// Parede da esquerda com o balcão selecionado junto: o móvel selecionado não entra na conta de
/// `acompanhar_moveis`, então não sai o aviso "encostava na parede movida" dele.
#[test]
fn parede_movida_com_o_balcao_selecionado_nao_avisa_o_balcao() {
    let mut c = cena();
    clicar(&mut c.s, 0.0, 1500.0);
    assert!(c.s.selecao().contem(Item::Movel(c.balcao)));
    linhas(&mut c.s, &["M", "0,0", "@-300,0"]);

    let msgs = mensagens(&c.s);
    assert!(!msgs.contains("encostava na parede movida"), "{msgs}");
}

/// Parede vizinha que só entorta porque a outra andou (canto em comum): o móvel encostado nela
/// solta o encosto, com o aviso de direção, e não anda.
#[test]
fn parede_vizinha_que_so_entorta_solta_o_movel_dela() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    let oeste = c.oeste;
    let balcao = c.balcao;
    c.s.aplicar_no_projeto(|pr| {
        pr.transacao("encosta o balcão na esquerda", |tx| {
            tx.alterar(balcao, |mv: &mut Movel| mv.encostado_em = Some(oeste))
        })
    })
    .expect("encosta o balcão na esquerda");
    so_a_parede(&mut c.s, 1000.0, 0.0);
    linhas(&mut c.s, &["M", "0,0", "@300,0"]);

    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), None);
    let msgs = mensagens(&c.s);
    assert!(msgs.contains("a parede dele mudou de direção."), "{msgs}");
}

/// Dois móveis na mesma parede: os dois andam -300 e continuam encostados; a altura do segundo
/// (aéreo) fica igual.
#[test]
fn dois_moveis_na_mesma_parede_andam_juntos_e_o_aereo_fica_na_altura() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    let ambiente = c.ambiente;
    let sul = c.sul;
    let base = c.balcao;
    let segundo = copia(
        &mut c.s,
        PontoDePartida::Aereo,
        ambiente,
        base,
        [antes[0] + 1000.0, antes[1], 1400.0],
        Some(sul),
    );
    let antes_segundo = translacao(&c.s, segundo);
    so_a_parede(&mut c.s, 1000.0, 0.0);
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    assert!(perto(translacao(&c.s, c.balcao)[1], antes[1] - 300.0));
    let depois = translacao(&c.s, segundo);
    assert!(perto(depois[1], antes_segundo[1] - 300.0), "{depois:?}");
    assert!(perto(depois[0], antes_segundo[0]), "{depois:?}");
    assert!(
        perto(depois[2], 1400.0),
        "a altura do aéreo fica: {depois:?}"
    );
    assert_eq!(vinculo(&c.s, segundo), Some(sul));
}

/// Móvel sem vínculo, longe da parede: nada muda nele e nenhum aviso dele sai.
#[test]
fn movel_sem_vinculo_longe_da_parede_nao_muda() {
    let mut c = cena();
    let ambiente = c.ambiente;
    let base = c.balcao;
    let longe = copia(
        &mut c.s,
        PontoDePartida::Balcao,
        ambiente,
        base,
        [2500.0, 1500.0, 0.0],
        None,
    );
    let antes = translacao(&c.s, longe);
    so_a_parede(&mut c.s, 1000.0, 0.0);
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    assert_eq!(translacao(&c.s, longe), antes);
    assert_eq!(vinculo(&c.s, longe), None);
    let msgs = mensagens(&c.s);
    assert!(
        !msgs.contains("encostava") && !msgs.contains("não está mais encostado"),
        "{msgs}"
    );
}

/// Móvel encostado numa parede que não mudou (a de cima, que não divide canto com a de baixo):
/// nada muda nele.
#[test]
fn movel_encostado_em_parede_que_nao_mudou_fica_quieto() {
    let mut c = cena();
    let ambiente = c.ambiente;
    let base = c.balcao;
    let norte = parede_entre(&c.s, (4000.0, 3000.0), (0.0, 3000.0));
    let no_norte = copia(
        &mut c.s,
        PontoDePartida::Balcao,
        ambiente,
        base,
        [2000.0, 2850.0, 0.0],
        Some(norte),
    );
    let antes = translacao(&c.s, no_norte);
    so_a_parede(&mut c.s, 1000.0, 0.0);
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    assert_eq!(translacao(&c.s, no_norte), antes);
    assert_eq!(vinculo(&c.s, no_norte), Some(norte));
}

/// As chapas do balcão têm o mesmo tamanho antes e depois de andar com a parede.
#[test]
fn chapas_do_balcao_iguais_antes_e_depois_de_andar_com_a_parede() {
    let mut c = cena();
    let ((x0, x1), (y0, y1)) = caixa_do_movel(&c.s, c.balcao);
    so_a_parede(&mut c.s, 1000.0, 0.0);
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);
    let ((x0b, x1b), (y0b, y1b)) = caixa_do_movel(&c.s, c.balcao);

    assert!(perto(x1 - x0, x1b - x0b), "a largura muda");
    assert!(perto(y1 - y0, y1b - y0b), "a altura muda");
}

/// Caso 10 do D2 na elevação da parede de baixo, por contagem de móveis: `@500,0` mantém o
/// balcão na elevação (ele anda 500 em X); `@500,300` solto some dela.
#[test]
fn caso_10_elevacao_mostra_o_balcao_com_500_e_some_quando_solto() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    let vistos_antes = vistos(&c.s, c.sul);
    assert!(
        vistos_antes >= 1,
        "o balcão encostado aparece na elevação: {vistos_antes}"
    );

    linhas(&mut c.s, &["M", "0,0", "@500,0"]);
    assert!(perto(translacao(&c.s, c.balcao)[0], antes[0] + 500.0));
    assert_eq!(vistos(&c.s, c.sul), vistos_antes);
    desfazer(&mut c.s);

    linhas(&mut c.s, &["M", "0,0", "@500,300"]);
    assert_eq!(vistos(&c.s, c.sul), 0, "solto, o balcão não aparece");
}

/// Elevação antes e depois de a parede andar com o móvel: a mesma quantidade de móveis na
/// elevação da parede de baixo, agora na posição nova.
#[test]
fn elevacao_da_parede_de_baixo_antes_e_depois_do_movimento_tem_os_mesmos_moveis() {
    let mut c = cena();
    let antes = vistos(&c.s, c.sul);
    so_a_parede(&mut c.s, 1000.0, 0.0);
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);
    let nova = parede_entre(&c.s, (0.0, -300.0), (4000.0, -300.0));
    assert_eq!(vistos(&c.s, nova), antes);
    // As costas do balcão (y mínimo da caixa) estavam em y = 75 e andaram os -300 da parede: -225.
    let ((_, _), (costas_y, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(costas_y, -225.0), "as costas em y = -225: {costas_y}");
}

/// Sete móveis que encostavam na parede movida e ficaram: cinco avisos e a linha do resto.
#[test]
fn sete_moveis_que_ficam_dao_cinco_avisos_e_a_linha_do_resto() {
    let mut c = cena();
    let ambiente = c.ambiente;
    let base = c.balcao;
    let antes = translacao(&c.s, base);
    // Seis cópias sem vínculo, na mesma posição da cena: cada uma também encosta na face da esquerda.
    for _ in 0..6 {
        copia(
            &mut c.s,
            PontoDePartida::Balcao,
            ambiente,
            base,
            antes,
            None,
        );
    }
    so_a_parede(&mut c.s, 0.0, 1500.0);
    linhas(&mut c.s, &["M", "0,0", "@-300,0"]);

    let msgs = mensagens(&c.s);
    assert_eq!(
        msgs.matches("encostava na parede movida").count(),
        5,
        "{msgs}"
    );
    assert!(msgs.contains("E mais 2 móveis para conferir."), "{msgs}");
}

/// Projeto sem cômodo: o aviso de cômodos não sai.
#[test]
fn projeto_sem_comodo_nao_avisa_comodos() {
    let mut c = cena();
    let comodo =
        c.s.projeto()
            .comodos()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("o cômodo da cena");
    c.s.aplicar_no_projeto(|pr| {
        pr.transacao("apaga o cômodo", |tx| tx.remover(comodo).map(|_| ()))
    })
    .expect("apaga o cômodo");
    so_a_parede(&mut c.s, 1000.0, 0.0);
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    let msgs = mensagens(&c.s);
    assert!(!msgs.contains("cômodos não acompanham"), "{msgs}");
}

// ------------------------------------------------------------------------- Parte 3 (D3c)

/// Põe o balcão no meio da parede de baixo: a translação dele ganha `dx` em X, por transação. O
/// vínculo e a rotação ficam como estão.
fn balcao_para_o_meio(s: &mut Sessao, balcao: Id<Movel>, dx: f64) {
    s.aplicar_no_projeto(|pr| {
        pr.transacao("põe o balcão no meio da parede", |tx| {
            tx.alterar(balcao, |mv: &mut Movel| mv.posicao.translacao[0] += dx)
        })
    })
    .expect("põe o balcão no meio");
}

/// Seleciona a parede da esquerda e a da direita (a da esquerda com o clique simples, a da direita
/// com Ctrl), sem o balcão.
fn esquerda_e_direita(c: &mut Cena) {
    so_a_parede(&mut c.s, 0.0, 1500.0);
    c.s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(4000.0, 1500.0), Modificadores::CTRL));
}

/// A: as duas paredes laterais andam `@0,-300`, então a de baixo tem as duas pontas andadas pelo
/// mesmo vetor e vai inteira para y = -300. O balcão, no meio dela, anda só a perpendicular (-300 em
/// Y), segue encostado e não avisa.
#[test]
fn parede_de_baixo_levada_inteira_leva_o_balcao_so_na_perpendicular() {
    let mut c = cena();
    balcao_para_o_meio(&mut c.s, c.balcao, 2000.0);
    let antes = translacao(&c.s, c.balcao);
    esquerda_e_direita(&mut c);
    assert!(c.s.selecao().contem(Item::Parede(c.oeste)));
    assert!(c.s.selecao().contem(Item::Parede(parede_entre(
        &c.s,
        (4000.0, 0.0),
        (4000.0, 3000.0)
    ))));
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    assert_eq!(cantos(&c.s, c.sul), ((0.0, -300.0), (4000.0, -300.0)));
    let depois = translacao(&c.s, c.balcao);
    assert!(
        perto(depois[0], antes[0]) && perto(depois[1], antes[1] - 300.0),
        "o balcão anda -300 em Y e 0 em X: {depois:?}"
    );
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
    let msgs = mensagens(&c.s);
    assert!(!msgs.contains("encostava"), "o balcão não avisa: {msgs}");
}

/// A2: as mesmas paredes, `@200,-300`. As pontas andam (200, -300); a de baixo leva o balcão só na
/// perpendicular, então ele anda 0 em X e -300 em Y (a parte em X do vetor não entra).
#[test]
fn parede_de_baixo_levada_com_vetor_inclinado_anda_so_na_perpendicular() {
    let mut c = cena();
    balcao_para_o_meio(&mut c.s, c.balcao, 2000.0);
    let antes = translacao(&c.s, c.balcao);
    esquerda_e_direita(&mut c);
    linhas(&mut c.s, &["M", "0,0", "@200,-300"]);

    assert_eq!(cantos(&c.s, c.sul), ((200.0, -300.0), (4200.0, -300.0)));
    let depois = translacao(&c.s, c.balcao);
    assert!(
        perto(depois[0], antes[0]) && perto(depois[1], antes[1] - 300.0),
        "0 em X e -300 em Y, não {depois:?}"
    );
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
}

/// A3: um móvel sem vínculo, na mesma posição do balcão do caso A, fica onde está e recebe o aviso
/// de que encostava na parede movida.
#[test]
fn movel_sem_vinculo_encostado_na_parede_levada_fica_e_avisa() {
    let mut c = cena();
    balcao_para_o_meio(&mut c.s, c.balcao, 2000.0);
    let ambiente = c.ambiente;
    let base = c.balcao;
    let antes = translacao(&c.s, base);
    let solto = copia(
        &mut c.s,
        PontoDePartida::Balcao,
        ambiente,
        base,
        antes,
        None,
    );
    esquerda_e_direita(&mut c);
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    assert_eq!(translacao(&c.s, solto), antes);
    assert_eq!(vinculo(&c.s, solto), None);
    let msgs = mensagens(&c.s);
    assert!(
        msgs.contains("encostava na parede movida e ficou onde estava: confira."),
        "{msgs}"
    );
}

/// B: só a parede da esquerda anda `@0,30`. A de baixo muda de direção (a ponta dela sobe 30, a outra
/// fica) e o balcão no meio não anda: vínculo `None` e o aviso de direção.
#[test]
fn so_a_parede_da_esquerda_entorta_e_solta_o_balcao_do_meio() {
    let mut c = cena();
    balcao_para_o_meio(&mut c.s, c.balcao, 2000.0);
    let antes = translacao(&c.s, c.balcao);
    so_a_parede(&mut c.s, 0.0, 1500.0);
    linhas(&mut c.s, &["M", "0,0", "@0,30"]);

    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), None);
    let msgs = mensagens(&c.s);
    assert!(msgs.contains("a parede dele mudou de direção."), "{msgs}");
}

/// B, com `@0,0.5`: a parede gira menos que o limite de ângulo e o meio das costas muda só 0,2 mm de
/// distância ao eixo (até 1 mm). Nada muda para o balcão: continua encostado e sem aviso dele.
#[test]
fn so_a_parede_da_esquerda_meio_mm_nao_solta_o_balcao_do_meio() {
    let mut c = cena();
    balcao_para_o_meio(&mut c.s, c.balcao, 2000.0);
    let antes = translacao(&c.s, c.balcao);
    so_a_parede(&mut c.s, 0.0, 1500.0);
    linhas(&mut c.s, &["M", "0,0", "@0,0.5"]);

    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
    let msgs = mensagens(&c.s);
    assert!(!msgs.contains("mudou de direção"), "{msgs}");
}

/// C: a janela `S` cruza o balcão do canto e a ponta da parede de baixo; a base `0,0` e o destino
/// `@1000,0` põem a ponta em x = 1000. A parede vai de 1000 a 4000; o balcão do canto fica, sem
/// encosto, com o aviso de que não cabe mais. O esticar não move móvel.
#[test]
fn s_com_o_balcao_do_canto_na_janela_nao_move_o_balcao_e_avisa_que_nao_cabe() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    c.s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Esc));
    linhas(&mut c.s, &["S"]);
    c.s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            Ponto2D::novo(300.0, 300.0),
            Ponto2D::novo(-300.0, -300.0),
            Modificadores::NENHUM,
        )
    });
    c.s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
    linhas(&mut c.s, &["0,0", "@1000,0"]);

    assert_eq!(cantos(&c.s, c.sul), ((1000.0, 0.0), (4000.0, 0.0)));
    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), None);
    let msgs = mensagens(&c.s);
    assert!(msgs.contains("ele não cabe mais na parede."), "{msgs}");
}

/// E: um móvel de outro ambiente, do outro lado da parede de baixo, com a frente em y = -75 (virada
/// para a parede). A parede anda `@0,-300`: o móvel fica e recebe o aviso, porque o vizinho de
/// outro cômodo também conta (passo 3 sem o filtro de ambiente).
#[test]
fn movel_de_outro_ambiente_do_outro_lado_da_parede_fica_e_avisa() {
    let mut c = cena_com(Some(Extra::OutroAmbiente), PontoDePartida::Balcao);
    // A parede extra do outro ambiente (y = 7) cobre a de baixo quase toda: tira-a, para o clique em
    // y = 0 pegar só a de baixo (com as duas, o clique escolhe uma das duas por ordem de Id).
    let extra = c.extras[0];
    c.s.aplicar_no_projeto(|pr| {
        pr.transacao("tira a parede extra do outro ambiente", |tx| {
            tx.remover(extra).map(|_| ())
        })
    })
    .expect("tira a parede extra");
    let outra =
        c.s.projeto()
            .ambientes()
            .iter()
            .find(|(_, a)| a.nome == "Outra")
            .map(|(id, _)| id)
            .expect("o outro ambiente da cena");
    let base = c.balcao;
    let antes_base = translacao(&c.s, base);
    // A caixa do balcão vai de y = 75 (costas) a y = 635 (frente): a frente da cópia cai em y = -75.
    let ((_, _), (_, frente_y)) = caixa_do_movel(&c.s, base);
    let dy = -75.0 - frente_y;
    let vizinho = copia(
        &mut c.s,
        PontoDePartida::Balcao,
        outra,
        base,
        [antes_base[0], antes_base[1] + dy, antes_base[2]],
        None,
    );
    let antes = translacao(&c.s, vizinho);
    so_a_parede(&mut c.s, 1000.0, 0.0);
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);

    assert_eq!(cantos(&c.s, c.sul), ((0.0, -300.0), (4000.0, -300.0)));
    assert_eq!(translacao(&c.s, vizinho), antes);
    let msgs = mensagens(&c.s);
    assert!(
        msgs.contains("encostava na parede movida e ficou onde estava: confira."),
        "{msgs}"
    );
}

/// D: trocar o lado de referência da parede de baixo (Centro -> Esquerdo) pela função pública da
/// sessão (`editar_parede`) anda o eixo dela 75 mm na normal, mas o balcão encostado não anda e segue
/// com o mesmo vínculo (a face física fica onde está).
#[test]
fn trocar_o_lado_de_referencia_da_parede_de_baixo_nao_mexe_no_balcao() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    let mut w =
        c.s.propriedades_da_parede(c.sul)
            .expect("a parede de baixo");
    w.lado_referencia = modelo::LadoReferencia::Esquerdo;
    c.s.editar_parede(c.sul, w)
        .expect("troca o lado de referência");

    let (ini, _) = cantos(&c.s, c.sul);
    assert!(perto(ini.1.abs(), 75.0), "o eixo anda 75 mm: {ini:?}");
    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
}

/// Os textos do quadro da planta, como a tela os mostra (rótulos e números das cotas).
fn textos_da_planta(s: &mut Sessao) -> Vec<String> {
    let q = s.planta_com(|p, m| p.quadro(m));
    q.desenho
        .primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            cad2d::exibicao::FormaPrimitiva::Texto(t) => Some(t.texto.clone()),
            _ => None,
        })
        .collect()
}

/// Algum texto do quadro é o número `valor` (mm), com até 1 mm de folga.
fn medida_perto(textos: &[String], valor: f64) -> bool {
    textos
        .iter()
        .any(|t| t.parse::<f64>().is_ok_and(|n| (n - valor).abs() <= 1.0))
}

/// H (D2): cota linear `DLI` do canto da frente do balcão, que não encosta em nada, ao canto da
/// parede de baixo. O valor que a cota mostra antes é o número do quadro; com o balcão andando
/// `@500,0` (a frente se aproxima do canto da parede em 500 mm), o valor muda para esse menos 500.
#[test]
fn cota_linear_no_canto_da_frente_do_balcao_muda_500_quando_o_balcao_anda_500() {
    let mut c = cena();
    // A cena desliga as capturas; a de ponta volta para o clique pegar o canto.
    c.s.planta_com(|p, m| {
        if !p.modo_ligado(editor::planta::ModoAlternavel::Captura) {
            p.tecla(m, TeclaDeComando::F3);
        }
    });
    // A caixa do balcão é ((xmin, xmax), (ymin, ymax)); a frente fica em y máximo.
    let ((_, x1), (_, y1)) = caixa_do_movel(&c.s, c.balcao);
    let fim = cantos(&c.s, c.sul).1;

    linhas(&mut c.s, &["DLI"]);
    clicar(&mut c.s, x1, y1);
    clicar(&mut c.s, fim.0, fim.1);
    clicar(&mut c.s, 2000.0, 900.0);
    c.s.selecionar_objeto_a_definir(modelo::IdQualquer::de(c.balcao))
        .expect("seleciona o balcão");
    let antes = textos_da_planta(&mut c.s);
    let valor = antes
        .iter()
        .find_map(|t| t.parse::<f64>().ok())
        .unwrap_or_else(|| panic!("a cota devia mostrar um número: {antes:?}"));

    linhas(&mut c.s, &["M", "0,0", "@500,0"]);
    let depois = textos_da_planta(&mut c.s);
    assert!(
        medida_perto(&depois, valor - 500.0),
        "a cota devia passar de {valor:.0} para {:.0}: {depois:?}",
        valor - 500.0
    );
}

/// Balcão no canto da origem (cena padrão), paredes da esquerda e da direita selecionadas, `M`,
/// `0,0`, `@-300,0`: as duas andam o mesmo vetor, então a de baixo é levada inteira, mas o vetor é
/// paralelo a ela (perpendicular zero). O balcão cabe e fica parado com o vínculo; como encosta na
/// parede da esquerda, que andou, ele recebe o aviso de que encostava na parede movida.
#[test]
fn parede_da_esquerda_e_da_direita_com_300_para_fora_deixa_o_balcao_do_canto_parado_e_avisa() {
    let mut c = cena();
    let antes = translacao(&c.s, c.balcao);
    esquerda_e_direita(&mut c);
    linhas(&mut c.s, &["M", "0,0", "@-300,0"]);

    assert_eq!(translacao(&c.s, c.balcao), antes);
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
    let msgs = mensagens(&c.s);
    assert!(
        msgs.contains("encostava na parede movida e ficou onde estava: confira."),
        "{msgs}"
    );
}
