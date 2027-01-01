//! A câmera da foto final: confere o olho, o alvo e o ângulo, e monta a câmera do JSON.
//!
//! Na foto 360° (`panorama`), a câmera é a do olho para o alvo no giro horizontal: a projeção e o
//! "cima" da vista não contam. O JSON sai equirretangular, com o alvo na altura do olho e o "cima"
//! de Y para cima (glTF).

use modelo::Projecao;
use vista3d::{CameraVista, V3};

use crate::cena::{Camera, ProjecaoDaCamera, Saida, para_gltf, para_gltf_direcao};
use crate::projeto::{ErroDaFoto, subtrai};

/// Confere a câmera e devolve a projeção que vai no JSON. Sem `panorama`, a perspectiva tem de ter
/// ângulo de 1 a 170 graus, o "cima" não pode ser quase zero, e olho e alvo não podem estar a menos
/// de 0,01 mm. Com `panorama`, vale [`conferir_panorama`].
pub(crate) fn conferir_camera(
    c: &CameraVista,
    panorama: bool,
) -> Result<ProjecaoDaCamera, ErroDaFoto> {
    if panorama {
        conferir_panorama(c)?;
        return Ok(ProjecaoDaCamera::Equirretangular);
    }
    let fov = match c.projecao {
        Projecao::Perspectiva { campo_de_visao } => campo_de_visao,
        Projecao::Ortogonal { .. } => return Err(ErroDaFoto::VistaParalela),
    };
    let finito = |v: V3| v.iter().all(|x| x.is_finite());
    if !finito(c.olho) || !finito(c.alvo) || !finito(c.cima) {
        return Err(ErroDaFoto::CameraInvalida(
            "há um valor que não é número".into(),
        ));
    }
    let distancia = (0..3)
        .map(|k| (c.olho[k] - c.alvo[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    if distancia < 0.01 {
        return Err(ErroDaFoto::CameraInvalida(
            "o olho está a menos de 0,01 mm do alvo".into(),
        ));
    }
    let comprimento_cima = c.cima.iter().map(|x| x * x).sum::<f64>().sqrt();
    if comprimento_cima <= 1e-6 {
        return Err(ErroDaFoto::CameraInvalida(
            "o vetor de cima tem comprimento quase zero".into(),
        ));
    }
    if !(fov.is_finite() && (1.0..=170.0).contains(&fov)) {
        return Err(ErroDaFoto::CameraInvalida(format!(
            "ângulo de {fov} graus fora de 1 a 170"
        )));
    }
    Ok(ProjecaoDaCamera::Perspectiva {
        campo_de_visao_graus: fov as f32,
    })
}

/// A foto 360°: vista paralela é aceita, e o ângulo e o "cima" não são conferidos. Olho e alvo têm de
/// ser finitos, e a distância horizontal (X e Y) entre eles tem de ser de ao menos 0,01 mm, senão a
/// câmera olha reto para cima ou para baixo.
fn conferir_panorama(c: &CameraVista) -> Result<(), ErroDaFoto> {
    let finito = |v: V3| v.iter().all(|x| x.is_finite());
    if !finito(c.olho) || !finito(c.alvo) {
        return Err(ErroDaFoto::CameraInvalida(
            "há um valor que não é número".into(),
        ));
    }
    let horizontal = ((c.olho[0] - c.alvo[0]).powi(2) + (c.olho[1] - c.alvo[1]).powi(2)).sqrt();
    if horizontal < 0.01 {
        return Err(ErroDaFoto::CameraInvalida(
            "a câmera olha reto para cima ou para baixo".into(),
        ));
    }
    Ok(())
}

/// A foto 360° tem de sair 2:1 (a largura é o dobro da altura; `checked_mul` evita o estouro), com
/// pelo menos 64 pixels de largura, e o tamanho com a sobra de cada lado não passa de 64 milhões de
/// pixels. A sobra é a mesma do adaptador: `max(16, largura / 64)` colunas de cada lado.
pub(crate) fn conferir_saida_do_panorama(saida: &Saida) -> Result<(), ErroDaFoto> {
    let invalida = |m: &str| Err(ErroDaFoto::OpcaoInvalida(m.into()));
    if saida.altura.checked_mul(2) != Some(saida.largura) {
        return invalida("a foto 360° precisa ter a largura igual ao dobro da altura");
    }
    let largura = u64::from(saida.largura);
    let altura = u64::from(saida.altura);
    if largura < 64 {
        return invalida("a foto 360° precisa ter pelo menos 64 pixels de largura");
    }
    let sobra = (largura / 64).max(16);
    if (largura + 2 * sobra) * altura > 64_000_000 {
        return invalida("a foto 360° é grande demais");
    }
    Ok(())
}

/// O olho e o alvo como saem no JSON (com a origem subtraída e em f32) têm de ser finitos: um número
/// grande demais para f32 vira infinito e o leitor recusaria a cena depois de gravar a pasta.
pub(crate) fn conferir_camera_no_gltf(c: &CameraVista, origem: V3) -> Result<(), ErroDaFoto> {
    for (campo, p) in [("camera.olho", c.olho), ("camera.alvo", c.alvo)] {
        if !para_gltf(subtrai(p, origem)).iter().all(|x| x.is_finite()) {
            return Err(ErroDaFoto::OpcaoInvalida(format!(
                "{campo}: fora da faixa de números que a cena aceita"
            )));
        }
    }
    Ok(())
}

/// A câmera do JSON, no espaço do `.glb` (com a origem subtraída). Na equirretangular, o alvo vai
/// para a altura do olho (o horizonte fica nivelado) e o "cima" é Y para cima.
pub(crate) fn camera_gltf(
    c: &CameraVista,
    origem: V3,
    projecao: ProjecaoDaCamera,
    exposicao_ev: f32,
) -> Camera {
    let (alvo, cima) = match projecao {
        ProjecaoDaCamera::Equirretangular => ([c.alvo[0], c.alvo[1], c.olho[2]], [0.0, 1.0, 0.0]),
        ProjecaoDaCamera::Perspectiva { .. } => (c.alvo, para_gltf_direcao(c.cima)),
    };
    Camera {
        olho: para_gltf(subtrai(c.olho, origem)),
        alvo: para_gltf(subtrai(alvo, origem)),
        cima,
        projecao,
        exposicao_ev,
    }
}
