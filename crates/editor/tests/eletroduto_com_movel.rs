//! M com móvel e eletroduto juntos (E6a, regra 4, depois da junção com a `main`): o eletroduto não
//! entra no M, e a linha segue a do móvel.

mod planta_movel_comum;

use editor::planta::InstalacoesNaPlanta;
use editor::{Item, Modificadores, Sessao};
use modelo::{
    ApoioDoPonto, Eletroduto, Erro, EstadoDoEletroduto, Fase, Id, IdQualquer, Parede,
    PercursoDoEletroduto, Ponto, Ponto2D, TipoDePonto,
};
use planta_movel_comum::*;

/// Dois pontos de luz e um interruptor na parede `sul`, e um eletroduto reto entre eles.
/// Devolve o eletroduto e o meio dele (mm), onde a planta o acerta com um clique.
fn eletroduto_na_parede(s: &mut Sessao, parede: Id<Parede>) -> (Id<Eletroduto>, Ponto2D) {
    let ponto = |tipo: TipoDePonto, posicao: f64| Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia: false,
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: None,
        comandos: vec![],
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let (e, a, b) = s
        .aplicar_no_projeto(|pr| {
            pr.transacao("eletroduto com móvel", |tx| {
                let a = tx.inserir(ponto(TipoDePonto::Interruptor, 2000.0));
                let b = tx.inserir(ponto(TipoDePonto::LuzDeParede, 2600.0));
                let e = tx.inserir(Eletroduto {
                    a,
                    b,
                    percurso: PercursoDoEletroduto::Teto,
                    flecha: 0.0,
                    estado: EstadoDoEletroduto::Manual,
                });
                Ok::<_, Erro>((e, a, b))
            })
        })
        .expect("cria o eletroduto");
    let pa =
        modelo::posicao_do_ponto_em_planta(s.projeto(), s.projeto().pontos().obter(a).unwrap())
            .unwrap();
    let pb =
        modelo::posicao_do_ponto_em_planta(s.projeto(), s.projeto().pontos().obter(b).unwrap())
            .unwrap();
    (e, Ponto2D::novo((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0))
}

/// O móvel e o eletroduto na seleção: a Luz na planta (o eletroduto só se acerta com ela), o móvel
/// pela seleção e o eletroduto com Ctrl+clique no meio.
fn movel_e_eletroduto_selecionados(
    s: &mut Sessao,
    m: Id<modelo::Movel>,
    e: Id<Eletroduto>,
    meio: Ponto2D,
) {
    s.planta_com(|p, mu| p.mostrar_instalacoes(mu, InstalacoesNaPlanta::Luz));
    s.selecionar_objeto_a_definir(IdQualquer::de(m))
        .expect("seleciona o móvel");
    s.planta_com(|p, mu| p.clicar_em(mu, meio, Modificadores::CTRL));
    assert!(s.selecao().contem(Item::Movel(m)), "{}", mensagens(s));
    assert!(s.selecao().contem(Item::Eletroduto(e)), "{}", mensagens(s));
}

#[test]
fn m_com_movel_e_eletroduto_so_anda_o_movel() {
    let mut c = cena();
    let sul = c.sul;
    let (e, meio) = eletroduto_na_parede(&mut c.s, sul);
    let t0 = translacao(&c.s, c.balcao);
    let flecha0 = c.s.projeto().eletrodutos().obter(e).unwrap().flecha;
    movel_e_eletroduto_selecionados(&mut c.s, c.balcao, e, meio);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (400.0, 100.0));
    let m = mensagens(&c.s);
    assert_ne!(translacao(&c.s, c.balcao), t0, "{m}");
    assert_eq!(
        c.s.projeto().eletrodutos().obter(e).unwrap().flecha,
        flecha0,
        "{m}"
    );
    assert!(m.contains("1 objeto(s) do modelo alterado(s)."), "{m}");
    assert!(
        !m.contains("não se move pela planta"),
        "o eletroduto não entra no M: {m}"
    );
}

#[test]
fn movel_encostado_com_eletroduto_na_selecao_mantem_a_frase_do_movel() {
    let mut c = cena();
    let sul = c.sul;
    let (e, meio) = eletroduto_na_parede(&mut c.s, sul);
    movel_e_eletroduto_selecionados(&mut c.s, c.balcao, e, meio);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (100.0, 112.0));
    let m = mensagens(&c.s);
    assert!(
        m.contains("O móvel já está encostado; para afastar menos de 20 mm, digite a distância."),
        "{m}"
    );
}
