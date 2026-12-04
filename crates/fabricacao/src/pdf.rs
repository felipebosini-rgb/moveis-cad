//! Escritor de PDF 1.4 mínimo, só o que as etiquetas e o plano de corte precisam.
//!
//! - Páginas com tamanho em pontos (1 pt = 1/72 pol; origem no canto inferior esquerdo).
//! - Texto nas fontes padrão `Helvetica` e `Helvetica-Bold` (Type1, `WinAnsiEncoding`, sem
//!   embutir fonte). O texto UTF-8 vira CP1252 ([`para_winansi`]); caractere sem mapeamento
//!   vira `?`.
//! - Linhas, retângulos, círculos, largura de traço e preenchimento preto.
//! - Sem compressão e sem data: as mesmas entradas dão sempre os mesmos bytes.
//!
//! Estrutura: objeto 1 = catálogo, 2 = árvore de páginas, 3 e 4 = fontes, 5 = informações
//! (título e produtor), depois, para cada página, o objeto da página e o do conteúdo.

use std::fmt::Write as _;

/// Fonte de texto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fonte {
    Normal,
    Negrito,
}

impl Fonte {
    const fn nome_no_recurso(self) -> &'static str {
        match self {
            Fonte::Normal => "F1",
            Fonte::Negrito => "F2",
        }
    }
}

/// Larguras (milésimos de em) dos caracteres ASCII 32..=126 do Helvetica.
const LARGURA_NORMAL: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, // 32..47
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, // 48..63
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, // 64..79
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, // 80..95
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, // 96..111
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, // 112..126
];

/// Larguras do Helvetica-Bold, mesma ordem.
const LARGURA_NEGRITO: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, // 32..47
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, // 48..63
    975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, // 64..79
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, // 80..95
    333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, // 96..111
    611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584, // 112..126
];

/// Converte um caractere para o byte do WinAnsi (CP1252). `None` se não existe nele.
/// Controles (`\n`, `\t`...) viram espaço.
pub fn byte_winansi(c: char) -> Option<u8> {
    let n = c as u32;
    Some(match n {
        0..=0x1F | 0x7F => b' ',
        0x20..=0x7E | 0xA0..=0xFF => n as u8,
        0x20AC => 0x80,
        0x201A => 0x82,
        0x0192 => 0x83,
        0x201E => 0x84,
        0x2026 => 0x85,
        0x2020 => 0x86,
        0x2021 => 0x87,
        0x02C6 => 0x88,
        0x2030 => 0x89,
        0x0160 => 0x8A,
        0x2039 => 0x8B,
        0x0152 => 0x8C,
        0x017D => 0x8E,
        0x2018 => 0x91,
        0x2019 => 0x92,
        0x201C => 0x93,
        0x201D => 0x94,
        0x2022 => 0x95,
        0x2013 => 0x96,
        0x2014 => 0x97,
        0x02DC => 0x98,
        0x2122 => 0x99,
        0x0161 => 0x9A,
        0x203A => 0x9B,
        0x0153 => 0x9C,
        0x017E => 0x9E,
        0x0178 => 0x9F,
        _ => return None,
    })
}

/// Texto UTF-8 em bytes WinAnsi; o que não existe no WinAnsi vira `?`.
pub fn para_winansi(texto: &str) -> Vec<u8> {
    texto
        .chars()
        .map(|c| byte_winansi(c).unwrap_or(b'?'))
        .collect()
}

/// Letra ASCII que serve de medida para um byte WinAnsi acima de 0x7F (acentuados valem a
/// letra base, que é como o Helvetica os desenha).
fn base_do_byte(b: u8) -> Option<u8> {
    Some(match b {
        0xC0..=0xC5 => b'A',
        0xC7 => b'C',
        0xC8..=0xCB => b'E',
        0xCC..=0xCF => b'I',
        0xD1 => b'N',
        0xD2..=0xD6 | 0xD8 => b'O',
        0xD9..=0xDC => b'U',
        0xDD | 0x9F => b'Y',
        0xE0..=0xE5 => b'a',
        0xE7 => b'c',
        0xE8..=0xEB => b'e',
        0xEC..=0xEF => b'i',
        0xF1 => b'n',
        0xF2..=0xF6 | 0xF8 => b'o',
        0xF9..=0xFC => b'u',
        0xFD | 0xFF => b'y',
        0x8A => b'S',
        0x9A => b's',
        0x8E => b'Z',
        0x9E => b'z',
        _ => return None,
    })
}

/// Largura de um byte WinAnsi em milésimos de em.
fn largura_do_byte(fonte: Fonte, b: u8) -> u16 {
    let tabela = match fonte {
        Fonte::Normal => &LARGURA_NORMAL,
        Fonte::Negrito => &LARGURA_NEGRITO,
    };
    match b {
        0x20..=0x7E => tabela[usize::from(b - 0x20)],
        0xA0 => 278,
        0x85 | 0x97 | 0x99 | 0xC6 | 0xE6 | 0x8C | 0x9C => 1000,
        0x95 => 350,
        0x96 => 556,
        0xD7 | 0xF7 | 0xB1 | 0xAC => 584,
        0xB0 => 400,
        0xB7 => 278,
        _ => base_do_byte(b).map_or(556, |l| tabela[usize::from(l - 0x20)]),
    }
}

/// Largura do texto em pontos, para o tamanho dado (métrica do Helvetica; acentuados valem a
/// letra base).
pub fn largura_do_texto(fonte: Fonte, tamanho: f64, texto: &str) -> f64 {
    let soma: u32 = para_winansi(texto)
        .iter()
        .map(|b| u32::from(largura_do_byte(fonte, *b)))
        .sum();
    f64::from(soma) * tamanho / 1000.0
}

/// Corta o texto para caber em `maximo` pontos, trocando o fim por reticências (`…`).
/// Devolve o texto inteiro se já cabe; se nem as reticências cabem, devolve vazio.
pub fn limitar_texto(fonte: Fonte, tamanho: f64, texto: &str, maximo: f64) -> String {
    if largura_do_texto(fonte, tamanho, texto) <= maximo {
        return texto.to_owned();
    }
    let reticencias = largura_do_texto(fonte, tamanho, "…");
    let mut saida = String::new();
    let mut largura = reticencias;
    for c in texto.chars() {
        let l = largura_do_texto(fonte, tamanho, c.encode_utf8(&mut [0; 4]));
        if largura + l > maximo {
            break;
        }
        largura += l;
        saida.push(c);
    }
    if largura > maximo {
        return String::new();
    }
    let saida = saida.trim_end().to_owned();
    format!("{saida}…")
}

/// Número em ponto decimal com até 2 casas, sem zeros à direita (determinístico).
fn numero(v: f64) -> String {
    let mut s = format!("{v:.2}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { "0".to_owned() } else { s }
}

/// Uma página: tamanho e fluxo de conteúdo.
#[derive(Clone, Debug, PartialEq)]
pub struct Pagina {
    pub largura: f64,
    pub altura: f64,
    conteudo: Vec<u8>,
}

impl Pagina {
    /// Página em branco com o tamanho em pontos.
    pub fn nova(largura: f64, altura: f64) -> Self {
        Pagina {
            largura,
            altura,
            conteudo: Vec::new(),
        }
    }

    fn operador(&mut self, texto: &str) {
        self.conteudo.extend_from_slice(texto.as_bytes());
        self.conteudo.push(b'\n');
    }

    /// Largura do traço, em pontos.
    pub fn largura_do_traco(&mut self, pontos: f64) {
        self.operador(&format!("{} w", numero(pontos)));
    }

    /// Linha reta.
    pub fn linha(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        self.operador(&format!(
            "{} {} m {} {} l S",
            numero(x1),
            numero(y1),
            numero(x2),
            numero(y2)
        ));
    }

    /// Retângulo (canto inferior esquerdo, largura, altura), só o contorno.
    pub fn retangulo(&mut self, x: f64, y: f64, largura: f64, altura: f64) {
        self.operador(&format!(
            "{} {} {} {} re S",
            numero(x),
            numero(y),
            numero(largura),
            numero(altura)
        ));
    }

    /// Retângulo preenchido de preto.
    pub fn retangulo_cheio(&mut self, x: f64, y: f64, largura: f64, altura: f64) {
        self.operador(&format!(
            "{} {} {} {} re f",
            numero(x),
            numero(y),
            numero(largura),
            numero(altura)
        ));
    }

    fn caminho_do_circulo(&mut self, cx: f64, cy: f64, r: f64) -> String {
        // Quatro curvas de Bézier; k = 4/3 * (sqrt(2) - 1).
        let k = 0.552_284_749_8 * r;
        let (x0, y0) = (cx + r, cy);
        let mut s = format!("{} {} m ", numero(x0), numero(y0));
        let curvas = [
            (cx + r, cy + k, cx + k, cy + r, cx, cy + r),
            (cx - k, cy + r, cx - r, cy + k, cx - r, cy),
            (cx - r, cy - k, cx - k, cy - r, cx, cy - r),
            (cx + k, cy - r, cx + r, cy - k, cx + r, cy),
        ];
        for (a, b, c, d, e, f) in curvas {
            let _ = write!(
                s,
                "{} {} {} {} {} {} c ",
                numero(a),
                numero(b),
                numero(c),
                numero(d),
                numero(e),
                numero(f)
            );
        }
        s
    }

    /// Círculo só com o contorno.
    pub fn circulo(&mut self, cx: f64, cy: f64, r: f64) {
        let s = self.caminho_do_circulo(cx, cy, r);
        self.operador(&format!("{s}S"));
    }

    /// Círculo preenchido de preto.
    pub fn circulo_cheio(&mut self, cx: f64, cy: f64, r: f64) {
        let s = self.caminho_do_circulo(cx, cy, r);
        self.operador(&format!("{s}f"));
    }

    /// Polígono preenchido de preto.
    pub fn poligono_cheio(&mut self, pontos: &[(f64, f64)]) {
        let Some((primeiro, resto)) = pontos.split_first() else {
            return;
        };
        let mut s = format!("{} {} m ", numero(primeiro.0), numero(primeiro.1));
        for (x, y) in resto {
            let _ = write!(s, "{} {} l ", numero(*x), numero(*y));
        }
        s.push('f');
        self.operador(&s);
    }

    /// Texto com a linha de base em `(x, y)`.
    pub fn texto(&mut self, x: f64, y: f64, fonte: Fonte, tamanho: f64, texto: &str) {
        self.conteudo.extend_from_slice(
            format!(
                "BT /{} {} Tf {} {} Td (",
                fonte.nome_no_recurso(),
                numero(tamanho),
                numero(x),
                numero(y)
            )
            .as_bytes(),
        );
        for b in para_winansi(texto) {
            if matches!(b, b'(' | b')' | b'\\') {
                self.conteudo.push(b'\\');
            }
            self.conteudo.push(b);
        }
        self.conteudo.extend_from_slice(b") Tj ET\n");
    }

    /// O fluxo de conteúdo (bytes), para os testes.
    #[cfg(test)]
    pub fn conteudo(&self) -> &[u8] {
        &self.conteudo
    }
}

/// Documento PDF: páginas e título.
#[derive(Clone, Debug, PartialEq)]
pub struct Documento {
    pub titulo: String,
    /// Data de criação já no formato do PDF (`D:AAAAMMDDhhmmssZ`). `None` = sem data, que é o
    /// que garante o mesmo arquivo para as mesmas entradas.
    pub data_de_criacao: Option<String>,
    pub paginas: Vec<Pagina>,
}

fn literal(texto: &str) -> Vec<u8> {
    let mut v = vec![b'('];
    for b in para_winansi(texto) {
        if matches!(b, b'(' | b')' | b'\\') {
            v.push(b'\\');
        }
        v.push(b);
    }
    v.push(b')');
    v
}

impl Documento {
    pub fn novo(titulo: &str) -> Self {
        Documento {
            titulo: titulo.to_owned(),
            data_de_criacao: None,
            paginas: Vec::new(),
        }
    }

    /// Os bytes do PDF (cabeçalho, objetos, `xref`, `trailer`, `%%EOF`).
    pub fn para_bytes(&self) -> Vec<u8> {
        let primeira_pagina = 6usize;
        let total_de_objetos = 5 + 2 * self.paginas.len();
        let mut saida: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut posicoes: Vec<usize> = Vec::with_capacity(total_de_objetos);
        let mut objeto = |saida: &mut Vec<u8>, corpo: &[u8]| {
            posicoes.push(saida.len());
            let n = posicoes.len();
            saida.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
            saida.extend_from_slice(corpo);
            saida.extend_from_slice(b"\nendobj\n");
        };

        objeto(&mut saida, b"<< /Type /Catalog /Pages 2 0 R >>");
        let filhas: Vec<String> = (0..self.paginas.len())
            .map(|i| format!("{} 0 R", primeira_pagina + 2 * i))
            .collect();
        objeto(
            &mut saida,
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                filhas.join(" "),
                self.paginas.len()
            )
            .as_bytes(),
        );
        objeto(
            &mut saida,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        );
        objeto(
            &mut saida,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
        );
        let mut info = b"<< /Title ".to_vec();
        info.extend(literal(&self.titulo));
        info.extend_from_slice(b" /Producer (moveis-cad)");
        if let Some(data) = &self.data_de_criacao {
            info.extend_from_slice(b" /CreationDate ");
            info.extend(literal(data));
        }
        info.extend_from_slice(b" >>");
        objeto(&mut saida, &info);

        for (i, pagina) in self.paginas.iter().enumerate() {
            let conteudo = primeira_pagina + 2 * i + 1;
            objeto(
                &mut saida,
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
                     /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {conteudo} 0 R >>",
                    numero(pagina.largura),
                    numero(pagina.altura)
                )
                .as_bytes(),
            );
            let mut corpo =
                format!("<< /Length {} >>\nstream\n", pagina.conteudo.len()).into_bytes();
            corpo.extend_from_slice(&pagina.conteudo);
            corpo.extend_from_slice(b"endstream");
            objeto(&mut saida, &corpo);
        }

        let inicio_do_xref = saida.len();
        saida.extend_from_slice(format!("xref\n0 {}\n", total_de_objetos + 1).as_bytes());
        saida.extend_from_slice(b"0000000000 65535 f \n");
        for p in &posicoes {
            saida.extend_from_slice(format!("{p:010} 00000 n \n").as_bytes());
        }
        saida.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{inicio_do_xref}\n%%EOF\n",
                total_de_objetos + 1
            )
            .as_bytes(),
        );
        saida
    }
}

/// Leitor mínimo de PDF só para testes (o mesmo arquivo serve aos testes de integração).
#[cfg(test)]
#[path = "../tests/comum/leitor_pdf.rs"]
pub(crate) mod leitor_de_teste;

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn winansi_cobre_os_acentos_do_portugues() {
        let acentos = "áàâãçéêíóôõúÁÀÂÃÇÉÊÍÓÔÕÚüÜ";
        let bytes = para_winansi(acentos);
        assert_eq!(bytes.len(), acentos.chars().count());
        assert!(bytes.iter().all(|b| *b >= 0xC0));
        assert_eq!(para_winansi("Cômoda"), b"C\xF4moda");
        assert_eq!(para_winansi("ç"), vec![0xE7]);
        assert_eq!(para_winansi("Ã"), vec![0xC3]);
        assert_eq!(para_winansi("…–€"), vec![0x85, 0x96, 0x80]);
    }

    #[test]
    fn sem_mapeamento_vira_interrogacao() {
        assert_eq!(para_winansi("a日b😀"), b"a?b?");
        assert_eq!(para_winansi("a\tb\n"), b"a b ");
    }

    #[test]
    fn escapa_parenteses_e_barra() {
        let mut p = Pagina::nova(100.0, 100.0);
        p.texto(1.0, 2.0, Fonte::Normal, 10.0, "a(b)c\\d");
        let c = String::from_utf8_lossy(p.conteudo()).into_owned();
        assert!(c.contains("(a\\(b\\)c\\\\d) Tj"), "{c}");
    }

    #[test]
    fn largura_do_helvetica_confere_com_a_tabela() {
        // "Hello": H 722 + e 556 + l 222 + l 222 + o 556 = 2278.
        let l = largura_do_texto(Fonte::Normal, 10.0, "Hello");
        assert!((l - 22.78).abs() < 1e-9, "{l}");
        // Negrito: H 722 + e 556 + l 278 + l 278 + o 611 = 2445.
        let n = largura_do_texto(Fonte::Negrito, 10.0, "Hello");
        assert!((n - 24.45).abs() < 1e-9, "{n}");
        // Acentuado vale a letra base.
        assert_eq!(
            largura_do_texto(Fonte::Normal, 10.0, "é"),
            largura_do_texto(Fonte::Normal, 10.0, "e")
        );
    }

    #[test]
    fn limita_com_reticencias() {
        let t = "Armário superior de canto com porta";
        let l = limitar_texto(Fonte::Normal, 8.0, t, 60.0);
        assert!(
            l.ends_with('…') && l.chars().count() < t.chars().count(),
            "{l}"
        );
        assert!(largura_do_texto(Fonte::Normal, 8.0, &l) <= 60.0);
        assert_eq!(limitar_texto(Fonte::Normal, 8.0, "curto", 60.0), "curto");
        assert_eq!(limitar_texto(Fonte::Normal, 8.0, t, 1.0), "");
    }

    #[test]
    fn documento_tem_xref_e_paginas_certos() {
        let mut d = Documento::novo("Teste (1)");
        for i in 0..3 {
            let mut p = Pagina::nova(595.28, 841.89);
            p.largura_do_traco(0.5);
            p.linha(10.0, 10.0, 100.0, 10.0);
            p.retangulo(5.0, 5.0, 20.0, 20.0);
            p.retangulo_cheio(5.0, 5.0, 2.0, 2.0);
            p.circulo(30.0, 30.0, 3.0);
            p.circulo_cheio(40.0, 30.0, 1.0);
            p.texto(
                20.0,
                700.0,
                Fonte::Negrito,
                12.0,
                &format!("Página {i} ção"),
            );
            d.paginas.push(p);
        }
        let bytes = d.para_bytes();
        let lido = leitor_de_teste::ler(&bytes);
        assert_eq!(lido.paginas, 3);
        let c1 = &lido.conteudos[1];
        assert!(
            c1.windows(8).any(|w| w == b"(P\xE1gina "),
            "texto WinAnsi no fluxo"
        );
        assert!(bytes.windows(12).any(|w| w == b"/Title (Test"));
        assert_eq!(bytes, d.para_bytes(), "determinístico");
    }

    #[test]
    fn documento_vazio_e_valido() {
        let lido = leitor_de_teste::ler(&Documento::novo("x").para_bytes());
        assert_eq!(lido.paginas, 0);
    }

    #[test]
    fn data_de_criacao_so_se_pedida() {
        let mut d = Documento::novo("x");
        assert!(!String::from_utf8_lossy(&d.para_bytes()).contains("CreationDate"));
        d.data_de_criacao = Some("D:20261204000000Z".to_owned());
        assert!(
            String::from_utf8_lossy(&d.para_bytes()).contains("/CreationDate (D:20261204000000Z)")
        );
        leitor_de_teste::ler(&d.para_bytes());
    }

    #[test]
    fn numeros_sem_zeros_sobrando() {
        assert_eq!(numero(1.0), "1");
        assert_eq!(numero(1.5), "1.5");
        assert_eq!(numero(-0.001), "0");
        assert_eq!(numero(595.276), "595.28");
    }
}
