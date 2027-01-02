//! Soma e subtração de medidas, com arredondamento por termo.
use crate::medida::{ErroMedida, ler_termo};

const MAX_TERMOS: usize = 20;
const MAX_MM: f64 = 1_000_000.0;

/// Recebe o texto já aparado e em minúsculas.
pub(crate) fn ler(texto: &str) -> Result<f64, ErroMedida> {
    if texto.contains(['*', '/', '(', ')', '×', '÷', '^', '%', '=']) {
        return Err(ErroMedida::OperacaoNaoAceita);
    }
    let resto = texto.strip_prefix(['+', '-']).unwrap_or(texto);
    if !resto.contains(['+', '-']) {
        return ler_termo(texto);
    }

    let mut termos = resto.split(['+', '-']).map(str::trim);
    if termos.clone().take(MAX_TERMOS + 1).count() > MAX_TERMOS || termos.clone().any(str::is_empty)
    {
        return Err(ErroMedida::Invalida);
    }

    // Primeiro valide os números, depois a presença de unidade e por fim o limite.
    let valores = termos
        .clone()
        .map(ler_termo)
        .collect::<Result<Vec<_>, _>>()?;
    let com_unidade = resto.ends_with('m');
    if termos.any(|t| t.ends_with('m') != com_unidade) {
        return Err(ErroMedida::UnidadeMisturada);
    }
    if valores.iter().any(|&mm| mm > MAX_MM) {
        return Err(ErroMedida::Invalida);
    }
    let sinais = std::iter::once(texto.starts_with('-'))
        .chain(resto.matches(['+', '-']).map(|op| op == "-"));
    let mut total = 0_i64;
    for (mm, subtrair) in valores.into_iter().zip(sinais) {
        let um = (mm * 1000.0).round() as i64;
        total += if subtrair { -um } else { um };
    }
    Ok(total as f64 / 1000.0)
}

#[cfg(test)]
mod testes {
    use crate::{ErroMedida::*, ler_medida, ler_posicao};

    #[test]
    fn conta_em_micrometros() {
        assert_eq!(ler_medida("0,1 + 0,2"), Ok(0.3));
        assert_eq!(ler_posicao("0,3333+0,3333"), Ok(0.666));
        assert_eq!(ler_posicao("0,0006 - 0,0004"), Ok(0.001));
    }

    #[test]
    fn somas_e_subtracoes() {
        for (texto, mm) in [
            ("600 - 18 - 18", 564.0),
            ("2700-18-18-18", 2646.0),
            ("1,2m + 30mm", 1230.0),
            ("1,2m + 30cm", 1500.0),
            ("1.200m + 30mm", 1230.0),
            (" + 1 M - 2 CM ", 980.0),
            ("- 5 + 10", 5.0),
            ("1000001", 1000001.0),
            ("2200 - 72", 2128.0),
            ("45+45", 90.0),
        ] {
            assert_eq!(ler_medida(texto), Ok(mm), "{texto}");
        }
        for (texto, mm) in [
            ("-250", -250.0),
            ("-250 + 100", -150.0),
            ("18 - 18", 0.0),
            ("18 - 50", -32.0),
        ] {
            assert_eq!(ler_posicao(texto), Ok(mm), "{texto}");
            assert_eq!(ler_medida(texto), Err(NaoPositiva), "{texto}");
        }
    }

    #[test]
    fn erros_da_conta_em_ordem() {
        for op in ['*', '/', '(', ')', '×', '÷', '^', '%', '='] {
            assert_eq!(ler_posicao(&format!("600 {op} 2")), Err(OperacaoNaoAceita));
        }
        assert_eq!(ler_medida("(600)"), Err(OperacaoNaoAceita));
        for texto in ["1,2m + 30", "600 - 18 mm", "1000001+1m"] {
            assert_eq!(ler_posicao(texto), Err(UnidadeMisturada));
        }
        for texto in [
            "- 5",
            "1000001 + 1",
            "600 − 18",
            "600 -",
            "+",
            "600 + -18",
            "600--18",
            "1 200",
            "1 200 + 5",
            "99999999999999999999 + 1",
            "2.200 +",
            "a+2.200",
        ] {
            assert_eq!(ler_posicao(texto), Err(Invalida), "{texto}");
        }
        for texto in ["2.200 - 72", "2.200+a", "1m+2+2.200"] {
            assert_eq!(ler_posicao(texto), Err(Ambigua));
        }
        let vinte = ["1"; 20].join("+");
        assert_eq!(ler_medida(&vinte), Ok(20.0));
        assert_eq!(ler_medida(&format!("{vinte}+1")), Err(Invalida));
        assert_eq!(ler_medida(&format!("2.200+{vinte}")), Err(Invalida));
        assert_eq!(ler_medida(&format!("*+{vinte}")), Err(OperacaoNaoAceita));
        assert_eq!(ler_medida(&["1000000"; 20].join("+")), Ok(20_000_000.0));
    }

    #[test]
    fn somar_e_retirar_a_mesma_medida_preserva_os_decimos() {
        let mut estado = 12345_u32;
        let mut sortear = || {
            estado = estado.wrapping_mul(1664525).wrapping_add(1013904223);
            f64::from(estado % 10_000_001) / 10.0
        };
        for _ in 0..1000 {
            let (a, b) = (sortear(), sortear());
            let texto = format!("{a} + {b} - {b}");
            assert_eq!(ler_posicao(&texto), Ok(a), "{texto}");
        }
    }
}
