//! Descompactação do `.ifczip` com limites nossos. Tudo em memória: nada é gravado em disco.
//!
//! Regras (ver `docs/leitor-ifc-etapa0.md`):
//! - só a última parte do nome de cada entrada importa: `pasta/x.ifc`, `..\..\x.ifc` e
//!   `/abs/x.ifc` viram `x.ifc`, e pastas são ignoradas;
//! - exatamente um `.ifc` (com outras entradas dentro, desde que haja só um);
//! - o tamanho **declarado** é conferido antes de descompactar, e o **real** a cada bloco de
//!   64 KiB (o cabeçalho pode mentir);
//! - a razão descompactado/compactado não passa de `Opcoes::razao_compressao_maxima`. O
//!   denominador é o tamanho **real** do `.ifczip` em bytes (não o tamanho compactado declarado
//!   pela entrada, que o cabeçalho pode mentir), conferida a cada bloco;
//! - entradas de metadados do macOS (`__MACOSX/...` e `._x.ifc`) não contam como `.ifc`;
//! - o tempo máximo e o cancelamento são conferidos a cada bloco.

use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::Controle;
use crate::erro::{Erro, Limite};
use crate::opcoes::Opcoes;

/// Entradas de um zip além disto são recusadas (protege a lista de entradas).
const ENTRADAS_MAXIMAS: usize = 4096;
/// Tamanho do bloco de leitura.
const BLOCO: usize = 64 * 1024;

/// Resultado da descompactação.
pub(crate) struct Descompactado {
    /// O conteúdo do `.ifc`.
    pub texto: Vec<u8>,
    /// Quantas entradas o zip tem.
    pub entradas: usize,
}

/// Parte final do nome de uma entrada, sem pastas (`/` ou `\`).
pub(crate) fn nome_final(nome: &str) -> &str {
    nome.rsplit(['/', '\\']).next().unwrap_or("")
}

/// Entrada de metadado do macOS (`__MACOSX/...`, ou o `._arquivo` que o Finder grava ao lado do
/// arquivo): não é o modelo, mesmo com a extensão `.ifc`.
pub(crate) fn e_metadado_macos(nome: &str) -> bool {
    nome.split(['/', '\\']).any(|parte| parte == "__MACOSX") || nome_final(nome).starts_with("._")
}

/// Descompacta o único `.ifc` do zip. O tempo e o cancelamento são os da leitura inteira.
pub(crate) fn descompactar(
    bytes: &[u8],
    opcoes: &Opcoes,
    controle: &Controle<'_>,
) -> Result<Descompactado, Erro> {
    let invalido = |e: zip::result::ZipError| Erro::ZipInvalido {
        detalhe: format!("zip: {e}"),
    };
    let mut arquivo = ZipArchive::new(Cursor::new(bytes)).map_err(invalido)?;
    let entradas = arquivo.len();
    if entradas > ENTRADAS_MAXIMAS {
        return Err(Erro::ZipInvalido {
            detalhe: format!("zip com {entradas} entradas"),
        });
    }
    let mut candidatas = Vec::new();
    for i in 0..entradas {
        let entrada = arquivo.by_index_raw(i).map_err(invalido)?;
        if entrada.is_dir() {
            continue;
        }
        let nome_bruto = entrada.name().map_err(invalido)?;
        if e_metadado_macos(&nome_bruto) {
            continue;
        }
        let nome = nome_final(&nome_bruto);
        if nome.to_ascii_lowercase().ends_with(".ifc") {
            candidatas.push(i);
        }
    }
    match candidatas.len() {
        0 => return Err(Erro::ZipSemIfc),
        1 => {}
        n => return Err(Erro::ZipVariosIfc { quantidade: n }),
    }
    let indice = candidatas[0];
    let mut entrada = arquivo.by_index(indice).map_err(invalido)?;
    let declarado = entrada.size();
    // Denominador da razão: o que o arquivo ocupa de fato (ver a documentação do módulo).
    let compactado = (bytes.len() as u64).max(1);
    let limite = opcoes.tamanho_maximo_descompactado;
    if declarado > limite {
        return Err(Erro::LimiteExcedido {
            qual: Limite::TamanhoDescompactado,
            valor: declarado,
            limite,
        });
    }
    let razao_maxima = opcoes.razao_compressao_maxima;
    if declarado / compactado > razao_maxima {
        return Err(Erro::ZipBomba {
            razao: declarado / compactado,
            limite: razao_maxima,
        });
    }
    let texto = ler_com_limites(&mut entrada, limite, compactado, razao_maxima, controle)?;
    Ok(Descompactado { texto, entradas })
}

/// Lê o conteúdo de `leitor` até o fim, por blocos, conferindo a cada bloco o tamanho real (contra
/// `limite`) e a razão (contra `razao_maxima`, com `compactado` como denominador) e o controle
/// (tempo e cancelamento). O zip já recusa uma entrada que produz mais que o declarado; este laço
/// é a conta própria, que não depende do cabeçalho.
fn ler_com_limites(
    leitor: &mut impl Read,
    limite: u64,
    compactado: u64,
    razao_maxima: u64,
    controle: &Controle<'_>,
) -> Result<Vec<u8>, Erro> {
    let mut texto: Vec<u8> = Vec::new();
    let mut bloco = vec![0u8; BLOCO];
    loop {
        controle.conferir()?;
        let lidos = leitor.read(&mut bloco).map_err(|e| Erro::ZipInvalido {
            detalhe: format!("leitura da entrada: {e}"),
        })?;
        if lidos == 0 {
            break;
        }
        if texto.len() as u64 + lidos as u64 > limite {
            return Err(Erro::LimiteExcedido {
                qual: Limite::TamanhoDescompactado,
                valor: texto.len() as u64 + lidos as u64,
                limite,
            });
        }
        texto.extend_from_slice(&bloco[..lidos]);
        let razao = texto.len() as u64 / compactado;
        if razao > razao_maxima {
            return Err(Erro::ZipBomba {
                razao,
                limite: razao_maxima,
            });
        }
    }
    Ok(texto)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::Duration;

    #[test]
    fn laco_de_bloco_recusa_conteudo_real_acima_do_limite() {
        // O zip não chega aqui com um conteúdo que passa do declarado: este teste usa um leitor
        // direto, para o controle próprio ser exercitado de verdade.
        let cancelamento = crate::Cancelamento::default();
        let controle = Controle {
            cancelamento: &cancelamento,
            prazo: None,
            limite: Duration::from_secs(1),
        };
        let mut leitor = std::io::repeat(b'a').take(1000);
        let erro = ler_com_limites(&mut leitor, 500, 1000, 1000, &controle).unwrap_err();
        assert!(
            matches!(
                erro,
                Erro::LimiteExcedido {
                    qual: Limite::TamanhoDescompactado,
                    limite: 500,
                    ..
                }
            ),
            "{erro:?}"
        );
    }

    #[test]
    fn laco_de_bloco_recusa_razao_real_acima_da_maxima() {
        let cancelamento = crate::Cancelamento::default();
        let controle = Controle {
            cancelamento: &cancelamento,
            prazo: None,
            limite: Duration::from_secs(1),
        };
        // 10 MB de zeros contra 1 KB compactado: 10.000:1, acima de 1000:1.
        let mut leitor = std::io::repeat(0).take(10 * 1024 * 1024);
        let erro = ler_com_limites(&mut leitor, u64::MAX, 1024, 1000, &controle).unwrap_err();
        assert!(
            matches!(erro, Erro::ZipBomba { limite: 1000, .. }),
            "{erro:?}"
        );
    }

    #[test]
    fn metadados_do_macos_nao_contam() {
        assert!(e_metadado_macos("__MACOSX/pasta/._modelo.ifc"));
        assert!(e_metadado_macos("pasta/._modelo.ifc"));
        assert!(e_metadado_macos("._modelo.ifc"));
        assert!(!e_metadado_macos("pasta/modelo.ifc"));
    }

    #[test]
    fn nome_final_ignora_pastas_nos_dois_sentidos() {
        assert_eq!(nome_final("a/b/x.ifc"), "x.ifc");
        assert_eq!(nome_final("..\\..\\x.ifc"), "x.ifc");
        assert_eq!(nome_final("/abs/x.ifc"), "x.ifc");
        assert_eq!(nome_final("x.ifc"), "x.ifc");
    }
}
