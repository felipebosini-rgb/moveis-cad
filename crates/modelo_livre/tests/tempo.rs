//! Tempo da porta (medição, não é teste de regressão). Rodar em release, um de cada vez:
//! `cargo test --release -p modelo_livre --test tempo -- --ignored --nocapture --test-threads=1`
//!
//! Três modelos: 5 mil entidades (200 caixas) e 197 mil (7 600 caixas), com 22 níveis de componentes (uma colocação
//! por nível), e 197 mil com 19 níveis de duas colocações cada (cerca de 1 milhão de cópias). Mede, pela mediana de 5:
//! a porta inteira ao mover uma caixa, o clone, o núcleo sozinho e `verificar` (antes e depois).
//!
//! A montagem replica o molde de uma caixa (uma vez `to_group`, depois cópias com deslocamento de ids): a montagem por
//! `to_group` em cada caixa é quadrática e levava minutos.

use glam::{DMat4, DVec3};
use modelo_livre::{ModeloLivre, verificar};
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::{Definition, Id, Instance, Model};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn caixa(x: f64, y: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    let base = vec![
        DVec3::new(x, y, 0.0),
        DVec3::new(x + w, y, 0.0),
        DVec3::new(x + w, y + d, 0.0),
        DVec3::new(x, y + d, 0.0),
    ];
    csg::prism(&base, DVec3::new(0.0, 0.0, h), None)
}

/// `n` caixas em grupo (0,6 x 0,4 x 0,72 m), 100 por coluna e 0,8 m entre colunas. Devolve o modelo e o grupo de cada caixa.
fn caixas(n: usize) -> (Model, Vec<Id>) {
    let mut molde = Model::default();
    let g = csg::to_group(&mut molde, &caixa(0.0, 0.0, 0.6, 0.4, 0.72), "caixa").expect("caixa");
    // ids de uma cópia ficam todos abaixo de `salto`, então a cópia seguinte não toca nos da anterior
    let salto = molde.next_id + 1;
    let mut m = Model::default();
    let mut grupos = Vec::with_capacity(n);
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
        grupos.push(g + o);
        m.next_id = o + salto;
    }
    (m, grupos)
}

/// Um componente com `n` colocações do filho (n = 1 ou 2), na mesma origem.
fn nivel(filho: Option<Id>, n: usize) -> Model {
    let mut m = Model::default();
    if let Some(d) = filho {
        for k in 0..n {
            m.instances.insert(
                k as Id + 1,
                Instance {
                    def: d,
                    name: "p".into(),
                    transform: DMat4::from_translation(DVec3::new(0.001 * k as f64, 0.0, 0.0)),
                    tag: None,
                    hidden: false,
                    attrs: BTreeMap::new(),
                    parent: None,
                },
            );
        }
        m.next_id = n as Id;
    }
    m
}

fn com_componentes(m: &mut Model, niveis: usize, por_nivel: usize) {
    // ids novos a partir do contador (as caixas já ocupam os primeiros)
    let base = m.next_id;
    for k in 1..=niveis as Id {
        let model = if k == 1 {
            nivel(None, 1)
        } else {
            nivel(Some(base + k - 1), por_nivel)
        };
        m.definitions.insert(
            base + k,
            Definition {
                name: format!("nível {k}"),
                model: Arc::new(model),
                ..Default::default()
            },
        );
    }
    let topo = base + niveis as Id + 1;
    m.instances.insert(
        topo,
        Instance {
            def: base + niveis as Id,
            name: "topo".into(),
            transform: DMat4::IDENTITY,
            tag: None,
            hidden: false,
            attrs: BTreeMap::new(),
            parent: None,
        },
    );
    m.next_id = topo;
}

fn mediana(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn medir(nome: &str, livre: &mut ModeloLivre, grupo: Id) {
    let repeticoes = 5;
    let mut porta = Vec::new();
    let mut clone = Vec::new();
    let mut nucleo = Vec::new();
    let mut checar = Vec::new();
    for k in 0..repeticoes {
        let passo = DVec3::new(0.001 * (k as f64 + 1.0), 0.0, 0.0);
        let t = Instant::now();
        livre
            .operar_mantendo_solido(None, |m| m.translate(&[grupo], passo).map(|_| ()))
            .expect("a porta move a caixa");
        porta.push(t.elapsed());

        let t = Instant::now();
        let antes = livre.modelo().clone();
        clone.push(t.elapsed());

        let mut depois = antes.clone();
        let t = Instant::now();
        depois
            .translate(&[grupo], DVec3::new(0.0005, 0.0, 0.0))
            .expect("núcleo");
        nucleo.push(t.elapsed());

        let t = Instant::now();
        verificar(&antes, &depois).expect("verificar passa");
        checar.push(t.elapsed());
    }
    let entidades =
        livre.modelo().vertices.len() + livre.modelo().edges.len() + livre.modelo().faces.len();
    eprintln!("[{nome}] entidades (topo): {entidades}, mediana de {repeticoes}:");
    eprintln!(
        "[{nome}]   porta inteira (operar_mantendo_solido, mover uma caixa): {:?}",
        mediana(porta)
    );
    eprintln!("[{nome}]   clone do modelo: {:?}", mediana(clone));
    eprintln!(
        "[{nome}]   núcleo sozinho (translate): {:?}",
        mediana(nucleo)
    );
    eprintln!(
        "[{nome}]   verificar (antes e depois): {:?}",
        mediana(checar)
    );
}

#[test]
#[ignore]
fn tempo_da_porta_com_5_mil_entidades_e_22_niveis() {
    let (mut m, grupos) = caixas(200);
    com_componentes(&mut m, 22, 1);
    let mut livre = ModeloLivre::de_model(m).expect("o modelo abre").0;
    medir("5 mil, 22 níveis x1", &mut livre, grupos[100]);
}

#[test]
#[ignore]
fn tempo_da_porta_com_197_mil_entidades_e_22_niveis() {
    let (mut m, grupos) = caixas(7_600);
    com_componentes(&mut m, 22, 1);
    let mut livre = ModeloLivre::de_model(m).expect("o modelo abre").0;
    medir("197 mil, 22 níveis x1", &mut livre, grupos[3_800]);
}

#[test]
#[ignore]
fn tempo_da_porta_com_19_niveis_de_duas_copias() {
    let (mut m, grupos) = caixas(7_600);
    com_componentes(&mut m, 19, 2);
    let mut livre = ModeloLivre::de_model(m).expect("o modelo abre").0;
    medir("197 mil, 19 níveis x2", &mut livre, grupos[3_800]);
}
