//! Assinatura e versão do DWG, conferidas nos primeiros bytes antes de chamar a `acadrust`.

use crate::erro::Erro;

/// Versões de DWG que o leitor aceita: (código do cabeçalho, nome pelo qual o usuário conhece).
///
/// A `acadrust` lê também o AC1006 (R10); ficou de fora de propósito: nenhum arquivo real
/// desse tempo é esperado, e o erro "versão não suportada" é mais claro que um resultado incerto.
pub const VERSOES_CONHECIDAS: &[(&str, &str)] = &[
    ("AC1009", "R11/R12"),
    ("AC1012", "R13"),
    ("AC1014", "R14"),
    ("AC1015", "2000"),
    ("AC1018", "2004"),
    ("AC1021", "2007"),
    ("AC1024", "2010"),
    ("AC1027", "2013"),
    ("AC1032", "2018"),
];

/// Nome da versão (`"2018"`) para um código conhecido (`"AC1032"`).
pub fn nome_da_versao(codigo: &str) -> Option<&'static str> {
    VERSOES_CONHECIDAS
        .iter()
        .find(|(c, _)| *c == codigo)
        .map(|(_, nome)| *nome)
}

/// Confere os 6 primeiros bytes e devolve o código da versão (`"AC1032"`).
///
/// - Menos de 6 bytes, ou sem o `AC` inicial: [`Erro::NaoEDwg`].
/// - `AC` seguido de 4 dígitos fora da lista conhecida: [`Erro::VersaoNaoSuportada`], com
///   `mais_nova` quando o número passa do último conhecido (assim um AC1036 futuro pede
///   "salve como DWG 2018 ou DXF").
/// - `AC` seguido de outra coisa (as versões antigas, como `AC1.50` e `AC2.10`):
///   [`Erro::VersaoNaoSuportada`] com `mais_nova = false`.
pub fn conferir_assinatura(bytes: &[u8]) -> Result<&'static str, Erro> {
    let Some(cabecalho) = bytes.get(..6) else {
        return Err(Erro::NaoEDwg);
    };
    if &cabecalho[..2] != b"AC" {
        return Err(Erro::NaoEDwg);
    }
    let codigo: String = cabecalho.iter().map(|&b| char::from(b)).collect();
    if let Some((conhecido, _)) = VERSOES_CONHECIDAS.iter().find(|(c, _)| *c == codigo) {
        return Ok(conhecido);
    }
    let digitos = &cabecalho[2..];
    if digitos.iter().all(u8::is_ascii_digit) {
        let numero: u32 = codigo[2..].parse().unwrap_or(0);
        let ultimo: u32 = VERSOES_CONHECIDAS
            .last()
            .and_then(|(c, _)| c[2..].parse().ok())
            .unwrap_or(0);
        return Err(Erro::VersaoNaoSuportada {
            codigo,
            mais_nova: numero > ultimo,
        });
    }
    // `AC` + texto qualquer: só vale como "versão antiga" quando o resto parece um número de
    // versão (`AC1.50`, `AC2.21`); senão é um arquivo de outro tipo que por acaso começa por AC.
    if digitos.iter().all(|b| b.is_ascii_digit() || *b == b'.') && digitos[0].is_ascii_digit() {
        return Err(Erro::VersaoNaoSuportada {
            codigo,
            mais_nova: false,
        });
    }
    Err(Erro::NaoEDwg)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn conhecidas_passam() {
        for (codigo, nome) in VERSOES_CONHECIDAS {
            let mut bytes = codigo.as_bytes().to_vec();
            bytes.extend_from_slice(&[0; 10]);
            assert_eq!(conferir_assinatura(&bytes), Ok(*codigo));
            assert_eq!(nome_da_versao(codigo), Some(*nome));
        }
    }

    #[test]
    fn mais_nova_e_desconhecida() {
        assert_eq!(
            conferir_assinatura(b"AC1040\0\0"),
            Err(Erro::VersaoNaoSuportada {
                codigo: "AC1040".into(),
                mais_nova: true
            })
        );
        assert_eq!(
            conferir_assinatura(b"AC1006\0\0"),
            Err(Erro::VersaoNaoSuportada {
                codigo: "AC1006".into(),
                mais_nova: false
            })
        );
        assert_eq!(
            conferir_assinatura(b"AC2.10\0\0"),
            Err(Erro::VersaoNaoSuportada {
                codigo: "AC2.10".into(),
                mais_nova: false
            })
        );
    }

    #[test]
    fn outros_arquivos_nao_sao_dwg() {
        assert_eq!(conferir_assinatura(b""), Err(Erro::NaoEDwg));
        assert_eq!(conferir_assinatura(b"AC10"), Err(Erro::NaoEDwg));
        assert_eq!(conferir_assinatura(b"  0\nSECTION"), Err(Erro::NaoEDwg));
        assert_eq!(conferir_assinatura(b"ACABCD..."), Err(Erro::NaoEDwg));
        assert_eq!(conferir_assinatura(b"PK\x03\x04abcdef"), Err(Erro::NaoEDwg));
    }
}
