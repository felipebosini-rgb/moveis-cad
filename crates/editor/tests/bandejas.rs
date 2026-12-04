//! O que as bandejas da direita mostram: móvel selecionado, chapas geradas, estrutura.

use editor::bandejas::{
    TipoLinha, TipoSelecao, chapas_do_selecionado, estrutura, resumo_da_selecao,
};
use editor::exemplo::projeto_de_exemplo;
use editor::{Item, Selecao};
use modelo::{Id, Movel};

fn movel_chamado(projeto: &modelo::Projeto, nome: &str) -> Id<Movel> {
    projeto
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == nome)
        .map(|(id, _)| id)
        .expect("móvel do exemplo")
}

#[test]
fn sem_selecao_o_resumo_e_vazio_e_nao_ha_chapas() {
    let p = projeto_de_exemplo();
    let s = Selecao::default();
    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.tipo, TipoSelecao::Nada);
    assert_eq!(r.titulo, "Nada selecionado");
    assert!(r.dimensoes.is_none() && r.materiais.is_empty());
    assert!(chapas_do_selecionado(&p, &s).is_empty());
}

#[test]
fn movel_selecionado_mostra_nome_selo_medidas_materiais_e_chapas() {
    let p = projeto_de_exemplo();
    let balcao = movel_chamado(&p, "Balcão");
    let mut s = Selecao::default();
    s.selecionar_so(Item::Movel(balcao));

    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.tipo, TipoSelecao::Movel);
    assert_eq!(r.titulo, "Balcão");
    assert_eq!(r.selo, "Paramétrico");
    assert_eq!(r.ajustes_manuais, 0);
    let [l, prof, alt] = r.dimensoes.expect("medidas do móvel");
    assert!(
        l > 300.0 && prof > 300.0 && alt > 300.0,
        "{l} x {prof} x {alt}"
    );
    // Materiais: o MDF branco (a maior parte das chapas) vem primeiro, com a espessura.
    assert!(!r.materiais.is_empty());
    assert!(r.materiais[0].nome.contains("MDF"));
    assert!(r.materiais[0].espessura.ends_with(" mm"));

    let chapas = chapas_do_selecionado(&p, &s);
    let total: usize = chapas.iter().map(|c| c.quantidade).sum();
    assert_eq!(total, p.chapas_do_movel(balcao).count());
    assert!(
        chapas
            .iter()
            .all(|c| c.comprimento_mm > 0.0 && c.largura_mm > 0.0)
    );
    // Chapas iguais (mesmo nome e corte) são somadas numa linha só.
    assert!(chapas.len() <= total);
}

#[test]
fn chapa_selecionada_mostra_a_chapa_e_a_tabela_do_movel_dela() {
    let p = projeto_de_exemplo();
    let balcao = movel_chamado(&p, "Balcão");
    let (id_chapa, chapa) = p.chapas_do_movel(balcao).next().unwrap();
    let mut s = Selecao::default();
    s.selecionar_so(Item::Chapa(id_chapa));
    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.tipo, TipoSelecao::Chapa);
    assert_eq!(r.titulo, chapa.nome_exibido());
    assert_eq!(r.selo, "Chapa");
    assert_eq!(r.materiais.len(), 1);
    let total: usize = chapas_do_selecionado(&p, &s)
        .iter()
        .map(|c| c.quantidade)
        .sum();
    assert_eq!(total, p.chapas_do_movel(balcao).count());
}

#[test]
fn varios_objetos_e_moveis_de_donos_diferentes() {
    let p = projeto_de_exemplo();
    let (a, b) = (movel_chamado(&p, "Balcão"), movel_chamado(&p, "Aéreo"));
    let mut s = Selecao::default();
    s.selecionar_so(Item::Movel(a));
    s.combinar([Item::Movel(b)], editor::ModoSelecao::Somar);
    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.tipo, TipoSelecao::Varios);
    assert_eq!(r.titulo, "2 objetos selecionados");
    assert!(chapas_do_selecionado(&p, &s).is_empty());
}

#[test]
fn estrutura_lista_ambiente_e_moveis_em_ordem_e_marca_o_selecionado() {
    let p = projeto_de_exemplo();
    let balcao = movel_chamado(&p, "Balcão");
    let mut s = Selecao::default();
    s.selecionar_so(Item::Movel(balcao));
    let e = estrutura(&p, &s);
    let textos: Vec<(&str, u8)> = e.iter().map(|l| (l.texto.as_str(), l.nivel)).collect();
    assert_eq!(
        textos,
        vec![("Cozinha", 0), ("Móveis", 1), ("Aéreo", 2), ("Balcão", 2)]
    );
    assert_eq!(e[1].detalhe, "2");
    let marcados: Vec<&str> = e
        .iter()
        .filter(|l| l.selecionado)
        .map(|l| l.texto.as_str())
        .collect();
    assert_eq!(marcados, vec!["Balcão"]);
    assert_eq!(e[0].tipo, TipoLinha::Ambiente);
    assert_eq!(e[1].tipo, TipoLinha::Grupo);
    assert_eq!(e[3].tipo, TipoLinha::Movel);
}

#[test]
fn projeto_vazio_nao_tem_estrutura() {
    let p = modelo::Projeto::novo("vazio");
    assert!(estrutura(&p, &Selecao::default()).is_empty());
}
