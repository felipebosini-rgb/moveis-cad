//! Leitor mínimo de PDF, SÓ PARA TESTES: confere a estrutura do PDF que o pacote escreve.
#![allow(dead_code)]

/// O que o leitor extrai.
pub struct Lido {
    pub paginas: usize,
    /// Conteúdo (bytes) de cada página, na ordem.
    pub conteudos: Vec<Vec<u8>>,
}

fn acha(h: &[u8], agulha: &[u8], desde: usize) -> Option<usize> {
    h.get(desde..)?
        .windows(agulha.len())
        .position(|w| w == agulha)
        .map(|p| p + desde)
}

fn numero_depois(h: &[u8], marca: &[u8], desde: usize) -> usize {
    let p = acha(h, marca, desde).unwrap_or_else(|| panic!("sem {:?}", marca)) + marca.len();
    let texto: String = h[p..]
        .iter()
        .skip_while(|b| b.is_ascii_whitespace())
        .take_while(|b| b.is_ascii_digit())
        .map(|b| char::from(*b))
        .collect();
    texto.parse().expect("número")
}

/// Lê e confere: cabeçalho, `startxref`, `xref` (cada offset aponta para `N 0 obj`),
/// trailer, `%%EOF` e a contagem de páginas.
pub fn ler(pdf: &[u8]) -> Lido {
    assert!(pdf.starts_with(b"%PDF-1.4\n"), "cabeçalho");
    assert!(pdf.ends_with(b"%%EOF\n"), "%%EOF");
    let sx = acha(pdf, b"startxref\n", 0).expect("startxref");
    let inicio = numero_depois(pdf, b"startxref\n", sx);
    assert!(pdf[inicio..].starts_with(b"xref\n0 "), "xref no lugar");
    let total = numero_depois(pdf, b"xref\n0 ", inicio);
    let linhas = acha(pdf, b"\n", inicio + 5).expect("quebra") + 1;
    let tabela = &pdf[linhas..];
    assert!(tabela.starts_with(b"0000000000 65535 f \n"));
    for n in 1..total {
        let e = &tabela[n * 20..(n + 1) * 20];
        assert_eq!(e.len(), 20);
        assert!(e.ends_with(b" 00000 n \n"), "entrada {n}");
        let off: usize = std::str::from_utf8(&e[..10])
            .expect("utf8")
            .parse()
            .expect("offset");
        let esperado = format!("{n} 0 obj\n");
        assert!(
            pdf[off..].starts_with(esperado.as_bytes()),
            "objeto {n} não está no offset {off}"
        );
    }
    let tr = acha(pdf, b"trailer\n", inicio).expect("trailer");
    assert_eq!(numero_depois(pdf, b"/Size ", tr), total);
    let raiz = acha(pdf, b"/Type /Pages", 0).expect("pages");
    let contagem = numero_depois(pdf, b"/Count ", raiz);
    let mut conteudos = Vec::new();
    let mut desde = 0;
    while let Some(p) = acha(pdf, b"/Type /Page /Parent", desde) {
        let ref_conteudo = numero_depois(pdf, b"/Contents ", p);
        let obj = acha(pdf, format!("\n{ref_conteudo} 0 obj\n").as_bytes(), 0).expect("obj");
        let s = acha(pdf, b"stream\n", obj).expect("stream") + 7;
        let e = acha(pdf, b"endstream", s).expect("endstream");
        let declarado = numero_depois(pdf, b"/Length ", obj);
        assert_eq!(declarado, e - s, "/Length");
        conteudos.push(pdf[s..e].to_vec());
        desde = p + 10;
    }
    assert_eq!(conteudos.len(), contagem, "páginas x /Count");
    assert_eq!(total, 6 + 2 * contagem, "objetos");
    Lido {
        paginas: contagem,
        conteudos,
    }
}
