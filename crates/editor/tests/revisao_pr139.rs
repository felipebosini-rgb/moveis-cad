//! Correções da revisão do PR 139 (editar parede e abertura na planta): R1 a R13. Cada teste
//! observa o comportamento pela API pública da sessão (a mesma que a planta e o 3D usam).

use cad2d::vistas::Escopo;
use editor::Sessao;
use editor::mouse::Modificadores;
use editor::planta::{QueMostrar, TeclaDeComando};
use editor::selecao::Item;
use modelo::{
    Abertura, Ambiente, Fase, Id, LadoReferencia, Nivel, Parede, Ponto2D, PontoPlanta, Projeto,
    SentidoAbertura, TipoAbertura,
};

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

fn q(x: f64, y: f64) -> Ponto2D {
    Ponto2D { x, y }
}

fn parede(amb: Id<Ambiente>, a: PontoPlanta, b: PontoPlanta) -> Parede {
    Parede {
        ambiente: amb,
        nivel: None,
        inicio: a,
        fim: b,
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: LadoReferencia::Centro,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

fn janela(p: Id<Parede>, posicao: f64) -> Abertura {
    Abertura {
        parede: p,
        tipo: TipoAbertura::Janela,
        posicao,
        largura: 900.0,
        altura: 1100.0,
        peitoril: 900.0,
        sentido: None::<SentidoAbertura>,
        detalhe: None,
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

struct Sala {
    s: Sessao,
    baixo: Id<Parede>,
    direita: Id<Parede>,
    esquerda: Id<Parede>,
    janela: Id<Abertura>,
}

/// Sala 6 x 3 m (paredes de baixo, direita, de cima, esquerda, ligadas pelas pontas) com uma janela
/// de 900 mm na parede de baixo (x de 2000 a 2900). `extra` insere o que o teste precisa a mais.
fn sala_com(extra: impl FnOnce(&mut modelo::Tx<'_>, Id<Ambiente>, Id<Parede>, Id<Parede>)) -> Sala {
    let mut projeto = Projeto::novo("Teste");
    let ((nivel, baixo, direita, esquerda, jan), _) = projeto
        .transacao("sala", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 0,
            });
            let baixo = tx.inserir(parede(amb, pt(0.0, 0.0), pt(6000.0, 0.0)));
            let direita = tx.inserir(parede(amb, pt(6000.0, 0.0), pt(6000.0, 3000.0)));
            tx.inserir(parede(amb, pt(6000.0, 3000.0), pt(0.0, 3000.0)));
            let esquerda = tx.inserir(parede(amb, pt(0.0, 3000.0), pt(0.0, 0.0)));
            let jan = tx.inserir(janela(baixo, 2000.0));
            extra(tx, amb, baixo, direita);
            Ok((nivel, baixo, direita, esquerda, jan))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
    Sala {
        s,
        baixo,
        direita,
        esquerda,
        janela: jan,
    }
}

fn sala() -> Sala {
    sala_com(|_, _, _, _| {})
}

/// Os cantos (início e fim) de uma parede do projeto.
fn cantos(s: &Sessao, id: Id<Parede>) -> ((f64, f64), (f64, f64)) {
    let w = s.projeto().paredes().obter(id).expect("parede");
    ((w.inicio.x, w.inicio.y), (w.fim.x, w.fim.y))
}

/// Uma operação de mover pela linha de comando: `M`, a base e o destino.
fn mover(s: &mut Sessao, base: &str, destino: &str) {
    s.planta_com(|p, m| p.linha_enter(m, "M"));
    s.planta_com(|p, m| p.linha_enter(m, base));
    s.planta_com(|p, m| p.linha_enter(m, destino));
}

fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, q(x, y), Modificadores::NENHUM));
}

fn ultimas(s: &Sessao) -> Vec<String> {
    s.planta()
        .linha_de_comando()
        .ultimas(4)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

// ---------------------------------------------------------------- R1: apagar

/// R1: a parede e a janela dela na mesma seleção apagam juntas, num passo só. A janela de seleção
/// que cobre a parede pega a janela também, e o clique na parede seguido do clique na janela soma
/// as duas. Antes, a cascata da parede levava a janela e o passo seguinte, que apagava a janela de
/// novo, era recusado: nada se apagava.
#[test]
fn r1_apagar_parede_com_a_propria_janela_selecionada() {
    let Sala {
        mut s,
        baixo,
        janela: jan,
        ..
    } = sala();
    s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            q(-200.0, -200.0),
            q(6200.0, 200.0),
            Modificadores::NENHUM,
        )
    });
    assert!(s.selecao().contem(Item::Parede(baixo)));
    assert!(
        s.selecao().contem(Item::Abertura(jan)),
        "a janela de seleção cobre a janela também"
    );
    let antes = s.historico().passos_desfazer();
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Delete));
    assert!(
        !s.projeto().paredes().contem(baixo),
        "a parede devia sumir: {:?}",
        ultimas(&s)
    );
    assert!(!s.projeto().aberturas().contem(jan));
    assert_eq!(s.historico().passos_desfazer(), antes + 1, "um passo só");

    // Dois cliques: a parede e a janela entram na seleção da sessão.
    let Sala {
        mut s,
        baixo,
        janela: jan,
        ..
    } = sala();
    clicar(&mut s, 1000.0, 75.0);
    clicar(&mut s, 2450.0, 0.0);
    assert!(s.selecao().contem(Item::Parede(baixo)) && s.selecao().contem(Item::Abertura(jan)));
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Delete));
    assert!(
        !s.projeto().paredes().contem(baixo),
        "parede e janela selecionadas: a parede devia sumir ({:?})",
        ultimas(&s)
    );
    assert!(!s.projeto().aberturas().contem(jan));
}

// ---------------------------------------------------------------- R2: comprimento mínimo

/// R2: mover a parede de baixo 3000 mm para cima junta as pontas das laterais (ligadas) e as deixaria
/// com comprimento zero. A operação é recusada com a mensagem, e nada muda.
#[test]
fn r2_mover_que_deixaria_parede_ligada_com_comprimento_zero_e_recusado() {
    let Sala {
        mut s,
        baixo,
        direita,
        esquerda,
        ..
    } = sala();
    let (antes_b, antes_d, antes_e) =
        (cantos(&s, baixo), cantos(&s, direita), cantos(&s, esquerda));
    let passos = s.historico().passos_desfazer();
    clicar(&mut s, 1000.0, 75.0);
    mover(&mut s, "0,0", "@0,3000");
    assert!(
        ultimas(&s)
            .iter()
            .any(|l| l.contains("precisa ter pelo menos")),
        "a recusa devia dizer o mínimo: {:?}",
        ultimas(&s)
    );
    assert_eq!(cantos(&s, baixo), antes_b, "a parede movida não muda");
    assert_eq!(cantos(&s, direita), antes_d, "a lateral não muda");
    assert_eq!(cantos(&s, esquerda), antes_e, "a lateral não muda");
    assert_eq!(
        s.historico().passos_desfazer(),
        passos,
        "sem passo de desfazer"
    );
}

/// R2 (esticar): esticar a ponta de baixo até (6000, 3000) junta a ponta da parede da direita, que
/// ficaria com comprimento zero. Recusado com a mensagem; nada muda.
#[test]
fn r2_esticar_que_deixaria_parede_ligada_com_comprimento_zero_e_recusado() {
    let Sala {
        mut s,
        baixo,
        direita,
        ..
    } = sala();
    let (antes_b, antes_d) = (cantos(&s, baixo), cantos(&s, direita));
    s.planta_com(|p, m| p.linha_enter(m, "S"));
    s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            q(5700.0, -200.0),
            q(5500.0, 200.0),
            Modificadores::NENHUM,
        )
    });
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
    s.planta_com(|p, m| p.linha_enter(m, "6000,0"));
    s.planta_com(|p, m| p.linha_enter(m, "@0,3000"));
    assert!(
        ultimas(&s)
            .iter()
            .any(|l| l.contains("precisa ter pelo menos")),
        "{:?}",
        ultimas(&s)
    );
    assert_eq!(cantos(&s, baixo), antes_b);
    assert_eq!(cantos(&s, direita), antes_d);
}

// ---------------------------------------------------------------- R3: parede em T

/// R3: uma parede que encosta no MEIO da parede movida (um T, não um canto) acompanha o movimento na
/// perpendicular. Mover a parede de baixo 500 mm para fora leva a divisória junto, sem vão; para
/// dentro, a divisória também acompanha (não atravessa a parede).
#[test]
fn r3_parede_em_t_acompanha_o_movimento_na_perpendicular() {
    let mut divisoria = None;
    let mut sala = sala_com(|tx, amb, _, _| {
        divisoria = Some(tx.inserir(parede(amb, pt(4000.0, 0.0), pt(4000.0, 3000.0))));
    });
    let divisoria = divisoria.expect("divisória");
    let s = &mut sala.s;
    clicar(s, 1000.0, 75.0);
    assert!(s.selecao().contem(Item::Parede(sala.baixo)));
    mover(s, "0,0", "@0,-500");
    assert_eq!(cantos(s, sala.baixo), ((0.0, -500.0), (6000.0, -500.0)));
    assert_eq!(
        cantos(s, divisoria),
        ((4000.0, -500.0), (4000.0, 3000.0)),
        "a divisória em T acompanha a parede movida"
    );
    // Para dentro: a divisória sobe junto (a ponta acompanha a parede, não a atravessa).
    clicar(s, 1000.0, -575.0);
    mover(s, "0,-500", "@0,1000");
    assert_eq!(cantos(s, sala.baixo), ((0.0, 500.0), (6000.0, 500.0)));
    assert_eq!(cantos(s, divisoria).0, (4000.0, 500.0));
}
