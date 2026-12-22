//! Os testes de GPU da luz indireta (B2): o compute WGSL contra a CPU de referência do B1.
//!
//! - o **hash** é igual **bit a bit**;
//! - a **travessia** acha o mesmo triângulo (e o mesmo `t`, a poucos ulp) que a da CPU, nos raios
//!   hostis do B1 (origem nos planos das caixas, direções alinhadas aos eixos com `±0`, mirando
//!   vértices) e em raios aleatórios; dividida em dois bindings dá **exatamente** o mesmo;
//! - a **imagem** (modo do raio da câmera) bate com a da CPU **estatisticamente** (média por região
//!   dentro de uma tolerância derivada da variância, não pixel a pixel: `sin`, `cos`, `pow` e a
//!   contração em FMA diferem), com 0 amostras inválidas;
//! - o limite de binding baixo divide a BVH, e abaixo disso o envio devolve um erro (sem pânico e
//!   sem erro de validação).
//!
//! Sem adaptador cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha. O
//! dispositivo é aberto como o programa o abre (`vista3d::abertura`), com compute.

use std::sync::{Mutex, MutexGuard, OnceLock};

use vista3d::abertura::{DispositivoAberto, abrir_dispositivo};
use vista3d::exemplos::{
    camera_da_cozinha, camera_do_cornell, cornell_com_cubo_do_avesso, cornell_com_cubo_emissivo,
    cornell_de_teste, cornell_so_com_cores, cozinha_de_teste, opcoes_da_cozinha,
    opcoes_da_cozinha_noite, opcoes_do_cornell,
};
use vista3d::realista::QualidadeRealista;
use vista3d::realista::indireta::acumulador::{Acumulador, acumular};
use vista3d::realista::indireta::amostragem::{
    aleatorio, cosseno_no_hemisferio, hash, meio_vetor_ggx, pcg4d,
};
use vista3d::realista::indireta::gpu::{
    AcumuladorGpu, BvhNaGpu, CaminhoGpu, ConfigGpu, ErroDeEnvio, FontesNaGpu, LimitesDeEnvio,
    PASSADAS_POR_COMANDO, PlanoDeBindings, Primario,
};
use vista3d::realista::indireta::{
    Acerto, BvhPlana, ContextoDoCaminho, FontesDeLuz, OpcoesBvh, OpcoesCaminho, montar,
};
use vista3d::wgpu as wgpu_;
use vista3d::{CameraVista, CenaVista};

struct Contexto {
    aberto: DispositivoAberto,
    caminho: Option<CaminhoGpu>,
}

fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

fn contexto_unico() -> &'static Option<Contexto> {
    static C: OnceLock<Option<Contexto>> = OnceLock::new();
    C.get_or_init(|| {
        let instancia =
            wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
        let aberto = abrir_dispositivo(instancia, wgpu_::PowerPreference::LowPower).ok()?;
        let caminho = if aberto.decisao.indireta_disponivel() {
            match CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila) {
                Ok(c) => Some(c),
                Err(e) => {
                    eprintln!("ERRO ao criar o caminho de luz na GPU: {e}");
                    None
                }
            }
        } else {
            eprintln!("sem indireta: {:?}", aberto.decisao.sem_indireta);
            None
        };
        Some(Contexto { aberto, caminho })
    })
}

fn trava() -> MutexGuard<'static, ()> {
    static T: Mutex<()> = Mutex::new(());
    T.lock().unwrap_or_else(|e| e.into_inner())
}

/// O contexto de GPU com compute, ou `None` (o teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1`,
/// falha).
macro_rules! precisa_de_compute {
    () => {{
        let guarda = trava();
        match contexto_unico() {
            Some(Contexto {
                aberto,
                caminho: Some(caminho),
            }) => (guarda, aberto, caminho),
            _ => {
                if exigir_gpu() {
                    panic!("sem GPU com compute, e AXIORDOS_EXIGIR_GPU=1 pede uma");
                }
                eprintln!("AVISO: sem adaptador com compute; teste de GPU ignorado");
                return;
            }
        }
    }};
}

struct Lcg(u64);

impl Lcg {
    fn proximo(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.proximo()
    }

    fn u32(&mut self) -> u32 {
        (self.proximo() * 4_294_967_296.0) as u32
    }
}

fn opcoes_bvh() -> OpcoesBvh {
    OpcoesBvh {
        tolerancia_de_nivel_mm: None,
        ..OpcoesBvh::default()
    }
}

// ---------------------------------------------------------------------------------------------
// Hash, amostragem e céu
// ---------------------------------------------------------------------------------------------

#[test]
fn o_hash_da_gpu_e_igual_ao_da_cpu_bit_a_bit() {
    let (_g, _aberto, caminho) = precisa_de_compute!();
    let mut entradas: Vec<[u32; 4]> = vec![
        [0, 0, 0, 0],
        [1, 2, 3, 4],
        [1, 0, 0, 0],
        [0, 1, 0, 0],
        [1919 + 1080 * 1920, 63, 3, 10],
        [u32::MAX, u32::MAX, u32::MAX, u32::MAX],
        [0x8000_0000, 0x7fff_ffff, 1, 0xffff_0000],
    ];
    let mut r = Lcg(7);
    // Os pixels do 1080p, as amostras, os rebatimentos e as dimensões que o caminho usa.
    for _ in 0..50_000 {
        entradas.push([
            r.u32() % (1920 * 1080),
            r.u32() % 2048,
            r.u32() % 10,
            r.u32() % 11,
        ]);
    }
    // E entradas inteiras aleatórias de 32 bits.
    for _ in 0..50_000 {
        entradas.push([r.u32(), r.u32(), r.u32(), r.u32()]);
    }
    let gpu = caminho.executar_hash(&entradas).expect("hash na GPU");
    assert_eq!(gpu.len(), entradas.len());
    let mut diferentes = 0;
    for (e, (h, bits)) in entradas.iter().zip(&gpu) {
        let cpu = pcg4d(*e);
        let u = aleatorio(e[0], e[1], e[2], e[3]);
        if cpu != *h || u.to_bits() != *bits || hash(e[0], e[1], e[2], e[3]) != h[0] {
            diferentes += 1;
            if diferentes <= 3 {
                eprintln!(
                    "entrada {e:?}: cpu {cpu:x?} gpu {h:x?} ({:x} contra {:x})",
                    u.to_bits(),
                    bits
                );
            }
        }
    }
    assert_eq!(diferentes, 0, "o hash da GPU tem de ser idêntico ao da CPU");
    // Os valores fixados em `amostragem.rs`.
    assert_eq!(
        gpu[0].0,
        [0x0f02_f829, 0x2d56_8769, 0x32b0_c43b, 0xd325_48ea]
    );
    assert_eq!(
        gpu[1].0,
        [0x3622_cd16, 0xf114_71d8, 0xe110_9b3f, 0x02b9_4c2f]
    );
}

/// Um `t` de origem sobre o plano do triângulo é a diferença de números grandes (coordenadas de
/// milhares de mm): o erro absoluto de `f32` chega a ~1e-4 mm, mesmo com poucos ulps relativos.
const TOLERANCIA_ABSOLUTA_DE_T: f32 = 3e-4;

/// O acerto está a menos de 3e-5 de uma aresta (coordenadas baricêntricas): para o raio mirado
/// num vértice ou numa aresta, `f32` e a contração em FMA decidem de que lado ele cai. (2e-5 até o
/// B3b; com o vidro do forno na BVH, triângulos pequenos vistos de longe deram um raio a 2,1e-5.)
fn na_borda(u: f32, v: f32) -> bool {
    u.min(v).min(1.0 - u - v) <= 3e-5
}

fn ulp_de(x: f32) -> f32 {
    x.abs().next_up() - x.abs()
}

fn proximo_ulp(a: f32, b: f32, ulps: u32) -> bool {
    if a == b {
        return true;
    }
    let (x, y) = (a.to_bits() as i64, b.to_bits() as i64);
    (a.is_sign_negative() == b.is_sign_negative()) && (x - y).unsigned_abs() <= u64::from(ulps)
}

#[test]
fn a_base_ortonormal_e_as_direcoes_sorteadas_conferem_com_a_cpu() {
    let (_g, _aberto, caminho) = precisa_de_compute!();
    // Normais em todos os octantes, nos eixos, com -0.0 (a parede vertical, conforme o enrolamento
    // do triângulo) e z negativo.
    let mut normais: Vec<[f32; 3]> = vec![
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
        [1.0, -0.0, -0.0],
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, -0.0],
        [-0.0, 1.0, 0.0],
        [0.6, 0.0, -0.8],
        [0.0, 0.6, 0.8],
    ];
    let mut r = Lcg(11);
    for _ in 0..2000 {
        let v = [
            r.entre(-1.0, 1.0) as f32,
            r.entre(-1.0, 1.0) as f32,
            r.entre(-1.0, 1.0) as f32,
        ];
        let c = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
        normais.push([v[0] / c, v[1] / c, v[2] / c]);
    }
    let entradas: Vec<([f32; 3], [f32; 3])> = normais
        .iter()
        .map(|n| {
            (
                *n,
                [
                    r.proximo() as f32,
                    r.proximo() as f32,
                    [0.002f32, 0.05, 0.25, 0.8][r.u32() as usize % 4],
                ],
            )
        })
        .collect();
    let gpu = caminho.executar_amostragem(&entradas).expect("GPU");
    let mut pior = 0.0f32;
    for ((n, q), g) in entradas.iter().zip(&gpu) {
        // O resultado completo do sorteio usa a base inteira (os dois eixos e a normal).
        let cpu_cos = cpu_no_espaco_tangente(cosseno_no_hemisferio(q[0], q[1]), *n);
        let cpu_ggx = meio_vetor_ggx(*n, q[2], q[0], q[1]);
        for e in 0..3 {
            pior = pior
                .max((g[2][e] - cpu_cos[e]).abs())
                .max((g[3][e] - cpu_ggx[e]).abs());
        }
        // A base da GPU é ortonormal.
        let (t, b) = (g[0], g[1]);
        let d = |a: [f32; 3], c: [f32; 3]| a[0] * c[0] + a[1] * c[1] + a[2] * c[2];
        assert!(
            (d(t, t) - 1.0).abs() < 1e-4 && (d(b, b) - 1.0).abs() < 1e-4,
            "{n:?}"
        );
        assert!(d(t, b).abs() < 1e-4 && d(t, *n).abs() < 1e-4 && d(b, *n).abs() < 1e-4);
    }
    // A mesma base (mesmo ramo do `n.z >= 0`): as direções coincidem a poucos ulps do `sin`/`cos`.
    assert!(pior < 2e-4, "a direção sorteada difere da CPU em {pior}");
}

/// A base ortonormal da CPU (a mesma conta de `vetor::base_ortonormal`, que não é pública) aplicada
/// a `v`. Reescrita aqui só para a comparação; o teste de `-0.0` está nas entradas.
fn cpu_no_espaco_tangente(v: [f32; 3], n: [f32; 3]) -> [f32; 3] {
    let sinal = if n[2] >= 0.0 { 1.0f32 } else { -1.0 };
    let a = -1.0 / (sinal + n[2]);
    let b = n[0] * n[1] * a;
    let t = [1.0 + sinal * n[0] * n[0] * a, sinal * b, -sinal * n[0]];
    let bb = [b, sinal + n[1] * n[1] * a, -n[1]];
    [
        t[0] * v[0] + bb[0] * v[1] + n[0] * v[2],
        t[1] * v[0] + bb[1] * v[1] + n[1] * v[2],
        t[2] * v[0] + bb[2] * v[1] + n[2] * v[2],
    ]
}

#[test]
fn o_ceu_bilinear_da_gpu_confere_com_o_da_cpu() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let cena = cozinha_de_teste();
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(
        &opcoes_da_cozinha(10.0, QualidadeRealista::navegacao()),
        bvh.origem,
        512,
    );
    let na_gpu = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    let mut r = Lcg(5);
    let mut dirs: Vec<[f32; 3]> = vec![
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
        [-1.0, 1e-7, 0.0],
    ];
    for _ in 0..4000 {
        let v = [
            r.entre(-1.0, 1.0) as f32,
            r.entre(-1.0, 1.0) as f32,
            r.entre(-1.0, 1.0) as f32,
        ];
        let c = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
        dirs.push([v[0] / c, v[1] / c, v[2] / c]);
    }
    let gpu = caminho.executar_ceu(&na_gpu, &dirs).expect("GPU");
    let mut erros: Vec<f32> = Vec::new();
    for (d, g) in dirs.iter().zip(&gpu) {
        let c = fontes.ceu.amostrar(*d);
        let mut pior = 0.0f32;
        for e in 0..3 {
            pior = pior.max((g[e] - c[e]).abs() / c[e].abs().max(1.0));
        }
        erros.push(pior);
    }
    erros.sort_by(f32::total_cmp);
    let (p50, p99, maximo) = (
        erros[erros.len() / 2],
        erros[erros.len() * 99 / 100],
        erros[erros.len() - 1],
    );
    eprintln!("céu GPU contra CPU: mediana {p50:.2e}, p99 {p99:.2e}, máximo {maximo:.2e}");
    // `atan2` e `asin` de 32 bits (a CPU os faz em `f64`) deslocam `u, v` de ~1e-6 de um texel; só
    // perto do disco do sol, onde a tabela muda por um fator de dezenas de um texel ao vizinho,
    // isso vira um erro de percentuais.
    assert!(
        p50 < 1e-4 && p99 < 5e-3 && maximo < 5e-2,
        "o céu da GPU difere da CPU"
    );
}

// ---------------------------------------------------------------------------------------------
// Travessia
// ---------------------------------------------------------------------------------------------

/// Um acerto que a geometria exata em `f64` não confirma (ver `tests/indireta.rs`).
fn na_folga(bvh: &BvhPlana, tri: u32, o: [f32; 3], d: [f32; 3], t_max: f32) -> bool {
    let v = |x: [f32; 3]| x.map(f64::from);
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cruz = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let ponto = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let t = &bvh.triangulos[tri as usize];
    let (v0, e1, e2) = (v(t.v0), v(t.e1), v(t.e2));
    let (o, d) = (v(o), v(d));
    let p = cruz(d, e2);
    let det = ponto(e1, p);
    if det == 0.0 {
        return true;
    }
    let s = sub(o, v0);
    let u = ponto(s, p) / det;
    let q = cruz(s, e1);
    let w = ponto(d, q) / det;
    let tt = ponto(e2, q) / det;
    if u < 0.0 || w < 0.0 || u + w > 1.0 {
        return true;
    }
    let n = cruz(e1, e2);
    let cos = (ponto(d, n) / ponto(n, n).sqrt()).abs() / ponto(d, d).sqrt();
    let t_max = f64::from(t_max);
    tt > t_max && tt - t_max <= 1e-6 * tt / cos.max(1e-9)
}

struct Raio {
    o: [f32; 3],
    d: [f32; 3],
    t_max: f32,
    qualquer: bool,
}

/// Compara a travessia da GPU com a da CPU (e a da força bruta, para saber quem erra em `f64`).
/// Devolve as divergências reais.
fn conferir_travessia(
    caminho: &CaminhoGpu,
    na_gpu: &BvhNaGpu,
    bvh: &BvhPlana,
    raios: &[Raio],
) -> (Vec<String>, usize) {
    let entrada: Vec<_> = raios
        .iter()
        .map(|r| (r.o, r.d, r.t_max, r.qualquer))
        .collect();
    let gpu = caminho.executar_raios(na_gpu, &entrada).expect("GPU");
    let mut ruins = Vec::new();
    let mut acertos = 0;
    for (r, g) in raios.iter().zip(&gpu) {
        let cpu: Option<Acerto> = bvh.interseccao(r.o, r.d, r.t_max);
        if r.qualquer {
            let cpu_oc = bvh.ocluido(r.o, r.d, r.t_max);
            let gpu_oc = g.triangulo.is_some();
            if cpu_oc != gpu_oc {
                let colado = |t: f32| {
                    (t - r.t_max).abs() <= 8.0 * ulp_de(r.t_max) + TOLERANCIA_ABSOLUTA_DE_T
                };
                let fora = match (cpu, g.triangulo) {
                    (Some(a), _) if colado(a.t) || na_borda(a.u, a.v) => true,
                    (_, Some(_)) if colado(g.t) || na_borda(g.u, g.v) => true,
                    (Some(a), _) => na_folga(bvh, a.triangulo, r.o, r.d, r.t_max),
                    (None, Some(t)) => na_folga(bvh, t, r.o, r.d, r.t_max),
                    _ => false,
                };
                if !fora {
                    ruins.push(format!(
                        "sombra o={:?} d={:?} t_max={}: cpu {cpu_oc} gpu {gpu_oc}",
                        r.o, r.d, r.t_max
                    ));
                }
            }
            continue;
        }
        // Com `t_max` a poucos ulps do acerto, o `t` de uma e de outra (divisões e FMA) cai de lados
        // diferentes: não é defeito da travessia.
        let colado =
            |t: f32| (t - r.t_max).abs() <= 8.0 * ulp_de(r.t_max) + TOLERANCIA_ABSOLUTA_DE_T;
        let ok = match (cpu, g.triangulo) {
            (Some(a), _) if colado(a.t) || na_borda(a.u, a.v) => true,
            (_, Some(_)) if colado(g.t) || na_borda(g.u, g.v) => true,
            (None, None) => true,
            (Some(a), Some(t)) => {
                a.triangulo == t && proximo_ulp(a.t, g.t, 8)
                    // Outro triângulo à mesma distância (aresta compartilhada).
                    || ((a.t - g.t).abs() <= 1e-5 * a.t.max(1.0))
                    || na_folga(bvh, a.triangulo, r.o, r.d, r.t_max)
                    || na_folga(bvh, t, r.o, r.d, r.t_max)
            }
            (Some(a), None) => na_folga(bvh, a.triangulo, r.o, r.d, r.t_max),
            (None, Some(t)) => na_folga(bvh, t, r.o, r.d, r.t_max),
        };
        if cpu.is_some() {
            acertos += 1;
        }
        if !ok {
            ruins.push(format!(
                "o={:?} d={:?} t_max={}: cpu {cpu:?} gpu {g:?}",
                r.o, r.d, r.t_max
            ));
        }
    }
    (ruins, acertos)
}

/// Os raios hostis do B1 (origem nos planos das caixas, direções alinhadas aos eixos com `±0`,
/// mirando vértices) mais `t_max` no acerto, 1 ulp acima e 1e-5 acima.
fn raios_hostis(bvh: &BvhPlana, quantidade: usize, semente: u64) -> Vec<Raio> {
    let eixos: [[f32; 3]; 12] = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
        [1.0, -0.0, -0.0],
        [-0.0, -1.0, 0.0],
        [-0.0, -0.0, -1.0],
        [1e-20, 0.0, 1.0],
        [-1e-38, 1.0, -1e-30],
        [0.707_106_77, 0.707_106_77, 0.0],
    ];
    let vertices: Vec<[f32; 3]> = (0..bvh.triangulos.len() as u32)
        .flat_map(|i| bvh.vertices(i))
        .collect();
    let (mn, mx) = (bvh.para_a_bvh(bvh.caixa.min), bvh.para_a_bvh(bvh.caixa.max));
    let mut r = Lcg(semente);
    let dentro = |r: &mut Lcg| -> [f32; 3] {
        std::array::from_fn(|e| r.entre(f64::from(mn[e]), f64::from(mx[e])) as f32)
    };
    let sorteio_de = |r: &mut Lcg, n: usize| ((r.proximo() * n as f64) as usize).min(n - 1);
    let mut raios = Vec::new();
    for _ in 0..quantidade {
        let tipo = sorteio_de(&mut r, 5);
        let mut o = dentro(&mut r);
        let d: [f32; 3];
        match tipo {
            0 => {
                let v = vertices[sorteio_de(&mut r, vertices.len())];
                let w = [v[0] - o[0], v[1] - o[1], v[2] - o[2]];
                let c = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
                if c < 1e-3 {
                    continue;
                }
                d = [w[0] / c, w[1] / c, w[2] / c];
            }
            1 | 2 => {
                let p = vertices[sorteio_de(&mut r, vertices.len())];
                let e = sorteio_de(&mut r, 3);
                o[e] = p[e];
                if tipo == 2 {
                    let e2 = (e + 1 + sorteio_de(&mut r, 2)) % 3;
                    o[e2] = p[e2];
                }
                d = eixos[sorteio_de(&mut r, eixos.len())];
            }
            3 => {
                o = vertices[sorteio_de(&mut r, vertices.len())];
                let v = [
                    r.entre(-1.0, 1.0) as f32,
                    r.entre(-1.0, 1.0) as f32,
                    r.entre(-1.0, 1.0) as f32,
                ];
                let c = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
                d = [v[0] / c, v[1] / c, v[2] / c];
            }
            _ => d = eixos[sorteio_de(&mut r, eixos.len())],
        }
        raios.push(Raio {
            o,
            d,
            t_max: 1e30,
            qualquer: false,
        });
        if let Some(b) = bvh.forca_bruta(o, d, 1e30) {
            for t_max in [b.t, b.t.next_up(), b.t * (1.0 + 1e-5)] {
                raios.push(Raio {
                    o,
                    d,
                    t_max,
                    qualquer: false,
                });
                raios.push(Raio {
                    o,
                    d,
                    t_max,
                    qualquer: true,
                });
            }
        }
    }
    raios
}

fn travessia_de(cena: &CenaVista, nome: &str, limites: Option<LimitesDeEnvio>) {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let bvh = montar(cena, None, &opcoes_bvh()).expect("monta");
    let limites = limites.unwrap_or_else(|| LimitesDeEnvio::do_dispositivo(&aberto.dispositivo));
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe");
    let raios = raios_hostis(&bvh, 6000, 42);
    let (ruins, acertos) = conferir_travessia(caminho, &na_gpu, &bvh, &raios);
    assert!(
        ruins.is_empty(),
        "{nome} ({:?}): {} divergências em {} raios, por exemplo\n{}",
        na_gpu.plano,
        ruins.len(),
        raios.len(),
        ruins.iter().take(4).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(acertos > 1500, "{nome}: só {acertos} acertos");
}

#[test]
fn a_travessia_da_gpu_confere_com_a_cpu_nos_raios_hostis_da_cozinha() {
    travessia_de(&cozinha_de_teste(), "cozinha", None);
}

#[test]
fn a_travessia_da_gpu_confere_com_a_cpu_nos_raios_hostis_do_cornell() {
    travessia_de(&cornell_de_teste(), "cornell", None);
}

#[test]
fn a_travessia_dividida_em_dois_bindings_da_o_mesmo_que_a_inteira() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let cena = cozinha_de_teste();
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let inteira = BvhNaGpu::enviar(
        &aberto.dispositivo,
        &bvh,
        LimitesDeEnvio::do_dispositivo(&aberto.dispositivo),
    )
    .expect("cabe");
    assert_eq!(inteira.plano, PlanoDeBindings::Inteiro);
    // 800 triângulos por binding (38 400 bytes): os 1488 da cozinha ficam em dois, e os 983 nós
    // (31 456 bytes) ainda cabem.
    let pequeno = LimitesDeEnvio {
        binding: 800 * 48,
        buffer: 1 << 30,
    };
    let dividida = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, pequeno).expect("cabe em dois");
    assert_eq!(dividida.plano, PlanoDeBindings::Dividido { n_a: 800 });
    assert_eq!(dividida.n_a, 800);
    let raios = raios_hostis(&bvh, 3000, 9);
    let entrada: Vec<_> = raios
        .iter()
        .map(|r| (r.o, r.d, r.t_max, r.qualquer))
        .collect();
    let a = caminho.executar_raios(&inteira, &entrada).expect("GPU");
    let b = caminho.executar_raios(&dividida, &entrada).expect("GPU");
    assert_eq!(
        a, b,
        "dividir os triângulos em dois bindings não muda nenhum acerto"
    );
    assert!(a.iter().filter(|r| r.triangulo.is_some()).count() > 1000);
    // Os acertos nos dois lados da divisão existem (o segundo binding é de fato lido).
    assert!(
        a.iter()
            .any(|r| r.triangulo.is_some_and(|t| t >= dividida.n_a))
    );
}

#[test]
fn abaixo_do_que_cabe_em_dois_bindings_o_envio_recusa_sem_panico_nem_validacao() {
    let (_g, aberto, _caminho) = precisa_de_compute!();
    let cena = cozinha_de_teste();
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    // 500 triângulos por binding: 1488 não cabem em dois, e os nós (31 456 B) passam de 24 000 B.
    let minusculo = LimitesDeEnvio {
        binding: 500 * 48,
        buffer: 1 << 30,
    };
    match BvhNaGpu::enviar(&aberto.dispositivo, &bvh, minusculo) {
        Err(ErroDeEnvio::NaoCabe { necessario, limite }) => {
            assert_eq!(limite, 500 * 48);
            assert!(necessario > limite);
        }
        Ok(_) => panic!("não deveria caber"),
        Err(e) => panic!("erro inesperado: {e}"),
    }
    // Só os triângulos passam de dois bindings (os nós cabem): também recusa.
    let so_triangulos = LimitesDeEnvio {
        binding: 1000 * 32,
        buffer: 1 << 30,
    };
    assert!(matches!(
        BvhNaGpu::enviar(&aberto.dispositivo, &bvh, so_triangulos),
        Err(ErroDeEnvio::NaoCabe { .. })
    ));
    // O acumulador grande demais para o binding também recusa.
    assert!(matches!(
        AcumuladorGpu::novo(
            &aberto.dispositivo,
            256,
            256,
            LimitesDeEnvio {
                binding: 1 << 20,
                buffer: 1 << 30
            }
        ),
        Err(ErroDeEnvio::NaoCabe { .. })
    ));
}

#[test]
fn buffers_que_a_placa_recusa_viram_erro_e_nao_panico() {
    // A4: o handler padrão do wgpu para erro fora de escopo é `panic!`. Um acumulador maior que o
    // `max_buffer_size` REAL do dispositivo (os `LimitesDeEnvio` aqui mentem, como se o binding
    // negociado fosse enorme) é um erro de validação do wgpu: tem de voltar como `Recusado`.
    let (_g, aberto, _caminho) = precisa_de_compute!();
    let maximo = aberto.dispositivo.limits().max_buffer_size;
    let lado = ((maximo / 24) as f64).sqrt() as u32 + 64;
    if lado
        > aberto
            .dispositivo
            .limits()
            .max_texture_dimension_2d
            .max(1 << 20)
    {
        return;
    }
    let mentindo = LimitesDeEnvio {
        binding: u64::MAX / 2,
        buffer: u64::MAX / 2,
    };
    match AcumuladorGpu::novo(&aberto.dispositivo, lado, lado, mentindo) {
        Err(ErroDeEnvio::Recusado(m)) => eprintln!("recusado, como esperado: {m}"),
        Err(e) => panic!("erro de outro tipo: {e}"),
        Ok(_) => panic!("o buffer acima do max_buffer_size foi aceito"),
    }
    // A BVH num dispositivo cujo buffer máximo declarado é maior que o real: idem.
    let cena = cozinha_de_teste();
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let pequeno = vista3d::realista::indireta::gpu::LimitesDeEnvio {
        binding: u64::MAX / 2,
        buffer: u64::MAX / 2,
    };
    // Cabe de verdade: o envio funciona e o dispositivo continua usável depois da recusa acima.
    assert!(BvhNaGpu::enviar(&aberto.dispositivo, &bvh, pequeno).is_ok());
}

#[test]
fn os_pipelines_das_entradas_de_teste_so_sao_compilados_sob_demanda() {
    // A4: em produção só o pipeline principal é criado (menos custo de compilação no backend e
    // menos superfície de falha: o FXC/DXC compilava as 5 entradas a cada abertura).
    let (_g, aberto, caminho) = precisa_de_compute!();
    let novo = CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila).expect("pipeline");
    assert_eq!(novo.pipelines_de_teste_compilados(), 0);
    novo.executar_hash(&[[1, 2, 3, 4]]).expect("hash");
    assert_eq!(novo.pipelines_de_teste_compilados(), 1);
    // Pedir a mesma entrada de novo reaproveita o pipeline.
    novo.executar_hash(&[[5, 6, 7, 8]]).expect("hash");
    assert_eq!(novo.pipelines_de_teste_compilados(), 1);
    novo.executar_ceu(
        &FontesNaGpu::enviar(
            &aberto.dispositivo,
            &FontesDeLuz::de_opcoes(
                &opcoes_do_cornell(QualidadeRealista::navegacao()),
                [0.0; 3],
                512,
            ),
        )
        .expect("fontes"),
        &[[0.0, 0.0, 1.0]],
    )
    .expect("céu");
    assert_eq!(novo.pipelines_de_teste_compilados(), 2);
    // O contexto compartilhado dos outros testes usa as mesmas entradas.
    let _ = caminho;
}

#[test]
fn as_luzes_acima_do_teto_da_gpu_sao_contadas() {
    // M4: a GPU enxerga até 1024 luzes; as outras ficam de fora e quem chama avisa.
    let (_g, aberto, _caminho) = precisa_de_compute!();
    let mut fontes = FontesDeLuz::de_opcoes(
        &opcoes_do_cornell(QualidadeRealista::navegacao()),
        [0.0; 3],
        512,
    );
    let luz = fontes.luzes[0];
    fontes.luzes = vec![luz; 1030];
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    assert_eq!(
        f.n_luzes as usize,
        vista3d::realista::indireta::gpu::LUZES_MAXIMAS_NA_GPU
    );
    assert_eq!(f.luzes_cortadas, 6);
    let poucas = FontesDeLuz::de_opcoes(
        &opcoes_do_cornell(QualidadeRealista::navegacao()),
        [0.0; 3],
        512,
    );
    assert_eq!(
        FontesNaGpu::enviar(&aberto.dispositivo, &poucas)
            .expect("fontes")
            .luzes_cortadas,
        0
    );
}

// ---------------------------------------------------------------------------------------------
// A imagem: GPU × CPU, estatisticamente
// ---------------------------------------------------------------------------------------------

struct Cenario {
    nome: &'static str,
    cena: CenaVista,
    camera: CameraVista,
    opcoes: vista3d::OpcoesRealista,
}

fn cozinha() -> Cenario {
    Cenario {
        nome: "cozinha",
        cena: cozinha_de_teste(),
        camera: camera_da_cozinha(),
        opcoes: opcoes_da_cozinha(10.0, QualidadeRealista::navegacao()),
    }
}

/// A cozinha à noite: sem sol, só as três luzes artificiais (fita e spots), o caso em que a escolha
/// da luz (as duas passadas e o `1/p`) é o que carrega a imagem.
fn cozinha_noite() -> Cenario {
    Cenario {
        nome: "cozinha à noite",
        cena: cozinha_de_teste(),
        camera: camera_da_cozinha(),
        opcoes: opcoes_da_cozinha_noite(QualidadeRealista::navegacao()),
    }
}

fn cornell() -> Cenario {
    Cenario {
        nome: "cornell",
        cena: cornell_de_teste(),
        camera: camera_do_cornell(),
        opcoes: opcoes_do_cornell(QualidadeRealista::navegacao()),
    }
}

const L: u32 = 64;
const A: u32 = 48;

/// A média da CPU por pixel (RGB) para as amostras `[inicio, inicio + n)`: roda `inicio + n`
/// amostras e tira a soma das primeiras (a CPU soma pixel a pixel na mesma ordem das amostras).
struct ImagensCpu {
    indireta: Vec<[f32; 3]>,
    ceu: Vec<[f32; 3]>,
}

fn cpu_amostras(ctx: &ContextoDoCaminho<'_>, n: u32) -> ImagensCpu {
    let mut acc = Acumulador::novo(L, A, false);
    acumular(ctx, &mut acc, n, 0, &|| false);
    assert_eq!(acc.amostras_invalidas(), 0);
    ImagensCpu {
        indireta: acc.imagem_indireta(),
        ceu: acc.imagem_ceu_visivel(),
    }
}

/// Compara duas médias de imagem (GPU contra CPU) com o ruído medido: `ruido` é a diferença entre
/// duas execuções **independentes** da CPU (sorteios diferentes), cujo desvio dá o erro padrão da
/// diferença de duas médias. `k` desvios por bloco; o conjunto inteiro tem tolerância bem menor.
fn comparar_estatisticamente(
    nome: &str,
    gpu: &[[f32; 3]],
    cpu: &[[f32; 3]],
    ruido: &[[f32; 3]],
    lado: u32,
) {
    let (bx, by) = (L / lado, A / lado);
    let n = (lado * lado) as usize;
    let mut maior = 0.0f64;
    let mut soma_gpu = [0.0f64; 3];
    let mut soma_cpu = [0.0f64; 3];
    for b in 0..(bx * by) {
        let (x0, y0) = ((b % bx) * lado, (b / bx) * lado);
        let mut dif = [0.0f64; 3];
        let mut var = [0.0f64; 3];
        let mut cpu_do_bloco = [0.0f64; 3];
        for y in y0..y0 + lado {
            for x in x0..x0 + lado {
                let i = (y * L + x) as usize;
                for c in 0..3 {
                    dif[c] += f64::from(gpu[i][c]) - f64::from(cpu[i][c]);
                    // Var(gpu - cpu) ≈ Var(cpu_a - cpu_b) = d²: o quadrado da diferença das duas
                    // execuções independentes é a estimativa (ruidosa) da variância dela.
                    var[c] += f64::from(ruido[i][c]).powi(2);
                    cpu_do_bloco[c] += f64::from(cpu[i][c]);
                    soma_gpu[c] += f64::from(gpu[i][c]);
                    soma_cpu[c] += f64::from(cpu[i][c]);
                }
            }
        }
        for c in 0..3 {
            // Erro padrão da média do bloco: sqrt(Σ var) / n.
            let ep = var[c].sqrt() / n as f64;
            // Piso: 0,3 % do brilho do bloco (o ruído estimado de um bloco quase escuro é ~0).
            let piso = 1e-3 + 0.003 * (cpu_do_bloco[c] / n as f64).abs();
            let limite = 5.0 * ep + piso;
            let d = (dif[c] / n as f64).abs();
            maior = maior.max(d / limite.max(1e-12));
            assert!(
                d <= limite,
                "{nome}: bloco {b} canal {c}: |gpu - cpu| = {d} > {limite} (erro padrão {ep})"
            );
        }
    }
    // A imagem inteira: tolerância de 2 % (acima do que o ruído deixa) e abaixo de qualquer erro de
    // fator ou de termo que falte.
    let total = f64::from(L * A);
    for c in 0..3 {
        let m_gpu = soma_gpu[c] / total;
        let m_cpu = soma_cpu[c] / total;
        let rel = (m_gpu - m_cpu).abs() / m_cpu.abs().max(1e-3);
        assert!(
            rel < 0.02,
            "{nome}: média da imagem, canal {c}: gpu {m_gpu} contra cpu {m_cpu} ({:.2} %)",
            rel * 100.0
        );
    }
    eprintln!("{nome}: maior desvio por bloco = {maior:.2} do limite");
}

fn imagem_da_gpu(
    caminho: &CaminhoGpu,
    aberto: &DispositivoAberto,
    bvh: &BvhPlana,
    fontes: &FontesDeLuz,
    camera: &CameraVista,
    amostras: u32,
    limites: Option<LimitesDeEnvio>,
) -> vista3d::realista::indireta::gpu::LeituraDoAcumulador {
    imagem_da_gpu_com(
        caminho,
        aberto,
        (bvh, fontes, camera),
        amostras,
        limites,
        OpcoesCaminho::default(),
    )
}

fn imagem_da_gpu_com(
    caminho: &CaminhoGpu,
    aberto: &DispositivoAberto,
    (bvh, fontes, camera): (&BvhPlana, &FontesDeLuz, &CameraVista),
    amostras: u32,
    limites: Option<LimitesDeEnvio>,
    opcoes: OpcoesCaminho,
) -> vista3d::realista::indireta::gpu::LeituraDoAcumulador {
    let limites = limites.unwrap_or_else(|| LimitesDeEnvio::do_dispositivo(&aberto.dispositivo));
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, bvh, limites).expect("cabe");
    let f = FontesNaGpu::enviar(&aberto.dispositivo, fontes).expect("fontes");
    let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe");
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes,
        demodular: false,
    };
    caminho
        .acumular(
            &na_gpu,
            &f,
            &mut acc,
            &cfg,
            &Primario::Camera(camera),
            amostras,
        )
        .expect("acumula");
    acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê")
}

fn estatistica(cen: &Cenario) {
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    estatistica_com(cen.nome, &bvh, &fontes, &cen.camera);
}

/// A imagem da GPU contra a da CPU para uma BVH, fontes e câmera dadas (ver `estatistica`).
fn estatistica_com(nome: &str, bvh: &BvhPlana, fontes: &FontesDeLuz, camera: &CameraVista) {
    estatistica_com_opcoes(nome, bvh, fontes, camera, OpcoesCaminho::default());
}

/// Como [`estatistica_com`], com as opções do caminho dadas (as mesmas na CPU e na GPU).
fn estatistica_com_opcoes(
    nome: &str,
    bvh: &BvhPlana,
    fontes: &FontesDeLuz,
    camera: &CameraVista,
    opcoes: OpcoesCaminho,
) {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let ctx = ContextoDoCaminho::novo(bvh, fontes, camera, L, A, opcoes).expect("câmera");
    const N: u32 = 96;
    let cpu_a = cpu_amostras(&ctx, N);
    // Uma segunda execução independente da CPU: as amostras N..2N (mesmos pixels, outros sorteios).
    let cpu_ab = cpu_amostras(&ctx, 2 * N);
    let gpu = imagem_da_gpu_com(caminho, aberto, (bvh, fontes, camera), N, None, opcoes);
    assert_eq!(gpu.invalidas, 0, "{nome}: amostras inválidas");
    // cpu_ab = (a + b) / 2  =>  b = 2 · ab - a ; ruído = a - b.
    let b_ind: Vec<[f32; 3]> = cpu_ab
        .indireta
        .iter()
        .zip(&cpu_a.indireta)
        .map(|(ab, a)| std::array::from_fn(|c| 2.0 * ab[c] - a[c]))
        .collect();
    let b_ceu: Vec<[f32; 3]> = cpu_ab
        .ceu
        .iter()
        .zip(&cpu_a.ceu)
        .map(|(ab, a)| std::array::from_fn(|c| 2.0 * ab[c] - a[c]))
        .collect();
    let ruido = |a: &[[f32; 3]], b: &[[f32; 3]]| -> Vec<[f32; 3]> {
        a.iter()
            .zip(b)
            .map(|(x, y)| std::array::from_fn(|c| x[c] - y[c]))
            .collect()
    };
    let m_ind = gpu.media_indireta();
    let m_ceu = gpu.media_ceu_visivel();
    let como_rgb =
        |v: &[f32]| -> Vec<[f32; 3]> { v.chunks(3).map(|c| [c[0], c[1], c[2]]).collect() };
    // Blocos de 8 x 8 pixels.
    let lado = 8;
    let (gi, gc) = (como_rgb(&m_ind), como_rgb(&m_ceu));
    comparar_estatisticamente(
        &format!("{nome} indireta"),
        &gi,
        &cpu_a.indireta,
        &ruido(&cpu_a.indireta, &b_ind),
        lado,
    );
    comparar_estatisticamente(
        &format!("{nome} ceu_visivel"),
        &gc,
        &cpu_a.ceu,
        &ruido(&cpu_a.ceu, &b_ceu),
        lado,
    );
    // A imagem tem luz de verdade (o teste não passa por estar tudo zero).
    let media = |v: &[[f32; 3]]| {
        v.iter().map(|p| f64::from(p[0] + p[1] + p[2])).sum::<f64>() / v.len() as f64
    };
    assert!(
        media(&gi) + media(&gc) > 1.0,
        "{nome}: a luz da GPU é {} (indireta) + {} (céu)",
        media(&gi),
        media(&gc)
    );
}

#[test]
fn a_imagem_da_gpu_confere_estatisticamente_com_a_da_cpu_na_cozinha() {
    estatistica(&cozinha());
}

#[test]
fn a_imagem_da_gpu_confere_estatisticamente_com_a_da_cpu_na_cozinha_so_com_as_luzes() {
    estatistica(&cozinha_noite());
}

#[test]
fn a_imagem_da_gpu_confere_estatisticamente_com_a_da_cpu_no_cornell() {
    estatistica(&cornell());
}

/// O Cornell com o cubo que **emite** luz e sem nenhuma outra fonte: toda a luz da cena vem da
/// emissão da superfície atingida pelo caminho.
fn cornell_emissivo() -> Cenario {
    let mut opcoes = opcoes_do_cornell(QualidadeRealista::navegacao());
    opcoes.luzes.clear();
    Cenario {
        nome: "cornell com cubo emissivo",
        cena: cornell_com_cubo_emissivo(2000.0),
        camera: camera_do_cornell(),
        opcoes,
    }
}

#[test]
fn a_imagem_da_gpu_confere_estatisticamente_com_a_da_cpu_com_uma_superficie_emissiva() {
    // W6: a emissão da superfície atingida entra no caminho (`y.emissao`). Nenhuma outra cena de
    // teste emite: sem ela a GPU daria zero onde a CPU dá centenas de cd/m².
    estatistica(&cornell_emissivo());
}

#[test]
fn a_imagem_da_gpu_confere_estatisticamente_com_a_da_cpu_com_o_cubo_do_avesso() {
    // W10: a normal da superfície atingida vira para quem chega (`dot(n, d) > 0`). No Cornell todo
    // acerto é de frente; com o cubo do avesso os acertos nele são de costas.
    let mut cen = cornell();
    cen.nome = "cornell com cubo do avesso";
    cen.cena = cornell_com_cubo_do_avesso();
    estatistica(&cen);
}

#[test]
fn a_imagem_da_gpu_confere_estatisticamente_com_a_da_cpu_com_triangulos_so_de_cor() {
    // W11: sem aparência o albedo vem da cor do triângulo (sRGB para linear no WGSL). Com paredes
    // cinza-escuras (60) a curva sRGB e a "gama 2,2" diferem em 10 % do albedo.
    let mut cen = cornell();
    cen.nome = "cornell só com cores";
    cen.cena = cornell_so_com_cores();
    // A lâmpada dez vezes mais forte: o albedo baixo deixa pouca luz indireta para medir.
    cen.opcoes.luzes = vec![vista3d::realista::Luz::pontual(
        [1000.0, 1000.0, 1850.0],
        30_000.0,
        4000.0,
    )];
    estatistica(&cen);
}

/// Um cômodo fechado todo branco (`rho` = 1) que emite `emissao` cd/m²: o "forno" de
/// `tests/indireta.rs`, para a GPU conferir o teto de brilho sem ruído (o peso vale sempre 1).
fn forno_branco(emissao: [f32; 3]) -> CenaVista {
    use modelo::{Id, Transformacao};
    use vista3d::{Aparencia, MalhaMundo, ReferenciaObjeto};
    let mut cena = CenaVista::vazia();
    let mut ap = Aparencia::opaca("forno", [255; 3], 1.0, 0.0);
    ap.emissao = emissao;
    ap.intensidade_emissao = 1.0;
    let id = cena.adicionar_aparencia(ap);
    let (l, e) = (2000.0, 20.0);
    let paredes: [([f64; 3], [f64; 3]); 6] = [
        ([-e, -e, -e], [l + e, l + e, 0.0]),
        ([-e, -e, l], [l + e, l + e, l + e]),
        ([-e, -e, -e], [l + e, 0.0, l + e]),
        ([-e, l, -e], [l + e, l + e, l + e]),
        ([-e, 0.0, 0.0], [0.0, l, l]),
        ([l, 0.0, 0.0], [l + e, l, l]),
    ];
    for (i, (mn, mx)) in paredes.iter().enumerate() {
        let malha = MalhaMundo::caixa_orientada(
            &Transformacao::translacao(mn[0], mn[1], mn[2]),
            mx[0] - mn[0],
            mx[1] - mn[1],
            mx[2] - mn[2],
            [255; 4],
        )
        .com_aparencia(id);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("parede {i}"),
            malha,
        );
    }
    cena
}

#[test]
fn o_teto_de_brilho_da_gpu_confere_com_a_cpu_no_forno_sem_ruido() {
    // B3b: o teto passa pelo uniforme (`limites.x` e `.z`) e o WGSL repete `limitar`. No forno
    // branco (`rho = 1`, 3 rebatimentos, só difuso) cada raio traz 100 cd/m² sem ruído: sem teto
    // 300; com teto 50 a partir do raio 2, 200; desde o raio 1, 150. A GPU tem de dar exatamente o
    // que a CPU dá (e a CPU, o que a conta a mão dá).
    let (_g, aberto, caminho) = precisa_de_compute!();
    let cena = forno_branco([100.0; 3]);
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::apagada();
    let camera = CameraVista {
        olho: [1000.0, 100.0, 1000.0],
        alvo: [1000.0, 2000.0, 1000.0],
        cima: [0.0, 0.0, 1.0],
        projecao: vista3d::Projecao::Perspectiva {
            campo_de_visao: 70.0,
        },
        perto: 50.0,
        longe: 10_000.0,
    };
    for (teto, a_partir_de, esperado) in [
        (None, 2u32, 300.0f32),
        (Some(50.0), 2, 200.0),
        (Some(50.0), 1, 150.0),
        (Some(50.0), 3, 250.0),
        (Some(1.0e9), 2, 300.0),
    ] {
        let opcoes = OpcoesCaminho {
            rebatimentos: 3,
            so_difuso: true,
            teto_de_brilho: teto,
            teto_a_partir_do_rebatimento: a_partir_de,
            ..OpcoesCaminho::default()
        };
        let gpu = imagem_da_gpu_com(caminho, aberto, (&bvh, &fontes, &camera), 4, None, opcoes);
        let media = gpu.media_indireta();
        assert_eq!(gpu.invalidas, 0);
        // Todo pixel da imagem enxerga uma parede do cômodo: o valor é o mesmo em todos.
        for (i, c) in media.chunks(3).enumerate() {
            for v in c {
                assert!(
                    (v / esperado - 1.0).abs() < 2e-4,
                    "teto {teto:?} desde o raio {a_partir_de}: pixel {i} = {c:?}, esperado {esperado}"
                );
            }
        }
        // E é o que a CPU dá.
        let ctx = ContextoDoCaminho::novo(&bvh, &fontes, &camera, L, A, opcoes).expect("câmera");
        let cpu = cpu_amostras(&ctx, 4);
        for p in &cpu.indireta {
            assert!((p[1] / esperado - 1.0).abs() < 2e-4, "{p:?} {esperado}");
        }
    }
}

#[test]
fn amostras_nao_finitas_sao_contadas_pela_gpu_como_pela_cpu() {
    // W15: uma emissão infinita faz toda amostra que bate no cubo ser inválida; o contador
    // atômico da GPU conta, como o da CPU, em vez de esconder.
    let (_g, aberto, caminho) = precisa_de_compute!();
    let mut cen = cornell_emissivo();
    cen.cena = cornell_com_cubo_emissivo(f32::INFINITY);
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    let ctx = ContextoDoCaminho::novo(&bvh, &fontes, &cen.camera, L, A, OpcoesCaminho::default())
        .expect("câmera");
    const N: u32 = 32;
    let mut acc = Acumulador::novo(L, A, false);
    acumular(&ctx, &mut acc, N, 0, &|| false);
    let da_cpu = acc.amostras_invalidas();
    let gpu = imagem_da_gpu(caminho, aberto, &bvh, &fontes, &cen.camera, N, None);
    eprintln!("amostras inválidas: CPU {da_cpu}, GPU {}", gpu.invalidas);
    assert!(da_cpu > 100, "a CPU não viu amostras inválidas: {da_cpu}");
    assert!(
        gpu.invalidas > 100,
        "a GPU não contou as amostras inválidas: {}",
        gpu.invalidas
    );
    let (g, c) = (f64::from(gpu.invalidas), da_cpu as f64);
    assert!(
        (g - c).abs() <= 0.1 * c,
        "contagens diferentes: GPU {g}, CPU {c}"
    );
    // O que é inválido não entra na soma: nada infinito no acumulador.
    assert!(gpu.indireta.iter().all(|v| v.is_finite()));
}

// ---------------------------------------------------------------------------------------------
// G-buffer sintético: origem da vista, albedo e a normal virada para o olho
// ---------------------------------------------------------------------------------------------

/// Meia precisão (IEEE) dos números que o teste usa (1, 0,5, 0,8, 0 e os negativos).
fn meia(x: f32) -> u16 {
    [
        (0.0, 0),
        (1.0, 0x3C00),
        (-1.0, 0xBC00),
        (0.5, 0x3800),
        (0.8, 0x3A66),
    ]
    .into_iter()
    .find(|(v, _)| *v == x)
    .map(|(_, bits)| bits)
    .unwrap_or_else(|| panic!("sem meia precisão para {x}"))
}

/// Os alvos de um G-buffer de um plano horizontal: profundidade constante, a normal `(0, 0, nz)`
/// em todo pixel, albedo 0,8 e rugosidade 0,5.
fn gbuffer_do_plano(
    aberto: &DispositivoAberto,
    profundidade: f32,
    nz: f32,
) -> (wgpu_::TextureView, wgpu_::TextureView, wgpu_::TextureView) {
    let (prof, normal, base, _) = gbuffer_sintetico(aberto, profundidade, [0.0, 0.0, nz], None);
    (prof, normal, base)
}

/// Meia precisão (IEEE, por truncamento) de um número qualquer em `[-65504, 65504]`.
fn meia_qualquer(x: f32) -> u16 {
    let b = x.to_bits();
    let sinal = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    if x == 0.0 || exp <= 0 {
        return sinal;
    }
    if exp >= 31 {
        return sinal | 0x7bff;
    }
    sinal | ((exp as u16) << 10) | ((b & 0x7f_ffff) >> 13) as u16
}

/// A normal unitária em octaedro (a `codifica_octaedro` do `fs_gbuffer`).
fn octaedro(n: [f32; 3]) -> [f32; 2] {
    let soma = n[0].abs() + n[1].abs() + n[2].abs();
    let (x, y) = (n[0] / soma, n[1] / soma);
    if n[2] < 0.0 {
        let sinal = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
        return [(1.0 - y.abs()) * sinal(x), (1.0 - x.abs()) * sinal(y)];
    }
    [x, y]
}

/// Os alvos de um G-buffer de um plano horizontal com a normal de sombreamento `normal` (o relevo) e,
/// se dada, a normal geométrica em octaedro `Rg16Float` (B3b, M6): `(profundidade, normal, base,
/// geométrica)`.
fn gbuffer_sintetico(
    aberto: &DispositivoAberto,
    profundidade: f32,
    normal: [f32; 3],
    geometrica: Option<[f32; 3]>,
) -> (
    wgpu_::TextureView,
    wgpu_::TextureView,
    wgpu_::TextureView,
    Option<wgpu_::TextureView>,
) {
    let criar = |formato, uso| {
        aberto
            .dispositivo
            .create_texture(&wgpu_::TextureDescriptor {
                label: Some("gbuffer sintético"),
                size: wgpu_::Extent3d {
                    width: L,
                    height: A,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu_::TextureDimension::D2,
                format: formato,
                usage: wgpu_::TextureUsages::TEXTURE_BINDING | uso,
                view_formats: &[],
            })
    };
    let prof = criar(
        wgpu_::TextureFormat::Depth32Float,
        wgpu_::TextureUsages::RENDER_ATTACHMENT,
    );
    let t_normal = criar(
        wgpu_::TextureFormat::Rgba16Float,
        wgpu_::TextureUsages::COPY_DST,
    );
    let t_base = criar(
        wgpu_::TextureFormat::Rgba16Float,
        wgpu_::TextureUsages::COPY_DST,
    );
    let vista = |t: &wgpu_::Texture| t.create_view(&wgpu_::TextureViewDescriptor::default());
    // Profundidade: um passe só com o anexo de profundidade limpo no valor.
    let v_prof = vista(&prof);
    let mut enc = aberto
        .dispositivo
        .create_command_encoder(&wgpu_::CommandEncoderDescriptor { label: None });
    drop(enc.begin_render_pass(&wgpu_::RenderPassDescriptor {
        label: Some("profundidade sintética"),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu_::RenderPassDepthStencilAttachment {
            view: &v_prof,
            depth_ops: Some(wgpu_::Operations {
                load: wgpu_::LoadOp::Clear(profundidade),
                store: wgpu_::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    }));
    aberto.fila.submit(Some(enc.finish()));
    let escrever = |t: &wgpu_::Texture, texel: [u16; 4]| {
        let dados: Vec<u8> = (0..L * A)
            .flat_map(|_| texel.iter().flat_map(|c| c.to_le_bytes()))
            .collect();
        aberto.fila.write_texture(
            t.as_image_copy(),
            &dados,
            wgpu_::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(L * 8),
                rows_per_image: Some(A),
            },
            wgpu_::Extent3d {
                width: L,
                height: A,
                depth_or_array_layers: 1,
            },
        );
    };
    let n = normal;
    let c = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    escrever(
        &t_normal,
        [
            meia_qualquer(n[0] / c),
            meia_qualquer(n[1] / c),
            meia_qualquer(n[2] / c),
            meia(0.5),
        ],
    );
    escrever(&t_base, [meia(0.8), meia(0.8), meia(0.8), 0]);
    let v_geo = geometrica.map(|g| {
        let t = criar(
            wgpu_::TextureFormat::Rg16Float,
            wgpu_::TextureUsages::COPY_DST,
        );
        let c = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        let o = octaedro([g[0] / c, g[1] / c, g[2] / c]);
        let dados: Vec<u8> = (0..L * A)
            .flat_map(|_| {
                [meia_qualquer(o[0]), meia_qualquer(o[1])]
                    .iter()
                    .flat_map(|c| c.to_le_bytes())
                    .collect::<Vec<u8>>()
            })
            .collect();
        aberto.fila.write_texture(
            t.as_image_copy(),
            &dados,
            wgpu_::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(L * 4),
                rows_per_image: Some(A),
            },
            wgpu_::Extent3d {
                width: L,
                height: A,
                depth_or_array_layers: 1,
            },
        );
        vista(&t)
    });
    (v_prof, vista(&t_normal), vista(&t_base), v_geo)
}

#[test]
fn o_gbuffer_sintetico_confere_com_a_cpu_com_a_origem_da_vista_longe_e_a_normal_de_costas() {
    // W24: o ponto vem da profundidade e da origem da vista; a BVH tem a origem dela e o compute
    // soma o `desloc` (a diferença). W25: o albedo é o do G-buffer. N4: a normal que a fase A
    // grava pode ficar de costas para o olho (relevo, ângulo rasante): o compute a vira.
    // O plano horizontal a 800 mm de altura dentro do Cornell tem o resultado calculado pela CPU
    // em cada bloco (`amostrar_ponto`, o mesmo ponto, a mesma normal virada para cima).
    let (_g, aberto, caminho) = precisa_de_compute!();
    let cena = cornell_de_teste();
    let o = opcoes_do_cornell(QualidadeRealista::navegacao());
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&o, bvh.origem, 512);
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe");
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    // Mundo = origem da vista + (800 x_ndc, 800 y_ndc, 1000 prof): um plano z = 800 mm.
    let origem_da_vista = [1000.0, 1000.0, 300.0];
    let desloc = [
        origem_da_vista[0] - bvh.origem[0],
        origem_da_vista[1] - bvh.origem[1],
        origem_da_vista[2] - bvh.origem[2],
    ];
    assert!(
        desloc.iter().map(|d| d * d).sum::<f64>().sqrt() > 300.0,
        "a origem da vista está perto da origem da BVH: {desloc:?}"
    );
    #[rustfmt::skip]
    let recorte_para_o_mundo = [
        800.0, 0.0, 0.0, 0.0,
        0.0, 800.0, 0.0, 0.0,
        0.0, 0.0, 1000.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ];
    let ctx = ContextoDoCaminho::novo(
        &bvh,
        &fontes,
        &camera_do_cornell(),
        L,
        A,
        OpcoesCaminho::default(),
    )
    .expect("câmera");
    const N: u32 = 256;
    let lado = 8;
    let (bx, by) = (L / lado, A / lado);
    // A referência da CPU em cada bloco: a média de 3 x 3 pontos (centros de pixel) dele, porque a
    // luz varia dentro do bloco perto das paredes.
    let mut esperado = Vec::new();
    for b in 0..bx * by {
        let (x0, y0) = ((b % bx) * lado, (b / bx) * lado);
        let mut soma = [0.0f32; 3];
        for iy in 0..3 {
            for ix in 0..3 {
                let (px, py) = (x0 + 1 + 3 * ix, y0 + 1 + 3 * iy);
                let ndc = (
                    (f64::from(px) + 0.5) / f64::from(L) * 2.0 - 1.0,
                    1.0 - (f64::from(py) + 0.5) / f64::from(A) * 2.0,
                );
                let p = [
                    origem_da_vista[0] + 800.0 * ndc.0,
                    origem_da_vista[1] + 800.0 * ndc.1,
                    origem_da_vista[2] + 1000.0 * 0.5,
                ];
                let c = ctx.amostrar_ponto(
                    p,
                    [0.0, 0.0, 1.0],
                    [0.0, 0.0, 1.0],
                    [0.8, 0.8, 0.8],
                    0.5,
                    0.0,
                    1024,
                );
                assert!(!c.invalida);
                for (s, v) in soma.iter_mut().zip(c.indireta) {
                    *s += v / 9.0;
                }
            }
        }
        esperado.push(soma);
    }
    let media_esperada: f64 = esperado
        .iter()
        .map(|c| f64::from(c[0] + c[1] + c[2]))
        .sum::<f64>()
        / esperado.len() as f64;
    assert!(
        media_esperada > 1.0,
        "a CPU não tem luz no plano: {media_esperada}"
    );
    for (nome, nz) in [("normal para cima", 1.0f32), ("normal de costas", -1.0f32)] {
        let (prof, normal, base) = gbuffer_do_plano(aberto, 0.5, nz);
        let g = vista3d::realista::indireta::gpu::GBufferGpu {
            profundidade: &prof,
            normal_rugosidade: &normal,
            base_metalico: &base,
            normal_geometrica: None,
            recorte_para_o_mundo,
            origem_da_vista,
            olho: [0.0; 3],
            perspectiva: false,
            para_o_olho: [0.0, 0.0, 1.0],
            largura: L,
            altura: A,
            fator: 1,
        };
        let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe");
        let cfg = ConfigGpu {
            largura: L,
            altura: A,
            opcoes: OpcoesCaminho::default(),
            demodular: false,
        };
        caminho
            .acumular(&na_gpu, &f, &mut acc, &cfg, &Primario::GBuffer(&g), N)
            .expect("acumula");
        let lido = acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
        assert_eq!(lido.invalidas, 0, "{nome}");
        let m = lido.media_indireta();
        let (mut pior, mut soma_gpu, mut soma_cpu) = (0.0f64, 0.0f64, 0.0f64);
        for (b, esp) in esperado.iter().enumerate() {
            let (x0, y0) = (b as u32 % bx * lado, b as u32 / bx * lado);
            let mut gpu_do_bloco = 0.0f64;
            for y in y0..y0 + lado {
                for x in x0..x0 + lado {
                    let i = (y * L + x) as usize;
                    gpu_do_bloco += f64::from(m[3 * i] + m[3 * i + 1] + m[3 * i + 2]);
                }
            }
            gpu_do_bloco /= f64::from(lado * lado);
            let cpu = f64::from(esp[0] + esp[1] + esp[2]);
            let rel = (gpu_do_bloco - cpu).abs() / cpu.abs().max(1e-3);
            pior = pior.max(rel);
            soma_gpu += gpu_do_bloco;
            soma_cpu += cpu;
            // O ruído de um bloco é grande (a lâmpada a 1 m do teto dá picos de 1/d²); um erro de
            // lugar, de albedo ou de lado da normal muda o bloco por um fator, não por uma fração.
            assert!(
                rel < 0.40,
                "{nome}: bloco {b}: gpu {gpu_do_bloco:.3} contra cpu {cpu:.3} ({:.1} %)",
                rel * 100.0
            );
        }
        // A média dos 48 blocos tira o ruído (~1,5 %): 5 % separa o certo dos erros que mudam a luz
        // por um fator.
        let global = (soma_gpu - soma_cpu).abs() / soma_cpu;
        eprintln!(
            "{nome}: pior bloco a {:.1} % da CPU, média dos blocos a {:.2} %",
            pior * 100.0,
            global * 100.0
        );
        assert!(
            global < 0.05,
            "{nome}: a média difere {:.2} %",
            global * 100.0
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Determinismo, reinício e divisão em dois bindings na imagem
// ---------------------------------------------------------------------------------------------

#[test]
fn a_gpu_repete_a_mesma_imagem_e_continuar_da_o_mesmo_que_fazer_de_uma_vez() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let cen = cozinha();
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe");
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    let rodar = |levas: &[u32]| {
        let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe");
        for n in levas {
            caminho
                .acumular(
                    &na_gpu,
                    &f,
                    &mut acc,
                    &cfg,
                    &Primario::Camera(&cen.camera),
                    *n,
                )
                .expect("acumula");
        }
        acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê")
    };
    let de_uma_vez = rodar(&[6]);
    assert_eq!(de_uma_vez.amostras, 6);
    assert_eq!(de_uma_vez, rodar(&[6]), "repetir dá a mesma imagem");
    assert_eq!(
        de_uma_vez,
        rodar(&[2, 3, 1]),
        "continuar (2 + 3 + 1) dá o mesmo que 6 de uma vez"
    );
    assert!(de_uma_vez.indireta.iter().any(|v| *v > 0.0));
}

#[test]
fn mais_de_64_passadas_num_acumular_dao_a_mesma_imagem_que_em_duas_chamadas() {
    // N5 (G2 do PR 45): acima de PASSADAS_POR_COMANDO o envio vai em vários comandos, e o número da
    // amostra do 2º tem de continuar o do 1º (se repetisse os do 1º, a imagem seria outra).
    let (_g, aberto, caminho) = precisa_de_compute!();
    let cen = cozinha();
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe");
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    let cfg = ConfigGpu {
        largura: 16,
        altura: 12,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    let rodar = |levas: &[u32]| {
        let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, 16, 12, limites).expect("cabe");
        for n in levas {
            caminho
                .acumular(
                    &na_gpu,
                    &f,
                    &mut acc,
                    &cfg,
                    &Primario::Camera(&cen.camera),
                    *n,
                )
                .expect("acumula");
        }
        acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê")
    };
    let total = PASSADAS_POR_COMANDO + 6;
    let de_uma_vez = rodar(&[total]);
    assert_eq!(de_uma_vez.amostras, total);
    assert_eq!(
        de_uma_vez,
        rodar(&[PASSADAS_POR_COMANDO, 6]),
        "{total} num acumular (2 comandos) dá o mesmo que 64 + 6 em duas chamadas"
    );
    assert!(de_uma_vez.indireta.iter().any(|v| *v > 0.0));
}

#[test]
fn zerar_o_acumulador_recomeca_do_zero() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let cen = cozinha();
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe");
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe");
    let primario = Primario::Camera(&cen.camera);
    caminho
        .acumular(&na_gpu, &f, &mut acc, &cfg, &primario, 4)
        .expect("acumula");
    let quatro = acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    acc.zerar(&aberto.dispositivo, &aberto.fila);
    let zerado = acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    assert_eq!(zerado.amostras, 0);
    assert!(
        zerado
            .indireta
            .iter()
            .chain(&zerado.ceu_visivel)
            .all(|v| *v == 0.0)
    );
    caminho
        .acumular(&na_gpu, &f, &mut acc, &cfg, &primario, 4)
        .expect("acumula");
    assert_eq!(
        acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê"),
        quatro
    );
}

#[test]
fn a_imagem_com_a_bvh_dividida_em_dois_bindings_e_identica_a_inteira() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    // No DX12 do WARP (a placa simulada na CPU do runner windows-latest) esta imagem sai zerada, e
    // a rodada com `tri_em` sem a constante `DOIS_BINDINGS` travou mais de 70 min no
    // fusivel_render_gpu, na criação do `CaminhoGpu` (causa não isolada). No DX12 o binding vai a
    // 2 GiB (wgpu-hal dx12/adapter.rs; `abertura.rs` pede o do adaptador): a BVH só se dividiria
    // acima de ~44 M triângulos.
    let info = aberto.adaptador.get_info();
    if info.backend == wgpu_::Backend::Dx12 && info.device_type == wgpu_::DeviceType::Cpu {
        eprintln!(
            "pulado: a imagem com a BVH em dois bindings sai zerada no WARP ({})",
            info.name
        );
        return;
    }
    let cen = cozinha();
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    let inteira = imagem_da_gpu(caminho, aberto, &bvh, &fontes, &cen.camera, 4, None);
    let pequeno = LimitesDeEnvio {
        binding: 800 * 48,
        buffer: 1 << 30,
    };
    // O acumulador (64 x 48 x 24 B = 73 kB) passa do binding pequeno: o teste usa os limites do
    // dispositivo para ele e o limite pequeno só para a BVH.
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, pequeno).expect("dois bindings");
    assert!(matches!(na_gpu.plano, PlanoDeBindings::Dividido { .. }));
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    let grande = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, grande).expect("cabe");
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    caminho
        .acumular(
            &na_gpu,
            &f,
            &mut acc,
            &cfg,
            &Primario::Camera(&cen.camera),
            4,
        )
        .expect("acumula");
    let dividida = acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    assert_eq!(inteira, dividida);
}

// ---------------------------------------------------------------------------------------------
// A consulta de tempo da GPU (B3a, N1)
// ---------------------------------------------------------------------------------------------

/// A BVH, as fontes e o acumulador da cozinha para as medidas de tempo.
struct CenaDeMedida {
    na_gpu: BvhNaGpu,
    fontes: FontesNaGpu,
    acc: AcumuladorGpu,
    camera: CameraVista,
}

fn cena_de_medida(aberto: &DispositivoAberto) -> CenaDeMedida {
    let cen = cozinha();
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    CenaDeMedida {
        na_gpu: BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe"),
        fontes: FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes"),
        acc: AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe"),
        camera: cen.camera,
    }
}

fn somar(caminho: &CaminhoGpu, c: &mut CenaDeMedida, passadas: u32) {
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    caminho
        .acumular(
            &c.na_gpu,
            &c.fontes,
            &mut c.acc,
            &cfg,
            &Primario::Camera(&c.camera),
            passadas,
        )
        .expect("acumula");
}

/// Espera (nos testes pode) a GPU terminar e coleta as medidas que já saíram.
fn esperar_e_coletar(aberto: &DispositivoAberto, caminho: &CaminhoGpu) -> Option<f64> {
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    caminho.ms_por_passada_da_gpu()
}

#[test]
fn o_timestamp_mede_o_custo_de_uma_passada_na_gpu_e_nao_o_do_lote() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    if !caminho.tem_timestamp() {
        eprintln!("AVISO: este adaptador não tem TIMESTAMP_QUERY; teste ignorado");
        return;
    }
    caminho.definir_uso_do_timestamp(true);
    let mut c = cena_de_medida(aberto);
    // Uma passada, depois oito: o custo por passada tem de ser parecido (dividido pelo lote).
    somar(caminho, &mut c, 1); // fria
    esperar_e_coletar(aberto, caminho);
    let t = std::time::Instant::now();
    somar(caminho, &mut c, 1);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    let parede_1 = t.elapsed().as_secs_f64() * 1000.0;
    let uma = caminho
        .ms_por_passada_da_gpu()
        .expect("medida de 1 passada");
    let t = std::time::Instant::now();
    somar(caminho, &mut c, 8);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    let parede_8 = t.elapsed().as_secs_f64() * 1000.0;
    let oito = caminho
        .ms_por_passada_da_gpu()
        .expect("medida de 8 passadas");
    eprintln!(
        "timestamp: 1 passada {uma:.3} ms (parede {parede_1:.3}); 8 passadas {oito:.3} ms por passada (parede {:.3} por passada)",
        parede_8 / 8.0
    );
    assert!(uma > 0.0 && oito > 0.0);
    // Por passada, não por lote: oito passadas não custam oito vezes uma (nem uma oitava parte).
    assert!(
        oito > uma / 3.0 && oito < uma * 3.0,
        "1 passada {uma} ms contra {oito} ms por passada no lote de 8"
    );
    // O tempo da GPU não passa do tempo de parede de esperar por ela (e não é uma fração mínima).
    assert!(
        oito <= parede_8 / 8.0 * 1.05 + 0.05,
        "{oito} > {}",
        parede_8 / 8.0
    );
    assert!(
        oito >= parede_8 / 8.0 / 20.0,
        "{oito} << {}",
        parede_8 / 8.0
    );
    let (validas, _descartadas) = caminho.contagens_do_timestamp();
    assert!(validas >= 2);
}

#[test]
fn a_medida_so_chega_depois_e_sem_bloquear_e_comandos_demais_ficam_sem_medida() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    if !caminho.tem_timestamp() {
        eprintln!("AVISO: este adaptador não tem TIMESTAMP_QUERY; teste ignorado");
        return;
    }
    caminho.definir_uso_do_timestamp(true);
    let mut c = cena_de_medida(aberto);
    let (antes, _) = caminho.contagens_do_timestamp();
    // Mais comandos que slots (4), sem nenhuma coleta no meio: os que não acharam slot livre
    // seguem sem medida (e nada bloqueia nem entra em pânico).
    for _ in 0..10 {
        somar(caminho, &mut c, 1);
    }
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    caminho.ms_por_passada_da_gpu();
    let (depois, descartadas) = caminho.contagens_do_timestamp();
    let novas = depois - antes;
    assert!(
        (1..=10).contains(&novas),
        "{novas} medidas de 10 comandos ({descartadas} descartadas)"
    );
    // Depois de coletar, os slots voltam e o comando seguinte é medido de novo.
    somar(caminho, &mut c, 1);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    caminho.ms_por_passada_da_gpu();
    assert!(caminho.contagens_do_timestamp().0 > depois);
}

#[test]
fn desligado_o_timestamp_nao_ha_medida_e_o_callback_continua_valendo() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let mut c = cena_de_medida(aberto);
    caminho.definir_uso_do_timestamp(false);
    let (antes, _) = caminho.contagens_do_timestamp();
    somar(caminho, &mut c, 2);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    assert_eq!(caminho.ms_por_passada_da_gpu(), None);
    assert!(!caminho.mede_por_timestamp());
    assert_eq!(
        caminho.contagens_do_timestamp().0,
        antes,
        "nenhuma medida nova"
    );
    // O callback de `on_submitted_work_done` (a latência, limite superior) segue medindo.
    somar(caminho, &mut c, 2);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    somar(caminho, &mut c, 1);
    assert!(caminho.ultima_duracao_ms() > 0.0);
    caminho.definir_uso_do_timestamp(true);
    assert_eq!(caminho.mede_por_timestamp(), caminho.tem_timestamp());
}

#[test]
fn se_a_placa_recusa_o_timestamp_o_comando_vira_erro_o_medidor_sai_de_uso_e_nada_entra_em_panico() {
    let (_g, aberto, _compartilhado) = precisa_de_compute!();
    // Um caminho só deste teste: o medidor recusado não volta a ser usado e não deve contaminar o
    // caminho que os outros testes dividem.
    let caminho = CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila).expect("caminho");
    if !caminho.tem_timestamp() {
        eprintln!("AVISO: este adaptador não tem TIMESTAMP_QUERY; teste ignorado");
        return;
    }
    let mut c = cena_de_medida(aberto);
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    let acumular = |c: &mut CenaDeMedida, n| {
        caminho.acumular(
            &c.na_gpu,
            &c.fontes,
            &mut c.acc,
            &cfg,
            &Primario::Camera(&c.camera.clone()),
            n,
        )
    };
    assert!(caminho.mede_por_timestamp());
    caminho.provocar_recusa_do_timestamp();
    let erro = acumular(&mut c, 2).expect_err("a placa recusa o comando");
    assert!(erro.contains("consulta de tempo"), "{erro}");
    assert_eq!(c.acc.amostras, 0, "o comando recusado não conta amostras");
    // O medidor saiu de uso e pedir de novo (a vista pede a cada quadro) não o religa.
    assert!(caminho.timestamp_foi_recusado() && !caminho.mede_por_timestamp());
    caminho.definir_uso_do_timestamp(true);
    assert!(!caminho.mede_por_timestamp());
    assert_eq!(caminho.ms_por_passada_da_gpu(), None);
    // Sem pânico e sem erro de validação pendente: o comando seguinte acumula normalmente, sem
    // medida de timestamp.
    acumular(&mut c, 2).expect("o caminho segue sem timestamp");
    assert_eq!(c.acc.amostras, 2);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    assert_eq!(caminho.ms_por_passada_da_gpu(), None);
}

#[test]
fn a_recusa_no_segundo_comando_conta_so_as_amostras_do_primeiro() {
    // M2 do PR 45: acima de 64 passadas o envio vai em vários comandos. Se o 2º é recusado, o 1º
    // já foi para a GPU e as amostras dele entram no acumulador: a conta tem de bater, senão a
    // imagem fica mais clara (soma de mais amostras do que o divisor) até o reinício.
    let (_g, aberto, _compartilhado) = precisa_de_compute!();
    let caminho = CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila).expect("caminho");
    if !caminho.tem_timestamp() {
        eprintln!("AVISO: este adaptador não tem TIMESTAMP_QUERY; teste ignorado");
        return;
    }
    let mut c = cena_de_medida(aberto);
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    caminho.provocar_recusa_do_timestamp_no_comando(2);
    let erro = caminho
        .acumular(
            &c.na_gpu,
            &c.fontes,
            &mut c.acc,
            &cfg,
            &Primario::Camera(&c.camera.clone()),
            PASSADAS_POR_COMANDO + 6,
        )
        .expect_err("o 2º comando é recusado");
    assert!(erro.contains("consulta de tempo"), "{erro}");
    assert_eq!(
        c.acc.amostras, PASSADAS_POR_COMANDO,
        "só o comando que passou conta"
    );
    assert!(caminho.timestamp_foi_recusado());
    // E o que o 1º comando somou é o que o acumulador diz: o resultado é o de 64 amostras.
    let lido = c.acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    let mut c2 = cena_de_medida(aberto);
    let outro = CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila).expect("caminho");
    outro.definir_uso_do_timestamp(false);
    somar(&outro, &mut c2, PASSADAS_POR_COMANDO);
    let esperado = c2.acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    assert_eq!(lido, esperado);
}

#[test]
fn ler_o_timestamp_com_a_gpu_ocupada_nao_espera_por_ela() {
    // M5 do PR 45: a leitura do custo (`ms_por_passada_da_gpu`, chamada a cada quadro da vista) não
    // pode bloquear. Primeiro mede quanto a GPU leva para 128 passadas; depois envia outras 128 e lê
    // a medida na hora: tem de voltar muito antes de a GPU terminar.
    let (_g, aberto, caminho) = precisa_de_compute!();
    if !caminho.tem_timestamp() {
        eprintln!("AVISO: este adaptador não tem TIMESTAMP_QUERY; teste ignorado");
        return;
    }
    caminho.definir_uso_do_timestamp(true);
    let mut c = cena_de_medida(aberto);
    somar(caminho, &mut c, 1);
    esperar_e_coletar(aberto, caminho);
    let t = std::time::Instant::now();
    somar(caminho, &mut c, 128);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    let total_ms = t.elapsed().as_secs_f64() * 1000.0;
    if total_ms < 150.0 {
        eprintln!("AVISO: a GPU leva só {total_ms:.0} ms para 128 passadas; sem como distinguir");
        return;
    }
    somar(caminho, &mut c, 128);
    let t = std::time::Instant::now();
    for _ in 0..50 {
        let _ = caminho.ms_por_passada_da_gpu();
    }
    let leitura_ms = t.elapsed().as_secs_f64() * 1000.0;
    // Espera a GPU acabar antes de sair (os outros testes dividem a fila).
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    assert!(
        leitura_ms < total_ms / 4.0,
        "50 leituras levaram {leitura_ms:.1} ms contra {total_ms:.0} ms da GPU: a leitura espera a GPU"
    );
}

#[test]
fn num_dispositivo_sem_timestamp_query_o_caminho_so_tem_o_callback() {
    // Uma placa sem `TIMESTAMP_QUERY`: o dispositivo é pedido sem a feature (os mesmos limites do
    // programa). O caminho não cria medidor e segue acumulando; a medida é só a do callback.
    let (_g, aberto, _) = precisa_de_compute!();
    let (device, queue) =
        pollster::block_on(aberto.adaptador.request_device(&wgpu_::DeviceDescriptor {
            label: None,
            required_features: wgpu_::Features::empty(),
            required_limits: aberto.decisao.limites.clone(),
            experimental_features: wgpu_::ExperimentalFeatures::disabled(),
            memory_hints: wgpu_::MemoryHints::MemoryUsage,
            trace: wgpu_::Trace::default(),
        }))
        .expect("dispositivo sem features");
    assert!(!device.features().contains(wgpu_::Features::TIMESTAMP_QUERY));
    let caminho = CaminhoGpu::novo(&device, &queue).expect("caminho sem timestamp");
    assert!(!caminho.tem_timestamp() && !caminho.mede_por_timestamp());
    let cen = cozinha();
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    let limites = LimitesDeEnvio::do_dispositivo(&device);
    let na_gpu = BvhNaGpu::enviar(&device, &bvh, limites).expect("cabe");
    let f = FontesNaGpu::enviar(&device, &fontes).expect("fontes");
    let mut acc = AcumuladorGpu::novo(&device, L, A, limites).expect("cabe");
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    for _ in 0..3 {
        caminho
            .acumular(
                &na_gpu,
                &f,
                &mut acc,
                &cfg,
                &Primario::Camera(&cen.camera),
                2,
            )
            .expect("acumula");
        let _ = device.poll(wgpu_::PollType::wait_indefinitely());
    }
    assert_eq!(acc.amostras, 6);
    assert_eq!(caminho.ms_por_passada_da_gpu(), None);
    assert_eq!(caminho.contagens_do_timestamp(), (0, 0));
    assert!(
        caminho.ultima_duracao_ms() > 0.0,
        "o callback mede a latência"
    );
}

// ---------------------------------------------------------------------------------------------
// B3: faixas, pilha na memória de grupo, travessia única
// ---------------------------------------------------------------------------------------------

/// Soma `linhas` linhas (faixas) ao acumulador da cena de medida, no modo da câmera.
fn somar_linhas(caminho: &CaminhoGpu, c: &mut CenaDeMedida, linhas: u32) {
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };
    caminho
        .acumular_linhas(
            &c.na_gpu,
            &c.fontes,
            &mut c.acc,
            &cfg,
            &Primario::Camera(&c.camera),
            linhas,
        )
        .expect("acumula linhas");
}

#[test]
fn as_faixas_somam_exatamente_o_mesmo_que_as_passadas_inteiras() {
    // O resultado de cada (pixel, amostra) não pode depender de como a passada foi cortada: as
    // faixas (de tamanhos que não dividem a altura, atravessando o fim de uma amostra) dão, bit a
    // bit, a soma e o contador de amostras inválidas das passadas inteiras.
    let (_g, aberto, caminho) = precisa_de_compute!();
    let mut inteira = cena_de_medida(aberto);
    somar(caminho, &mut inteira, 3);
    let esperado = inteira
        .acc
        .ler(&aberto.dispositivo, &aberto.fila)
        .expect("lê");
    assert_eq!(esperado.amostras, 3);
    assert!(esperado.indireta.iter().any(|v| *v > 0.0));

    let mut cortada = cena_de_medida(aberto);
    // 7, 13, 5 e 11 linhas, e assim por diante até 3 × A linhas: a 1ª amostra fecha no meio de uma
    // faixa de 13 (a faixa vira duas), a 2ª também.
    let mut falta = 3 * A;
    for n in [7, 13, 5, 11].iter().cycle() {
        let n = (*n).min(falta);
        somar_linhas(caminho, &mut cortada, n);
        falta -= n;
        if falta == 0 {
            break;
        }
    }
    assert_eq!(cortada.acc.amostras, 3);
    assert_eq!(cortada.acc.linhas_feitas, 0);
    let lido = cortada
        .acc
        .ler(&aberto.dispositivo, &aberto.fila)
        .expect("lê");
    assert_eq!(
        lido, esperado,
        "faixas e passadas inteiras somam a mesma coisa, bit a bit"
    );
}

#[test]
fn a_amostra_em_curso_nao_entra_no_acumulador_ate_a_ultima_linha() {
    // A composição só pode ver amostras completas: com metade das linhas feitas, o acumulador não
    // tem nada dessa amostra (nem as linhas já feitas), e só a fusão final a põe lá.
    let (_g, aberto, caminho) = precisa_de_compute!();
    let mut c = cena_de_medida(aberto);
    somar(caminho, &mut c, 1);
    let uma = c.acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");

    somar_linhas(caminho, &mut c, A / 2);
    assert_eq!(c.acc.amostras, 1, "a amostra em curso ainda não conta");
    assert_eq!(c.acc.linhas_feitas, A / 2);
    let meio = c.acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    // A soma não mudou. Os contadores por objeto NÃO entram aqui: são diagnóstico e fusível, e as
    // faixas os somam na hora (ver `AcumuladorGpu`), então `tocadas` e as inválidas das linhas feitas
    // já contam antes da amostra fechar.
    assert_eq!(
        meio.indireta, uma.indireta,
        "o acumulador não mudou com a amostra pela metade"
    );
    assert_eq!(meio.ceu_visivel, uma.ceu_visivel);
    assert_eq!(meio.amostras, uma.amostras);

    somar_linhas(caminho, &mut c, A - A / 2);
    assert_eq!((c.acc.amostras, c.acc.linhas_feitas), (2, 0));
    let duas = c.acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    assert!(
        duas.indireta
            .iter()
            .zip(&uma.indireta)
            .any(|(d, u)| (d - u).abs() > 0.0),
        "a segunda amostra entrou"
    );
}

#[test]
fn zerar_no_meio_de_uma_amostra_descarta_as_linhas_ja_feitas() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let mut c = cena_de_medida(aberto);
    somar_linhas(caminho, &mut c, A / 2);
    assert_eq!(c.acc.linhas_feitas, A / 2);
    c.acc.zerar(&aberto.dispositivo, &aberto.fila);
    assert_eq!((c.acc.amostras, c.acc.linhas_feitas), (0, 0));
    // A amostra nova também em faixas: se `parcial` guardasse as linhas descartadas, elas somariam.
    somar_linhas(caminho, &mut c, A / 3);
    somar_linhas(caminho, &mut c, A - A / 3);
    assert_eq!((c.acc.amostras, c.acc.linhas_feitas), (1, 0));
    let depois = c.acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");

    let mut nova = cena_de_medida(aberto);
    somar(caminho, &mut nova, 1);
    let esperado = nova.acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    assert_eq!(
        depois, esperado,
        "as linhas da amostra descartada não vazam para a nova"
    );
}

#[test]
fn a_memoria_da_amostra_em_curso_so_existe_depois_da_primeira_faixa() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let mut c = cena_de_medida(aberto);
    // Antes de qualquer passada: um objeto (capacidade mínima) de contadores por objeto.
    assert_eq!(
        c.acc.bytes(),
        AcumuladorGpu::bytes_de(L, A) + AcumuladorGpu::bytes_invalidas(1)
    );
    // A primeira passada dimensiona os contadores para os objetos da cena: isso é antes da linha de
    // base, porque não é a amostra em curso.
    somar(caminho, &mut c, 2);
    let base = c.acc.bytes();
    somar(caminho, &mut c, 1);
    assert_eq!(c.acc.bytes(), base, "passadas inteiras não alocam nada");
    somar_linhas(caminho, &mut c, 3);
    assert_eq!(
        c.acc.bytes(),
        base + AcumuladorGpu::bytes_de(L, A),
        "a faixa aloca a amostra em curso (24 B por pixel)"
    );
}

#[test]
fn uma_bvh_mais_funda_que_a_pilha_da_gpu_e_recusada_e_pede_uma_bvh_menor() {
    use vista3d::realista::indireta::gpu::PROFUNDIDADE_MAXIMA_NA_GPU;
    let (_g, aberto, _caminho) = precisa_de_compute!();
    let cen = cozinha();
    let mut bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    // A da cozinha cabe na pilha (22 níveis).
    assert!(bvh.estatisticas.profundidade <= PROFUNDIDADE_MAXIMA_NA_GPU);
    assert!(BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).is_ok());
    bvh.estatisticas.profundidade = PROFUNDIDADE_MAXIMA_NA_GPU + 1;
    match BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites) {
        Err(e @ ErroDeEnvio::ProfundaDemais { .. }) => assert!(e.pede_uma_bvh_menor()),
        Err(e) => panic!("erro de outro tipo: {e}"),
        Ok(_) => panic!("a BVH funda demais foi aceita: a pilha estouraria"),
    }
}

#[test]
fn a_vista_nao_compila_a_entrada_da_camera_e_o_modo_da_camera_a_compila_sob_demanda() {
    // B3: a entrada da vista (G-buffer) não carrega o código do raio da câmera, que só existe como
    // outra entrada, compilada quando os testes e a bancada a pedem.
    let (_g, aberto, _usado) = precisa_de_compute!();
    let caminho = CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila).expect("pipeline");
    assert_eq!(
        caminho.variantes_extras_compiladas(),
        0,
        "produção: só a da vista"
    );
    let mut c = cena_de_medida(aberto);
    somar(&caminho, &mut c, 1);
    assert_eq!(caminho.variantes_extras_compiladas(), 1, "a da câmera");
    somar(&caminho, &mut c, 1);
    assert_eq!(caminho.variantes_extras_compiladas(), 1, "guardada");
}

#[test]
fn o_wgsl_tem_um_unico_ponto_de_travessia_no_caminho_e_a_pilha_fica_na_memoria_de_grupo() {
    // B3: quatro cópias inlinadas de `percorrer` (rebatimento, sol, luz, câmera) viram uma só no
    // `caminho`; a pilha deixa de ser um array local (zerado a cada travessia) e vira `var<workgroup>`.
    let wgsl = include_str!("../src/realista/indireta/caminho.wgsl");
    let corpo = |nome: &str| -> String {
        let ini = wgsl.find(&format!("fn {nome}(")).expect(nome);
        let resto = &wgsl[ini..];
        let fim = resto[1..]
            .find("\nfn ")
            .or_else(|| resto[1..].find("\n@compute"))
            .map_or(resto.len(), |f| f + 1);
        resto[..fim].to_string()
    };
    let chamadas = |texto: &str| texto.matches("percorrer(").count();
    assert_eq!(chamadas(&corpo("caminho")), 1, "o caminho tem 1 travessia");
    assert_eq!(
        chamadas(&corpo("caminho_gbuffer")),
        0,
        "a entrada da vista não tem a da câmera"
    );
    assert!(
        !wgsl.contains("ocluido("),
        "sem a função das cópias de sombra"
    );
    assert!(
        wgsl.contains("var<workgroup> pilha"),
        "a pilha mora na memória de grupo"
    );
    assert!(
        !wgsl.contains("var pilha: array"),
        "sem a pilha local, zerada a cada travessia"
    );
    // Uma luz, um peso: a escolha é por reservatório, sem a segunda passada.
    assert_eq!(
        corpo("escolher_a_luz").matches("peso_da_luz(").count(),
        1,
        "um `peso_da_luz` por luz"
    );
    assert_eq!(
        corpo("candidato_de_luz").matches("peso_da_luz(").count(),
        0,
        "a luz artificial usa a escolha, não recalcula os pesos"
    );
}

// ---------------------------------------------------------------------------------------------
// Correções da revisão do PR 51: a pilha cheia (S3b), a escolha da luz (S15, C2) e o sol com luzes
// (S8b)
// ---------------------------------------------------------------------------------------------

/// Uma BVH em **pente** de `niveis` níveis (64: a profundidade que a pilha da GPU aceita) em que a
/// pilha chega a `niveis - 1` entradas. O nó interno `k` tem a folha `L_k` à esquerda e o interno `k + 1` à direita (o
/// último, a folha `F`). Cada folha tem um triângulo **fino** na diagonal `y = z` (a caixa dele cobre
/// o quadro todo, o triângulo nenhum raio) e as folhas `L_k` têm, além dele, um triângulo de verdade
/// em `(y_k, z_k)`, fora da diagonal. Os planos `x` diminuem com a profundidade: o filho de baixo
/// (a corrente) é sempre o mais perto, então o raio desce até o fim empilhando uma folha por nível,
/// e só o triângulo de verdade da folha `L_k` acerta o raio que passa por `(y_k, z_k)`. A folha
/// `L_k` sai da pilha por último quanto menor o `k`: uma pilha rasa perde as folhas empilhadas
/// depois do nível dela.
fn bvh_em_pente(niveis: u32) -> (BvhPlana, Vec<([f32; 3], u32, f32)>) {
    use vista3d::Caixa3;
    use vista3d::realista::indireta::{EstatisticasBvh, NoBvh, TrianguloBvh, materiais_da_cena};
    const R: f32 = 1000.0;
    let internos: u32 = niveis - 1;
    let x_de = |k: u32| 1000.0 - 10.0 * k as f32;
    let x_fim = x_de(internos);
    let caixa = |x0: f32, x1: f32| ([x0 - 1.0, -R - 1.0, -R - 1.0], [x1 + 1.0, R + 1.0, R + 1.5]);
    let mut nos = vec![NoBvh::default(); 2 * internos as usize + 1];
    let mut triangulos = Vec::new();
    let fino = |x: f32| TrianguloBvh {
        v0: [x, -R, -R],
        e1: [0.0, 2.0 * R, 2.0 * R],
        e2: [0.0, 2.0 * R, 2.0 * R + 0.5],
        ..TrianguloBvh::default()
    };
    let mut raios = Vec::new();
    for k in 0..internos {
        let (y, z) = (20.0 + 5.0 * k as f32, -(20.0 + 5.0 * k as f32));
        let (min, max) = caixa(x_fim, x_de(k));
        nos[2 * k as usize] = NoBvh {
            minimo: min,
            contagem: 0,
            maximo: max,
            primeiro: 2 * k + 1,
        };
        let (min, max) = caixa(x_de(k), x_de(k));
        nos[2 * k as usize + 1] = NoBvh {
            minimo: min,
            contagem: 2,
            maximo: max,
            primeiro: triangulos.len() as u32,
        };
        triangulos.push(fino(x_de(k)));
        raios.push(([0.0, y + 0.25, z + 0.25], triangulos.len() as u32, x_de(k)));
        triangulos.push(TrianguloBvh {
            v0: [x_de(k), y, z],
            e1: [0.0, 1.0, 0.0],
            e2: [0.0, 0.0, 1.0],
            ..TrianguloBvh::default()
        });
    }
    let (min, max) = caixa(x_fim, x_fim);
    nos[2 * internos as usize] = NoBvh {
        minimo: min,
        contagem: 1,
        maximo: max,
        primeiro: triangulos.len() as u32,
    };
    triangulos.push(fino(x_fim));
    let bvh = BvhPlana {
        estatisticas: EstatisticasBvh {
            triangulos: triangulos.len(),
            nos: nos.len(),
            folhas: internos as usize + 1,
            triangulos_nas_folhas: triangulos.len(),
            profundidade: internos + 1,
            ..EstatisticasBvh::default()
        },
        nos,
        triangulos,
        materiais: materiais_da_cena(&[], &[]),
        origem: [0.0; 3],
        caixa: Caixa3 {
            min: [x_fim as f64, -R as f64, -R as f64],
            max: [1000.0, R as f64, R as f64],
        },
        vies_mm: 0.05,
    };
    (bvh, raios)
}

#[test]
fn a_bvh_em_pente_de_64_niveis_enche_a_pilha_e_a_gpu_acerta_a_folha_que_a_cpu_acerta() {
    use vista3d::realista::indireta::gpu::PROFUNDIDADE_MAXIMA_NA_GPU;
    let (_g, aberto, caminho) = precisa_de_compute!();
    let (bvh, alvos) = bvh_em_pente(64);
    bvh.validar().expect("o pente é uma BVH válida");
    assert_eq!(bvh.estatisticas.profundidade, PROFUNDIDADE_MAXIMA_NA_GPU);
    let na_gpu = BvhNaGpu::enviar(
        &aberto.dispositivo,
        &bvh,
        LimitesDeEnvio::do_dispositivo(&aberto.dispositivo),
    )
    .expect("64 níveis cabem na pilha");
    // Cada raio passa por todas as caixas e só acerta o triângulo de verdade da folha `L_k`: `k`
    // de 0 a 62 (o último, `L_62`, é o empilhado no nível 63 da pilha).
    let mut entrada = Vec::new();
    for (o, _, _) in &alvos {
        entrada.push((*o, [1.0, 0.0, 0.0], 1e30, false));
        entrada.push((*o, [1.0, 0.0, 0.0], 1e30, true));
    }
    let gpu = caminho.executar_raios(&na_gpu, &entrada).expect("GPU");
    for (i, (o, tri, x)) in alvos.iter().enumerate() {
        let cpu = bvh
            .interseccao(*o, [1.0, 0.0, 0.0], 1e30)
            .expect("a CPU acerta");
        assert_eq!(cpu.triangulo, *tri, "a CPU, raio {i}");
        for (g, que) in [(&gpu[2 * i], "o mais perto"), (&gpu[2 * i + 1], "qualquer")] {
            assert_eq!(
                g.triangulo,
                Some(*tri),
                "a GPU ({que}) no raio {i} (folha empilhada no nível {}): pilha rasa?",
                i + 1
            );
            assert!((g.t - *x).abs() < 1e-2, "t {} contra {x}", g.t);
        }
    }
}

/// Seis luzes pontuais iguais em fila no teto do Cornell: em qualquer ponto da caixa os pesos são
/// parecidos e todas as luzes são escolhidas com frequência.
fn seis_luzes() -> FontesDeLuz {
    let mut o = opcoes_do_cornell(QualidadeRealista::navegacao());
    o.luzes = (0..6)
        .map(|i| {
            vista3d::realista::Luz::pontual(
                [300.0 + 280.0 * i as f64, 1000.0, 1800.0],
                20_000.0,
                6000.0,
            )
        })
        .collect();
    let bvh = montar(&cornell_de_teste(), None, &opcoes_bvh()).expect("monta");
    FontesDeLuz::de_opcoes(&o, bvh.origem, 64)
}

/// S15 e C2 da revisão do PR 51: a escolha da luz da GPU (um inteiro) é a da CPU para as mesmas
/// dimensões do sorteio. Com o mesmo número para todas as luzes (um erro de uma das duas pontas, ou
/// de qualquer das duas) a escolha deixa de ser a mesma e vicia a distribuição a partir de 3 luzes;
/// os testes estatísticos de imagem não a distinguem, esta comparação exata sim.
#[test]
fn a_escolha_da_luz_da_gpu_e_a_mesma_da_cpu_com_as_mesmas_dimensoes_do_sorteio() {
    confere_a_escolha_da_luz(&seis_luzes(), "seis luzes pontuais");
}

/// Revisão do PR 67, m1 (W14 e C3: a fita com o cosseno do receptor só no meio do segmento): a mesma
/// conferência com **fitas** (inclusive uma que cruza o plano do receptor, com o meio atrás e uma
/// ponta à frente, que a mutação zera por engano) e um spot, não só luzes pontuais. A CPU e a GPU
/// têm de escolher a mesma luz, com o mesmo peso, em todos os pontos: uma mutação em **um** dos dois
/// lados quebra a igualdade.
#[test]
fn a_escolha_da_luz_da_gpu_e_a_mesma_da_cpu_com_fitas_que_cruzam_o_plano_do_receptor_e_um_spot() {
    confere_a_escolha_da_luz(&luzes_mistas(), "pontuais, fitas e spot");
}

/// Três luzes pontuais, duas fitas no teto (uma ao longo de `x`, longa, e uma ao longo de `y`, que
/// passa pela vertical das outras) e um spot, em volta de `x = 860`, `y = 1000`, `z = 1800`.
fn luzes_mistas() -> FontesDeLuz {
    use vista3d::realista::Luz;
    let mut o = opcoes_do_cornell(QualidadeRealista::navegacao());
    o.luzes = vec![
        Luz::pontual([300.0, 1000.0, 1800.0], 20_000.0, 6000.0),
        Luz::pontual([580.0, 1000.0, 1800.0], 20_000.0, 6000.0),
        Luz::pontual([860.0, 1000.0, 1800.0], 20_000.0, 6000.0),
        Luz::fita(
            [-600.0, 1300.0, 1400.0],
            [2400.0, 1300.0, 1400.0],
            [0.0, 0.0, -1.0],
            2000.0,
            4000.0,
        ),
        Luz::fita(
            [860.0, -400.0, 1700.0],
            [860.0, 2000.0, 700.0],
            [0.0, 0.0, -1.0],
            2000.0,
            4000.0,
        ),
        Luz::spot(
            [1100.0, 1000.0, 1800.0],
            [0.0, 0.0, -1.0],
            80.0,
            0.3,
            20_000.0,
            4000.0,
        ),
    ];
    let bvh = montar(&cornell_de_teste(), None, &opcoes_bvh()).expect("monta");
    FontesDeLuz::de_opcoes(&o, bvh.origem, 64)
}

fn confere_a_escolha_da_luz(fontes: &FontesDeLuz, rotulo: &str) {
    use vista3d::realista::indireta::amostragem::Sorteio;
    use vista3d::realista::indireta::caminho::escolher_luzes_do_ponto;
    let (_g, aberto, caminho) = precisa_de_compute!();
    let na_gpu = FontesNaGpu::enviar(&aberto.dispositivo, fontes).expect("fontes");
    assert_eq!(na_gpu.n_luzes as usize, fontes.luzes.len());
    // Pontos espalhados em volta das luzes (todas têm peso em alguns, só algumas em outros).
    let mut lcg = Lcg(7);
    let centro = fontes.luzes[2][0];
    let mut consultas = Vec::new();
    for i in 0..3000u32 {
        let p = [
            centro[0] + lcg.entre(-700.0, 700.0) as f32,
            centro[1] + lcg.entre(-700.0, 700.0) as f32,
            centro[2] - lcg.entre(300.0, 1500.0) as f32,
        ];
        // A normal do receptor varia (B3b: o peso leva o cosseno do receptor, luz atrás pesa 0), e
        // cada consulta pergunta por um dos quatro candidatos.
        let n = [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [0.6, 0.0, 0.8],
            [0.0, -0.8, -0.6],
        ][i as usize % 4];
        consultas.push(([i, i % 5, 1 + i % 3, (i / 4) % 4], p, n));
    }
    let gpu = caminho
        .executar_escolhas_de_luz(&na_gpu, &consultas)
        .expect("GPU");
    let (mut iguais, mut com_luz, mut escolhas) =
        (0usize, 0usize, vec![0usize; fontes.luzes.len()]);
    let mut ruins = Vec::new();
    for (([pixel, amostra, j, c], p, n), g) in consultas.iter().zip(&gpu) {
        // A escolha **real** da CPU (a que `luz_artificial` usa), não uma reescrita no teste.
        let sorteio = Sorteio {
            pixel: *pixel,
            amostra: *amostra,
        };
        let (escolhidas, soma_cpu) =
            escolher_luzes_do_ponto(&fontes.luzes, *p, *n, &sorteio, *j, 4);
        let cpu = escolhidas[*c as usize].map(|(k, peso)| (k, peso, soma_cpu));
        match (cpu, g) {
            (None, None) => iguais += 1,
            (Some((k, peso, soma)), Some((gk, gpeso, gsoma))) => {
                com_luz += 1;
                if k as u32 == *gk
                    && (peso - gpeso).abs() <= 1e-4 * peso
                    && (soma - gsoma).abs() <= 1e-4 * soma
                {
                    iguais += 1;
                    escolhas[k] += 1;
                } else if ruins.len() < 4 {
                    ruins.push(format!(
                        "({pixel}, {amostra}, {j}) em {p:?}: cpu luz {k} (peso {peso}, soma {soma}), gpu luz {gk} (peso {gpeso}, soma {gsoma})"
                    ));
                }
            }
            (a, b) => {
                if ruins.len() < 4 {
                    ruins.push(format!("({pixel}, {amostra}, {j}): cpu {a:?}, gpu {b:?}"));
                }
            }
        }
    }
    assert!(com_luz > 1200, "quase nenhum ponto com luz: {com_luz}");
    // A escolha é inteira: só um peso a 1 ulp do limiar pode cair do outro lado (CPU e GPU somam em
    // f32 na mesma ordem, mas a GPU contrai em FMA). Menos de 0,5 % dos pontos.
    assert!(
        iguais * 1000 >= consultas.len() * 995,
        "{rotulo}: a GPU escolhe outra luz em {} de {} pontos: {ruins:#?}",
        consultas.len() - iguais,
        consultas.len()
    );
    // Todas as luzes são escolhidas (a distribuição não ficou presa nas primeiras).
    assert!(
        escolhas.iter().all(|&n| n > 50),
        "{rotulo}: escolhas por luz: {escolhas:?}"
    );
}

/// A média por pixel da luz indireta da CPU, sem a GPU (calibra o teste do sol com luzes).
fn media_cpu(
    cena: &CenaVista,
    camera: &CameraVista,
    opcoes: &vista3d::OpcoesRealista,
    n: u32,
) -> f64 {
    let bvh = montar(cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(opcoes, bvh.origem, 512);
    let ctx = ContextoDoCaminho::novo(&bvh, &fontes, camera, L, A, OpcoesCaminho::default())
        .expect("câmera");
    let img = cpu_amostras(&ctx, n);
    img.indireta
        .iter()
        .map(|p| f64::from(p[0] + p[1] + p[2]))
        .sum::<f64>()
        / img.indireta.len() as f64
}

/// S8b da revisão do PR 51: depois da sombra do sol, o caminho segue para a luz artificial. Com o sol
/// e as luzes dividindo a imagem (nenhum dos dois abaixo de 10 %), perder a luz artificial onde o
/// raio do sol foi lançado derruba a média da GPU muito além da tolerância de 2 %. A cozinha de dia
/// tem as duas fontes; o sol é calibrado para contribuir tanto quanto as luzes.
#[test]
fn a_cozinha_com_sol_e_luzes_iguala_a_cpu_com_as_duas_contribuicoes_grandes() {
    let camera = camera_da_cozinha();
    let cena = cozinha_de_teste();
    let mut de_dia = opcoes_da_cozinha(10.0, QualidadeRealista::navegacao());
    de_dia.luzes = vista3d::exemplos::luzes_da_cozinha();
    // Só as luzes, só o sol (sem o céu, que também ilumina) e os dois juntos.
    let mut so_luzes = de_dia.clone();
    so_luzes.sol.ligado = false;
    so_luzes.intensidade_ceu = 0.0;
    let mut so_sol = de_dia.clone();
    so_sol.luzes.clear();
    so_sol.intensidade_ceu = 0.0;
    let (m_luzes, m_sol) = (
        media_cpu(&cena, &camera, &so_luzes, 12),
        media_cpu(&cena, &camera, &so_sol, 12),
    );
    assert!(m_luzes > 0.0 && m_sol > 0.0, "luzes {m_luzes}, sol {m_sol}");
    // O sol com a mesma contribuição das luzes (cada uma, metade da imagem).
    de_dia.sol.intensidade = (m_luzes / m_sol) as f32;
    de_dia.intensidade_ceu = 0.0;
    let (m_luzes, m_sol, m_todas) = (
        media_cpu(
            &cena,
            &camera,
            &{
                let mut o = de_dia.clone();
                o.sol.ligado = false;
                o
            },
            12,
        ),
        media_cpu(
            &cena,
            &camera,
            &{
                let mut o = de_dia.clone();
                o.luzes.clear();
                o
            },
            12,
        ),
        media_cpu(&cena, &camera, &de_dia, 12),
    );
    assert!(
        m_luzes > 0.1 * m_todas && m_sol > 0.1 * m_todas,
        "as duas fontes têm de passar de 10 % da imagem: luzes {m_luzes}, sol {m_sol}, juntas {m_todas}"
    );
    estatistica(&Cenario {
        nome: "cozinha com sol e luzes",
        cena,
        camera,
        opcoes: de_dia,
    });
}

/// I4 da revisão do PR 51: a pilha da travessia é configurável (memória de grupo de 64 ou de 32
/// níveis, ou `var<private>`; grupos de 8 x 8 e 8 x 4) e **todas** as variantes dão a mesma travessia
/// (nos raios hostis da cozinha e no pente cheio) e a mesma imagem, bit a bit: onde a pilha mora não
/// muda nenhuma conta.
#[test]
fn todas_as_variantes_da_pilha_e_do_grupo_dao_a_mesma_travessia_e_a_mesma_imagem() {
    use vista3d::realista::indireta::gpu::{PilhaDaIndireta, VarianteDoCaminho};
    let (_g, aberto, _padrao) = precisa_de_compute!();
    let cen = cozinha();
    let bvh = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe");
    let raios = raios_hostis(&bvh, 3000, 5);
    let fontes = FontesDeLuz::de_opcoes(&cen.opcoes, bvh.origem, 512);
    let variantes = [
        (PilhaDaIndireta::Grupo, (8, 8)),
        (PilhaDaIndireta::Grupo, (8, 4)),
        (PilhaDaIndireta::Privada, (8, 8)),
        (PilhaDaIndireta::Privada, (8, 4)),
        (PilhaDaIndireta::Grupo32, (8, 8)),
        (PilhaDaIndireta::Grupo32, (8, 4)),
    ];
    let mut de_referencia = None;
    for (pilha, grupo) in variantes {
        let v = VarianteDoCaminho { grupo, pilha };
        let rotulo = v.texto();
        let caminho = CaminhoGpu::novo_com(&aberto.dispositivo, &aberto.fila, v).expect("pipeline");
        // A travessia confere com a CPU.
        let (ruins, acertos) = conferir_travessia(&caminho, &na_gpu, &bvh, &raios);
        assert!(
            ruins.is_empty(),
            "{rotulo}: {} divergências, por exemplo {:?}",
            ruins.len(),
            ruins.first()
        );
        assert!(acertos > 800, "{rotulo}: {acertos} acertos");
        // O pente que enche a pilha (64 níveis; 32 na pilha curta, que recusa o de 64).
        let (pente, alvos) = bvh_em_pente(pilha.niveis());
        let pente_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &pente, limites).expect("cabe");
        let entrada: Vec<_> = alvos
            .iter()
            .map(|(o, _, _)| (*o, [1.0, 0.0, 0.0], 1e30, false))
            .collect();
        let gpu = caminho.executar_raios(&pente_gpu, &entrada).expect("GPU");
        for ((_, tri, _), g) in alvos.iter().zip(&gpu) {
            assert_eq!(
                g.triangulo,
                Some(*tri),
                "{rotulo}: pente de {} níveis",
                pilha.niveis()
            );
        }
        // A imagem (4 amostras): a mesma de todas as variantes, bit a bit.
        let acc = {
            let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
            let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe");
            let cfg = ConfigGpu {
                largura: L,
                altura: A,
                opcoes: OpcoesCaminho::default(),
                demodular: false,
            };
            caminho
                .acumular(
                    &na_gpu,
                    &f,
                    &mut acc,
                    &cfg,
                    &Primario::Camera(&cen.camera),
                    4,
                )
                .expect("acumula");
            acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê")
        };
        let bits: Vec<u32> = acc.media_indireta().iter().map(|x| x.to_bits()).collect();
        match &de_referencia {
            None => de_referencia = Some((rotulo, bits)),
            Some((r, ref_bits)) => assert_eq!(&bits, ref_bits, "{rotulo} difere de {r}"),
        }
    }
    // A pilha curta recusa a BVH que passa dos 32 níveis dela, em vez de estourar em silêncio.
    let curta = CaminhoGpu::novo_com(
        &aberto.dispositivo,
        &aberto.fila,
        VarianteDoCaminho {
            grupo: (8, 8),
            pilha: PilhaDaIndireta::Grupo32,
        },
    )
    .expect("pipeline");
    let (pente64, _) = bvh_em_pente(64);
    let pente64_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &pente64, limites).expect("cabe");
    let e = curta
        .executar_raios(&pente64_gpu, &[([0.0; 3], [1.0, 0.0, 0.0], 1e30, false)])
        .expect_err("a pilha de 32 níveis não guarda 64");
    assert!(e.contains("64 níveis") && e.contains("grupo32"), "{e}");
}

// ---------------------------------------------------------------------------------------------
// Vidro (B3b): a luz atravessa a vidraça multiplicada pela transmissão dela
// ---------------------------------------------------------------------------------------------

const FRACAO_MEDIA_DO_VIDRO: f64 = 1.0 - 0.04 - 0.96 / 21.0;

/// Um plano horizontal quadrado de meio lado `l` em `z` (dois triângulos, voltados para cima).
fn plano_com_lado(z: f64, l: f64, aparencia: vista3d::IdAparencia) -> vista3d::MalhaMundo {
    vista3d::MalhaMundo::de_sopa_com_aparencia([
        ([[-l, -l, z], [l, -l, z], [l, l, z]], [255; 4], aparencia),
        ([[-l, -l, z], [l, l, z], [-l, l, z]], [255; 4], aparencia),
    ])
}

/// Um plano horizontal enorme em `z`.
fn plano_em(z: f64, aparencia: vista3d::IdAparencia) -> vista3d::MalhaMundo {
    plano_com_lado(z, 1.0e6, aparencia)
}

/// O piso branco (z = 0), a vidraça opcional (z = 2000, transparência `t`) e o teto opaco opcional
/// (z = 4000), todos planos infinitos.
fn planos_com_vidraca(t: Option<f32>, com_teto: bool) -> CenaVista {
    planos_com_vidraca_e_piso(t, com_teto, 1.0e6)
}

/// Como [`planos_com_vidraca`], com o piso de meio lado `lado_do_piso` mm.
fn planos_com_vidraca_e_piso(t: Option<f32>, com_teto: bool, lado_do_piso: f64) -> CenaVista {
    use vista3d::{Aparencia, ReferenciaObjeto};
    let mut cena = CenaVista::vazia();
    let piso = cena.adicionar_aparencia(Aparencia::opaca("piso", [255; 3], 1.0, 0.0));
    let mut objetos = vec![("piso", plano_com_lado(0.0, lado_do_piso, piso))];
    if com_teto {
        let teto = cena.adicionar_aparencia(Aparencia::opaca("teto", [255; 3], 1.0, 0.0));
        objetos.push(("teto", plano_em(4000.0, teto)));
    }
    if let Some(t) = t {
        let mut v = Aparencia::opaca("vidro", [255; 3], 0.05, 0.0);
        v.transparencia = t;
        let v = cena.adicionar_aparencia(v);
        objetos.push(("vidro", plano_em(2000.0, v)));
    }
    for (nome, malha) in objetos {
        cena.adicionar(
            ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            nome.into(),
            malha,
        );
    }
    cena
}

/// Uma câmera acima da vidraça olhando o piso: o raio primário cruza a vidraça (sem multiplicar) e
/// o céu, o sol e a lâmpada (todos acima da vidraça) chegam ao piso só através dela.
fn camera_acima_da_vidraca() -> CameraVista {
    CameraVista {
        olho: [0.0, 0.0, 3500.0],
        alvo: [0.0, 0.0, 0.0],
        cima: [0.0, 1.0, 0.0],
        projecao: vista3d::Projecao::Perspectiva {
            campo_de_visao: 4.0,
        },
        perto: 50.0,
        longe: 20_000.0,
    }
}

fn sol_obliquo() -> vista3d::realista::indireta::SolPlano {
    vista3d::realista::indireta::SolPlano {
        direcao: [0.3, 0.2, 0.932_737_9],
        lux: [50_000.0; 3],
        cos_raio: 0.999_989_2,
    }
}

/// Céu uniforme de 1000, o sol oblíquo e uma lâmpada pontual acima da vidraça.
fn fontes_acima_da_vidraca(bvh: &BvhPlana) -> FontesDeLuz {
    let mut opcoes = opcoes_do_cornell(QualidadeRealista::navegacao());
    opcoes.luzes = vec![vista3d::realista::Luz::pontual(
        [300.0, 100.0, 3000.0],
        12_000.0,
        4000.0,
    )];
    let mut f = FontesDeLuz::de_opcoes(&opcoes, bvh.origem, 64);
    f.ceu = vista3d::realista::indireta::TabelaDoCeu::uniforme([1000.0; 3]);
    f.sol = Some(sol_obliquo());
    f
}

#[test]
fn a_imagem_da_gpu_confere_estatisticamente_com_a_da_cpu_atras_de_uma_vidraca() {
    // O céu, o sol e a lâmpada só chegam ao piso pela vidraça (t = 0,5): a janela da GPU contra a
    // da CPU (transmissão no raio de sombra, no céu do rebatimento e o raio primário que a cruza).
    let bvh = montar(&planos_com_vidraca(Some(0.5), false), None, &opcoes_bvh()).expect("monta");
    let fontes = fontes_acima_da_vidraca(&bvh);
    estatistica_com("janela de vidro", &bvh, &fontes, &camera_acima_da_vidraca());
}

#[test]
fn a_gpu_atravessa_a_vidraca_com_a_transmissao_dela_e_o_sol_e_o_ceu_valem_menos() {
    // A razão entre o piso atrás da vidraça e o piso a céu aberto (mesma GPU, mesmas fontes): o céu
    // vale `t · 0,914` e o céu visível some do que o vidro não deixa passar. Mata o vidro tratado
    // como parede (razão 0) e como ar (razão 1).
    let (_g, aberto, caminho) = precisa_de_compute!();
    let t = 0.5f32;
    let camera = camera_acima_da_vidraca();
    let ler = |t: Option<f32>| {
        let bvh = montar(&planos_com_vidraca(t, false), None, &opcoes_bvh()).expect("monta");
        let fontes = fontes_acima_da_vidraca(&bvh);
        let l = imagem_da_gpu(caminho, aberto, &bvh, &fontes, &camera, 48, None);
        assert_eq!(l.invalidas, 0);
        l
    };
    let soma = |v: &[f32]| v.iter().map(|x| f64::from(*x)).sum::<f64>();
    let (aberto_l, vidro_l) = (ler(None), ler(Some(t)));
    let (c_aberto, c_vidro) = (
        soma(&aberto_l.media_ceu_visivel()),
        soma(&vidro_l.media_ceu_visivel()),
    );
    assert!(c_aberto > 1.0, "o céu chega ao piso aberto: {c_aberto}");
    let razao = c_vidro / c_aberto;
    let esperado = f64::from(t) * FRACAO_MEDIA_DO_VIDRO;
    assert!(
        (razao / esperado - 1.0).abs() < 0.02,
        "céu visível: razão {razao} contra {esperado}"
    );
}

/// O que `n` faces de vidro de transparência `t` deixam passar, na média sobre a direção sorteada
/// por cosseno: `t^n · 2 ∫ μ (1 − F(μ))^n dμ` com o Schlick de `F0 = 0,04` (a de `n = 1` vale
/// [`FRACAO_MEDIA_DO_VIDRO`]; a do vidro da fase A multiplica o `(1 − F)` de cada face).
fn fracao_media_de_n_faces(t: f64, n: i32) -> f64 {
    let passos = 200_000;
    let mut soma = 0.0;
    for i in 0..passos {
        let mu = (f64::from(i) + 0.5) / f64::from(passos);
        let f = 0.04 + 0.96 * (1.0 - mu).powi(5);
        soma += 2.0 * mu * (1.0 - f).powi(n);
    }
    t.powi(n) * soma / f64::from(passos)
}

/// O piso branco (z = 0) e, acima dele, um vidro **com espessura** (uma caixa de `espessura` mm com
/// o topo em z = 2000 + `espessura`: 2 faces para um raio vertical) e as vidraças finas de
/// `planos_extras` (z de cada uma, abaixo da câmera em z = 3500), todos de transparência `t`.
fn piso_com_vidro_grosso(t: Option<f32>, espessura: f64, planos_extras: &[f64]) -> CenaVista {
    use modelo::Transformacao;
    use vista3d::{Aparencia, MalhaMundo, ReferenciaObjeto};
    let mut cena = CenaVista::vazia();
    let piso = cena.adicionar_aparencia(Aparencia::opaca("piso", [255; 3], 1.0, 0.0));
    let mut objetos = vec![("piso", plano_em(0.0, piso))];
    if let Some(t) = t {
        let mut v = Aparencia::opaca("vidro", [255; 3], 0.05, 0.0);
        v.transparencia = t;
        let v = cena.adicionar_aparencia(v);
        let l = 1.0e6;
        objetos.push((
            "vidro grosso",
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(-l, -l, 2000.0),
                2.0 * l,
                2.0 * l,
                espessura,
                [255; 4],
            )
            .com_aparencia(v),
        ));
        for z in planos_extras {
            objetos.push(("vidraça fina", plano_em(*z, v)));
        }
    }
    for (nome, malha) in objetos {
        cena.adicionar(
            ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            nome.into(),
            malha,
        );
    }
    cena
}

#[test]
fn a_gpu_atravessa_o_vidro_com_espessura_e_varias_vidracas_multiplicando_cada_face() {
    // M1 da revisão do PR 67 (mutação W17: o WGSL com limite de 1 face em vez de 16). O vidro com
    // espessura (uma caixa, 2 faces por raio vertical) é o caso comum de vidro de móvel; com o limite
    // de 1 a luz atrás de todo vidro grosso sumiria na GPU. O céu visto do piso por 2 faces vale
    // `t² · média((1 − F)²)`; por 4 (a caixa e duas vidraças finas), `t⁴ · média((1 − F)⁴)`. Mata o
    // limite de 1 (razão 0 com 2 ou mais faces) e a transmissão multiplicada só uma vez por vidraça.
    let (_g, aberto, caminho) = precisa_de_compute!();
    let t = 0.8f32;
    let camera = camera_acima_da_vidraca();
    let ler = |cena: CenaVista| {
        let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
        let fontes = fontes_acima_da_vidraca(&bvh);
        let l = imagem_da_gpu(caminho, aberto, &bvh, &fontes, &camera, 48, None);
        assert_eq!(l.invalidas, 0);
        l
    };
    let soma = |v: &[f32]| v.iter().map(|x| f64::from(*x)).sum::<f64>();
    let c_aberto = soma(&ler(piso_com_vidro_grosso(None, 100.0, &[])).media_ceu_visivel());
    assert!(c_aberto > 1.0, "o céu chega ao piso aberto: {c_aberto}");
    for (rotulo, espessura, extras, faces) in [
        ("vidro grosso (2 faces)", 100.0, &[][..], 2),
        (
            "vidro grosso e duas vidraças (4 faces)",
            100.0,
            &[2500.0, 3000.0][..],
            4,
        ),
    ] {
        let c = soma(&ler(piso_com_vidro_grosso(Some(t), espessura, extras)).media_ceu_visivel());
        let razao = c / c_aberto;
        let esperado = fracao_media_de_n_faces(f64::from(t), faces);
        assert!(
            (razao / esperado - 1.0).abs() < 0.03,
            "{rotulo}: céu visível, razão {razao} contra {esperado}"
        );
    }
    // A conta de uma face confere com a constante dos outros testes.
    assert!(
        (fracao_media_de_n_faces(1.0, 1) - FRACAO_MEDIA_DO_VIDRO).abs() < 1e-4,
        "{}",
        fracao_media_de_n_faces(1.0, 1)
    );
}

#[test]
fn o_raio_de_sombra_da_gpu_multiplica_as_vidracas_e_para_no_opaco_como_a_cpu() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    // (a) Analítico: a vidraça (z = 2000, t = 0,4) e o teto opaco (z = 4000).
    let bvh = montar(&planos_com_vidraca(Some(0.4), true), None, &opcoes_bvh()).expect("monta");
    let na_gpu = BvhNaGpu::enviar(
        &aberto.dispositivo,
        &bvh,
        LimitesDeEnvio::do_dispositivo(&aberto.dispositivo),
    )
    .expect("cabe");
    let o = bvh.para_a_bvh([0.0, 0.0, 100.0]);
    let d = [0.3f32, 0.2, 0.932_737_9];
    let cos = 0.932_737_9f32;
    let f = 0.04 + 0.96 * (1.0 - cos).powi(5);
    let raios = [
        // Pára antes da vidraça (z = 100 + 0,93 t < 2000): a luz passa inteira.
        (o, d, 1000.0f32),
        // Cruza a vidraça e acaba antes do teto: só a vidraça.
        (o, d, 3000.0),
        // Passa da vidraça e bate no teto: sombra.
        (o, d, 6000.0),
        // Vertical, só a vidraça: incidência normal (F = 0,04). Fora da diagonal do quadrado (sobre a
        // aresta compartilhada os dois triângulos contariam).
        (bvh.para_a_bvh([0.0, 50.0, 100.0]), [0.0, 0.0, 1.0], 3000.0),
    ];
    let r = caminho.executar_sombras(&na_gpu, &raios).expect("GPU");
    assert_eq!(r[0], ([1.0; 3], None));
    for c in 0..3 {
        assert!((r[1].0[c] - 0.4 * (1.0 - f)).abs() < 1e-4, "{:?}", r[1]);
        assert!((r[3].0[c] - 0.4 * 0.96).abs() < 1e-4, "{:?}", r[3]);
    }
    assert!(r[1].1.is_none() && r[3].1.is_none());
    assert!(r[2].1.is_some(), "o teto opaco pára o raio: {:?}", r[2]);
    // A GPU e a CPU concordam nos quatro.
    for (g, (o, d, t)) in r.iter().zip(&raios) {
        let cpu = bvh.sombra(*o, *d, *t);
        if g.1.is_some() {
            assert_eq!(cpu, [0.0; 3]);
        } else {
            for c in 0..3 {
                assert!(
                    (g.0[c] - cpu[c]).abs() <= 1e-5 + 1e-4 * cpu[c],
                    "{g:?} {cpu:?}"
                );
            }
        }
    }

    // (b) Raios aleatórios na cozinha (que tem o vidro do forno): a GPU acha o mesmo que a CPU.
    let bvh = montar(&cozinha_de_teste(), None, &opcoes_bvh()).expect("monta");
    assert!(
        (0..bvh.triangulos.len() as u32).any(|k| bvh.e_vidro(k)),
        "a cozinha tem vidro na BVH"
    );
    let na_gpu = BvhNaGpu::enviar(
        &aberto.dispositivo,
        &bvh,
        LimitesDeEnvio::do_dispositivo(&aberto.dispositivo),
    )
    .expect("cabe");
    let (mn, mx) = (bvh.para_a_bvh(bvh.caixa.min), bvh.para_a_bvh(bvh.caixa.max));
    let mut rng = Lcg(77);
    let mut raios = Vec::new();
    for _ in 0..8000 {
        let o: [f32; 3] =
            std::array::from_fn(|e| rng.entre(f64::from(mn[e]), f64::from(mx[e])) as f32);
        let v: [f32; 3] = std::array::from_fn(|_| rng.entre(-1.0, 1.0) as f32);
        let c = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
        let t = rng.entre(100.0, 6000.0) as f32;
        raios.push((o, [v[0] / c, v[1] / c, v[2] / c], t));
    }
    // Mais 8000 raios que cruzam uma vidraça: nascem a até 300 mm de um ponto sorteado dela, em
    // qualquer direção, e vão até um pouco antes dela, nela ou até 400 mm além.
    let vidros: Vec<u32> = (0..bvh.triangulos.len() as u32)
        .filter(|k| bvh.e_vidro(*k))
        .collect();
    for _ in 0..8000 {
        let [a, b, c] = bvh.vertices(vidros[(rng.u32() as usize) % vidros.len()]);
        let (u, v) = (
            rng.proximo() as f32 * 0.8 + 0.05,
            rng.proximo() as f32 * 0.1 + 0.05,
        );
        let alvo: [f32; 3] = std::array::from_fn(|e| a[e] + u * (b[e] - a[e]) + v * (c[e] - a[e]));
        let w: [f32; 3] = std::array::from_fn(|_| rng.entre(-1.0, 1.0) as f32);
        let n = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt().max(1e-6);
        let d = [w[0] / n, w[1] / n, w[2] / n];
        let dist = rng.entre(20.0, 300.0) as f32;
        let o = [
            alvo[0] - d[0] * dist,
            alvo[1] - d[1] * dist,
            alvo[2] - d[2] * dist,
        ];
        let t = dist + rng.entre(-0.1 * f64::from(dist), 400.0) as f32;
        raios.push((o, d, t));
    }
    let r = caminho.executar_sombras(&na_gpu, &raios).expect("GPU");
    let (mut livres, mut parciais, mut bloqueados, mut ruins) = (0, 0, 0, Vec::new());
    for (g, (o, d, t)) in r.iter().zip(&raios) {
        let cpu = bvh.sombra(*o, *d, *t);
        let cpu_bloqueado = cpu == [0.0; 3];
        let igual = if g.1.is_some() {
            cpu_bloqueado
        } else {
            !cpu_bloqueado && (0..3).all(|c| (g.0[c] - cpu[c]).abs() <= 1e-5 + 1e-4 * cpu[c].abs())
        };
        if !igual {
            ruins.push(format!("o={o:?} d={d:?} t={t}: gpu {g:?} cpu {cpu:?}"));
        }
        if cpu_bloqueado {
            bloqueados += 1;
        } else if cpu == [1.0; 3] {
            livres += 1;
        } else {
            parciais += 1;
        }
    }
    // Raios que passam rente à borda de um triângulo podem divergir (`f32` na GPU): no máximo 0,3 %.
    assert!(
        ruins.len() <= raios.len() * 3 / 1000,
        "{} divergências em {}, por exemplo\n{}",
        ruins.len(),
        raios.len(),
        ruins.iter().take(4).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(
        livres > 100 && parciais > 100 && bloqueados > 100,
        "o sorteio cobre os três casos: {livres} livres, {parciais} pelo vidro, {bloqueados} opacos"
    );
}

#[test]
fn a_luz_que_cruza_a_vidraca_ate_o_teto_confere_com_a_cpu_na_gpu() {
    // O sol e a lâmpada chegam ao **teto** (o rebatimento do piso) pela vidraça: a sombra de cada um
    // multiplica a transmissão (`E_SOL_VOLTOU` e `E_LUZ`). O sol vem de baixo da vidraça (direção
    // para o sol com z < 0) e cai fora do piso pequeno, que o taparia; a lâmpada está entre o piso e
    // a vidraça. Sem a multiplicação a GPU daria a luz inteira, não a da CPU.
    let bvh = montar(
        &planos_com_vidraca_e_piso(Some(0.3), true, 500.0),
        None,
        &opcoes_bvh(),
    )
    .expect("monta");
    let mut opcoes = opcoes_do_cornell(QualidadeRealista::navegacao());
    opcoes.luzes = vec![vista3d::realista::Luz::pontual(
        [300.0, 100.0, 1000.0],
        12_000.0,
        4000.0,
    )];
    let mut fontes = FontesDeLuz::de_opcoes(&opcoes, bvh.origem, 64);
    fontes.ceu = vista3d::realista::indireta::TabelaDoCeu::uniforme([0.0; 3]);
    // Só a lâmpada (o sol, mais forte, esconderia a conta dela).
    fontes.sol = None;
    estatistica_com(
        "teto atrás da vidraça, só a lâmpada",
        &bvh,
        &fontes,
        &camera_acima_da_vidraca(),
    );
    // Só o sol.
    fontes.luzes.clear();
    let n = (0.9f32 * 0.9 + 0.43 * 0.43).sqrt();
    fontes.sol = Some(vista3d::realista::indireta::SolPlano {
        direcao: [0.9 / n, 0.0, -0.43 / n],
        lux: [50_000.0; 3],
        cos_raio: 0.999_989_2,
    });
    estatistica_com(
        "teto atrás da vidraça, só o sol",
        &bvh,
        &fontes,
        &camera_acima_da_vidraca(),
    );
}

// ---------------------------------------------------------------------------------------------
// B3b, item 5: o reservatório de luzes com visibilidade, na GPU
// ---------------------------------------------------------------------------------------------

/// O piso e uma parede alta em x de 400 a 500: a luz forte do outro lado dela está escondida.
fn piso_com_parede() -> CenaVista {
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(vista3d::Aparencia::opaca("branco", [220; 3], 0.9, 0.0));
    for (mn, mx) in [
        ([-1.0e5, -1.0e5, -50.0], [1.0e5, 1.0e5, 0.0]),
        ([400.0, -4000.0, 0.0], [500.0, 4000.0, 4000.0]),
    ] {
        let malha = vista3d::MalhaMundo::caixa_orientada(
            &modelo::Transformacao::translacao(mn[0], mn[1], mn[2]),
            mx[0] - mn[0],
            mx[1] - mn[1],
            mx[2] - mn[2],
            [255; 4],
        )
        .com_aparencia(id);
        cena.adicionar(
            vista3d::ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            "c".into(),
            malha,
        );
    }
    cena
}

fn fontes_com_luz_escondida(origem: [f64; 3]) -> FontesDeLuz {
    let o = vista3d::realista::OpcoesRealista {
        luzes: vec![
            vista3d::realista::Luz::pontual([1200.0, 0.0, 800.0], 600_000.0, 3000.0),
            vista3d::realista::Luz::pontual([-500.0, 200.0, 900.0], 8_000.0, 3000.0),
            vista3d::realista::Luz::pontual([-300.0, -400.0, 700.0], 6_000.0, 3000.0),
        ],
        ..vista3d::realista::OpcoesRealista::default()
    };
    let mut f = FontesDeLuz::de_opcoes(&o, origem, 64);
    f.ceu = vista3d::realista::indireta::TabelaDoCeu::uniforme([0.0; 3]);
    f.sol = None;
    f
}

#[test]
fn a_gpu_com_quatro_candidatos_de_luz_confere_com_a_cpu_na_cena_da_luz_escondida() {
    // O reservatório com visibilidade da GPU (a máquina de candidatos do WGSL) dá a mesma imagem da
    // CPU, com 1, 2 e 4 candidatos: a luz forte atrás da parede ilumina só o que ela vê.
    let bvh = montar(&piso_com_parede(), None, &opcoes_bvh()).expect("monta");
    let fontes = fontes_com_luz_escondida(bvh.origem);
    let camera = CameraVista {
        olho: [-900.0, 0.0, 1400.0],
        alvo: [200.0, 0.0, 200.0],
        cima: [0.0, 0.0, 1.0],
        projecao: vista3d::Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 50.0,
        longe: 20_000.0,
    };
    for candidatos in [1, 2, 4] {
        estatistica_com_opcoes(
            &format!("luz escondida, {candidatos} candidatos"),
            &bvh,
            &fontes,
            &camera,
            OpcoesCaminho {
                candidatos_de_luz: candidatos,
                ..OpcoesCaminho::default()
            },
        );
    }
}

/// O piso e uma vidraça **azul** horizontal (z = 700, `x` de -1500 a -100, `y` de -1000 a 1000,
/// transparência 0,9) sobre o trecho do piso que fica sob a luz forte de `x < 0` (a cena do teste
/// `a_escolha_entre_candidatos_e_proporcional_a_transmissao...` da CPU).
fn piso_com_vidraca_azul_sobre_uma_luz() -> CenaVista {
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(vista3d::Aparencia::opaca("branco", [220; 3], 0.9, 0.0));
    let mut v = vista3d::Aparencia::opaca("vidro", [20, 20, 255], 0.05, 0.0);
    v.transparencia = 0.9;
    let vidro = cena.adicionar_aparencia(v);
    let piso = vista3d::MalhaMundo::caixa_orientada(
        &modelo::Transformacao::translacao(-1.0e5, -1.0e5, -50.0),
        2.0e5,
        2.0e5,
        50.0,
        [255; 4],
    )
    .com_aparencia(id);
    let vidraca = vista3d::MalhaMundo::de_sopa_com_aparencia([
        (
            [
                [-1500.0, -1000.0, 700.0],
                [-100.0, -1000.0, 700.0],
                [-100.0, 1000.0, 700.0],
            ],
            [255; 4],
            vidro,
        ),
        (
            [
                [-1500.0, -1000.0, 700.0],
                [-100.0, 1000.0, 700.0],
                [-1500.0, 1000.0, 700.0],
            ],
            [255; 4],
            vidro,
        ),
    ]);
    // Uma parede branca ao fundo (y = 1500): o rebatimento do piso a atinge, e a luz que ela recebe
    // (a forte por baixo da vidraça nos pontos baixos, sem vidro nos altos) é o que a imagem mede.
    let parede = vista3d::MalhaMundo::caixa_orientada(
        &modelo::Transformacao::translacao(-1.0e5, 1500.0, 0.0),
        2.0e5,
        50.0,
        4000.0,
        [255; 4],
    )
    .com_aparencia(id);
    for (nome, malha) in [("piso", piso), ("vidraça", vidraca), ("parede", parede)] {
        cena.adicionar(
            vista3d::ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            nome.into(),
            malha,
        );
    }
    cena
}

#[test]
fn a_gpu_escolhe_o_candidato_proporcional_a_transmissao_com_vidro_colorido_e_2_e_4_candidatos() {
    // Revisão do PR 67, m1 (W15): o RIS da GPU escolhia o primeiro candidato visível em vez de
    // sortear proporcional a `τ`. Com `τ` só 0 ou 1 (a cena da luz escondida) as duas escolhas dão a
    // mesma média; com uma vidraça azul na frente da luz forte e a outra luz ao ar livre, a primeira
    // visível dá ao vermelho 61 % do certo. A GPU tem de dar a imagem da CPU com 2 e 4 candidatos.
    let bvh = montar(&piso_com_vidraca_azul_sobre_uma_luz(), None, &opcoes_bvh()).expect("monta");
    let o = vista3d::realista::OpcoesRealista {
        luzes: vec![
            vista3d::realista::Luz::pontual([-400.0, 0.0, 900.0], 100_000.0, 3000.0),
            vista3d::realista::Luz::pontual([500.0, 0.0, 900.0], 10_000.0, 3000.0),
        ],
        ..vista3d::realista::OpcoesRealista::default()
    };
    let mut fontes = FontesDeLuz::de_opcoes(&o, bvh.origem, 64);
    fontes.ceu = vista3d::realista::indireta::TabelaDoCeu::uniforme([0.0; 3]);
    fontes.sol = None;
    let camera = CameraVista {
        olho: [-300.0, -1800.0, 1400.0],
        alvo: [-300.0, 900.0, 300.0],
        cima: [0.0, 0.0, 1.0],
        projecao: vista3d::Projecao::Perspectiva {
            campo_de_visao: 50.0,
        },
        perto: 50.0,
        longe: 20_000.0,
    };
    for candidatos in [2, 4] {
        estatistica_com_opcoes(
            &format!("vidro azul, {candidatos} candidatos"),
            &bvh,
            &fontes,
            &camera,
            OpcoesCaminho {
                candidatos_de_luz: candidatos,
                ..OpcoesCaminho::default()
            },
        );
    }
}

/// MEDIDA (não é teste de regressão): o tempo da GPU (lavapipe, CPU emulando a placa: **não vale
/// para uma placa real**) com 1, 2 e 4 candidatos de luz. Rode com
/// `AXIORDOS_EXIGIR_GPU=1 cargo test -p vista3d --release --test indireta_gpu -- --ignored --nocapture medir_o_custo`.
#[test]
#[ignore = "medida; ver a especificação (B3b)"]
fn medir_o_custo_dos_candidatos_de_luz_na_gpu() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let bvh = montar(&piso_com_parede(), None, &opcoes_bvh()).expect("monta");
    let fontes = fontes_com_luz_escondida(bvh.origem);
    let camera = CameraVista {
        olho: [-900.0, 0.0, 1400.0],
        alvo: [200.0, 0.0, 200.0],
        cima: [0.0, 0.0, 1.0],
        projecao: vista3d::Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 50.0,
        longe: 20_000.0,
    };
    let cen = cozinha_noite();
    let bvh_c = montar(&cen.cena, None, &opcoes_bvh()).expect("monta");
    let fontes_c = FontesDeLuz::de_opcoes(&cen.opcoes, bvh_c.origem, 512);
    for (nome, b, f, c) in [
        ("parede com luz escondida", &bvh, &fontes, &camera),
        ("cozinha de noite", &bvh_c, &fontes_c, &cen.camera),
    ] {
        let mut base = 0.0;
        for candidatos in [1, 2, 4] {
            let o = OpcoesCaminho {
                candidatos_de_luz: candidatos,
                ..OpcoesCaminho::default()
            };
            // Aquecimento (compila o pipeline) e depois a medida.
            let _ = imagem_da_gpu_com(caminho, aberto, (b, f, c), 2, None, o);
            let t = std::time::Instant::now();
            let _ = imagem_da_gpu_com(caminho, aberto, (b, f, c), 48, None, o);
            let ms = t.elapsed().as_secs_f64() * 1e3 / 48.0;
            if candidatos == 1 {
                base = ms;
            }
            println!(
                "{nome}, {candidatos} candidatos: {ms:.2} ms por amostra ({L}x{A} pixels), {:.2} do de 1",
                ms / base
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// B3b, item 6 (M6): a normal geométrica do G-buffer dá o lado e o viés da origem
// ---------------------------------------------------------------------------------------------

/// A fração do lóbulo de cosseno em volta de `n` acima do plano z = 0 (Monte Carlo à parte; o mesmo
/// do teste da CPU).
fn fracao_do_lobulo_acima_do_horizonte(n: [f32; 3]) -> f64 {
    let c = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let n = [n[0] / c, n[1] / c, n[2] / c];
    let ref_ = if n[0].abs() < 0.9 {
        [1.0f32, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let cruz = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = cruz(n, ref_);
    let ct = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
    let t = [t[0] / ct, t[1] / ct, t[2] / ct];
    let b = cruz(n, t);
    let mut r = Lcg(99);
    let total = 400_000;
    let acima = (0..total)
        .filter(|_| {
            let (u1, u2) = (r.proximo() as f32, r.proximo() as f32);
            let (rr, fi) = (u1.sqrt(), std::f32::consts::TAU * u2);
            let (x, y, z) = (rr * fi.cos(), rr * fi.sin(), (1.0 - u1).sqrt());
            z * n[2] + x * t[2] + y * b[2] > 0.0
        })
        .count();
    acima as f64 / f64::from(total)
}

/// Um piso fino (z = 0) e um teto que emite `emissao` cd/m² (z = 4000).
fn piso_e_teto_emissivo(emissao: f32) -> CenaVista {
    let mut cena = CenaVista::vazia();
    let piso = cena.adicionar_aparencia(vista3d::Aparencia::opaca("piso", [255; 3], 1.0, 0.0));
    let mut t = vista3d::Aparencia::opaca("teto", [255; 3], 1.0, 0.0);
    t.emissao = [1.0; 3];
    t.intensidade_emissao = emissao;
    let teto = cena.adicionar_aparencia(t);
    for (nome, malha) in [
        ("piso", plano_em(0.0, piso)),
        ("teto", plano_em(4000.0, teto)),
    ] {
        cena.adicionar(
            vista3d::ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            nome.into(),
            malha,
        );
    }
    cena
}

#[test]
fn a_gpu_usa_a_normal_geometrica_do_gbuffer_para_o_lado_e_o_vies_da_origem() {
    // M6: o G-buffer de um piso com a normal de relevo apontando para baixo do plano (ângulo
    // rasante) e a geométrica +z. O compute vira a de sombreamento para o lado da geométrica e sai
    // por ela: o teto emissivo de 1000 cd/m² é visto por `g` do lóbulo (conta à parte). Sem a
    // geométrica (como antes do B3b) a origem ficava abaixo do piso e o teto sumia.
    let (_g, aberto, caminho) = precisa_de_compute!();
    let cena = piso_e_teto_emissivo(1000.0);
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: vista3d::realista::indireta::TabelaDoCeu::uniforme([0.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe");
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    // Mundo = origem da vista + (800 x_ndc, 800 y_ndc, 1000 prof): o plano z = 0 (profundidade 0).
    let origem_da_vista = [0.0, 0.0, 0.0];
    #[rustfmt::skip]
    let recorte_para_o_mundo = [
        800.0, 0.0, 0.0, 0.0,
        0.0, 800.0, 0.0, 0.0,
        0.0, 0.0, 1000.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ];
    let observador = [0.9f64, 0.0, 0.3];
    let c = (observador.iter().map(|v| v * v).sum::<f64>()).sqrt();
    let para_o_olho = [observador[0] / c, observador[1] / c, observador[2] / c];
    let relevo = [0.94f32, 0.0, -0.34];
    let virada = [-relevo[0], -relevo[1], -relevo[2]];
    let g = fracao_do_lobulo_acima_do_horizonte(virada);
    let esperado = 1000.0 * g;
    for (nome, geometrica) in [
        ("com a normal geométrica", Some([0.0f32, 0.0, 1.0])),
        ("sem ela", None),
    ] {
        let (prof, normal, base, geo) = gbuffer_sintetico(aberto, 0.0, relevo, geometrica);
        let gb = vista3d::realista::indireta::gpu::GBufferGpu {
            profundidade: &prof,
            normal_rugosidade: &normal,
            base_metalico: &base,
            normal_geometrica: geo.as_ref(),
            recorte_para_o_mundo,
            origem_da_vista,
            olho: [0.0; 3],
            perspectiva: false,
            para_o_olho,
            largura: L,
            altura: A,
            fator: 1,
        };
        let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe");
        let cfg = ConfigGpu {
            largura: L,
            altura: A,
            opcoes: OpcoesCaminho {
                rebatimentos: 1,
                roleta_a_partir_de: 99,
                so_difuso: true,
                ..OpcoesCaminho::default()
            },
            demodular: false,
        };
        caminho
            .acumular(&na_gpu, &f, &mut acc, &cfg, &Primario::GBuffer(&gb), 128)
            .expect("acumula");
        let lido = acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
        assert_eq!(lido.invalidas, 0);
        let m = lido.media_indireta();
        // O albedo do G-buffer é 0,8: a luz do teto é `0,8 · 1000 · g`.
        let media = m.chunks(3).map(|p| f64::from(p[1])).sum::<f64>() / (f64::from(L * A));
        eprintln!(
            "{nome}: luz do teto {media:.1} (esperado {:.1})",
            0.8 * esperado
        );
        if geometrica.is_some() {
            assert!(
                (media / (0.8 * esperado) - 1.0).abs() < 0.04,
                "{nome}: a luz do teto é {media}, esperado {}",
                0.8 * esperado
            );
        } else {
            // Sem a geométrica o compute faz como antes: a normal de sombreamento (virada para o olho)
            // dá o viés e o piso fica acima/abaixo conforme ela; o resultado não é o do teto de `g`.
            assert!(
                (media / (0.8 * esperado) - 1.0).abs() > 0.04,
                "sem a geométrica a luz já seria a certa ({media})"
            );
        }
    }
}

/// Um único plano que emite `emissao` cd/m² em `z`.
fn plano_emissivo_em(z: f64, emissao: f32) -> CenaVista {
    let mut cena = CenaVista::vazia();
    let mut a = vista3d::Aparencia::opaca("emissor", [255; 3], 1.0, 0.0);
    a.emissao = [1.0; 3];
    a.intensidade_emissao = emissao;
    let id = cena.adicionar_aparencia(a);
    cena.adicionar(
        vista3d::ReferenciaObjeto::Decoracao {
            malha: modelo::Id::novo(),
        },
        "emissor".into(),
        plano_em(z, id),
    );
    cena
}

#[test]
fn a_gpu_decodifica_a_normal_geometrica_que_aponta_para_baixo() {
    // W10 da revisão do PR 67 (o `decodifica_octaedro` do WGSL sem o ramo `z < 0`): um teto visto
    // de baixo tem a geométrica `-z`, que o octaedro guarda dobrada. A de relevo (de sombreamento)
    // aponta para cima, do lado errado: o compute a vira para o lado da geométrica e o piso emissivo
    // de 1000 cd/m² (2000 mm abaixo) é visto por `g` do lóbulo (conta à parte, a do teste de cima
    // espelhada). Com a geométrica decodificada errada (`(1, 1, -1)/√3`) a normal de relevo nem seria
    // virada e o lóbulo olharia para cima: só `1 − g` (~0,33) da luz em vez de `g` (~0,67).
    let (_g, aberto, caminho) = precisa_de_compute!();
    let bvh = montar(&plano_emissivo_em(-2000.0, 1000.0), None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: vista3d::realista::indireta::TabelaDoCeu::uniforme([0.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("cabe");
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    #[rustfmt::skip]
    let recorte_para_o_mundo = [
        800.0, 0.0, 0.0, 0.0,
        0.0, 800.0, 0.0, 0.0,
        0.0, 0.0, 1000.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ];
    // O observador está abaixo do plano z = 0, de lado.
    let c = (0.9f64 * 0.9 + 0.3 * 0.3).sqrt();
    let para_o_olho = [0.9 / c, 0.0, -0.3 / c];
    let relevo = [0.94f32, 0.0, 0.34];
    // O lóbulo em volta de `-relevo` (já do lado da geométrica, para baixo): a fração dele abaixo
    // do horizonte é o que o piso emissivo recebe.
    let g = 1.0 - fracao_do_lobulo_acima_do_horizonte([-relevo[0], -relevo[1], -relevo[2]]);
    let esperado = 0.8 * 1000.0 * g;
    let (prof, normal, base, geo) = gbuffer_sintetico(aberto, 0.0, relevo, Some([0.0, 0.0, -1.0]));
    let gb = vista3d::realista::indireta::gpu::GBufferGpu {
        profundidade: &prof,
        normal_rugosidade: &normal,
        base_metalico: &base,
        normal_geometrica: geo.as_ref(),
        recorte_para_o_mundo,
        origem_da_vista: [0.0, 0.0, 0.0],
        olho: [0.0; 3],
        perspectiva: false,
        para_o_olho,
        largura: L,
        altura: A,
        fator: 1,
    };
    let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe");
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho {
            rebatimentos: 1,
            roleta_a_partir_de: 99,
            so_difuso: true,
            ..OpcoesCaminho::default()
        },
        demodular: false,
    };
    caminho
        .acumular(&na_gpu, &f, &mut acc, &cfg, &Primario::GBuffer(&gb), 128)
        .expect("acumula");
    let lido = acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
    assert_eq!(lido.invalidas, 0);
    let media = lido
        .media_indireta()
        .chunks(3)
        .map(|p| f64::from(p[1]))
        .sum::<f64>()
        / f64::from(L * A);
    eprintln!("teto visto de baixo: luz do piso {media:.1} (esperado {esperado:.1}, g = {g:.3})");
    assert!(g > 0.6 && g < 0.75, "o caso discrimina (g = {g})");
    assert!(
        (media / esperado - 1.0).abs() < 0.04,
        "a luz do piso é {media}, esperado {esperado}"
    );
}

#[test]
fn a_origem_do_rebatimento_da_gpu_sai_pela_geometrica_e_nao_escorre_pela_de_sombreamento() {
    // W5 da revisão do PR 67 (o WGSL com a origem `s.p + s.n * vies` e o lado ainda pela
    // geométrica): o equivalente do teste da CPU. Todos os pixels caem no mesmo ponto (a escala x/y
    // do recorte é 10⁻³ mm), o relevo é quase rasante (`n · ng = 0,005`) e há uma parede fina a meio
    // viés do ponto, do lado para onde o relevo aponta: o lóbulo vai quase todo para a parede e o
    // ponto vê ~0; com a origem escorregada pela normal de sombreamento (viés de 4 mm, já depois da
    // parede) veria ~metade do teto emissivo.
    let (_g, aberto, caminho) = precisa_de_compute!();
    let fontes = FontesDeLuz {
        ceu: vista3d::realista::indireta::TabelaDoCeu::uniforme([0.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let f = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("fontes");
    let sem_parede = montar(&piso_e_teto_emissivo(1000.0), None, &opcoes_bvh()).expect("monta");
    let vies = f64::from(sem_parede.vies_mm);
    assert!(vies > 1.0, "o viés desta cena é de milímetros: {vies}");
    let mut com = piso_e_teto_emissivo(1000.0);
    let parede = com.adicionar_aparencia(vista3d::Aparencia::opaca("parede", [255; 3], 1.0, 0.0));
    let l = 1.0e5;
    let x = vies / 2.0;
    com.adicionar(
        vista3d::ReferenciaObjeto::Decoracao {
            malha: modelo::Id::novo(),
        },
        "parede".into(),
        vista3d::MalhaMundo::de_sopa_com_aparencia([
            ([[x, -l, 0.0], [x, l, 0.0], [x, l, l]], [255; 4], parede),
            ([[x, -l, 0.0], [x, l, l], [x, -l, l]], [255; 4], parede),
        ]),
    );
    let com_parede = montar(&com, None, &opcoes_bvh()).expect("monta");
    assert_eq!(com_parede.vies_mm, sem_parede.vies_mm);
    #[rustfmt::skip]
    let recorte_para_o_mundo = [
        1.0e-3, 0.0, 0.0, 0.0,
        0.0, 1.0e-3, 0.0, 0.0,
        0.0, 0.0, 1000.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ];
    let relevo = [1.0f32, 0.0, 0.005];
    let para_o_olho = {
        let c = (0.9f64 * 0.9 + 0.3 * 0.3).sqrt();
        [0.9 / c, 0.0, 0.3 / c]
    };
    let esperado = 0.8 * 1000.0 * fracao_do_lobulo_acima_do_horizonte(relevo);
    let luz = |bvh: &BvhPlana| -> f64 {
        let na_gpu = BvhNaGpu::enviar(&aberto.dispositivo, bvh, limites).expect("cabe");
        let (prof, normal, base, geo) =
            gbuffer_sintetico(aberto, 0.0, relevo, Some([0.0, 0.0, 1.0]));
        let gb = vista3d::realista::indireta::gpu::GBufferGpu {
            profundidade: &prof,
            normal_rugosidade: &normal,
            base_metalico: &base,
            normal_geometrica: geo.as_ref(),
            recorte_para_o_mundo,
            origem_da_vista: [0.0; 3],
            olho: [0.0; 3],
            perspectiva: false,
            para_o_olho,
            largura: L,
            altura: A,
            fator: 1,
        };
        let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, L, A, limites).expect("cabe");
        let cfg = ConfigGpu {
            largura: L,
            altura: A,
            opcoes: OpcoesCaminho {
                rebatimentos: 1,
                roleta_a_partir_de: 99,
                so_difuso: true,
                ..OpcoesCaminho::default()
            },
            demodular: false,
        };
        caminho
            .acumular(&na_gpu, &f, &mut acc, &cfg, &Primario::GBuffer(&gb), 128)
            .expect("acumula");
        let lido = acc.ler(&aberto.dispositivo, &aberto.fila).expect("lê");
        assert_eq!(lido.invalidas, 0);
        lido.media_indireta()
            .chunks(3)
            .map(|p| f64::from(p[1]))
            .sum::<f64>()
            / f64::from(L * A)
    };
    let (livre, tapada) = (luz(&sem_parede), luz(&com_parede));
    eprintln!(
        "rasante na GPU: sem parede {livre:.1} (esperado {esperado:.1}), com parede {tapada:.1}"
    );
    assert!(
        (livre / esperado - 1.0).abs() < 0.04,
        "sem a parede a luz é {livre}, esperado {esperado}"
    );
    assert!(
        tapada < 0.03 * livre,
        "a parede a meio viés tapa o lóbulo: {tapada} contra {livre} sem ela (a origem escorregou?)"
    );
}
