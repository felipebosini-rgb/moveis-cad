//! Erros do pacote `arquivo`. São tipos com dados: a interface escreve o texto para o
//! usuário. A mensagem de `Display` existe para registro e diagnóstico.

use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::trava::{DadosTrava, TravaAlheia};

/// Operação de disco que falhou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operacao {
    Ler,
    Criar,
    Gravar,
    Sincronizar,
    Renomear,
    Copiar,
    Remover,
    Travar,
}

impl fmt::Display for Operacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Operacao::Ler => "ler",
            Operacao::Criar => "criar",
            Operacao::Gravar => "gravar",
            Operacao::Sincronizar => "sincronizar com o disco",
            Operacao::Renomear => "renomear",
            Operacao::Copiar => "copiar",
            Operacao::Remover => "remover",
            Operacao::Travar => "travar",
        })
    }
}

/// Por que o arquivo não é um projeto do Axiordos Arq.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MotivoNaoProjeto {
    /// Não há `manifesto.json`.
    ManifestoAusente,
    /// O `manifesto.json` não é um JSON com nome e versão do formato.
    ManifestoInvalido { detalhe: String },
    /// O manifesto é de outro formato.
    FormatoDiferente { formato: String },
    /// O arquivo nem é um ZIP (não começa com a assinatura de ZIP).
    NaoEZip,
}

/// Por que uma entrada do contêiner não é aceita (o formato só tem arquivos comuns, sem
/// criptografia e com compressão simples).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MotivoEntradaNaoSuportada {
    Diretorio,
    LinkSimbolico,
    Cifrada,
    /// Método de compressão que o formato não usa (só "stored" e deflate).
    Compressao {
        metodo: String,
    },
}

/// Problema no conteúdo do pacote (formato, versão, limites, JSON). Não depende de onde o
/// pacote está gravado.
#[derive(Debug)]
#[non_exhaustive]
pub enum ErroPacote {
    /// Não é um projeto do Axiordos Arq.
    NaoEProjeto(MotivoNaoProjeto),
    /// O arquivo foi gravado por um programa mais novo, numa versão de formato que este não
    /// conhece. Nada é aberto.
    VersaoMaisNova { arquivo: u32, programa: u32 },
    /// Falta a conversão da versão `de` para a seguinte.
    ConversaoAusente { de: u32 },
    /// A conversão da versão `de` para a seguinte falhou.
    ConversaoFalhou { de: u32, motivo: String },
    /// Uma entrada passa do tamanho máximo.
    EntradaGrande { nome: String, limite: u64 },
    /// A soma das entradas passa do tamanho máximo.
    PacoteGrande { limite: u64 },
    /// Entradas demais.
    EntradasDemais { limite: usize },
    /// Nome de entrada perigoso ou mal formado (`..`, absoluto, barra invertida, vazio).
    NomeInvalido { nome: String },
    /// Duas entradas com o mesmo nome.
    EntradaRepetida { nome: String },
    /// Falta uma entrada obrigatória.
    EntradaAusente { nome: String },
    /// Uma entrada não é JSON válido (ou não tem a forma esperada).
    JsonInvalido { entrada: String, detalhe: String },
    /// Entrada de desenho com nome ou conteúdo que não confere.
    DesenhoInvalido { entrada: String, motivo: String },
    /// O projeto foi lido, mas o modelo o recusou (validação, versão interna, campos).
    ProjetoInvalido { detalhe: String },
    /// O contêiner (o ZIP) está estragado: truncado, byte trocado (CRC), cabeçalhos que não
    /// conferem, nomes repetidos, entradas sobrepostas.
    ConteinerInvalido { detalhe: String },
    /// Entrada que o formato não aceita: diretório, link simbólico, cifrada ou com método de
    /// compressão desconhecido.
    EntradaNaoSuportada {
        nome: String,
        motivo: MotivoEntradaNaoSuportada,
    },
    /// Linha da tabela `recursos` que não dá um nome de recurso válido (hash ou extensão mal
    /// formados), ou extensão inválida ao adicionar um recurso.
    RecursoInvalido { recurso: String, motivo: String },
    /// O conteúdo de `recursos/<nome>` não tem o hash que o nome diz.
    RecursoCorrompido {
        nome: String,
        hash_calculado: String,
    },
    /// Erro de leitura dentro do contêiner.
    Leitura(io::Error),
}

impl fmt::Display for ErroPacote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroPacote::NaoEProjeto(motivo) => {
                f.write_str("não é um projeto do Axiordos Arq")?;
                match motivo {
                    MotivoNaoProjeto::ManifestoAusente => f.write_str(" (sem manifesto)"),
                    MotivoNaoProjeto::ManifestoInvalido { detalhe } => {
                        write!(f, " (manifesto inválido: {detalhe})")
                    }
                    MotivoNaoProjeto::FormatoDiferente { formato } => {
                        write!(f, " (formato {formato:?})")
                    }
                    MotivoNaoProjeto::NaoEZip => f.write_str(" (não é um arquivo ZIP)"),
                }
            }
            ErroPacote::VersaoMaisNova { arquivo, programa } => write!(
                f,
                "o arquivo está na versão {arquivo} do formato, mais nova que a deste programa \
                 ({programa}); atualize o programa para abrir"
            ),
            ErroPacote::ConversaoAusente { de } => {
                write!(f, "falta a conversão da versão {de} do formato")
            }
            ErroPacote::ConversaoFalhou { de, motivo } => {
                write!(f, "a conversão da versão {de} do formato falhou: {motivo}")
            }
            ErroPacote::EntradaGrande { nome, limite } => {
                write!(f, "a entrada {nome:?} passa de {limite} bytes")
            }
            ErroPacote::PacoteGrande { limite } => {
                write!(f, "o conteúdo do arquivo passa de {limite} bytes")
            }
            ErroPacote::EntradasDemais { limite } => {
                write!(f, "o arquivo tem mais de {limite} entradas")
            }
            ErroPacote::NomeInvalido { nome } => write!(f, "nome de entrada inválido: {nome:?}"),
            ErroPacote::EntradaRepetida { nome } => write!(f, "entrada repetida: {nome:?}"),
            ErroPacote::EntradaAusente { nome } => write!(f, "falta a entrada {nome:?}"),
            ErroPacote::JsonInvalido { entrada, detalhe } => {
                write!(f, "JSON inválido em {entrada:?}: {detalhe}")
            }
            ErroPacote::DesenhoInvalido { entrada, motivo } => {
                write!(f, "desenho inválido em {entrada:?}: {motivo}")
            }
            ErroPacote::ProjetoInvalido { detalhe } => write!(f, "projeto inválido: {detalhe}"),
            ErroPacote::ConteinerInvalido { detalhe } => {
                write!(f, "arquivo estragado: {detalhe}")
            }
            ErroPacote::EntradaNaoSuportada { nome, motivo } => {
                write!(f, "entrada {nome:?} não suportada: ")?;
                match motivo {
                    MotivoEntradaNaoSuportada::Diretorio => f.write_str("é um diretório"),
                    MotivoEntradaNaoSuportada::LinkSimbolico => f.write_str("é um link simbólico"),
                    MotivoEntradaNaoSuportada::Cifrada => f.write_str("está cifrada"),
                    MotivoEntradaNaoSuportada::Compressao { metodo } => {
                        write!(f, "método de compressão {metodo}")
                    }
                }
            }
            ErroPacote::RecursoInvalido { recurso, motivo } => {
                write!(f, "recurso inválido ({recurso}): {motivo}")
            }
            ErroPacote::RecursoCorrompido {
                nome,
                hash_calculado,
            } => write!(
                f,
                "o recurso {nome:?} está corrompido: o conteúdo tem o hash {hash_calculado}"
            ),
            ErroPacote::Leitura(e) => write!(f, "erro de leitura: {e}"),
        }
    }
}

impl std::error::Error for ErroPacote {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ErroPacote::Leitura(e) => Some(e),
            _ => None,
        }
    }
}

/// Passo da gravação sem risco, na ordem em que acontecem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PassoGravacao {
    /// 1. Conferir que a trava ainda é desta sessão.
    ConferirTrava,
    /// 2. Gravar o temporário na mesma pasta e sincronizar com o disco.
    GravarTemporario,
    /// 3. Reabrir o temporário e conferir.
    ConferirTemporario,
    /// 4. Copiar o arquivo atual para `.bak`.
    CopiarBak,
    /// 5. Trocar o temporário pelo definitivo.
    Trocar,
    /// 6. Iniciar o arquivo de recuperação novo.
    IniciarRecuperacao,
}

impl PassoGravacao {
    /// Se, ao falhar neste passo, o arquivo definitivo já é o novo. Só no último passo: a
    /// gravação valeu, mas o arquivo de recuperação novo não pôde ser criado (as próximas
    /// alterações não estão protegidas até a próxima gravação).
    pub fn definitivo_ja_gravado(self) -> bool {
        self == PassoGravacao::IniciarRecuperacao
    }
}

impl fmt::Display for PassoGravacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PassoGravacao::ConferirTrava => "conferir a trava",
            PassoGravacao::GravarTemporario => "gravar o arquivo temporário",
            PassoGravacao::ConferirTemporario => "conferir o arquivo temporário",
            PassoGravacao::CopiarBak => "copiar a cópia de segurança",
            PassoGravacao::Trocar => "trocar o arquivo",
            PassoGravacao::IniciarRecuperacao => "iniciar o arquivo de recuperação",
        })
    }
}

/// Erro do pacote `arquivo`.
#[derive(Debug)]
#[non_exhaustive]
pub enum Erro {
    /// Erro de disco.
    Io {
        operacao: Operacao,
        caminho: PathBuf,
        erro: io::Error,
    },
    /// O conteúdo do arquivo não pôde ser aberto.
    Pacote(ErroPacote),
    /// A gravação falhou no passo dado. Fora de
    /// [`PassoGravacao::IniciarRecuperacao`], o arquivo definitivo anterior está intacto.
    Gravacao {
        passo: PassoGravacao,
        causa: Box<Erro>,
    },
    /// O temporário relido não é igual ao que foi gravado.
    TemporarioDiferente,
    /// A trava deste arquivo não é mais desta sessão: outra pessoa assumiu (`dono` com os
    /// dados dela) ou o arquivo de trava sumiu ou ficou ilegível (`dono` vazio).
    TravaPerdida { dono: Option<DadosTrava> },
    /// O destino de "salvar como" está aberto por outra sessão.
    DestinoTravado(Box<TravaAlheia>),
    /// Ao assumir a trava, ela já não era a mesma que foi mostrada ao usuário.
    TravaMudou,
    /// Documento aberto só para leitura não grava no mesmo caminho nem trava.
    SomenteLeitura,
    /// Projeto ainda sem caminho: use "salvar como".
    SemCaminho,
    /// Há recuperação encontrada ao abrir, ainda não aplicada nem descartada.
    RecuperacaoPendente,
    /// Não há recuperação pendente.
    SemRecuperacao,
    /// Uma gravação no arquivo de recuperação falhou antes; as alterações seguintes não
    /// estão protegidas até a próxima gravação do projeto.
    RecuperacaoInterrompida,
    /// O arquivo de recuperação não pôde ser lido (abertura de projeto sem caminho).
    RecuperacaoInvalida { caminho: PathBuf, motivo: String },
    /// Ao aplicar a recuperação, o passo `passo` (contado de 1) não aplicou; os `aplicados`
    /// anteriores ficaram aplicados.
    RegistroNaoAplicou {
        passo: usize,
        aplicados: usize,
        erro: Box<modelo::Erro>,
    },
}

impl Erro {
    pub(crate) fn io(operacao: Operacao, caminho: impl Into<PathBuf>, erro: io::Error) -> Self {
        Erro::Io {
            operacao,
            caminho: caminho.into(),
            erro,
        }
    }

    /// O passo da gravação em que falhou, se for erro de gravação.
    pub fn passo_gravacao(&self) -> Option<PassoGravacao> {
        match self {
            Erro::Gravacao { passo, .. } => Some(*passo),
            _ => None,
        }
    }
}

impl From<ErroPacote> for Erro {
    fn from(e: ErroPacote) -> Self {
        Erro::Pacote(e)
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Io {
                operacao,
                caminho,
                erro,
            } => write!(
                f,
                "não foi possível {operacao} {}: {erro}",
                caminho.display()
            ),
            Erro::Pacote(e) => e.fmt(f),
            Erro::Gravacao { passo, causa } => {
                write!(f, "a gravação falhou ao {passo}: {causa}")
            }
            Erro::TemporarioDiferente => {
                f.write_str("o arquivo temporário relido não confere com o gravado")
            }
            Erro::TravaPerdida { dono: Some(d) } => write!(
                f,
                "o projeto foi assumido por {} em {}",
                d.usuario, d.maquina
            ),
            Erro::TravaPerdida { dono: None } => {
                f.write_str("a trava do projeto sumiu ou ficou ilegível")
            }
            Erro::DestinoTravado(_) => f.write_str("o destino está aberto por outra sessão"),
            Erro::TravaMudou => f.write_str("a trava mudou desde que foi consultada"),
            Erro::SomenteLeitura => f.write_str("o projeto está aberto só para leitura"),
            Erro::SemCaminho => f.write_str("o projeto ainda não tem arquivo"),
            Erro::RecuperacaoPendente => {
                f.write_str("há recuperação pendente: aplique ou descarte antes")
            }
            Erro::SemRecuperacao => f.write_str("não há recuperação pendente"),
            Erro::RecuperacaoInterrompida => {
                f.write_str("o salvamento automático foi interrompido até a próxima gravação")
            }
            Erro::RecuperacaoInvalida { caminho, motivo } => write!(
                f,
                "arquivo de recuperação inválido {}: {motivo}",
                caminho.display()
            ),
            Erro::RegistroNaoAplicou {
                passo,
                aplicados,
                erro,
            } => write!(
                f,
                "o passo {passo} da recuperação não aplicou ({erro}); {aplicados} aplicados"
            ),
        }
    }
}

impl std::error::Error for Erro {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Erro::Io { erro, .. } => Some(erro),
            Erro::Pacote(e) => Some(e),
            Erro::Gravacao { causa, .. } => Some(&**causa),
            Erro::RegistroNaoAplicou { erro, .. } => Some(&**erro),
            _ => None,
        }
    }
}
