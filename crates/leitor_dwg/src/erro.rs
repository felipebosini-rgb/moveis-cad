//! Erros do leitor, em português e sem termos internos para o usuário.
//!
//! O texto de [`std::fmt::Display`] é o que vai para a tela. O detalhe técnico (mensagem da
//! `acadrust`, texto do panic) fica à parte, em [`Erro::detalhe_tecnico`], para o log.

use std::fmt;
use std::io::ErrorKind;
use std::time::Duration;

/// Motivo de um desenho não ter sido aberto.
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
    /// Os primeiros bytes não são os de um DWG (inclui o arquivo vazio).
    NaoEDwg,
    /// DWG de uma versão que a biblioteca não conhece (em geral, mais nova).
    VersaoNaoSuportada {
        /// Código do cabeçalho, como `AC1036`.
        codigo: String,
        /// `true` quando o código é de uma versão mais nova que a mais nova conhecida.
        mais_nova: bool,
    },
    /// O arquivo passa do limite de tamanho das [`Opcoes`](crate::Opcoes).
    ArquivoGrande {
        /// Tamanho do arquivo, em bytes.
        tamanho: u64,
        /// Limite, em bytes.
        limite: u64,
    },
    /// O conteúdo descomprimido passa do limite (arquivo pequeno que "incha" na leitura).
    ConteudoGrande {
        /// Limite do total descomprimido, em bytes.
        limite: u64,
    },
    /// O desenho é protegido por senha e nenhuma foi informada.
    SenhaNecessaria,
    /// A senha informada não abre o desenho.
    SenhaIncorreta,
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
    /// O desenho tem mais entidades que o limite das [`Opcoes`](crate::Opcoes).
    EntidadesDemais {
        /// Quantidade encontrada.
        quantidade: usize,
        /// Limite configurado.
        limite: usize,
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
                "Uma leitura anterior de .dwg ainda está terminando; tente de novo em alguns segundos.",
            ),
            Self::NaoEDwg => f.write_str("O arquivo não é um desenho .dwg válido."),
            Self::VersaoNaoSuportada { codigo, mais_nova } => {
                if *mais_nova {
                    write!(
                        f,
                        "Este desenho foi salvo numa versão do DWG mais nova do que a que este programa abre (código {codigo}). \
                         No programa de CAD onde ele foi feito, salve como DWG 2018 ou como DXF e abra de novo."
                    )
                } else {
                    write!(
                        f,
                        "Este desenho está numa versão do DWG que este programa não abre (código {codigo}). \
                         No programa de CAD onde ele foi feito, salve como DWG 2018 ou como DXF e abra de novo."
                    )
                }
            }
            Self::ArquivoGrande { tamanho, limite } => write!(
                f,
                "O arquivo é grande demais: tem {} e o limite é {}.",
                formatar_tamanho(*tamanho),
                formatar_tamanho(*limite)
            ),
            Self::ConteudoGrande { limite } => write!(
                f,
                "O desenho, depois de aberto, ocuparia mais que o limite de {}. \
                 No programa de CAD, limpe o desenho (comando PURGE) e salve de novo.",
                formatar_tamanho(*limite)
            ),
            Self::SenhaNecessaria => {
                f.write_str("Este desenho é protegido por senha. Informe a senha para abrir.")
            }
            Self::SenhaIncorreta => f.write_str("A senha informada não abre este desenho."),
            Self::Danificado { .. } => f.write_str(
                "O arquivo está danificado ou tem algo que este programa não sabe abrir.",
            ),
            Self::TempoEsgotado { limite } => {
                let tempo = if limite.as_secs() >= 1 {
                    format!("{} segundos", limite.as_secs())
                } else {
                    format!("{} ms", limite.as_millis())
                };
                write!(
                    f,
                    "A leitura passou de {tempo} e foi interrompida. O arquivo pode ser pesado demais ou estar danificado."
                )
            }
            Self::EntidadesDemais { quantidade, limite } => write!(
                f,
                "O desenho tem {quantidade} objetos e o limite é {limite}. \
                 No programa de CAD, use o comando PURGE (limpar) e salve de novo, ou divida o desenho."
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
        assert!(
            curto.contains("100 ms") && !curto.contains("0 segundos"),
            "{curto}"
        );
        let longo = Erro::TempoEsgotado {
            limite: Duration::from_secs(30),
        }
        .to_string();
        assert!(longo.contains("30 segundos"), "{longo}");
    }

    #[test]
    fn mensagens_nao_vazam_termos_internos() {
        let erros = [
            Erro::NaoEDwg,
            Erro::NaoEArquivo,
            Erro::ArquivoMudou,
            Erro::Ocupado,
            Erro::danificado("panic em DwgReader::read"),
            Erro::TempoEsgotado {
                limite: Duration::from_secs(30),
            },
            Erro::ArquivoGrande {
                tamanho: 600 << 20,
                limite: 500 << 20,
            },
        ];
        for erro in erros {
            let texto = erro.to_string();
            for proibido in ["acadrust", "panic", "DwgReader", "DxfError", "handle"] {
                assert!(!texto.contains(proibido), "{texto}");
            }
        }
    }
}
