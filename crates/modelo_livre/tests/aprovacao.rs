//! Testes de aprovação da etapa 0 do modelador livre (núcleo SketchCraft podado).
//!
//! Critério (Felipe, 2026-12-15): sem queda, sem travamento e sólido fechado nas peças típicas de móvel.
//! - solidez: cada peça vira grupo no modelo, o modelo passa em `everything_is_solid` e o volume bate
//!   com um valor calculado à mão (constante na tabela de cada teste, nunca pelo próprio kernel);
//! - robustez: entradas ruins voltam erro, nunca pânico; o prazo do modelo corta uma operação pesada;
//! - fuzz: sequências pseudo-aleatórias com semente fixa não derrubam nem deixam número inválido no modelo;
//! - desempenho: orçamentos generosos; o teste pesado está marcado `#[ignore]`.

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

/// Retângulo horizontal em z = `z`, anti-horário visto de cima.
fn rect(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + h, z),
        p(x, y + h, z),
    ]
}

/// Caixa sólida (medidas em metros, canto mínimo em x, y, z) como poliedro fechado do núcleo.
fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL.max(b.abs() * 1e-6)
}

/// Põe a peça no modelo como grupo, confere que o modelo é sólido fechado e que o volume do grupo
/// é o esperado. Devolve o id do grupo.
fn peca_solida(m: &mut Model, polys: &[Poly], esperado: f64, nome: &str) -> u32 {
    let gid =
        csg::to_group(m, polys, nome).unwrap_or_else(|e| panic!("{nome}: não virou grupo: {e}"));
    assert!(
        m.everything_is_solid(),
        "{nome}: o modelo não é sólido fechado"
    );
    let v = csg::solid_info(m, gid).unwrap_or_else(|| panic!("{nome}: sem volume"));
    assert!(
        close(v, esperado),
        "{nome}: volume {v} m³, esperado {esperado} m³"
    );
    gid
}

fn sem_panico<T>(f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).expect("não pode entrar em pânico")
}

// ---------------------------------------------------------------------------
// Solidez e volume em peças típicas de móvel (valores calculados à mão)
// ---------------------------------------------------------------------------

#[test]
fn painel_lateral_puxado_de_retangulo_e_solido() {
    // lateral 56 x 72 cm, espessura 18 mm: retângulo puxado 1,8 cm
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
fn carcaca_60_40_72_tem_volume_certo() {
    // 0,60 x 0,40 x 0,72 = 0,1728 m³
    let mut m = Model::default();
    peca_solida(
        &mut m,
        &caixa(0.0, 0.0, 0.0, 0.60, 0.40, 0.72),
        0.1728,
        "carcaça",
    );
}

#[test]
fn gaveta_com_cavidade_aberta_em_cima() {
    // corpo 0,56 x 0,50 x 0,15 = 0,042 m³; cavidade 0,52 x 0,46 x 0,13 dentro do corpo = 0,031096 m³
    // (a cavidade passa do topo, então só a parte dentro do corpo sai). Sobra 0,010904 m³.
    let corpo = caixa(0.0, 0.0, 0.0, 0.56, 0.50, 0.15);
    let cavidade = caixa(0.02, 0.02, 0.02, 0.52, 0.46, 0.20);
    let r = csg::boolean(corpo, cavidade, Op::Subtract).expect("subtração");
    let mut m = Model::default();
    peca_solida(&mut m, &r, 0.010904, "gaveta");
}

#[test]
fn prateleira_cruzando_lateral_nao_conta_a_sobreposicao_duas_vezes() {
    // lateral 0,018 x 0,56 x 0,72 = 0,0072576 m³; prateleira 0,30 x 0,56 x 0,018 = 0,003024 m³;
    // sobreposição 0,018 x 0,56 x 0,018 = 0,00018144 m³. União = 0,01010016 m³.
    let lateral = caixa(0.0, 0.0, 0.0, 0.018, 0.56, 0.72);
    let prateleira = caixa(0.0, 0.0, 0.30, 0.30, 0.56, 0.018);
    let r = csg::boolean(lateral, prateleira, Op::Union).expect("união");
    let mut m = Model::default();
    peca_solida(&mut m, &r, 0.01010016, "lateral com prateleira");
}

#[test]
fn porta_com_furo_passante_e_solida() {
    // porta 0,60 x 0,018 x 0,72 = 0,007776 m³; furo 0,035 x 0,018 x 0,035 dentro da porta = 0,00002205 m³
    let porta = caixa(0.0, 0.0, 0.0, 0.60, 0.018, 0.72);
    let furo = caixa(0.30, -0.01, 0.50, 0.035, 0.04, 0.035);
    let r = csg::boolean(porta, furo, Op::Subtract).expect("furo");
    let mut m = Model::default();
    peca_solida(&mut m, &r, 0.00775395, "porta com furo");
}

#[test]
fn tampo_com_recorte_passante_para_cuba_e_solido() {
    // tampo 1,20 x 0,60 x 0,03 = 0,0216 m³; cuba 0,40 x 0,30 x 0,03 dentro do tampo = 0,0036 m³
    let tampo = caixa(0.0, 0.0, 0.0, 1.20, 0.60, 0.03);
    let cuba = caixa(0.40, 0.15, -0.01, 0.40, 0.30, 0.05);
    let r = csg::boolean(tampo, cuba, Op::Subtract).expect("cuba");
    let mut m = Model::default();
    peca_solida(&mut m, &r, 0.018, "tampo com cuba");
}

#[test]
fn doze_pecas_separadas_somam_o_volume_exato() {
    // 12 caixas 0,08 x 0,40 x 0,72 = 0,02304 m³ cada, sem sobreposição: 0,27648 m³
    let mut m = Model::default();
    let mut acc: Vec<Poly> = Vec::new();
    for i in 0..12 {
        let c = caixa(i as f64 * 0.10, 0.0, 0.0, 0.08, 0.40, 0.72);
        acc = if acc.is_empty() {
            c
        } else {
            csg::boolean(acc, c, Op::Union).expect("união")
        };
    }
    peca_solida(&mut m, &acc, 0.27648, "doze peças");
}

#[test]
fn girar_peca_mantem_solido_e_volume() {
    // a rotação não pode abrir a peça nem mudar o volume
    let mut m = Model::default();
    let gid = peca_solida(
        &mut m,
        &caixa(0.0, 0.0, 0.0, 0.60, 0.40, 0.72),
        0.1728,
        "carcaça para girar",
    );
    m.rotate(&[gid], p(0.3, 0.2, 0.0), p(0.0, 0.0, 1.0), 33.0)
        .expect("girar");
    assert!(m.everything_is_solid(), "girar abriu a peça");
    let v = csg::solid_info(&mut m, gid).expect("volume depois de girar");
    assert!(close(v, 0.1728), "girar mudou o volume: {v}");
}

// ---------------------------------------------------------------------------
// Robustez: entradas ruins viram erro, nunca pânico nem travamento
// ---------------------------------------------------------------------------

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
        "pontos alinhados"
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
    // ou erro, ou sucesso com o modelo ainda com números válidos (nunca NaN escondido)
    for (nome, d) in [
        ("NaN", f64::NAN),
        ("infinito", f64::INFINITY),
        ("zero", 0.0),
        ("enorme", 1e300),
        ("negativo enorme", -1e300),
    ] {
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
fn offset_caminho_e_escala_com_numero_ruim_dao_erro() {
    let mut m = Model::default();
    let f = m
        .add_polygon(&rect(0.0, 0.0, 1.0, 1.0, 0.0))
        .expect("retângulo");
    assert!(
        sem_panico(|| m.clone().offset(f, f64::NAN)).is_err(),
        "offset NaN"
    );
    assert!(
        sem_panico(|| m
            .clone()
            .follow_me(f, &[p(0.0, 0.0, 0.0), p(f64::NAN, 0.0, 1.0)], false))
        .is_err(),
        "caminho NaN"
    );
    assert!(
        sem_panico(|| m.clone().follow_me(
            f,
            &[p(0.0, 0.0, 0.0), p(0.0, 0.0, f64::INFINITY)],
            false
        ))
        .is_err(),
        "caminho infinito"
    );
    let mut c = m.clone();
    let r = sem_panico(|| c.transform(&[f], glam::DMat4::from_scale(DVec3::splat(f64::NAN))));
    assert!(r.is_err(), "escala NaN tem de dar erro");
    assert!(
        c.check_sane().is_ok(),
        "escala NaN deixou o modelo inválido"
    );
    let mut d = m.clone();
    assert!(
        sem_panico(|| d.duplicate(&[f], p(f64::INFINITY, 0.0, 0.0))).is_err(),
        "cópia com deslocamento infinito"
    );
    assert!(
        d.check_sane().is_ok(),
        "cópia infinita deixou o modelo inválido"
    );
}

#[test]
fn operacao_sem_operandos_da_erro() {
    let mut m = Model::default();
    assert!(sem_panico(|| csg::solid(&mut m, "union", &[])).is_err());
    assert!(sem_panico(|| csg::solid(&mut m, "union", &[1])).is_err());
}

#[test]
fn prazo_do_modelo_corta_uniao_pesada_e_sem_prazo_ela_termina() {
    // 12 caixas sobrepostas em grupos: com prazo zero a união para logo na entrada; com prazo de 2 ms
    // ela para ou termina, mas volta em tempo curto; sem prazo, a mesma união termina e dá um sólido.
    let mut m = Model::default();
    let mut gids = Vec::new();
    for i in 0..12 {
        let polys = caixa(i as f64 * 0.04, 0.0, 0.0, 0.10, 0.40, 0.72);
        gids.push(csg::to_group(&mut m, &polys, &format!("caixa {i}")).expect("grupo"));
    }
    let parado = m.with_deadline(Some(Duration::from_millis(0)), |m| {
        csg::solid(m, "union", &gids)
    });
    let err = parado.expect_err("com prazo zero a união tem de parar");
    assert!(err.to_string().contains("too long"), "mensagem: {err}");

    // Numa cópia: em máquina rápida a união termina dentro dos 2 ms e consome os grupos do modelo.
    let mut copia = m.clone();
    let t1 = Instant::now();
    let curto = copia.with_deadline(Some(Duration::from_millis(2)), |m| {
        csg::solid(m, "union", &gids)
    });
    let dt1 = t1.elapsed();
    eprintln!(
        "união com prazo de 2 ms: {dt1:?}, resultado: {}",
        if curto.is_ok() { "terminou" } else { "parou" }
    );
    assert!(
        dt1 < Duration::from_secs(20),
        "o prazo de 2 ms não cortou a união: {dt1:?}"
    );

    let t0 = Instant::now();
    let pronto = csg::solid(&mut m, "union", &gids).expect("sem prazo a união termina");
    let dt = t0.elapsed();
    eprintln!("união de 12 caixas sobrepostas sem prazo: {dt:?}");
    assert!(dt < Duration::from_secs(120), "união levou {dt:?}");
    assert!(!pronto.is_empty());
    assert!(m.check_sane().is_ok());
}

// ---------------------------------------------------------------------------
// Fuzz determinístico (semente fixa): nada pode entrar em pânico nem deixar número inválido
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
fn fuzz_sequencias_aleatorias_nao_derrubam_nem_deixam_numero_invalido() {
    let mut rng = Rng(0x00C0_FFEE_1234_5678);
    let (mut ok, mut erro) = (0usize, 0usize);
    for _ in 0..120 {
        let mut m = Model::default();
        let mut grupos: Vec<u32> = Vec::new();
        for _ in 0..10 {
            let r: Result<(), String> = match rng.next() % 4 {
                0 => {
                    // caixa aleatória de 1 mm a 1,5 m, como grupo
                    let (w, d, h) = (
                        rng.range(0.001, 1.5),
                        rng.range(0.001, 1.5),
                        rng.range(0.001, 1.5),
                    );
                    let (x, y) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
                    let polys = caixa(x, y, 0.0, w, d, h);
                    match sem_panico(|| csg::to_group(&mut m, &polys, "fuzz")) {
                        Ok(g) => {
                            grupos.push(g);
                            Ok(())
                        }
                        Err(e) => Err(e.to_string()),
                    }
                }
                1 if grupos.len() >= 2 => {
                    let a = grupos[(rng.next() % grupos.len() as u64) as usize];
                    let b = grupos[(rng.next() % grupos.len() as u64) as usize];
                    if a == b {
                        continue;
                    }
                    let op = ["union", "subtract", "intersect"][(rng.next() % 3) as usize];
                    match sem_panico(|| csg::solid(&mut m, op, &[a, b])) {
                        Ok(ids) => {
                            grupos.extend(ids);
                            Ok(())
                        }
                        Err(e) => Err(e.to_string()),
                    }
                }
                2 if !grupos.is_empty() => {
                    let g = grupos[(rng.next() % grupos.len() as u64) as usize];
                    let deg = rng.range(-720.0, 720.0);
                    sem_panico(|| m.rotate(&[g], DVec3::ZERO, DVec3::new(0.3, 0.5, 0.8), deg))
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                }
                _ => Ok(()),
            };
            match r {
                Ok(()) => ok += 1,
                Err(_) => erro += 1,
            }
            // depois de cada passo, o modelo não pode ter número inválido
            assert!(
                sem_panico(|| m.check_sane()).is_ok(),
                "o modelo ficou com número inválido depois de um passo"
            );
        }
    }
    assert!(ok > 0 && erro > 0, "o fuzz tem de exercitar sucesso e erro");
    eprintln!("fuzz: {ok} passos ok, {erro} erros, nenhum pânico, nenhum número inválido");
}

// ---------------------------------------------------------------------------
// Desempenho (orçamentos generosos)
// ---------------------------------------------------------------------------

#[test]
#[ignore = "pesado: rodar com cargo test -p modelo_livre --release -- --ignored"]
fn desempenho_caixas_como_grupos_em_release() {
    let mut rng = Rng(0xDEAD_BEEF_0042_0042);
    let t0 = Instant::now();
    for _ in 0..3000 {
        let mut m = Model::default();
        let (w, d, h) = (
            rng.range(0.001, 1.5),
            rng.range(0.001, 1.5),
            rng.range(0.001, 1.5),
        );
        let polys = caixa(0.0, 0.0, 0.0, w, d, h);
        let _ = sem_panico(|| csg::to_group(&mut m, &polys, "longo"));
    }
    let dt = t0.elapsed();
    eprintln!("3000 caixas como grupos: {dt:?}");
    assert!(dt < Duration::from_secs(120));
}
