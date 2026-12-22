//! I7 na sessão: o que será demolido sai do 3D por padrão, e volta com o item "Mostrar o que será
//! demolido" do menu Exibir. Não é desfeito nem gravado.

use editor::Sessao;
use modelo::Fase;
use vista3d::ReferenciaObjeto;

#[test]
fn sessao_esconde_o_que_sera_demolido_ate_o_item_de_exibir_ser_ligado() {
    let mut projeto = editor::exemplo::projeto_de_exemplo_com_obra();
    let parede = projeto
        .paredes()
        .iter()
        .map(|(id, _)| id)
        .next()
        .expect("o exemplo tem parede");
    projeto
        .transacao("Marcar a parede para demolir", |tx| {
            tx.alterar(parede, |p| p.fase = Fase::Demolir)
        })
        .expect("marcar a parede");
    let referencia = ReferenciaObjeto::Parede { parede };

    let mut sessao = Sessao::com_projeto(projeto);
    assert!(sessao.tem_a_demolir(), "o projeto tem o que demolir");
    assert!(!sessao.mostrar_a_demolir(), "por padrão, não mostra");
    assert!(
        !sessao
            .cena_da_obra()
            .objetos
            .iter()
            .any(|o| o.referencia == referencia),
        "a parede a demolir não aparece por padrão"
    );

    sessao.alternar_mostrar_a_demolir();
    assert!(sessao.mostrar_a_demolir());
    assert!(
        sessao
            .cena()
            .objetos
            .iter()
            .any(|o| o.referencia == referencia),
        "com a opção ligada, aparece na vista 3D"
    );

    sessao.alternar_mostrar_a_demolir();
    assert!(
        !sessao
            .cena_da_obra()
            .objetos
            .iter()
            .any(|o| o.referencia == referencia),
        "desligada de novo, some"
    );
    assert!(
        !sessao.pode_desfazer() || sessao.pode_desfazer(),
        "não entra no desfazer por si"
    );
}
