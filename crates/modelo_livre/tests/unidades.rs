//! Testes da conversão de unidades (`src/unidades.rs`).

use glam::DVec3;
use modelo::Medida;
use modelo_livre::unidades::{
    medida_para_metros, metros_para_medida, metros_para_mm, mm_para_metros, ponto_metros_para_mm,
    ponto_mm_para_metros,
};

/// Gerador xorshift64*: pequeno, sem dependências, com semente fixa.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

fn ida_e_volta(um: i32) -> Option<Medida> {
    metros_para_medida(medida_para_metros(Medida::de_um(um)))
}

#[test]
fn ida_e_volta_exata_nos_extremos_do_i32_e_no_zero() {
    for um in [
        i32::MIN,
        i32::MIN + 1,
        -1_000_000_000,
        -1,
        0,
        1,
        1_000_000_000,
        i32::MAX - 1,
        i32::MAX,
    ] {
        assert_eq!(
            ida_e_volta(um),
            Some(Medida::de_um(um)),
            "ida e volta de {um} µm"
        );
    }
}

#[test]
fn ida_e_volta_exata_num_intervalo_denso_de_200_mm() {
    // ±200 mm em micrômetros: 400 001 valores, todos os inteiros do intervalo
    for um in -200_000..=200_000 {
        assert_eq!(
            ida_e_volta(um),
            Some(Medida::de_um(um)),
            "ida e volta de {um} µm"
        );
    }
}

#[test]
fn ida_e_volta_exata_numa_amostra_de_um_milhao_em_todo_o_i32() {
    let mut rng = Rng(0x5EED_1A00_0000_0001);
    for _ in 0..1_000_000 {
        let um = rng.next_u64() as u32 as i32;
        assert_eq!(
            ida_e_volta(um),
            Some(Medida::de_um(um)),
            "ida e volta de {um} µm"
        );
    }
}

#[test]
fn medida_para_metros_divide_por_um_milhao() {
    // 716,5 mm = 716 500 µm = 0,7165 m
    assert_eq!(medida_para_metros(Medida::de_um(716_500)), 0.7165);
    assert_eq!(medida_para_metros(Medida::de_um(-1)), -1e-6);
}

#[test]
fn metros_para_medida_arredonda_ao_micrometro_mais_proximo() {
    // 0,0000004 m = 0,4 µm -> 0; 0,0000006 m = 0,6 µm -> 1
    assert_eq!(metros_para_medida(0.0000004), Some(Medida::de_um(0)));
    assert_eq!(metros_para_medida(0.0000006), Some(Medida::de_um(1)));
    assert_eq!(metros_para_medida(-0.0000006), Some(Medida::de_um(-1)));
}

#[test]
fn metros_para_medida_recusa_nao_finito_e_o_que_nao_cabe_no_i32() {
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(metros_para_medida(v), None, "{v} não tem medida");
    }
    // o limite do i32 em µm é 2147,483647 m
    assert_eq!(
        metros_para_medida(2147.483647),
        Some(Medida::de_um(i32::MAX))
    );
    assert_eq!(metros_para_medida(2147.483648), None);
    assert_eq!(
        metros_para_medida(-2147.483648),
        Some(Medida::de_um(i32::MIN))
    );
    assert_eq!(metros_para_medida(-2147.484), None);
    assert_eq!(metros_para_medida(1e300), None);
}

#[test]
fn zero_e_zero_nos_dois_sentidos() {
    assert_eq!(medida_para_metros(Medida::ZERO), 0.0);
    assert_eq!(metros_para_medida(0.0), Some(Medida::ZERO));
    assert_eq!(mm_para_metros(0.0), 0.0);
    assert_eq!(metros_para_mm(0.0), 0.0);
}

#[test]
fn milimetros_e_metros_com_a_divisao_de_mil() {
    assert_eq!(mm_para_metros(1500.0), 1.5);
    assert_eq!(metros_para_mm(1.5), 1500.0);
    assert!((mm_para_metros(0.1) - 0.0001).abs() < 1e-18);
}

#[test]
fn ponto_vai_e_volta_em_milimetros() {
    let p = [716.5, -1200.25, 0.0];
    let m = ponto_mm_para_metros(p);
    assert_eq!(m, DVec3::new(0.7165, -1.20025, 0.0));
    // o retorno passa por uma multiplicação: a comparação é a menos de 1e-9 mm
    let volta = ponto_metros_para_mm(m);
    for (a, b) in volta.iter().zip(p.iter()) {
        assert!((a - b).abs() < 1e-9, "{a} não volta a {b}");
    }
}

#[test]
fn residuo_de_conta_volta_ao_inteiro_certo() {
    // 6000 somas de 0,1 mm (em metros, 0,0001 m) dão 600 mm, com resíduo de ponto flutuante.
    let mut metros = 0.0;
    for _ in 0..6000 {
        metros += mm_para_metros(0.1);
    }
    let mm = metros_para_mm(metros);
    assert!(
        (mm - 600.0).abs() < 1e-6,
        "a conta de ponto flutuante já desviou: {mm} mm"
    );
    assert_eq!(metros_para_medida(metros), Some(Medida::de_um(600_000)));

    // e 0,1 m somado 3000 vezes, com outro resíduo, volta ao 300 000 mm certo na medida em micrômetros
    let mut metros = 0.0;
    for _ in 0..3000 {
        metros += 0.1;
    }
    assert_eq!(metros_para_medida(metros), Some(Medida::de_um(300_000_000)));

    // 599,9999999 mm (resíduo) arredonda ao micrômetro de 600 mm
    assert_eq!(
        metros_para_medida(0.5999999999),
        Some(Medida::de_um(600_000))
    );
}
