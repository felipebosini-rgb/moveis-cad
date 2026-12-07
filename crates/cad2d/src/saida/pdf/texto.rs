//! O texto invisível da prancha: a camada que deixa o PDF buscável e copiável.
//!
//! A letra que se **vê** é o contorno (igual à tela); por cima dela vai uma linha de texto em
//! modo de renderização 3 (`3 Tr`, invisível) na fonte **Helvetica**, uma das 14 fontes-base do
//! PDF (Type1, `WinAnsiEncoding`): não precisa embutir fonte nem tem licença de fonte para
//! carregar no arquivo. O leitor de PDF só a usa para achar e copiar o texto; como nunca a
//! desenha, a diferença entre a Helvetica e a Liberation Sans do contorno não aparece.
//!
//! Para a seleção (o retângulo azul do leitor) cair sobre a letra, a linha é posicionada na linha
//! de base do texto, com a **altura das maiúsculas** igual à do texto ([`ALTURA_DA_MAIUSCULA`]) e a
//! largura esticada por `Tz` (escala horizontal) até a largura da tinta do texto.
//!
//! As larguras são as do AFM da Helvetica (Adobe Core 14), em milésimos do corpo. Um erro nelas só
//! mexe no `Tz` (o retângulo da seleção fica um pouco largo ou curto), nunca no texto.
//! [CONFERIR com um leitor real: o retângulo de seleção sobre as letras.]

use crate::codificacao::byte_win_ansi;

/// Altura da maiúscula da Helvetica, em milésimos do corpo (`CapHeight` 718 do AFM).
pub(super) const ALTURA_DA_MAIUSCULA: f64 = 0.718;

/// Larguras dos caracteres `0x20..=0x7E` da Helvetica (milésimos do corpo).
const LARGURAS_ASCII: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, // 20..2F
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, // 30..3F
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, // 40..4F
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, // 50..5F
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, // 60..6F
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, // 70..7E
];

/// Larguras dos bytes `0x80..=0xBF` (os sem uso valem 0).
const LARGURAS_80_BF: [u16; 64] = [
    556, 0, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0, // 80..8F
    0, 222, 222, 333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 0, 500, 667, // 90..9F
    278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556, 584, 333, 737, 333, // A0..AF
    400, 584, 333, 333, 333, 556, 537, 278, 333, 333, 365, 556, 834, 834, 834, 611, // B0..BF
];

/// Larguras dos bytes `0xC0..=0xFF`.
const LARGURAS_C0_FF: [u16; 64] = [
    667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, // C0..CF
    722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611, // D0..DF
    556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278, // E0..EF
    556, 556, 556, 556, 556, 556, 556, 584, 611, 556, 556, 556, 556, 500, 556, 500, // F0..FF
];

/// A largura (milésimos do corpo) do byte da `WinAnsiEncoding` na Helvetica.
pub(super) fn largura_do_byte(b: u8) -> u32 {
    let w = match b {
        0x20..=0x7E => LARGURAS_ASCII[usize::from(b - 0x20)],
        0x80..=0xBF => LARGURAS_80_BF[usize::from(b - 0x80)],
        0xC0..=0xFF => LARGURAS_C0_FF[usize::from(b - 0xC0)],
        _ => 0,
    };
    u32::from(w)
}

/// O texto em bytes da `WinAnsiEncoding`. Espaço em branco de controle (tabulação, quebra de
/// linha) vira espaço; o que a codificação não tem vira `?`. O `bool` diz se algum caractere
/// **de verdade** (não espaço de controle) foi trocado por `?`, com o primeiro deles. Só as
/// primeiras `maximo` letras entram (o mesmo teto do texto visível, para o texto invisível não
/// passar do que se desenha).
pub(super) fn para_win_ansi(texto: &str, maximo: usize) -> (Vec<u8>, Option<char>) {
    let mut bytes = Vec::with_capacity(texto.len().min(maximo));
    let mut trocado = None;
    for c in texto.chars().take(maximo) {
        if let Some(b) = byte_win_ansi(c) {
            bytes.push(b);
        } else if matches!(c, '\t' | '\n' | '\r' | '\u{0B}' | '\u{0C}') {
            bytes.push(b' ');
        } else {
            bytes.push(b'?');
            trocado.get_or_insert(c);
        }
    }
    (bytes, trocado)
}

/// A largura natural da linha (milésimos do corpo). A soma é em `u64`: um texto de milhões de
/// letras não estoura.
pub(super) fn largura_da_linha(bytes: &[u8]) -> u64 {
    bytes.iter().map(|&b| u64::from(largura_do_byte(b))).sum()
}

/// O texto sem os espaços das duas pontas. A tinta do trecho (e a largura que o `Tz` leva a ela)
/// começa na primeira letra com tinta e termina na última: os espaços das pontas não têm tinta,
/// e deixá-los na linha invisível deslocaria a seleção.
pub(super) fn sem_espacos_das_pontas(bytes: &[u8]) -> &[u8] {
    let inicio = bytes.iter().position(|&b| b != b' ').unwrap_or(bytes.len());
    let fim = bytes
        .iter()
        .rposition(|&b| b != b' ')
        .map_or(inicio, |i| i + 1);
    &bytes[inicio..fim]
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn larguras_conhecidas_da_helvetica() {
        assert_eq!(largura_do_byte(b' '), 278);
        assert_eq!(largura_do_byte(b'A'), 667);
        assert_eq!(largura_do_byte(b'W'), 944);
        assert_eq!(largura_do_byte(b'i'), 222);
        assert_eq!(largura_do_byte(b'm'), 833);
        assert_eq!(largura_do_byte(b'0'), 556);
        assert_eq!(largura_do_byte(0xE7), 500, "ç é um c com cedilha");
        assert_eq!(largura_do_byte(0xE3), 556, "ã é um a com til");
        assert_eq!(largura_do_byte(0xBA), 365, "º");
        assert_eq!(largura_do_byte(0xD8), 778, "Ø");
        assert_eq!(largura_do_byte(0xB0), 400, "°");
        assert_eq!(largura_do_byte(0x7F), 0);
    }

    #[test]
    fn todo_imprimivel_tem_largura() {
        for b in (0x20u8..=0x7E).chain(0xA0..=0xFF) {
            assert!(largura_do_byte(b) > 0, "byte {b:#X}");
        }
    }

    #[test]
    fn acentos_viram_bytes_da_win_ansi() {
        let (b, t) = para_win_ansi("Coração ºé Ø 5±1°", 100);
        assert_eq!(t, None);
        assert_eq!(
            b,
            b"Cora\xE7\xE3o \xBA\xE9 \xD8 5\xB11\xB0".to_vec(),
            "{b:?}"
        );
    }

    #[test]
    fn o_que_nao_existe_vira_interrogacao_e_informa() {
        let (b, t) = para_win_ansi("a→b\tc\n", 100);
        assert_eq!(b, b"a?b c ".to_vec());
        assert_eq!(t, Some('→'));
        let (b, t) = para_win_ansi("a\tb", 100);
        assert_eq!((b, t), (b"a b".to_vec(), None));
    }

    #[test]
    fn largura_da_linha_soma() {
        assert_eq!(largura_da_linha(b"Aim"), 667 + 222 + 833);
        assert_eq!(largura_da_linha(b""), 0);
    }

    #[test]
    fn largura_da_linha_nao_estoura_com_texto_enorme() {
        // 4,3 milhões de `@` (1015 cada) passam de `u32::MAX` milésimos.
        let bytes = vec![b'@'; 4_300_000];
        assert_eq!(largura_da_linha(&bytes), 4_300_000 * 1015);
        assert!(largura_da_linha(&bytes) > u64::from(u32::MAX));
    }

    #[test]
    fn so_as_primeiras_letras_entram() {
        let (b, _) = para_win_ansi("abcdef", 3);
        assert_eq!(b, b"abc");
    }

    #[test]
    fn espacos_das_pontas_saem() {
        assert_eq!(sem_espacos_das_pontas(b"  com espaco  "), b"com espaco");
        assert_eq!(sem_espacos_das_pontas(b"ab"), b"ab");
        assert_eq!(sem_espacos_das_pontas(b"   "), b"");
        assert_eq!(sem_espacos_das_pontas(b""), b"");
        assert_eq!(sem_espacos_das_pontas(b" a b "), b"a b");
    }
}
