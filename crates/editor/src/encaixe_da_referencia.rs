//! A conta do encaixe da referência do arquiteto na obra (B2a2-a). Função **pura**, sem `Projeto`
//! e sem sessão: quem chama põe os pares de pontos em milímetros, com Z para cima, e recebe a
//! transformação que leva a malha do arquivo para o lugar dela na obra, a sobra e o giro.
//!
//! Com dois pontos, o primeiro par (A) fixa a posição e o segundo (B) fixa o giro em planta. A
//! altura vem só do par A. Com um ponto e um giro, o giro é absoluto em relação ao arquivo (zero é
//! como o arquivo veio).
//!
//! A rotação é sempre `rotacao_z(giro)`, nunca escala. A translação faz o ponto A do arquivo cair
//! no ponto A da obra. A sobra é a distância 3D entre o B do arquivo, já encaixado, e o B da obra.

use modelo::Transformacao;

/// Distância mínima em planta entre os dois pontos de um par, no arquivo e na obra.
pub const BASE_MINIMA_MM: f64 = 100.0;
/// Sobra até a qual o encaixe grava direto, sem pedir confirmação.
pub const RESIDUO_SEM_AVISO_MM: f64 = 5.0;

/// Tolerância, em graus, para tomar um giro como múltiplo exato de 90°.
const TOLERANCIA_GRAU: f64 = 1e-6;

/// Um par de pontos: o mesmo ponto no modelo do arquiteto e no lugar dele na obra. Em milímetros,
/// com Z para cima.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParDePontos {
    pub no_arquivo: [f64; 3],
    pub na_obra: [f64; 3],
}

/// O resultado da conta: a transformação, o giro em graus, a sobra e as duas distâncias 3D.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EncaixeCalculado {
    pub encaixe: Transformacao,
    pub giro_graus: f64,
    pub residuo_mm: f64,
    /// Distância em planta (X e Y, mm) entre os dois pontos do par no arquivo.
    pub distancia_no_arquivo: f64,
    /// Distância em planta (X e Y, mm) entre os dois pontos do par na obra.
    pub distancia_na_obra: f64,
    /// Desnível (mm): `Z da obra de B − Z do encaixe aplicado a B do arquivo`. Zero no giro digitado.
    pub desnivel_mm: f64,
}

/// Por que a conta não sai.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ErroDoEncaixe {
    NumeroInvalido,
    /// Os dois pontos do par estão a menos de [`BASE_MINIMA_MM`] em planta. `no_arquivo` diz se o
    /// par apertado é o do modelo (`true`) ou o da obra (`false`).
    PontosPertoDemais {
        no_arquivo: bool,
    },
}

impl std::fmt::Display for ErroDoEncaixe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDoEncaixe::NumeroInvalido => write!(f, "um dos pontos não é um número"),
            ErroDoEncaixe::PontosPertoDemais { no_arquivo: true } => write!(
                f,
                "os dois pontos no modelo estão perto demais: escolha pontos a 100 mm ou mais um do outro, olhando de cima"
            ),
            ErroDoEncaixe::PontosPertoDemais { no_arquivo: false } => write!(
                f,
                "os dois pontos na obra estão perto demais: escolha pontos a 100 mm ou mais um do outro, olhando de cima"
            ),
        }
    }
}

impl std::error::Error for ErroDoEncaixe {}

/// Encaixe por dois pares: A fixa a posição, B fixa o giro em planta.
pub fn encaixe_por_dois_pontos(
    a: &ParDePontos,
    b: &ParDePontos,
) -> Result<EncaixeCalculado, ErroDoEncaixe> {
    checar_numeros(a)?;
    checar_numeros(b)?;

    let arquivo_ab = diferenca(&b.no_arquivo, &a.no_arquivo);
    let obra_ab = diferenca(&b.na_obra, &a.na_obra);
    if planta(arquivo_ab) < BASE_MINIMA_MM {
        return Err(ErroDoEncaixe::PontosPertoDemais { no_arquivo: true });
    }
    if planta(obra_ab) < BASE_MINIMA_MM {
        return Err(ErroDoEncaixe::PontosPertoDemais { no_arquivo: false });
    }

    let giro_graus = normalizar_giro(
        (obra_ab[1].atan2(obra_ab[0]) - arquivo_ab[1].atan2(arquivo_ab[0])).to_degrees(),
    );
    let encaixe = montar(giro_graus, &a.no_arquivo, &a.na_obra);

    let no_lugar = encaixe.aplicar(b.no_arquivo);
    let residuo_mm = distancia(&no_lugar, &b.na_obra);
    Ok(EncaixeCalculado {
        encaixe,
        giro_graus,
        residuo_mm,
        distancia_no_arquivo: planta(diferenca(&a.no_arquivo, &b.no_arquivo)),
        distancia_na_obra: planta(diferenca(&a.na_obra, &b.na_obra)),
        desnivel_mm: b.na_obra[2] - no_lugar[2],
    })
}

/// Encaixe por um par e um giro absoluto, em graus, em relação ao arquivo.
pub fn encaixe_por_ponto_e_giro(
    a: &ParDePontos,
    giro_graus: f64,
) -> Result<Transformacao, ErroDoEncaixe> {
    checar_numeros(a)?;
    if !giro_graus.is_finite() {
        return Err(ErroDoEncaixe::NumeroInvalido);
    }
    Ok(montar(
        normalizar_giro(giro_graus),
        &a.no_arquivo,
        &a.na_obra,
    ))
}

/// `rotacao_z(giro)` com a translação que põe `a_arquivo` em `a_obra`: `t = a_obra − R·a_arquivo`.
fn montar(giro_graus: f64, a_arquivo: &[f64; 3], a_obra: &[f64; 3]) -> Transformacao {
    let rotacao = Transformacao::rotacao_z(giro_graus);
    let ra = rotacao.aplicar(*a_arquivo);
    rotacao.com_translacao(a_obra[0] - ra[0], a_obra[1] - ra[1], a_obra[2] - ra[2])
}

/// Põe o giro em [0, 360). Perto de um múltiplo de 90° (a menos de [`TOLERANCIA_GRAU`]), vale o
/// múltiplo exato, e 360 vira 0.
pub fn normalizar_giro(graus: f64) -> f64 {
    let g = graus.rem_euclid(360.0);
    let k = (g / 90.0).round();
    let g = if (g - k * 90.0).abs() < TOLERANCIA_GRAU {
        k * 90.0
    } else {
        g
    };
    // Somar zero tira o sinal de `-0.0`, que sairia diferente no arquivo.
    g.rem_euclid(360.0) + 0.0
}

fn checar_numeros(par: &ParDePontos) -> Result<(), ErroDoEncaixe> {
    let todos = par.no_arquivo.iter().chain(par.na_obra.iter());
    if todos.into_iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(ErroDoEncaixe::NumeroInvalido)
    }
}

/// Se os dois pontos estão a pelo menos [`BASE_MINIMA_MM`] um do outro em planta (só X e Y).
pub(crate) fn longe_o_bastante(a: [f64; 3], b: [f64; 3]) -> bool {
    planta(diferenca(&a, &b)) >= BASE_MINIMA_MM
}

fn diferenca(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn planta(v: [f64; 3]) -> f64 {
    v[0].hypot(v[1])
}

fn distancia(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    let d = diferenca(a, b);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

#[cfg(test)]
mod testes {
    use super::*;

    const EPS: f64 = 1e-6;

    fn par(no_arquivo: [f64; 3], na_obra: [f64; 3]) -> ParDePontos {
        ParDePontos {
            no_arquivo,
            na_obra,
        }
    }

    fn a_par() -> ParDePontos {
        par([1000.0, 2000.0, 0.0], [5000.0, 1000.0, 2800.0])
    }

    fn b_arquivo() -> [f64; 3] {
        [4600.0, 2000.0, 0.0]
    }

    fn perto(x: f64, y: f64) -> bool {
        (x - y).abs() < EPS
    }

    fn perto3(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b.iter()).all(|(x, y)| perto(*x, *y))
    }

    fn encaixe_de(b_obra: [f64; 3]) -> EncaixeCalculado {
        encaixe_por_dois_pontos(&a_par(), &par(b_arquivo(), b_obra)).expect("a conta deve sair")
    }

    #[test]
    fn exemplo_sem_giro_e_sem_sobra() {
        let c = encaixe_de([8600.0, 1000.0, 2800.0]);
        assert!(perto(c.giro_graus, 0.0));
        assert!(perto3(c.encaixe.translacao, [4000.0, -1000.0, 2800.0]));
        assert!(perto(c.residuo_mm, 0.0));
    }

    #[test]
    fn exemplo_de_noventa_graus_e_exato() {
        let c = encaixe_de([5000.0, 4600.0, 2800.0]);
        assert_eq!(c.giro_graus, 90.0);
        assert!(perto3(c.encaixe.translacao, [7000.0, 0.0, 2800.0]));
        assert_eq!(
            c.encaixe.rotacao,
            [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
        );
        assert!(perto(c.residuo_mm, 0.0));
    }

    #[test]
    fn exemplo_de_trinta_graus() {
        let x = 5000.0 + 3600.0 * 30f64.to_radians().cos();
        let c = encaixe_de([x, 1000.0 + 1800.0, 2800.0]);
        assert!(perto(c.giro_graus, 30.0));
        assert!(perto(c.residuo_mm, 0.0));
    }

    #[test]
    fn exemplo_com_sobra_de_dez_no_x() {
        let c = encaixe_de([8590.0, 1000.0, 2800.0]);
        assert!(perto(c.giro_graus, 0.0));
        assert!(perto(c.residuo_mm, 10.0));
    }

    #[test]
    fn giro_com_arquivo_torto_pega_o_sinal_certo() {
        // No arquivo, B−A aponta a 45°; na obra, a 90°. O giro certo é 90 − 45 = 45.
        let raiz2 = 2000.0 * 2f64.sqrt();
        let c = encaixe_por_dois_pontos(
            &a_par(),
            &par([3000.0, 4000.0, 0.0], [5000.0, 1000.0 + raiz2, 2800.0]),
        )
        .expect("a conta deve sair");
        assert!(perto(c.giro_graus, 45.0));
        assert!(perto(c.residuo_mm, 0.0));
    }

    #[test]
    fn sobra_e_so_a_distancia_3d_com_altura_do_primeiro_par() {
        let c = encaixe_de([8600.0, 1000.0, 2807.0]);
        assert!(perto(c.giro_graus, 0.0));
        assert!(perto(c.residuo_mm, 7.0));
    }

    #[test]
    fn giro_absoluto_pelo_ponto_e_giro_aceita_180_270_e_quase_360() {
        let a = a_par();
        let meio = encaixe_por_ponto_e_giro(&a, 180.0).unwrap();
        assert_eq!(
            meio.rotacao,
            [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]
        );
        let tres_quartos = encaixe_por_ponto_e_giro(&a, 270.0).unwrap();
        assert_eq!(
            tres_quartos.rotacao,
            [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
        );
        let volta = encaixe_por_ponto_e_giro(&a, 359.9999999).unwrap();
        assert_eq!(volta.rotacao, Transformacao::identidade().rotacao);
    }

    #[test]
    fn normaliza_o_giro() {
        assert_eq!(normalizar_giro(359.9999999), 0.0);
        assert_eq!(normalizar_giro(-90.0), 270.0);
        assert_eq!(normalizar_giro(360.0), 0.0);
        assert_eq!(normalizar_giro(-0.0).to_bits(), 0.0f64.to_bits());
        assert!(perto(normalizar_giro(37.0), 37.0));
    }

    #[test]
    fn base_de_99_9_erra_e_100_passa() {
        let a = a_par();
        let perto_demais = par([1099.9, 2000.0, 0.0], [5000.0, 1000.0, 2800.0]);
        assert_eq!(
            encaixe_por_dois_pontos(&a, &perto_demais),
            Err(ErroDoEncaixe::PontosPertoDemais { no_arquivo: true })
        );
        let exato = par([1100.0, 2000.0, 0.0], [5100.0, 1000.0, 2800.0]);
        assert!(encaixe_por_dois_pontos(&a, &exato).is_ok());
        let obra_perto = par([1100.0, 2000.0, 0.0], [5099.9, 1000.0, 2800.0]);
        assert_eq!(
            encaixe_por_dois_pontos(&a, &obra_perto),
            Err(ErroDoEncaixe::PontosPertoDemais { no_arquivo: false })
        );
    }

    #[test]
    fn base_pequena_na_obra_avisa_a_obra() {
        let a = a_par();
        let b = par([4600.0, 2000.0, 0.0], [5050.0, 1000.0, 2800.0]);
        assert_eq!(
            encaixe_por_dois_pontos(&a, &b),
            Err(ErroDoEncaixe::PontosPertoDemais { no_arquivo: false })
        );
    }

    #[test]
    fn nao_finito_erra() {
        let a = a_par();
        let ruim = par([f64::NAN, 2000.0, 0.0], [8600.0, 1000.0, 2800.0]);
        assert_eq!(
            encaixe_por_dois_pontos(&a, &ruim),
            Err(ErroDoEncaixe::NumeroInvalido)
        );
        assert_eq!(
            encaixe_por_ponto_e_giro(&a, f64::NAN),
            Err(ErroDoEncaixe::NumeroInvalido)
        );
    }

    #[test]
    fn b_igual_a_a_erra() {
        let a = a_par();
        assert_eq!(
            encaixe_por_dois_pontos(&a, &par(a.no_arquivo, a.na_obra)),
            Err(ErroDoEncaixe::PontosPertoDemais { no_arquivo: true })
        );
    }

    #[test]
    fn texto_do_erro_em_portugues() {
        assert_eq!(
            ErroDoEncaixe::NumeroInvalido.to_string(),
            "um dos pontos não é um número"
        );
        assert_eq!(
            ErroDoEncaixe::PontosPertoDemais { no_arquivo: true }.to_string(),
            "os dois pontos no modelo estão perto demais: escolha pontos a 100 mm ou mais um do outro, olhando de cima"
        );
    }

    #[test]
    fn planta_e_desnivel_ficam_separados_da_sobra() {
        // B do arquivo 100 mm ao lado do A, e a obra põe B 10 mm ao lado e 100 mm acima.
        let a = ParDePontos {
            no_arquivo: [0.0, 0.0, 0.0],
            na_obra: [0.0, 0.0, 0.0],
        };
        let b = ParDePontos {
            no_arquivo: [100.0, 0.0, 0.0],
            na_obra: [110.0, 0.0, 100.0],
        };
        let c = encaixe_por_dois_pontos(&a, &b).expect("conta");
        assert!(
            (c.residuo_mm - 10100f64.sqrt()).abs() < EPS,
            "sobra {}",
            c.residuo_mm
        );
        assert!(
            (c.desnivel_mm - 100.0).abs() < EPS,
            "desnível {}",
            c.desnivel_mm
        );
        assert!((c.distancia_no_arquivo - 100.0).abs() < EPS);
        assert!((c.distancia_na_obra - 110.0).abs() < EPS);
    }
}
