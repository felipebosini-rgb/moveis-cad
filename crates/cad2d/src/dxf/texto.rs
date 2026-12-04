//! Conversões de texto do DXF: Windows-1252 para UTF-8 e de volta (com `\U+XXXX` para o que
//! não cabe no 1252) e números como o DXF pede.

use super::ErroDxf;

/// 0x80..0x9F do Windows-1252; 0 = posição sem caractere (vale o próprio código).
const CP1252_ALTO: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
    0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

/// Windows-1252 para UTF-8. Um byte sem caractere no 1252 vira o ponto de código de mesmo
/// valor.
pub fn cp1252_para_utf8(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            let codigo = if (0x80..=0x9F).contains(&b) && CP1252_ALTO[usize::from(b - 0x80)] != 0 {
                u32::from(CP1252_ALTO[usize::from(b - 0x80)])
            } else {
                u32::from(b)
            };
            char::from_u32(codigo).unwrap_or('\u{FFFD}')
        })
        .collect()
}

/// O texto é UTF-8 válido e tem algum byte fora do ASCII (então não é um 1252 puro).
pub fn utf8_valido_com_acento(bytes: &[u8]) -> bool {
    bytes.iter().any(|&b| b >= 0x80) && std::str::from_utf8(bytes).is_ok()
}

/// UTF-8 para o DXF em ANSI_1252. Caractere fora do 1252 vira `\U+XXXX`; quebra de linha vira
/// espaço (estragaria o arquivo).
///
/// O leitor aceita UTF-8 num arquivo em 1252 (texto cujos bytes são UTF-8 válido com acento).
/// Se os bytes gravados de um texto 1252 legítimo (por exemplo `Ø°`) por acaso formarem UTF-8
/// válido, o leitor leria outro texto; nesse caso todo caractere fora do ASCII vai como
/// `\U+XXXX`, que não tem ambiguidade.
pub fn utf8_para_dxf_ansi(texto: &str) -> Vec<u8> {
    let saida = converter_para_ansi(texto, false);
    if utf8_valido_com_acento(&saida) {
        return converter_para_ansi(texto, true);
    }
    saida
}

fn converter_para_ansi(texto: &str, escapar_todo_nao_ascii: bool) -> Vec<u8> {
    let mut saida = Vec::with_capacity(texto.len());
    for c in texto.chars() {
        let codigo = u32::from(c);
        if codigo == 13 || codigo == 10 {
            saida.push(b' ');
        } else if codigo < 0x80 {
            saida.push(codigo as u8);
        } else if escapar_todo_nao_ascii {
            saida.extend_from_slice(format!("\\U+{codigo:04X}").as_bytes());
        } else if (0xA0..=0xFF).contains(&codigo) {
            saida.push(codigo as u8);
        } else if let Some(posicao) = CP1252_ALTO.iter().position(|&m| u32::from(m) == codigo) {
            saida.push(0x80 + posicao as u8);
        } else {
            saida.extend_from_slice(format!("\\U+{codigo:04X}").as_bytes());
        }
    }
    saida
}

/// Troca cada `\U+XXXX` (quatro algarismos hexadecimais) pelo caractere. O que não é um
/// código válido fica como está.
pub fn decodificar_u(texto: &str) -> String {
    if !texto.contains("\\U+") {
        return texto.to_owned();
    }
    let bytes = texto.as_bytes();
    let mut saida = String::with_capacity(texto.len());
    let mut i = 0;
    let mut inicio_literal = 0;
    while i < bytes.len() {
        if i + 7 <= bytes.len()
            && bytes[i] == b'\\'
            && bytes[i + 1].eq_ignore_ascii_case(&b'U')
            && bytes[i + 2] == b'+'
            && let Some(c) = codigo_hexadecimal(&bytes[i + 3..i + 7]).and_then(char::from_u32)
        {
            saida.push_str(&texto[inicio_literal..i]);
            saida.push(c);
            i += 7;
            inicio_literal = i;
            continue;
        }
        i += 1;
    }
    saida.push_str(&texto[inicio_literal..]);
    saida
}

fn codigo_hexadecimal(quatro: &[u8]) -> Option<u32> {
    quatro.iter().try_fold(0u32, |acumulado, &b| {
        char::from(b).to_digit(16).map(|d| acumulado * 16 + d)
    })
}

/// Número como o DXF pede: 15 algarismos significativos, sempre com ponto e sem notação
/// científica, sem zeros à direita (`1.0`, `-2.5`, `0.1`). Valor menor que `1e-12` em módulo
/// vira `0.0`. `NaN` e infinito são recusados.
pub fn numero_dxf(valor: f64) -> Result<String, ErroDxf> {
    if !valor.is_finite() {
        return Err(ErroDxf::NumeroNaoFinito);
    }
    if valor.abs() < 1e-12 {
        return Ok("0.0".to_owned());
    }
    let digitos = valor.abs().log10().floor() as i64 + 1;
    let casas = (15 - digitos).clamp(1, 15) as usize;
    let mut texto = format!("{valor:.casas$}");
    if let Some(ponto) = texto.find('.') {
        let mantem = ponto + 2;
        while texto.len() > mantem && texto.ends_with('0') {
            texto.pop();
        }
    } else {
        texto.push_str(".0");
    }
    if texto == "-0.0" {
        texto = "0.0".to_owned();
    }
    Ok(texto)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numero_dxf_sem_notacao_cientifica() {
        assert_eq!(numero_dxf(1e20).unwrap(), "100000000000000000000.0");
        assert_eq!(numero_dxf(2e-11).unwrap(), "0.00000000002");
        assert_eq!(numero_dxf(-1e-11).unwrap(), "-0.00000000001");
        assert_eq!(numero_dxf(f64::MAX).unwrap().len(), 311);
    }

    #[test]
    fn texto_1252_que_parece_utf8_vai_com_escape() {
        // `Ø°` em 1252 são os bytes D8 B0, que são o UTF-8 de `ذ`.
        let bytes = utf8_para_dxf_ansi("Ø°");
        assert_eq!(bytes, b"\\U+00D8\\U+00B0");
        assert_eq!(decodificar_u(&cp1252_para_utf8(&bytes)), "Ø°");
        // Sem ambiguidade: direto em 1252.
        assert_eq!(utf8_para_dxf_ansi("ação"), b"a\xE7\xE3o");
    }

    #[test]
    fn decodificar_u_deixa_o_que_nao_e_codigo() {
        assert_eq!(decodificar_u("\\U+12"), "\\U+12");
        assert_eq!(decodificar_u("\\U+12G4 x"), "\\U+12G4 x");
        assert_eq!(decodificar_u("A\\U+0041\\u+00e7b"), "AAçb");
        // Meio de um par substituto não é caractere.
        assert_eq!(decodificar_u("\\U+D800"), "\\U+D800");
        assert_eq!(decodificar_u("\\U+2265\\U+2264"), "≥≤");
    }
}
