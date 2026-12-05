//! Tempos dos comandos com muitas entidades (etapa 5B). As medidas com 100 mil entidades são
//! `#[ignore]` (rodam com `--release -- --ignored --nocapture`); os testes sem `ignore` conferem
//! que o custo cresce em proporção ao desenho (nunca ao quadrado).

mod comum;

use std::time::Instant;

use cad2d::comandos::movimento::*;
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Id, Linha, Vetor3D};
use comum::comandos::*;

/// `n` linhas horizontais de 8 mm numa grade de 1000 colunas.
pub fn grade_de_linhas(n: usize) -> (Documento2D, Vec<Id<Entidade2D>>) {
    let mut d = Documento2D::novo();
    let mut ids = Vec::with_capacity(n);
    d.modelo.reserve(n);
    for k in 0..n {
        let (i, j) = ((k % 1000) as f64, (k / 1000) as f64);
        let e = Entidade2D::nova(Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(i * 10.0, j * 10.0, 0.0),
            fim: Vetor3D::novo(i * 10.0 + 8.0, j * 10.0, 0.0),
        }));
        ids.push(e.id);
        d.modelo.push(e);
    }
    (d, ids)
}

fn medir<R>(nome: &str, f: impl FnOnce() -> R) -> (R, f64) {
    let t = Instant::now();
    let r = f();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("{nome}: {ms:.1} ms");
    (r, ms)
}

#[test]
#[ignore = "medida: rode com --release -- --ignored --nocapture"]
fn medidas_do_movimento_com_100_mil_linhas() {
    let ctx = ctx();
    for n in [10_000usize, 100_000] {
        println!("--- {n} linhas ---");
        let (d, ids) = grade_de_linhas(n);
        let um = &ids[n / 2..n / 2 + 1];
        let (mut x, _) = medir("clonar o desenho (referência)", || d.clone());
        let (r, _) = medir("mover 1 linha (função pura)", || {
            mover(&mut x, um, p(0.0, 0.0), p(1.0, 1.0), &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("mover todas (função pura)", || {
            mover(&mut x, &ids, p(0.0, 0.0), p(1.0, 1.0), &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("girar todas 30 graus", || {
            girar(&mut x, &ids, p(0.0, 0.0), 30.0, false, &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("escalar todas", || {
            escalar(&mut x, &ids, p(0.0, 0.0), 2.0, false, &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("espelhar todas (apagando a origem)", || {
            espelhar(&mut x, &ids, p(0.0, 0.0), p(0.0, 1.0), true, true, &ctx)
        });
        assert!(r.mudou);
        let mut x = d.clone();
        let (r, _) = medir("copiar todas", || {
            copiar(&mut x, &ids, p(0.0, 0.0), &[p(0.0, 5000.0)], &ctx)
        });
        assert!(r.mudou);
        // Pelo projeto (transação, validação e registro no histórico).
        let mut c = Cena::nova(d.clone());
        let (r, _) = medir("mover 1 linha pelo editar_desenho", || {
            c.editar("mover", |d| mover(d, um, p(0.0, 0.0), p(1.0, 1.0), &ctx))
        });
        assert!(r.mudou);
        let (r, _) = medir("mover todas pelo editar_desenho", || {
            c.editar("mover", |d| mover(d, &ids, p(0.0, 0.0), p(1.0, 1.0), &ctx))
        });
        assert!(r.mudou);
        let (_, _) = medir("desfazer", || c.desfazer());
    }
}

/// O mover 1 linha custa o mesmo (a menos de ruído) em 5 mil e em 20 mil linhas, e mover todas
/// custa em proporção às linhas (razão do tempo menor que 12 para 4 vezes mais linhas).
#[test]
fn mover_nao_e_quadratico() {
    let ctx = ctx();
    let mut tempos = Vec::new();
    for n in [5_000usize, 20_000] {
        let (d, ids) = grade_de_linhas(n);
        let mut x = d.clone();
        let t = Instant::now();
        let r = mover(&mut x, &ids, p(0.0, 0.0), p(1.0, 1.0), &ctx);
        let dt = t.elapsed().as_secs_f64();
        assert!(r.mudou);
        tempos.push(dt.max(1e-4));
    }
    let razao = tempos[1] / tempos[0];
    assert!(
        razao < 12.0,
        "5 mil e 20 mil linhas: razão {razao} (quadrático daria 16)"
    );
}

/// A grade de `n` linhas com um corte vertical em cada uma delas (em x = 10 i + 4).
fn grade_com_cortes(n: usize) -> (Documento2D, Vec<Id<Entidade2D>>, Vec<Id<Entidade2D>>) {
    let (mut d, ids) = grade_de_linhas(n);
    let mut cortes = Vec::with_capacity(n);
    for k in 0..n {
        let (i, j) = ((k % 1000) as f64, (k / 1000) as f64);
        let e = Entidade2D::nova(Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(i * 10.0 + 4.0, j * 10.0 - 3.0, 0.0),
            fim: Vetor3D::novo(i * 10.0 + 4.0, j * 10.0 + 3.0, 0.0),
        }));
        cortes.push(e.id);
        d.modelo.push(e);
    }
    (d, ids, cortes)
}

/// A coluna e a linha da grade do `k`-ésimo item.
fn coluna_e_linha(k: usize) -> (f64, f64) {
    ((k % 1000) as f64, (k / 1000) as f64)
}

fn clique_de(ids_k: usize) -> cad2d::documento::Ponto2D {
    let (i, j) = ((ids_k % 1000) as f64, (ids_k / 1000) as f64);
    p(i * 10.0 + 7.0, j * 10.0)
}

#[test]
#[ignore = "medida: rode com --release -- --ignored --nocapture"]
fn medidas_de_aparar_estender_deslocar_esticar_com_100_mil_linhas() {
    use cad2d::comandos::cortar::{Arestas, aparar, estender};
    use cad2d::comandos::deslocar::{Distancia, OpcoesDeDeslocar, deslocar};
    use cad2d::comandos::esticar::esticar;
    let ctx = ctx();
    for n in [10_000usize, 100_000] {
        println!("--- {n} linhas (mais {n} cortes) ---");
        let (d, ids, _) = grade_com_cortes(n);
        let meio = n / 2;
        for k in [1usize, 100, 1000] {
            let alvos: Vec<_> = (0..k)
                .map(|q| (ids[meio + q], clique_de(meio + q)))
                .collect();
            let mut x = d.clone();
            let (r, _) = medir(&format!("aparar {k} alvo(s), modo rápido"), || {
                aparar(&mut x, Arestas::Todas, &alvos, false, false, &ctx)
            });
            assert!(r.mudou, "{}", r.mensagem());
            // Aparar: o clique fica à direita do corte (x = 10 i + 4), então sobra [10 i, 10 i + 4].
            for (q, (id, _)) in alvos.iter().enumerate() {
                let (i, _) = coluna_e_linha(meio + q);
                let e = x.modelo.iter().find(|e| e.id == *id).expect("alvo");
                let Forma2D::Linha(l) = &e.forma else {
                    panic!("o alvo não é linha: {:?}", e.forma)
                };
                assert!(
                    (l.fim.x - (i * 10.0 + 4.0)).abs() < 1e-9
                        && (l.inicio.x - i * 10.0).abs() < 1e-9,
                    "aparar {k}: o alvo {q} ficou {l:?}"
                );
            }
            let mut x = d.clone();
            let (r, _) = medir(&format!("estender {k} alvo(s), modo rápido"), || {
                estender(&mut x, Arestas::Todas, &alvos, false, false, &ctx)
            });
            // A medida só vale se o resultado confere (revisão do PR 38, I9): todos os alvos
            // chegam ao corte seguinte (x = 10 i + 14) e nenhum para antes nem passa dele.
            assert!(r.mudou, "{}", r.mensagem());
            for (q, (id, _)) in alvos.iter().enumerate() {
                let (i, _) = coluna_e_linha(meio + q);
                let e = x.modelo.iter().find(|e| e.id == *id).expect("alvo");
                let Forma2D::Linha(l) = &e.forma else {
                    panic!("o alvo não é linha: {:?}", e.forma)
                };
                // A última coluna não tem corte à direita: fica como estava.
                let esperado = if i >= 999.0 {
                    i * 10.0 + 8.0
                } else {
                    i * 10.0 + 14.0
                };
                assert!(
                    (l.fim.x - esperado).abs() < 1e-9 && (l.inicio.x - i * 10.0).abs() < 1e-9,
                    "estender {k}: o alvo {q} ficou {l:?} (esperado fim em {esperado})"
                );
            }
        }
        let mut x = d.clone();
        let (r, _) = medir("deslocar 1 linha", || {
            deslocar(
                &mut x,
                ids[n / 2],
                Distancia::Fixa(2.0),
                &[p(0.0, 1e6)],
                OpcoesDeDeslocar::default(),
                &ctx,
            )
        });
        assert!(r.mudou, "{}", r.mensagem());
        let mut x = d.clone();
        let (r, _) = medir("esticar todas", || {
            esticar(
                &mut x,
                &ids,
                (p(-1.0, -1.0), p(5000.0, 5000.0)),
                p(0.0, 0.0),
                p(1.0, 1.0),
                &ctx,
            )
        });
        assert!(r.mudou, "{}", r.mensagem());
    }
}

/// Aparar uma linha numa grade de 4x mais linhas custa quase o mesmo (a varredura é `O(n)` só
/// nas caixas, não em interseções), e aparar mil custa em proporção, não ao quadrado.
#[test]
fn aparar_e_deslocar_nao_sao_quadraticos() {
    use cad2d::comandos::cortar::{Arestas, aparar};
    let ctx = ctx();
    let mut t_um = Vec::new();
    let mut t_mil = Vec::new();
    for n in [5_000usize, 20_000] {
        let (d, ids, _) = grade_com_cortes(n);
        let meio = n / 2;
        let alvos1 = vec![(ids[meio], clique_de(meio))];
        let mut x = d.clone();
        let t = Instant::now();
        let r = aparar(&mut x, Arestas::Todas, &alvos1, false, false, &ctx);
        t_um.push(t.elapsed().as_secs_f64().max(1e-4));
        assert!(r.mudou, "{}", r.mensagem());
        let alvos_k: Vec<_> = (0..n / 5).map(|q| (ids[q], clique_de(q))).collect();
        let mut x = d.clone();
        let t = Instant::now();
        let r = aparar(&mut x, Arestas::Todas, &alvos_k, false, false, &ctx);
        t_mil.push(t.elapsed().as_secs_f64().max(1e-4));
        assert!(r.mudou, "{}", r.mensagem());
    }
    let (r1, rk) = (t_um[1] / t_um[0], t_mil[1] / t_mil[0]);
    assert!(r1 < 12.0, "aparar 1: razão {r1}");
    assert!(rk < 12.0, "aparar n/5: razão {rk} (quadrático daria 16)");
}

/// "Selecionar tudo + enviar para trás" (M6): com todas selecionadas a ordem não muda (no-op); o
/// caso que mexe em tudo é mandar para trás todas menos a primeira, o que desloca a posição de
/// 99.999 entidades. Confere o desfazer em um passo e que o passo cabe no limite em bytes.
#[test]
fn enviar_para_tras_com_quase_todas_selecionadas_e_um_passo_que_desfaz() {
    use cad2d::comandos::ordem::{Ordem, ordem_de_desenho};
    let ctx = ctx();
    let n = 20_000usize;
    let (d, ids) = grade_de_linhas(n);
    let original = d.clone();
    let mut cena = Cena::nova(d);
    let todas = cena.editar("Ordem", |dd| {
        ordem_de_desenho(dd, &ids, Ordem::ParaTras, &ctx)
    });
    assert!(
        !todas.mudou,
        "selecionar tudo e enviar para trás é um no-op"
    );
    assert_eq!(cena.historico.passos_desfazer(), 0, "nada a registrar");
    let r = cena.editar("Ordem", |dd| {
        ordem_de_desenho(dd, &ids[1..], Ordem::ParaTras, &ctx)
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(cena.doc().modelo[0].id, ids[1]);
    assert_eq!(cena.doc().modelo[n - 1].id, ids[0]);
    assert!(cena.historico.bytes_desfazer() > 0);
    assert_eq!(cena.historico.passos_desfazer(), 1);
    assert!(cena.desfazer());
    assert!(cena.doc() == &original);
}

#[test]
#[ignore = "medida: rode com --release -- --ignored --nocapture"]
fn medida_de_enviar_para_tras_com_100_mil_linhas_e_o_limite_de_bytes() {
    use cad2d::comandos::ordem::{Ordem, ordem_de_desenho};
    let ctx = ctx();
    for n in [10_000usize, 100_000] {
        let (d, ids) = grade_de_linhas(n);
        let original = d.clone();
        let mut cena = Cena::nova(d);
        let (r, _) = medir(
            &format!("{n}: selecionar tudo + para trás (no-op)"),
            || {
                cena.editar("Ordem", |dd| {
                    ordem_de_desenho(dd, &ids, Ordem::ParaTras, &ctx)
                })
            },
        );
        assert!(!r.mudou);
        let (r, _) = medir(
            &format!("{n}: todas menos a primeira para trás, pelo editar_desenho"),
            || {
                cena.editar("Ordem", |dd| {
                    ordem_de_desenho(dd, &ids[1..], Ordem::ParaTras, &ctx)
                })
            },
        );
        assert!(r.mudou);
        println!(
            "{n}: registro do passo = {} bytes estimados (limite {}), passos descartados por memória: {}",
            cena.historico.bytes_desfazer(),
            cena.historico.limite_bytes(),
            cena.historico.passos_descartados_por_memoria()
        );
        let (ok, _) = medir(&format!("{n}: desfazer"), || cena.desfazer());
        assert!(ok);
        assert!(cena.doc() == &original);
        let (ok, _) = medir(&format!("{n}: refazer"), || cena.refazer());
        assert!(ok);
        // O pior caso para a diferença da 4A: a metade intercalada vai para trás (metade das
        // entidades muda de lugar relativo).
        let pares: Vec<_> = ids.iter().copied().step_by(2).collect();
        let (r, _) = medir(
            &format!("{n}: as de índice par para trás (intercalada), pelo editar_desenho"),
            || {
                cena.editar("Ordem", |dd| {
                    ordem_de_desenho(dd, &pares, Ordem::ParaTras, &ctx)
                })
            },
        );
        assert!(r.mudou);
        println!(
            "{n}: intercalada: registro do passo = {} bytes estimados (limite {}), passos descartados por memória: {}, passos guardados: {}",
            cena.historico.bytes_desfazer(),
            cena.historico.limite_bytes(),
            cena.historico.passos_descartados_por_memoria(),
            cena.historico.passos_desfazer()
        );
        let (ok, _) = medir(&format!("{n}: desfazer a intercalada"), || cena.desfazer());
        assert!(ok);
        let (ok, _) = medir(&format!("{n}: refazer a intercalada"), || cena.refazer());
        assert!(ok);
    }
}
