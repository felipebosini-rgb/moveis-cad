//! Cotas, janelas e chamadas ligadas às entidades que um comando tira do documento (revisão do
//! PR 38, I5). A regra completa está em `comandos_ligacoes.rs`.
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
use cad2d::comandos::desenho::{PontoDaCota, cota_alinhada};
use cad2d::comandos::deslocar::{Distancia, OpcoesDeDeslocar, deslocar};
use cad2d::comandos::explodir::explodir;
use cad2d::comandos::unir::unir;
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
// I5: entidades que saem do documento
// ---------------------------------------------------------------------------------------

#[test]
fn unir_religa_a_ponta_que_ainda_existe_e_solta_a_que_virou_ponto_interno() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 50.0, 0.0, 100.0, 0.0);
    let cota = cotar(&mut d, b, (50.0, 0.0), (100.0, 0.0));
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(r.mudou, "{:?}", r.recusa);
    assert!(!existe(&d, b));
    let [l0, l1] = ligacoes(&d, cota);
    // (50,0) virou ponto interno: solta. (100,0) é o fim da linha unida: religada.
    assert_eq!(l0, None);
    assert_eq!(l1, Some(a));
    assert!((largura(&d, cota) - 50.0).abs() < 1e-6);
    auditoria_limpa(&d);
    assert!(
        r.avisos.iter().any(|x| x.contains("soltas")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn explodir_religa_as_pontas_aos_segmentos_novos() {
    let mut d = Documento2D::novo();
    let pl = faz_poli(
        &mut d,
        &[(0.0, 0.0, 0.0), (40.0, 0.0, 0.0), (40.0, 30.0, 0.0)],
        false,
    );
    let cota = cotar(&mut d, pl, (0.0, 0.0), (40.0, 0.0));
    let ctx = ctx();
    let r = explodir(&mut d, &[pl], &ctx);
    assert!(r.mudou, "{:?}", r.recusa);
    assert!(!existe(&d, pl));
    let [l0, l1] = ligacoes(&d, cota);
    for l in [l0, l1] {
        let id = l.expect("religada");
        assert!(existe(&d, id));
    }
    assert!((largura(&d, cota) - 40.0).abs() < 1e-6);
    auditoria_limpa(&d);
}

#[test]
fn deslocar_apagando_a_origem_solta_a_cota_com_aviso() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let cota = cotar(&mut d, a, (0.0, 0.0), (100.0, 0.0));
    let ctx = ctx();
    let r = deslocar(
        &mut d,
        a,
        Distancia::Fixa(10.0),
        &[p(50.0, 5.0)],
        OpcoesDeDeslocar {
            apagar_origem: true,
            camada_da_origem: true,
        },
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    assert!(!existe(&d, a));
    assert_eq!(ligacoes(&d, cota), [None, None]);
    assert!((largura(&d, cota) - 100.0).abs() < 1e-6, "a cota não anda");
    assert!(
        r.avisos.iter().any(|x| x.contains("soltas")),
        "{:?}",
        r.avisos
    );
    auditoria_limpa(&d);
}

#[test]
fn desfazer_devolve_as_ligacoes_no_mesmo_passo() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 50.0, 0.0, 100.0, 0.0);
    cotar(&mut d, b, (50.0, 0.0), (100.0, 0.0));
    let original = d.clone();
    let ctx = ctx();
    let mut cena = Cena::nova(d);
    let r = cena.editar("Unir", |dd| unir(dd, &[a, b], &ctx));
    assert!(r.mudou);
    assert!(cena.desfazer());
    comum::edicao::igual("unir+ligações+desfazer", cena.doc(), &original);
}

#[test]
fn explodir_o_contorno_de_uma_janela_solta_o_contorno_com_aviso() {
    use cad2d::documento::{Folha, Forma2D, Janela, Polilinha};
    let mut d = Documento2D::novo();
    let mut f = Folha::nova("Layout1");
    let mut pl = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for (x, y) in [(0.0, 0.0), (50.0, 0.0), (50.0, 30.0), (0.0, 30.0)] {
        pl.acrescentar(x, y, 0.0);
    }
    let contorno = Entidade2D::nova(Forma2D::Polilinha(pl));
    let id_contorno = contorno.id;
    f.entidades.push(contorno);
    let mut j = Janela {
        largura: 50.0,
        altura: 30.0,
        ..Janela::default()
    };
    j.contorno = Some(id_contorno);
    let janela = Entidade2D::nova(Forma2D::Janela(j));
    let id_janela = janela.id;
    f.entidades.push(janela);
    d.folhas.push(f);
    let ctx = ctx();
    let r = explodir(&mut d, &[id_contorno], &ctx);
    assert!(r.mudou, "{:?} {:?}", r.recusa, r.avisos);
    let Forma2D::Janela(j) = &entidade(&d, id_janela).forma else {
        panic!()
    };
    assert_eq!(j.contorno, None, "a janela volta ao retângulo");
    assert!(
        r.avisos.iter().any(|x| x.contains("soltas")),
        "{:?}",
        r.avisos
    );
    auditoria_limpa(&d);
}
