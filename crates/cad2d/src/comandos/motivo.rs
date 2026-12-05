//! Os motivos de recusa dos comandos (a recusa tipada, com mensagem em português).

use std::fmt;

/// Por que um comando foi recusado. Vai dentro de `Recusa::Comando`; o documento fica idêntico.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum MotivoDeComando {
    /// A camada está desligada ou congelada (o objeto não se vê, então não se altera).
    CamadaOculta { nome: String },
    /// Um número do pedido não serve (não finito, zero ou negativo onde não pode). O texto diz qual.
    ParametroInvalido { texto: String },
    /// O comando não serve para este tipo de entidade (sem mudar nada).
    TipoNaoSuportado { tipo: String, comando: &'static str },
    /// Entidade degenerada: comprimento zero, raio zero, bojo extremo ou número não finito.
    GeometriaDegenerada,
    /// A entidade está fora do plano XY comum (extrusão diferente de (0, 0, 1)).
    ForaDoPlano,
    /// Nenhuma aresta de corte (ou limite) disponível.
    SemArestas,
    /// O objeto não cruza nenhuma aresta (aparar) ou não alcança nenhum limite (estender).
    SemInterseccao { aparar: bool },
    /// O ponto não está sobre o objeto ou não cai em trecho que se remova.
    PontoSemTrecho,
    /// Pedido que criaria cópias demais.
    MuitasCopias { quantidade: u64, limite: u64 },
    /// O deslocamento não deixa nada (raio zero ou negativo, polilinha que some).
    DeslocamentoSome,
    /// As duas retas são paralelas (ou o mesmo objeto): não há canto para concordar ou chanfrar.
    SemCanto,
    /// O raio (ou as distâncias) não cabe nos objetos: um deles é curto demais.
    NaoCabe,
    /// Nada se une; o texto diz por quê ("não se tocam", "ramificam"...).
    NadaSeUne { motivo: String },
    /// O círculo só se quebra com dois pontos distintos.
    CirculoPrecisaDeDoisPontos,
    /// A quebra não deixaria nada (os pontos pegam o objeto todo) ou os pontos coincidem nas pontas.
    QuebraSemEfeito,
    /// O contorno da hachura não é fechado ou não é polilinha ou círculo.
    ContornoInvalido { texto: String },
    /// O tipo de linha pedido não existe no documento.
    TipoLinhaInexistente { nome: String },
    /// A camada atual está travada ou desligada e o comando criaria objeto nela.
    CamadaAtualNaoServe { nome: String },
    /// Nada para explodir (e o motivo).
    NadaParaExplodir { motivo: String },
    /// O valor pedido não muda nada (alongar por 0, 100 por cento...).
    SemEfeito,
    /// Nenhuma das entidades pode ser transformada pelo comando (e por quê, nos avisos).
    NadaTransformavel,
}

impl fmt::Display for MotivoDeComando {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use MotivoDeComando::*;
        match self {
            CamadaOculta { nome } => write!(
                f,
                "A camada {nome} está desligada ou congelada: o que não se vê não se altera."
            ),
            ParametroInvalido { texto } => f.write_str(texto),
            TipoNaoSuportado { tipo, comando } => {
                write!(f, "O comando {comando} não serve para {tipo}.")
            }
            GeometriaDegenerada => f.write_str(
                "A entidade é degenerada (comprimento ou raio zero, bojo extremo ou número que \
                 não é finito).",
            ),
            ForaDoPlano => f.write_str("A entidade está fora do plano XY: o comando não a trata."),
            SemArestas => f.write_str("Não há aresta de corte (ou limite) para este comando."),
            SemInterseccao { aparar: true } => {
                f.write_str("O objeto não cruza nenhuma aresta de corte.")
            }
            SemInterseccao { aparar: false } => {
                f.write_str("O objeto não alcança nenhum limite para estender.")
            }
            PontoSemTrecho => f.write_str("O ponto não indica um trecho do objeto."),
            MuitasCopias { quantidade, limite } => write!(
                f,
                "O pedido criaria {quantidade} objetos; o limite é {limite}."
            ),
            DeslocamentoSome => f.write_str("O deslocamento não deixaria nada do objeto."),
            SemCanto => f.write_str(
                "Os dois objetos são paralelos ou coincidentes: não há canto para fazer.",
            ),
            NaoCabe => {
                f.write_str("O raio ou as distâncias não cabem: um dos objetos é curto demais.")
            }
            NadaSeUne { motivo } => write!(f, "Nada se une: {motivo}"),
            CirculoPrecisaDeDoisPontos => {
                f.write_str("O círculo só se quebra com dois pontos diferentes.")
            }
            QuebraSemEfeito => f.write_str("A quebra não separaria nem tiraria nada."),
            ContornoInvalido { texto } => write!(f, "Contorno da hachura inválido: {texto}"),
            TipoLinhaInexistente { nome } => {
                write!(f, "O tipo de linha {nome} não existe neste desenho.")
            }
            CamadaAtualNaoServe { nome } => write!(
                f,
                "A camada atual ({nome}) está desligada, congelada ou não existe: escolha outra."
            ),
            NadaParaExplodir { motivo } => write!(f, "Nada para explodir: {motivo}"),
            SemEfeito => f.write_str("O valor pedido não muda nada."),
            NadaTransformavel => f.write_str(
                "Nenhuma das entidades selecionadas pode ser transformada por este comando.",
            ),
        }
    }
}

pub(crate) fn invalido(texto: impl Into<String>) -> MotivoDeComando {
    MotivoDeComando::ParametroInvalido {
        texto: texto.into(),
    }
}
