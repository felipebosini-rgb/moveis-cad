//! O cache das vistas: a chave (vista, versão, definição, limites), o teto de entradas e que a
//! vista de outra versão não vale.

mod comum_prancha;
mod comum_vistas;

use std::sync::Arc;

use cad2d::exibicao::OpcoesExibicao;
use cad2d::prancha::*;
use cad2d::vistas::LimitesDaVista;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    DefinicaoDeVista, EscalaDaVista, EscopoDaVista, LadoReferencia, Projeto, TipoDaVista,
};

fn projeto() -> (Projeto, modelo::Id<DefinicaoDeVista>) {
    let mut p = Projeto::novo("c");
    let amb = ambiente(&mut p, "A", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let v = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    (p, v)
}

#[test]
fn mesma_versao_devolve_o_mesmo_objeto_e_versao_nova_gera_de_novo() {
    let (p, v) = projeto();
    let mut c = CacheDeVistas::novo();
    let l = LimitesDaVista::default();
    let o = OpcoesExibicao::default();
    let a = c.obter(&p, v, 1, l, &o);
    let b = c.obter(&p, v, 1, l, &o);
    assert!(Arc::ptr_eq(&a, &b), "o mesmo documento, sem gerar");
    assert_eq!((c.geradas(), c.acertos()), (1, 1));
    assert!(c.vale(&p, v, 1));
    assert!(!c.vale(&p, v, 2));
    let d = c.obter(&p, v, 2, l, &o);
    assert!(!Arc::ptr_eq(&a, &d));
    assert_eq!(c.geradas(), 2);
    // O mesmo conteúdo (o modelo não mudou): geração determinística.
    assert_eq!(a.gerada, d.gerada);
}

#[test]
fn mudar_a_definicao_invalida_mesmo_sem_subir_a_versao() {
    let (mut p, v) = projeto();
    let mut c = CacheDeVistas::novo();
    let l = LimitesDaVista::default();
    let o = OpcoesExibicao::default();
    let a = c.obter(&p, v, 1, l, &o);
    p.transacao("escala", |tx| {
        tx.alterar(v, |x: &mut DefinicaoDeVista| {
            x.escala = EscalaDaVista::nova(100).unwrap();
        })
    })
    .unwrap();
    assert!(!c.vale(&p, v, 1));
    let b = c.obter(&p, v, 1, l, &o);
    assert!(!Arc::ptr_eq(&a, &b));
    assert_eq!(b.definicao.as_ref().unwrap().escala.denominador(), 100);
    // Outros limites também invalidam.
    let menor = LimitesDaVista {
        max_paredes: 1,
        ..l
    };
    c.obter(&p, v, 1, menor, &o);
    assert_eq!(c.geradas(), 3);
}

#[test]
fn o_cache_tem_teto_e_sai_a_menos_usada() {
    let (mut p, v1) = projeto();
    let outras: Vec<_> = (0..4)
        .map(|i| {
            vista_nova(
                &mut p,
                &format!("V{i}"),
                50,
                TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                },
            )
        })
        .collect();
    let mut c = CacheDeVistas::com_capacidade(3);
    assert_eq!(c.max_entradas(), 3);
    let l = LimitesDaVista::default();
    let o = OpcoesExibicao::default();
    c.obter(&p, v1, 1, l, &o);
    c.obter(&p, outras[0], 1, l, &o);
    c.obter(&p, outras[1], 1, l, &o);
    c.obter(&p, v1, 1, l, &o); // v1 foi usada de novo: a menos usada agora é outras[0]
    c.obter(&p, outras[2], 1, l, &o);
    assert_eq!(c.len(), 3);
    assert!(c.vale(&p, v1, 1));
    assert!(!c.vale(&p, outras[0], 1));
    assert!(c.vale(&p, outras[1], 1) && c.vale(&p, outras[2], 1));
    c.esquecer(v1);
    assert!(!c.vale(&p, v1, 1));
    c.limpar();
    assert!(c.is_empty());
    // Capacidade zero vale um.
    assert_eq!(CacheDeVistas::com_capacidade(0).max_entradas(), 1);
}

#[test]
fn vista_que_nao_existe_e_indisponivel_e_nao_entra_em_panico() {
    let (p, _) = projeto();
    let mut c = CacheDeVistas::novo();
    let fantasma = modelo::Id::<DefinicaoDeVista>::novo();
    let r = c.obter(
        &p,
        fantasma,
        1,
        LimitesDaVista::default(),
        &OpcoesExibicao::default(),
    );
    assert!(matches!(r.estado, EstadoDaVista::Indisponivel(_)));
    assert!(r.gerada.modelo.is_empty() && r.livre.is_none());
}
