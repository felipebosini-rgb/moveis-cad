//! Erros da leitura de arquivos OBJ (Wavefront).

use crate::cena::ErroCena;
use crate::recursos::ErroRecurso;
use std::fmt;

/// Motivo pelo qual um arquivo OBJ (Wavefront) não pôde ser lido.
///
/// Todas as mensagens (`Display`) são escritas para o usuário final, em português.
/// Os números de linha começam em 1 e contam cada fim de linha (LF, CRLF ou CR); numa
/// linha continuada com `\` vale a primeira linha.
///
/// O enum é `#[non_exhaustive]`: novas variantes podem surgir nas próximas etapas.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ErroObj {
    /// A cena lida não pôde ser montada (limite, hierarquia, índice ou valor inválido).
    Cena(ErroCena),
    /// Um arquivo externo (materiais, textura...) não pôde ser lido.
    Recurso {
        /// Nome do arquivo, como está escrito no arquivo do modelo.
        nome: String,
        /// O que deu errado.
        erro: ErroRecurso,
    },
    /// `Opcoes::mm_por_unidade_padrao` não é um número finito maior que zero.
    UnidadePadraoInvalida {
        /// O valor recebido.
        valor: f64,
    },
    /// Um número da linha é inválido (não é número ou não é finito).
    NumeroInvalido {
        /// Número da linha.
        linha: usize,
        /// O texto encontrado (cortado se for muito longo).
        texto: String,
    },
    /// A linha não tem os valores que a diretiva exige.
    LinhaIncompleta {
        /// Número da linha.
        linha: usize,
        /// A diretiva (`v`, `vt`, `f`...).
        diretiva: &'static str,
    },
    /// Um índice de vértice de face não é um inteiro válido (ou é zero).
    IndiceInvalido {
        /// Número da linha.
        linha: usize,
        /// O texto encontrado (cortado se for muito longo).
        texto: String,
    },
    /// Um índice de vértice de face aponta para um item que ainda não foi lido ou que
    /// não existe.
    IndiceForaDoIntervalo {
        /// Número da linha.
        linha: usize,
        /// O que o índice referencia (`"vértice"`, `"coordenada de textura"`,
        /// `"normal"`).
        o_que: &'static str,
        /// O índice, como escrito no arquivo.
        indice: i64,
        /// Quantos itens já tinham sido lidos.
        total: usize,
    },
    /// Uma face tem menos de três vértices.
    FaceCurta {
        /// Número da linha.
        linha: usize,
        /// Quantos vértices a face tem.
        vertices: usize,
    },
    /// Uma face tem vértices demais.
    FaceGrandeDemais {
        /// Número da linha.
        linha: usize,
        /// O máximo de vértices por face.
        maximo: usize,
    },
    /// O arquivo usa um recurso que o importador não lê (curvas e superfícies livres).
    /// Ignorá-lo daria uma peça diferente da do arquivo.
    RecursoNaoSuportado {
        /// Número da linha.
        linha: usize,
        /// O que foi encontrado.
        o_que: String,
    },
}

impl fmt::Display for ErroObj {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cena(erro) => erro.fmt(f),
            Self::Recurso { nome, erro } => {
                write!(
                    f,
                    "Não foi possível ler o arquivo externo \"{nome}\". {erro}"
                )
            }
            Self::UnidadePadraoInvalida { valor } => write!(
                f,
                "A unidade padrão do arquivo OBJ ({valor} mm por unidade) precisa ser um \
                 número maior que zero."
            ),
            Self::NumeroInvalido { linha, texto } => write!(
                f,
                "Linha {linha} do arquivo OBJ: \"{texto}\" não é um número válido."
            ),
            Self::LinhaIncompleta { linha, diretiva } => write!(
                f,
                "Linha {linha} do arquivo OBJ: faltam valores depois de \"{diretiva}\"."
            ),
            Self::IndiceInvalido { linha, texto } => write!(
                f,
                "Linha {linha} do arquivo OBJ: \"{texto}\" não é um índice de vértice válido \
                 (os índices começam em 1)."
            ),
            Self::IndiceForaDoIntervalo {
                linha,
                o_que,
                indice,
                total,
            } => write!(
                f,
                "Linha {linha} do arquivo OBJ: o índice {indice} de {o_que} não existe \
                 (até esta linha foram lidos {total})."
            ),
            Self::FaceCurta { linha, vertices } => write!(
                f,
                "Linha {linha} do arquivo OBJ: a face tem {vertices} vértice(s), e o mínimo \
                 é 3."
            ),
            Self::FaceGrandeDemais { linha, maximo } => write!(
                f,
                "Linha {linha} do arquivo OBJ: a face tem vértices demais (o máximo é \
                 {maximo})."
            ),
            Self::RecursoNaoSuportado { linha, o_que } => write!(
                f,
                "Linha {linha} do arquivo OBJ: o arquivo usa {o_que}, que o importador não \
                 lê."
            ),
        }
    }
}

impl std::error::Error for ErroObj {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cena(erro) => Some(erro),
            Self::Recurso { erro, .. } => Some(erro),
            _ => None,
        }
    }
}

impl From<ErroCena> for ErroObj {
    fn from(erro: ErroCena) -> Self {
        Self::Cena(erro)
    }
}
