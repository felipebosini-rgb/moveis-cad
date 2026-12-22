//! I4: as medidas de um modelo com muitas colocações não guardam todos os cantos ao mesmo tempo. Um alocador
//! que conta o pico de memória mede o que fica vivo durante `medidas_do_modelo_mm`. O alocador é global, então
//! este arquivo tem um teste só: os outros testes do crate rodam em outro binário e não somam na conta.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::{DMat4, DVec3};
use sketchcraft::model::{Definition, Face, Instance, Model};

/// Conta os bytes vivos e o pico deles.
struct Contador;

static VIVO: AtomicUsize = AtomicUsize::new(0);
static PICO: AtomicUsize = AtomicUsize::new(0);

fn somar(bytes: usize) {
    let vivo = VIVO.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PICO.fetch_max(vivo, Ordering::Relaxed);
}

// SAFETY: repassa cada pedido ao alocador do sistema e só soma os tamanhos.
unsafe impl GlobalAlloc for Contador {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            somar(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            somar(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) };
        VIVO.fetch_sub(layout.size(), Ordering::Relaxed);
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, novo: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, layout, novo) };
        if !q.is_null() {
            VIVO.fetch_sub(layout.size(), Ordering::Relaxed);
            somar(novo);
        }
        q
    }
}

#[global_allocator]
static GLOBAL: Contador = Contador;

const MIB: usize = 1024 * 1024;

/// Um anel de 200 cantos repetido em 200 faces (40 mil cantos por colocação), colocado `colocacoes` vezes com um
/// deslocamento de 10 mm em X. Cada colocação, montada no mundo, ocupa uns 960 KiB de pontos.
fn modelo_com_colocacoes(colocacoes: u32) -> modelo_livre::ModeloLivre {
    let mut m = Model::default();
    let n = 200usize;
    let anel: Vec<u32> = (0..n)
        .map(|i| {
            let t = i as f64 / n as f64 * TAU;
            m.vertex(DVec3::new(0.5 * t.cos(), 0.5 * t.sin(), 0.0))
        })
        .collect();
    m.next_id = 900_000;
    for _ in 0..200 {
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            Face {
                outer: anel.clone(),
                ..Default::default()
            },
        );
    }
    let mut raiz = Model {
        next_id: 500_000,
        ..Default::default()
    };
    raiz.next_id += 1;
    let def = raiz.next_id;
    raiz.definitions.insert(
        def,
        Definition {
            name: "Anel".into(),
            model: Arc::new(m),
            attrs: BTreeMap::new(),
            ..Default::default()
        },
    );
    for k in 0..colocacoes {
        raiz.next_id += 1;
        let id = raiz.next_id;
        raiz.instances.insert(
            id,
            Instance {
                def,
                name: format!("Anel {k}"),
                transform: DMat4::from_translation(DVec3::new(f64::from(k) * 0.01, 0.0, 0.0)),
                tag: None,
                hidden: false,
                attrs: BTreeMap::new(),
                parent: None,
            },
        );
    }
    modelo_livre::ModeloLivre::de_model(raiz)
        .expect("o modelo de prova abre")
        .0
}

/// Com 100 colocações, o pico das medidas tem de ficar perto de uma colocação só. Guardando todas, seriam uns 96 MiB.
#[test]
fn medidas_com_cem_colocacoes_nao_guardam_todos_os_cantos_ao_mesmo_tempo() {
    let modelo = modelo_com_colocacoes(100);
    let base = VIVO.load(Ordering::Relaxed);
    PICO.store(base, Ordering::Relaxed);

    let medidas = modelo_livre::medidas_do_modelo_mm(&modelo).expect("tem medidas");
    let pico = PICO.load(Ordering::Relaxed).saturating_sub(base);

    // X: o anel de 1000 mm mais os 990 mm de deslocamento; Y: 1000 mm; Z: 0.
    assert!((medidas[0] - 1990.0).abs() < 0.01, "{medidas:?}");
    assert!((medidas[1] - 1000.0).abs() < 0.01, "{medidas:?}");
    assert!(medidas[2].abs() < 0.01, "{medidas:?}");
    assert!(
        pico < 16 * MIB,
        "pico de {} KiB durante as medidas (orçamento: 16 MiB)",
        pico / 1024
    );
}
