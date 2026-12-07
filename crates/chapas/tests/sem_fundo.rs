//! `Fundo::SemFundo` (decisão F4): a caixa fica aberta atrás. O motor não gera a chapa de fundo
//! nem o rasgo de fundo nas outras peças, o vão interno vai até a traseira e a caixa continua
//! válida (nenhuma pendência, nenhum achado de erro nas verificações).

mod comum;

use chapas::pontos_de_partida::{
    aereo, aereo_basculante, balcao, balcao_de_pia, balcao_misto, gaveteiro, nicho, torre,
};
use chapas::verificacao::{Achado, Nivel};
use chapas::{IdsSequenciais, recalcular_movel, verificar};
use comum::*;
use modelo::{Fundo, Papel, Receita, Usinagem};

fn sem_fundo(mut r: Receita) -> Receita {
    r.padrao.fundo = Fundo::SemFundo;
    r
}

fn texto(achados: &[Achado]) -> String {
    achados
        .iter()
        .map(|a| format!("{} {:?}: {}\n", a.codigo, a.nivel, a.mensagem))
        .collect()
}

#[test]
fn sem_fundo_nao_gera_fundo_nem_rasgo_e_a_caixa_continua_valida() {
    let (m, f) = (materiais_partida(), ferragens_partida());
    let receitas = [
        ("balcão", balcao(&m, &f)),
        ("aéreo", aereo(&m, &f)),
        ("torre", torre(&m, &f)),
        ("gaveteiro", gaveteiro(&m, &f, id(CORREDICA))),
        ("balcão misto", balcao_misto(&m, &f, id(CORREDICA))),
        ("aéreo basculante", aereo_basculante(&m, &f)),
        ("nicho", nicho(&m, &f)),
        ("balcão de pia", balcao_de_pia(&m, &f)),
    ];
    for (nome, receita) in receitas {
        let receita = sem_fundo(receita);
        let g = gerar_simples(&receita, &[]);
        assert!(g.pendencias.is_empty(), "{nome}: {:?}", g.pendencias);
        assert!(
            g.chapas.iter().all(|c| c.chapa.papel != Papel::Fundo),
            "{nome}: gerou fundo"
        );
        for c in &g.chapas {
            assert!(
                !c.chapa
                    .usinagens
                    .iter()
                    .any(|u| matches!(u, Usinagem::Rasgo { .. })),
                "{nome}: rasgo de fundo em {:?}",
                c.chapa.papel
            );
        }

        let mut p = projeto_com(Some(receita));
        let (res, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
            .expect("recalcular");
        assert!(res.pendencias.is_empty(), "{nome}: {:?}", res.pendencias);
        let erros: Vec<Achado> = verificar(&p)
            .into_iter()
            .filter(|a| a.nivel == Nivel::Erro)
            .collect();
        assert!(erros.is_empty(), "{nome}:\n{}", texto(&erros));
    }
}

/// Sem fundo, as laterais e a base têm a mesma profundidade da caixa e o vão interno chega à
/// traseira: a prateleira ganha o recuo do padrão a partir da frente e fica mais funda do que
/// com o fundo.
#[test]
fn sem_fundo_a_prateleira_chega_ate_a_traseira() {
    let (m, f) = (materiais_partida(), ferragens_partida());
    let com = gerar_simples(&balcao(&m, &f), &[]);
    let sem = gerar_simples(&sem_fundo(balcao(&m, &f)), &[]);
    let fundo_dela = |g: &chapas::Geracao| {
        let c = chapa(g, Papel::PrateleiraRegulavel, 0);
        c.comprimento.min(c.largura)
    };
    assert!(fundo_dela(&sem) > fundo_dela(&com));
    // As laterais não mudam.
    let lateral = |g: &chapas::Geracao| {
        let c = chapa(g, Papel::LateralEsquerda, 0);
        (c.comprimento, c.largura)
    };
    assert_eq!(lateral(&sem), lateral(&com));
}

/// O balcão de pia nasce sem fundo e sem rasgo: oito peças (as nove que ele tinha, menos o
/// fundo), e a travessa traseira sem rasgo.
#[test]
fn balcao_de_pia_nasce_sem_fundo() {
    let (m, f) = (materiais_partida(), ferragens_partida());
    let r = balcao_de_pia(&m, &f);
    assert_eq!(r.padrao.fundo, Fundo::SemFundo);
    // Os outros pontos de partida continuam com o padrão de fábrica (fundo em rasgo).
    assert!(matches!(balcao(&m, &f).padrao.fundo, Fundo::Rasgo { .. }));
    let g = gerar_simples(&r, &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert_eq!(g.chapas.len(), 8);
    assert!(g.chapas.iter().all(|c| c.chapa.papel != Papel::Fundo));
    assert!(
        !chapa(&g, Papel::TravessaTraseira, 0)
            .usinagens
            .iter()
            .any(|u| matches!(u, Usinagem::Rasgo { .. }))
    );
}
