//! Exame determinístico de blocos 3D importados (`ObjetoMalha`), laudos em português,
//! regras versionadas e gabaritos de quarentena.
//!
//! Este pacote é **puro e determinístico**: mesma entrada gera sempre o mesmo [`Laudo`] na mesma
//! ordem, sem rede, sem IA, sem relógio e sem iteração de `HashMap` na saída.

#![forbid(unsafe_code)]

pub mod correcao;
pub(crate) mod exame;
pub mod gabarito;
pub mod impressao;
pub mod sinteticos;
pub mod textos;

use importador::cena::Cena;
use importador::{Acompanhamento, Ocorrencia};
use modelo::ParteDaMalha;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use correcao::{
    CorrecaoFeita, codigo_muda_o_visual, corrigir, corrigir_com_mapa_de_nos,
    remover_pontos_perdidos_b17,
};
pub use exame::{DesvioDeEscala, caixa_p99_da_cena, fator_de_escala_sugerido};
pub use impressao::impressao_de_geometria;
pub use textos::{TextosDoAchado, textos};

/// Número máximo de achados individuais por laudo; o excedente vira achado agregado por código.
pub const MAX_ACHADOS_POR_LAUDO: usize = 1_000;

/// Versão atual das regras padrão de inspeção. Subir sempre que um limite padrão mudar.
pub const VERSAO_REGRAS_PADRAO: u32 = 1;

/// Código padronizado de cada defeito ou alerta detectado no exame de um bloco.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Codigo {
    /// Coordenada inválida (NaN ou infinito em vértice, UV ou matriz).
    B01,
    /// Triângulo degenerado (área exatamente zero ou vértices repetidos bit a bit).
    B02,
    /// Micro-triângulo legítimo de curva (área > 0 e < limite mínimo): apenas informação.
    B02i,
    /// Faces duplicadas exatas no mesmo nó.
    B03,
    /// Normais invertidas ou inconsistentes em malha fechada (após solda).
    B04,
    /// Orientação inconsistente em malha aberta (comum no SketchUp): apenas informação.
    B04i,
    /// Matriz de transformação espelhada (determinante negativo).
    B05,
    /// Matriz de transformação achatada (|determinante| < 1e-12).
    B05a,
    /// Escala fora da faixa normal (caixa P99 muito grande ou muito pequena).
    B06,
    /// Bloco muito longe da origem (perda de precisão).
    B07,
    /// Material transparente (vidro/cúpula) que seria forçado opaco sem tratamento.
    B08,
    /// Cor fora da faixa 0..1 ou não finita.
    B09,
    /// Textura faltando ou corrompida.
    B10,
    /// Textura gigante (lado ou bytes acima do limite).
    B11,
    /// Polígonos demais para um bloco de decoração.
    B12,
    /// Lixo interno (malhas/materiais/texturas sem uso, nós vazios ou hierarquia funda).
    B13,
    /// Luz ou emissão embutida no bloco.
    B14,
    /// Geometria oculta do SketchUp.
    B15,
    /// Bloco vazio (nenhum triângulo visível).
    B16,
    /// Geometria perdida muito longe do corpo principal do bloco.
    B17,
    /// Arquivo que não abre (erro de leitura, formato inválido ou limite excedido).
    B18,
    /// Erro no render (amostras inválidas ou brilho anômalo detectados pelo fusível do render;
    /// não é achado do exame estático).
    B19,
}

impl Codigo {
    /// Todos os códigos em ordem canônica.
    pub const TODOS: [Codigo; 22] = [
        Codigo::B01,
        Codigo::B02,
        Codigo::B02i,
        Codigo::B03,
        Codigo::B04,
        Codigo::B04i,
        Codigo::B05,
        Codigo::B05a,
        Codigo::B06,
        Codigo::B07,
        Codigo::B08,
        Codigo::B09,
        Codigo::B10,
        Codigo::B11,
        Codigo::B12,
        Codigo::B13,
        Codigo::B14,
        Codigo::B15,
        Codigo::B16,
        Codigo::B17,
        Codigo::B18,
        Codigo::B19,
    ];

    /// Rótulo curto do código (ex.: `"B01"`, `"B02i"`).
    pub const fn rotulo(self) -> &'static str {
        match self {
            Codigo::B01 => "B01",
            Codigo::B02 => "B02",
            Codigo::B02i => "B02i",
            Codigo::B03 => "B03",
            Codigo::B04 => "B04",
            Codigo::B04i => "B04i",
            Codigo::B05 => "B05",
            Codigo::B05a => "B05a",
            Codigo::B06 => "B06",
            Codigo::B07 => "B07",
            Codigo::B08 => "B08",
            Codigo::B09 => "B09",
            Codigo::B10 => "B10",
            Codigo::B11 => "B11",
            Codigo::B12 => "B12",
            Codigo::B13 => "B13",
            Codigo::B14 => "B14",
            Codigo::B15 => "B15",
            Codigo::B16 => "B16",
            Codigo::B17 => "B17",
            Codigo::B18 => "B18",
            Codigo::B19 => "B19",
        }
    }
}

/// Gravidade de um achado no laudo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gravidade {
    /// Informativo: não bloqueia nem exige ação.
    Informacao,
    /// Atenção: bloco entra, com aviso ou correção segura.
    Atencao,
    /// Grave: entra corrigido, ou vai para quarentena se não houver correção segura.
    Grave,
    /// Bloqueante: sempre vai para quarentena até corrigir (ou arquivo recusado em B18).
    Bloqueante,
}

/// Tipo de ação de correção associada a um achado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Correcao {
    /// Nenhuma correção automática aplicável.
    Nenhuma,
    /// Correção segura aplicada automaticamente em Q2.
    Automatica,
    /// Exige confirmação do usuário antes de alterar (ex.: escala, simplificação, outliers).
    PedeConfirmacao,
}

/// Um achado individual (ou agregado) do exame do bloco.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Achado {
    pub codigo: Codigo,
    pub gravidade: Gravidade,
    /// `None` quando se refere ao bloco inteiro (ou achado agregado).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parte: Option<ParteDaMalha>,
    /// Contagem de elementos afetados (triângulos, vértices, imagens, nós...).
    pub quantidade: u64,
    /// Medida numérica que motivou o achado (em mm, px ou bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medida: Option<f64>,
    pub correcao: Correcao,
    /// Dados extras estruturados (ex.: posição/potência da luz embutida no B14, fator sugerido no B06).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dados_extras: Option<Value>,
}

/// Resumo numérico agregado do bloco examinado.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResumoDoLaudo {
    pub informacao: u64,
    pub atencao: u64,
    pub grave: u64,
    pub bloqueante: u64,
    pub triangulos: u64,
    pub bytes_de_textura: u64,
    /// Caixa envolvente P99 em mm: `[xmin, ymin, zmin, xmax, ymax, zmax]`, se houver vértices válidos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caixa_p99_mm: Option<[f64; 6]>,
}

/// Laudo completo retornado por [`inspecionar`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Laudo {
    pub versao_das_regras: u32,
    pub mm_por_unidade: f64,
    pub achados: Vec<Achado>,
    pub resumo: ResumoDoLaudo,
}

impl Laudo {
    /// Cria um laudo para arquivo que não pôde ser aberto (código [`Codigo::B18`]).
    pub fn arquivo_nao_abre(
        regras: &RegrasDeInspecao,
        motivo: impl Into<String>,
        codigo_motivo: impl Into<String>,
    ) -> Self {
        let achado = Achado {
            codigo: Codigo::B18,
            gravidade: Gravidade::Bloqueante,
            parte: None,
            quantidade: 1,
            medida: None,
            correcao: Correcao::Nenhuma,
            dados_extras: Some(serde_json::json!({
                "motivo": motivo.into(),
                "codigo_motivo": codigo_motivo.into(),
            })),
        };
        Laudo {
            versao_das_regras: regras.versao,
            mm_por_unidade: 1.0,
            achados: vec![achado],
            resumo: ResumoDoLaudo {
                bloqueante: 1,
                ..ResumoDoLaudo::default()
            },
        }
    }
}

/// Tabela versionada de limites usados no exame de blocos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegrasDeInspecao {
    pub versao: u32,
    /// Área mínima em mm² abaixo da qual um triângulo não nulo é classificado como micro-triângulo (`B02i`).
    pub area_minima_mm2: f64,
    /// Tolerância de solda de vértices em mm para o exame de orientação/fechamento (`B04`).
    pub solda_mm: f64,
    /// Maior lado máximo da caixa P99 em mm antes de acusar escala absurda (`B06`).
    pub maior_lado_mm: f64,
    /// Menor lado mínimo da caixa P99 do bloco inteiro em mm (`B06`).
    pub menor_lado_mm: f64,
    /// Distância máxima do centro da caixa P99 à origem em mm (`B07`).
    pub longe_da_origem_mm: f64,
    /// Maior lado permitido para textura em pixels (`B11`).
    pub lado_max_px: u32,
    /// Tamanho máximo de textura codificada em bytes (`B11`).
    pub bytes_max_textura: u64,
    /// Lado alvo ao reduzir textura gigante em Q2 (`B11`).
    pub lado_reduzido_px: u32,
    /// Orçamento máximo de triângulos para bloco de decoração (`B12`).
    pub triangulos_max: u64,
    /// Profundidade máxima recomendada de hierarquia de nós (`B13`).
    pub profundidade_max: usize,
}

impl RegrasDeInspecao {
    /// Limites padrão do Axiordos Arq.
    pub fn padrao() -> Self {
        RegrasDeInspecao {
            versao: VERSAO_REGRAS_PADRAO,
            area_minima_mm2: 1e-4,
            solda_mm: 0.01,
            maior_lado_mm: 50_000.0,
            menor_lado_mm: 5.0,
            longe_da_origem_mm: 10_000_000.0,
            lado_max_px: 4_096,
            bytes_max_textura: 8 * 1024 * 1024,
            lado_reduzido_px: 2_048,
            triangulos_max: 150_000,
            profundidade_max: 64,
        }
    }
}

impl Default for RegrasDeInspecao {
    fn default() -> Self {
        Self::padrao()
    }
}

/// Examina uma cena importada (usando `cena.ocorrencias`) e devolve o [`Laudo`] determinístico.
pub fn inspecionar(cena: &Cena, regras: &RegrasDeInspecao) -> Laudo {
    inspecionar_com_ocorrencias(cena, &cena.ocorrencias, regras)
}

/// Examina uma cena importada com ocorrências explícitas dos leitores e devolve o [`Laudo`].
pub fn inspecionar_com_ocorrencias(
    cena: &Cena,
    ocorrencias: &[Ocorrencia],
    regras: &RegrasDeInspecao,
) -> Laudo {
    inspecionar_acompanhado(cena, ocorrencias, regras, &Acompanhamento::default())
}

/// Variante de [`inspecionar_com_ocorrencias`] com cancelamento e progresso via [`Acompanhamento`].
pub fn inspecionar_acompanhado(
    cena: &Cena,
    ocorrencias: &[Ocorrencia],
    regras: &RegrasDeInspecao,
    acomp: &Acompanhamento,
) -> Laudo {
    exame::executar_exame(cena, ocorrencias, regras, acomp)
}
