//! Sombras do sol em cascata (*cascaded shadow maps*): matemática pura, sem GPU.
//!
//! O volume visível da câmera é fatiado em até 4 cascatas por profundidade (esquema "prático" de
//! Zhang et al.: mistura de divisão logarítmica e uniforme). Cada cascata tem a sua projeção
//! **ortogonal** na direção do sol, enquadrando uma **esfera** que envolve a fatia.
//!
//! # Estabilidade (sem tremor)
//!
//! - O raio da esfera depende só da forma da fatia (campo de visão, proporção e divisões), nunca da
//!   orientação da câmera: girar a câmera não muda o tamanho do texel. As divisões dependem do
//!   alcance da cena; com `alcance_estavel` elas também não mudam numa órbita em torno do alvo.
//! - O centro da esfera, no plano da luz, é **encaixado na grade de texels**: o mapa só anda em
//!   múltiplos inteiros de texel, então uma aresta de sombra não "nada" quando a câmera anda.
//!
//! # Profundidade
//!
//! O plano próximo da luz fica no ponto da caixa da cena mais próximo do sol (todo objeto entre a
//! cena e o sol projeta sombra, mesmo fora da fatia visível). O passe de sombra **não** usa viés de
//! profundidade (o pipeline tem `DepthBiasState::default()`): o viés contra acne é todo aplicado no
//! sombreamento, deslocando o ponto receptor ao longo da normal e em direção ao sol, em múltiplos do
//! texel (`desloca_receptor` em `shader.wgsl`); a chapa de 15 a 18 mm não "descola" da sombra.

use crate::camera::CameraVista;
use crate::matematica::{
    Caixa3, Mat4, V3, cruz, dot, escalar, inversa, normalizar, somar, subtrair,
};

/// Número máximo de cascatas (o tamanho dos arrays do shader).
pub const CASCATAS_MAXIMAS: usize = 4;
/// Degrau, em mm, do arredondamento do alcance das sombras.
const DEGRAU_DO_ALCANCE_MM: f64 = 500.0;
/// O começo das cascatas nunca fica mais perto que isto (mm), mesmo com o plano próximo menor.
const MENOR_PERTO_MM: f64 = 100.0;

/// Uma cascata pronta para desenhar e para consultar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cascata {
    /// Mundo (relativo à origem da malha) → recorte da luz (x, y em −1..1; z em 0..1).
    pub matriz: Mat4,
    /// Profundidade de visão (mm, ao longo da direção da câmera) onde a cascata termina.
    pub fim_mm: f64,
    /// Raio da esfera que envolve a fatia, em mm.
    pub raio_mm: f64,
    /// Lado de um texel do mapa, em mm.
    pub texel_mm: f64,
}

/// Divisões das cascatas: o fim de cada uma, de `perto` a `longe` (o último é `longe`).
/// `lambda` = 1 é logarítmica pura, 0 é uniforme. Com `perto <= 0` (câmera paralela) é uniforme.
pub fn divisoes(perto: f64, longe: f64, n: usize, lambda: f64) -> Vec<f64> {
    let n = n.clamp(1, CASCATAS_MAXIMAS);
    (1..=n)
        .map(|i| {
            let f = i as f64 / n as f64;
            let uniforme = perto + (longe - perto) * f;
            if perto > 0.0 {
                let log = perto * (longe / perto).powf(f);
                lambda * log + (1.0 - lambda) * uniforme
            } else {
                uniforme
            }
        })
        .collect()
}

/// Configuração das cascatas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConfigCascatas {
    pub quantidade: usize,
    /// Lado do mapa de cada cascata, em texels.
    pub tamanho: u32,
    /// Mistura entre divisão logarítmica (1) e uniforme (0).
    pub lambda: f64,
    /// Alcance máximo das sombras a partir da câmera, em mm.
    pub distancia_maxima_mm: f64,
    /// `true`: o alcance não depende do azimute da câmera, então girar em órbita em torno do alvo
    /// não muda o raio das cascatas (navegação). `false`: o alcance acompanha o que a cena ocupa
    /// na direção de visão (texel menor; para a imagem final, que não gira).
    pub alcance_estavel: bool,
}

/// Profundidades de visão (`mín`, `máx`) que a caixa da cena pode ter, **sem depender do azimute**
/// da câmera (alcance "estável", para navegar).
///
/// A profundidade de um ponto `p` é `(p − olho)·f = (alvo − olho)·f + (p − alvo)·f` (`f` é a
/// direção de visão), e a maior projeção de `p − alvo` sobre um `f` de inclinação `θ` fixa,
/// girando o azimute, é `|horizontal| cosθ + vertical sinθ`. Numa órbita em torno do alvo (mesma
/// altura, mesma distância) o alcance fica constante e o raio das cascatas não muda, então as
/// bordas das sombras não saltam; ao aproximar, afastar ou inclinar a câmera ele só muda aos
/// saltos de 0,5 m. O preço é pagar o pior azimute: com o alvo na parede do fundo de uma sala, o
/// alcance cobre a sala toda "atrás" do alvo, e o texel das cascatas sai de 1,8 a 2 vezes maior
/// que o do alcance justo; com a câmera perto de um móvel (olho a 1 m) chega a 3,7 vezes.
fn alcance_estavel(camera: &CameraVista, caixa: &Caixa3) -> (f64, f64) {
    let frente = camera.direcao_de_visao();
    let a = dot(subtrair(camera.alvo, camera.olho), frente);
    let sen = frente[2].clamp(-1.0, 1.0);
    let cos = (1.0 - sen * sen).sqrt();
    let (mut maior_frente, mut maior_tras) = (0.0f64, 0.0f64);
    for p in caixa.cantos() {
        let (dx, dy, dz) = (
            p[0] - camera.alvo[0],
            p[1] - camera.alvo[1],
            p[2] - camera.alvo[2],
        );
        let horizontal = dx.hypot(dy);
        maior_frente = maior_frente.max(horizontal * cos + dz * sen);
        maior_tras = maior_tras.max(horizontal * cos - dz * sen);
    }
    (a - maior_tras, a + maior_frente)
}

/// Profundidades de visão (`mín`, `máx`) que a caixa da cena ocupa **nesta** direção de visão
/// (alcance "justo", para a imagem final: texel menor, mas muda com a orientação da câmera).
fn alcance_justo(camera: &CameraVista, caixa: &Caixa3) -> (f64, f64) {
    let frente = camera.direcao_de_visao();
    let (mut d_min, mut d_max) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in caixa.cantos() {
        let d = dot(subtrair(p, camera.olho), frente);
        d_min = d_min.min(d);
        d_max = d_max.max(d);
    }
    (d_min, d_max)
}

/// Cascatas de uma câmera para um sol. `origem` é a origem da malha na GPU (as matrizes saem
/// relativas a ela); `para_o_sol` é a direção unitária **para** o sol; `caixa` é a caixa da
/// cena. `None` se a cena está vazia ou a câmera é degenerada.
pub fn calcular(
    camera: &CameraVista,
    aspecto: f64,
    origem: V3,
    para_o_sol: V3,
    caixa: &Caixa3,
    cfg: &ConfigCascatas,
) -> Option<Vec<Cascata>> {
    if caixa.e_vazia() || cfg.tamanho == 0 {
        return None;
    }
    let inv = inversa(&camera.matriz_visao_projecao(aspecto))?;
    let n_ndc = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let cantos = |z: f64| -> [V3; 4] {
        let mut r = [[0.0; 3]; 4];
        for (k, c) in n_ndc.iter().enumerate() {
            r[k] = crate::matematica::transformar_ponto(&inv, [c[0], c[1], z]);
        }
        r
    };
    let (perto_c, longe_c) = (cantos(0.0), cantos(1.0));

    // Alcance em profundidade de visão. O fim é arredondado para cima em degraus de 0,5 m, e o
    // começo da perspectiva é o plano próximo (não depende da cena).
    let (d_min, d_max) = if cfg.alcance_estavel {
        alcance_estavel(camera, caixa)
    } else {
        alcance_justo(camera, caixa)
    };
    let degrau = |x: f64| (x / DEGRAU_DO_ALCANCE_MM).ceil() * DEGRAU_DO_ALCANCE_MM;
    let d_perto = if camera.perto > 0.0 {
        camera.perto.max(MENOR_PERTO_MM)
    } else {
        camera
            .perto
            .max((d_min / DEGRAU_DO_ALCANCE_MM).floor() * DEGRAU_DO_ALCANCE_MM)
    };
    let mut d_longe = camera
        .longe
        .min(degrau(d_max))
        .min(d_perto.max(0.0) + cfg.distancia_maxima_mm);
    if d_longe <= d_perto + 1.0 || d_longe.is_nan() {
        d_longe = d_perto + 1.0;
    }
    let fins = divisoes(d_perto, d_longe, cfg.quantidade, cfg.lambda);

    // Base da luz: `fwd` é a direção em que a luz anda (do sol para a cena).
    let fwd = normalizar(escalar(para_o_sol, -1.0));
    let referencia = if fwd[2].abs() < 0.99 {
        [0.0, 0.0, 1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let direita = normalizar(cruz(fwd, referencia));
    let cima = cruz(direita, fwd);
    // Extensão da cena ao longo da luz.
    let (mut z_min, mut z_max) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in caixa.cantos() {
        let z = dot(p, fwd);
        z_min = z_min.min(z);
        z_max = z_max.max(z);
    }

    let dn = camera.perto;
    let df = camera.longe;
    let largura_planos = df - dn;
    if largura_planos.abs() < 1e-9 {
        return None;
    }
    let mut saida = Vec::with_capacity(fins.len());
    let mut inicio = d_perto;
    for fim in fins {
        // Cantos da fatia [inicio, fim] (interpolação linear entre os planos da câmera).
        let mut pontos = [[0.0; 3]; 8];
        for (lado, d) in [inicio, fim].into_iter().enumerate() {
            let t = (d - dn) / largura_planos;
            for k in 0..4 {
                let a = perto_c[k];
                let b = longe_c[k];
                pontos[lado * 4 + k] = somar(a, escalar(subtrair(b, a), t));
            }
        }
        let mut centro = [0.0; 3];
        for p in pontos {
            centro = somar(centro, p);
        }
        let centro = escalar(centro, 1.0 / 8.0);
        let mut raio = 0.0f64;
        for p in pontos {
            let d = subtrair(p, centro);
            raio = raio.max(dot(d, d).sqrt());
        }
        // Arredonda para cima: o raio não muda por erro numérico quando a câmera gira.
        let raio = ((raio * 16.0).ceil() / 16.0).max(1.0);
        let texel = 2.0 * raio / f64::from(cfg.tamanho);
        // Centro no plano da luz, encaixado na grade de texels.
        let cx = (dot(centro, direita) / texel).floor() * texel;
        let cy = (dot(centro, cima) / texel).floor() * texel;
        let cz = dot(centro, fwd);
        let perto_luz = z_min.min(cz - raio);
        let longe_luz = (cz + raio).max(perto_luz + 1.0);
        let prof = longe_luz - perto_luz;

        let mut m = [0.0; 16];
        m[0] = direita[0] / raio;
        m[4] = direita[1] / raio;
        m[8] = direita[2] / raio;
        m[12] = (dot(origem, direita) - cx) / raio;
        m[1] = cima[0] / raio;
        m[5] = cima[1] / raio;
        m[9] = cima[2] / raio;
        m[13] = (dot(origem, cima) - cy) / raio;
        m[2] = fwd[0] / prof;
        m[6] = fwd[1] / prof;
        m[10] = fwd[2] / prof;
        m[14] = (dot(origem, fwd) - perto_luz) / prof;
        m[15] = 1.0;
        let _ = z_max;
        saida.push(Cascata {
            matriz: m,
            fim_mm: fim,
            raio_mm: raio,
            texel_mm: texel,
        });
        inicio = fim;
    }
    Some(saida)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::matematica::{recortar, transformar_ponto};
    use modelo::Projecao;

    fn camera(olho: V3, alvo: V3) -> CameraVista {
        CameraVista {
            olho,
            alvo,
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 52.0,
            },
            perto: 100.0,
            longe: 30_000.0,
        }
    }

    fn cena() -> Caixa3 {
        Caixa3 {
            min: [0.0, 0.0, 0.0],
            max: [4200.0, 3400.0, 2700.0],
        }
    }

    fn cfg(n: usize) -> ConfigCascatas {
        ConfigCascatas {
            quantidade: n,
            tamanho: 2048,
            lambda: 0.6,
            distancia_maxima_mm: 30_000.0,
            alcance_estavel: false,
        }
    }

    fn sol() -> V3 {
        normalizar([0.5, -0.3, 0.7])
    }

    #[test]
    fn as_divisoes_crescem_e_terminam_no_longe() {
        let d = divisoes(100.0, 8000.0, 4, 0.6);
        assert_eq!(d.len(), 4);
        assert!(d.windows(2).all(|w| w[0] < w[1]));
        assert!((d[3] - 8000.0).abs() < 1e-9);
        // Logarítmica pura: a primeira cascata é mais curta que a uniforme.
        assert!(d[0] < 100.0 + 7900.0 / 4.0);
        // Câmera paralela com plano próximo negativo: uniforme.
        let p = divisoes(-1000.0, 3000.0, 2, 0.6);
        assert_eq!(p, vec![1000.0, 3000.0]);
        assert_eq!(divisoes(1.0, 10.0, 99, 0.5).len(), CASCATAS_MAXIMAS);
    }

    #[test]
    fn cada_fatia_visivel_cabe_na_sua_cascata() {
        let cam = camera([2550.0, 3320.0, 1500.0], [2150.0, 0.0, 1080.0]);
        let o = [2150.0, 1000.0, 1000.0];
        let c = calcular(&cam, 16.0 / 9.0, o, sol(), &cena(), &cfg(4)).expect("cascatas");
        assert_eq!(c.len(), 4);
        // Pontos da cena dentro de cada fatia caem dentro do recorte (-1..1) da sua cascata.
        let frente = cam.direcao_de_visao();
        let vp = cam.matriz_visao_projecao(16.0 / 9.0);
        let mut inicio = 100.0;
        for casc in &c {
            let mut testados = 0;
            for ix in 0..=8 {
                for iy in 0..=8 {
                    for iz in 0..=4 {
                        let p = [
                            4200.0 * f64::from(ix) / 8.0,
                            3400.0 * f64::from(iy) / 8.0,
                            2700.0 * f64::from(iz) / 4.0,
                        ];
                        let d = dot(subtrair(p, cam.olho), frente);
                        let r = recortar(&vp, p);
                        let visivel =
                            r[3] > 0.0 && (r[0] / r[3]).abs() <= 1.0 && (r[1] / r[3]).abs() <= 1.0;
                        if visivel && d >= inicio && d <= casc.fim_mm {
                            let rel = subtrair(p, o);
                            let q = transformar_ponto(&casc.matriz, rel);
                            assert!(
                                q[0].abs() <= 1.0 + 1e-6 && q[1].abs() <= 1.0 + 1e-6,
                                "{p:?} {q:?}"
                            );
                            assert!((0.0..=1.0).contains(&q[2]), "z {q:?}");
                            testados += 1;
                        }
                    }
                }
            }
            assert!(testados > 0, "cascata sem pontos de teste");
            inicio = casc.fim_mm;
        }
    }

    #[test]
    fn o_mapa_so_anda_em_texels_inteiros_quando_a_camera_anda() {
        let cam_a = camera([2550.0, 3320.0, 1500.0], [2150.0, 0.0, 1080.0]);
        let o = [2000.0, 1000.0, 1000.0];
        let a = calcular(&cam_a, 16.0 / 9.0, o, sol(), &cena(), &cfg(4)).expect("a");
        // Câmera deslocada por uma fração de texel e depois girada um pouco: o raio não muda
        // (a forma da fatia é a mesma) e a fase da grade continua igual.
        for (dx, dy, dz) in [(0.37, 0.11, 0.0), (3.9, -2.2, 1.7), (-41.3, 7.7, 0.4)] {
            let cam_b = camera(
                [2550.0 + dx, 3320.0 + dy, 1500.0 + dz],
                [2150.0 + dx * 1.3, 0.0 + dy, 1080.0 + dz],
            );
            let b = calcular(&cam_b, 16.0 / 9.0, o, sol(), &cena(), &cfg(4)).expect("b");
            for (ca, cb) in a.iter().zip(&b) {
                // Passos pequenos não mudam as divisões (o alcance só salta de 0,5 em 0,5 m).
                assert_eq!(
                    ca.raio_mm, cb.raio_mm,
                    "o texel não pode mudar por um passo pequeno"
                );
                // Um ponto fixo do mundo cai na mesma fração de texel nas duas matrizes.
                let ponto = [1234.5, 987.6, 543.2];
                let fase = |c: &Cascata| {
                    let q = transformar_ponto(&c.matriz, subtrair(ponto, o));
                    let (tx, ty) = (q[0] * 1024.0, q[1] * 1024.0);
                    (tx - tx.floor(), ty - ty.floor())
                };
                let (fa, fb) = (fase(ca), fase(cb));
                let perto = |x: f64, y: f64| (x - y).abs() < 1e-3 || (x - y).abs() > 1.0 - 1e-3;
                assert!(perto(fa.0, fb.0) && perto(fa.1, fb.1), "{fa:?} {fb:?}");
            }
        }
    }

    #[test]
    fn girar_a_camera_nao_muda_o_tamanho_do_texel() {
        // Mesmo lugar, direções de visão diferentes: o alcance (por projeção da caixa da cena)
        // pode mudar, então compara as cascatas de mesma divisão com `distancia_maxima_mm` fixa.
        let o = [0.0; 3];
        let mut c = cfg(3);
        c.distancia_maxima_mm = 5000.0;
        let a = calcular(
            &camera([2000.0, -3000.0, 1500.0], [2000.0, 0.0, 1000.0]),
            1.5,
            o,
            sol(),
            &cena(),
            &c,
        )
        .expect("a");
        let b = calcular(
            &camera([2000.0, -3000.0, 1500.0], [4000.0, 1000.0, 1000.0]),
            1.5,
            o,
            sol(),
            &cena(),
            &c,
        )
        .expect("b");
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.fim_mm, y.fim_mm);
            assert_eq!(x.raio_mm, y.raio_mm);
        }
    }

    /// Câmera numa órbita de `passo` graus em torno do alvo, na mesma altura e distância.
    fn camera_em_orbita(passo: f64) -> CameraVista {
        let base = camera([2550.0, 3320.0, 1500.0], [2150.0, 600.0, 1080.0]);
        let (dx, dy) = (base.olho[0] - base.alvo[0], base.olho[1] - base.alvo[1]);
        let a = passo.to_radians();
        CameraVista {
            olho: [
                base.alvo[0] + dx * a.cos() - dy * a.sin(),
                base.alvo[1] + dx * a.sin() + dy * a.cos(),
                base.olho[2],
            ],
            ..base
        }
    }

    #[test]
    fn numa_orbita_o_raio_e_as_divisoes_das_cascatas_nao_mudam_com_o_alcance_estavel() {
        let mut c = cfg(4);
        c.alcance_estavel = true;
        let o = [2000.0, 1000.0, 1000.0];
        let referencia = calcular(&camera_em_orbita(0.0), 16.0 / 9.0, o, sol(), &cena(), &c)
            .expect("referência");
        for passo in 0..360 {
            let k = calcular(
                &camera_em_orbita(f64::from(passo)),
                16.0 / 9.0,
                o,
                sol(),
                &cena(),
                &c,
            )
            .expect("cascatas");
            for (a, b) in referencia.iter().zip(&k) {
                assert_eq!(a.raio_mm, b.raio_mm, "o raio mudou no passo {passo}");
                assert_eq!(a.fim_mm, b.fim_mm, "a divisão mudou no passo {passo}");
                assert_eq!(a.texel_mm, b.texel_mm);
            }
        }
        // O alcance justo, que segue a projeção da cena, muda ao longo da mesma órbita (é o que o
        // alcance estável evita).
        c.alcance_estavel = false;
        let mut mudancas = 0;
        let mut anterior: Option<Vec<f64>> = None;
        for passo in 0..360 {
            let k = calcular(
                &camera_em_orbita(f64::from(passo)),
                16.0 / 9.0,
                o,
                sol(),
                &cena(),
                &c,
            )
            .expect("cascatas");
            let raios: Vec<f64> = k.iter().map(|x| x.raio_mm).collect();
            if anterior.as_ref().is_some_and(|r| *r != raios) {
                mudancas += 1;
            }
            anterior = Some(raios);
        }
        assert!(mudancas > 5, "o alcance justo mudou só {mudancas} vezes");
    }

    #[test]
    fn o_alcance_estavel_cobre_a_cena_em_qualquer_azimute_e_inclinacao() {
        let caixa = cena();
        // Câmeras de várias inclinações (de baixo, de cima, a pino) em órbita.
        for (altura, alvo_z) in [
            (1500.0, 1000.0),
            (6000.0, 0.0),
            (-800.0, 1500.0),
            (9000.0, 1000.0),
        ] {
            for passo in (0..360).step_by(7) {
                let a = f64::from(passo).to_radians();
                let cam = camera(
                    [2100.0 + 3500.0 * a.cos(), 1700.0 + 3500.0 * a.sin(), altura],
                    [2100.0, 1700.0, alvo_z],
                );
                let frente = cam.direcao_de_visao();
                let (d_min, d_max) = alcance_estavel(&cam, &caixa);
                let (j_min, j_max) = alcance_justo(&cam, &caixa);
                assert!(d_min <= j_min + 1e-6 && d_max >= j_max - 1e-6, "{cam:?}");
                for p in caixa.cantos() {
                    let d = dot(subtrair(p, cam.olho), frente);
                    assert!(
                        d >= d_min - 1e-6 && d <= d_max + 1e-6,
                        "{d} fora de {d_min}..{d_max}"
                    );
                }
            }
        }
    }

    #[test]
    fn cena_vazia_ou_texel_zero_nao_da_cascata() {
        let cam = camera([0.0, -3000.0, 1000.0], [0.0, 0.0, 1000.0]);
        assert!(calcular(&cam, 1.0, [0.0; 3], sol(), &Caixa3::VAZIA, &cfg(3)).is_none());
        let mut c = cfg(3);
        c.tamanho = 0;
        assert!(calcular(&cam, 1.0, [0.0; 3], sol(), &cena(), &c).is_none());
    }

    #[test]
    fn sol_a_pino_nao_degenera_a_base() {
        let cam = camera([2000.0, -3000.0, 1500.0], [2000.0, 1500.0, 1000.0]);
        let c = calcular(&cam, 1.7, [0.0; 3], [0.0, 0.0, 1.0], &cena(), &cfg(4)).expect("c");
        for casc in c {
            assert!(casc.matriz.iter().all(|v| v.is_finite()));
        }
    }
}
