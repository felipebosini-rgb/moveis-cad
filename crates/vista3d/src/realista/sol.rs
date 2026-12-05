//! O sol: posição a partir de data, hora, fuso e coordenadas (fórmulas da NOAA), direção manual
//! e a luz que ele dá, em unidades físicas (lux).
//!
//! # Posição
//!
//! A posição vem do "NOAA Solar Calculator" (planilha da NOAA Global Monitoring Laboratory, que
//! se baseia em *Astronomical Algorithms*, de Jean Meeus): dia juliano, longitude e anomalia
//! médias, equação do centro, longitude aparente, obliquidade corrigida, declinação, equação do
//! tempo, tempo solar verdadeiro, ângulo horário, zênite e azimute, com a correção de refração
//! atmosférica. A exatidão é de décimos de grau entre 1800 e 2100, de sobra para sombras.
//!
//! # Convenções
//!
//! - Tempo: hora **local** decimal (15,5 = 15h30) e fuso em horas a leste de Greenwich (São Paulo
//!   = −3). Nada lê o relógio do computador: a data e a hora vêm sempre das opções.
//! - Azimute em graus a partir do norte, no sentido horário visto de cima (N = 0, L = 90).
//! - Altura em graus acima do horizonte. A usada no desenho é a **aparente** (com refração).
//! - O norte do projeto: [`OpcoesSol::norte_graus`] é o ângulo, no sentido anti-horário visto de
//!   cima, que leva o eixo +Y do projeto até o norte. Com 0, o +Y aponta para o norte e o +X para
//!   o leste.

use crate::matematica::{V3, normalizar};

/// Data do calendário gregoriano.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Data {
    pub ano: i32,
    pub mes: u32,
    pub dia: u32,
}

/// Onde e quando: tudo o que a NOAA pede.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalEHora {
    pub data: Data,
    /// Hora local decimal (0 a 24).
    pub hora_local: f64,
    /// Fuso em horas a leste de Greenwich (sem horário de verão: some-o aqui).
    pub fuso_horas: f64,
    /// Latitude em graus, norte positivo.
    pub latitude_graus: f64,
    /// Longitude em graus, leste positivo.
    pub longitude_graus: f64,
}

impl Default for LocalEHora {
    /// Ponto de partida: equinócio de março de 2026, 15h, São Paulo (UTC−3). O padrão é só um
    /// ponto de partida (o produto é generalista): quem projeta em outro lugar troca estes
    /// valores, ou usa a direção manual.
    fn default() -> Self {
        LocalEHora {
            data: Data {
                ano: 2026,
                mes: 3,
                dia: 20,
            },
            hora_local: 15.0,
            fuso_horas: -3.0,
            latitude_graus: -23.55,
            longitude_graus: -46.63,
        }
    }
}

/// De onde vem a direção do sol.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OrigemDoSol {
    /// Calculada pela NOAA a partir de data, hora e lugar.
    Geografica(LocalEHora),
    /// Direção dada à mão, para quem não quer geografia. O azimute conta a partir do norte do
    /// projeto (ver [`OpcoesSol::norte_graus`]) no sentido horário visto de cima.
    Manual {
        azimute_graus: f64,
        altura_graus: f64,
    },
}

/// Opções do sol.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpcoesSol {
    pub origem: OrigemDoSol,
    /// Ângulo do norte do projeto (ver o [módulo](self)). Padrão: 0.
    pub norte_graus: f64,
    /// Liga a luz direta e a sombra do sol. Desligado, só o céu ilumina.
    pub ligado: bool,
    /// Multiplicador da luz direta (1 = valor físico).
    pub intensidade: f32,
}

impl Default for OpcoesSol {
    fn default() -> Self {
        OpcoesSol {
            origem: OrigemDoSol::Geografica(LocalEHora::default()),
            norte_graus: 0.0,
            ligado: true,
            intensidade: 1.0,
        }
    }
}

/// Posição do sol no céu do lugar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PosicaoSolar {
    /// Graus a partir do norte, sentido horário (0 a 360).
    pub azimute_graus: f64,
    /// Altura **aparente** (com refração) acima do horizonte, em graus.
    pub altura_graus: f64,
    /// Altura geométrica, sem refração.
    pub altura_geometrica_graus: f64,
    /// Declinação do sol, em graus.
    pub declinacao_graus: f64,
    /// Equação do tempo, em minutos.
    pub equacao_do_tempo_min: f64,
}

/// Dia juliano de uma data do calendário gregoriano às 0h UT.
pub fn dia_juliano(data: Data) -> f64 {
    let (mut a, mut m) = (i64::from(data.ano), i64::from(data.mes));
    if m <= 2 {
        a -= 1;
        m += 12;
    }
    let s = a.div_euclid(100);
    let b = 2 - s + s.div_euclid(4);
    (365.25 * (a + 4716) as f64).floor()
        + (30.6001 * (m + 1) as f64).floor()
        + f64::from(data.dia)
        + b as f64
        - 1524.5
}

/// Posição do sol para um dia juliano completo (com a fração do dia em UT) e um lugar.
pub fn posicao_para_dia_juliano(
    jd: f64,
    latitude_graus: f64,
    longitude_graus: f64,
    hora_utc_decimal: f64,
) -> PosicaoSolar {
    let rad = f64::to_radians;
    let t = (jd - 2_451_545.0) / 36_525.0;
    let l0 = (280.466_46 + t * (36_000.769_83 + t * 0.000_303_2)).rem_euclid(360.0);
    let m = 357.529_11 + t * (35_999.050_29 - 0.000_153_7 * t);
    let e = 0.016_708_634 - t * (0.000_042_037 + 0.000_000_126_7 * t);
    let c = rad(m).sin() * (1.914_602 - t * (0.004_817 + 0.000_014 * t))
        + rad(2.0 * m).sin() * (0.019_993 - 0.000_101 * t)
        + rad(3.0 * m).sin() * 0.000_289;
    let longitude_verdadeira = l0 + c;
    let omega = 125.04 - 1_934.136 * t;
    let longitude_aparente = longitude_verdadeira - 0.005_69 - 0.004_78 * rad(omega).sin();
    let obliquidade_media =
        23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.000_59 - t * 0.001_813))) / 60.0) / 60.0;
    let obliquidade = obliquidade_media + 0.002_56 * rad(omega).cos();
    let declinacao = (rad(obliquidade).sin() * rad(longitude_aparente).sin()).asin();
    let y = (rad(obliquidade) / 2.0).tan().powi(2);
    let equacao_do_tempo = 4.0
        * (y * rad(2.0 * l0).sin() - 2.0 * e * rad(m).sin()
            + 4.0 * e * y * rad(m).sin() * rad(2.0 * l0).cos()
            - 0.5 * y * y * rad(4.0 * l0).sin()
            - 1.25 * e * e * rad(2.0 * m).sin())
        .to_degrees();
    // Tempo solar verdadeiro em minutos (a hora UT já está em `hora_utc_decimal`).
    let tempo_solar =
        (hora_utc_decimal * 60.0 + equacao_do_tempo + 4.0 * longitude_graus).rem_euclid(1440.0);
    let mut angulo_horario = tempo_solar / 4.0 - 180.0;
    if angulo_horario < -180.0 {
        angulo_horario += 360.0;
    }
    let lat = rad(latitude_graus);
    let cos_zenite = (lat.sin() * declinacao.sin()
        + lat.cos() * declinacao.cos() * rad(angulo_horario).cos())
    .clamp(-1.0, 1.0);
    let zenite = cos_zenite.acos();
    let altura_geometrica = 90.0 - zenite.to_degrees();
    // Azimute a partir do norte, sentido horário.
    let azimute = {
        let sen_zenite = zenite.sin();
        if sen_zenite.abs() < 1e-9 {
            180.0
        } else {
            let cos_az = ((lat.sin() * cos_zenite - declinacao.sin()) / (lat.cos() * sen_zenite))
                .clamp(-1.0, 1.0);
            let a = cos_az.acos().to_degrees();
            if angulo_horario > 0.0 {
                (a + 180.0).rem_euclid(360.0)
            } else {
                (540.0 - a).rem_euclid(360.0)
            }
        }
    };
    PosicaoSolar {
        azimute_graus: azimute,
        altura_graus: altura_geometrica + correcao_de_refracao(altura_geometrica),
        altura_geometrica_graus: altura_geometrica,
        declinacao_graus: declinacao.to_degrees(),
        equacao_do_tempo_min: equacao_do_tempo,
    }
}

/// Correção de refração atmosférica da NOAA, em graus, para a altura geométrica.
fn correcao_de_refracao(altura_graus: f64) -> f64 {
    let a = altura_graus;
    let segundos = if a > 85.0 {
        0.0
    } else if a > 5.0 {
        let t = a.to_radians().tan();
        58.1 / t - 0.07 / t.powi(3) + 0.000_086 / t.powi(5)
    } else if a > -0.575 {
        1735.0 + a * (-518.2 + a * (103.4 + a * (-12.79 + a * 0.711)))
    } else {
        -20.772 / a.to_radians().tan()
    };
    segundos / 3600.0
}

/// A posição do sol para data, hora local, fuso e coordenadas.
pub fn posicao_solar(l: &LocalEHora) -> PosicaoSolar {
    let hora_utc = l.hora_local - l.fuso_horas;
    // O dia juliano é o das 0h UT da data civil, somado ao deslocamento da hora UT (pode passar
    // de 24 ou ficar negativa quando o fuso muda o dia).
    let jd = dia_juliano(l.data) + hora_utc / 24.0;
    posicao_para_dia_juliano(jd, l.latitude_graus, l.longitude_graus, hora_utc)
}

impl OpcoesSol {
    /// Azimute e altura (graus, azimute a partir do norte do projeto).
    pub fn azimute_e_altura(&self) -> (f64, f64) {
        match self.origem {
            OrigemDoSol::Geografica(l) => {
                let p = posicao_solar(&l);
                (p.azimute_graus, p.altura_graus)
            }
            OrigemDoSol::Manual {
                azimute_graus,
                altura_graus,
            } => (azimute_graus, altura_graus),
        }
    }

    /// Direção **para** o sol nos eixos do projeto (Z para cima), unitária.
    pub fn direcao_para_o_sol(&self) -> V3 {
        let (az, alt) = self.azimute_e_altura();
        direcao_do_azimute(az, alt, self.norte_graus)
    }

    /// Há sol acima do horizonte e a luz direta está ligada?
    pub fn sol_visivel(&self) -> bool {
        self.ligado && self.azimute_e_altura().1 > 0.0
    }
}

/// Direção unitária **para** o sol a partir de azimute (do norte, horário), altura e o ângulo do
/// norte do projeto (ver o [módulo](self)).
pub fn direcao_do_azimute(azimute_graus: f64, altura_graus: f64, norte_graus: f64) -> V3 {
    let n = norte_graus.to_radians();
    let norte = [-n.sin(), n.cos()];
    let leste = [n.cos(), n.sin()];
    let (az, alt) = (azimute_graus.to_radians(), altura_graus.to_radians());
    let h = alt.cos();
    normalizar([
        h * (az.sin() * leste[0] + az.cos() * norte[0]),
        h * (az.sin() * leste[1] + az.cos() * norte[1]),
        alt.sin(),
    ])
}

/// Iluminância solar extraterrestre, em lux (constante solar de 1361 W/m² com eficácia luminosa
/// de cerca de 93 lm/W).
pub const ILUMINANCIA_EXTRATERRESTRE_LUX: f64 = 127_000.0;

/// Espessura óptica de Rayleigh no zênite para vermelho, verde e azul (0,65; 0,55 e 0,45 µm):
/// `0,0088 · λ^−4,05`.
const TAU_RAYLEIGH: [f64; 3] = [0.0504, 0.0990, 0.2233];
/// `λ^−1,3` (lei de Ångström dos aerossóis) para as mesmas três cores.
const LAMBDA_ANGSTROM: [f64; 3] = [1.752, 2.165, 2.830];

/// Massa de ar relativa (Kasten e Young, 1989) para a altura aparente em graus (≥ 0).
pub fn massa_de_ar(altura_graus: f64) -> f64 {
    let zenite = (90.0 - altura_graus).clamp(0.0, 90.0);
    1.0 / (zenite.to_radians().cos() + 0.505_72 * (96.079_95 - zenite).powf(-1.6364))
}

/// Iluminância direta do sol em lux, por canal RGB linear (sRGB), medida num plano
/// perpendicular à luz. A atmosfera tira mais azul que vermelho (Rayleigh e aerossóis, com a
/// turbidez de Preetham `turbidez`), então o sol baixo fica amarelo e depois alaranjado. Zero
/// com o sol abaixo do horizonte.
pub fn iluminancia_do_sol(altura_graus: f64, turbidez: f64) -> [f32; 3] {
    if altura_graus <= 0.0 {
        return [0.0; 3];
    }
    let m = massa_de_ar(altura_graus);
    let beta = (0.04608 * turbidez - 0.04586).max(0.0);
    let mut rgb = [0.0f32; 3];
    for c in 0..3 {
        let tau = TAU_RAYLEIGH[c] + beta * LAMBDA_ANGSTROM[c];
        rgb[c] = (ILUMINANCIA_EXTRATERRESTRE_LUX * (-m * tau).exp()) as f32;
    }
    rgb
}

#[cfg(test)]
mod testes {
    use super::*;

    fn local(ano: i32, mes: u32, dia: u32, hora: f64, fuso: f64, lat: f64, lon: f64) -> LocalEHora {
        LocalEHora {
            data: Data { ano, mes, dia },
            hora_local: hora,
            fuso_horas: fuso,
            latitude_graus: lat,
            longitude_graus: lon,
        }
    }

    #[test]
    fn dia_juliano_confere_com_datas_conhecidas() {
        // J2000.0: 2000-01-01 12h TT = JD 2451545,0 (0h UT = ...544,5).
        let d = |ano, mes, dia| dia_juliano(Data { ano, mes, dia });
        assert!((d(2000, 1, 1) - 2_451_544.5).abs() < 1e-9);
        // Exemplo do livro de Meeus: 1992-10-13 0h = 2448908,5.
        assert!((d(1992, 10, 13) - 2_448_908.5).abs() < 1e-9);
        // Exemplo do livro de Meeus: 1957-10-04,81 = JD 2436116,31 (Sputnik), ou seja, 0h = ...115,5.
        assert!((d(1957, 10, 4) - 2_436_115.5).abs() < 1e-9);
        // Janeiro e fevereiro contam como meses 13 e 14 do ano anterior.
        assert!((d(2024, 2, 29) - 2_460_369.5).abs() < 1e-9);
    }

    #[test]
    fn declinacao_do_exemplo_25a_de_meeus() {
        // 1992-10-13 0h TD: declinação aparente −7°47′06″ = −7,78507°.
        let p = posicao_para_dia_juliano(2_448_908.5, 0.0, 0.0, 0.0);
        assert!(
            (p.declinacao_graus - (-7.785_07)).abs() < 0.02,
            "{}",
            p.declinacao_graus
        );
    }

    #[test]
    fn declinacao_nos_solsticios_e_equinocios() {
        // Equinócio de março de 2026: 20/03 às 14h46 UT.
        let eq = posicao_solar(&local(2026, 3, 20, 14.77, 0.0, 0.0, 0.0));
        assert!(eq.declinacao_graus.abs() < 0.05, "{}", eq.declinacao_graus);
        // Solstício de junho: 21/06 às 08h24 UT; dezembro: 21/12 às 15h50 UT.
        let jun = posicao_solar(&local(2026, 6, 21, 8.4, 0.0, 0.0, 0.0));
        assert!((jun.declinacao_graus - 23.44).abs() < 0.03);
        let dez = posicao_solar(&local(2026, 12, 21, 15.83, 0.0, 0.0, 0.0));
        assert!((dez.declinacao_graus + 23.44).abs() < 0.03);
    }

    #[test]
    fn equacao_do_tempo_nos_extremos_do_ano() {
        // Máximo (+16 min 25 s) por volta de 3/11 e mínimo (−14 min 15 s) por volta de 11/02.
        let nov = posicao_solar(&local(2026, 11, 3, 12.0, 0.0, 0.0, 0.0));
        assert!(
            (nov.equacao_do_tempo_min - 16.4).abs() < 0.3,
            "{}",
            nov.equacao_do_tempo_min
        );
        let fev = posicao_solar(&local(2026, 2, 11, 12.0, 0.0, 0.0, 0.0));
        assert!(
            (fev.equacao_do_tempo_min + 14.25).abs() < 0.3,
            "{}",
            fev.equacao_do_tempo_min
        );
    }

    #[test]
    fn meio_dia_solar_o_sol_esta_ao_norte_no_hemisferio_sul_com_a_altura_certa() {
        // São Paulo no solstício de dezembro: altura no meio-dia solar = 90 − |lat − dec|.
        // Longitude −46,63 com fuso −3: o meio-dia solar cai perto das 12h08 (mais a equação do tempo).
        let mut melhor = (0.0f64, f64::MIN);
        for i in 0..=240 {
            let hora = 11.0 + f64::from(i) * 0.01;
            let p = posicao_solar(&local(2026, 12, 21, hora, -3.0, -23.55, -46.63));
            if p.altura_geometrica_graus > melhor.1 {
                melhor = (hora, p.altura_geometrica_graus);
            }
        }
        let esperado = 90.0 - (-23.55f64 - -23.44).abs();
        assert!((melhor.1 - esperado).abs() < 0.1, "{melhor:?}");
        // O meio-dia solar de 21/12 em 46,63°O com fuso −3 fica por volta das 12h07.
        assert!((melhor.0 - 12.12).abs() < 0.1, "{melhor:?}");
        // De manhã o sol está no lado leste (azimute < 180°) e à tarde no oeste.
        let manha = posicao_solar(&local(2026, 12, 21, 9.0, -3.0, -23.55, -46.63));
        let tarde = posicao_solar(&local(2026, 12, 21, 15.0, -3.0, -23.55, -46.63));
        assert!(
            manha.azimute_graus > 45.0 && manha.azimute_graus < 135.0,
            "{manha:?}"
        );
        assert!(
            tarde.azimute_graus > 225.0 && tarde.azimute_graus < 315.0,
            "{tarde:?}"
        );
        // Fora do verão o sol passa ao norte: 21/06 ao meio-dia solar, azimute ~0°.
        let inverno = posicao_solar(&local(2026, 6, 21, 12.12, -3.0, -23.55, -46.63));
        assert!(
            inverno.azimute_graus < 3.0 || inverno.azimute_graus > 357.0,
            "{inverno:?}"
        );
        assert!(
            (inverno.altura_geometrica_graus - 43.0).abs() < 0.3,
            "{inverno:?}"
        );
    }

    #[test]
    fn no_equador_no_equinocio_o_sol_passa_a_pino_e_nasce_no_leste() {
        let mut maior = f64::MIN;
        for i in 0..=1440 {
            let hora = f64::from(i) / 60.0;
            let p = posicao_solar(&local(2026, 3, 20, hora, 0.0, 0.0, 0.0));
            maior = maior.max(p.altura_geometrica_graus);
        }
        assert!(maior > 89.0, "{maior}");
        // Perto do nascer, o azimute fica perto de 90°; perto do pôr, de 270°.
        let nascer = posicao_solar(&local(2026, 3, 20, 6.1, 0.0, 0.0, 0.0));
        assert!((nascer.azimute_graus - 90.0).abs() < 3.0, "{nascer:?}");
        let por = posicao_solar(&local(2026, 3, 20, 18.1, 0.0, 0.0, 0.0));
        assert!((por.azimute_graus - 270.0).abs() < 3.0, "{por:?}");
    }

    #[test]
    fn confere_com_um_calculo_independente_do_almanaque() {
        // Valores de referência calculados fora do código, com as fórmulas de baixa precisão do
        // Astronomical Almanac (longitude eclíptica, ascensão reta e tempo sideral de Greenwich),
        // um caminho diferente do da NOAA. A diferença esperada é de poucos centésimos de grau;
        // aceita 0,15° (a altura aqui é geométrica, sem refração).
        // (ano, mês, dia, hora local, fuso, latitude, longitude, altura, azimute)
        let casos = [
            (2026, 3, 20, 15.0, -3.0, -23.55, -46.63, 43.3102, 294.3506),
            (2026, 12, 21, 9.0, -3.0, -23.55, -46.63, 47.8711, 99.4893),
            (2026, 6, 21, 12.0, -3.0, -23.55, -46.63, 42.9712, 2.6253),
            (2026, 9, 5, 14.0, 1.0, 51.5, -0.12, 43.4477, 201.0352),
            (2026, 12, 4, 8.0, -3.0, -23.55, -46.63, 35.8835, 101.2331),
            (2026, 12, 4, 18.0, -3.0, -23.55, -46.63, 8.0537, 249.1013),
        ];
        for (ano, mes, dia, hora, fuso, lat, lon, alt, az) in casos {
            let p = posicao_solar(&local(ano, mes, dia, hora, fuso, lat, lon));
            assert!(
                (p.altura_geometrica_graus - alt).abs() < 0.15,
                "{ano}-{mes}-{dia} {hora}h: altura {} esperada {alt}",
                p.altura_geometrica_graus
            );
            assert!(
                (p.azimute_graus - az).abs() < 0.2,
                "{ano}-{mes}-{dia} {hora}h: azimute {} esperado {az}",
                p.azimute_graus
            );
        }
    }

    #[test]
    fn fuso_e_data_mudam_juntos_sem_mudar_o_instante() {
        // Mesmo instante: 15h em UTC−3 do dia 20 e 18h em UTC+0 do dia 20.
        let a = posicao_solar(&local(2026, 3, 20, 15.0, -3.0, -23.55, -46.63));
        let b = posicao_solar(&local(2026, 3, 20, 18.0, 0.0, -23.55, -46.63));
        assert!((a.altura_graus - b.altura_graus).abs() < 1e-9);
        assert!((a.azimute_graus - b.azimute_graus).abs() < 1e-9);
        // 23h em UTC−3 do dia 20 = 02h do dia 21 em UTC.
        let c = posicao_solar(&local(2026, 3, 20, 23.0, -3.0, -23.55, -46.63));
        let d = posicao_solar(&local(2026, 3, 21, 2.0, 0.0, -23.55, -46.63));
        assert!((c.altura_graus - d.altura_graus).abs() < 1e-9);
    }

    #[test]
    fn a_refracao_levanta_o_sol_perto_do_horizonte() {
        assert!((correcao_de_refracao(0.0) * 60.0 - 28.9).abs() < 0.5);
        assert_eq!(correcao_de_refracao(90.0), 0.0);
        assert!(correcao_de_refracao(10.0) > 0.0 && correcao_de_refracao(10.0) < 0.1);
    }

    #[test]
    fn direcao_manual_com_norte_zero_aponta_para_o_y_ao_meio_dia() {
        let o = OpcoesSol {
            origem: OrigemDoSol::Manual {
                azimute_graus: 0.0,
                altura_graus: 30.0,
            },
            ..OpcoesSol::default()
        };
        let d = o.direcao_para_o_sol();
        assert!(d[0].abs() < 1e-12);
        assert!((d[1] - 30f64.to_radians().cos()).abs() < 1e-12);
        assert!((d[2] - 0.5).abs() < 1e-12);
        // Leste (azimute 90) é o +X.
        let l = direcao_do_azimute(90.0, 0.0, 0.0);
        assert!((l[0] - 1.0).abs() < 1e-12 && l[1].abs() < 1e-12);
    }

    #[test]
    fn o_norte_do_projeto_gira_no_sentido_anti_horario() {
        // Com norte_graus = 90, o +Y do projeto aponta para o oeste e o norte está no −X.
        let d = direcao_do_azimute(0.0, 0.0, 90.0);
        assert!((d[0] + 1.0).abs() < 1e-12 && d[1].abs() < 1e-12, "{d:?}");
        // Dar a volta completa não muda nada.
        let a = direcao_do_azimute(123.0, 40.0, 0.0);
        let b = direcao_do_azimute(123.0, 40.0, 360.0);
        assert!(crate::matematica::distancia(a, b) < 1e-12);
    }

    #[test]
    fn sol_abaixo_do_horizonte_nao_esta_visivel() {
        let mut o = OpcoesSol {
            origem: OrigemDoSol::Manual {
                azimute_graus: 10.0,
                altura_graus: -3.0,
            },
            ..OpcoesSol::default()
        };
        assert!(!o.sol_visivel());
        o.origem = OrigemDoSol::Manual {
            azimute_graus: 10.0,
            altura_graus: 3.0,
        };
        assert!(o.sol_visivel());
        o.ligado = false;
        assert!(!o.sol_visivel());
        // À meia-noite, a posição geográfica também cai abaixo do horizonte.
        let noite = OpcoesSol {
            origem: OrigemDoSol::Geografica(LocalEHora {
                hora_local: 0.0,
                ..LocalEHora::default()
            }),
            ..OpcoesSol::default()
        };
        assert!(!noite.sol_visivel());
    }

    #[test]
    fn a_luz_do_sol_cai_e_avermelha_perto_do_horizonte() {
        let alto = iluminancia_do_sol(60.0, 2.5);
        let baixo = iluminancia_do_sol(5.0, 2.5);
        let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        // Meio-dia: de 80 mil a 120 mil lux no plano perpendicular à luz.
        assert!(
            lum(alto) > 80_000.0 && lum(alto) < 120_000.0,
            "{}",
            lum(alto)
        );
        assert!(lum(baixo) < lum(alto));
        // Mais vermelho que azul, e a razão cresce com o sol baixo.
        assert!(alto[0] > alto[2]);
        assert!(baixo[0] / baixo[2] > alto[0] / alto[2]);
        assert_eq!(iluminancia_do_sol(-1.0, 2.5), [0.0; 3]);
        // Massa de ar: 1 no zênite e perto de 38 no horizonte.
        assert!((massa_de_ar(90.0) - 1.0).abs() < 0.001);
        assert!((massa_de_ar(0.0) - 38.0).abs() < 1.0);
    }
}
