//! Aparar e estender com vários alvos (revisão do PR 38, B2): o resultado com 5 ou mais alvos
//! (que usa a grade de caixas) tem de ser o mesmo do caminho com poucos alvos (força bruta),
//! alvo por alvo. Antes o estender buscava os limites na grade montada para os alvos e deixava
//! de achar a parede que está além da caixa do alvo.

mod comum;

use cad2d::comandos::cortar::{Arestas, aparar, estender};
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Id};
use comum::comandos::*;

/// Gerador pseudoaleatório determinístico (xorshift64*).
struct Rng(u64);

impl Rng {
    fn u(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn f(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * ((self.u() >> 11) as f64 / (1u64 << 53) as f64)
    }
    fn n(&mut self, a: usize, b: usize) -> usize {
        a + (self.u() as usize) % (b - a + 1)
    }
}

fn fim_x(d: &Documento2D, id: Id<Entidade2D>) -> f64 {
    match &entidade(d, id).forma {
        Forma2D::Linha(l) => l.fim.x,
        o => panic!("{o:?}"),
    }
}

/// Uma parede distante (x = 100) e `n` linhas curtas que acabam em x = 10; `fundo` linhas
/// pequenas e longe dali afinam a grade (como num desenho real, cheio de coisas).
fn cenario_da_parede(
    n: usize,
    fundo: usize,
    diagonal: bool,
) -> (
    Documento2D,
    Vec<(Id<Entidade2D>, cad2d::documento::Ponto2D)>,
) {
    let mut d = Documento2D::novo();
    let ids: Vec<_> = (0..n)
        .map(|k| faz_linha(&mut d, 0.0, k as f64, 10.0, k as f64))
        .collect();
    faz_linha(&mut d, 100.0, -10.0, 100.0, n as f64 + 10.0);
    if diagonal {
        // Uma diagonal longa que cruza o prolongamento depois da parede.
        faz_linha(&mut d, 5.0, 30.0, 300.0, -30.0);
    }
    let lado = (fundo as f64).sqrt().ceil() as usize;
    for k in 0..fundo {
        let (i, j) = ((k % lado) as f64, (k / lado) as f64);
        let (x, y) = (2000.0 + 10.0 * i, 2000.0 + 10.0 * j);
        faz_linha(&mut d, x, y, x + 1.0, y);
    }
    let alvos = ids
        .iter()
        .enumerate()
        .map(|(k, id)| (*id, p(9.0, k as f64)))
        .collect();
    (d, alvos)
}

#[test]
fn estender_cinco_linhas_ate_a_parede_distante_como_uma_so() {
    for n in [1usize, 4, 5, 6, 12] {
        let (mut d, alvos) = cenario_da_parede(n, 0, false);
        let ctx = ctx();
        let r = estender(&mut d, Arestas::Todas, &alvos, false, false, &ctx);
        assert!(r.mudou, "n={n}: {}", r.mensagem());
        for (id, _) in &alvos {
            assert!(
                (fim_x(&d, *id) - 100.0).abs() < 1e-9,
                "n={n}: {}",
                fim_x(&d, *id)
            );
        }
    }
}

#[test]
fn estender_varios_com_grade_fina_para_na_parede_e_nao_na_diagonal_de_alem() {
    // 10 mil linhas longe dali deixam a célula da grade menor que a distância até a parede.
    let (mut d, alvos) = cenario_da_parede(5, 10_000, true);
    let ctx = ctx();
    let r = estender(&mut d, Arestas::Todas, &alvos, false, false, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    for (id, _) in &alvos {
        assert!(
            (fim_x(&d, *id) - 100.0).abs() < 1e-9,
            "passou da parede: {}",
            fim_x(&d, *id)
        );
    }
}

#[test]
fn aparar_com_shift_estende_varios_ate_a_parede_distante() {
    let (mut d, alvos) = cenario_da_parede(6, 10_000, true);
    let ctx = ctx();
    let r = aparar(&mut d, Arestas::Todas, &alvos, true, false, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    for (id, _) in &alvos {
        assert!((fim_x(&d, *id) - 100.0).abs() < 1e-9, "{}", fim_x(&d, *id));
    }
}

// ---------------------------------------------------------------------------------------
// Diferencial: N alvos de uma vez contra um alvo por vez
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Modo {
    Aparar,
    AparaComShift,
    Estender,
    EstenderComShift,
}

fn rodar(
    d: &mut Documento2D,
    modo: Modo,
    alvos: &[(Id<Entidade2D>, cad2d::documento::Ponto2D)],
) -> bool {
    let ctx = ctx();
    let r = match modo {
        Modo::Aparar => aparar(d, Arestas::Todas, alvos, false, false, &ctx),
        Modo::AparaComShift => aparar(d, Arestas::Todas, alvos, true, false, &ctx),
        Modo::Estender => estender(d, Arestas::Todas, alvos, false, false, &ctx),
        Modo::EstenderComShift => estender(d, Arestas::Todas, alvos, true, false, &ctx),
    };
    r.mudou
}

fn cenario_aleatorio(
    rng: &mut Rng,
    n_alvos: usize,
    fundo: usize,
) -> (
    Documento2D,
    Vec<(Id<Entidade2D>, cad2d::documento::Ponto2D)>,
) {
    let mut d = Documento2D::novo();
    let mut alvos = Vec::new();
    for _ in 0..n_alvos {
        let (x, y) = (rng.f(0.0, 200.0), rng.f(0.0, 200.0));
        match rng.n(0, 5) {
            0 => {
                let (r, a0) = (rng.f(5.0, 30.0), rng.f(0.0, 360.0));
                let a1 = a0 + rng.f(30.0, 220.0);
                let id = faz_arco(&mut d, x, y, r, a0, a1 % 360.0);
                let a = rng.f(a0, a1).to_radians();
                alvos.push((id, p(x + r * a.cos(), y + r * a.sin())));
            }
            1 => {
                let v = [
                    (x, y, 0.0),
                    (x + rng.f(-40.0, 40.0), y + rng.f(-40.0, 40.0), 0.0),
                    (x + rng.f(-40.0, 40.0), y + rng.f(-40.0, 40.0), 0.0),
                ];
                let id = faz_poli(&mut d, &v, false);
                alvos.push((id, p(v[0].0, v[0].1)));
            }
            _ => {
                let (dx, dy) = (rng.f(-30.0, 30.0), rng.f(-30.0, 30.0));
                let id = faz_linha(&mut d, x, y, x + dx, y + dy);
                let t = rng.f(0.0, 1.0);
                alvos.push((id, p(x + dx * t, y + dy * t)));
            }
        }
    }
    // Limites e arestas: linhas longas e curtas, arcos e círculos.
    for _ in 0..rng.n(8, 40) {
        let (x, y) = (rng.f(-100.0, 300.0), rng.f(-100.0, 300.0));
        match rng.n(0, 4) {
            0 => {
                faz_circulo(&mut d, x, y, rng.f(5.0, 120.0));
            }
            1 => {
                let a0 = rng.f(0.0, 360.0);
                faz_arco(
                    &mut d,
                    x,
                    y,
                    rng.f(10.0, 100.0),
                    a0,
                    (a0 + rng.f(40.0, 250.0)) % 360.0,
                );
            }
            _ => {
                let (dx, dy) = (rng.f(-250.0, 250.0), rng.f(-250.0, 250.0));
                faz_linha(&mut d, x, y, x + dx, y + dy);
            }
        }
    }
    // Desenho longe dali: afina a grade, como num desenho de verdade.
    for k in 0..fundo {
        let (x, y) = (
            3000.0 + 7.0 * (k % 100) as f64,
            3000.0 + 7.0 * (k / 100) as f64,
        );
        faz_linha(&mut d, x, y, x + 1.0, y);
    }
    (d, alvos)
}

/// Os pedaços deixados pelos alvos (o próprio `Id` e as peças novas), na ordem do desenho.
fn pedacos(
    d: &Documento2D,
    originais: &std::collections::HashSet<Id<Entidade2D>>,
    alvos: &std::collections::HashSet<Id<Entidade2D>>,
) -> Vec<serde_json::Value> {
    d.modelo
        .iter()
        .filter(|e| alvos.contains(&e.id) || !originais.contains(&e.id))
        .map(|e| serde_json::to_value(&e.forma).unwrap())
        .collect()
}

#[test]
fn diferencial_um_alvo_por_vez_contra_n_alvos() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut comparados = 0usize;
    let mut mudaram = 0usize;
    for caso in 0..40 {
        let n = rng.n(5, 24);
        let fundo = if caso % 2 == 0 { 0 } else { 6000 };
        let (base, alvos) = cenario_aleatorio(&mut rng, n, fundo);
        let originais: std::collections::HashSet<_> = base.modelo.iter().map(|e| e.id).collect();
        let so_alvos: std::collections::HashSet<_> = alvos.iter().map(|(id, _)| *id).collect();
        for modo in [
            Modo::Aparar,
            Modo::AparaComShift,
            Modo::Estender,
            Modo::EstenderComShift,
        ] {
            // N de uma vez.
            let mut junto = base.clone();
            rodar(&mut junto, modo, &alvos);
            let obtido = pedacos(&junto, &originais, &so_alvos);
            // Um de cada vez, cada um a partir do documento original; junta na ordem do desenho.
            let mut esperado: Vec<serde_json::Value> = Vec::new();
            for e in &base.modelo {
                let Some((id, clique)) = alvos.iter().find(|(id, _)| *id == e.id) else {
                    continue;
                };
                let mut so = base.clone();
                let mudou = rodar(&mut so, modo, &[(*id, *clique)]);
                mudaram += usize::from(mudou);
                let um: std::collections::HashSet<_> = [*id].into();
                esperado.extend(pedacos(&so, &originais, &um));
            }
            assert_eq!(
                obtido.len(),
                esperado.len(),
                "caso {caso} {modo:?}: quantidade de peças"
            );
            for (k, (a, b)) in obtido.iter().zip(&esperado).enumerate() {
                json_proximo(&format!("caso {caso} {modo:?} peça {k}"), a, b, 1e-9)
                    .unwrap_or_else(|e| panic!("{e}"));
            }
            comparados += 1;
        }
    }
    assert!(comparados >= 160);
    // O teste não pode ser vazio: boa parte dos alvos muda de verdade.
    assert!(
        mudaram > 150,
        "só {mudaram} alvos mudaram: o cenário não está exercitando o comando"
    );
}

/// M15 (revisão do PR 38): o estender de um alvo só (sem grade) descarta as arestas que o
/// prolongamento não toca; o resultado tem de ser o de uma conta direta (raio contra segmento).
#[test]
fn estender_um_alvo_confere_com_a_conta_direta_do_raio_contra_os_segmentos() {
    let mut rng = Rng(0xC0FF_EE11);
    let (mut estendidos, mut recusados) = (0usize, 0usize);
    for caso in 0..400 {
        let mut d = Documento2D::novo();
        let ang = rng.f(0.0, std::f64::consts::TAU);
        let (c, s) = (ang.cos(), ang.sin());
        let (ox, oy) = (rng.f(-50.0, 50.0), rng.f(-50.0, 50.0));
        let comp = rng.f(5.0, 30.0);
        let (fx, fy) = (ox + c * comp, oy + s * comp);
        let alvo = faz_linha(&mut d, ox, oy, fx, fy);
        let mut segmentos = Vec::new();
        for _ in 0..rng.n(1, 12) {
            let (x, y) = (rng.f(-200.0, 200.0), rng.f(-200.0, 200.0));
            let (dx, dy) = (rng.f(-120.0, 120.0), rng.f(-120.0, 120.0));
            faz_linha(&mut d, x, y, x + dx, y + dy);
            segmentos.push(((x, y), (x + dx, y + dy)));
        }
        // Clique perto da ponta (fx, fy).
        let ctx = ctx();
        let r = estender(
            &mut d,
            Arestas::Todas,
            &[(alvo, p(fx - c * 0.5, fy - s * 0.5))],
            false,
            false,
            &ctx,
        );
        // A conta direta: o menor t > comp tal que o ponto do raio cai num segmento.
        let mut melhor: Option<f64> = None;
        for ((x0, y0), (x1, y1)) in &segmentos {
            let (rx, ry) = (x1 - x0, y1 - y0);
            let den = c * ry - s * rx;
            if den.abs() < 1e-12 {
                continue;
            }
            let (qx, qy) = (x0 - ox, y0 - oy);
            let t = (qx * ry - qy * rx) / den;
            let u = (qx * s - qy * c) / den;
            if t > comp + 1e-9 && (0.0..=1.0).contains(&u) && melhor.is_none_or(|m| t < m) {
                melhor = Some(t);
            }
        }
        match melhor {
            Some(t) => {
                assert!(
                    r.mudou,
                    "caso {caso}: devia estender até t={t}: {}",
                    r.mensagem()
                );
                let Forma2D::Linha(l) = &entidade(&d, alvo).forma else {
                    panic!()
                };
                let (ex, ey) = (ox + c * t, oy + s * t);
                assert!(
                    (l.fim.x - ex).abs() < 1e-6 && (l.fim.y - ey).abs() < 1e-6,
                    "caso {caso}: terminou em ({}, {}), esperado ({ex}, {ey})",
                    l.fim.x,
                    l.fim.y
                );
                estendidos += 1;
            }
            None => {
                assert!(!r.mudou, "caso {caso}: nada a alcançar e mudou");
                recusados += 1;
            }
        }
    }
    assert!(
        estendidos > 40 && recusados > 40,
        "{estendidos} / {recusados}"
    );
}
