//! PR 8 (M4 da revisão): clicar numa porta ou numa janela mostra o nome do tipo e as medidas, não
//! "1 objetos selecionados".

use editor::bandejas::{TipoSelecao, resumo_da_selecao};
use editor::{Item, Selecao};
use modelo::{
    Abertura, Ambiente, Fase, Id, LadoReferencia, Parede, PontoPlanta, Projeto, TipoAbertura,
};

/// Uma parede de 4000 mm, de 150 mm de espessura, com uma abertura do `tipo` dada.
fn projeto_com(
    tipo: TipoAbertura,
    largura: f64,
    altura: f64,
    peitoril: f64,
) -> (Projeto, Id<Abertura>) {
    let mut p = Projeto::novo("Resumo da esquadria");
    let (id, _) = p
        .transacao("Parede com vão", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let parede = tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(4000.0, 0.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            Ok(tx.inserir(Abertura {
                parede,
                tipo,
                posicao: 500.0,
                largura,
                altura,
                peitoril,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("parede com vão");
    (p, id)
}

#[test]
fn clicar_na_porta_mostra_porta_e_as_medidas() {
    let (p, id) = projeto_com(TipoAbertura::Porta, 800.0, 2100.0, 0.0);
    let mut s = Selecao::default();
    s.selecionar_so(Item::Abertura(id));
    let r = resumo_da_selecao(&p, &s);
    assert_eq!(
        r.titulo, "Porta",
        "o título diz o tipo, não '1 objetos selecionados'"
    );
    assert_eq!(r.selo, "Porta");
    assert_eq!(r.tipo, TipoSelecao::Varios);
    assert_eq!(r.dimensoes, Some([800.0, 150.0, 2100.0]));
}

#[test]
fn clicar_na_janela_mostra_janela_e_as_medidas() {
    let (p, id) = projeto_com(TipoAbertura::Janela, 1200.0, 1200.0, 1000.0);
    let mut s = Selecao::default();
    s.selecionar_so(Item::Abertura(id));
    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.titulo, "Janela");
    assert_eq!(r.selo, "Janela");
    assert_eq!(r.dimensoes, Some([1200.0, 150.0, 1200.0]));
}
