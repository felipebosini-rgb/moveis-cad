//! Divisão do arquivo em linhas lógicas (usada no OBJ e no MTL).

use std::borrow::Cow;

/// Uma linha lógica: o texto (sem o fim de linha) e o número da primeira linha física
/// (a contagem começa em 1).
pub(super) type Linha<'a> = (usize, Cow<'a, [u8]>);

/// Percorre os bytes linha a linha.
///
/// - O fim de linha pode ser LF, CRLF ou CR sozinho.
/// - Uma linha que termina em `\` (com espaços ou tabs depois, no máximo) continua na
///   seguinte: a barra some e as duas partes são unidas por um espaço. A linha lógica
///   leva o número da primeira linha física. Linha de comentário (que começa com `#`)
///   nunca continua: o `\` no fim dela faz parte do texto (`# Exportado de C:\Obra\`).
/// - O BOM UTF-8 do começo é descartado.
///
/// Não aloca para linhas sem continuação e gasta tempo linear nos bytes.
pub(super) struct Linhas<'a> {
    resto: &'a [u8],
    proxima: usize,
}

impl<'a> Linhas<'a> {
    pub(super) fn novas(bytes: &'a [u8]) -> Self {
        Self {
            resto: bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes),
            proxima: 1,
        }
    }

    /// Tira do `resto` a próxima linha física (sem o fim de linha).
    fn fisica(&mut self) -> &'a [u8] {
        let fim = self
            .resto
            .iter()
            .position(|&b| b == b'\n' || b == b'\r')
            .unwrap_or(self.resto.len());
        let linha = &self.resto[..fim];
        let mut seguinte = fim;
        match self.resto.get(fim) {
            Some(b'\r') if self.resto.get(fim + 1) == Some(&b'\n') => seguinte += 2,
            Some(_) => seguinte += 1,
            None => {}
        }
        self.resto = &self.resto[seguinte..];
        self.proxima += 1;
        linha
    }
}

/// A linha é um comentário (o primeiro caractere que não é espaço ou tab é `#`).
fn e_comentario(linha: &[u8]) -> bool {
    linha
        .iter()
        .find(|&&b| b != b' ' && b != b'\t')
        .is_some_and(|&b| b == b'#')
}

/// Se a linha termina em `\` (seguida só de espaços ou tabs), devolve o que vem antes.
fn sem_continuacao(linha: &[u8]) -> Option<&[u8]> {
    let fim = linha
        .iter()
        .rposition(|&b| b != b' ' && b != b'\t')
        .map_or(0, |p| p + 1);
    linha[..fim].strip_suffix(b"\\")
}

impl<'a> Iterator for Linhas<'a> {
    type Item = Linha<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.resto.is_empty() {
            return None;
        }
        let numero = self.proxima;
        let primeira = self.fisica();
        if e_comentario(primeira) {
            return Some((numero, Cow::Borrowed(primeira)));
        }
        let Some(inicio) = sem_continuacao(primeira) else {
            return Some((numero, Cow::Borrowed(primeira)));
        };
        let mut junta = inicio.to_vec();
        while !self.resto.is_empty() {
            let parte = self.fisica();
            junta.push(b' ');
            match sem_continuacao(parte) {
                Some(sem_barra) => junta.extend_from_slice(sem_barra),
                None => {
                    junta.extend_from_slice(parte);
                    break;
                }
            }
        }
        Some((numero, Cow::Owned(junta)))
    }
}

/// Os tokens da linha, separados por espaço em branco ASCII.
pub(super) fn tokens(linha: &[u8]) -> impl Iterator<Item = &[u8]> {
    linha
        .split(|b| b.is_ascii_whitespace())
        .filter(|t| !t.is_empty())
}

/// A linha sem espaços em branco ASCII nas pontas.
pub(super) fn aparar(linha: &[u8]) -> &[u8] {
    let inicio = linha
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(linha.len());
    let fim = linha
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(inicio, |p| p + 1);
    &linha[inicio..fim]
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linhas(bytes: &[u8]) -> Vec<(usize, String)> {
        Linhas::novas(bytes)
            .map(|(n, l)| (n, String::from_utf8_lossy(&l).into_owned()))
            .collect()
    }

    #[test]
    fn fins_de_linha() {
        let esperado = vec![
            (1, "a".to_string()),
            (2, "b".to_string()),
            (3, "c".to_string()),
        ];
        assert_eq!(linhas(b"a\nb\nc"), esperado);
        assert_eq!(linhas(b"a\r\nb\r\nc\r\n"), esperado);
        assert_eq!(linhas(b"a\rb\rc\r"), esperado);
        assert_eq!(linhas(b"a\nb\rc\n"), esperado);
    }

    #[test]
    fn linhas_em_branco_contam() {
        assert_eq!(
            linhas(b"a\n\n\r\nb"),
            vec![
                (1, "a".into()),
                (2, "".into()),
                (3, "".into()),
                (4, "b".into())
            ]
        );
        assert!(linhas(b"").is_empty());
    }

    #[test]
    fn continuacao_une_com_espaco_e_mantem_a_numeracao() {
        assert_eq!(
            linhas(b"a \\\nb \\  \r\nc\nd"),
            vec![(1, "a  b  c".into()), (4, "d".into())]
        );
        // A continuação no último byte do arquivo termina a linha.
        assert_eq!(linhas(b"a\\"), vec![(1, "a".into())]);
        assert_eq!(linhas(b"a\\\n"), vec![(1, "a".into())]);
        assert_eq!(linhas(b"\\\n\\\n"), vec![(1, " ".into())]);
    }

    #[test]
    fn comentario_nao_continua() {
        assert_eq!(
            linhas(b"# C:\\Obra\\\nv 1\n  #x \\\nv 2"),
            vec![
                (1, "# C:\\Obra\\".into()),
                (2, "v 1".into()),
                (3, "  #x \\".into()),
                (4, "v 2".into())
            ]
        );
    }

    #[test]
    fn bom_no_comeco_e_descartado() {
        assert_eq!(linhas(b"\xEF\xBB\xBFv 1"), vec![(1, "v 1".into())]);
    }

    #[test]
    fn tokens_e_aparar() {
        let t: Vec<&[u8]> = tokens(b"  a\tb  c ").collect();
        assert_eq!(t, vec![b"a" as &[u8], b"b", b"c"]);
        assert_eq!(aparar(b"  a b \t"), b"a b");
        assert_eq!(aparar(b"   "), b"");
    }
}
