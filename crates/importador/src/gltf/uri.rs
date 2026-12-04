//! Endereços (`uri`) de buffers: `data:` com base64 ou caminho relativo com `%XX`.

/// O que a `uri` de um buffer pede.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Endereco {
    /// Os bytes estão na própria `uri` (já decodificados do base64).
    Embutido(Vec<u8>),
    /// Caminho relativo, já decodificado (sem `%XX`), para pedir a `Recursos`.
    Caminho(String),
}

/// Interpreta a `uri` de um buffer. O erro é o motivo, em português, para
/// `ErroGltf::UriInvalida`.
pub(super) fn interpretar(uri: &str) -> Result<Endereco, String> {
    if uri.is_empty() {
        return Err("o endereço está vazio".to_string());
    }
    match esquema(uri) {
        Some(esquema) if esquema.eq_ignore_ascii_case("data") => {
            decodificar_data(&uri[esquema.len() + 1..]).map(Endereco::Embutido)
        }
        Some(esquema) if esquema.len() == 1 => Err(format!(
            "o caminho com letra de unidade (\"{esquema}:\") não é aceito; use um caminho \
             relativo à pasta do modelo"
        )),
        Some(esquema) => Err(format!(
            "o esquema \"{esquema}:\" não é aceito; só são aceitos caminhos relativos à pasta \
             do modelo e dados embutidos (data:)"
        )),
        None => decodificar_percentual(uri).map(Endereco::Caminho),
    }
}

/// O esquema da `uri` (o que vem antes do primeiro `:`), se parece com um: começa com
/// letra e só tem letras, números, `+`, `-` e `.`.
fn esquema(uri: &str) -> Option<&str> {
    let fim = uri.find(':')?;
    let candidato = &uri[..fim];
    let mut caracteres = candidato.chars();
    let valido = caracteres.next().is_some_and(|c| c.is_ascii_alphabetic())
        && caracteres.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valido.then_some(candidato)
}

/// Decodifica `%XX`. Depois de decodificar, tem de ser UTF-8 válido e sem NUL.
fn decodificar_percentual(texto: &str) -> Result<String, String> {
    let bytes = texto.as_bytes();
    let mut saida = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let par = bytes
                .get(i + 1..i + 3)
                .ok_or_else(|| "há um \"%\" sem os dois dígitos hexadecimais depois".to_string())?;
            let alto = digito_hex(par[0]);
            let baixo = digito_hex(par[1]);
            match (alto, baixo) {
                (Some(a), Some(b)) => saida.push(a * 16 + b),
                _ => {
                    return Err("há um \"%\" que não é seguido de dois dígitos hexadecimais".into());
                }
            }
            i += 3;
        } else {
            saida.push(bytes[i]);
            i += 1;
        }
    }
    let texto = String::from_utf8(saida).map_err(|_| {
        "o caminho, depois de decodificar os \"%XX\", não é UTF-8 válido".to_string()
    })?;
    if texto.contains('\0') {
        return Err("o caminho contém o caractere nulo".to_string());
    }
    Ok(texto)
}

fn digito_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// `resto` é o que vem depois de `data:`: `[tipo][;parametros],dados`. Só base64.
fn decodificar_data(resto: &str) -> Result<Vec<u8>, String> {
    let (cabecalho, dados) = resto
        .split_once(',')
        .ok_or_else(|| "o endereço data: não tem a vírgula antes dos dados".to_string())?;
    let eh_base64 = cabecalho
        .rsplit_once(';')
        .is_some_and(|(_, ultimo)| ultimo.eq_ignore_ascii_case("base64"));
    if !eh_base64 {
        return Err("o endereço data: só é aceito com \";base64,\"".to_string());
    }
    base64(dados.as_bytes())
}

fn valor_base64(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some(u32::from(byte - b'A')),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodificador base64 (alfabeto padrão), com ou sem preenchimento `=`. Recusa qualquer
/// outro caractere (inclusive espaços e quebras de linha).
fn base64(texto: &[u8]) -> Result<Vec<u8>, String> {
    let sem_preenchimento = match texto.iter().position(|b| *b == b'=') {
        None => texto,
        Some(inicio) => {
            let preenchimento = &texto[inicio..];
            if preenchimento.len() > 2 || preenchimento.iter().any(|b| *b != b'=') {
                return Err("o base64 tem \"=\" fora do lugar".to_string());
            }
            if !texto.len().is_multiple_of(4) {
                return Err("o base64 com \"=\" tem tamanho que não é múltiplo de 4".to_string());
            }
            &texto[..inicio]
        }
    };
    if sem_preenchimento.len() % 4 == 1 {
        return Err("o base64 tem um número de caracteres impossível".to_string());
    }
    // A saída nunca passa de 3/4 da entrada.
    let mut saida = Vec::with_capacity(sem_preenchimento.len() / 4 * 3 + 2);
    for grupo in sem_preenchimento.chunks(4) {
        let mut acumulado = 0u32;
        for byte in grupo {
            let valor = valor_base64(*byte)
                .ok_or_else(|| "o base64 tem um caractere inválido".to_string())?;
            acumulado = (acumulado << 6) | valor;
        }
        // Completa o grupo com zeros e guarda só os bytes inteiros.
        acumulado <<= 6 * (4 - grupo.len());
        let bytes = acumulado.to_be_bytes();
        saida.extend_from_slice(&bytes[1..grupo.len()]);
    }
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn base64_basico() {
        assert_eq!(base64(b"").unwrap(), b"");
        assert_eq!(base64(b"TQ==").unwrap(), b"M");
        assert_eq!(base64(b"TQ").unwrap(), b"M");
        assert_eq!(base64(b"TWE=").unwrap(), b"Ma");
        assert_eq!(base64(b"TWE").unwrap(), b"Ma");
        assert_eq!(base64(b"TWFu").unwrap(), b"Man");
        assert_eq!(base64(b"+/+/").unwrap(), [0xFB, 0xFF, 0xBF]);
    }

    #[test]
    fn base64_invalido() {
        for texto in [
            &b"T"[..],
            b"TWFuT",
            b"TW==TQ==",
            b"T===",
            b"TQ=",
            b"TQ= =",
            b"TW Fu",
            b"TW-u",
            b"TW_u",
            b"TWF\n",
            b"=",
            b"==",
            &[b'T', 0xFF, b'A', b'A'],
        ] {
            assert!(base64(texto).is_err(), "{texto:?}");
        }
    }

    #[test]
    fn percentual() {
        assert_eq!(decodificar_percentual("a%20b").unwrap(), "a b");
        assert_eq!(decodificar_percentual("%c3%A7").unwrap(), "ç");
        assert_eq!(decodificar_percentual("çã").unwrap(), "çã");
        for ruim in ["%", "%1", "%zz", "%FF", "%C3", "a%00"] {
            assert!(decodificar_percentual(ruim).is_err(), "{ruim}");
        }
    }

    #[test]
    fn esquemas() {
        assert_eq!(esquema("http://a"), Some("http"));
        assert_eq!(esquema("data:x"), Some("data"));
        assert_eq!(esquema("C:/a"), Some("C"));
        assert_eq!(esquema("a/b:c"), None);
        assert_eq!(esquema("1a:c"), None);
        assert_eq!(esquema(":c"), None);
        assert_eq!(esquema("a.bin"), None);
    }

    #[test]
    fn interpretar_enderecos() {
        assert_eq!(
            interpretar("dados/a%20b.bin"),
            Ok(Endereco::Caminho("dados/a b.bin".to_string()))
        );
        assert_eq!(
            interpretar("DATA:application/octet-stream;BASE64,TWFu"),
            Ok(Endereco::Embutido(b"Man".to_vec()))
        );
        assert_eq!(
            interpretar("data:;base64,"),
            Ok(Endereco::Embutido(Vec::new()))
        );
        for ruim in [
            "",
            "http://a/b.bin",
            "https://a/b.bin",
            "file:///a.bin",
            "c:\\a.bin",
            "data:text/plain,abc",
            "data:text/plain;base64",
        ] {
            assert!(interpretar(ruim).is_err(), "{ruim}");
        }
    }
}
