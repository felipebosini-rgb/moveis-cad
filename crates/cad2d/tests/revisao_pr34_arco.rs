//! Revisão do PR 34 (I5): arco refeito por três pontos que inverte o sentido.
//!
//! A alça da ponta e a do meio do arco o refazem por três pontos; quando os pontos ficam no sentido
//! horário o arco troca início e fim. A ligação `DIMASSOC` guarda o osnap (1 = fim, 13 = início):
//! sem ajuste, a cota ligada à ponta que **não** andou passava a seguir a outra ponta. Agora as
//! ligações da entidade trocam 1 e 13 (e o parâmetro, o ângulo da ponta) no mesmo passo e no mesmo
//! desfazer, e a cota continua na mesma ponta física.
//!
//! `[CONFERIR]` no AutoCAD: o original (Pascal) tem o mesmo comportamento sem a troca e nenhum
//! arquivo de referência mede este caso; o AutoCAD pode refazer o arco de outro jeito (ver o
//! rastreio).

mod comum;

use cad2d::cotas::nova_cota_linear;
use cad2d::documento::{
    Arco, Cota, Documento2D, Entidade2D, Forma2D, Id, LigacaoCota, Linha, Vetor3D,
};
use cad2d::edicao::{TipoAlca, ligacao_do_ponto, ponto_da_ligacao};
use comum::edicao::{Cena, cota_do, entidade, mover, pt};

fn v3(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

struct Cenario {
    d: Documento2D,
    arco: Id<Entidade2D>,
    /// Cota ligada ao FIM do arco (0, 10) e à ponta (-40, 10) de uma linha.
    cota_do_fim: Id<Entidade2D>,
    /// Cota ligada ao INÍCIO do arco (10, 0) e à ponta (40, 0) de uma linha.
    cota_do_inicio: Id<Entidade2D>,
}

/// Arco de 0 a 90 graus (raio 10, centro na origem): início (10, 0) e fim (0, 10). Uma cota liga o
/// fim do arco a uma linha da esquerda; outra liga o início a uma linha da direita.
fn cenario() -> Cenario {
    let mut d = Documento2D::novo();
    d.tem_associacao = true;
    let arco = Entidade2D::nova(Forma2D::Arco(Arco {
        centro: v3(0.0, 0.0),
        raio: 10.0,
        angulo_inicio: 0.0,
        angulo_fim: 90.0,
    }));
    let id_arco = arco.id;
    d.modelo.push(arco);
    let esquerda = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(-50.0, 10.0),
        fim: v3(-40.0, 10.0),
    }));
    let direita = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(40.0, 0.0),
        fim: v3(50.0, 0.0),
    }));
    let (id_esquerda, id_direita) = (esquerda.id, direita.id);
    d.modelo.push(esquerda);
    d.modelo.push(direita);
    let c_fim = nova_cota_linear(
        &mut d,
        (-40.0, 10.0),
        (0.0, 10.0),
        (-20.0, 30.0),
        0.0,
        "Standard",
    )
    .expect("cota do fim")
    .id;
    let c_inicio = nova_cota_linear(
        &mut d,
        (10.0, 0.0),
        (40.0, 0.0),
        (25.0, -20.0),
        0.0,
        "Standard",
    )
    .expect("cota do início")
    .id;
    let lig = |d: &Documento2D, id: Id<Entidade2D>, i: usize| {
        ligacao_do_ponto(entidade(d, id), i).expect("ligação")
    };
    let (l_fim, l_inicio) = (lig(&d, id_arco, 2), lig(&d, id_arco, 1));
    assert_eq!((l_fim.osnap, l_inicio.osnap), (1, 13));
    let (l_esq, l_dir) = (lig(&d, id_esquerda, 1), lig(&d, id_direita, 0));
    for (cota, ligacoes) in [(c_fim, [l_esq, l_fim]), (c_inicio, [l_inicio, l_dir])] {
        let Forma2D::Cota(c) = &mut d
            .modelo
            .iter_mut()
            .find(|e| e.id == cota)
            .expect("cota")
            .forma
        else {
            unreachable!()
        };
        c.ligacoes[0] = ligacoes[0];
        c.ligacoes[1] = ligacoes[1];
    }
    Cenario {
        d,
        arco: id_arco,
        cota_do_fim: c_fim,
        cota_do_inicio: c_inicio,
    }
}

fn ligacao_ao_arco(c: &Cota, arco: Id<Entidade2D>) -> LigacaoCota {
    *c.ligacoes
        .iter()
        .find(|l| l.entidade == Some(arco))
        .expect("a cota está ligada ao arco")
}

/// I5 (a sonda `s1a`): arrastar o INÍCIO do arco para o outro lado da corda inverte o sentido; a
/// cota ligada ao FIM (que não andou) continua em (0, 10), agora como início do arco (osnap 13).
#[test]
fn cota_ligada_a_ponta_que_nao_andou_fica_nela_quando_o_arco_inverte() {
    let Cenario {
        mut d,
        arco,
        cota_do_fim,
        ..
    } = cenario();
    let antes = cota_do(&d, cota_do_fim).ponto14;
    assert!(perto(antes.x, 0.0) && perto(antes.y, 10.0));
    let r = mover(&mut d, arco, TipoAlca::Ponta, 0, pt(0.0, 20.0));
    assert!(r.mudou, "{}", r.mensagem());
    // O arco de fato inverteu: o novo início é a ponta que não andou, (0, 10).
    let Forma2D::Arco(a) = &entidade(&d, arco).forma else {
        panic!("é arco")
    };
    let inicio = cad2d::edicao::geometria::ponto_do_arco(a, a.angulo_inicio);
    assert!(perto(inicio.x, 0.0) && perto(inicio.y, 10.0), "{inicio:?}");
    // A origem 14 da cota (ligada à ponta que não andou) continua em (0, 10).
    let c = cota_do(&d, cota_do_fim);
    assert!(
        perto(c.ponto14.x, 0.0) && perto(c.ponto14.y, 10.0),
        "a origem 14 saiu de (0,10) para ({}, {})",
        c.ponto14.x,
        c.ponto14.y
    );
    // A ligação agora é ao início (13) e o parâmetro é o ângulo dele.
    let l = ligacao_ao_arco(c, arco);
    assert_eq!(l.osnap, 13);
    assert!(
        perto(l.parametro, a.angulo_inicio.to_radians()),
        "{}",
        l.parametro
    );
    // E a ligação aponta, pela geometria atual, para onde está a origem.
    let p = ponto_da_ligacao(entidade(&d, arco), &l).expect("ponto da ligação");
    assert!(perto(p.x, c.ponto14.x) && perto(p.y, c.ponto14.y));
}

/// I5: a cota ligada à ponta ARRASTADA (o início, osnap 13) vai com ela para (0, 20), e a ligação
/// passa a ser ao fim (osnap 1): as duas cotas acompanham a mesma ponta física de antes.
#[test]
fn cota_ligada_a_ponta_arrastada_acompanha_ela_quando_o_arco_inverte() {
    let Cenario {
        mut d,
        arco,
        cota_do_fim,
        cota_do_inicio,
    } = cenario();
    let r = mover(&mut d, arco, TipoAlca::Ponta, 0, pt(0.0, 20.0));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.cotas_refeitas, 2, "{}", r.mensagem());
    let c = cota_do(&d, cota_do_inicio);
    assert!(
        perto(c.ponto13.x, 0.0) && perto(c.ponto13.y, 20.0),
        "a origem 13 devia ir com a ponta arrastada: ({}, {})",
        c.ponto13.x,
        c.ponto13.y
    );
    assert_eq!(ligacao_ao_arco(c, arco).osnap, 1);
    // A outra continua onde estava.
    let c = cota_do(&d, cota_do_fim);
    assert!(perto(c.ponto14.x, 0.0) && perto(c.ponto14.y, 10.0));
}

/// I5: a alça do MEIO do arco levada para o outro lado da corda também inverte o sentido (as duas
/// pontas ficam onde estavam, e as duas ligações trocam de osnap).
#[test]
fn alca_do_meio_que_inverte_o_arco_troca_as_ligacoes_e_nao_move_as_cotas() {
    let Cenario {
        mut d,
        arco,
        cota_do_fim,
        cota_do_inicio,
    } = cenario();
    // O meio do arco é (7,07; 7,07); o ponto (2, 2) fica do outro lado da corda (10,0)-(0,10).
    let r = mover(&mut d, arco, TipoAlca::MeioArco, 0, pt(2.0, 2.0));
    assert!(r.mudou, "{}", r.mensagem());
    let fim = cota_do(&d, cota_do_fim);
    let inicio = cota_do(&d, cota_do_inicio);
    assert!(perto(fim.ponto14.x, 0.0) && perto(fim.ponto14.y, 10.0));
    assert!(perto(inicio.ponto13.x, 10.0) && perto(inicio.ponto13.y, 0.0));
    assert_eq!(ligacao_ao_arco(fim, arco).osnap, 13, "o fim virou o início");
    assert_eq!(
        ligacao_ao_arco(inicio, arco).osnap,
        1,
        "o início virou o fim"
    );
}

/// Sem inversão nada muda nas ligações (osnap e parâmetro): a troca só vale quando o arco inverte.
#[test]
fn arco_que_nao_inverte_mantem_as_ligacoes() {
    let Cenario {
        mut d,
        arco,
        cota_do_fim,
        cota_do_inicio,
    } = cenario();
    let antes_fim = ligacao_ao_arco(cota_do(&d, cota_do_fim), arco);
    let antes_inicio = ligacao_ao_arco(cota_do(&d, cota_do_inicio), arco);
    // O início de (10, 0) para (10, 3): continua no sentido anti-horário.
    let r = mover(&mut d, arco, TipoAlca::Ponta, 0, pt(10.0, 3.0));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(ligacao_ao_arco(cota_do(&d, cota_do_fim), arco), antes_fim);
    assert_eq!(
        ligacao_ao_arco(cota_do(&d, cota_do_inicio), arco),
        antes_inicio
    );
}

/// I5: a troca das ligações e o movimento das cotas são o MESMO passo: um desfazer devolve o
/// documento idêntico (`==`), com as ligações de antes; refazer devolve o depois.
#[test]
fn desfazer_devolve_o_arco_as_cotas_e_as_ligacoes() {
    let Cenario { d, arco, .. } = cenario();
    let original = d.clone();
    let mut cena = Cena::nova(d);
    let r = cena.editar("Mover ponta do arco", |d| {
        mover(d, arco, TipoAlca::Ponta, 0, pt(0.0, 20.0))
    });
    assert!(r.mudou, "{}", r.mensagem());
    let depois = cena.doc().clone();
    assert_ne!(depois, original);
    assert!(cena.desfazer());
    assert!(!cena.historico.pode_desfazer(), "um passo só");
    assert_eq!(cena.doc(), &original);
    assert!(cena.refazer());
    assert_eq!(cena.doc(), &depois);
}
