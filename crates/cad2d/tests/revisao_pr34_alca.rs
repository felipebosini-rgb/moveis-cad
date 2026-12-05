//! Revisão do PR 34 (observação 2): `mover_alca_de` confere a alça contra as alças da entidade
//! como ela está agora. Uma alça velha (lida antes de outra edição) ou montada à mão é recusada,
//! em vez de mover a entidade pela diferença errada.

mod comum;

use cad2d::GanchosCotas;
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Id, Linha, Vetor3D};
use cad2d::edicao::{Alca, AlcaDeEntidade, Recusa, TipoAlca, alcas_da_selecao, mover_alca_de};
use comum::edicao::{pt, so};

fn linha(d: &mut Documento2D, x0: f64, x1: f64) -> Id<Entidade2D> {
    let e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x0, 0.0, 0.0),
        fim: Vetor3D::novo(x1, 0.0, 0.0),
    }));
    let id = e.id;
    d.modelo.push(e);
    id
}

fn alca_de(d: &Documento2D, id: Id<Entidade2D>, tipo: TipoAlca, indice: usize) -> AlcaDeEntidade {
    *alcas_da_selecao(d, &so(id))
        .iter()
        .find(|a| a.alca.tipo == tipo && a.alca.indice == indice)
        .expect("a alça")
}

#[test]
fn alca_velha_e_recusada_e_a_atual_vale() {
    let mut d = Documento2D::novo();
    let l = linha(&mut d, 0.0, 10.0);
    let velha = alca_de(&d, l, TipoAlca::Mover, 0);
    // Outra edição leva a linha adiante: a alça de mover (o meio, em x = 5) fica velha.
    let nova = alca_de(&d, l, TipoAlca::Ponta, 1);
    let r = mover_alca_de(&mut d, &nova, pt(20.0, 0.0), &GanchosCotas::default());
    assert!(r.mudou, "{}", r.mensagem());
    let antes = d.clone();
    let r = mover_alca_de(&mut d, &velha, pt(100.0, 0.0), &GanchosCotas::default());
    assert!(!r.mudou);
    assert_eq!(r.recusa, Some(Recusa::AlcaDesatualizada), "{r:?}");
    assert_eq!(d, antes, "nada mudou");
    // A alça lida de novo vale.
    let atual = alca_de(&d, l, TipoAlca::Mover, 0);
    let r = mover_alca_de(&mut d, &atual, pt(100.0, 0.0), &GanchosCotas::default());
    assert!(r.mudou, "{}", r.mensagem());
}

#[test]
fn alca_montada_a_mao_e_recusada() {
    let mut d = Documento2D::novo();
    let l = linha(&mut d, 0.0, 10.0);
    let antes = d.clone();
    // Ponta de índice 2 numa linha (valeria como o fim), e um ponto que não é o da alça.
    for alca in [
        Alca {
            tipo: TipoAlca::Ponta,
            ponto: pt(10.0, 0.0),
            indice: 2,
        },
        Alca {
            tipo: TipoAlca::Ponta,
            ponto: pt(9.0, 0.0),
            indice: 1,
        },
        Alca {
            tipo: TipoAlca::Vertice,
            ponto: pt(10.0, 0.0),
            indice: 0,
        },
    ] {
        let a = AlcaDeEntidade { entidade: l, alca };
        let r = mover_alca_de(&mut d, &a, pt(50.0, 0.0), &GanchosCotas::default());
        assert!(!r.mudou, "{alca:?}");
        assert_eq!(r.recusa, Some(Recusa::AlcaDesatualizada), "{alca:?}");
    }
    assert_eq!(d, antes);
}
