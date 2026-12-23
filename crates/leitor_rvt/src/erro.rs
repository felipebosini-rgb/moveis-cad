//! Erros do leitor, em português e sem termos internos para o usuário.
//!
//! O texto de [`std::fmt::Display`] é o que vai para a tela. Nenhum texto dele traz caminho ou
//! nome de arquivo (a mensagem da biblioteca pode trazer). O detalhe técnico (mensagem da `rvt`,
//! texto do panic) fica à parte, em [`Erro::detalhe_tecnico`], para o log.

use std::fmt;
use std::io::ErrorKind;
use std::time::Duration;

/// Motivo de um projeto de Revit não ter sido lido.
#[derive(Debug, Clone, PartialEq)]
pub enum Erro {
    /// O arquivo não pôde ser lido do disco (não existe, sem permissão, em uso...).
    NaoAbriu {
        /// Categoria do erro do sistema.
        tipo: ErrorKind,
    },
    /// O caminho existe, mas não é um arquivo comum (pasta, FIFO, dispositivo...).
    NaoEArquivo,
    /// O tamanho do arquivo mudou entre a conferência e o fim da leitura (por exemplo, o
    /// programa de CAD ainda estava salvando).
    ArquivoMudou,
    /// Já há leituras ativas demais no processo: uma anterior, abandonada por tempo esgotado,
    /// ainda não terminou. Tente de novo em alguns segundos.
    Ocupado,
    /// O arquivo não é um projeto do Revit (inclui o arquivo vazio e outros arquivos de
    /// documento que usam o mesmo formato de contêiner).
    NaoERevit,
    /// O projeto é do Revit, mas a versão não foi identificada no arquivo.
    VersaoDesconhecida,
    /// O projeto é de uma versão do Revit que este leitor ainda não lê (antes de 2008, ou mais
    /// nova que a matriz da biblioteca).
    VersaoNaoLida {
        /// Ano da versão do Revit gravado no arquivo.
        ano: u32,
    },
    /// O arquivo passa do limite de tamanho das [`Opcoes`](crate::Opcoes).
    ArquivoGrande {
        /// Tamanho do arquivo, em bytes.
        tamanho: u64,
        /// Limite, em bytes.
        limite: u64,
    },
    /// Uma parte do projeto ou o IFC gerado passa do limite. Nunca se entrega um modelo pela
    /// metade: ou sai inteiro, ou sai este erro.
    ConteudoGrande {
        /// Limite violado, em bytes.
        limite: u64,
    },
    /// Arquivo danificado ou com algo que a biblioteca não sabe ler (inclui panic capturado).
    Danificado {
        /// Texto técnico, só para log.
        detalhe: String,
    },
    /// A leitura passou do tempo máximo e foi interrompida.
    TempoEsgotado {
        /// Tempo máximo configurado.
        limite: Duration,
    },
}

impl Erro {
    /// Texto técnico para o log (mensagem da biblioteca, texto do panic). `None` quando o erro
    /// é do próprio leitor e a mensagem para o usuário já diz tudo.
    pub fn detalhe_tecnico(&self) -> Option<&str> {
        match self {
            Self::Danificado { detalhe } => Some(detalhe),
            _ => None,
        }
    }

    /// Atalho para um erro de arquivo danificado com detalhe técnico.
    pub(crate) fn danificado(detalhe: impl Into<String>) -> Self {
        Self::Danificado {
            detalhe: detalhe.into(),
        }
    }
}

/// Formata bytes como `123,4 MB` (base 1024, uma casa decimal, vírgula).
pub(crate) fn formatar_tamanho(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * MB;
    let valor = bytes as f64;
    let texto = if valor >= GB {
        format!("{:.1} GB", valor / GB)
    } else {
        format!("{:.1} MB", valor / MB)
    };
    texto.replace('.', ",")
}

/// Formata um tempo: milissegundos abaixo de um segundo, segundos acima.
fn formatar_tempo(tempo: Duration) -> String {
    if tempo < Duration::from_secs(1) {
        format!("{} ms", tempo.as_millis())
    } else {
        format!("{} segundos", tempo.as_secs())
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NaoAbriu { tipo } => {
                let motivo = match tipo {
                    ErrorKind::NotFound => "o arquivo não foi encontrado",
                    ErrorKind::PermissionDenied => "sem permissão para ler o arquivo",
                    _ => "o sistema não deixou ler o arquivo",
                };
                write!(f, "Não foi possível abrir o arquivo: {motivo}.")
            }
            Self::NaoEArquivo => {
                f.write_str("Não foi possível abrir: o caminho indicado não é um arquivo.")
            }
            Self::ArquivoMudou => f.write_str(
                "O arquivo mudou enquanto era lido (talvez ainda estivesse sendo salvo). Tente de novo.",
            ),
            Self::Ocupado => f.write_str(
                "Uma leitura anterior de projeto do Revit ainda está terminando; tente de novo em alguns segundos.",
            ),
            Self::NaoERevit => f.write_str("O arquivo não é um projeto do Revit."),
            Self::VersaoDesconhecida => f.write_str(
                "Não foi possível identificar a versão do Revit em que este projeto foi salvo.",
            ),
            Self::VersaoNaoLida { ano } => write!(
                f,
                "Este projeto foi salvo no Revit de {ano}, versão que este programa ainda não lê. \
                 No Revit, exporte o projeto como IFC e importe o IFC."
            ),
            Self::ArquivoGrande { tamanho, limite } => write!(
                f,
                "O arquivo é grande demais: tem {} e o limite é {}.",
                formatar_tamanho(*tamanho),
                formatar_tamanho(*limite)
            ),
            Self::ConteudoGrande { limite } => write!(
                f,
                "O projeto é grande demais para ser lido por inteiro (limite de {}). \
                 No Revit, exporte o projeto como IFC e importe o IFC.",
                formatar_tamanho(*limite)
            ),
            Self::Danificado { .. } => f.write_str(
                "Não foi possível ler este projeto do Revit: o arquivo pode estar danificado ou usar algo que este programa não lê. \
                 No Revit, exporte o projeto como IFC e importe o IFC.",
            ),
            Self::TempoEsgotado { limite } => write!(
                f,
                "A leitura do projeto passou do tempo máximo ({}) e foi interrompida.",
                formatar_tempo(*limite)
            ),
        }
    }
}

impl std::error::Error for Erro {}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tamanho_usa_virgula_e_unidade() {
        assert_eq!(formatar_tamanho(500 * 1024 * 1024), "500,0 MB");
        assert_eq!(formatar_tamanho(2 * 1024 * 1024 * 1024), "2,0 GB");
    }

    #[test]
    fn tempo_esgotado_abaixo_de_um_segundo_mostra_milissegundos() {
        let curto = Erro::TempoEsgotado {
            limite: Duration::from_millis(100),
        }
        .to_string();
        assert!(curto.contains("100 ms"), "{curto}");
        let longo = Erro::TempoEsgotado {
            limite: Duration::from_secs(180),
        }
        .to_string();
        assert!(longo.contains("180 segundos"), "{longo}");
    }

    #[test]
    fn mensagens_nao_vazam_termos_internos() {
        let erros = [
            Erro::NaoERevit,
            Erro::NaoEArquivo,
            Erro::ArquivoMudou,
            Erro::Ocupado,
            Erro::VersaoDesconhecida,
            Erro::VersaoNaoLida { ano: 2007 },
            Erro::ConteudoGrande { limite: 256 << 20 },
            Erro::danificado("panic em RevitFile::open"),
            Erro::TempoEsgotado {
                limite: Duration::from_secs(180),
            },
            Erro::ArquivoGrande {
                tamanho: 600 << 20,
                limite: 500 << 20,
            },
        ];
        for erro in erros {
            let texto = erro.to_string();
            for proibido in [
                "rvt",
                "panic",
                "CFB",
                "OLE",
                "RevitFile",
                "handle",
                ".rvt",
                "/",
                "\\",
            ] {
                assert!(!texto.contains(proibido), "{texto}");
            }
        }
    }

    #[test]
    fn detalhe_so_no_danificado() {
        assert_eq!(Erro::danificado("x").detalhe_tecnico(), Some("x"));
        assert_eq!(Erro::NaoERevit.detalhe_tecnico(), None);
    }
}
