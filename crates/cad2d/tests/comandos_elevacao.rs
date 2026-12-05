//! Elevação (Z) nos comandos de edição (revisão do PR 38, I3): aparar, quebrar, alongar, unir,
//! deslocar, concordar, chanfrar e explodir levam o Z (ou a elevação da polilinha) da entidade de
//! origem até o resultado; antes todo resultado vinha com Z = 0.

mod comum;

use cad2d::comandos::concordar::{chanfrar, concordar};
use cad2d::comandos::cortar::{Arestas, aparar, estender};
use cad2d::comandos::deslocar::{Distancia, OpcoesDeDeslocar, deslocar};
use cad2d::comandos::explodir::explodir;
use cad2d::comandos::quebrar::{ModoDeAlongar, alongar, quebrar, quebrar_em_ponto};
use cad2d::comandos::unir::unir;
use cad2d::documento::{Arco, Documento2D, Entidade2D, Forma2D, Id, Linha, Polilinha, Vetor3D};
use comum::comandos::*;

fn linha_z(
    d: &mut Documento2D,
    x0: f64,
    y0: f64,
    z0: f64,
    x1: f64,
    y1: f64,
    z1: f64,
) -> Id<Entidade2D> {
    let e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x0, y0, z0),
        fim: Vetor3D::novo(x1, y1, z1),
    }));
    let id = e.id;
    d.modelo.push(e);
    id
}

fn arco_z(d: &mut Documento2D, x: f64, y: f64, z: f64, r: f64, a0: f64, a1: f64) -> Id<Entidade2D> {
    let e = Entidade2D::nova(Forma2D::Arco(Arco {
        centro: Vetor3D::novo(x, y, z),
        raio: r,
        angulo_inicio: a0,
        angulo_fim: a1,
    }));
    let id = e.id;
    d.modelo.push(e);
    id
}

fn poli_elev(d: &mut Documento2D, v: &[(f64, f64, f64)], elevacao: f64) -> Id<Entidade2D> {
    let mut pl = Polilinha {
        elevacao,
        ..Polilinha::default()
    };
    for &(x, y, b) in v {
        pl.acrescentar(x, y, b);
    }
    let e = Entidade2D::nova(Forma2D::Polilinha(pl));
    let id = e.id;
    d.modelo.push(e);
    id
}

/// Todos os Z de uma forma (linha: os dois extremos; arco e círculo: o centro; polilinha: a
/// elevação).
fn zs(f: &Forma2D) -> Vec<f64> {
    match f {
        Forma2D::Linha(l) => vec![l.inicio.z, l.fim.z],
        Forma2D::Arco(a) => vec![a.centro.z],
        Forma2D::Circulo(c) => vec![c.centro.z],
        Forma2D::Polilinha(pl) => vec![pl.elevacao],
        o => panic!("{o:?}"),
    }
}

fn todos_em(d: &Documento2D, z: f64, so_estes: &[Id<Entidade2D>]) {
    let mut vistos = 0;
    for e in &d.modelo {
        if !so_estes.is_empty() && !so_estes.contains(&e.id) {
            continue;
        }
        for v in zs(&e.forma) {
            assert_eq!(
                v,
                z,
                "{} com Z {v} (esperado {z}): {:?}",
                e.nome_dxf(),
                e.forma
            );
        }
        vistos += 1;
    }
    assert!(vistos > 0);
}

#[test]
fn aparar_e_estender_linha_arco_e_polilinha_mantem_o_z() {
    let ctx = ctx();
    // Linha cortada no meio (duas partes) e estendida.
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 25.0, 100.0, 0.0, 25.0);
    let v1 = linha_z(&mut d, 40.0, -10.0, 25.0, 40.0, 10.0, 25.0);
    let v2 = linha_z(&mut d, 60.0, -10.0, 25.0, 60.0, 10.0, 25.0);
    assert!(
        aparar(
            &mut d,
            Arestas::Todas,
            &[(a, p(50.0, 0.0))],
            false,
            false,
            &ctx
        )
        .mudou
    );
    assert_eq!(d.modelo.len(), 4);
    todos_em(&d, 25.0, &[]);
    let _ = (v1, v2);
    // Estender.
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 9.0, 10.0, 0.0, 9.0);
    linha_z(&mut d, 30.0, -5.0, 9.0, 30.0, 5.0, 9.0);
    assert!(
        estender(
            &mut d,
            Arestas::Todas,
            &[(a, p(9.0, 0.0))],
            false,
            false,
            &ctx
        )
        .mudou
    );
    todos_em(&d, 9.0, &[]);
    // Arco aparado por uma reta.
    let mut d = Documento2D::novo();
    let a = arco_z(&mut d, 0.0, 0.0, 6.0, 10.0, 0.0, 180.0);
    linha_z(&mut d, 0.0, -20.0, 6.0, 0.0, 20.0, 6.0);
    assert!(
        aparar(
            &mut d,
            Arestas::Todas,
            &[(a, p(0.0, 10.0))],
            false,
            false,
            &ctx
        )
        .mudou
    );
    todos_em(&d, 6.0, &[]);
    // Polilinha com elevação cortada.
    let mut d = Documento2D::novo();
    let a = poli_elev(
        &mut d,
        &[(0.0, 0.0, 0.0), (100.0, 0.0, 0.0), (100.0, 50.0, 0.0)],
        12.0,
    );
    linha_z(&mut d, 50.0, -10.0, 12.0, 50.0, 10.0, 12.0);
    assert!(
        aparar(
            &mut d,
            Arestas::Todas,
            &[(a, p(80.0, 0.0))],
            false,
            false,
            &ctx
        )
        .mudou
    );
    todos_em(&d, 12.0, &[]);
}

#[test]
fn quebrar_e_alongar_mantem_o_z_e_a_linha_inclinada_em_z_interpola() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 7.0, 100.0, 0.0, 7.0);
    assert!(quebrar_em_ponto(&mut d, a, p(40.0, 0.0), &ctx).mudou);
    assert_eq!(d.modelo.len(), 2);
    todos_em(&d, 7.0, &[]);
    // Quebrar com dois pontos (tira o miolo).
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 7.0, 100.0, 0.0, 7.0);
    assert!(quebrar(&mut d, a, p(30.0, 0.0), p(60.0, 0.0), &ctx).mudou);
    todos_em(&d, 7.0, &[]);
    // Alongar.
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 7.0, 100.0, 0.0, 7.0);
    assert!(
        alongar(
            &mut d,
            &[(a, p(90.0, 0.0))],
            ModoDeAlongar::Acrescimo(20.0),
            &ctx
        )
        .mudou
    );
    todos_em(&d, 7.0, &[]);
    // Linha inclinada em Z (0 -> 10 em 100 de comprimento): o ponto novo recebe o Z interpolado.
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 0.0, 100.0, 0.0, 10.0);
    assert!(quebrar_em_ponto(&mut d, a, p(40.0, 0.0), &ctx).mudou);
    let Forma2D::Linha(l1) = &d.modelo[0].forma else {
        panic!()
    };
    let Forma2D::Linha(l2) = &d.modelo[1].forma else {
        panic!()
    };
    assert!(
        (l1.inicio.z - 0.0).abs() < 1e-9 && (l1.fim.z - 4.0).abs() < 1e-9,
        "{l1:?}"
    );
    assert!(
        (l2.inicio.z - 4.0).abs() < 1e-9 && (l2.fim.z - 10.0).abs() < 1e-9,
        "{l2:?}"
    );
}

#[test]
fn unir_mantem_o_z_do_primeiro_e_avisa_se_os_membros_diferem() {
    let ctx = ctx();
    // Duas linhas (colineares) em Z = 4 viram uma linha em Z = 4.
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 4.0, 50.0, 0.0, 4.0);
    let b = linha_z(&mut d, 50.0, 0.0, 4.0, 100.0, 0.0, 4.0);
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(r.mudou);
    todos_em(&d, 4.0, &[]);
    assert!(
        !r.avisos.iter().any(|a| a.contains("elevações")),
        "{:?}",
        r.avisos
    );
    // Linha + arco viram polilinha com a elevação.
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 4.0, 50.0, 0.0, 4.0);
    let c = arco_z(&mut d, 50.0, 10.0, 4.0, 10.0, 270.0, 360.0);
    assert!(unir(&mut d, &[a, c], &ctx).mudou);
    assert!(matches!(d.modelo[0].forma, Forma2D::Polilinha(_)));
    todos_em(&d, 4.0, &[]);
    // Arcos viram arco.
    let mut d = Documento2D::novo();
    let a = arco_z(&mut d, 0.0, 0.0, 4.0, 10.0, 0.0, 60.0);
    let b = arco_z(&mut d, 0.0, 0.0, 4.0, 10.0, 60.0, 120.0);
    assert!(unir(&mut d, &[a, b], &ctx).mudou);
    todos_em(&d, 4.0, &[]);
    // Elevações diferentes: fica a do primeiro e há aviso.
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 4.0, 50.0, 0.0, 4.0);
    let b = linha_z(&mut d, 50.0, 0.0, 9.0, 100.0, 0.0, 9.0);
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(r.mudou);
    todos_em(&d, 4.0, &[]);
    assert!(
        r.avisos.iter().any(|a| a.contains("elevações")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn deslocar_mantem_o_z_de_linha_arco_e_polilinha() {
    let ctx = ctx();
    let opc = OpcoesDeDeslocar::default();
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 3.0, 100.0, 0.0, 3.0);
    assert!(deslocar(&mut d, a, Distancia::Fixa(10.0), &[p(50.0, 5.0)], opc, &ctx).mudou);
    todos_em(&d, 3.0, &[]);
    let mut d = Documento2D::novo();
    let a = arco_z(&mut d, 0.0, 0.0, 5.0, 20.0, 0.0, 90.0);
    assert!(deslocar(&mut d, a, Distancia::Fixa(4.0), &[p(0.0, 0.0)], opc, &ctx).mudou);
    todos_em(&d, 5.0, &[]);
    let mut d = Documento2D::novo();
    let a = poli_elev(
        &mut d,
        &[(0.0, 0.0, 0.0), (50.0, 0.0, 0.0), (50.0, 30.0, 0.0)],
        8.0,
    );
    assert!(deslocar(&mut d, a, Distancia::Fixa(5.0), &[p(10.0, 2.0)], opc, &ctx).mudou);
    todos_em(&d, 8.0, &[]);
}

#[test]
fn concordar_e_chanfrar_mantem_o_z_das_linhas() {
    let ctx = ctx();
    for raio in [0.0, 10.0] {
        let mut d = Documento2D::novo();
        let a = linha_z(&mut d, 0.0, 0.0, 3.0, 90.0, 0.0, 3.0);
        let b = linha_z(&mut d, 100.0, 10.0, 3.0, 100.0, 100.0, 3.0);
        let r = concordar(
            &mut d,
            (a, p(50.0, 0.0)),
            (b, p(100.0, 50.0)),
            raio,
            true,
            &ctx,
        );
        assert!(r.mudou, "raio {raio}: {:?}", r.recusa);
        todos_em(&d, 3.0, &[]);
    }
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 3.0, 90.0, 0.0, 3.0);
    let b = linha_z(&mut d, 100.0, 10.0, 3.0, 100.0, 100.0, 3.0);
    let r = chanfrar(
        &mut d,
        (a, p(50.0, 0.0)),
        (b, p(100.0, 50.0)),
        5.0,
        5.0,
        true,
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    assert_eq!(d.modelo.len(), 3);
    todos_em(&d, 3.0, &[]);
}

#[test]
fn explodir_polilinha_com_elevacao_mantem_a_elevacao() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let id = poli_elev(
        &mut d,
        &[(0.0, 0.0, 0.0), (10.0, 0.0, 0.5), (20.0, 0.0, 0.0)],
        12.0,
    );
    assert!(explodir(&mut d, &[id], &ctx).mudou);
    assert!(d.modelo.len() >= 2);
    todos_em(&d, 12.0, &[]);
}

#[test]
fn esticar_mantem_o_z_do_extremo_que_anda() {
    use cad2d::comandos::esticar::esticar;
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let a = linha_z(&mut d, 0.0, 0.0, 2.0, 100.0, 0.0, 5.0);
    let r = esticar(
        &mut d,
        &[a],
        (p(80.0, -10.0), p(120.0, 10.0)),
        p(0.0, 0.0),
        p(30.0, 0.0),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let Forma2D::Linha(l) = &d.modelo[0].forma else {
        panic!()
    };
    assert_eq!((l.inicio.z, l.fim.z), (2.0, 5.0), "{l:?}");
    assert_eq!(l.fim.x, 130.0);
}
