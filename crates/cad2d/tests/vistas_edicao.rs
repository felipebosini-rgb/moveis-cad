//! A frontal de edição do móvel: a tabela de peças que o clique usa.

mod comum_vistas;

use cad2d::vistas::{CodigoDeAviso, ParametrosVista, gerar_frontal_de_edicao};
use comum_vistas::*;
use modelo::{Papel, Projeto};

fn projeto_com_movel() -> (Projeto, modelo::Id<modelo::Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_em(
        &mut p,
        amb,
        "Armário",
        5000.0,
        700.0,
        (1000.0, 500.0, 800.0),
    );
    (p, m)
}

#[test]
fn a_frontal_de_edicao_e_deterministica() {
    let (p, m) = projeto_com_movel();
    let par = ParametrosVista::default();
    let a = gerar_frontal_de_edicao(&p, m, &par, false);
    let b = gerar_frontal_de_edicao(&p, m, &par, false);
    assert_eq!(a, b);
}

#[test]
fn a_tabela_tem_uma_peca_por_chapa_com_a_da_frente_primeiro() {
    let (p, m) = projeto_com_movel();
    let f = gerar_frontal_de_edicao(&p, m, &ParametrosVista::default(), false);
    assert!(f.vista.avisos.is_empty(), "{:?}", f.vista.avisos);
    assert_eq!(f.pecas.len(), p.chapas_do_movel(m).count());
    assert_eq!(f.pecas.len(), 5);
    // A porta está em y de -18 a 0: a mais à frente.
    let primeira = &f.pecas[0];
    assert_eq!(p.obter(primeira.chapa).unwrap().papel, Papel::Porta);
    assert!(primeira.frente);
    assert_eq!(primeira.profundidade, -18.0);
    assert_eq!(primeira.min, (0.0, 0.0));
    assert_eq!(primeira.max, (1000.0, 800.0));
    assert_eq!(f.pecas.iter().filter(|x| x.frente).count(), 1);
    // As profundidades saem em ordem não decrescente.
    assert!(
        f.pecas
            .windows(2)
            .all(|w| w[0].profundidade <= w[1].profundidade)
    );
    // Cada peça aponta para um contorno que existe no documento.
    for x in &f.pecas {
        assert!(f.vista.documento.modelo.iter().any(|e| e.id == x.entidade));
    }
    // Ids únicos.
    let mut ids: Vec<_> = f.pecas.iter().map(|x| x.entidade).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 5);
}

#[test]
fn ocultar_frentes_tira_a_porta_do_desenho_e_da_tabela() {
    let (p, m) = projeto_com_movel();
    let par = ParametrosVista::default();
    let com = gerar_frontal_de_edicao(&p, m, &par, false);
    let sem = gerar_frontal_de_edicao(&p, m, &par, true);
    assert_eq!(sem.pecas.len(), 4);
    assert!(sem.pecas.iter().all(|x| !x.frente));
    assert_eq!(
        com.vista.documento.modelo.len() - sem.vista.documento.modelo.len(),
        1
    );
    // A origem do desenho não pula: as peças que ficam têm o mesmo retângulo.
    for x in &sem.pecas {
        let igual = com.pecas.iter().find(|y| y.chapa == x.chapa).unwrap();
        assert_eq!(x, igual);
    }
}

#[test]
fn movel_inexistente_ou_sem_chapas_da_vista_vazia_com_aviso() {
    let (mut p, _) = projeto_com_movel();
    let par = ParametrosVista::default();
    let f = gerar_frontal_de_edicao(&p, modelo::Id::novo(), &par, false);
    assert!(f.pecas.is_empty());
    assert!(f.vista.documento.modelo.is_empty());
    assert_eq!(f.vista.avisos[0].codigo, CodigoDeAviso::ObjetoInexistente);
    let amb = ambiente(&mut p, "B", None);
    let vazio = movel_em(&mut p, amb, "Vazio", 0.0, 0.0, (1.0, 1.0, 1.0));
    for c in p.chapas_do_movel(vazio).map(|(i, _)| i).collect::<Vec<_>>() {
        p.transacao("tirar", |tx| tx.remover(c).map(|_| ()))
            .unwrap();
    }
    let f = gerar_frontal_de_edicao(&p, vazio, &par, false);
    assert!(f.pecas.is_empty());
    assert_eq!(f.vista.avisos[0].codigo, CodigoDeAviso::MovelSemChapas);
}

#[test]
fn a_origem_diz_onde_o_desenho_comeca_no_sistema_do_movel() {
    let (mut p, m) = projeto_com_movel();
    let par = ParametrosVista::default();
    let f = gerar_frontal_de_edicao(&p, m, &par, false);
    assert_eq!(f.origem, (0.0, 0.0));
    // Desloca todas as chapas 250 mm em X e 40 mm em Z no sistema do móvel: o desenho continua
    // começando em (0, 0), e a origem diz o quanto o sistema do móvel andou.
    let chapas: Vec<_> = p.chapas_do_movel(m).map(|(i, _)| i).collect();
    p.transacao("deslocar", |tx| {
        for c in &chapas {
            tx.alterar(*c, |ch: &mut modelo::Chapa| {
                ch.posicao.translacao[0] += 250.0;
                ch.posicao.translacao[2] += 40.0;
            })?;
        }
        Ok(())
    })
    .unwrap();
    let g = gerar_frontal_de_edicao(&p, m, &par, false);
    assert_eq!(g.origem, (250.0, 40.0));
    assert_eq!(g.pecas[0].min, (0.0, 0.0));
    // Ocultar as frentes não muda a origem (o desenho não pula).
    assert_eq!(gerar_frontal_de_edicao(&p, m, &par, true).origem, g.origem);
    // Vista vazia: origem zero.
    let vazia = gerar_frontal_de_edicao(&p, modelo::Id::novo(), &par, false);
    assert_eq!(vazia.origem, (0.0, 0.0));
}

#[test]
fn as_folhas_de_correr_sao_frentes_a_de_tras_so_contorno_e_somem_ao_ocultar_as_frentes() {
    // Decisão do PR E: as folhas se sobrepõem de verdade na elevação e cada uma é só contorno
    // fino (como as demais frentes); a de frente é a primeira da tabela do clique.
    let (mut p, m) = projeto_com_movel();
    let mat = material(&mut p);
    for (indice, y) in [(0, -40.0), (1, -62.0)] {
        // Folhas de 600 mm de largura deitadas como a porta (comprimento em X, largura em Z).
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PortaCorrer,
                600.0,
                780.0,
                rot(
                    [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
                    [200.0 * f64::from(indice), y + 18.0, 10.0],
                ),
            ),
        );
    }
    let par = ParametrosVista::default();
    let com = gerar_frontal_de_edicao(&p, m, &par, false);
    let sem = gerar_frontal_de_edicao(&p, m, &par, true);
    let folhas: Vec<_> = com
        .pecas
        .iter()
        .filter(|x| p.obter(x.chapa).unwrap().papel == Papel::PortaCorrer)
        .collect();
    assert_eq!(folhas.len(), 2);
    assert!(folhas.iter().all(|x| x.frente));
    // A folha mais à frente (y menor) vem antes na tabela do clique.
    assert!(folhas[0].profundidade < folhas[1].profundidade);
    // Ocultar as frentes tira as duas folhas (e a porta) do desenho e da tabela.
    assert!(sem.pecas.iter().all(|x| !x.frente));
    assert_eq!(sem.pecas.len(), com.pecas.len() - 3);
}
