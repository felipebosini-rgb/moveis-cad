//! Nome sugerido ao inserir a vista de fachada no editor (contrato A7): o lado oposto ao olhar.
//! A elevação de cômodo continua sendo o olhar.

use editor::prancha::operacoes;
use modelo::{DirecaoCardeal, Id, Parede, Projeto, TipoDaVista};

#[test]
fn nome_sugerido_da_fachada_e_o_lado_oposto_ao_olhar() {
    let projeto = Projeto::novo("Nome sugerido");
    let fachada = |olhar: DirecaoCardeal| {
        operacoes::nome_padrao_da_vista(
            &projeto,
            &TipoDaVista::Fachada {
                olhando_para: olhar,
            },
        )
    };
    assert_eq!(fachada(DirecaoCardeal::Sul), "Fachada Norte");
    assert_eq!(fachada(DirecaoCardeal::Norte), "Fachada Sul");
    assert_eq!(fachada(DirecaoCardeal::Oeste), "Fachada Leste");
    assert_eq!(fachada(DirecaoCardeal::Leste), "Fachada Oeste");
}

#[test]
fn elevacao_de_comodo_continua_sendo_o_olhar() {
    let projeto = Projeto::novo("Elevação sugerida");
    let elevacao = |olhar: DirecaoCardeal| {
        operacoes::nome_padrao_da_vista(
            &projeto,
            &TipoDaVista::Elevacao {
                parede: Id::<Parede>::novo(),
                olhando_para: olhar,
            },
        )
    };
    assert_eq!(elevacao(DirecaoCardeal::Norte), "Elevação Norte");
    assert_eq!(elevacao(DirecaoCardeal::Sul), "Elevação Sul");
    assert_eq!(elevacao(DirecaoCardeal::Leste), "Elevação Leste");
    assert_eq!(elevacao(DirecaoCardeal::Oeste), "Elevação Oeste");
}
