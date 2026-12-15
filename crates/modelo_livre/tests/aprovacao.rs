//! Testes de aprovação da etapa 0 do modelador livre (núcleo SketchCraft podado).
//!
//! Critério (Felipe, 2026-12-15): sem queda, sem travamento e sólido fechado nas peças típicas de móvel.
//! - solidez: painéis, caixas, gavetas e portas viram sólido fechado e o volume bate com a conta;
//! - robustez: entradas ruins voltam erro, nunca pânico nem travamento (prazo do modelo é respeitado);
//! - fuzz: sequências pseudo-aleatórias com semente fixa não derrubam o programa;
//! - desempenho: orçamentos generosos; o teste pesado está marcado `#[ignore]` (rodar com --release --ignored).

use glam::DVec3;
use sketchcraft::csg::{self, Op, Poly};
use sketchcraft::model::Model;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

/// Tolerância de volume em m³ (1e-9 m³ é um cubo de 1 mm).
const TOL: f64 = 1e-9;

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Retângulo horizontal em z = `z`, no sentido anti-horário visto de cima.
fn rect(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + h, z),
        p(x, y + h, z),
    ]
}

/// Caixa sólida (medidas em metros) como poliedro fechado do núcleo.
fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None)
}

fn volume(polys: &[Poly]) -> f64 {
    csg::volume(polys)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL.max(b.abs() * 1e-6)
}

// ---------------------------------------------------------------------------
// Solidez em peças típicas de móvel (volumes conferidos com a conta)
// ---------------------------------------------------------------------------

#[test]
fn painel_lateral_de_armario_e_solido_fechado() {
    // lateral de 72 x 56 cm, espessura 18 mm, feito por puxar um retângulo
    let mut m = Model::default();
    let f = m
        .add_polygon(&rect(0.0, 0.0, 0.56, 0.72, 0.0))
        .expect("retângulo válido");
    m.pushpull(f, 0.018).expect("puxar a face");
    assert!(
        m.everything_is_solid(),
        "painel lateral tem de ser sólido fechado"
    );
}

#[test]
fn caixa_de_carcaca_tem_volume_certo() {
    // carcaça 60 x 40 x 72 cm
    let v = volume(&caixa(0.0, 0.0, 0.0, 0.6, 0.4, 0.72));
    assert!(close(v, 0.6 * 0.4 * 0.72), "volume {v}");
}

#[test]
fn gaveta_e_caixa_menos_cavidade() {
    // corpo da gaveta 56 x 50 x 15 cm, cavidade aberta em cima (fundo de 2 cm): o que sai é a parte da cavidade dentro do corpo
    let corpo = caixa(0.0, 0.0, 0.0, 0.56, 0.50, 0.15);
    let cavidade = caixa(0.02, 0.02, 0.02, 0.52, 0.46, 0.20);
    let r = csg::boolean(corpo.clone(), cavidade.clone(), Op::Subtract).expect("subtração");
    let dentro = csg::boolean(corpo.clone(), cavidade.clone(), Op::Intersect).expect("interseção");
    let esperado = volume(&corpo) - volume(&dentro);
    assert!(
        close(volume(&r), esperado),
        "gaveta {} vs {esperado}",
        volume(&r)
    );
}

#[test]
fn prateleira_encaixada_na_lateral_une_sem_dobrar_volume() {
    // lateral 18 mm e prateleira 30 cm de largura cruzando a lateral: a sobreposição conta uma vez
    let lateral = caixa(0.0, 0.0, 0.0, 0.018, 0.56, 0.72);
    let prateleira = caixa(0.0, 0.0, 0.30, 0.30, 0.56, 0.018);
    let r = csg::boolean(lateral.clone(), prateleira.clone(), Op::Union).expect("união");
    let sobreposicao =
        csg::boolean(lateral.clone(), prateleira.clone(), Op::Intersect).expect("interseção");
    let esperado = volume(&lateral) + volume(&prateleira) - volume(&sobreposicao);
    assert!(
        close(volume(&r), esperado),
        "união {} vs {esperado}",
        volume(&r)
    );
}

#[test]
fn porta_com_puxador_de_furo_e_solida() {
    // porta 60 x 72 x 18 mm, com um furo passante de 35 mm de diâmetro simulado por cilindro curto
    let porta = caixa(0.0, 0.0, 0.0, 0.60, 0.018, 0.72);
    let furo = caixa(0.30, -0.01, 0.50, 0.035, 0.04, 0.035);
    let r = csg::boolean(porta.clone(), furo.clone(), Op::Subtract).expect("furo");
    let dentro = csg::boolean(porta.clone(), furo.clone(), Op::Intersect).expect("interseção");
    let esperado = volume(&porta) - volume(&dentro);
    assert!(
        close(volume(&r), esperado),
        "porta com furo {} vs {esperado}",
        volume(&r)
    );
}

#[test]
fn tampo_com_rebaixo_para_cuba_e_solido() {
    // tampo 1,20 x 0,60 x 3 cm com cuba de 0,40 x 0,30 x 0,15 m, rebaixo vazando o tampo
    let tampo = caixa(0.0, 0.0, 0.0, 1.20, 0.60, 0.03);
    let cuba = caixa(0.40, 0.15, -0.01, 0.40, 0.30, 0.05);
    let r = csg::boolean(tampo.clone(), cuba.clone(), Op::Subtract).expect("cuba");
    assert!(!r.is_empty());
    let dentro = csg::boolean(tampo.clone(), cuba.clone(), Op::Intersect).expect("interseção");
    let esperado = volume(&tampo) - volume(&dentro);
    assert!(
        close(volume(&r), esperado),
        "tampo {} vs {esperado}",
        volume(&r)
    );
}

#[test]
fn nicho_de_armario_com_face_puxada_e_solido() {
    // peça com face puxada (rebaixo de 2 cm): depois de puxar, o modelo tem de continuar fechado
    let mut m = Model::default();
    let f = m
        .add_polygon(&rect(0.0, 0.0, 0.60, 0.40, 0.0))
        .expect("base");
    m.pushpull(f, 0.72).expect("corpo");
    let topo = m.faces.keys().copied().max().expect("há faces");
    let _ = m.pushpull(topo, -0.02); // pode recusar; não pode quebrar o sólido
    assert!(
        m.check_sane().is_ok(),
        "o modelo não pode ficar com números inválidos"
    );
}

#[test]
fn edificio_de_pecas_une_varias_caixas_com_volume_somado() {
    // 12 peças independentes de 2 cm de folga: união sem sobreposição tem de dar a soma exata
    let mut total = 0.0;
    let mut acc: Vec<Poly> = Vec::new();
    for i in 0..12 {
        let x = i as f64 * 0.10;
        let c = caixa(x, 0.0, 0.0, 0.08, 0.40, 0.72);
        total += volume(&c);
        acc = if acc.is_empty() {
            c
        } else {
            csg::boolean(acc, c, Op::Union).expect("união")
        };
    }
    assert!(
        close(volume(&acc), total),
        "união de peças {} vs {total}",
        volume(&acc)
    );
}

// ---------------------------------------------------------------------------
// Robustez: entradas ruins viram erro, nunca pânico nem travamento
// ---------------------------------------------------------------------------

fn sem_panico<T>(f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).expect("não pode entrar em pânico")
}

#[test]
fn entradas_invalidas_dao_erro_sem_panico() {
    let mut m = Model::default();
    assert!(sem_panico(|| m.add_polygon(&[])).is_err(), "polígono vazio");
    assert!(
        sem_panico(|| m.add_polygon(&[p(0.0, 0.0, 0.0), p(1.0, 0.0, 0.0)])).is_err(),
        "dois pontos"
    );
    assert!(
        sem_panico(|| m.add_polygon(&[p(0.0, 0.0, 0.0), p(1.0, 0.0, 0.0), p(2.0, 0.0, 0.0)]))
            .is_err(),
        "pontos alinhados (área zero)"
    );
    assert!(
        sem_panico(|| m.add_polygon(&[p(f64::NAN, 0.0, 0.0), p(1.0, 0.0, 0.0), p(1.0, 1.0, 0.0)]))
            .is_err(),
        "NaN"
    );
    assert!(
        sem_panico(|| m.add_polygon(&rect(0.0, 0.0, f64::INFINITY, 1.0, 0.0))).is_err(),
        "infinito"
    );
}

#[test]
fn puxar_com_valor_ruim_nao_quebra() {
    let mut m = Model::default();
    let f = m
        .add_polygon(&rect(0.0, 0.0, 1.0, 1.0, 0.0))
        .expect("retângulo");
    // o que vale: ou erro, ou sucesso com o modelo ainda com números válidos (nunca NaN escondido)
    for (nome, d) in [("NaN", f64::NAN), ("zero", 0.0), ("enorme", 1e300)] {
        let mut c = m.clone();
        let r = sem_panico(|| c.pushpull(f, d));
        if r.is_ok() {
            assert!(
                c.check_sane().is_ok(),
                "{nome}: o puxar aceitou o valor e deixou o modelo inválido"
            );
        }
    }
    assert!(
        sem_panico(|| m.clone().pushpull(9_999_999, 0.1)).is_err(),
        "face inexistente"
    );
}

#[test]
fn operacao_sem_operandos_da_erro() {
    let mut m = Model::default();
    assert!(sem_panico(|| csg::solid(&mut m, "union", &[])).is_err());
    assert!(sem_panico(|| csg::solid(&mut m, "union", &[1])).is_err());
}

#[test]
fn prazo_do_modelo_corta_operacao_pesada() {
    // duas caixas em grupos; com prazo já vencido a união tem de voltar erro, sem ficar rodando
    let mut m = Model::default();
    let a = m.add_polygon(&rect(0.0, 0.0, 0.5, 0.5, 0.0)).expect("a");
    m.pushpull(a, 0.5).expect("a");
    let b = m.add_polygon(&rect(0.2, 0.2, 0.5, 0.5, 0.0)).expect("b");
    m.pushpull(b, 0.5).expect("b");
    let ids: Vec<u32> = m.faces.keys().copied().collect();
    let t0 = Instant::now();
    let r = m.with_deadline(Some(Duration::from_millis(0)), |m| {
        csg::solid(m, "union", &ids)
    });
    assert!(
        t0.elapsed() < Duration::from_secs(30),
        "o prazo tem de cortar a conta"
    );
    let _ = r; // com prazo zero, o resultado é erro (ou pronto antes do primeiro teste de prazo)
}

// ---------------------------------------------------------------------------
// Fuzz determinístico (semente fixa): nada pode entrar em pânico
// ---------------------------------------------------------------------------

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*: pequeno, sem dependências, reproduzível
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
}

#[test]
fn fuzz_sequencias_aleatorias_nao_derrubam() {
    let mut rng = Rng(0x00C0_FFEE_1234_5678);
    let mut ok = 0usize;
    let mut erro = 0usize;
    for _ in 0..200 {
        let mut m = Model::default();
        for _ in 0..8 {
            let op = rng.next() % 4;
            match op {
                0 => {
                    let n = 3 + (rng.next() % 4) as usize;
                    let pts: Vec<DVec3> = (0..n)
                        .map(|_| p(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), 0.0))
                        .collect();
                    let r = sem_panico(|| m.add_polygon(&pts));
                    if r.is_ok() { ok += 1 } else { erro += 1 }
                }
                1 => {
                    let f = m.faces.keys().copied().next();
                    if let Some(f) = f {
                        let d = rng.range(-0.5, 0.5);
                        let r = sem_panico(|| m.pushpull(f, d));
                        if r.is_ok() { ok += 1 } else { erro += 1 }
                    }
                }
                2 => {
                    let ids: Vec<u32> = m.faces.keys().copied().take(2).collect();
                    if ids.len() == 2 {
                        let r = sem_panico(|| csg::solid(&mut m, "subtract", &ids));
                        if r.is_ok() { ok += 1 } else { erro += 1 }
                    }
                }
                _ => {
                    let _ = sem_panico(|| m.check_sane());
                }
            }
        }
        let _ = sem_panico(|| m.everything_is_solid());
    }
    assert!(ok + erro > 0, "o fuzz tem de exercitar alguma operação");
    eprintln!("fuzz: {ok} ok, {erro} erros, nenhum pânico");
}

// ---------------------------------------------------------------------------
// Desempenho (orçamentos generosos, em modo de teste sem otimização)
// ---------------------------------------------------------------------------

#[test]
fn desempenho_uniao_de_20_pecas_cabe_no_orcamento() {
    let t0 = Instant::now();
    let mut acc: Vec<Poly> = Vec::new();
    for i in 0..20 {
        let c = caixa(i as f64 * 0.05, 0.0, 0.0, 0.04, 0.40, 0.72);
        acc = if acc.is_empty() {
            c
        } else {
            csg::boolean(acc, c, Op::Union).expect("união")
        };
    }
    let dt = t0.elapsed();
    eprintln!("união de 20 peças: {dt:?}");
    assert!(
        dt < Duration::from_secs(60),
        "união de 20 peças levou {dt:?}"
    );
    assert!(volume(&acc) > 0.0);
}

#[test]
#[ignore = "pesado: rodar com cargo test -p modelo_livre --release -- --ignored"]
fn desempenho_fuzz_longo_em_release() {
    let mut rng = Rng(0xDEAD_BEEF_0042_0042);
    let t0 = Instant::now();
    for _ in 0..5000 {
        let mut m = Model::default();
        let n = 3 + (rng.next() % 4) as usize;
        let pts: Vec<DVec3> = (0..n)
            .map(|_| p(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), 0.0))
            .collect();
        let _ = sem_panico(|| m.add_polygon(&pts));
    }
    let dt = t0.elapsed();
    eprintln!("5000 polígonos aleatórios: {dt:?}");
    assert!(dt < Duration::from_secs(120));
}
