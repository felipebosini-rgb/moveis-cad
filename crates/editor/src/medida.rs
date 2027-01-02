//! Medida digitada na barra de status: `"1200"`, `"1200mm"`, `"1,2m"`, `"120 cm"` → mm.
//!
//! Regras: espaços em volta e entre o número e a unidade são ignorados; a unidade é `mm`,
//! `cm` ou `m` (maiúsculas valem); sem unidade vale mm; a vírgula e o ponto são separador
//! decimal (`1,2m`, `1.2m`, `0.5`, `12.5`). O valor precisa ser positivo e finito.
//!
//! Em contas de soma e subtração (`600 - 18 - 18`), todos os termos têm unidade ou
//! nenhum tem. Cada termo é arredondado a micrômetros antes de somar ou subtrair.
//!
//! **Ambiguidade do ponto.** Em português do Brasil o ponto também é separador de milhar, e
//! `1.200` pode ser 1200 ou 1,2. O padrão de milhar `[+-]?\d{1,3}(\.\d{3})+`, **sem unidade ou
//! com `mm`** (`1.200`, `2.750`, `1.200mm`), é **recusado** ([`ErroMedida::Ambigua`]) em vez de
//! adivinhado: um erro silencioso de 1000 vezes é pior que pedir de novo. Com `cm` ou `m` (ou
//! com vírgula) o ponto continua decimal.

use std::fmt;

/// Por que o texto não virou uma medida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroMedida {
    Vazia,
    /// Número ou unidade que não se entende.
    Invalida,
    /// Zero ou negativa.
    NaoPositiva,
    /// Padrão de milhar com ponto (`1.200`, `2.750`) sem unidade ou com `mm`: pode ser 1200
    /// ou 1,2, e não se adivinha.
    Ambigua,
    UnidadeMisturada,
    OperacaoNaoAceita,
}

impl fmt::Display for ErroMedida {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroMedida::Vazia => write!(f, "Digite uma medida, por exemplo 1200 ou 1,2m."),
            ErroMedida::Invalida => write!(
                f,
                "Medida não entendida. Use número com mm, cm ou m (1200, 1200mm, 1,2m) ou uma conta, como 600 - 18 - 18."
            ),
            ErroMedida::UnidadeMisturada => write!(
                f,
                "Na conta, ponha a unidade em todas as medidas ou em nenhuma. Exemplo: 1,2m + 30mm."
            ),
            ErroMedida::OperacaoNaoAceita => {
                write!(f, "A conta aceita só somar (+) e subtrair (-).")
            }
            ErroMedida::NaoPositiva => write!(f, "A medida precisa ser maior que zero."),
            ErroMedida::Ambigua => write!(
                f,
                "Medida ambígua (o ponto pode ser milhar ou decimal): use 1200 ou 1,2m."
            ),
        }
    }
}

impl std::error::Error for ErroMedida {}

/// Lê uma medida e devolve milímetros. Zero e negativo não são medida: recusa com
/// [`ErroMedida::NaoPositiva`].
pub fn ler_medida(texto: &str) -> Result<f64, ErroMedida> {
    let mm = ler_milimetros(texto)?;
    if mm <= 0.0 {
        return Err(ErroMedida::NaoPositiva);
    }
    Ok(mm)
}

/// Lê uma posição em milímetros (X, Y, altura da base): a mesma leitura de [`ler_medida`], com as
/// mesmas unidades e a mesma recusa de milhar ambíguo, mas zero e negativo valem (uma posição pode
/// estar na origem ou abaixo dela).
pub fn ler_posicao(texto: &str) -> Result<f64, ErroMedida> {
    ler_milimetros(texto)
}

fn ler_milimetros(texto: &str) -> Result<f64, ErroMedida> {
    let t = texto.trim().to_lowercase();
    if t.is_empty() {
        return Err(ErroMedida::Vazia);
    }
    crate::conta::ler(&t)
}

pub(crate) fn ler_termo(t: &str) -> Result<f64, ErroMedida> {
    let (numero, fator) = if let Some(n) = t.strip_suffix("mm") {
        (n, 1.0)
    } else if let Some(n) = t.strip_suffix("cm") {
        (n, 10.0)
    } else if let Some(n) = t.strip_suffix('m') {
        (n, 1000.0)
    } else {
        (t, 1.0)
    };
    let numero = numero.trim();
    if fator == 1.0 && e_padrao_de_milhar(numero) {
        return Err(ErroMedida::Ambigua);
    }
    let numero = numero.replace(',', ".");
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
    Ok(mm)
}

/// Se o texto tem a forma `[+-]?\d{1,3}(\.\d{3})+` (ponto como separador de milhar). O sinal
/// não conta para o padrão: `+1.200` e `-1.200` são tão ambíguos quanto `1.200`.
fn e_padrao_de_milhar(numero: &str) -> bool {
    let numero = numero.strip_prefix(['+', '-']).unwrap_or(numero);
    let mut grupos = numero.split('.');
    let primeiro = grupos.next().unwrap_or("");
    let ok_primeiro =
        (1..=3).contains(&primeiro.len()) && primeiro.bytes().all(|b| b.is_ascii_digit());
    let mut n_depois = 0;
    for g in grupos {
        if g.len() != 3 || !g.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        n_depois += 1;
    }
    ok_primeiro && n_depois > 0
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
    fn posicao_aceita_zero_e_negativo_e_recusa_o_milhar_ambiguo() {
        assert_eq!(ler_posicao("0"), Ok(0.0));
        assert_eq!(ler_posicao("-250"), Ok(-250.0));
        assert_eq!(ler_posicao("-1,5m"), Ok(-1500.0));
        assert_eq!(ler_posicao("1.200"), Err(ErroMedida::Ambigua));
        assert_eq!(ler_medida("0"), Err(ErroMedida::NaoPositiva));
    }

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
    fn padrao_de_milhar_e_recusado_como_ambiguo() {
        for t in [
            "1.200",
            "2.750",
            "1.200mm",
            "1.200 mm",
            "12.345",
            "123.456",
            "1.234.567",
            "+1.200",
            "-1.200",
            "+1.200mm",
            "-1.234.567 mm",
        ] {
            assert_eq!(ler_medida(t), Err(ErroMedida::Ambigua), "{t}");
        }
        let msg = ErroMedida::Ambigua.to_string();
        assert!(
            msg.contains("ambígua") && msg.contains("use 1200 ou 1,2m"),
            "{msg}"
        );
    }

    #[test]
    fn decimais_com_ponto_ou_virgula_continuam_validos() {
        assert_eq!(ler_medida("1.2m"), Ok(1200.0));
        assert_eq!(ler_medida("1,2m"), Ok(1200.0));
        assert_eq!(ler_medida("1,5"), Ok(1.5));
        assert_eq!(ler_medida("0.5"), Ok(0.5));
        assert_eq!(ler_medida("12.5"), Ok(12.5));
        assert_eq!(ler_medida("1.20"), Ok(1.2));
        assert_eq!(ler_medida("1.2000"), Ok(1.2));
        assert_eq!(
            ler_medida("1.200m"),
            Ok(1200.0),
            "com unidade m o ponto é decimal"
        );
        assert_eq!(ler_medida("2.750cm"), Ok(27.5));
        assert_eq!(ler_medida("1,200"), Ok(1.2));
        assert_eq!(ler_medida("+1.2000"), Ok(1.2));
        assert_eq!(ler_medida("+1.200m"), Ok(1200.0));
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
