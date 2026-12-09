//! Erros do leitor de IFC, em português e sem termos internos para o usuário.
//!
//! O texto de [`std::fmt::Display`] é o que vai para a tela. O detalhe técnico (mensagem da
//! biblioteca, texto do panic) fica em [`Erro::detalhe_tecnico`], para o log.

use std::fmt;
use std::io::ErrorKind;
use std::time::Duration;

/// Qual limite do [`Opcoes`](crate::Opcoes) foi ultrapassado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limite {
    /// Entidades (registros `#n=...`) do arquivo.
    Entidades,
    /// Níveis de referência encadeada (`#1` aponta para `#2`, que aponta para `#3`...).
    ProfundidadeReferencias,
    /// Triângulos de um único objeto (conferido depois de montar o objeto). O objeto sai da malha e
    /// vira falha dele no relatório, sem derrubar o arquivo.
    TriangulosPorObjeto,
    /// Memória de saída que a biblioteca pede para montar um único objeto (`output_bytes`, linear
    /// no número de triângulos). A recusa acontece no meio da montagem; o objeto vira falha dele.
    MemoriaPorObjeto,
    /// Trabalho de montagem de um objeto (bytes copiados e vivos, que crescem com o quadrado do
    /// número de itens mapeados). É um teto de tempo, não de memória: ver
    /// [`Opcoes::trabalho_maximo_por_objeto`](crate::Opcoes::trabalho_maximo_por_objeto).
    TrabalhoPorObjeto,
    /// Bytes das malhas do modelo inteiro (posições, normais e índices guardados). Para o arquivo.
    MemoriaDasMalhas,
    /// Tamanho do conteúdo descompactado (`.ifczip`), declarado ou real.
    TamanhoDescompactado,
}

impl Limite {
    /// Nome em português, para o relatório.
    pub fn nome(self) -> &'static str {
        match self {
            Self::Entidades => "entidades",
            Self::ProfundidadeReferencias => "profundidade de referências",
            Self::TriangulosPorObjeto => "triângulos por objeto",
            Self::MemoriaPorObjeto => "memória por objeto",
            Self::TrabalhoPorObjeto => "trabalho por objeto",
            Self::MemoriaDasMalhas => "memória das malhas",
            Self::TamanhoDescompactado => "tamanho descompactado",
        }
    }
}

/// Motivo de um modelo IFC não ter sido aberto.
#[derive(Debug, Clone, PartialEq)]
pub enum Erro {
    /// O arquivo não pôde ser lido do disco (não existe, sem permissão, em uso...).
    NaoAbriu {
        /// Categoria do erro do sistema.
        tipo: ErrorKind,
    },
    /// O caminho existe, mas não é um arquivo comum (pasta, FIFO, dispositivo...).
    NaoEArquivo,
    /// O tamanho do arquivo mudou entre a conferência e o fim da leitura.
    ArquivoMudou,
    /// Já há leituras ativas demais no processo: uma anterior, abandonada por tempo esgotado,
    /// ainda não terminou. Tente de novo em alguns segundos.
    Ocupado,
    /// O arquivo passa do limite de tamanho das [`Opcoes`](crate::Opcoes).
    ArquivoGrande {
        /// Tamanho do arquivo, em bytes.
        tamanho: u64,
        /// Limite, em bytes.
        limite: u64,
    },
    /// Nem STEP (`ISO-10303-21;`, com ou sem BOM), nem ZIP com um `.ifc` dentro.
    NaoEIfc,
    /// Formato reconhecido, mas que esta etapa não lê (IFC5/IFCX em JSON).
    FormatoNaoSuportado {
        /// Nome do formato, para o log.
        formato: &'static str,
    },
    /// O `.ifczip` está corrompido, truncado ou usa um método de compressão que não lemos.
    ZipInvalido {
        /// Texto técnico, só para log.
        detalhe: String,
    },
    /// O `.ifczip` descompacta mais do que a razão máxima permitida (zip bomba).
    ZipBomba {
        /// Razão observada (bytes descompactados por byte compactado).
        razao: u64,
        /// Razão máxima das [`Opcoes`](crate::Opcoes).
        limite: u64,
    },
    /// O `.ifczip` não tem nenhum arquivo `.ifc`.
    ZipSemIfc,
    /// O `.ifczip` tem mais de um arquivo `.ifc`.
    ZipVariosIfc {
        /// Quantos `.ifc` foram encontrados.
        quantidade: usize,
    },
    /// O modelo é IFC/STEP, mas faltam partes essenciais (seção de dados ou entidades).
    Corrompido {
        /// Texto técnico, só para log.
        detalhe: String,
    },
    /// Um dos limites do [`Opcoes`](crate::Opcoes) foi ultrapassado.
    LimiteExcedido {
        /// Qual limite.
        qual: Limite,
        /// Valor encontrado (ou o primeiro valor que passou do limite).
        valor: u64,
        /// Limite configurado.
        limite: u64,
    },
    /// Arquivo danificado, ou algo que a biblioteca não sabe ler (inclui panic capturado).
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
            Self::Danificado { detalhe }
            | Self::Corrompido { detalhe }
            | Self::ZipInvalido { detalhe } => Some(detalhe),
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

/// Pedido e limite em texto para a mensagem. Quando os dois saem iguais (com uma casa decimal), o
/// pedido vira `mais de <limite>`: ele é sempre maior que o limite, senão não haveria recusa.
pub(crate) fn pedido_e_limite(pedido: u64, limite: u64) -> (String, String) {
    let texto_limite = formatar_tamanho(limite);
    let texto_pedido = formatar_tamanho(pedido);
    if texto_pedido == texto_limite {
        (format!("mais de {texto_limite}"), texto_limite)
    } else {
        (texto_pedido, texto_limite)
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
                "Uma leitura anterior de IFC ainda está terminando; tente de novo em alguns segundos.",
            ),
            Self::ArquivoGrande { tamanho, limite } => write!(
                f,
                "O arquivo é grande demais: tem {} e o limite é {}.",
                formatar_tamanho(*tamanho),
                formatar_tamanho(*limite)
            ),
            Self::NaoEIfc => f.write_str(
                "O arquivo não é um modelo IFC: não está em STEP (.ifc) nem é um .ifczip com um .ifc dentro.",
            ),
            Self::FormatoNaoSuportado { formato } => write!(
                f,
                "O arquivo está no formato {formato} ainda não suportado. Por enquanto abrimos IFC em STEP (.ifc) e .ifczip."
            ),
            Self::ZipInvalido { .. } => {
                f.write_str("O .ifczip está corrompido ou truncado, ou usa uma compressão que não lemos.")
            }
            Self::ZipBomba { razao, limite } => write!(
                f,
                "O .ifczip parece uma zip bomba: descompacta {razao}:1 (o limite é {limite}:1)."
            ),
            Self::ZipSemIfc => f.write_str("O .ifczip não tem nenhum arquivo .ifc dentro."),
            Self::ZipVariosIfc { quantidade } => write!(
                f,
                "O .ifczip tem {quantidade} arquivos .ifc; deixe só um dentro dele."
            ),
            Self::Corrompido { .. } => f.write_str(
                "O modelo IFC está incompleto ou danificado: falta a parte de dados ou não há nenhum objeto.",
            ),
            Self::LimiteExcedido {
                qual,
                valor,
                limite,
            } => match qual {
                Limite::Entidades => write!(
                    f,
                    "O modelo tem {valor} entidades e o limite é {limite}. Exporte o modelo só com o que precisa."
                ),
                Limite::ProfundidadeReferencias => write!(
                    f,
                    "O modelo tem referências encadeadas com {valor} níveis e o limite é {limite}."
                ),
                Limite::TriangulosPorObjeto => write!(
                    f,
                    "Um dos objetos tem {valor} triângulos e o limite por objeto é {limite}."
                ),
                Limite::MemoriaPorObjeto => {
                    let (pedido, teto) = pedido_e_limite(*valor, *limite);
                    write!(
                        f,
                        "Um dos objetos da geometria pede {pedido} de memória para ser montado, e o limite por objeto é {teto}."
                    )
                }
                Limite::TrabalhoPorObjeto => {
                    let (pedido, teto) = pedido_e_limite(*valor, *limite);
                    write!(
                        f,
                        "Um dos objetos da geometria exige {pedido} de cópias para ser montado, e o orçamento de trabalho por objeto é {teto}."
                    )
                }
                Limite::MemoriaDasMalhas => {
                    let (pedido, teto) = pedido_e_limite(*valor, *limite);
                    write!(
                        f,
                        "As malhas do modelo passam de {teto} de memória (chegaram a {pedido})."
                    )
                }
                Limite::TamanhoDescompactado => write!(
                    f,
                    "O conteúdo descompactado tem {} e o limite é {}.",
                    formatar_tamanho(*valor),
                    formatar_tamanho(*limite)
                ),
            },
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
                    "A leitura passou de {tempo} e foi interrompida. O modelo pode ser pesado demais ou estar danificado."
                )
            }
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
    fn mensagens_nao_vazam_termos_internos() {
        let erros = [
            Erro::NaoEIfc,
            Erro::NaoEArquivo,
            Erro::ArquivoMudou,
            Erro::Ocupado,
            Erro::ZipSemIfc,
            Erro::ZipVariosIfc { quantidade: 2 },
            Erro::ZipBomba {
                razao: 5000,
                limite: 1000,
            },
            Erro::FormatoNaoSuportado {
                formato: "IFC5 (JSON)",
            },
            Erro::danificado("panic em ifc_lite_core"),
            Erro::TempoEsgotado {
                limite: Duration::from_secs(120),
            },
            Erro::LimiteExcedido {
                qual: Limite::Entidades,
                valor: 3,
                limite: 2,
            },
        ];
        for erro in erros {
            let texto = erro.to_string();
            for proibido in ["ifc-lite", "ifc_lite", "panic", "Erro::"] {
                assert!(!texto.contains(proibido), "{texto}");
            }
        }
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
    }
}
