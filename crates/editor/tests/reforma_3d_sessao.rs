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
    assert!(!sessao.pode_desfazer(), "não entra no desfazer por si");
}

/// MEN-2: alternar o que será demolido troca os ids da cena, então as caches que leem a cena (as caixas
/// P99 da planta) têm de ser refeitas. Antes, `alternar_mostrar_a_demolir` só zerava a cena, e a cache
/// seguia com a geração antiga.
#[test]
fn alternar_o_que_sera_demolido_refaz_as_caixas_da_planta() {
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

    let mut sessao = Sessao::com_projeto(projeto);
    sessao.planta_com(|_, _| ());
    let antes = sessao.caixas_p99_calculos();
    sessao.alternar_mostrar_a_demolir();
    sessao.planta_com(|_, _| ());
    assert_eq!(
        sessao.caixas_p99_calculos(),
        antes + 1,
        "alternar deve refazer as caixas P99 da planta"
    );
}

/// MEN-3: o lugar de inserir móvel e de importar sai da obra inteira, com o que será demolido dentro.
/// A parede a demolir é a mais à direita do exemplo, então sem ela a caixa da obra encolhe: o mesmo
/// comando não pode dar outra posição só pelo item "Mostrar o que será demolido".
#[test]
fn lugar_de_posicionar_nao_depende_do_item_mostrar_a_demolir() {
    let mut projeto = editor::exemplo::projeto_de_exemplo_com_obra();
    let mais_a_direita = projeto
        .paredes()
        .iter()
        .max_by(|a, b| a.1.fim.x.total_cmp(&b.1.fim.x))
        .map(|(id, _)| id)
        .expect("o exemplo tem parede");
    projeto
        .transacao("Marcar a parede para demolir", |tx| {
            tx.alterar(mais_a_direita, |p| p.fase = Fase::Demolir)
        })
        .expect("marcar a parede");

    let mut sessao = Sessao::com_projeto(projeto);
    let desligado = sessao.cena_para_posicionar().caixa();
    sessao.alternar_mostrar_a_demolir();
    let ligado = sessao.cena_para_posicionar().caixa();
    assert_eq!(
        desligado.max, ligado.max,
        "a obra para posicionar não pode mudar com o item do menu"
    );
    assert_eq!(desligado.min, ligado.min);
}

/// MEN-C: sem nada a demolir, inserir e importar não remontam a cena: o lugar de posicionar é a própria
/// cena da obra, já montada (a cache). Antes, cada inserção montava a cena inteira de novo, mesmo sem o
/// que demolir (481 ms contra 17 ms com a cena pronta, num projeto de 804 paredes).
#[test]
fn sem_nada_a_demolir_o_lugar_de_posicionar_reaproveita_a_cena_da_obra() {
    let projeto = editor::exemplo::projeto_de_exemplo_com_obra();
    let mut sessao = Sessao::com_projeto(projeto);
    assert!(!sessao.tem_a_demolir(), "o exemplo não tem o que demolir");
    let da_obra = sessao.cena_da_obra();
    let para_posicionar = sessao.cena_para_posicionar();
    assert!(
        std::sync::Arc::ptr_eq(&da_obra, &para_posicionar),
        "sem nada a demolir, a cena para posicionar é a da obra, sem remontar"
    );
}
