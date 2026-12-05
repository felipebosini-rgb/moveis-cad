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

/// Versão do formato JSON do perfil. Sobe quando um campo muda de sentido.
pub const VERSAO_FORMATO_PERFIL_QUANTITATIVOS: u32 = 1;

/// Maior número de casas decimais aceito nos números de saída.
pub const CASAS_MAXIMAS: u8 = 4;

/// Tolerância de associação de abertura a cômodo no perfil de fábrica, em mm.
pub const TOLERANCIA_ASSOCIACAO_PADRAO_MM: f64 = 20.0;

/// Maior tolerância de associação aceita, em mm.
pub const TOLERANCIA_ASSOCIACAO_MAXIMA_MM: f64 = 1000.0;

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
            Quadro::Reforma => &[Servico, Unidade, Quantidade],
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

    /// Texto do tipo de revestimento.
    pub fn revestimento(&self, tipo: TipoRevestimento) -> &str {
        match tipo {
            TipoRevestimento::Piso => &self.revestimento_piso,
            TipoRevestimento::Forro => &self.revestimento_forro,
        }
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
            let mut vistos: Vec<String> = Vec::new();
            for (i, c) in colunas.iter().enumerate() {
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
        ] {
            if texto.contains(['\n', '\r']) {
                erros.push(erro(
                    &format!("textos.{campo}"),
                    "texto com quebra de linha",
                ));
            }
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
        },
        textos: Textos::default(),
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
}
