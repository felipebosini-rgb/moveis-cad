//! Cotas, janelas e chamadas ligadas às entidades que um comando divide ou tira do documento
//! (revisão do PR 38, I4 e I5).
//!
//! **A regra** (documentada em `comandos::base::religar`):
//! - A ligação de uma cota segue a **ponta que ela mede**, não o `Id`. Se a entidade se divide
//!   (aparar no meio, quebrar), a ponta passa para a parte que ainda tem o ponto; se o ponto foi
//!   cortado fora, a ligação é **solta, com aviso**. A cota nunca passa a medir até o ponto de
//!   corte.
//! - Entidade que sai (unir, explodir, deslocar apagando a origem): a ponta é religada à entidade
//!   nova que tem o mesmo ponto; senão, solta, com aviso. Nunca fica ligação para um `Id` que não
//!   existe (a auditoria não aponta nada).

mod comum;

use cad2d::auditoria::auditar;
use cad2d::comandos::cortar::{Arestas, aparar};
use cad2d::comandos::desenho::{PontoDaCota, cota_alinhada};
use cad2d::comandos::quebrar::quebrar_em_ponto;
use cad2d::documento::{Documento2D, Entidade2D, Id};
use comum::comandos::*;

fn cotar(d: &mut Documento2D, id: Id<Entidade2D>, a: (f64, f64), b: (f64, f64)) -> Id<Entidade2D> {
    let ctx = ctx();
    let r = cota_alinhada(
        d,
        PontoDaCota {
            ponto: p(a.0, a.1),
            entidade: Some(id),
            objeto: None,
        },
        PontoDaCota {
            ponto: p(b.0, b.1),
            entidade: Some(id),
            objeto: None,
        },
        p((a.0 + b.0) / 2.0, a.1 - 20.0),
        "Standard",
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    r.ids_afetados[0]
}

/// As ligações (ponta 0 e 1) da cota.
fn ligacoes(d: &Documento2D, cota: Id<Entidade2D>) -> [Option<Id<Entidade2D>>; 2] {
    let c = cota_do(d, cota);
    [c.ligacoes[0].entidade, c.ligacoes[1].entidade]
}

/// A cota mede `largura` ao longo de X.
fn largura(d: &Documento2D, cota: Id<Entidade2D>) -> f64 {
    let c = cota_do(d, cota);
    (c.ponto14.x - c.ponto13.x).abs()
}

fn auditoria_limpa(d: &Documento2D) {
    let r = auditar(d);
    assert_eq!(r.erros, 0, "a auditoria aponta: {:#?}", r.lista);
}

fn existe(d: &Documento2D, id: Id<Entidade2D>) -> bool {
    d.listas()
        .flat_map(<[Entidade2D]>::iter)
        .any(|e| e.id == id)
}

// ---------------------------------------------------------------------------------------
// I4: dividir não faz a cota pular para o ponto de corte
// ---------------------------------------------------------------------------------------

#[test]
fn aparar_no_meio_a_cota_continua_medindo_a_linha_toda() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    faz_linha(&mut d, 40.0, -10.0, 40.0, 10.0);
    faz_linha(&mut d, 60.0, -10.0, 60.0, 10.0);
    let cota = cotar(&mut d, a, (0.0, 0.0), (100.0, 0.0));
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(a, p(50.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    assert!(
        (largura(&d, cota) - 100.0).abs() < 1e-6,
        "a cota passou a medir {}",
        largura(&d, cota)
    );
    // A ponta de lá foi religada à parte nova (a que termina em (100,0)); a de cá fica na original.
    let [l0, l1] = ligacoes(&d, cota);
    assert_eq!(l0, Some(a));
    let nova = l1.expect("a ponta de lá continua ligada");
    assert_ne!(nova, a);
    assert!(existe(&d, nova));
    let (_, fim) = pontas(&d, nova);
    assert!(ponto_perto(fim, (100.0, 0.0)), "{fim:?}");
    auditoria_limpa(&d);
    assert!(r.mensagem().contains("ligad"), "{}", r.mensagem());
}

#[test]
fn quebrar_em_ponto_a_cota_continua_medindo_e_cada_ponta_fica_na_sua_parte() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let cota = cotar(&mut d, a, (0.0, 0.0), (100.0, 0.0));
    let ctx = ctx();
    let r = quebrar_em_ponto(&mut d, a, p(40.0, 0.0), &ctx);
    assert!(r.mudou, "{:?}", r.recusa);
    assert!(
        (largura(&d, cota) - 100.0).abs() < 1e-6,
        "{}",
        largura(&d, cota)
    );
    let [l0, l1] = ligacoes(&d, cota);
    assert_eq!(l0, Some(a));
    let b = l1.expect("ligada");
    assert_ne!(b, a);
    let (ini, fim) = pontas(&d, b);
    assert!(ponto_perto(ini, (40.0, 0.0)) && ponto_perto(fim, (100.0, 0.0)));
    auditoria_limpa(&d);
}

#[test]
fn aparar_no_meio_solta_a_ligacao_da_ponta_que_foi_cortada_fora() {
    // Polilinha (0,0) (40,0) (60,0) (100,0); a cota mede do vértice 1 (40,0) ao 3 (100,0). Aparar
    // o miolo [30, 70] tira o vértice 1: a ponta dele se solta (a cota fica no lugar, com aviso).
    let mut d = Documento2D::novo();
    let pl = faz_poli(
        &mut d,
        &[
            (0.0, 0.0, 0.0),
            (40.0, 0.0, 0.0),
            (60.0, 0.0, 0.0),
            (100.0, 0.0, 0.0),
        ],
        false,
    );
    faz_linha(&mut d, 30.0, -10.0, 30.0, 10.0);
    faz_linha(&mut d, 70.0, -10.0, 70.0, 10.0);
    let cota = cotar(&mut d, pl, (40.0, 0.0), (100.0, 0.0));
    assert!(ligacoes(&d, cota).iter().all(Option::is_some));
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(pl, p(50.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    let c = cota_do(&d, cota);
    assert!(
        (largura(&d, cota) - 60.0).abs() < 1e-6,
        "a cota não deve mudar de medida"
    );
    assert_eq!(
        c.ligacoes[0].entidade, None,
        "a ponta cortada fora se solta"
    );
    assert!(
        c.ligacoes[1].entidade.is_some(),
        "a outra ponta continua ligada"
    );
    assert!(
        r.avisos.iter().any(|a| a.contains("soltas")),
        "o usuário precisa saber: {:?}",
        r.avisos
    );
    auditoria_limpa(&d);
}
