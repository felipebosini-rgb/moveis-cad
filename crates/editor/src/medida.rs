//! Medida digitada na barra de status: `"1200"`, `"1200mm"`, `"1,2m"`, `"120 cm"` → mm.
//!
//! Regras: espaços em volta e entre o número e a unidade são ignorados; a unidade é `mm`,
//! `cm` ou `m` (maiúsculas valem); sem unidade vale mm; **a vírgula e o ponto são sempre
//! separador decimal** (`1.200` é 1,2 mm, não 1200). O valor precisa ser positivo e finito.

use std::fmt;

/// Por que o texto não virou uma medida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroMedida {
    Vazia,
    /// Número ou unidade que não se entende.
    Invalida,
    /// Zero ou negativa.
    NaoPositiva,
}

impl fmt::Display for ErroMedida {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroMedida::Vazia => write!(f, "Digite uma medida, por exemplo 1200 ou 1,2m."),
            ErroMedida::Invalida => write!(
                f,
                "Medida não entendida. Use número com mm, cm ou m (1200, 1200mm, 1,2m)."
            ),
            ErroMedida::NaoPositiva => write!(f, "A medida precisa ser maior que zero."),
        }
    }
}

impl std::error::Error for ErroMedida {}

/// Lê uma medida e devolve milímetros.
pub fn ler_medida(texto: &str) -> Result<f64, ErroMedida> {
    let t = texto.trim().to_lowercase();
    if t.is_empty() {
        return Err(ErroMedida::Vazia);
    }
    let (numero, fator) = if let Some(n) = t.strip_suffix("mm") {
        (n, 1.0)
    } else if let Some(n) = t.strip_suffix("cm") {
        (n, 10.0)
    } else if let Some(n) = t.strip_suffix('m') {
        (n, 1000.0)
    } else {
        (t.as_str(), 1.0)
    };
    let numero = numero.trim().replace(',', ".");
    if numero.is_empty() || numero.matches('.').count() > 1 {
        return Err(ErroMedida::Invalida);
    }
    // Só dígitos, ponto e sinal: nada de notação científica, "inf" ou "nan".
    if !numero
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == '+')
    {
        return Err(ErroMedida::Invalida);
    }
    let valor: f64 = numero.parse().map_err(|_| ErroMedida::Invalida)?;
    let mm = valor * fator;
    if !mm.is_finite() {
        return Err(ErroMedida::Invalida);
    }
    if mm <= 0.0 {
        return Err(ErroMedida::NaoPositiva);
    }
    Ok(mm)
}

/// Texto de uma medida em mm para a barra de status: vírgula decimal, até 1 casa, sem zeros
/// à direita ("1200 mm", "1234,5 mm").
pub fn formatar_mm(mm: f64) -> String {
    let arredondado = (mm * 10.0).round() / 10.0;
    let mut s = format!("{arredondado:.1}");
    if s.ends_with(".0") {
        s.truncate(s.len() - 2);
    }
    format!("{} mm", s.replace('.', ","))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numero_puro_e_milimetro() {
        assert_eq!(ler_medida("1200"), Ok(1200.0));
        assert_eq!(ler_medida("  1200  "), Ok(1200.0));
    }

    #[test]
    fn unidades() {
        assert_eq!(ler_medida("1200mm"), Ok(1200.0));
        assert_eq!(ler_medida("1200 mm"), Ok(1200.0));
        assert_eq!(ler_medida("1,2m"), Ok(1200.0));
        assert_eq!(ler_medida("1.2m"), Ok(1200.0));
        assert_eq!(ler_medida("120cm"), Ok(1200.0));
        assert_eq!(ler_medida("2 M"), Ok(2000.0));
        assert_eq!(ler_medida("12,5cm"), Ok(125.0));
        assert_eq!(ler_medida("716,5"), Ok(716.5));
        assert_eq!(ler_medida("0,5mm"), Ok(0.5));
    }

    #[test]
    fn ponto_e_sempre_decimal() {
        assert_eq!(ler_medida("1.200"), Ok(1.2));
    }

    #[test]
    fn erros() {
        assert_eq!(ler_medida(""), Err(ErroMedida::Vazia));
        assert_eq!(ler_medida("   "), Err(ErroMedida::Vazia));
        assert_eq!(ler_medida("mm"), Err(ErroMedida::Invalida));
        assert_eq!(ler_medida("abc"), Err(ErroMedida::Invalida));
        assert_eq!(ler_medida("12ft"), Err(ErroMedida::Invalida));
        assert_eq!(ler_medida("1,2,3"), Err(ErroMedida::Invalida));
        assert_eq!(ler_medida("1e3"), Err(ErroMedida::Invalida));
        assert_eq!(ler_medida("inf"), Err(ErroMedida::Invalida));
        assert_eq!(ler_medida("nan"), Err(ErroMedida::Invalida));
        assert_eq!(ler_medida("--5"), Err(ErroMedida::Invalida));
        assert_eq!(ler_medida("0"), Err(ErroMedida::NaoPositiva));
        assert_eq!(ler_medida("-5"), Err(ErroMedida::NaoPositiva));
        assert_eq!(ler_medida("-1m"), Err(ErroMedida::NaoPositiva));
    }

    #[test]
    fn formatar() {
        assert_eq!(formatar_mm(1200.0), "1200 mm");
        assert_eq!(formatar_mm(1234.56), "1234,6 mm");
        assert_eq!(formatar_mm(0.04), "0 mm");
        assert_eq!(formatar_mm(716.5), "716,5 mm");
    }

    #[test]
    fn mensagens_em_portugues() {
        assert!(ErroMedida::Vazia.to_string().contains("Digite"));
        assert!(ErroMedida::Invalida.to_string().contains("mm, cm ou m"));
    }
}
