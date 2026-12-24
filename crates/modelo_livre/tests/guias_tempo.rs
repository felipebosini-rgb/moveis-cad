//! Tempo das guias (medição, não é teste de regressão). Rodar em release, um de cada vez:
//! `cargo test --release -p modelo_livre --test guias_tempo -- --ignored --nocapture --test-threads=1`
//!
//! Modelo de 770 caixas (20.020 entidades, como o caso do 2D) com 199 guias de ponto e a 200ª sendo criada. Mede, pela
//! mediana de 5, a criação de uma linha-guia (o cálculo mais a porta). A captura por movimento é medida no crate do editor.

use std::time::{Duration, Instant};

use glam::DVec3;
use modelo_livre::ModeloLivre;
use modelo_livre::guias::{criar_linha_guia, criar_ponto_guia, guias};
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::{Id, Model};

fn caixa(x: f64, y: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    let base = vec![
        DVec3::new(x, y, 0.0),
        DVec3::new(x + w, y, 0.0),
        DVec3::new(x + w, y + d, 0.0),
        DVec3::new(x, y + d, 0.0),
    ];
    csg::prism(&base, DVec3::new(0.0, 0.0, h), None)
}

/// `n` caixas em grupo (0,6 x 0,4 x 0,72 m), 100 por coluna e 0,8 m entre colunas (a montagem de `tempo.rs`).
fn caixas(n: usize) -> Model {
    let mut molde = Model::default();
    csg::to_group(&mut molde, &caixa(0.0, 0.0, 0.6, 0.4, 0.72), "caixa").expect("caixa");
    let salto = molde.next_id + 1;
    let mut m = Model::default();
    for k in 0..n {
        let o = k as Id * salto;
        let d = DVec3::new((k % 100) as f64 * 0.8, (k / 100) as f64 * 0.5, 0.0);
        for (id, v) in &molde.vertices {
            let mut v = v.clone();
            v.p += d;
            v.group = v.group.map(|x| x + o);
            m.vertices.insert(id + o, v);
        }
        for (id, e) in &molde.edges {
            let mut e = e.clone();
            e.a += o;
            e.b += o;
            e.group = e.group.map(|x| x + o);
            m.edges.insert(id + o, e);
        }
        for (id, f) in &molde.faces {
            let mut f = f.clone();
            for v in f.outer.iter_mut() {
                *v += o;
            }
            for h in f.holes.iter_mut().flatten() {
                *h += o;
            }
            f.group = f.group.map(|x| x + o);
            m.faces.insert(id + o, f);
        }
        for (id, gr) in &molde.groups {
            m.groups.insert(id + o, gr.clone());
        }
        m.next_id = o + salto;
    }
    m
}

fn mediana(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

#[test]
#[ignore]
fn tempo_criar_linha_guia_com_200_guias_e_770_caixas() {
    let modelo = caixas(770);
    let (base, _) = ModeloLivre::de_model(modelo).expect("abre");
    let entidades = modelo_livre::contar_entidades(base.modelo());
    let mut m = base;
    for i in 0..199 {
        criar_ponto_guia(&mut m, DVec3::new(i as f64 * 0.001, 1.5, 0.0)).expect("guia");
    }
    assert_eq!(guias(m.modelo()).len(), 199);
    let mut tempos = Vec::new();
    for _ in 0..5 {
        let mut copia = m.clone();
        let t = Instant::now();
        criar_linha_guia(
            &mut copia,
            DVec3::new(0.2, 0.3, 0.4),
            DVec3::new(1.0, 0.0, 0.0),
        )
        .expect("cria");
        tempos.push(t.elapsed());
    }
    println!(
        "TEMPO criar_linha_guia (770 caixas, {entidades} entidades, 200ª guia): mediana {:?}",
        mediana(tempos)
    );
}
