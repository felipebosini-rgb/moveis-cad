//! O extrator de teste do PDF (etapa 6B, parte 2), escrito à mão e **só para os testes**: lê o
//! arquivo pela tabela de referência cruzada (conferindo cada posição), descomprime os fluxos de
//! conteúdo, interpreta os operadores que o gerador usa e devolve os caminhos em **mm de papel**
//! (origem no canto inferior esquerdo da folha, como na prancha), com a cor, a espessura, a camada
//! e o recorte de cada um. Não é um leitor de PDF completo: entende o que o `cad2d` escreve (e
//! mais alguns operadores, como `cm`, para não depender do jeito de o gerador escrever).
#![allow(dead_code)]

use std::collections::HashMap;

pub const MM_POR_PONTO: f64 = 25.4 / 72.0;

// ---------------------------------------------------------------------------------------
// Tokens e objetos
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    Nome(String),
    Str(Vec<u8>),
    Op(String),
    AbreArr,
    FechaArr,
    AbreDic,
    FechaDic,
}

fn delimitador(b: u8) -> bool {
    matches!(
        b,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

fn espaco(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

pub fn tokens(s: &[u8]) -> Vec<Tok> {
    let mut t = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let b = s[i];
        if espaco(b) {
            i += 1;
        } else if b == b'%' {
            while i < s.len() && s[i] != b'\n' && s[i] != b'\r' {
                i += 1;
            }
        } else if b == b'/' {
            let ini = i + 1;
            i += 1;
            while i < s.len() && !espaco(s[i]) && !delimitador(s[i]) {
                i += 1;
            }
            t.push(Tok::Nome(String::from_utf8_lossy(&s[ini..i]).into_owned()));
        } else if b == b'(' {
            let mut nivel = 1;
            let mut v = Vec::new();
            i += 1;
            while i < s.len() && nivel > 0 {
                match s[i] {
                    b'\\' => {
                        i += 1;
                        match s.get(i).copied() {
                            Some(b'n') => v.push(b'\n'),
                            Some(b'r') => v.push(b'\r'),
                            Some(b't') => v.push(b'\t'),
                            Some(b'b') => v.push(8),
                            Some(b'f') => v.push(12),
                            Some(c @ b'0'..=b'7') => {
                                let mut n = u32::from(c - b'0');
                                for _ in 0..2 {
                                    if let Some(d @ b'0'..=b'7') = s.get(i + 1).copied() {
                                        n = n * 8 + u32::from(d - b'0');
                                        i += 1;
                                    }
                                }
                                v.push(n as u8);
                            }
                            Some(b'\n') => {}
                            Some(c) => v.push(c),
                            None => {}
                        }
                    }
                    b'(' => {
                        nivel += 1;
                        v.push(b'(');
                    }
                    b')' => {
                        nivel -= 1;
                        if nivel > 0 {
                            v.push(b')');
                        }
                    }
                    c => v.push(c),
                }
                i += 1;
            }
            assert_eq!(nivel, 0, "string sem fechar");
            t.push(Tok::Str(v));
        } else if b == b'<' && s.get(i + 1) == Some(&b'<') {
            t.push(Tok::AbreDic);
            i += 2;
        } else if b == b'>' && s.get(i + 1) == Some(&b'>') {
            t.push(Tok::FechaDic);
            i += 2;
        } else if b == b'<' {
            let mut hex = Vec::new();
            i += 1;
            while i < s.len() && s[i] != b'>' {
                if !espaco(s[i]) {
                    hex.push(s[i]);
                }
                i += 1;
            }
            i += 1;
            if hex.len() % 2 == 1 {
                hex.push(b'0');
            }
            let v = hex
                .chunks(2)
                .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
                .collect();
            t.push(Tok::Str(v));
        } else if b == b'[' {
            t.push(Tok::AbreArr);
            i += 1;
        } else if b == b']' {
            t.push(Tok::FechaArr);
            i += 1;
        } else if b == b')' || b == b'>' || b == b'{' || b == b'}' {
            panic!("delimitador solto {:?} na posição {i}", b as char);
        } else {
            let ini = i;
            while i < s.len() && !espaco(s[i]) && !delimitador(s[i]) {
                i += 1;
            }
            let p = std::str::from_utf8(&s[ini..i]).expect("palavra em UTF-8");
            let eh_numero = p
                .bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.'))
                && p.bytes().any(|c| c.is_ascii_digit());
            if eh_numero {
                t.push(Tok::Num(
                    p.parse().unwrap_or_else(|_| panic!("número ruim {p}")),
                ));
            } else {
                t.push(Tok::Op(p.to_owned()));
            }
        }
    }
    t
}

#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
    Num(f64),
    Nome(String),
    Texto(Vec<u8>),
    Arr(Vec<Obj>),
    Dic(Vec<(String, Obj)>),
    Ref(i32),
    Bool(bool),
    Nulo,
}

impl Obj {
    pub fn pega(&self, chave: &str) -> Option<&Obj> {
        match self {
            Obj::Dic(v) => v.iter().find(|(k, _)| k == chave).map(|(_, o)| o),
            _ => None,
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Obj::Num(n) => *n,
            o => panic!("não é número: {o:?}"),
        }
    }
    pub fn nome(&self) -> &str {
        match self {
            Obj::Nome(n) => n,
            o => panic!("não é nome: {o:?}"),
        }
    }
    pub fn arr(&self) -> &[Obj] {
        match self {
            Obj::Arr(a) => a,
            o => panic!("não é array: {o:?}"),
        }
    }
    pub fn referencia(&self) -> i32 {
        match self {
            Obj::Ref(r) => *r,
            o => panic!("não é referência: {o:?}"),
        }
    }
}

fn objeto(t: &[Tok], i: &mut usize) -> Obj {
    let tok = t[*i].clone();
    *i += 1;
    match tok {
        Tok::Num(n) => {
            // Referência: n g R
            if let (Some(Tok::Num(_)), Some(Tok::Op(r))) = (t.get(*i), t.get(*i + 1))
                && r == "R"
                && n.fract() == 0.0
            {
                *i += 2;
                return Obj::Ref(n as i32);
            }
            Obj::Num(n)
        }
        Tok::Nome(n) => Obj::Nome(n),
        Tok::Str(s) => Obj::Texto(s),
        Tok::Op(o) if o == "true" => Obj::Bool(true),
        Tok::Op(o) if o == "false" => Obj::Bool(false),
        Tok::Op(o) if o == "null" => Obj::Nulo,
        Tok::AbreArr => {
            let mut v = Vec::new();
            while t[*i] != Tok::FechaArr {
                v.push(objeto(t, i));
            }
            *i += 1;
            Obj::Arr(v)
        }
        Tok::AbreDic => {
            let mut v = Vec::new();
            while t[*i] != Tok::FechaDic {
                let Tok::Nome(k) = t[*i].clone() else {
                    panic!("chave de dicionário não é nome: {:?}", t[*i])
                };
                *i += 1;
                v.push((k, objeto(t, i)));
            }
            *i += 1;
            Obj::Dic(v)
        }
        o => panic!("token inesperado {o:?}"),
    }
}

pub fn objeto_de(texto: &[u8]) -> Obj {
    let t = tokens(texto);
    let mut i = 0;
    objeto(&t, &mut i)
}

/// O texto de uma string do PDF (UTF-16BE com marca, ou Latin-1).
pub fn texto_pdf(b: &[u8]) -> String {
    if b.starts_with(&[0xFE, 0xFF]) {
        let u: Vec<u16> = b[2..]
            .chunks(2)
            .map(|p| u16::from_be_bytes([p[0], *p.get(1).unwrap_or(&0)]))
            .collect();
        String::from_utf16(&u).expect("UTF-16 válido")
    } else {
        b.iter().map(|&c| char::from(c)).collect()
    }
}

// ---------------------------------------------------------------------------------------
// Caminhos
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Reta((f64, f64)),
    Curva([(f64, f64); 3]),
}

impl Seg {
    pub fn fim(&self) -> (f64, f64) {
        match self {
            Seg::Reta(p) => *p,
            Seg::Curva(c) => c[2],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sub {
    pub inicio: (f64, f64),
    pub segs: Vec<Seg>,
    pub fechado: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caminho {
    pub subs: Vec<Sub>,
}

impl Caminho {
    /// Os pontos do caminho (inícios e fins dos segmentos; os pontos de controle ficam de fora).
    pub fn pontos(&self) -> Vec<(f64, f64)> {
        let mut v = Vec::new();
        for s in &self.subs {
            v.push(s.inicio);
            for g in &s.segs {
                v.push(g.fim());
            }
        }
        v
    }

    /// A caixa `(x mín, y mín, x máx, y máx)` dos pontos (sem os de controle).
    pub fn caixa(&self) -> Option<(f64, f64, f64, f64)> {
        caixa_de(&self.pontos())
    }

    /// `n` pontos **sobre** cada curva e os pontos das retas.
    pub fn amostrar(&self, n: usize) -> Vec<(f64, f64)> {
        let mut v = Vec::new();
        for s in &self.subs {
            let mut p0 = s.inicio;
            v.push(p0);
            for g in &s.segs {
                match g {
                    Seg::Reta(p) => v.push(*p),
                    Seg::Curva(c) => {
                        for i in 1..=n {
                            let t = i as f64 / n as f64;
                            let u = 1.0 - t;
                            v.push((
                                u * u * u * p0.0
                                    + 3.0 * u * u * t * c[0].0
                                    + 3.0 * u * t * t * c[1].0
                                    + t * t * t * c[2].0,
                                u * u * u * p0.1
                                    + 3.0 * u * u * t * c[0].1
                                    + 3.0 * u * t * t * c[1].1
                                    + t * t * t * c[2].1,
                            ));
                        }
                    }
                }
                p0 = g.fim();
            }
        }
        v
    }

    /// O comprimento do caminho (as curvas amostradas).
    pub fn comprimento(&self) -> f64 {
        let mut total = 0.0;
        for s in &self.subs {
            let mut ant = s.inicio;
            let mut um = Caminho {
                subs: vec![Sub {
                    inicio: s.inicio,
                    segs: s.segs.clone(),
                    fechado: false,
                }],
            }
            .amostrar(64)
            .into_iter();
            um.next();
            for p in um {
                total += ((p.0 - ant.0).powi(2) + (p.1 - ant.1).powi(2)).sqrt();
                ant = p;
            }
        }
        total
    }

    pub fn n_segmentos(&self) -> usize {
        self.subs.iter().map(|s| s.segs.len()).sum()
    }
}

pub fn caixa_de(p: &[(f64, f64)]) -> Option<(f64, f64, f64, f64)> {
    let mut it = p.iter();
    let &(x, y) = it.next()?;
    Some(it.fold((x, y, x, y), |(a, b, c, d), &(px, py)| {
        (a.min(px), b.min(py), c.max(px), d.max(py))
    }))
}

// ---------------------------------------------------------------------------------------
// O que o conteúdo desenha
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tipo {
    Traco,
    /// Preenchimento; `par_impar` é `f*`.
    Preenchimento {
        par_impar: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecorteLido {
    pub caminho: Caminho,
    pub par_impar: bool,
}

#[derive(Clone, Debug)]
pub struct Desenho {
    pub tipo: Tipo,
    pub caminho: Caminho,
    pub rgb: u32,
    /// A espessura em mm de papel (a do `w` vezes a escala da `cm`).
    pub largura_mm: f64,
    pub ponta: i32,
    pub canto: i32,
    pub camada: Option<String>,
    pub recortes: Vec<RecorteLido>,
}

impl Desenho {
    /// A caixa do primeiro recorte retangular (o `re W n` da janela), em mm.
    pub fn janela(&self) -> Option<(f64, f64, f64, f64)> {
        self.recortes.first().and_then(|r| r.caminho.caixa())
    }
}

#[derive(Clone, Debug)]
pub struct TextoLido {
    pub bytes: Vec<u8>,
    /// O corpo (em mm de papel).
    pub tamanho_mm: f64,
    pub tz: f64,
    pub modo: i32,
    /// A matriz do texto já com a `cm`, com a translação em mm.
    pub matriz: [f64; 6],
    pub fonte: String,
    pub camada: Option<String>,
    pub recortes: Vec<RecorteLido>,
}

#[derive(Clone, Debug)]
pub struct Pagina {
    pub largura_mm: f64,
    pub altura_mm: f64,
    pub media_box_pt: [f64; 4],
    pub conteudo: Vec<u8>,
    pub desenhos: Vec<Desenho>,
    pub textos: Vec<TextoLido>,
    /// Os nomes das camadas (OCGs) nos recursos da página.
    pub camadas_dos_recursos: Vec<String>,
    /// Os operadores, na ordem, para conferir a estrutura (`q`/`Q`, `BDC`/`EMC`); só os do
    /// conteúdo da página e das formas chamadas, na ordem em que rodam.
    pub operadores: Vec<String>,
    /// Quantas formas (letras) os recursos da página listam.
    pub formas_nos_recursos: usize,
    /// Quantas chamadas de forma (`Do`) a página faz.
    pub chamadas_de_forma: usize,
}

impl Pagina {
    pub fn tracos(&self) -> impl Iterator<Item = &Desenho> {
        self.desenhos.iter().filter(|d| d.tipo == Tipo::Traco)
    }
    pub fn preenchimentos(&self) -> impl Iterator<Item = &Desenho> {
        self.desenhos
            .iter()
            .filter(|d| matches!(d.tipo, Tipo::Preenchimento { .. }))
    }
    pub fn da_camada<'a>(&'a self, nome: &'a str) -> impl Iterator<Item = &'a Desenho> {
        self.desenhos
            .iter()
            .filter(move |d| d.camada.as_deref() == Some(nome))
    }
}

pub struct Documento {
    pub bytes: Vec<u8>,
    pub objetos: HashMap<i32, (Obj, Option<Vec<u8>>)>,
    pub catalogo: Obj,
    pub informacao: Option<Obj>,
    pub paginas: Vec<Pagina>,
    /// Os nomes dos OCGs, na ordem do `/OCGs` do catálogo.
    pub ocgs: Vec<String>,
    pub versao: String,
}

fn achar(h: &[u8], agulha: &[u8], desde: usize) -> Option<usize> {
    h.get(desde..)?
        .windows(agulha.len())
        .position(|w| w == agulha)
        .map(|p| p + desde)
}

fn achar_ultimo(h: &[u8], agulha: &[u8]) -> Option<usize> {
    h.windows(agulha.len()).rposition(|w| w == agulha)
}

impl Documento {
    /// Lê o PDF, conferindo o cabeçalho, a tabela de referência cruzada (cada posição aponta
    /// para `N 0 obj`), o trailer e os comprimentos dos fluxos.
    pub fn ler(bytes: &[u8]) -> Documento {
        assert!(bytes.starts_with(b"%PDF-1."), "cabeçalho");
        let versao = String::from_utf8_lossy(&bytes[5..8]).into_owned();
        assert!(
            bytes.ends_with(b"%%EOF\n") || bytes.ends_with(b"%%EOF"),
            "fim"
        );
        let sx = achar_ultimo(bytes, b"startxref").expect("startxref");
        let tail = &bytes[sx + 9..];
        let off: usize = String::from_utf8_lossy(tail)
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(bytes[off..].starts_with(b"xref"), "xref na posição {off}");
        let fim_xref = achar(bytes, b"trailer", off).expect("trailer");
        let tabela = String::from_utf8_lossy(&bytes[off + 4..fim_xref]).into_owned();
        let mut linhas = tabela.lines().filter(|l| !l.trim().is_empty());
        let cab: Vec<usize> = linhas
            .next()
            .unwrap()
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        assert_eq!(cab[0], 0);
        let total = cab[1];
        let entradas: Vec<&str> = linhas.collect();
        assert_eq!(entradas.len(), total, "entradas do xref");
        let mut posicoes = HashMap::new();
        for (n, e) in entradas.iter().enumerate() {
            assert_eq!(e.len(), 18, "entrada de 20 bytes (18 mais CR LF): {e:?}");
            if n == 0 {
                assert!(e.ends_with('f'));
                continue;
            }
            let pos: usize = e[..10].parse().unwrap();
            assert!(e.ends_with(" n"), "entrada em uso");
            posicoes.insert(n as i32, pos);
        }
        // O trailer.
        let ini_trailer = fim_xref + b"trailer".len();
        let t = tokens(&bytes[ini_trailer..sx]);
        let mut i = 0;
        let trailer = objeto(&t, &mut i);
        assert_eq!(trailer.pega("Size").unwrap().num() as usize, total);
        let raiz = trailer.pega("Root").unwrap().referencia();

        let mut objetos = HashMap::new();
        for (&n, &pos) in &posicoes {
            let marca = format!("{n} 0 obj");
            assert!(
                bytes[pos..].starts_with(marca.as_bytes()),
                "objeto {n}: a posição {pos} do xref não aponta para «{marca}»"
            );
            let corpo = pos + marca.len();
            let fim = achar(bytes, b"endobj", corpo).expect("endobj");
            let pedaco = &bytes[corpo..fim];
            let (dic, dados) = match achar(pedaco, b"stream", 0) {
                // Cuidado: "stream" também aparece em "endstream"; o primeiro é o de abertura.
                Some(p) => {
                    let dic = objeto_de(&pedaco[..p]);
                    let len = dic.pega("Length").expect("Length").num() as usize;
                    let ini = p + b"stream".len();
                    let ini = if pedaco[ini..].starts_with(b"\r\n") {
                        ini + 2
                    } else {
                        assert_eq!(pedaco[ini], b'\n', "stream seguido de quebra");
                        ini + 1
                    };
                    let dados = pedaco[ini..ini + len].to_vec();
                    let resto = &pedaco[ini + len..];
                    assert!(
                        String::from_utf8_lossy(resto).trim() == "endstream",
                        "o fluxo de {n} não termina onde o /Length diz: {:?}",
                        String::from_utf8_lossy(&resto[..resto.len().min(20)])
                    );
                    (dic, Some(dados))
                }
                None => (objeto_de(pedaco), None),
            };
            objetos.insert(n, (dic, dados));
        }
        let catalogo = objetos[&raiz].0.clone();
        let informacao = trailer
            .pega("Info")
            .map(|r| objetos[&r.referencia()].0.clone());

        // As camadas.
        let ocgs: Vec<String> = match catalogo.pega("OCProperties") {
            Some(oc) => oc
                .pega("OCGs")
                .unwrap()
                .arr()
                .iter()
                .map(|r| nome_do_ocg(&objetos, r.referencia()))
                .collect(),
            None => Vec::new(),
        };

        // As páginas, na ordem da árvore.
        let raiz_paginas = catalogo.pega("Pages").unwrap().referencia();
        let mut ordem = Vec::new();
        coletar_paginas(&objetos, raiz_paginas, &mut ordem);
        let paginas = ordem
            .iter()
            .map(|&n| ler_pagina(&objetos, n))
            .collect::<Vec<_>>();
        Documento {
            bytes: bytes.to_vec(),
            objetos,
            catalogo,
            informacao,
            paginas,
            ocgs,
            versao,
        }
    }
}

fn nome_do_ocg(objetos: &HashMap<i32, (Obj, Option<Vec<u8>>)>, n: i32) -> String {
    let (d, _) = &objetos[&n];
    assert_eq!(d.pega("Type").unwrap().nome(), "OCG");
    match d.pega("Name").unwrap() {
        Obj::Texto(b) => texto_pdf(b),
        o => panic!("nome do OCG: {o:?}"),
    }
}

fn coletar_paginas(objetos: &HashMap<i32, (Obj, Option<Vec<u8>>)>, n: i32, saida: &mut Vec<i32>) {
    let (d, _) = &objetos[&n];
    match d.pega("Type").unwrap().nome() {
        "Pages" => {
            let kids = d.pega("Kids").unwrap().arr();
            assert_eq!(d.pega("Count").unwrap().num() as usize, kids.len());
            for k in kids {
                coletar_paginas(objetos, k.referencia(), saida);
            }
        }
        "Page" => saida.push(n),
        t => panic!("tipo {t}"),
    }
}

pub fn descomprimir(dic: &Obj, dados: &[u8]) -> Vec<u8> {
    match dic.pega("Filter") {
        None => dados.to_vec(),
        Some(f) => {
            assert_eq!(f.nome(), "FlateDecode");
            miniz_oxide::inflate::decompress_to_vec_zlib(dados).expect("zlib válido")
        }
    }
}

fn ler_pagina(objetos: &HashMap<i32, (Obj, Option<Vec<u8>>)>, n: i32) -> Pagina {
    let (d, _) = &objetos[&n];
    let mb: Vec<f64> = d
        .pega("MediaBox")
        .unwrap()
        .arr()
        .iter()
        .map(Obj::num)
        .collect();
    let media = [mb[0], mb[1], mb[2], mb[3]];
    let ref_conteudo = d.pega("Contents").unwrap().referencia();
    let (dic, dados) = &objetos[&ref_conteudo];
    let conteudo = descomprimir(dic, dados.as_ref().expect("fluxo"));
    // Recursos: os nomes dos OCGs.
    let recursos = d.pega("Resources").unwrap();
    let mut mapa: HashMap<String, String> = HashMap::new();
    if let Some(Obj::Dic(props)) = recursos.pega("Properties") {
        for (k, v) in props {
            mapa.insert(k.clone(), nome_do_ocg(objetos, v.referencia()));
        }
    }
    let mut camadas_dos_recursos: Vec<String> = mapa.values().cloned().collect();
    camadas_dos_recursos.sort();
    let mut formas: HashMap<String, Forma> = HashMap::new();
    if let Some(Obj::Dic(xs)) = recursos.pega("XObject") {
        for (k, v) in xs {
            let (dic, dados) = &objetos[&v.referencia()];
            assert_eq!(dic.pega("Subtype").unwrap().nome(), "Form");
            let m: Vec<f64> = dic
                .pega("Matrix")
                .map(|m| m.arr().iter().map(Obj::num).collect())
                .unwrap_or_else(|| vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            let bbox = dic.pega("BBox").expect("BBox").arr();
            assert_eq!(bbox.len(), 4);
            formas.insert(
                k.clone(),
                Forma {
                    matriz: [m[0], m[1], m[2], m[3], m[4], m[5]],
                    conteudo: descomprimir(dic, dados.as_ref().expect("fluxo da forma")),
                },
            );
        }
    }
    let (desenhos, textos, operadores, chamadas_de_forma) = interpretar(&conteudo, &mapa, &formas);
    Pagina {
        largura_mm: (media[2] - media[0]) * MM_POR_PONTO,
        altura_mm: (media[3] - media[1]) * MM_POR_PONTO,
        media_box_pt: media,
        conteudo,
        desenhos,
        textos,
        camadas_dos_recursos,
        operadores,
        formas_nos_recursos: formas.len(),
        chamadas_de_forma,
    }
}

// ---------------------------------------------------------------------------------------
// O interpretador do conteúdo
// ---------------------------------------------------------------------------------------

type Mat = [f64; 6];

fn multiplicar(a: Mat, b: Mat) -> Mat {
    // Primeiro `a`, depois `b` (como a `cm`: nova = a x ctm).
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn aplicar(m: Mat, p: (f64, f64)) -> (f64, f64) {
    (
        m[0] * p.0 + m[2] * p.1 + m[4],
        m[1] * p.0 + m[3] * p.1 + m[5],
    )
}

#[derive(Clone)]
struct Gs {
    ctm: Mat,
    largura: f64,
    ponta: i32,
    canto: i32,
    rgb_traco: u32,
    rgb_preench: u32,
    recortes: Vec<RecorteLido>,
    modo: i32,
    tz: f64,
    tamanho: f64,
    fonte: String,
}

fn rgb_de(c: &[f64]) -> u32 {
    let v = |x: f64| (x * 255.0).round().clamp(0.0, 255.0) as u32;
    match c.len() {
        3 => (v(c[0]) << 16) | (v(c[1]) << 8) | v(c[2]),
        1 => (v(c[0]) << 16) | (v(c[0]) << 8) | v(c[0]),
        n => panic!("cor com {n} componentes"),
    }
}

/// Uma forma (Form XObject) lida do arquivo: a matriz e o conteúdo já descomprimido.
struct Forma {
    matriz: Mat,
    conteudo: Vec<u8>,
}

struct Interprete<'a> {
    gs: Gs,
    pilha: Vec<Gs>,
    marcados: Vec<Option<String>>,
    caminho: Caminho,
    atual: Option<Sub>,
    recorte_pendente: Option<bool>,
    desenhos: Vec<Desenho>,
    textos: Vec<TextoLido>,
    operadores: Vec<String>,
    tm: Mat,
    em_texto: bool,
    camadas: &'a HashMap<String, String>,
    formas: &'a HashMap<String, Forma>,
    /// Quantas formas foram chamadas (`Do`).
    chamadas: usize,
}

fn interpretar(
    conteudo: &[u8],
    camadas: &HashMap<String, String>,
    formas: &HashMap<String, Forma>,
) -> (Vec<Desenho>, Vec<TextoLido>, Vec<String>, usize) {
    let mut i = Interprete {
        gs: Gs {
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            largura: 1.0,
            ponta: 0,
            canto: 0,
            rgb_traco: 0,
            rgb_preench: 0,
            recortes: Vec::new(),
            modo: 0,
            tz: 100.0,
            tamanho: 0.0,
            fonte: String::new(),
        },
        pilha: Vec::new(),
        marcados: Vec::new(),
        caminho: Caminho::default(),
        atual: None,
        recorte_pendente: None,
        desenhos: Vec::new(),
        textos: Vec::new(),
        operadores: Vec::new(),
        tm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        em_texto: false,
        camadas,
        formas,
        chamadas: 0,
    };
    i.rodar(conteudo);
    assert!(i.pilha.is_empty(), "q sem Q no fim da página");
    assert!(i.marcados.is_empty(), "BDC sem EMC no fim da página");
    assert!(
        i.atual.is_none() && i.caminho.subs.is_empty(),
        "caminho sem pintar"
    );
    assert!(!i.em_texto, "BT sem ET");
    (i.desenhos, i.textos, i.operadores, i.chamadas)
}

fn mm(p: (f64, f64)) -> (f64, f64) {
    (p.0 * MM_POR_PONTO, p.1 * MM_POR_PONTO)
}

impl Interprete<'_> {
    fn camada_atual(&self) -> Option<String> {
        self.marcados.iter().rev().find_map(Clone::clone)
    }

    fn rodar(&mut self, conteudo: &[u8]) {
        let toks = tokens(conteudo);
        let mut operandos: Vec<Tok> = Vec::new();
        for tok in toks {
            let op = match tok {
                Tok::Op(o) => o,
                outro => {
                    operandos.push(outro);
                    continue;
                }
            };
            self.operador(&op, &operandos);
            operandos.clear();
        }
    }

    fn operador(&mut self, op: &str, operandos: &[Tok]) {
        let nums: Vec<f64> = operandos
            .iter()
            .filter_map(|t| if let Tok::Num(n) = t { Some(*n) } else { None })
            .collect();
        self.operadores.push(op.to_owned());
        let pt = |m: Mat, p: (f64, f64)| mm(aplicar(m, p));
        match op {
            "q" => self.pilha.push(self.gs.clone()),
            "Q" => self.gs = self.pilha.pop().expect("Q sem q"),
            "cm" => {
                assert_eq!(nums.len(), 6);
                self.gs.ctm = multiplicar(
                    [nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]],
                    self.gs.ctm,
                );
            }
            "w" => self.gs.largura = nums[0],
            "J" => self.gs.ponta = nums[0] as i32,
            "j" => self.gs.canto = nums[0] as i32,
            "RG" | "G" => self.gs.rgb_traco = rgb_de(&nums),
            "rg" | "g" => self.gs.rgb_preench = rgb_de(&nums),
            "m" => {
                if let Some(s) = self.atual.take() {
                    self.caminho.subs.push(s);
                }
                let p = pt(self.gs.ctm, (nums[0], nums[1]));
                self.atual = Some(Sub {
                    inicio: p,
                    segs: Vec::new(),
                    fechado: false,
                });
            }
            "l" => {
                let p = pt(self.gs.ctm, (nums[0], nums[1]));
                self.atual
                    .as_mut()
                    .expect("l sem m")
                    .segs
                    .push(Seg::Reta(p));
            }
            "c" => {
                let c = [
                    pt(self.gs.ctm, (nums[0], nums[1])),
                    pt(self.gs.ctm, (nums[2], nums[3])),
                    pt(self.gs.ctm, (nums[4], nums[5])),
                ];
                self.atual
                    .as_mut()
                    .expect("c sem m")
                    .segs
                    .push(Seg::Curva(c));
            }
            "h" => self.atual.as_mut().expect("h sem m").fechado = true,
            "re" => {
                if let Some(s) = self.atual.take() {
                    self.caminho.subs.push(s);
                }
                let (x, y, w, h) = (nums[0], nums[1], nums[2], nums[3]);
                let ctm = self.gs.ctm;
                self.atual = Some(Sub {
                    inicio: pt(ctm, (x, y)),
                    segs: vec![
                        Seg::Reta(pt(ctm, (x + w, y))),
                        Seg::Reta(pt(ctm, (x + w, y + h))),
                        Seg::Reta(pt(ctm, (x, y + h))),
                    ],
                    fechado: true,
                });
            }
            "W" => self.recorte_pendente = Some(false),
            "W*" => self.recorte_pendente = Some(true),
            "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => self.pintar(op),
            "BDC" => {
                let nome = match operandos {
                    [Tok::Nome(t), Tok::Nome(p)] if t == "OC" => Some(
                        self.camadas
                            .get(p)
                            .unwrap_or_else(|| panic!("propriedade {p} fora dos recursos"))
                            .clone(),
                    ),
                    _ => None,
                };
                self.marcados.push(nome);
            }
            "BMC" => self.marcados.push(None),
            "EMC" => {
                self.marcados.pop().expect("EMC sem BDC");
            }
            "BT" => {
                assert!(!self.em_texto, "BT dentro de BT");
                self.em_texto = true;
                self.tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
            }
            "ET" => {
                assert!(self.em_texto);
                self.em_texto = false;
            }
            "Tr" => self.gs.modo = nums[0] as i32,
            "Tz" => self.gs.tz = nums[0],
            "Tf" => {
                let Some(Tok::Nome(f)) = operandos.first() else {
                    panic!("Tf sem fonte")
                };
                self.gs.fonte = f.clone();
                self.gs.tamanho = nums[0];
            }
            "Tm" => self.tm = [nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]],
            "Tj" => {
                let Some(Tok::Str(s)) = operandos.first() else {
                    panic!("Tj sem string")
                };
                let m = multiplicar(self.tm, self.gs.ctm);
                let (e, f) = mm((m[4], m[5]));
                self.textos.push(TextoLido {
                    bytes: s.clone(),
                    tamanho_mm: self.gs.tamanho * MM_POR_PONTO,
                    tz: self.gs.tz,
                    modo: self.gs.modo,
                    matriz: [m[0], m[1], m[2], m[3], e, f],
                    fonte: self.gs.fonte.clone(),
                    camada: self.camada_atual(),
                    recortes: self.gs.recortes.clone(),
                });
            }
            "Do" => {
                let Some(Tok::Nome(nome)) = operandos.first() else {
                    panic!("Do sem nome")
                };
                let forma = self
                    .formas
                    .get(nome)
                    .unwrap_or_else(|| panic!("forma {nome} fora dos recursos"));
                self.chamadas += 1;
                // A forma roda com o estado de agora e a matriz dela; o estado volta depois.
                let guardado = self.gs.clone();
                let fundo = self.pilha.len();
                self.gs.ctm = multiplicar(forma.matriz, self.gs.ctm);
                let conteudo = forma.conteudo.clone();
                self.rodar(&conteudo);
                assert_eq!(self.pilha.len(), fundo, "a forma deixou q sem Q");
                self.gs = guardado;
            }
            outro => panic!("operador não tratado pelo extrator: {outro}"),
        }
    }

    fn pintar(&mut self, op: &str) {
        if let Some(mut s) = self.atual.take() {
            if matches!(op, "s" | "b" | "b*") {
                s.fechado = true;
            }
            self.caminho.subs.push(s);
        }
        let feito = std::mem::take(&mut self.caminho);
        if let Some(par_impar) = self.recorte_pendente.take() {
            self.gs.recortes.push(RecorteLido {
                caminho: feito.clone(),
                par_impar,
            });
        }
        let ctm = self.gs.ctm;
        let escala = (ctm[0] * ctm[3] - ctm[1] * ctm[2]).abs().sqrt();
        let largura_mm = self.gs.largura * escala * MM_POR_PONTO;
        let camada = self.camada_atual();
        let gs = self.gs.clone();
        let mut empurrar = |tipo: Tipo, rgb: u32| {
            self.desenhos.push(Desenho {
                tipo,
                caminho: feito.clone(),
                rgb,
                largura_mm,
                ponta: gs.ponta,
                canto: gs.canto,
                camada: camada.clone(),
                recortes: gs.recortes.clone(),
            });
        };
        match op {
            "S" | "s" => empurrar(Tipo::Traco, gs.rgb_traco),
            "f" | "F" => empurrar(Tipo::Preenchimento { par_impar: false }, gs.rgb_preench),
            "f*" => empurrar(Tipo::Preenchimento { par_impar: true }, gs.rgb_preench),
            "B" | "b" => {
                empurrar(Tipo::Preenchimento { par_impar: false }, gs.rgb_preench);
                empurrar(Tipo::Traco, gs.rgb_traco);
            }
            "B*" | "b*" => {
                empurrar(Tipo::Preenchimento { par_impar: true }, gs.rgb_preench);
                empurrar(Tipo::Traco, gs.rgb_traco);
            }
            _ => {}
        }
    }
}

/// Procura no conteúdo bruto números em notação científica (`1e-5`), que o PDF não aceita.
pub fn tem_notacao_cientifica(conteudo: &[u8]) -> bool {
    tokens_brutos(conteudo).any(|p| {
        let b = p.as_bytes();
        b.iter().any(|c| c.is_ascii_digit())
            && b.iter()
                .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E'))
            && b.iter().any(|c| matches!(c, b'e' | b'E'))
    })
}

fn tokens_brutos(c: &[u8]) -> impl Iterator<Item = &str> {
    std::str::from_utf8(c)
        .unwrap_or("")
        .split(|ch: char| ch.is_whitespace())
        .filter(|p| !p.is_empty())
}

// ---------------------------------------------------------------------------------------
// Pranchas montadas à mão
// ---------------------------------------------------------------------------------------

use std::sync::Arc;

use cad2d::exibicao::{CorExibicao, Exibicao, FormaPrimitiva, Primitiva, Recorte, TextoDesenhado};
use cad2d::penas::{NOME_ABNT, TabelaDePenas, resolver_tabela};
use cad2d::prancha::ExibicaoDaPrancha;
use cad2d::saida::pdf::{OpcoesDoPdf, PaginaDoPdf, SaidaDoPdf, gerar_pdf};
use modelo::Ponto2D;

pub fn p2(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

pub fn primitiva(camada: &str, aci: i32, espessura: i32, forma: FormaPrimitiva) -> Primitiva {
    Primitiva {
        camada: Arc::from(camada),
        cor: CorExibicao::de_aci(aci),
        espessura,
        origem: None,
        recorte: None,
        forma,
    }
}

pub fn segmento(camada: &str, aci: i32, espessura: i32, a: (f64, f64), b: (f64, f64)) -> Primitiva {
    primitiva(
        camada,
        aci,
        espessura,
        FormaPrimitiva::Segmento {
            a: p2(a.0, a.1),
            b: p2(b.0, b.1),
        },
    )
}

pub fn circulo(camada: &str, aci: i32, centro: (f64, f64), raio: f64) -> Primitiva {
    primitiva(
        camada,
        aci,
        25,
        FormaPrimitiva::Arco {
            centro: p2(centro.0, centro.1),
            raio,
            angulo_inicio: 0.0,
            angulo_fim: 360.0,
            circulo: true,
        },
    )
}

pub fn texto(
    camada: &str,
    aci: i32,
    t: &str,
    base: (f64, f64),
    altura: f64,
    largura: f64,
) -> Primitiva {
    primitiva(
        camada,
        aci,
        25,
        FormaPrimitiva::Texto(TextoDesenhado {
            texto: t.to_owned(),
            base: p2(base.0, base.1),
            altura,
            largura,
            rotacao: 0.0,
            espelhado: false,
        }),
    )
}

pub fn com_recorte(mut p: Primitiva, min: (f64, f64), max: (f64, f64)) -> Primitiva {
    p.recorte = Some(Recorte {
        min: p2(min.0, min.1),
        max: p2(max.0, max.1),
        poligono: None,
    });
    p
}

pub fn prancha_de(papel: (f64, f64), primitivas: Vec<Primitiva>) -> ExibicaoDaPrancha {
    let mut exibicao = Exibicao::nova();
    exibicao.primitivas = primitivas;
    ExibicaoDaPrancha {
        exibicao,
        papel,
        avisos: Vec::new(),
        janelas: Vec::new(),
        vistas_geradas: 0,
        vistas_do_cache: 0,
    }
}

pub fn tabela_abnt() -> TabelaDePenas {
    resolver_tabela(Some(NOME_ABNT), &[]).tabela
}

/// Gera o PDF de uma prancha com a tabela dada, sem compressão (para olhar o conteúdo).
pub fn pdf_de(prancha: &ExibicaoDaPrancha, tabela: &TabelaDePenas) -> SaidaDoPdf {
    gerar_pdf(
        &[PaginaDoPdf { prancha, tabela }],
        &OpcoesDoPdf {
            comprimir: false,
            ..OpcoesDoPdf::default()
        },
    )
    .expect("gerar o PDF")
}
