//! Tipos públicos do contrato do pacote `reconhecimento`: proposta, origens, certeza, motivos e
//! avisos. Todos os campos numéricos são em milímetros (`f64`), eixo Z para cima.

use std::collections::BTreeMap;

use modelo::{
    CaminhoDaEscada, Fase, LadoReferencia, PontoPlanta, SentidoAbertura, TipoAbertura,
    TipoDeEscada, TipoDePonto,
};
use serde::{Deserialize, Serialize};

/// Grau de confiança do reconhecimento para um item proposto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Certeza {
    Certo,
    Duvida,
}

/// De onde veio cada valor numérico de um item proposto. Campos com [`OrigemValor::Perfil`]
/// aparecem como "A DEFINIR" no caderno até confirmação do usuário.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrigemValor {
    Geometria,
    TextoDoDwg,
    AtributoDeBloco,
    Perfil,
    /// Valor digitado pelo usuário na conferência (sobrepõe a origem anterior do campo).
    Usuario,
}

impl OrigemValor {
    /// Selo mostrado na tela de conferência ao lado de cada valor (D3, item 3).
    pub const fn selo(self) -> &'static str {
        match self {
            OrigemValor::Geometria => "do desenho",
            OrigemValor::TextoDoDwg => "do texto",
            OrigemValor::AtributoDeBloco => "do bloco",
            OrigemValor::Perfil => "padrão do escritório",
            OrigemValor::Usuario => "editado na conferência",
        }
    }
}

/// Motivos curtos que justificam `Certeza::Duvida` (ou atenção) num item proposto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CodigoDeMotivo {
    UnidadeIncerta,
    CamadaDesconhecida,
    SemCamadaDeParede,
    EspessuraForaDaLista,
    EspessuraGrande,
    PontaSolta,
    VaoSemSimbolo,
    FolhaDiferenteDoVao,
    DuasFolhas,
    PortaDeCorrer,
    BlocoEDesenhoDiscordam,
    LarguraEscritaDiferente,
    NomesConcorrentes,
    SemNome,
    PeDireitoDivergente,
    CotaDoDwgDiferente,
    ParedesIncertas,
    NivelDeChegadaDesconhecido,
    EscadaComPatamar,
    PontoSemApoio,
    /// Pavimento reconhecido: ordem e elevação dependem da confirmação na tela (D6).
    PavimentoAConfirmar,
    /// Escada fora de qualquer pavimento reconhecido: o nível de saída não foi achado.
    NivelDeSaidaDesconhecido,
}

impl CodigoDeMotivo {
    /// Explicação curta do motivo para a tela de conferência (D3, item 3).
    pub const fn descricao(self) -> &'static str {
        match self {
            CodigoDeMotivo::UnidadeIncerta => "unidade do desenho incerta",
            CodigoDeMotivo::CamadaDesconhecida => "camada sem classe no perfil",
            CodigoDeMotivo::SemCamadaDeParede => "linha sem camada de parede",
            CodigoDeMotivo::EspessuraForaDaLista => "espessura fora das aceitas pelo perfil",
            CodigoDeMotivo::EspessuraGrande => "espessura grande para parede",
            CodigoDeMotivo::PontaSolta => "ponta de parede sem encontro",
            CodigoDeMotivo::VaoSemSimbolo => "vão sem símbolo de porta ou janela",
            CodigoDeMotivo::FolhaDiferenteDoVao => "folha diferente do vão",
            CodigoDeMotivo::DuasFolhas => "duas folhas no mesmo vão",
            CodigoDeMotivo::PortaDeCorrer => "porta de correr",
            CodigoDeMotivo::BlocoEDesenhoDiscordam => "bloco e desenho discordam",
            CodigoDeMotivo::LarguraEscritaDiferente => "largura escrita diferente da medida",
            CodigoDeMotivo::NomesConcorrentes => "nomes concorrentes para o mesmo item",
            CodigoDeMotivo::SemNome => "sem nome no desenho",
            CodigoDeMotivo::PeDireitoDivergente => "pé-direito divergente entre paredes",
            CodigoDeMotivo::CotaDoDwgDiferente => "cota do desenho diferente da medida",
            CodigoDeMotivo::ParedesIncertas => "paredes incertas",
            CodigoDeMotivo::NivelDeChegadaDesconhecido => "nível de chegada desconhecido",
            CodigoDeMotivo::EscadaComPatamar => "escada com patamar (valor do perfil)",
            CodigoDeMotivo::PontoSemApoio => "ponto sem apoio em parede, forro ou piso",
            CodigoDeMotivo::PavimentoAConfirmar => "pavimento a confirmar (ordem e elevação)",
            CodigoDeMotivo::NivelDeSaidaDesconhecido => "nível de saída desconhecido",
        }
    }
}

/// Códigos dos avisos gerais emitidos na [`Proposta`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CodigoAviso {
    UnidadeIncerta,
    PlantaNaPrancha,
    CamadasOcultasIgnoradas,
    HachuraNaoDecomposta,
    LinhasDeParedeSemPar,
    ParedeCurvaNaoSuportada,
    AreaEscritaDiferente,
    CotaDoDwgDiferente,
    CotaComTextoFalso,
    LimiteExcedido,
    ValorInvalido,
    NivelMultiploNoComodo,
    /// O cômodo tem nível de piso próprio, que não vira o nível do pavimento (COM-05).
    NivelDePisoNaoPromovido,
    SimboloSolto,
}

/// Referência determinística a uma entidade do `Documento2D` (índice no espaço de origem e, quando
/// explodida de bloco, o caminho de índices de inserções até chegar nela).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ReferenciaEntidade {
    pub indice: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caminho_blocos: Vec<usize>,
}

/// Rastro de origem de um item proposto: entidades usadas e código da regra (ex.: `"PAR-01"`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origem {
    pub entidades: Vec<ReferenciaEntidade>,
    pub regra: String,
}

/// Parede proposta pelo reconhecimento, em milímetros.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParedeProposta {
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub espessura: f64,
    pub altura: f64,
    pub lado_referencia: LadoReferencia,
    pub fase: Fase,
    pub origem: Origem,
    pub certeza: Certeza,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motivos: Vec<CodigoDeMotivo>,
    pub origem_dos_valores: BTreeMap<String, OrigemValor>,
}

/// Abertura (porta, janela ou vão) proposta em uma parede da [`Proposta::paredes`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AberturaProposta {
    /// Índice da parede em [`Proposta::paredes`].
    pub parede: usize,
    pub tipo: TipoAbertura,
    /// Distância ao longo do eixo da parede, do início até o começo do vão (mm).
    pub posicao: f64,
    pub largura: f64,
    pub altura: f64,
    pub peitoril: f64,
    pub sentido: Option<SentidoAbertura>,
    pub fase: Fase,
    pub origem: Origem,
    pub certeza: Certeza,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motivos: Vec<CodigoDeMotivo>,
    pub origem_dos_valores: BTreeMap<String, OrigemValor>,
}

/// Cômodo proposto pelo reconhecimento.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComodoProposto {
    pub nome: String,
    pub contorno: Vec<PontoPlanta>,
    /// Área calculada do contorno em m².
    pub area_m2: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nivel_piso: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pe_direito: Option<f64>,
    pub origem: Origem,
    pub certeza: Certeza,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motivos: Vec<CodigoDeMotivo>,
    pub origem_dos_valores: BTreeMap<String, OrigemValor>,
}

/// Nível (pavimento) proposto pelo reconhecimento.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NivelProposto {
    pub nome: String,
    pub cota: f64,
    pub pe_direito: f64,
    pub origem: Origem,
    pub certeza: Certeza,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motivos: Vec<CodigoDeMotivo>,
    pub origem_dos_valores: BTreeMap<String, OrigemValor>,
}

/// Vão candidato detectado pela regra PAR-03 entre duas pontas de parede, consumido pelo D2.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VaoCandidato {
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub espessura: f64,
    pub parede_antes: Option<usize>,
    pub parede_depois: Option<usize>,
    pub origem: Origem,
}

/// Aviso geral da proposta.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aviso {
    pub codigo: CodigoAviso,
    pub mensagem: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contagem: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comprimento_total_mm: Option<f64>,
}

/// Resumo da conferência das cotas do DWG (COT-01).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumoDeCotas {
    pub conferidas: usize,
    /// Cotas com item reconhecido perto que bate com a medida do modelo.
    pub bateram: usize,
    /// Cotas com item reconhecido perto cuja medida não bate (os itens viram dúvida).
    pub divergentes: usize,
    /// Cotas sem nenhum item reconhecido nos seus pontos (nem comparada).
    pub sem_item: usize,
    pub texto_falso: usize,
}

/// Escada ou rampa proposta pelo reconhecimento (ESC-01).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EscadaProposta {
    pub caminho: CaminhoDaEscada,
    pub largura: f64,
    pub degraus: u32,
    pub tipo: TipoDeEscada,
    /// Índice do pavimento de saída em [`Proposta::pavimentos`] (ou 0 para o único nível).
    pub nivel_saida: usize,
    /// Índice do pavimento de chegada (quando reconhecido); `None` gera motivo
    /// [`CodigoDeMotivo::NivelDeChegadaDesconhecido`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nivel_chegada: Option<usize>,
    pub origem: Origem,
    pub certeza: Certeza,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motivos: Vec<CodigoDeMotivo>,
    pub origem_dos_valores: BTreeMap<String, OrigemValor>,
}

/// Tipo de apoio inferido para um ponto de instalação proposto (PON-01).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoApoioProposto {
    Parede,
    Forro,
    Piso,
    Solto,
}

/// Ponto de instalação proposto pelo reconhecimento (PON-01).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PontoProposto {
    pub tipo: TipoDePonto,
    pub apoio: TipoApoioProposto,
    /// Índice da parede em [`Proposta::paredes`] quando `apoio == Parede`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parede: Option<usize>,
    /// Distância ao longo do eixo da parede (mm) quando `apoio == Parede`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posicao_na_parede: Option<f64>,
    #[serde(default)]
    pub lado_referencia: bool,
    /// Índice do cômodo em [`Proposta::comodos`] quando `apoio == Forro | Piso`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comodo: Option<usize>,
    /// Posição em planta (mm).
    pub ponto: PontoPlanta,
    /// Altura em mm; `None` significa A DEFINIR (nunca inventada).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altura: Option<f64>,
    pub origem: Origem,
    pub certeza: Certeza,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motivos: Vec<CodigoDeMotivo>,
    pub origem_dos_valores: BTreeMap<String, OrigemValor>,
}

/// Pavimento detectado lado a lado no desenho (PAV-01).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PavimentoProposto {
    pub nome: String,
    pub ordem: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elevacao: Option<f64>,
    /// Vetor `(dx, dy)` em mm para alinhar este pavimento sobre a primeira ilha.
    pub deslocamento_alinhamento: PontoPlanta,
    pub contorno: Vec<PontoPlanta>,
    pub origem: Origem,
    pub certeza: Certeza,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motivos: Vec<CodigoDeMotivo>,
}

/// Contorno do lote/terreno detectado (TER-01), aplicado como desenho de referência em
/// `AX-REF-TERRENO`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerrenoProposto {
    pub contorno: Vec<PontoPlanta>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textos_confrontacao: Vec<(PontoPlanta, String)>,
    pub origem: Origem,
    pub certeza: Certeza,
}

/// Resultado completo do reconhecimento de um [`modelo::Documento2D`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposta {
    /// Fator multiplicativo aplicado às coordenadas do desenho para convertê-las para mm
    /// (ex.: 1.0 para mm, 10.0 para cm, 1000.0 para m).
    pub unidade_usada: f64,
    /// Escala da janela usada quando a planta veio de uma prancha (1.0 quando veio do modelo).
    pub escala_usada: f64,
    pub paredes: Vec<ParedeProposta>,
    pub aberturas: Vec<AberturaProposta>,
    pub comodos: Vec<ComodoProposto>,
    pub niveis: Vec<NivelProposto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub escadas: Vec<EscadaProposta>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pontos: Vec<PontoProposto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pavimentos: Vec<PavimentoProposto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terreno: Option<TerrenoProposto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vaos_candidatos: Vec<VaoCandidato>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avisos: Vec<Aviso>,
    #[serde(default)]
    pub resumo_cotas: ResumoDeCotas,
}

impl Proposta {
    /// Proposta vazia com unidade 1 mm e escala 1:1.
    pub fn vazia() -> Self {
        Proposta {
            unidade_usada: 1.0,
            escala_usada: 1.0,
            paredes: Vec::new(),
            aberturas: Vec::new(),
            comodos: Vec::new(),
            niveis: Vec::new(),
            escadas: Vec::new(),
            pontos: Vec::new(),
            pavimentos: Vec::new(),
            terreno: None,
            vaos_candidatos: Vec::new(),
            avisos: Vec::new(),
            resumo_cotas: ResumoDeCotas::default(),
        }
    }
}
