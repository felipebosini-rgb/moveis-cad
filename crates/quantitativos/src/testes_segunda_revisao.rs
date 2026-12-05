//! Testes das correções da segunda revisão (N1, N2, m1, m2, m4, m5).
#![allow(clippy::unwrap_used)]

use modelo::{Fase, LadoReferencia, Parede};

use crate::calculo::{Quantitativos, calcular};
use crate::testes_comuns::*;

fn altura_da_parede(s: &mut Sala, indice: usize, altura: f64) {
    let id = s.paredes[indice];
    s.projeto
        .transacao("altura", |tx| {
            tx.alterar(id, |p: &mut Parede| p.altura = altura)
        })
        .unwrap();
}

fn codigos(q: &Quantitativos) -> Vec<&'static str> {
    q.avisos.iter().map(|a| a.codigo).collect()
}

// ---- N1 -------------------------------------------------------------------------------------

#[test]
fn mureta_cobre_o_trecho_so_com_a_propria_altura() {
    let mut s = sala_simples(Contorno::NoEixo);
    altura_da_parede(&mut s, 2, 1100.0);
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    // Três paredes de 2,70 (4 + 3 + 3 m) e a mureta de 1,10 sobre os 4 m do norte.
    let esperado = 10.0 * l.altura_parede_m + 4.0 * 1.1;
    assert_aprox(l.parede_bruta_m2, esperado);
    // O rodapé continua contando o trecho da mureta: 14 m menos a porta (0,80).
    assert_aprox(l.rodape_m, 13.2);
    assert!(!codigos(&q).contains(&"QT007"), "{:?}", q.avisos);
}

#[test]
fn parede_mais_alta_que_o_acabamento_e_limitada_a_ele() {
    let mut s = sala_simples(Contorno::NoEixo);
    altura_da_parede(&mut s, 0, 9000.0);
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    assert_aprox(l.parede_bruta_m2, 14.0 * l.altura_parede_m);
}

#[test]
fn parede_de_altura_zero_nao_cobre_o_contorno() {
    let mut s = sala_simples(Contorno::NoEixo);
    altura_da_parede(&mut s, 2, 0.0);
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    assert_aprox(l.parede_bruta_m2, 10.0 * l.altura_parede_m);
    // O QT006 diz que a parede foi ignorada, e o contorno do norte fica sem parede (QT007).
    let c = codigos(&q);
    assert!(c.contains(&"QT006"), "{c:?}");
    assert!(c.contains(&"QT007"), "{c:?}");
}

#[test]
fn onde_duas_paredes_cobrem_o_mesmo_trecho_vale_a_maior_altura() {
    let mut s = sala_simples(Contorno::NoEixo);
    // Mureta de 1,10 sobre o norte, mais uma parede de 2,70 coincidente em metade dele.
    altura_da_parede(&mut s, 2, 1100.0);
    s.inserir(parede(
        s.ambiente,
        (3000.0, 3000.0),
        (1000.0, 3000.0),
        150.0,
        2700.0,
        LadoReferencia::Centro,
        Fase::Existente,
    ));
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    // Norte: 2 m de mureta (1,10) e 2 m de parede cheia; as outras 3 paredes têm 10 m.
    let h = l.altura_parede_m;
    assert_aprox(l.parede_bruta_m2, 10.0 * h + 2.0 * 1.1 + 2.0 * h);
    assert_aprox(l.rodape_m, 13.2);
}
