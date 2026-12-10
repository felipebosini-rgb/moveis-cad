//! Erros do leitor, em português e sem termos internos para o usuário.
//!
//! O texto de [`std::fmt::Display`] é o que vai para a tela. O detalhe técnico (mensagem da
//! OpenSKP, texto do panic, erro do GLB, erro do importador) fica à parte, em
//! [`Erro::detalhe_tecnico`], para o log.

use std::fmt;
use std::io::ErrorKind;
use std::time::Duration;

use importador::ErroImportacao;

/// Motivo de um arquivo .skp não ter sido lido.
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
    /// Já há leituras ativas demais no processo: uma anterior, abandonada por tempo esgotado ou
    /// cancelamento, ainda não terminou. Tente de novo em alguns segundos.
    Ocupado,
    /// O arquivo passa do limite de tamanho das [`Opcoes`](crate::Opcoes).
    ArquivoGrande {
        /// Tamanho do arquivo, em bytes.
        tamanho: u64,
        /// Limite, em bytes.
        limite: u64,
    },
    /// Bytes que não são um modelo .skp lido por este programa: vazio, lixo, ou uma versão
    /// que a OpenSKP não abre.
    ArquivoInvalido {
        /// Texto técnico, só para log.
        detalhe: String,
    },
    /// A OpenSKP recusou o modelo por ser grande ou aninhado demais, ou por ter um bloco
    /// compactado que se expande de forma anormal. O arquivo é válido, mas passa dos limites
    /// de segurança da biblioteca.
    EstruturaRecusada {
        /// Texto técnico, só para log.
        detalhe: String,
    },
    /// A leitura passou do tempo máximo e foi interrompida.
    TempoEsgotado {
        /// Tempo máximo configurado.
        limite: Duration,
    },
    /// Quem chamou pediu o cancelamento.
    Cancelado,
    /// O modelo passa de um dos limites de saída, conferido depois da leitura. `quantidade` é a
    /// contagem exata (ou, para [`Grandeza::BytesDescomprimidos`], o total declarado pelo arquivo,
    /// conferido antes de descomprimir).
    LimiteExcedido {
        /// O que passou do limite.
        grandeza: Grandeza,
        /// Quantidade encontrada.
        quantidade: u64,
        /// Limite configurado.
        limite: u64,
    },
    /// A montagem do modelo passou do limite **durante** a leitura, e a leitura foi interrompida
    /// antes de terminar (para não gastar memória com o resto). Por isso a contagem é só o mínimo
    /// que foi visto: o modelo tem **mais** que `limite` (a contagem exata não é conhecida).
    LimiteDuranteLeitura {
        /// O que passou do limite.
        grandeza: Grandeza,
        /// Quantidade mínima já vista quando a leitura parou (sempre maior que `limite`).
        quantidade_minima: u64,
        /// Limite configurado.
        limite: u64,
    },
    /// Falha inesperada da leitura (panic capturado). O processo segue de pé.
    FalhaInterna {
        /// Texto técnico do panic, só para log.
        detalhe: String,
    },
    /// Não foi possível montar a cena do importador a partir do modelo (a conversão direta recusou a
    /// cena, ou o GLB não pôde ser montado no caminho antigo).
    Conversao {
        /// Texto técnico, só para log.
        detalhe: String,
    },
    /// O importador de modelos 3D não aceitou o modelo montado. A mensagem técnica (que pode citar
    /// formatos internos) fica para o log.
    Importador(ErroImportacao),
}

/// O que passou do limite de saída.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grandeza {
    /// Triângulos das definições.
    Triangulos,
    /// Instâncias (nós da hierarquia).
    Instancias,
    /// Definições de geometria.
    Definicoes,
    /// Texturas embutidas.
    Texturas,
    /// Bytes somados das texturas embutidas.
    BytesTextura,
    /// Bytes descomprimidos somados das entradas do arquivo (o que o modelo ocupa ao ser aberto).
    BytesDescomprimidos,
}

impl Erro {
    /// Texto técnico para o log (mensagem da OpenSKP, texto do panic, erro do GLB, erro do
    /// importador). `None` quando o erro é do próprio leitor e a mensagem para o usuário já diz tudo.
    pub fn detalhe_tecnico(&self) -> Option<String> {
        match self {
            Self::ArquivoInvalido { detalhe }
            | Self::EstruturaRecusada { detalhe }
            | Self::FalhaInterna { detalhe }
            | Self::Conversao { detalhe } => Some(detalhe.clone()),
            Self::Importador(erro) => Some(erro.to_string()),
            _ => None,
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

/// Texto para o usuário quando o modelo passa de um limite de saída.
fn dica_de_simplificar() -> &'static str {
    "No programa de modelagem onde ele foi feito, simplifique o modelo ou divida-o em arquivos menores."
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
                "Uma leitura anterior de .skp ainda está terminando; tente de novo em alguns segundos.",
            ),
            Self::ArquivoGrande { tamanho, limite } => write!(
                f,
                "O arquivo é grande demais: tem {} e o limite é {}.",
                formatar_tamanho(*tamanho),
                formatar_tamanho(*limite)
            ),
            Self::ArquivoInvalido { .. } => f.write_str(
                "O arquivo não é um modelo .skp que este programa saiba abrir. Se ele abre no \
                 programa onde foi feito, tente exportá-lo como .glb ou .obj e abrir esse arquivo.",
            ),
            Self::EstruturaRecusada { .. } => f.write_str(
                "O modelo foi recusado por segurança: tem componentes aninhados ou repetidos demais, \
                 ou um bloco de dados que se expande de forma anormal. No programa de modelagem onde \
                 ele foi feito, simplifique o modelo (por exemplo, desfaça componentes dentro de \
                 componentes) e salve de novo.",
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
            Self::Cancelado => f.write_str("A leitura do .skp foi cancelada."),
            Self::LimiteExcedido {
                grandeza,
                quantidade,
                limite,
            } => match grandeza {
                Grandeza::BytesTextura => write!(
                    f,
                    "As texturas do modelo somam {} e o limite é {}. \
                     No programa de modelagem onde ele foi feito, reduza as imagens (ou remova as que não aparecem) e salve de novo.",
                    formatar_tamanho(*quantidade),
                    formatar_tamanho(*limite)
                ),
                Grandeza::BytesDescomprimidos => write!(
                    f,
                    "O modelo ocuparia {} na memória ao ser aberto, e o limite é {}. {}",
                    formatar_tamanho(*quantidade),
                    formatar_tamanho(*limite),
                    dica_de_simplificar()
                ),
                outra => write!(
                    f,
                    "O modelo tem {quantidade} {} e o limite é {limite}. {}",
                    outra.nome_plural(),
                    dica_de_simplificar()
                ),
            },
            Self::LimiteDuranteLeitura {
                grandeza, limite, ..
            } => write!(
                f,
                "O modelo tem mais de {limite} {}: a leitura foi interrompida antes do fim, para não \
                 usar memória demais. {}",
                grandeza.nome_plural(),
                dica_de_simplificar()
            ),
            Self::FalhaInterna { .. } => {
                f.write_str("Não foi possível ler este modelo por um erro interno do leitor.")
            }
            Self::Conversao { .. } | Self::Importador(_) => f.write_str(
                "Não foi possível preparar o modelo para uso. Tente de novo; se persistir, \
                 avise o suporte.",
            ),
        }
    }
}

impl Grandeza {
    /// Nome no plural, em português, para a mensagem ao usuário.
    fn nome_plural(self) -> &'static str {
        match self {
            Self::Triangulos => "triângulos",
            Self::Instancias => "instâncias",
            Self::Definicoes => "definições",
            Self::Texturas => "texturas",
            Self::BytesTextura => "bytes de textura",
            Self::BytesDescomprimidos => "bytes descomprimidos",
        }
    }
}

impl std::error::Error for Erro {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Importador(erro) => Some(erro),
            _ => None,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tamanho_usa_virgula_e_unidade() {
        assert_eq!(formatar_tamanho(200 * 1024 * 1024), "200,0 MB");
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
    fn limite_durante_a_leitura_diz_mais_de_quanto() {
        let texto = Erro::LimiteDuranteLeitura {
            grandeza: Grandeza::Instancias,
            quantidade_minima: 1500,
            limite: 1000,
        }
        .to_string();
        assert!(texto.contains("mais de 1000 instâncias"), "{texto}");
        assert!(!texto.contains("tem 1500"), "{texto}");
    }

    #[test]
    fn bytes_descomprimidos_fala_em_memória_e_nao_em_arquivo() {
        let texto = Erro::LimiteExcedido {
            grandeza: Grandeza::BytesDescomprimidos,
            quantidade: 2 << 30,
            limite: 1 << 30,
        }
        .to_string();
        assert!(texto.contains("ocuparia 2,0 GB na memória"), "{texto}");
    }

    #[test]
    fn modelo_recusado_pela_openskp_nao_se_diz_invalido() {
        let texto = Erro::EstruturaRecusada {
            detalhe: "Component nesting depth exceeds maximum allowed limit".into(),
        }
        .to_string();
        assert!(texto.contains("recusado por segurança"), "{texto}");
        assert!(!texto.contains("não é um modelo"), "{texto}");
    }

    #[test]
    fn mensagens_nao_vazam_termos_internos() {
        let erros = [
            Erro::NaoEArquivo,
            Erro::ArquivoMudou,
            Erro::Ocupado,
            Erro::Cancelado,
            Erro::ArquivoInvalido {
                detalhe: "openskp: header".into(),
            },
            Erro::EstruturaRecusada {
                detalhe: "nesting depth".into(),
            },
            Erro::FalhaInterna {
                detalhe: "panic em build_instanced_scene".into(),
            },
            Erro::Conversao {
                detalhe: "GlbError".into(),
            },
            Erro::TempoEsgotado {
                limite: Duration::from_secs(30),
            },
            Erro::ArquivoGrande {
                tamanho: 300 << 20,
                limite: 200 << 20,
            },
            Erro::LimiteExcedido {
                grandeza: Grandeza::Triangulos,
                quantidade: 5,
                limite: 4,
            },
            Erro::LimiteExcedido {
                grandeza: Grandeza::BytesDescomprimidos,
                quantidade: 5,
                limite: 4,
            },
            Erro::LimiteDuranteLeitura {
                grandeza: Grandeza::Instancias,
                quantidade_minima: 5,
                limite: 4,
            },
            Erro::Importador(ErroImportacao::Es("glTF: buffer inválido".into())),
        ];
        for erro in erros {
            let texto = erro.to_string();
            for proibido in [
                "openskp",
                "panic",
                "GlbError",
                "SkpParseError",
                "handle",
                "glTF",
                "importador",
            ] {
                assert!(
                    !texto.to_lowercase().contains(&proibido.to_lowercase()),
                    "{texto}"
                );
            }
        }
    }

    #[test]
    fn detalhe_tecnico_so_onde_ha_detalhe() {
        assert_eq!(
            Erro::FalhaInterna {
                detalhe: "x".into()
            }
            .detalhe_tecnico(),
            Some("x".to_string())
        );
        let tecnico = Erro::Importador(ErroImportacao::Es("glTF: buffer inválido".into()))
            .detalhe_tecnico()
            .expect("o importador tem detalhe técnico");
        assert!(tecnico.contains("glTF: buffer inválido"), "{tecnico}");
        assert_eq!(Erro::Ocupado.detalhe_tecnico(), None);
    }
}
