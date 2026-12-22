//! Conversão de unidades entre o núcleo e o nosso modelo. É o ÚNICO ponto de conversão do modelo livre.
//!
//! O núcleo SketchCraft trabalha em metros `f64`. O nosso modelo guarda chapas em `modelo::Medida` (inteiro em
//! micrômetros) e posições em milímetros `f64`. Toda conversão passa por aqui, para que a regra (divisão, não
//! multiplicação por 1e-6; arredondamento ao micrômetro) fique num lugar só.

use glam::DVec3;
use modelo::Medida;

/// Micrômetros em um metro.
const UM_POR_METRO: f64 = 1_000_000.0;

/// Milímetros em um metro.
const MM_POR_METRO: f64 = 1000.0;

/// Medida de chapa para metros. Divide por 1e6: a divisão é arredondada corretamente pelo processador, e a
/// multiplicação por 1e-6 não é exata.
pub fn medida_para_metros(medida: Medida) -> f64 {
    f64::from(medida.um()) / UM_POR_METRO
}

/// Metros para medida de chapa, arredondada ao micrômetro mais próximo. Devolve `None` para número não finito
/// ou quando o resultado não cabe no `i32` (acima de cerca de ±2147 m).
pub fn metros_para_medida(metros: f64) -> Option<Medida> {
    if !metros.is_finite() {
        return None;
    }
    let um = (metros * UM_POR_METRO).round();
    if um < f64::from(i32::MIN) || um > f64::from(i32::MAX) {
        return None;
    }
    // A conversão é exata: `um` é inteiro e está dentro da faixa do i32 (conferido acima).
    Some(Medida::de_um(um as i32))
}

/// Milímetros para metros.
pub fn mm_para_metros(mm: f64) -> f64 {
    mm / MM_POR_METRO
}

/// Metros para milímetros.
pub fn metros_para_mm(metros: f64) -> f64 {
    metros * MM_POR_METRO
}

/// Ponto em milímetros (como guardado no nosso modelo) para o vetor do núcleo, em metros.
pub fn ponto_mm_para_metros(ponto: [f64; 3]) -> DVec3 {
    DVec3::new(
        mm_para_metros(ponto[0]),
        mm_para_metros(ponto[1]),
        mm_para_metros(ponto[2]),
    )
}

/// Vetor do núcleo, em metros, para ponto em milímetros.
pub fn ponto_metros_para_mm(ponto: DVec3) -> [f64; 3] {
    [
        metros_para_mm(ponto.x),
        metros_para_mm(ponto.y),
        metros_para_mm(ponto.z),
    ]
}
