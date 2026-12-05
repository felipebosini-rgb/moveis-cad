//! Propriedades dos comandos de edição (etapa 5B): qualquer comando, com qualquer números, ou
//! recusa e deixa o documento **idêntico**, ou muda e o desfazer devolve o documento **idêntico**
//! (comparando o `Documento2D` inteiro), sem pânico nem laço infinito. Vale para aparar (com e
//! sem Shift), estender, deslocar, quebrar, alongar, unir, explodir, concordar, chanfrar, esticar,
//! ordem de desenho e mudar propriedades.

mod comum;

use cad2d::comandos::concordar::{chanfrar, concordar};
use cad2d::comandos::cortar::{Arestas, aparar, estender};
use cad2d::comandos::deslocar::{Distancia, OpcoesDeDeslocar, deslocar};
use cad2d::comandos::esticar::esticar;
use cad2d::comandos::explodir::explodir;
use cad2d::comandos::ordem::{Ordem, ordem_de_desenho};
use cad2d::comandos::propriedades::{CorDeEntidade, mudar_cor};
use cad2d::comandos::quebrar::{ModoDeAlongar, alongar, quebrar, quebrar_em_ponto};
use cad2d::comandos::unir::unir;
use cad2d::documento::{Documento2D, Entidade2D, Id};
use cad2d::edicao::ResultadoEdicao;
use comum::comandos::*;
use proptest::prelude::*;

/// Um desenho com linhas, círculos, arcos e polilinhas (abertas e fechadas) de números livres.
fn desenho(c: &[f64; 16]) -> (Documento2D, Vec<Id<Entidade2D>>) {
    let mut d = Documento2D::novo();
    let mut ids = vec![
        faz_linha(&mut d, c[0], c[1], c[2], c[3]),
        faz_linha(&mut d, c[4], c[5], c[6], c[7]),
        faz_circulo(&mut d, c[8], c[9], 1.0 + c[10].abs() / 10.0),
        faz_arco(&mut d, c[11], c[12], 2.0 + c[13].abs() / 10.0, 10.0, 200.0),
    ];
    ids.push(faz_poli(
        &mut d,
        &[
            (c[0], c[5], 0.0),
            (c[2], c[7], c[14] % 3.0),
            (c[4], c[1], 0.0),
            (c[6], c[3], 0.0),
        ],
        c[15] > 0.0,
    ));
    (d, ids)
}

fn numeros() -> impl Strategy<Value = [f64; 16]> {
    proptest::array::uniform16(-1000.0f64..1000.0)
}

/// Roda `f` por `Cena::editar`: se recusa, o documento é idêntico; se muda, desfazer volta ao
/// original e refazer ao resultado.
fn confere(
    d: Documento2D,
    f: impl FnOnce(&mut Documento2D) -> ResultadoEdicao,
) -> Result<(), String> {
    let original = d.clone();
    let mut cena = Cena::nova(d);
    let r = cena.editar("comando", f);
    if !r.mudou {
        if cena.doc() != &original {
            return Err(format!("recusou ({:?}) mas mudou o documento", r.recusa));
        }
        if cena.historico.passos_desfazer() != 0 {
            return Err("recusa registrou passo".into());
        }
        return Ok(());
    }
    if cena.historico.passos_desfazer() != 1 {
        return Err(format!("passos: {}", cena.historico.passos_desfazer()));
    }
    let depois = cena.doc().clone();
    if !cena.desfazer() {
        return Err("não desfez".into());
    }
    if cena.doc() != &original {
        return Err("desfazer não devolveu o documento".into());
    }
    if !cena.refazer() || cena.doc() != &depois {
        return Err("refazer não devolveu o resultado".into());
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn aparar_estender_e_desfazer(c in numeros(), qx in -1000.0f64..1000.0, qy in -1000.0f64..1000.0, shift in any::<bool>(), est in any::<bool>(), k in 0usize..5) {
        let (d, ids) = desenho(&c);
        let ctx = ctx();
        let alvo = ids[k];
        let r = confere(d, |dd| aparar(dd, Arestas::Todas, &[(alvo, p(qx, qy))], shift, est, &ctx));
        prop_assert!(r.is_ok(), "{r:?}");
        let (d, ids) = desenho(&c);
        let alvo = ids[k];
        let r = confere(d, |dd| estender(dd, Arestas::Todas, &[(alvo, p(qx, qy))], shift, est, &ctx));
        prop_assert!(r.is_ok(), "{r:?}");
    }

    #[test]
    fn deslocar_e_desfazer(c in numeros(), qx in -2000.0f64..2000.0, qy in -2000.0f64..2000.0, dist in 0.001f64..500.0, apagar in any::<bool>(), k in 0usize..5) {
        let (d, ids) = desenho(&c);
        let ctx = ctx();
        let o = OpcoesDeDeslocar { apagar_origem: apagar, camada_da_origem: true };
        let alvo = ids[k];
        let r = confere(d, |dd| deslocar(dd, alvo, Distancia::Fixa(dist), &[p(qx, qy), p(qx, qy)], o, &ctx));
        prop_assert!(r.is_ok(), "{r:?}");
    }

    #[test]
    fn quebrar_alongar_e_desfazer(c in numeros(), ax in -1000.0f64..1000.0, ay in -1000.0f64..1000.0, bx in -1000.0f64..1000.0, by in -1000.0f64..1000.0, v in -500.0f64..500.0, k in 0usize..5) {
        let ctx = ctx();
        let (d, ids) = desenho(&c);
        let alvo = ids[k];
        let r = confere(d, |dd| quebrar(dd, alvo, p(ax, ay), p(bx, by), &ctx));
        prop_assert!(r.is_ok(), "quebrar: {r:?}");
        let (d, ids) = desenho(&c);
        let alvo = ids[k];
        let r = confere(d, |dd| quebrar_em_ponto(dd, alvo, p(ax, ay), &ctx));
        prop_assert!(r.is_ok(), "quebrar_em_ponto: {r:?}");
        for modo in [ModoDeAlongar::Acrescimo(v), ModoDeAlongar::Porcentagem(v.abs() + 1.0), ModoDeAlongar::Total(v.abs() + 1.0)] {
            let (d, ids) = desenho(&c);
            let alvo = ids[k];
            let r = confere(d, |dd| alongar(dd, &[(alvo, p(ax, ay))], modo, &ctx));
            prop_assert!(r.is_ok(), "alongar {modo:?}: {r:?}");
        }
    }

    #[test]
    fn unir_explodir_e_desfazer(c in numeros(), ordem in 0usize..4) {
        let ctx = ctx();
        let (d, ids) = desenho(&c);
        let r = confere(d, |dd| unir(dd, &ids, &ctx));
        prop_assert!(r.is_ok(), "unir: {r:?}");
        let (d, ids) = desenho(&c);
        let r = confere(d, |dd| explodir(dd, &ids, &ctx));
        prop_assert!(r.is_ok(), "explodir: {r:?}");
        let (d, ids) = desenho(&c);
        let o = [Ordem::ParaFrente, Ordem::ParaTras, Ordem::TextoECotasParaFrente, Ordem::HachurasParaTras][ordem];
        let r = confere(d, |dd| ordem_de_desenho(dd, &ids[1..], o, &ctx));
        prop_assert!(r.is_ok(), "ordem: {r:?}");
        let (d, ids) = desenho(&c);
        let r = confere(d, |dd| mudar_cor(dd, &ids, CorDeEntidade::Aci(5), &ctx));
        prop_assert!(r.is_ok(), "cor: {r:?}");
    }

    #[test]
    fn concordar_chanfrar_esticar_e_desfazer(c in numeros(), raio in 0.0f64..200.0, d1 in 0.0f64..200.0, d2 in 0.0f64..200.0, aparar_ in any::<bool>(), jx in -1000.0f64..1000.0, jy in -1000.0f64..1000.0) {
        let ctx = ctx();
        let (d, ids) = desenho(&c);
        let (a, b) = (ids[0], ids[1]);
        let (qa, qb) = (p(c[0], c[1]), p(c[4], c[5]));
        let r = confere(d, |dd| concordar(dd, (a, qa), (b, qb), raio, aparar_, &ctx));
        prop_assert!(r.is_ok(), "concordar: {r:?}");
        let (d, ids) = desenho(&c);
        let (a, b) = (ids[0], ids[1]);
        let r = confere(d, |dd| chanfrar(dd, (a, qa), (b, qb), d1, d2, aparar_, &ctx));
        prop_assert!(r.is_ok(), "chanfrar: {r:?}");
        let (d, ids) = desenho(&c);
        let r = confere(d, |dd| esticar(dd, &ids, (p(jx, jy), p(jx + 500.0, jy + 500.0)), p(0.0, 0.0), p(13.0, -7.0), &ctx));
        prop_assert!(r.is_ok(), "esticar: {r:?}");
    }
}

fn hostil() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(0.0),
        Just(-0.0),
        Just(1e-300),
        Just(1e300),
        Just(-1e300),
        Just(f64::NAN),
        Just(f64::INFINITY),
        Just(f64::NEG_INFINITY),
        Just(f64::MAX),
        Just(1e15),
        -10.0f64..10.0,
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Números hostis nunca dão pânico nem laço infinito, em nenhum comando.
    #[test]
    fn numeros_hostis_nao_dao_panico(c in proptest::array::uniform16(hostil()), q in proptest::array::uniform4(hostil()), v in hostil(), k in 0usize..5) {
        let ctx = ctx();
        let (d, ids) = desenho(&c);
        let alvo = ids[k];
        let clique = p(q[0], q[1]);
        let outro = p(q[2], q[3]);
        let _ = aparar(&mut d.clone(), Arestas::Todas, &[(alvo, clique)], false, false, &ctx);
        let _ = aparar(&mut d.clone(), Arestas::Todas, &[(alvo, clique)], true, true, &ctx);
        let _ = estender(&mut d.clone(), Arestas::Todas, &[(alvo, clique)], false, true, &ctx);
        let o = OpcoesDeDeslocar::default();
        let _ = deslocar(&mut d.clone(), alvo, Distancia::Fixa(v), &[clique, outro], o, &ctx);
        let _ = deslocar(&mut d.clone(), alvo, Distancia::Passando(clique), &[], o, &ctx);
        let _ = quebrar(&mut d.clone(), alvo, clique, outro, &ctx);
        let _ = quebrar_em_ponto(&mut d.clone(), alvo, clique, &ctx);
        let _ = alongar(&mut d.clone(), &[(alvo, clique)], ModoDeAlongar::Acrescimo(v), &ctx);
        let _ = alongar(&mut d.clone(), &[(alvo, clique)], ModoDeAlongar::Porcentagem(v), &ctx);
        let _ = unir(&mut d.clone(), &ids, &ctx);
        let _ = explodir(&mut d.clone(), &ids, &ctx);
        let _ = concordar(&mut d.clone(), (ids[0], clique), (ids[1], outro), v, true, &ctx);
        let _ = chanfrar(&mut d.clone(), (ids[0], clique), (ids[1], outro), v, v, false, &ctx);
        let _ = esticar(&mut d.clone(), &ids, (clique, outro), p(v, 0.0), p(0.0, v), &ctx);
    }
}
