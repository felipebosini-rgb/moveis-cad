//! Perfil de quantitativos: tudo o que muda de um escritório para outro na hora de medir e
//! escrever os quadros de arquitetura.
//!
//! **Nada aqui é fixo para um escritório.** Critério de desconto de vãos, altura de parede
//! para acabamento, tolerância de associação, colunas e títulos de cada quadro, separadores e
//! textos são campos do [`PerfilQuantitativos`], gravado em JSON versionado
//! ([`VERSAO_FORMATO_PERFIL_QUANTITATIVOS`]). Os perfis de fábrica ([`perfis_de_fabrica`]) são
//! pontos de partida que a empresa duplica e ajusta.
//!
//! O perfil é validado ao salvar e no começo da exportação ([`PerfilQuantitativos::validar`]);
//! perfil inválido nunca gera saída parcial.

use std::fmt;

use modelo::{Fase, TipoAbertura};
use serde::{Deserialize, Serialize};

use crate::tabela::{campos_somados, casas_do_campo};
use crate::xlsx::nome_de_aba_valido;

/// Versão do formato JSON do perfil. Sobe quando um campo muda de sentido.
pub const VERSAO_FORMATO_PERFIL_QUANTITATIVOS: u32 = 1;

/// Maior número de casas decimais aceito nos números de saída.
pub const CASAS_MAXIMAS: u8 = 4;

/// Tolerância de associação de abertura a cômodo no perfil de fábrica, em mm.
pub const TOLERANCIA_ASSOCIACAO_PADRAO_MM: f64 = 20.0;

/// Maior tolerância de associação aceita, em mm.
pub const TOLERANCIA_ASSOCIACAO_MAXIMA_MM: f64 = 1000.0;

/// Peitoril padrão (mm) até o qual a abertura desconta do rodapé.
pub const PEITORIL_RODAPE_PADRAO_MM: f64 = 1.0;

/// Maior `peitoril_maximo_rodape_mm` aceito (mm).
pub const PEITORIL_RODAPE_MAXIMO_MM: f64 = 3000.0;

/// Perfil de quantitativos completo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerfilQuantitativos {
    pub versao_formato: u32,
    pub identificacao: Identificacao,
    pub numeros: ConfigNumeros,
    pub arquivo: ConfigArquivo,
    pub saidas: SaidasLigadas,
    pub quadros: ConfigQuadros,
    pub regras: Regras,
    #[serde(default)]
    pub textos: Textos,
    /// Nome (e código opcional da tabela de preço do escritório) de cada serviço do quadro
    /// de reforma. Perfis antigos, sem o campo, abrem com os nomes de sempre e sem código.
    #[serde(default)]
    pub servicos_reforma: ServicosReforma,
    /// Nomes das abas do `.xlsx` e títulos da aba de avisos. Perfis antigos, sem o campo,
    /// abrem com os nomes de sempre.
    #[serde(default)]
    pub planilha: ConfigPlanilha,
}

/// Quem é o perfil.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identificacao {
    pub nome: String,
    #[serde(default)]
    pub descricao: String,
}

/// Separador decimal dos números escritos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparadorDecimal {
    Virgula,
    Ponto,
}

impl SeparadorDecimal {
    pub const fn caractere(self) -> char {
        match self {
            SeparadorDecimal::Virgula => ',',
            SeparadorDecimal::Ponto => '.',
        }
    }
}

/// Separador de colunas do CSV.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparadorColunas {
    PontoEVirgula,
    Virgula,
    Tabulacao,
}

impl SeparadorColunas {
    pub const fn caractere(self) -> char {
        match self {
            SeparadorColunas::PontoEVirgula => ';',
            SeparadorColunas::Virgula => ',',
            SeparadorColunas::Tabulacao => '\t',
        }
    }
}

/// Codificação dos arquivos de texto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Codificacao {
    Utf8,
    Utf8ComBom,
}

/// Separador decimal e casas de cada grandeza (0 a [`CASAS_MAXIMAS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigNumeros {
    pub separador_decimal: SeparadorDecimal,
    /// Casas da área (m²).
    pub casas_area: u8,
    /// Casas de comprimento, altura, perímetro e medidas de esquadria (m).
    pub casas_comprimento: u8,
    /// Casas do volume (m³).
    pub casas_volume: u8,
}

/// Formato dos arquivos CSV.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigArquivo {
    pub separador: SeparadorColunas,
    pub codificacao: Codificacao,
    /// Linhas de subtotal e total nos quadros que têm.
    pub linhas_de_total: bool,
    /// Texto de célula que começa com `=`, `+`, `-`, `@`, tabulação ou CR ganha um `'` na
    /// frente no CSV (injeção de fórmula). Padrão `true`.
    #[serde(default = "verdadeiro")]
    pub proteger_formulas: bool,
}

fn verdadeiro() -> bool {
    true
}

/// Quais arquivos saem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaidasLigadas {
    pub areas: bool,
    pub acabamentos: bool,
    pub resumo_acabamentos: bool,
    pub paredes: bool,
    pub esquadrias: bool,
    pub reforma: bool,
    pub xlsx: bool,
}

impl SaidasLigadas {
    /// Se o quadro tem o seu arquivo (e a sua aba) ligado.
    pub const fn quadro_ligado(&self, quadro: Quadro) -> bool {
        match quadro {
            Quadro::Areas => self.areas,
            Quadro::Acabamentos => self.acabamentos,
            Quadro::ResumoAcabamentos => self.resumo_acabamentos,
            Quadro::Paredes => self.paredes,
            Quadro::Esquadrias => self.esquadrias,
            Quadro::Reforma => self.reforma,
        }
    }
}

/// Os seis quadros.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Quadro {
    Areas,
    Acabamentos,
    ResumoAcabamentos,
    Paredes,
    Esquadrias,
    Reforma,
}

impl Quadro {
    /// Todos os quadros, na ordem em que saem.
    pub const TODOS: [Quadro; 6] = [
        Quadro::Areas,
        Quadro::Acabamentos,
        Quadro::ResumoAcabamentos,
        Quadro::Paredes,
        Quadro::Esquadrias,
        Quadro::Reforma,
    ];

    /// Nome do quadro no JSON do perfil (`quadros.<nome>`).
    pub const fn nome_json(self) -> &'static str {
        match self {
            Quadro::Areas => "areas",
            Quadro::Acabamentos => "acabamentos",
            Quadro::ResumoAcabamentos => "resumo_acabamentos",
            Quadro::Paredes => "paredes",
            Quadro::Esquadrias => "esquadrias",
            Quadro::Reforma => "reforma",
        }
    }

    /// Campos que o quadro aceita como coluna, na ordem padrão.
    pub const fn campos_aceitos(self) -> &'static [Campo] {
        use Campo::*;
        match self {
            Quadro::Areas => &[Nivel, Comodo, Ambiente, Area, Perimetro, PeDireito],
            Quadro::Acabamentos => &[
                Nivel,
                Comodo,
                Piso,
                AreaPiso,
                Rodape,
                AlturaParede,
                ParedeBruta,
                VaosDescontados,
                ParedeLiquida,
                Forro,
                AreaForro,
                AlturaForro,
            ],
            Quadro::ResumoAcabamentos => {
                &[Tipo, Acabamento, Fase, Area, QuantidadeComodos, Comodos]
            }
            Quadro::Paredes => &[
                Ambiente,
                Parede,
                Fase,
                Comprimento,
                Altura,
                Espessura,
                AreaBruta,
                VaosDescontados,
                AreaLiquida,
                Volume,
                NumeroAberturas,
            ],
            Quadro::Esquadrias => &[
                Codigo,
                Tipo,
                Largura,
                Altura,
                Peitoril,
                Fase,
                Quantidade,
                AreaUnitaria,
                AreaTotal,
                Comodos,
                Ambientes,
            ],
            Quadro::Reforma => &[Servico, Unidade, Quantidade, CodigoServico],
        }
    }

    /// Se o campo pode ser coluna deste quadro.
    pub fn aceita(self, campo: Campo) -> bool {
        self.campos_aceitos().contains(&campo)
    }
}

/// Dado que uma coluna pode trazer. Um enum só para todos os quadros; cada quadro aceita um
/// subconjunto ([`Quadro::campos_aceitos`]) e a validação recusa campo de outro quadro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Campo {
    // Áreas e acabamentos por cômodo.
    Nivel,
    Comodo,
    Ambiente,
    Area,
    Perimetro,
    PeDireito,
    Piso,
    AreaPiso,
    Rodape,
    AlturaParede,
    ParedeBruta,
    VaosDescontados,
    ParedeLiquida,
    Forro,
    AreaForro,
    AlturaForro,
    // Resumo de acabamentos.
    Tipo,
    Acabamento,
    Fase,
    QuantidadeComodos,
    Comodos,
    // Paredes.
    Parede,
    Comprimento,
    Altura,
    Espessura,
    AreaBruta,
    AreaLiquida,
    Volume,
    NumeroAberturas,
    // Esquadrias.
    Codigo,
    Largura,
    Peitoril,
    Quantidade,
    AreaUnitaria,
    AreaTotal,
    Ambientes,
    // Reforma.
    Servico,
    Unidade,
    /// Código do serviço na tabela de preço do escritório (só no quadro de reforma; vazio
    /// enquanto o perfil não preencher o `codigo` do serviço). Fora das colunas padrão.
    CodigoServico,
}

impl Campo {
    /// Título padrão da coluna (com a unidade), usado nos perfis de fábrica.
    pub const fn titulo_padrao(self) -> &'static str {
        match self {
            Campo::Nivel => "Nível",
            Campo::Comodo => "Cômodo",
            Campo::Ambiente => "Ambiente",
            Campo::Area => "Área (m²)",
            Campo::Perimetro => "Perímetro (m)",
            Campo::PeDireito => "Pé-direito (m)",
            Campo::Piso => "Piso",
            Campo::AreaPiso => "Área de piso (m²)",
            Campo::Rodape => "Rodapé (m)",
            Campo::AlturaParede => "Altura da parede (m)",
            Campo::ParedeBruta => "Parede bruta (m²)",
            Campo::VaosDescontados => "Vãos descontados (m²)",
            Campo::ParedeLiquida => "Parede líquida (m²)",
            Campo::Forro => "Forro",
            Campo::AreaForro => "Área de forro (m²)",
            Campo::AlturaForro => "Altura do forro (m)",
            Campo::Tipo => "Tipo",
            Campo::Acabamento => "Acabamento",
            Campo::Fase => "Fase",
            Campo::QuantidadeComodos => "Cômodos",
            Campo::Comodos => "Nomes dos cômodos",
            Campo::Parede => "Parede",
            Campo::Comprimento => "Comprimento (m)",
            Campo::Altura => "Altura (m)",
            Campo::Espessura => "Espessura (m)",
            Campo::AreaBruta => "Área bruta (m²)",
            Campo::AreaLiquida => "Área líquida (m²)",
            Campo::Volume => "Volume (m³)",
            Campo::NumeroAberturas => "Aberturas",
            Campo::Codigo => "Código",
            Campo::Largura => "Largura (m)",
            Campo::Peitoril => "Peitoril (m)",
            Campo::Quantidade => "Quantidade",
            Campo::AreaUnitaria => "Área unitária (m²)",
            Campo::AreaTotal => "Área total (m²)",
            Campo::Ambientes => "Ambientes",
            Campo::Servico => "Serviço",
            Campo::Unidade => "Unidade",
            Campo::CodigoServico => "Código do serviço",
        }
    }
}

/// Uma coluna de quadro: o dado e o título escrito no cabeçalho.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coluna {
    pub campo: Campo,
    pub titulo: String,
}

/// Colunas de um quadro, na ordem em que saem.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColunasDoQuadro {
    pub colunas: Vec<Coluna>,
}

impl ColunasDoQuadro {
    /// Todas as colunas aceitas pelo quadro, na ordem e com os títulos padrão.
    pub fn padrao(quadro: Quadro) -> Self {
        ColunasDoQuadro {
            colunas: quadro
                .campos_aceitos()
                .iter()
                // O código do serviço só sai quando o escritório pede a coluna.
                .filter(|c| **c != Campo::CodigoServico)
                .map(|c| Coluna {
                    campo: *c,
                    titulo: c.titulo_padrao().to_owned(),
                })
                .collect(),
        }
    }
}

/// As colunas de cada quadro.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigQuadros {
    pub areas: ColunasDoQuadro,
    pub acabamentos: ColunasDoQuadro,
    pub resumo_acabamentos: ColunasDoQuadro,
    pub paredes: ColunasDoQuadro,
    pub esquadrias: ColunasDoQuadro,
    pub reforma: ColunasDoQuadro,
}

impl ConfigQuadros {
    /// Colunas padrão de todos os quadros.
    pub fn padrao() -> Self {
        ConfigQuadros {
            areas: ColunasDoQuadro::padrao(Quadro::Areas),
            acabamentos: ColunasDoQuadro::padrao(Quadro::Acabamentos),
            resumo_acabamentos: ColunasDoQuadro::padrao(Quadro::ResumoAcabamentos),
            paredes: ColunasDoQuadro::padrao(Quadro::Paredes),
            esquadrias: ColunasDoQuadro::padrao(Quadro::Esquadrias),
            reforma: ColunasDoQuadro::padrao(Quadro::Reforma),
        }
    }

    /// As colunas do quadro.
    pub fn colunas(&self, quadro: Quadro) -> &[Coluna] {
        match quadro {
            Quadro::Areas => &self.areas.colunas,
            Quadro::Acabamentos => &self.acabamentos.colunas,
            Quadro::ResumoAcabamentos => &self.resumo_acabamentos.colunas,
            Quadro::Paredes => &self.paredes.colunas,
            Quadro::Esquadrias => &self.esquadrias.colunas,
            Quadro::Reforma => &self.reforma.colunas,
        }
    }
}

/// Critério de desconto de um vão (porta, janela...) da área de parede, aplicado **a cada
/// vão separadamente**. No JSON: `{"tipo": "todos"}`, `{"tipo": "nenhum"}`,
/// `{"tipo": "excedente", "limite_m2": 2.0}`, `{"tipo": "acima_de", "limite_m2": 2.0}`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum DescontoVaos {
    /// Desconta a área inteira do vão.
    Todos,
    /// Não desconta nada.
    Nenhum,
    /// Desconta só o que passa de `limite_m2` (vão de 3 m² com limite 2 desconta 1 m²).
    Excedente { limite_m2: f64 },
    /// Desconta o vão inteiro, mas só se a área passa de `limite_m2`.
    AcimaDe { limite_m2: f64 },
}

impl DescontoVaos {
    /// Área descontada (m²) para um vão de `area_m2` (m²).
    pub fn descontar(self, area_m2: f64) -> f64 {
        match self {
            DescontoVaos::Todos => area_m2,
            DescontoVaos::Nenhum => 0.0,
            DescontoVaos::Excedente { limite_m2 } => (area_m2 - limite_m2).max(0.0),
            DescontoVaos::AcimaDe { limite_m2 } => {
                if area_m2 > limite_m2 {
                    area_m2
                } else {
                    0.0
                }
            }
        }
    }

    fn limite(self) -> Option<f64> {
        match self {
            DescontoVaos::Excedente { limite_m2 } | DescontoVaos::AcimaDe { limite_m2 } => {
                Some(limite_m2)
            }
            DescontoVaos::Todos | DescontoVaos::Nenhum => None,
        }
    }
}

fn desconto_todos() -> DescontoVaos {
    DescontoVaos::Todos
}

/// Altura de parede usada nos acabamentos do cômodo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlturaParedeAcabamento {
    /// A menor altura entre os forros do cômodo que cobrem o cômodo inteiro e não estão na
    /// fase `demolir`; sem esse forro, o pé-direito efetivo.
    #[default]
    AteOForro,
    /// Sempre o pé-direito efetivo.
    AteOPeDireito,
}

/// Regras de medição.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Regras {
    pub desconto_vaos_alvenaria: DescontoVaos,
    pub desconto_vaos_acabamento: DescontoVaos,
    /// Critério do m² de "Demolição de alvenaria" (a construção usa
    /// `desconto_vaos_alvenaria`). Padrão `todos`: o que se demole é a área física. Perfis
    /// antigos, sem o campo, abrem com o padrão.
    #[serde(default = "desconto_todos")]
    pub desconto_vaos_demolicao: DescontoVaos,
    pub altura_parede_acabamento: AlturaParedeAcabamento,
    /// Folga, em mm, da faixa da espessura da parede na associação de abertura a cômodo
    /// (finita, 0 a [`TOLERANCIA_ASSOCIACAO_MAXIMA_MM`]).
    pub tolerancia_associacao_mm: f64,
    /// Peitoril (mm) até o qual a abertura desconta do rodapé: o rodapé só é interrompido por
    /// vão que chega ao chão (finito, 0 a [`PEITORIL_RODAPE_MAXIMO_MM`]). Perfis antigos,
    /// sem o campo, abrem com 1 mm.
    #[serde(default = "peitoril_rodape_padrao")]
    pub peitoril_maximo_rodape_mm: f64,
}

fn peitoril_rodape_padrao() -> f64 {
    PEITORIL_RODAPE_PADRAO_MM
}

/// Tipo de revestimento do resumo de acabamentos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TipoRevestimento {
    Piso,
    Forro,
}

/// Textos escritos nos quadros no lugar de valores de enumeração, e prefixos de código de
/// esquadria.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Textos {
    pub fase_existente: String,
    pub fase_demolir: String,
    pub fase_construir: String,
    pub tipo_porta: String,
    pub tipo_janela: String,
    pub tipo_vao: String,
    /// Prefixo do código de porta (não vazio, distinto dos outros dois).
    pub prefixo_porta: String,
    pub prefixo_janela: String,
    pub prefixo_vao: String,
    pub total: String,
    pub subtotal: String,
    pub revestimento_piso: String,
    pub revestimento_forro: String,
    /// Modelo do rótulo de parede; `{n}` vira o número da parede no ambiente (`Parede 1`).
    pub parede_modelo: String,
}

impl Default for Textos {
    fn default() -> Self {
        Textos {
            fase_existente: "Existente".to_owned(),
            fase_demolir: "Demolir".to_owned(),
            fase_construir: "Construir".to_owned(),
            tipo_porta: "Porta".to_owned(),
            tipo_janela: "Janela".to_owned(),
            tipo_vao: "Vão".to_owned(),
            prefixo_porta: "P".to_owned(),
            prefixo_janela: "J".to_owned(),
            prefixo_vao: "V".to_owned(),
            total: "Total".to_owned(),
            subtotal: "Subtotal".to_owned(),
            revestimento_piso: "Piso".to_owned(),
            revestimento_forro: "Forro".to_owned(),
            parede_modelo: "Parede {n}".to_owned(),
        }
    }
}

impl Textos {
    /// Texto da fase.
    pub fn fase(&self, fase: Fase) -> &str {
        match fase {
            Fase::Existente => &self.fase_existente,
            Fase::Demolir => &self.fase_demolir,
            Fase::Construir => &self.fase_construir,
        }
    }

    /// Texto do tipo de abertura.
    pub fn tipo_abertura(&self, tipo: TipoAbertura) -> &str {
        match tipo {
            TipoAbertura::Porta => &self.tipo_porta,
            TipoAbertura::Janela => &self.tipo_janela,
            TipoAbertura::Vao => &self.tipo_vao,
        }
    }

    /// Prefixo do código de esquadria do tipo.
    pub fn prefixo(&self, tipo: TipoAbertura) -> &str {
        match tipo {
            TipoAbertura::Porta => &self.prefixo_porta,
            TipoAbertura::Janela => &self.prefixo_janela,
            TipoAbertura::Vao => &self.prefixo_vao,
        }
    }

    /// Rótulo da parede de número `n` no ambiente.
    pub fn rotulo_da_parede(&self, n: usize) -> String {
        self.parede_modelo.replace(MARCA_DO_NUMERO, &n.to_string())
    }

    /// Texto do tipo de revestimento.
    pub fn revestimento(&self, tipo: TipoRevestimento) -> &str {
        match tipo {
            TipoRevestimento::Piso => &self.revestimento_piso,
            TipoRevestimento::Forro => &self.revestimento_forro,
        }
    }
}

/// Marca do número da parede no modelo de rótulo.
const MARCA_DO_NUMERO: &str = "{n}";

/// Um serviço do quadro de reforma: o nome escrito e o código opcional da tabela de preço do
/// escritório (SINAPI, TCPO, tabela própria...). Código vazio = sem código.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Servico {
    pub nome: String,
    pub codigo: String,
}

impl Servico {
    fn novo(nome: &str) -> Self {
        Servico {
            nome: nome.to_owned(),
            codigo: String::new(),
        }
    }
}

/// Os serviços do quadro de reforma, na ordem em que saem.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServicosReforma {
    pub demolicao_alvenaria: Servico,
    pub construcao_alvenaria: Servico,
    pub abertura_de_vao: Servico,
    pub fechamento_de_vao: Servico,
    /// Sai um por tipo de esquadria: `<nome> (<tipo>)`.
    pub retirada_de_esquadrias: Servico,
    /// Sai um por tipo de esquadria: `<nome> (<tipo>)`.
    pub instalacao_de_esquadrias: Servico,
    pub remocao_de_piso: Servico,
    pub piso_novo: Servico,
    pub remocao_de_forro: Servico,
    pub forro_novo: Servico,
}

impl Default for ServicosReforma {
    fn default() -> Self {
        ServicosReforma {
            demolicao_alvenaria: Servico::novo("Demolição de alvenaria"),
            construcao_alvenaria: Servico::novo("Construção de alvenaria"),
            abertura_de_vao: Servico::novo("Abertura de vão em parede existente"),
            fechamento_de_vao: Servico::novo("Fechamento de vão em parede existente"),
            retirada_de_esquadrias: Servico::novo("Retirada de esquadrias"),
            instalacao_de_esquadrias: Servico::novo("Instalação de esquadrias"),
            remocao_de_piso: Servico::novo("Remoção de piso"),
            piso_novo: Servico::novo("Piso novo"),
            remocao_de_forro: Servico::novo("Remoção de forro"),
            forro_novo: Servico::novo("Forro novo"),
        }
    }
}

impl ServicosReforma {
    /// Os serviços com o nome do campo no JSON, na ordem de saída.
    fn todos(&self) -> [(&'static str, &Servico); 10] {
        [
            ("demolicao_alvenaria", &self.demolicao_alvenaria),
            ("construcao_alvenaria", &self.construcao_alvenaria),
            ("abertura_de_vao", &self.abertura_de_vao),
            ("fechamento_de_vao", &self.fechamento_de_vao),
            ("retirada_de_esquadrias", &self.retirada_de_esquadrias),
            ("instalacao_de_esquadrias", &self.instalacao_de_esquadrias),
            ("remocao_de_piso", &self.remocao_de_piso),
            ("piso_novo", &self.piso_novo),
            ("remocao_de_forro", &self.remocao_de_forro),
            ("forro_novo", &self.forro_novo),
        ]
    }
}

/// Nomes das abas do `.xlsx` e títulos da aba de avisos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigPlanilha {
    pub aba_areas: String,
    pub aba_acabamentos: String,
    pub aba_resumo_acabamentos: String,
    pub aba_paredes: String,
    pub aba_esquadrias: String,
    pub aba_reforma: String,
    pub aba_avisos: String,
    /// Aba que sai sozinha quando nenhum quadro está ligado e não há aviso.
    pub aba_vazia: String,
    /// Título da coluna do código do aviso na aba de avisos.
    pub titulo_aviso_codigo: String,
    /// Título da coluna do texto do aviso na aba de avisos.
    pub titulo_aviso_texto: String,
}

impl Default for ConfigPlanilha {
    fn default() -> Self {
        ConfigPlanilha {
            aba_areas: "Áreas".to_owned(),
            aba_acabamentos: "Acabamentos".to_owned(),
            aba_resumo_acabamentos: "Resumo de acabamentos".to_owned(),
            aba_paredes: "Paredes".to_owned(),
            aba_esquadrias: "Esquadrias".to_owned(),
            aba_reforma: "Reforma".to_owned(),
            aba_avisos: "Avisos".to_owned(),
            aba_vazia: "Quantitativos".to_owned(),
            titulo_aviso_codigo: "Código".to_owned(),
            titulo_aviso_texto: "Texto".to_owned(),
        }
    }
}

impl ConfigPlanilha {
    /// Nome da aba do quadro.
    pub fn aba_do_quadro(&self, quadro: Quadro) -> &str {
        match quadro {
            Quadro::Areas => &self.aba_areas,
            Quadro::Acabamentos => &self.aba_acabamentos,
            Quadro::ResumoAcabamentos => &self.aba_resumo_acabamentos,
            Quadro::Paredes => &self.aba_paredes,
            Quadro::Esquadrias => &self.aba_esquadrias,
            Quadro::Reforma => &self.aba_reforma,
        }
    }

    /// Nomes de aba com o campo do JSON. Só as abas que podem sair juntas precisam ser
    /// distintas entre si (a vazia sai sozinha), mas todas precisam ser nomes válidos.
    fn nomes(&self) -> [(&'static str, &str); 8] {
        [
            ("aba_areas", &self.aba_areas),
            ("aba_acabamentos", &self.aba_acabamentos),
            ("aba_resumo_acabamentos", &self.aba_resumo_acabamentos),
            ("aba_paredes", &self.aba_paredes),
            ("aba_esquadrias", &self.aba_esquadrias),
            ("aba_reforma", &self.aba_reforma),
            ("aba_avisos", &self.aba_avisos),
            ("aba_vazia", &self.aba_vazia),
        ]
    }
}

/// Problema encontrado ao validar um perfil.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErroPerfil {
    /// Caminho do campo, por exemplo `quadros.areas.colunas[2].campo`.
    pub campo: String,
    pub mensagem: String,
}

impl fmt::Display for ErroPerfil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.campo, self.mensagem)
    }
}

impl std::error::Error for ErroPerfil {}

fn erro(campo: &str, mensagem: impl Into<String>) -> ErroPerfil {
    ErroPerfil {
        campo: campo.to_owned(),
        mensagem: mensagem.into(),
    }
}

impl PerfilQuantitativos {
    /// Confere o perfil inteiro. Lista vazia = perfil bom para salvar e para exportar.
    pub fn validar(&self) -> Vec<ErroPerfil> {
        let mut erros = Vec::new();
        if self.versao_formato != VERSAO_FORMATO_PERFIL_QUANTITATIVOS {
            erros.push(erro(
                "versao_formato",
                format!(
                    "versão {} não é a {} que este programa entende",
                    self.versao_formato, VERSAO_FORMATO_PERFIL_QUANTITATIVOS
                ),
            ));
        }
        if self.identificacao.nome.trim().is_empty() {
            erros.push(erro("identificacao.nome", "o perfil precisa de um nome"));
        }
        self.validar_numeros(&mut erros);
        self.validar_quadros(&mut erros);
        self.validar_regras(&mut erros);
        self.validar_textos(&mut erros);
        self.validar_servicos_reforma(&mut erros);
        self.validar_planilha(&mut erros);
        erros
    }

    fn validar_numeros(&self, erros: &mut Vec<ErroPerfil>) {
        let n = &self.numeros;
        for (campo, casas) in [
            ("numeros.casas_area", n.casas_area),
            ("numeros.casas_comprimento", n.casas_comprimento),
            ("numeros.casas_volume", n.casas_volume),
        ] {
            if casas > CASAS_MAXIMAS {
                erros.push(erro(
                    campo,
                    format!("{casas} casas decimais: o máximo é {CASAS_MAXIMAS}"),
                ));
            }
        }
        if self.arquivo.separador.caractere() == n.separador_decimal.caractere() {
            erros.push(erro(
                "numeros.separador_decimal",
                format!(
                    "o separador decimal '{}' é o mesmo separador de colunas do arquivo",
                    n.separador_decimal.caractere()
                ),
            ));
        }
    }

    fn validar_quadros(&self, erros: &mut Vec<ErroPerfil>) {
        for quadro in Quadro::TODOS {
            let base = format!("quadros.{}.colunas", quadro.nome_json());
            let colunas = self.quadros.colunas(quadro);
            if colunas.is_empty() {
                erros.push(erro(&base, "o quadro precisa de pelo menos uma coluna"));
            }
            // Com linhas de total, o rótulo ("Total", "Subtotal X") vai na primeira coluna de
            // texto; sem ela as linhas de dado, subtotal e total ficariam indistinguíveis.
            if self.arquivo.linhas_de_total
                && !campos_somados(quadro).is_empty()
                && !colunas.is_empty()
                && colunas
                    .iter()
                    .all(|c| casas_do_campo(c.campo, &self.numeros, None).is_some())
            {
                erros.push(erro(
                    &base,
                    "com linhas_de_total ligado, o quadro precisa de pelo menos uma coluna de texto \
                     para o rótulo das linhas de total",
                ));
            }
            let mut vistos: Vec<String> = Vec::new();
            let mut campos_vistos: Vec<Campo> = Vec::new();
            for (i, c) in colunas.iter().enumerate() {
                if campos_vistos.contains(&c.campo) {
                    erros.push(erro(
                        &format!("{base}[{i}].campo"),
                        format!("campo repetido no quadro: {:?}", c.campo),
                    ));
                }
                campos_vistos.push(c.campo);
                if !quadro.aceita(c.campo) {
                    erros.push(erro(
                        &format!("{base}[{i}].campo"),
                        format!(
                            "o campo {:?} não pertence ao quadro {}",
                            c.campo,
                            quadro.nome_json()
                        ),
                    ));
                }
                let campo_titulo = format!("{base}[{i}].titulo");
                if c.titulo.trim().is_empty() {
                    erros.push(erro(&campo_titulo, "título vazio"));
                }
                if c.titulo.contains(['\n', '\r']) {
                    erros.push(erro(&campo_titulo, "título com quebra de linha"));
                }
                let chave = c.titulo.trim().to_lowercase();
                if !chave.is_empty() {
                    if vistos.contains(&chave) {
                        erros.push(erro(
                            &campo_titulo,
                            format!("título repetido: {}", c.titulo),
                        ));
                    }
                    vistos.push(chave);
                }
            }
        }
    }

    fn validar_regras(&self, erros: &mut Vec<ErroPerfil>) {
        let r = &self.regras;
        for (campo, desconto) in [
            ("regras.desconto_vaos_alvenaria", r.desconto_vaos_alvenaria),
            (
                "regras.desconto_vaos_acabamento",
                r.desconto_vaos_acabamento,
            ),
            ("regras.desconto_vaos_demolicao", r.desconto_vaos_demolicao),
        ] {
            if let Some(limite) = desconto.limite()
                && (!limite.is_finite() || limite < 0.0)
            {
                erros.push(erro(
                    &format!("{campo}.limite_m2"),
                    "o limite precisa ser finito e não negativo",
                ));
            }
        }
        let t = r.tolerancia_associacao_mm;
        if !t.is_finite() || !(0.0..=TOLERANCIA_ASSOCIACAO_MAXIMA_MM).contains(&t) {
            erros.push(erro(
                "regras.tolerancia_associacao_mm",
                format!("precisa ser finita, de 0 a {TOLERANCIA_ASSOCIACAO_MAXIMA_MM} mm"),
            ));
        }
        let p = r.peitoril_maximo_rodape_mm;
        if !p.is_finite() || !(0.0..=PEITORIL_RODAPE_MAXIMO_MM).contains(&p) {
            erros.push(erro(
                "regras.peitoril_maximo_rodape_mm",
                format!("precisa ser finito, de 0 a {PEITORIL_RODAPE_MAXIMO_MM} mm"),
            ));
        }
    }

    fn validar_textos(&self, erros: &mut Vec<ErroPerfil>) {
        let t = &self.textos;
        for (campo, texto) in [
            ("fase_existente", &t.fase_existente),
            ("fase_demolir", &t.fase_demolir),
            ("fase_construir", &t.fase_construir),
            ("tipo_porta", &t.tipo_porta),
            ("tipo_janela", &t.tipo_janela),
            ("tipo_vao", &t.tipo_vao),
            ("prefixo_porta", &t.prefixo_porta),
            ("prefixo_janela", &t.prefixo_janela),
            ("prefixo_vao", &t.prefixo_vao),
            ("total", &t.total),
            ("subtotal", &t.subtotal),
            ("revestimento_piso", &t.revestimento_piso),
            ("revestimento_forro", &t.revestimento_forro),
            ("parede_modelo", &t.parede_modelo),
        ] {
            if texto.contains(['\n', '\r']) {
                erros.push(erro(
                    &format!("textos.{campo}"),
                    "texto com quebra de linha",
                ));
            }
        }
        for (grupo, campos) in [
            (
                "fase",
                [
                    ("fase_existente", &t.fase_existente),
                    ("fase_demolir", &t.fase_demolir),
                    ("fase_construir", &t.fase_construir),
                ],
            ),
            (
                "tipo",
                [
                    ("tipo_porta", &t.tipo_porta),
                    ("tipo_janela", &t.tipo_janela),
                    ("tipo_vao", &t.tipo_vao),
                ],
            ),
        ] {
            for (i, (campo, texto)) in campos.iter().enumerate() {
                let nome = format!("textos.{campo}");
                if texto.trim().is_empty() {
                    erros.push(erro(
                        &nome,
                        format!("o texto de {grupo} não pode ser vazio"),
                    ));
                } else if campos[..i]
                    .iter()
                    .any(|(_, outro)| outro.trim() == texto.trim())
                {
                    erros.push(erro(
                        &nome,
                        format!(
                            "texto de {grupo} repetido: {texto} (os três precisam ser distintos)"
                        ),
                    ));
                }
            }
        }
        if !t.parede_modelo.contains(MARCA_DO_NUMERO) {
            erros.push(erro(
                "textos.parede_modelo",
                format!("o modelo do rótulo precisa conter {MARCA_DO_NUMERO}"),
            ));
        }
        let prefixos = [
            ("textos.prefixo_porta", &t.prefixo_porta),
            ("textos.prefixo_janela", &t.prefixo_janela),
            ("textos.prefixo_vao", &t.prefixo_vao),
        ];
        for (i, (campo, prefixo)) in prefixos.iter().enumerate() {
            if prefixo.trim().is_empty() {
                erros.push(erro(campo, "o prefixo de código não pode ser vazio"));
            }
            if prefixos[..i].iter().any(|(_, outro)| outro == prefixo) {
                erros.push(erro(
                    campo,
                    format!("prefixo repetido: {prefixo} (os três precisam ser distintos)"),
                ));
            } else if !prefixo.is_empty()
                && let Some((_, outro)) = prefixos[..i].iter().find(|(_, outro)| {
                    !outro.is_empty()
                        && (outro.starts_with(prefixo.as_str())
                            || prefixo.starts_with(outro.as_str()))
                })
            {
                // "P" + 11 e "P1" + 1 dariam o mesmo código "P11".
                erros.push(erro(
                    campo,
                    format!(
                        "prefixo {prefixo:?} é prefixo de {outro:?} ou o contrário: os códigos poderiam colidir"
                    ),
                ));
            }
        }
    }

    fn validar_servicos_reforma(&self, erros: &mut Vec<ErroPerfil>) {
        let mut nomes: Vec<String> = Vec::new();
        for (campo, s) in self.servicos_reforma.todos() {
            if s.nome.trim().is_empty() {
                erros.push(erro(
                    &format!("servicos_reforma.{campo}.nome"),
                    "o nome do serviço não pode ser vazio",
                ));
            }
            if s.nome.contains(['\n', '\r']) {
                erros.push(erro(
                    &format!("servicos_reforma.{campo}.nome"),
                    "nome com quebra de linha",
                ));
            }
            if s.codigo.contains(['\n', '\r']) {
                erros.push(erro(
                    &format!("servicos_reforma.{campo}.codigo"),
                    "código com quebra de linha",
                ));
            }
            let chave = s.nome.trim().to_lowercase();
            if !chave.is_empty() {
                if nomes.contains(&chave) {
                    erros.push(erro(
                        &format!("servicos_reforma.{campo}.nome"),
                        format!("nome de serviço repetido: {}", s.nome),
                    ));
                }
                nomes.push(chave);
            }
        }
    }

    fn validar_planilha(&self, erros: &mut Vec<ErroPerfil>) {
        let p = &self.planilha;
        let mut vistos: Vec<String> = Vec::new();
        for (campo, nome) in p.nomes() {
            let caminho = format!("planilha.{campo}");
            if nome.contains(['\n', '\r']) {
                erros.push(erro(&caminho, "nome de aba com quebra de linha"));
            }
            if !nome_de_aba_valido(nome) {
                erros.push(erro(
                    &caminho,
                    format!(
                        "nome de aba inválido: {nome:?} (de 1 a 31 caracteres, sem [ ] : * ? / \\, sem ' nas pontas, sem caractere de controle, não vazio e diferente de History)"
                    ),
                ));
            }
            // A aba vazia sai sozinha: não disputa nome com as outras.
            if campo == "aba_vazia" {
                continue;
            }
            let chave = nome.to_lowercase();
            if vistos.contains(&chave) {
                erros.push(erro(&caminho, format!("nome de aba repetido: {nome}")));
            }
            vistos.push(chave);
        }
        for (campo, titulo) in [
            ("titulo_aviso_codigo", &p.titulo_aviso_codigo),
            ("titulo_aviso_texto", &p.titulo_aviso_texto),
        ] {
            let caminho = format!("planilha.{campo}");
            if titulo.trim().is_empty() {
                erros.push(erro(&caminho, "título vazio"));
            }
            if titulo.contains(['\n', '\r']) {
                erros.push(erro(&caminho, "título com quebra de linha"));
            }
        }
    }

    /// O perfil em JSON indentado (`serde_json::to_string_pretty`, campos na ordem da
    /// estrutura): a forma usada no SHA-256 do perfil do `resumo.txt`.
    pub fn para_json(&self) -> String {
        // Só texto, números e enumerações: a serialização não falha.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

fn saidas_de_fabrica() -> SaidasLigadas {
    SaidasLigadas {
        areas: true,
        acabamentos: true,
        resumo_acabamentos: true,
        paredes: true,
        esquadrias: true,
        reforma: true,
        xlsx: true,
    }
}

fn perfil_de_fabrica(nome: &str, descricao: &str, desconto: DescontoVaos) -> PerfilQuantitativos {
    PerfilQuantitativos {
        versao_formato: VERSAO_FORMATO_PERFIL_QUANTITATIVOS,
        identificacao: Identificacao {
            nome: nome.to_owned(),
            descricao: descricao.to_owned(),
        },
        numeros: ConfigNumeros {
            separador_decimal: SeparadorDecimal::Virgula,
            casas_area: 2,
            casas_comprimento: 2,
            casas_volume: 3,
        },
        arquivo: ConfigArquivo {
            separador: SeparadorColunas::PontoEVirgula,
            codificacao: Codificacao::Utf8ComBom,
            linhas_de_total: true,
            proteger_formulas: true,
        },
        saidas: saidas_de_fabrica(),
        quadros: ConfigQuadros::padrao(),
        regras: Regras {
            desconto_vaos_alvenaria: desconto,
            desconto_vaos_acabamento: desconto,
            desconto_vaos_demolicao: DescontoVaos::Todos,
            altura_parede_acabamento: AlturaParedeAcabamento::AteOForro,
            tolerancia_associacao_mm: TOLERANCIA_ASSOCIACAO_PADRAO_MM,
            peitoril_maximo_rodape_mm: PEITORIL_RODAPE_PADRAO_MM,
        },
        textos: Textos::default(),
        servicos_reforma: ServicosReforma::default(),
        planilha: ConfigPlanilha::default(),
    }
}

/// Os perfis que vêm prontos: pontos de partida que a empresa duplica e ajusta.
///
/// 1. "Medição exata" (padrão): todos os vãos descontados nos dois critérios, até o forro,
///    ponto e vírgula, vírgula decimal, UTF-8 com BOM (o Excel em português abre direto).
/// 2. "Critério TCPO (excedente de 2 m²)": igual, com `excedente 2 m²` nos dois critérios.
pub fn perfis_de_fabrica() -> Vec<PerfilQuantitativos> {
    vec![
        perfil_de_fabrica(
            "Medição exata",
            "Desconta todos os vãos de alvenaria e de acabamento; parede até o forro.",
            DescontoVaos::Todos,
        ),
        perfil_de_fabrica(
            "Critério TCPO (excedente de 2 m²)",
            "Desconta só o que excede 2 m² em cada vão, na alvenaria e no acabamento.",
            DescontoVaos::Excedente { limite_m2: 2.0 },
        ),
    ]
}

#[cfg(test)]
mod testes {
    use super::*;

    fn exato() -> PerfilQuantitativos {
        perfis_de_fabrica().remove(0)
    }

    fn campos_do_erro(erros: &[ErroPerfil]) -> Vec<&str> {
        erros.iter().map(|e| e.campo.as_str()).collect()
    }

    #[test]
    fn perfis_de_fabrica_sao_validos_e_distintos() {
        let perfis = perfis_de_fabrica();
        assert_eq!(perfis.len(), 2);
        for p in &perfis {
            assert_eq!(p.validar(), vec![], "{}", p.identificacao.nome);
        }
        assert_eq!(perfis[0].identificacao.nome, "Medição exata");
        assert_eq!(
            perfis[0].regras.desconto_vaos_alvenaria,
            DescontoVaos::Todos
        );
        assert_eq!(
            perfis[1].regras.desconto_vaos_acabamento,
            DescontoVaos::Excedente { limite_m2: 2.0 }
        );
        assert_eq!(perfis[0].arquivo.separador, SeparadorColunas::PontoEVirgula);
        assert_eq!(perfis[0].arquivo.codificacao, Codificacao::Utf8ComBom);
        assert_eq!(
            perfis[0].numeros.separador_decimal,
            SeparadorDecimal::Virgula
        );
        assert_eq!(perfis[0].regras.tolerancia_associacao_mm, 20.0);
    }

    #[test]
    fn json_ida_e_volta_e_deterministico() {
        for p in perfis_de_fabrica() {
            let json = p.para_json();
            let lido: PerfilQuantitativos = serde_json::from_str(&json).unwrap();
            assert_eq!(lido, p);
            assert_eq!(lido.para_json(), json);
        }
    }

    #[test]
    fn desconto_tem_o_formato_json_da_especificacao() {
        let j = |d: DescontoVaos| serde_json::to_string(&d).unwrap();
        assert_eq!(j(DescontoVaos::Todos), r#"{"tipo":"todos"}"#);
        assert_eq!(j(DescontoVaos::Nenhum), r#"{"tipo":"nenhum"}"#);
        assert_eq!(
            j(DescontoVaos::Excedente { limite_m2: 2.0 }),
            r#"{"tipo":"excedente","limite_m2":2.0}"#
        );
        assert_eq!(
            j(DescontoVaos::AcimaDe { limite_m2: 2.0 }),
            r#"{"tipo":"acima_de","limite_m2":2.0}"#
        );
        let lido: DescontoVaos =
            serde_json::from_str(r#"{"tipo": "acima_de", "limite_m2": 1.5}"#).unwrap();
        assert_eq!(lido, DescontoVaos::AcimaDe { limite_m2: 1.5 });
    }

    #[test]
    fn regras_de_desconto_de_um_vao() {
        let todos = DescontoVaos::Todos;
        let nenhum = DescontoVaos::Nenhum;
        let exc = DescontoVaos::Excedente { limite_m2: 2.0 };
        let acima = DescontoVaos::AcimaDe { limite_m2: 2.0 };
        // Vão de 3 m².
        assert_eq!(todos.descontar(3.0), 3.0);
        assert_eq!(nenhum.descontar(3.0), 0.0);
        assert_eq!(exc.descontar(3.0), 1.0);
        assert_eq!(acima.descontar(3.0), 3.0);
        // Vão de 1,68 m² (porta).
        assert_eq!(exc.descontar(1.68), 0.0);
        assert_eq!(acima.descontar(1.68), 0.0);
        // Exatamente no limite: nada passa.
        assert_eq!(exc.descontar(2.0), 0.0);
        assert_eq!(acima.descontar(2.0), 0.0);
    }

    #[test]
    fn proteger_formulas_vale_true_quando_ausente() {
        let mut v: serde_json::Value = serde_json::from_str(&exato().para_json()).unwrap();
        v["arquivo"]
            .as_object_mut()
            .unwrap()
            .remove("proteger_formulas");
        let lido: PerfilQuantitativos = serde_json::from_value(v).unwrap();
        assert!(lido.arquivo.proteger_formulas);
    }

    #[test]
    fn campos_aceitos_cobrem_todos_os_campos_e_so_eles() {
        // Todo campo pertence a pelo menos um quadro, e os campos de cada quadro são
        // distintos entre si.
        let mut usados: Vec<Campo> = Vec::new();
        for q in Quadro::TODOS {
            let campos = q.campos_aceitos();
            for (i, c) in campos.iter().enumerate() {
                assert!(!campos[..i].contains(c), "{c:?} repetido em {q:?}");
                usados.push(*c);
            }
        }
        let nomes = [
            "nivel",
            "comodo",
            "ambiente",
            "area",
            "perimetro",
            "pe_direito",
            "piso",
            "area_piso",
            "rodape",
            "altura_parede",
            "parede_bruta",
            "vaos_descontados",
            "parede_liquida",
            "forro",
            "area_forro",
            "altura_forro",
            "tipo",
            "acabamento",
            "fase",
            "quantidade_comodos",
            "comodos",
            "parede",
            "comprimento",
            "altura",
            "espessura",
            "area_bruta",
            "area_liquida",
            "volume",
            "numero_aberturas",
            "codigo",
            "largura",
            "peitoril",
            "quantidade",
            "area_unitaria",
            "area_total",
            "ambientes",
            "servico",
            "unidade",
        ];
        let todos: Vec<Campo> = nomes
            .iter()
            .map(|n| serde_json::from_value(serde_json::Value::String((*n).to_owned())).unwrap())
            .collect();
        for c in todos {
            assert!(usados.contains(&c), "{c:?} sem quadro");
        }
    }

    #[test]
    fn recusa_campo_de_outro_quadro() {
        let mut p = exato();
        p.quadros.areas.colunas.push(Coluna {
            campo: Campo::Volume,
            titulo: "Volume".to_owned(),
        });
        let erros = p.validar();
        assert_eq!(
            campos_do_erro(&erros),
            vec!["quadros.areas.colunas[6].campo"]
        );
        // O mesmo campo é aceito no quadro dele.
        let mut p = exato();
        assert!(Quadro::Paredes.aceita(Campo::Volume));
        p.quadros.paredes.colunas.reverse();
        assert_eq!(p.validar(), vec![]);
    }

    #[test]
    fn recusa_titulo_vazio_repetido_e_quadro_sem_colunas() {
        let mut p = exato();
        p.quadros.areas.colunas[0].titulo = "  ".to_owned();
        p.quadros.areas.colunas[1].titulo = "Área (m²)".to_owned();
        p.quadros.areas.colunas[3].titulo = "ÁREA (M²)".to_owned();
        p.quadros.reforma.colunas.clear();
        p.quadros.paredes.colunas[0].titulo = "a\nb".to_owned();
        let erros = p.validar();
        let campos = campos_do_erro(&erros);
        assert!(campos.contains(&"quadros.areas.colunas[0].titulo"));
        assert!(campos.contains(&"quadros.areas.colunas[3].titulo"));
        assert!(campos.contains(&"quadros.reforma.colunas"));
        assert!(campos.contains(&"quadros.paredes.colunas[0].titulo"));
    }

    #[test]
    fn recusa_separadores_iguais() {
        let mut p = exato();
        p.arquivo.separador = SeparadorColunas::Virgula;
        assert_eq!(
            campos_do_erro(&p.validar()),
            vec!["numeros.separador_decimal"]
        );
        p.numeros.separador_decimal = SeparadorDecimal::Ponto;
        assert_eq!(p.validar(), vec![]);
        // Ponto e vírgula com vírgula decimal e tabulação com qualquer um são aceitos.
        p.arquivo.separador = SeparadorColunas::Tabulacao;
        p.numeros.separador_decimal = SeparadorDecimal::Virgula;
        assert_eq!(p.validar(), vec![]);
    }

    #[test]
    fn recusa_casas_demais() {
        let mut p = exato();
        p.numeros.casas_area = 5;
        p.numeros.casas_volume = 4;
        assert_eq!(campos_do_erro(&p.validar()), vec!["numeros.casas_area"]);
    }

    #[test]
    fn recusa_limite_de_desconto_invalido() {
        for limite in [-0.1, f64::NAN, f64::INFINITY] {
            let mut p = exato();
            p.regras.desconto_vaos_alvenaria = DescontoVaos::Excedente { limite_m2: limite };
            p.regras.desconto_vaos_acabamento = DescontoVaos::AcimaDe { limite_m2: limite };
            assert_eq!(
                campos_do_erro(&p.validar()),
                vec![
                    "regras.desconto_vaos_alvenaria.limite_m2",
                    "regras.desconto_vaos_acabamento.limite_m2"
                ]
            );
        }
        let mut p = exato();
        p.regras.desconto_vaos_alvenaria = DescontoVaos::Excedente { limite_m2: 0.0 };
        assert_eq!(p.validar(), vec![]);
    }

    #[test]
    fn criterio_de_demolicao_e_todos_nos_perfis_de_fabrica_e_valida_o_limite() {
        for p in perfis_de_fabrica() {
            assert_eq!(p.regras.desconto_vaos_demolicao, DescontoVaos::Todos);
        }
        let mut p = exato();
        p.regras.desconto_vaos_demolicao = DescontoVaos::Excedente { limite_m2: -1.0 };
        assert_eq!(
            campos_do_erro(&p.validar()),
            vec!["regras.desconto_vaos_demolicao.limite_m2"]
        );
    }

    #[test]
    fn perfil_antigo_sem_criterio_de_demolicao_abre_com_todos() {
        let mut v: serde_json::Value = serde_json::from_str(&exato().para_json()).unwrap();
        let regras = v["regras"].as_object_mut().unwrap();
        assert!(regras.remove("desconto_vaos_demolicao").is_some());
        regras.insert(
            "desconto_vaos_alvenaria".to_owned(),
            serde_json::json!({"tipo": "excedente", "limite_m2": 2.0}),
        );
        let lido: PerfilQuantitativos = serde_json::from_value(v).unwrap();
        assert_eq!(lido.regras.desconto_vaos_demolicao, DescontoVaos::Todos);
        assert_eq!(
            lido.regras.desconto_vaos_alvenaria,
            DescontoVaos::Excedente { limite_m2: 2.0 }
        );
    }

    #[test]
    fn recusa_tolerancia_fora_da_faixa() {
        for t in [-1.0, 1000.5, f64::NAN, f64::INFINITY] {
            let mut p = exato();
            p.regras.tolerancia_associacao_mm = t;
            assert_eq!(
                campos_do_erro(&p.validar()),
                vec!["regras.tolerancia_associacao_mm"],
                "{t}"
            );
        }
        for t in [0.0, 1000.0] {
            let mut p = exato();
            p.regras.tolerancia_associacao_mm = t;
            assert_eq!(p.validar(), vec![]);
        }
    }

    #[test]
    fn recusa_campo_repetido_no_mesmo_quadro() {
        let mut p = exato();
        p.quadros.areas.colunas.push(Coluna {
            campo: Campo::Area,
            titulo: "Área de novo".to_owned(),
        });
        let erros = p.validar();
        assert_eq!(
            campos_do_erro(&erros),
            vec!["quadros.areas.colunas[6].campo"]
        );
        assert!(erros[0].mensagem.contains("repetido"));
        // O mesmo campo em quadros diferentes continua valendo (Nivel em areas e em paredes).
        assert_eq!(exato().validar(), vec![]);
    }

    #[test]
    fn recusa_texto_de_fase_vazio_ou_repetido() {
        let mut p = exato();
        p.textos.fase_existente = "  ".to_owned();
        let erros = p.validar();
        assert_eq!(campos_do_erro(&erros), vec!["textos.fase_existente"]);

        let mut p = exato();
        p.textos.fase_construir = p.textos.fase_demolir.clone();
        let erros = p.validar();
        assert_eq!(campos_do_erro(&erros), vec!["textos.fase_construir"]);
        assert!(erros[0].mensagem.contains("repetido"));

        // Espaços nas pontas não disfarçam a repetição.
        let mut p = exato();
        p.textos.fase_demolir = format!(" {} ", p.textos.fase_existente);
        let erros = p.validar();
        assert_eq!(campos_do_erro(&erros), vec!["textos.fase_demolir"]);
    }

    #[test]
    fn recusa_texto_de_tipo_vazio_ou_repetido() {
        let mut p = exato();
        p.textos.tipo_porta = String::new();
        let erros = p.validar();
        assert_eq!(campos_do_erro(&erros), vec!["textos.tipo_porta"]);

        let mut p = exato();
        p.textos.tipo_vao = p.textos.tipo_janela.clone();
        let erros = p.validar();
        assert_eq!(campos_do_erro(&erros), vec!["textos.tipo_vao"]);
        assert!(erros[0].mensagem.contains("repetido"));
    }

    #[test]
    fn total_exige_coluna_de_texto_so_com_linhas_de_total_ligado() {
        let coluna = |campo: Campo| Coluna {
            campo,
            titulo: campo.titulo_padrao().to_owned(),
        };
        let mut p = exato();
        p.quadros.areas.colunas = vec![coluna(Campo::Area), coluna(Campo::Perimetro)];
        assert!(p.arquivo.linhas_de_total);
        let erros = p.validar();
        assert_eq!(campos_do_erro(&erros), vec!["quadros.areas.colunas"]);
        assert!(erros[0].mensagem.contains("coluna de texto"));

        // Sem linhas de total o quadro só numérico é aceito.
        p.arquivo.linhas_de_total = false;
        assert_eq!(p.validar(), vec![]);

        // Com uma coluna de texto, o total volta a ser aceito.
        p.arquivo.linhas_de_total = true;
        p.quadros.areas.colunas.insert(0, coluna(Campo::Comodo));
        assert_eq!(p.validar(), vec![]);
    }

    #[test]
    fn recusa_prefixos_vazios_ou_repetidos() {
        let mut p = exato();
        p.textos.prefixo_janela = "P".to_owned();
        p.textos.prefixo_vao = " ".to_owned();
        let erros = p.validar();
        assert_eq!(
            campos_do_erro(&erros),
            vec!["textos.prefixo_janela", "textos.prefixo_vao"]
        );
    }

    #[test]
    fn recusa_prefixo_que_e_prefixo_de_outro() {
        let mut p = exato();
        p.textos.prefixo_porta = "P".to_owned();
        p.textos.prefixo_janela = "P1".to_owned();
        let erros = p.validar();
        assert_eq!(campos_do_erro(&erros), vec!["textos.prefixo_janela"]);
        // O contrário também.
        let mut p = exato();
        p.textos.prefixo_porta = "JAN".to_owned();
        p.textos.prefixo_janela = "J".to_owned();
        assert_eq!(campos_do_erro(&p.validar()), vec!["textos.prefixo_janela"]);
        // Prefixos que não são prefixo um do outro passam.
        let mut p = exato();
        p.textos.prefixo_porta = "PT-".to_owned();
        p.textos.prefixo_janela = "PJ-".to_owned();
        assert_eq!(p.validar(), vec![]);
    }

    #[test]
    fn recusa_versao_e_nome() {
        let mut p = exato();
        p.versao_formato = 2;
        p.identificacao.nome = " ".to_owned();
        assert_eq!(
            campos_do_erro(&p.validar()),
            vec!["versao_formato", "identificacao.nome"]
        );
    }

    #[test]
    fn textos_por_valor() {
        let t = Textos::default();
        assert_eq!(t.fase(Fase::Demolir), "Demolir");
        assert_eq!(t.tipo_abertura(TipoAbertura::Vao), "Vão");
        assert_eq!(t.prefixo(TipoAbertura::Janela), "J");
        assert_eq!(t.revestimento(TipoRevestimento::Forro), "Forro");
    }

    #[test]
    fn recusa_codigo_de_servico_em_outro_quadro() {
        let mut p = exato();
        p.quadros.esquadrias.colunas.push(Coluna {
            campo: Campo::CodigoServico,
            titulo: "Código do serviço".to_owned(),
        });
        let n = p.quadros.esquadrias.colunas.len() - 1;
        assert_eq!(
            campos_do_erro(&p.validar()),
            vec![format!("quadros.esquadrias.colunas[{n}].campo").as_str()]
        );
        // No quadro de reforma é aceito.
        let mut p = exato();
        p.quadros.reforma.colunas.push(Coluna {
            campo: Campo::CodigoServico,
            titulo: "Código do serviço".to_owned(),
        });
        assert_eq!(p.validar(), vec![]);
    }

    #[test]
    fn recusa_rotulo_de_parede_sem_marca_do_numero() {
        let mut p = exato();
        p.textos.parede_modelo = "Parede".to_owned();
        assert_eq!(campos_do_erro(&p.validar()), vec!["textos.parede_modelo"]);
        p.textos.parede_modelo = "Muro {n}".to_owned();
        assert_eq!(p.validar(), vec![]);
        assert_eq!(p.textos.rotulo_da_parede(3), "Muro 3");
    }

    #[test]
    fn recusa_nome_de_aba_invalido_ou_repetido() {
        let mut p = exato();
        p.planilha.aba_paredes = "Pare/des".to_owned();
        p.planilha.aba_areas = "x".repeat(32);
        p.planilha.aba_reforma = "ÁREAS ".trim_end().to_owned();
        p.planilha.aba_esquadrias = String::new();
        let erros = p.validar();
        let campos = campos_do_erro(&erros);
        assert!(campos.contains(&"planilha.aba_paredes"));
        assert!(campos.contains(&"planilha.aba_areas"));
        assert!(campos.contains(&"planilha.aba_esquadrias"));
        // Repetido (sem diferenciar maiúsculas): "ÁREAS" contra "Áreas".
        let mut p = exato();
        p.planilha.aba_reforma = "ÁREAS".to_owned();
        assert_eq!(campos_do_erro(&p.validar()), vec!["planilha.aba_reforma"]);
        // A aba vazia pode repetir o nome de outra: sai sozinha.
        let mut p = exato();
        p.planilha.aba_vazia = p.planilha.aba_areas.clone();
        assert_eq!(p.validar(), vec![]);
    }

    #[test]
    fn recusa_aba_com_controle_vazia_apos_trim_ou_history() {
        let mut p = exato();
        p.planilha.aba_areas = "\u{1}".to_owned();
        p.planilha.aba_reforma = "History".to_owned();
        p.planilha.aba_paredes = "Áreas\u{7}".to_owned();
        p.planilha.aba_esquadrias = "   ".to_owned();
        let erros = p.validar();
        let campos = campos_do_erro(&erros);
        for campo in [
            "planilha.aba_areas",
            "planilha.aba_reforma",
            "planilha.aba_paredes",
            "planilha.aba_esquadrias",
        ] {
            assert!(campos.contains(&campo), "{campo}: {erros:?}");
        }
        let mut p = exato();
        p.planilha.aba_reforma = "hIsToRy".to_owned();
        assert_eq!(campos_do_erro(&p.validar()), vec!["planilha.aba_reforma"]);
    }

    #[test]
    fn perfil_antigo_sem_os_campos_do_i3_abre_com_os_padroes() {
        let mut v: serde_json::Value = serde_json::from_str(&exato().para_json()).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("servicos_reforma");
        o.remove("planilha");
        o.remove("textos");
        o["regras"]
            .as_object_mut()
            .unwrap()
            .remove("peitoril_maximo_rodape_mm");
        let antigo: PerfilQuantitativos = serde_json::from_value(v).unwrap();
        assert_eq!(antigo, exato());
        assert_eq!(
            antigo.regras.peitoril_maximo_rodape_mm,
            PEITORIL_RODAPE_PADRAO_MM
        );
        assert_eq!(antigo.servicos_reforma.piso_novo.codigo, "");
        // Serviço só com o nome: o código abre vazio.
        let s: Servico = serde_json::from_str(r#"{"nome":"Piso"}"#).unwrap();
        assert_eq!(s.codigo, "");
    }
}
