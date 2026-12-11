//! Tipos públicos do contrato do pacote `reconhecimento`: proposta, origens, certeza, motivos e
//! avisos. Todos os campos numéricos são em milímetros (`f64`), eixo Z para cima.

use std::collections::BTreeMap;

use modelo::{Fase, LadoReferencia, PontoPlanta, SentidoAbertura, TipoAbertura};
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
    pub bateram: usize,
    pub divergentes: usize,
    pub texto_falso: usize,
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
            vaos_candidatos: Vec::new(),
            avisos: Vec::new(),
            resumo_cotas: ResumoDeCotas::default(),
        }
    }
}
