//! A codificação Windows-1252 (a "ANSI" do Windows em português), nos dois sentidos, sem
//! dependência: o leitor de `.ctb` lê com ela o texto que o AutoCAD gravou fora do UTF-8, e a
//! saída em PDF a usa como `WinAnsiEncoding` (a codificação padrão das fontes base-14 do PDF).
//!
//! Os bytes `0x00..=0x7F` são o ASCII e `0xA0..=0xFF` são o Latin-1; só `0x80..=0x9F` tem tabela
//! própria ([`C1`]). Os cinco bytes que o Windows-1252 deixa sem uso (`0x81`, `0x8D`, `0x8F`,
//! `0x90`, `0x9D`) viram o caractere de controle de mesmo número ao ler, como fazem os
//! navegadores, e **não** têm byte na ida (um caractere de controle não se escreve no PDF).

/// Os caracteres dos bytes `0x80..=0x9F`; os cinco sem uso estão como o controle de mesmo número.
pub(crate) const C1: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

/// Decodifica bytes Windows-1252 (sempre dá certo: todo byte vira um caractere).
pub(crate) fn decodificar_windows_1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => C1[usize::from(b - 0x80)],
            _ => char::from(b),
        })
        .collect()
}

/// O byte do caractere na `WinAnsiEncoding` (os imprimíveis do ASCII, Latin-1 de `0xA0` em
/// diante e os 27 da faixa `0x80..=0x9F`), ou `None` se a codificação não tem o caractere (e
/// para os controles, que não se escrevem).
pub(crate) fn byte_win_ansi(c: char) -> Option<u8> {
    let n = u32::from(c);
    match n {
        0x20..=0x7E | 0xA0..=0xFF => u8::try_from(n).ok(),
        _ => {
            let i = C1.iter().position(|&x| x == c)?;
            let b = 0x80 + u8::try_from(i).ok()?;
            // Os cinco sem uso não são caracteres da codificação.
            (!matches!(b, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D)).then_some(b)
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta_de_todos_os_bytes() {
        for b in 0x20u8..=0xFF {
            if b == 0x7F {
                continue;
            }
            let c = decodificar_windows_1252(&[b]).chars().next().unwrap();
            match byte_win_ansi(c) {
                Some(volta) => assert_eq!(volta, b, "byte {b:#X}"),
                None => assert!(
                    matches!(b, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D),
                    "byte {b:#X} sem volta"
                ),
            }
        }
    }

    #[test]
    fn acentos_do_portugues() {
        assert_eq!(
            decodificar_windows_1252(b"cora\xE7\xE3o \xBA \xE9"),
            "coração º é"
        );
        assert_eq!(byte_win_ansi('ç'), Some(0xE7));
        assert_eq!(byte_win_ansi('º'), Some(0xBA));
        assert_eq!(byte_win_ansi('€'), Some(0x80));
        assert_eq!(byte_win_ansi('Ø'), Some(0xD8));
        assert_eq!(byte_win_ansi('→'), None);
        assert_eq!(byte_win_ansi('\n'), None);
        assert_eq!(byte_win_ansi('\u{81}'), None);
    }
}
