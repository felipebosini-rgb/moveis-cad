//! Um JSON mínimo, só o que os metadados precisam: um escritor com chaves **na ordem em que foram
//! postas** e números formatados de modo estável (determinismo byte a byte), e um leitor pequeno
//! (usado pelos testes e por quem quiser conferir o texto gerado). O pacote não tem `serde_json`
//! (nenhuma dependência nova), e escrever à mão evita a reordenação de chaves.

use std::fmt::Write as _;

/// Um valor JSON.
#[derive(Clone, Debug, PartialEq)]
pub enum Valor {
    Nulo,
    Booleano(bool),
    Numero(f64),
    Texto(String),
    Lista(Vec<Valor>),
    /// Pares chave-valor na ordem de escrita.
    Objeto(Vec<(String, Valor)>),
}

impl Valor {
    pub fn inteiro(v: impl Into<i64>) -> Valor {
        Valor::Numero(v.into() as f64)
    }

    pub fn texto(v: impl Into<String>) -> Valor {
        Valor::Texto(v.into())
    }

    pub fn lista_de_numeros(v: &[f64]) -> Valor {
        Valor::Lista(v.iter().map(|&n| Valor::Numero(n)).collect())
    }

    /// Um objeto a partir de pares.
    pub fn objeto<const N: usize>(pares: [(&str, Valor); N]) -> Valor {
        Valor::Objeto(pares.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    /// O valor de uma chave de um objeto.
    pub fn chave(&self, nome: &str) -> Option<&Valor> {
        match self {
            Valor::Objeto(p) => p.iter().find(|(k, _)| k == nome).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn como_numero(&self) -> Option<f64> {
        match self {
            Valor::Numero(n) => Some(*n),
            _ => None,
        }
    }

    pub fn como_texto(&self) -> Option<&str> {
        match self {
            Valor::Texto(t) => Some(t),
            _ => None,
        }
    }

    pub fn como_lista(&self) -> Option<&[Valor]> {
        match self {
            Valor::Lista(l) => Some(l),
            _ => None,
        }
    }

    /// Escreve o JSON, indentado com 2 espaços, terminado por uma quebra de linha.
    pub fn escrever(&self) -> String {
        let mut s = String::new();
        escrever_valor(self, 0, &mut s);
        s.push('\n');
        s
    }
}

/// Um número em texto estável: inteiros sem ponto; senão até 3 casas, sem zeros à direita
/// (milímetros e frações de pixel não pedem mais). Não finito vira `null` (o JSON não os tem).
fn numero(n: f64, s: &mut String) {
    if !n.is_finite() {
        s.push_str("null");
        return;
    }
    let arredondado = (n * 1000.0).round() / 1000.0;
    // `n * 1000` estoura para ~1,8e305 em diante: o JSON não tem infinito, nunca sai `inf`.
    if !arredondado.is_finite() {
        s.push_str("null");
        return;
    }
    if arredondado == arredondado.trunc() && arredondado.abs() < 1e15 {
        let _ = write!(s, "{}", arredondado as i64);
    } else {
        let t = format!("{arredondado:.3}");
        s.push_str(t.trim_end_matches('0').trim_end_matches('.'));
    }
}

fn texto(t: &str, s: &mut String) {
    s.push('"');
    for c in t.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(s, "\\u{:04x}", c as u32);
            }
            c => s.push(c),
        }
    }
    s.push('"');
}

fn indentar(nivel: usize, s: &mut String) {
    for _ in 0..nivel {
        s.push_str("  ");
    }
}

/// Uma lista só de números e curta cabe numa linha.
fn lista_curta(l: &[Valor]) -> bool {
    l.len() <= 4 && l.iter().all(|v| matches!(v, Valor::Numero(_)))
}

fn escrever_valor(v: &Valor, nivel: usize, s: &mut String) {
    match v {
        Valor::Nulo => s.push_str("null"),
        Valor::Booleano(b) => s.push_str(if *b { "true" } else { "false" }),
        Valor::Numero(n) => numero(*n, s),
        Valor::Texto(t) => texto(t, s),
        Valor::Lista(l) if l.is_empty() => s.push_str("[]"),
        Valor::Lista(l) if lista_curta(l) => {
            s.push('[');
            for (i, e) in l.iter().enumerate() {
                if i > 0 {
                    s.push_str(", ");
                }
                escrever_valor(e, nivel, s);
            }
            s.push(']');
        }
        Valor::Lista(l) => {
            s.push_str("[\n");
            for (i, e) in l.iter().enumerate() {
                indentar(nivel + 1, s);
                escrever_valor(e, nivel + 1, s);
                s.push_str(if i + 1 < l.len() { ",\n" } else { "\n" });
            }
            indentar(nivel, s);
            s.push(']');
        }
        Valor::Objeto(p) if p.is_empty() => s.push_str("{}"),
        Valor::Objeto(p) => {
            s.push_str("{\n");
            for (i, (k, e)) in p.iter().enumerate() {
                indentar(nivel + 1, s);
                texto(k, s);
                s.push_str(": ");
                escrever_valor(e, nivel + 1, s);
                s.push_str(if i + 1 < p.len() { ",\n" } else { "\n" });
            }
            indentar(nivel, s);
            s.push('}');
        }
    }
}

/// Lê um JSON (RFC 8259, sem extensões). Profundidade limitada a 64.
pub fn analisar(entrada: &str) -> Result<Valor, String> {
    let mut p = Leitor {
        b: entrada.as_bytes(),
        i: 0,
    };
    let v = p.valor(0)?;
    p.espacos();
    if p.i != p.b.len() {
        return Err(format!("texto sobrando na posição {}", p.i));
    }
    Ok(v)
}

struct Leitor<'a> {
    b: &'a [u8],
    i: usize,
}

impl Leitor<'_> {
    fn espacos(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }

    fn espera(&mut self, c: u8) -> Result<(), String> {
        if self.b.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("esperava '{}' na posição {}", c as char, self.i))
        }
    }

    fn valor(&mut self, nivel: usize) -> Result<Valor, String> {
        if nivel > 64 {
            return Err("aninhamento demais".to_string());
        }
        self.espacos();
        match self.b.get(self.i).copied() {
            Some(b'{') => {
                self.i += 1;
                let mut pares = Vec::new();
                self.espacos();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Valor::Objeto(pares));
                }
                loop {
                    self.espacos();
                    let k = self.cadeia()?;
                    self.espacos();
                    self.espera(b':')?;
                    let v = self.valor(nivel + 1)?;
                    pares.push((k, v));
                    self.espacos();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Valor::Objeto(pares));
                        }
                        _ => return Err(format!("objeto mal fechado na posição {}", self.i)),
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut itens = Vec::new();
                self.espacos();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Valor::Lista(itens));
                }
                loop {
                    itens.push(self.valor(nivel + 1)?);
                    self.espacos();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Valor::Lista(itens));
                        }
                        _ => return Err(format!("lista mal fechada na posição {}", self.i)),
                    }
                }
            }
            Some(b'"') => Ok(Valor::Texto(self.cadeia()?)),
            Some(b't') if self.b[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(Valor::Booleano(true))
            }
            Some(b'f') if self.b[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(Valor::Booleano(false))
            }
            Some(b'n') if self.b[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(Valor::Nulo)
            }
            Some(c) if c == b'-' || c.is_ascii_digit() => {
                let ini = self.i;
                while self.i < self.b.len()
                    && matches!(
                        self.b[self.i],
                        b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
                    )
                {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[ini..self.i])
                    .ok()
                    .and_then(|t| t.parse::<f64>().ok())
                    .map(Valor::Numero)
                    .ok_or_else(|| format!("número inválido na posição {ini}"))
            }
            _ => Err(format!("valor inesperado na posição {}", self.i)),
        }
    }

    fn cadeia(&mut self) -> Result<String, String> {
        self.espera(b'"')?;
        let mut bytes = Vec::new();
        loop {
            let Some(&c) = self.b.get(self.i) else {
                return Err("texto sem fim".to_string());
            };
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let Some(&e) = self.b.get(self.i) else {
                        return Err("escape sem fim".to_string());
                    };
                    self.i += 1;
                    let cod = |bytes: &mut Vec<u8>, ch: char| {
                        let mut buf = [0u8; 4];
                        bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    };
                    match e {
                        b'"' => bytes.push(b'"'),
                        b'\\' => bytes.push(b'\\'),
                        b'/' => bytes.push(b'/'),
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'b' => bytes.push(8),
                        b'f' => bytes.push(12),
                        b'u' => {
                            let h = self
                                .b
                                .get(self.i..self.i + 4)
                                .and_then(|h| std::str::from_utf8(h).ok())
                                .and_then(|h| u32::from_str_radix(h, 16).ok())
                                .and_then(char::from_u32)
                                .ok_or("escape \\u inválido")?;
                            self.i += 4;
                            cod(&mut bytes, h);
                        }
                        _ => return Err(format!("escape inválido na posição {}", self.i)),
                    }
                }
                c => bytes.push(c),
            }
        }
        String::from_utf8(bytes).map_err(|_| "texto não é UTF-8".to_string())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numeros_saem_estaveis() {
        let mut s = String::new();
        for (n, esperado) in [
            (0.0, "0"),
            (-0.0, "0"),
            (1500.0, "1500"),
            (1500.25, "1500.25"),
            (0.1 + 0.2, "0.3"),
            (2.0 / 3.0, "0.667"),
            (-12.3456, "-12.346"),
            (1e-7, "0"),
            (52.0, "52"),
            (f64::NAN, "null"),
            (f64::INFINITY, "null"),
            (f64::NEG_INFINITY, "null"),
            // Tão grandes que `n * 1000` estoura: antes saía `inf`, que não é JSON.
            (f64::MAX, "null"),
            (-f64::MAX, "null"),
            (1e306, "null"),
        ] {
            s.clear();
            numero(n, &mut s);
            assert_eq!(s, esperado, "{n}");
        }
    }

    #[test]
    fn nunca_escreve_inf_nem_nan_e_o_leitor_aceita_o_que_sai() {
        let v = Valor::Lista(
            [
                f64::NAN,
                f64::INFINITY,
                f64::MAX,
                1e306,
                1e20,
                -1e20,
                123_456_789.012_5,
            ]
            .iter()
            .map(|&n| Valor::Numero(n))
            .collect(),
        );
        let t = v.escrever();
        assert!(
            !t.to_lowercase().contains("inf") && !t.contains("NaN"),
            "{t}"
        );
        let lido = analisar(&t).expect("JSON válido");
        let n = lido.como_lista().unwrap();
        assert_eq!(n[0], Valor::Nulo);
        assert_eq!(n[2], Valor::Nulo);
        assert!((n[4].como_numero().unwrap() / 1e20 - 1.0).abs() < 1e-9);
    }

    #[test]
    fn escreve_na_ordem_e_le_de_volta() {
        let v = Valor::objeto([
            ("nome", Valor::texto("Balcão \"A\"\n")),
            ("medidas", Valor::lista_de_numeros(&[3000.0, 580.5, 870.0])),
            ("itens", Valor::Lista(vec![Valor::inteiro(1), Valor::Nulo])),
            ("ok", Valor::Booleano(true)),
            ("vazio", Valor::Objeto(vec![])),
            ("lista_vazia", Valor::Lista(vec![])),
            (
                "aninhado",
                Valor::Lista(vec![Valor::objeto([("x", Valor::Numero(1.5))])]),
            ),
        ]);
        let t = v.escrever();
        // Na ordem em que foram postas (nome antes de medidas).
        assert!(t.find("\"nome\"").unwrap() < t.find("\"medidas\"").unwrap());
        assert!(t.contains("\"medidas\": [3000, 580.5, 870]"));
        let lido = analisar(&t).unwrap();
        assert_eq!(lido, v);
        assert_eq!(
            lido.chave("nome").unwrap().como_texto(),
            Some("Balcão \"A\"\n")
        );
        assert_eq!(
            lido.chave("medidas").unwrap().como_lista().unwrap()[1].como_numero(),
            Some(580.5)
        );
    }

    #[test]
    fn leitor_recusa_json_quebrado_sem_panico() {
        for ruim in [
            "",
            "{",
            "[1,",
            "{\"a\" 1}",
            "\"abc",
            "nul",
            "[1 2]",
            "{\"a\":}",
            "1 2",
            "\"\\x\"",
            "\"\\u12\"",
        ] {
            assert!(analisar(ruim).is_err(), "{ruim:?}");
        }
        // Aninhamento absurdo não estoura a pilha.
        assert!(analisar(&"[".repeat(100)).is_err());
    }
}
