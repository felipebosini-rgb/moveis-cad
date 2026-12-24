//! Caderno de arquitetura automático (D7).
//!
//! Monta automaticamente o conjunto completo de vistas (plantas por pavimento, cortes AA/BB,
//! fachadas N/S/L/O, cobertura e situação), cotagem arquitetônica em três linhas externas
//! (8, 16 e 24 mm de papel), rótulos sem sobreposição, quadros em `AX-QUADRO` (áreas,
//! esquadrias e acabamentos), pranchas paginadas e verificação de pendências para exportação.
//!
//! Todas as rotinas geométricas e de planejamento são **puras e determinísticas**: a mesma
//! entrada produz sempre o mesmo plano e o mesmo desenho, sem relógio nem sorteio.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use modelo::{
    ApoioDoPonto, Bloco, COR_POR_CAMADA, Camada, Carimbo, Comodo, ConteudoDaPlanta,
    DefinicaoDeVista, Desenho2D, DirecaoCardeal, Documento2D, ESCALAS_NORMALIZADAS,
    ESPESSURA_POR_CAMADA, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_COTA,
    ETIQUETA_A_DEFINIR_NIVEL, ETIQUETA_A_DEFINIR_PATAMAR, ETIQUETA_A_DEFINIR_PE_DIREITO,
    ETIQUETA_A_DEFINIR_PEITORIL, Entidade2D, EscalaDaVista, EscopoDaVista, Etiqueta, Fase, Folha,
    Forma2D, FormatoDaPrancha, Id, IdQualquer, Janela, LadoDoOlhar, Linha, MargensDaPrancha,
    ModeloDoCarimbo, Nivel, Orientacao, Parede, Polilinha, PontoPlanta, Prancha, Projeto,
    Propriedades, SerieDePapel, Texto, TipoAbertura, TipoDaVista, Uuid, Vetor3D, VistaProjeto,
};
use serde::{Deserialize, Serialize};

use crate::penas::tabelas_prontas;
use crate::prancha::{
    CacheDeVistas, ExibicaoDaPrancha, IdentidadeDoProjeto, OpcoesDaPrancha, VersaoDoModelo,
    gerar_documentos_da_vista_com_etiquetas, incorporar_carimbo, montar_prancha,
};
use crate::saida::pdf::{ErroDoPdf, OpcoesDoPdf, PaginaDoPdf, SaidaDoPdf, gerar_pdf};
use crate::vistas::{
    EtiquetasDeComodo, LimitesDaVista, camadas, nivel_de_planta_da_parede, pontos_do_nivel,
};

mod carimbo;
mod logotipo;
pub use logotipo::{
    ImagemDoLogotipo, LADO_MAXIMO_DO_LOGOTIPO_PX, caixa_do_logotipo_no_papel, carregar_logotipo,
    imagens_do_logotipo, logotipo_e_do_escritorio, pode_decodificar, usa_carimbo_de_arquitetura,
};

use crate::prancha::carimbo::NOME_DO_BLOCO_ARQUITETURA;
use carimbo::{
    AlturaDoCarimbo, atualizar_campos_do_caderno, campos_do_caderno, modelo_do_carimbo,
    pacote_de_arquitetura, registro_do_caderno, registro_dos_campos,
};
pub use carimbo::{
    CAMPO_DO_CADERNO, CarimboPlanejado, DadosDoCarimboDoCaderno, fase_das_pranchas_do_caderno,
};

/// Etiqueta que identifica itens criados pelo gerador automático do caderno.
pub const ETIQUETA_GERADO: &str = "gerado pelo caderno";
/// Etiqueta que marca pranchas ou vistas modificadas manualmente pelo usuário (preservadas na
/// regeneração).
pub const ETIQUETA_EDITADO: &str = "editado";
/// Texto carimbado na prancha/rascunho quando há pendências em aberto.
pub const CARIMBO_PENDENCIA: &str = "CONFERIR";
/// Campo do carimbo que leva a fase (e o selo CONFERIR, quando há pendência).
pub const CAMPO_FASE_CADERNO: &str = "FASE";
/// Fase do carimbo quando não há pendência.
const FASE_PADRAO_CADERNO: &str = "Projeto Executivo";
/// Tamanho máximo da fase escolhida: o mesmo teto dos demais valores copiados para o carimbo.
const MAX_CARACTERES_DA_FASE: usize = carimbo::MAX_CARACTERES_DO_VALOR_DO_CARIMBO;

/// Nome da chave no `Carimbo::campos` que registra a origem da prancha.
pub const CAMPO_ORIGEM_CADERNO: &str = "ORIGEM_CADERNO";

/// Chave do `Carimbo::campos` que diz a etiqueta de cômodo da prancha do caderno: `planta` (nome,
/// área, nível e piso) ou `piso` (planta de piso). Ausente = `planta`.
pub const CAMPO_MODO_CADERNO: &str = "MODO_CADERNO";

/// Chave do `Carimbo::campos` que marca a prancha do caderno cuja vista não cabe nem na maior folha
/// na menor escala (R4): o valor é o nome da vista. Vira pendência, e a exportação final é recusada.
pub const CAMPO_NAO_CABE: &str = "NAO_CABE";

/// Chave do `Carimbo::campos` que vai junto de `NAO_CABE` quando a escala da vista é fixa (pedida nas
/// opções). Com ela, a pendência diz a folha e a escala escolhidas, não que a vista não cabe na maior folha
/// nem na menor escala (R15 da revisão do PR 144). Prancha sem a chave: o texto de antes.
pub const CAMPO_NAO_CABE_FIXA: &str = "NAO_CABE_FIXA";

/// Se a chave do carimbo é do caderno (a origem, o modo, a assinatura, o que não coube e o registro dos
/// campos que ele escreveu). Não se mostram nem se editam à mão: apagar uma delas muda o que o caderno
/// entende da prancha (a regeneração e a pendência de "não cabe"). R4 da revisão do PR 144.
pub fn e_campo_interno_do_caderno(etiqueta: &str) -> bool {
    matches!(
        etiqueta,
        CAMPO_ORIGEM_CADERNO
            | CAMPO_MODO_CADERNO
            | CAMPO_NAO_CABE
            | CAMPO_NAO_CABE_FIXA
            | CAMPO_ASSINATURA
            | CAMPO_DO_CADERNO
    )
}
const MODO_CADERNO_PLANTA: &str = "planta";
const MODO_CADERNO_PISO: &str = "piso";

/// Prancha do caderno: a que a geração escreveu (`ETIQUETA_GERADO`) e também a que a pessoa editou
/// depois (`ETIQUETA_EDITADO`), desde que ainda traga a impressão digital ou o modo do caderno (só a
/// geração escreve essas chaves). A edição troca só a origem; o modo das etiquetas e as pendências
/// continuam valendo (S1 e S2 da 2ª revisão do PR 142). Prancha feita à mão fica de fora.
pub fn e_prancha_do_caderno(carimbo: &Carimbo) -> bool {
    match carimbo.campos.get(CAMPO_ORIGEM_CADERNO).map(String::as_str) {
        Some(ETIQUETA_GERADO) => true,
        Some(ETIQUETA_EDITADO) => {
            carimbo.campos.contains_key(CAMPO_ASSINATURA)
                || carimbo.campos.contains_key(CAMPO_MODO_CADERNO)
        }
        _ => false,
    }
}

/// As etiquetas de cômodo que a prancha gerada pelo caderno leva. `None` se a prancha não é do
/// caderno: a planta dela segue a regra comum (ver `prancha::etiquetas_da_vista`).
pub fn etiquetas_da_prancha_do_caderno(prancha: &Prancha) -> Option<EtiquetasDeComodo> {
    if !e_prancha_do_caderno(&prancha.carimbo) {
        return None;
    }
    Some(
        match prancha
            .carimbo
            .campos
            .get(CAMPO_MODO_CADERNO)
            .map(String::as_str)
        {
            Some(MODO_CADERNO_PISO) => EtiquetasDeComodo::PisoDoCaderno,
            _ => EtiquetasDeComodo::Caderno,
        },
    )
}

fn texto_do_modo(etiquetas: EtiquetasDeComodo) -> &'static str {
    match etiquetas {
        EtiquetasDeComodo::Caderno
        | EtiquetasDeComodo::Ambiente
        | EtiquetasDeComodo::SoAmbienteSemComodo => MODO_CADERNO_PLANTA,
        EtiquetasDeComodo::PisoDoCaderno => MODO_CADERNO_PISO,
    }
}

/// Distâncias das três linhas externas de cotagem arquitetônica, em mm de papel.
pub const AFASTAMENTOS_COTAS_PAPEL_MM: [f64; 3] = [8.0, 16.0, 24.0];

// Etiquetas (altura mínima, anticolisão e interseção): ver `vistas::rotulos`.
pub use crate::vistas::rotulos::{
    ALTURA_MINIMA_ETIQUETA_PAPEL_MM, MAX_PASSOS_ROTULO, PASSO_ROTULO_PAPEL_MM, RotuloCandidato,
    RotuloPosicionado, caixa_girada, caixa_texto, caixas_de_obstaculos,
    posicionar_rotulos_com_obstaculos, posicionar_rotulos_sem_sobreposicao,
    verificar_sobreposicao_etiquetas, verificar_sobreposicao_textos,
};

// ---------------------------------------------------------------------------------------
// Opções e persistência (`<config>/AxiordosArq/caderno.json`)
// ---------------------------------------------------------------------------------------

/// Escalas do escritório por padrão (1:20 a 1:500), em denominadores.
pub const ESCALAS_DO_ESCRITORIO_PADRAO: [u32; 7] = [20, 25, 50, 75, 100, 200, 500];

/// Folhas do escritório por padrão: A3, A2, A1 e A0 em paisagem (da menor para a maior).
pub fn folhas_do_escritorio_padrao() -> Vec<FormatoDaPrancha> {
    [
        SerieDePapel::A3,
        SerieDePapel::A2,
        SerieDePapel::A1,
        SerieDePapel::A0,
    ]
    .into_iter()
    .map(|serie| FormatoDaPrancha::Normalizado {
        serie,
        orientacao: Orientacao::Paisagem,
    })
    .collect()
}

/// Fração da janela útil que a vista pode ocupar: 10 % de folga (D7, "com 10 % de folga").
pub const FOLGA_DA_ESCALA_AUTOMATICA: f64 = 0.9;

/// Regra de escala e folha do modo automático (D7). `EscalaPrimeiro` (padrão, decisão provisória
/// da revisão do PR 142): a escala primeiro, e a folha depois. `MenorFolhaPrimeiro`: a regra antiga
/// (a menor folha em que tudo cabe, e nela a maior escala que cabe), mantida para a troca ser fácil.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegraDeEscala {
    #[default]
    EscalaPrimeiro,
    MenorFolhaPrimeiro,
}

/// Faixa de escala automática de um tipo de vista, em denominadores da lista (S4 da 2ª revisão do
/// PR 142): `teto` é a maior escala que o automático usa (50 = 1:50) e `piso` a menor (100 = 1:100).
/// Dentro da faixa, a vista leva a maior escala que cabe na maior folha. Abaixo do piso só entra se
/// nem A0 comporta a vista nele, e aí sai um aviso.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaixaDeEscala {
    pub teto: u32,
    pub piso: u32,
}

/// Faixas do automático por tipo de vista. Padrões (decisão provisória do coordenador): planta,
/// corte, fachada e cobertura de 1:50 a 1:100; situação de 1:100 a 1:500. A planta de forro usa a
/// faixa da planta, e as vistas que não são desses tipos também. Plantas, cortes, fachadas, forro e
/// cobertura dividem uma escala só: a faixa delas é a interseção das faixas de cada uma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaixasDeEscala {
    pub planta: FaixaDeEscala,
    pub corte: FaixaDeEscala,
    pub fachada: FaixaDeEscala,
    pub cobertura: FaixaDeEscala,
    pub situacao: FaixaDeEscala,
}

impl Default for FaixasDeEscala {
    fn default() -> Self {
        let de_1_50_a_1_100 = FaixaDeEscala {
            teto: 50,
            piso: 100,
        };
        FaixasDeEscala {
            planta: de_1_50_a_1_100,
            corte: de_1_50_a_1_100,
            fachada: de_1_50_a_1_100,
            cobertura: de_1_50_a_1_100,
            situacao: FaixaDeEscala {
                teto: 100,
                piso: 500,
            },
        }
    }
}

impl FaixasDeEscala {
    /// A faixa que vale para uma vista do tipo `tipo`.
    fn da_vista(&self, tipo: &TipoDaVista) -> FaixaDeEscala {
        match tipo {
            TipoDaVista::Corte { .. } => self.corte,
            TipoDaVista::Fachada { .. } => self.fachada,
            TipoDaVista::Cobertura => self.cobertura,
            TipoDaVista::Situacao => self.situacao,
            _ => self.planta,
        }
    }
}

/// Escala de um tipo de vista no caderno: `Automatica` (a regra do D7 e as faixas) ou um denominador
/// fixo (`Fixa(50)` = 1:50). No arquivo, `"automatica"` ou o número.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscalaPedida {
    Automatica,
    Fixa(u32),
}

/// Folha de um tipo de vista: `Automatica` (a menor da lista em que a vista cabe) ou um formato fixo.
/// No arquivo, `"automatica"` ou o formato.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FolhaPedida {
    Automatica,
    Fixa(FormatoDaPrancha),
}

impl Serialize for EscalaPedida {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            EscalaPedida::Automatica => s.serialize_str("automatica"),
            EscalaPedida::Fixa(d) => s.serialize_u32(*d),
        }
    }
}

impl<'de> Deserialize<'de> for EscalaPedida {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let valor = serde_json::Value::deserialize(d)?;
        match &valor {
            serde_json::Value::String(texto) if texto == "automatica" => {
                Ok(EscalaPedida::Automatica)
            }
            serde_json::Value::Number(n) => n
                .as_u64()
                .and_then(|x| u32::try_from(x).ok())
                .filter(|x| EscalaDaVista::nova(*x).is_some())
                .map(EscalaPedida::Fixa)
                .ok_or_else(|| D::Error::custom("escala fora das normalizadas")),
            _ => Err(D::Error::custom(
                "escala: use \"automatica\" ou um denominador",
            )),
        }
    }
}

impl Serialize for FolhaPedida {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            FolhaPedida::Automatica => s.serialize_str("automatica"),
            FolhaPedida::Fixa(f) => f.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for FolhaPedida {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let valor = serde_json::Value::deserialize(d)?;
        if valor.as_str() == Some("automatica") {
            return Ok(FolhaPedida::Automatica);
        }
        serde_json::from_value::<FormatoDaPrancha>(valor)
            .map(FolhaPedida::Fixa)
            .map_err(|_| D::Error::custom("folha: use \"automatica\" ou um formato"))
    }
}

/// A configuração de um tipo de vista: a escala e a folha pedidas. O padrão é tudo automático.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigDaVista {
    pub escala: EscalaPedida,
    pub folha: FolhaPedida,
}

impl Default for ConfigDaVista {
    fn default() -> Self {
        ConfigDaVista {
            escala: EscalaPedida::Automatica,
            folha: FolhaPedida::Automatica,
        }
    }
}

impl ConfigDaVista {
    /// Escala com que a vista entra no plano antes da escolha: a fixa, ou `base` no automático.
    pub fn escala_inicial(&self, base: u32) -> u32 {
        match self.escala {
            EscalaPedida::Fixa(d) => d,
            EscalaPedida::Automatica => base,
        }
    }
}

/// Escala e folha de cada tipo de vista do caderno (PR 9b, item 1). Planta cobre as plantas de
/// layout, demolir e construir, piso, forro e pontos; corte, fachada, cobertura e situação são os
/// seus; elevação, as elevações dos cômodos molhados.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConfiguracaoDasVistas {
    pub planta: ConfigDaVista,
    pub corte: ConfigDaVista,
    pub fachada: ConfigDaVista,
    pub cobertura: ConfigDaVista,
    pub situacao: ConfigDaVista,
    pub elevacao: ConfigDaVista,
}

impl ConfiguracaoDasVistas {
    /// Se todos os tipos estão em automático (escala e folha). É o valor de `"automatico"` que o caderno.json
    /// grava para o programa de antes (R11 da revisão do PR 144).
    pub fn todas_automaticas(&self) -> bool {
        [
            self.planta,
            self.corte,
            self.fachada,
            self.cobertura,
            self.situacao,
            self.elevacao,
        ]
        .iter()
        .all(|c| c.escala == EscalaPedida::Automatica && c.folha == FolhaPedida::Automatica)
    }

    /// Todos os tipos com a mesma folha fixa, e a escala de cada tipo fixa (o modo manual de antes).
    pub fn todas_fixas(
        folha: FormatoDaPrancha,
        planta: u32,
        corte: u32,
        fachada: u32,
        cobertura: u32,
        situacao: u32,
    ) -> Self {
        let folha = FolhaPedida::Fixa(folha);
        let cfg = |d: u32| ConfigDaVista {
            escala: EscalaPedida::Fixa(d),
            folha,
        };
        ConfiguracaoDasVistas {
            planta: cfg(planta),
            corte: cfg(corte),
            fachada: cfg(fachada),
            cobertura: cfg(cobertura),
            situacao: cfg(situacao),
            elevacao: cfg(fachada),
        }
    }

    /// A configuração que vale para a vista `tipo`.
    pub fn de_tipo(&self, tipo: &TipoDaVista) -> ConfigDaVista {
        match tipo {
            TipoDaVista::Corte { .. } => self.corte,
            TipoDaVista::Fachada { .. } => self.fachada,
            TipoDaVista::Cobertura => self.cobertura,
            TipoDaVista::Situacao => self.situacao,
            TipoDaVista::Elevacao { .. } => self.elevacao,
            _ => self.planta,
        }
    }
}

/// Preferências de geração do caderno de arquitetura, salvas em
/// `<config>/AxiordosArq/caderno.json`. Cada tipo de vista tem a sua escala e a sua folha (ver
/// [`ConfiguracaoDasVistas`]); o padrão é tudo automático, pelas regras do D7 e pelas listas do
/// escritório.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpcoesDoCaderno {
    /// Escala e folha de cada tipo de vista.
    pub vistas: ConfiguracaoDasVistas,
    /// Lista de escalas do escritório (denominadores). Vazia = a padrão.
    pub escalas_do_escritorio: Vec<u32>,
    /// Lista de folhas do escritório. Vazia = a padrão.
    pub folhas_do_escritorio: Vec<FormatoDaPrancha>,
    /// Regra do modo automático (ver [`RegraDeEscala`]).
    pub regra_de_escala: RegraDeEscala,
    /// Faixas de escala do automático por tipo de vista (regra "escala primeiro"). Ausentes no
    /// arquivo: os padrões (ver [`FaixasDeEscala`]).
    pub faixas_de_escala: FaixasDeEscala,
    pub incluir_fachadas: bool,
    pub incluir_cobertura: bool,
    pub incluir_situacao: bool,
    pub incluir_quadros: bool,
    pub modo_rascunho: bool,
    /// Cômodos molhados (D7 item 6): ganham uma elevação por parede. Vale o nome do cômodo ou o do
    /// ambiente, sem diferenciar maiúsculas e acentos, por palavra inteira (ver [`e_comodo_molhado`]).
    /// Ausente no arquivo: a lista padrão.
    pub comodos_molhados: Vec<String>,
    /// A fase do projeto que o carimbo de cada prancha leva (`FASE`): texto livre, com sugestões na
    /// tela (Estudo preliminar, Anteprojeto, Projeto legal, Projeto executivo). Ausente no arquivo:
    /// "Projeto Executivo".
    pub fase: String,
    /// Avisos de quando o arquivo foi lido (não são gravados). A geração os leva ao plano.
    #[serde(skip)]
    pub avisos_de_carga: Vec<String>,
}

/// Os cômodos molhados do padrão (D7 item 6).
pub fn comodos_molhados_padrao() -> Vec<String> {
    ["Cozinha", "Banheiro", "Lavanderia", "Área de serviço"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

impl Default for OpcoesDoCaderno {
    fn default() -> Self {
        OpcoesDoCaderno {
            vistas: ConfiguracaoDasVistas::default(),
            escalas_do_escritorio: ESCALAS_DO_ESCRITORIO_PADRAO.to_vec(),
            folhas_do_escritorio: folhas_do_escritorio_padrao(),
            regra_de_escala: RegraDeEscala::EscalaPrimeiro,
            faixas_de_escala: FaixasDeEscala::default(),
            incluir_fachadas: true,
            incluir_cobertura: true,
            incluir_situacao: true,
            incluir_quadros: true,
            modo_rascunho: false,
            comodos_molhados: comodos_molhados_padrao(),
            fase: FASE_PADRAO_CADERNO.to_owned(),
            avisos_de_carga: Vec::new(),
        }
    }
}

/// Caminho padrão do arquivo de opções do caderno dentro do diretório de configuração do usuário.
pub fn caminho_padrao(dir_config: &Path) -> PathBuf {
    dir_config.join("AxiordosArq").join("caderno.json")
}

/// Lê campo a campo as opções que estão no arquivo. Um campo que não lê vira aviso e fica no padrão;
/// os que não existem no arquivo também ficam no padrão.
macro_rules! ler_campos_do_caderno {
    ($objeto:expr, $opcoes:expr, $avisos:expr, $($campo:ident),+ $(,)?) => {
        $(
            if let Some(valor) = $objeto.get(stringify!($campo)) {
                match serde_json::from_value(valor.clone()) {
                    Ok(lido) => $opcoes.$campo = lido,
                    Err(e) => $avisos.push(format!(
                        "O campo \"{}\" do caderno.json é inválido ({e}): voltou ao padrão.",
                        stringify!($campo)
                    )),
                }
            }
        )+
    };
}

/// A fase que vai ao carimbo de cada prancha: sem caracteres de controle nem espaço nas pontas, no
/// teto de [`MAX_CARACTERES_DA_FASE`]; vazia vale a padrão ("Projeto Executivo").
pub fn normalizar_fase(texto: &str) -> String {
    let limpa: String = texto.chars().filter(|c| !c.is_control()).collect();
    let cortada: String = limpa.trim().chars().take(MAX_CARACTERES_DA_FASE).collect();
    let cortada = cortada.trim();
    if cortada.is_empty() {
        FASE_PADRAO_CADERNO.to_owned()
    } else {
        cortada.to_owned()
    }
}

/// Carrega as opções do caderno a partir de um arquivo JSON. Se o arquivo não existir, devolve
/// [`OpcoesDoCaderno::default()`].
///
/// Lê campo a campo (T5 da 3ª revisão do PR 142): um campo inválido, uma faixa de escala incompleta
/// ou inválida e uma lista de escalas sem escala dentro de uma faixa voltam ao padrão, com aviso em
/// `avisos_de_carga`, e os demais campos ficam. Só dá erro o JSON mal formado ou um arquivo que não
/// é um objeto.
pub fn carregar_opcoes(caminho: &Path) -> Result<OpcoesDoCaderno, String> {
    if !caminho.exists() {
        return Ok(OpcoesDoCaderno::default());
    }
    let texto = std::fs::read_to_string(caminho)
        .map_err(|e| format!("Não foi possível ler opções do caderno: {e}"))?;
    let valor: serde_json::Value = serde_json::from_str(&texto)
        .map_err(|e| format!("JSON inválido em opções do caderno: {e}"))?;
    let Some(objeto) = valor.as_object() else {
        return Err("JSON inválido em opções do caderno: o arquivo não é um objeto.".to_owned());
    };
    let mut opcoes = OpcoesDoCaderno::default();
    let mut avisos = Vec::new();
    // Escala e folha por tipo de vista: o campo "vistas" (formato atual). Sem ele, o arquivo de antes:
    // "automatico": false é o manual (tudo fixo, com as escalas e a folha do arquivo); "automatico": true é o
    // automático. Sem o campo "automatico" também é o manual de antes, com aviso (R14).
    match objeto.get("vistas") {
        Some(valor) => opcoes.vistas = ler_vistas(valor, &mut avisos),
        None => match objeto.get("automatico") {
            Some(valor) => match valor.as_bool() {
                Some(false) => opcoes.vistas = ler_vistas_de_antes(objeto, &mut avisos),
                Some(true) => {}
                None => avisos.push(
                    "O campo \"automatico\" do caderno.json é inválido: voltou ao padrão (automático)."
                        .to_owned(),
                ),
            },
            None => {
                opcoes.vistas = ler_vistas_de_antes(objeto, &mut avisos);
                avisos.push(
                    "O caderno.json não tem \"vistas\" nem \"automatico\" (arquivo de versão anterior): a escala e a folha ficaram fixas, com as do arquivo. Para a escala e a folha automáticas, use \"vistas\" com \"automatica\"."
                        .to_owned(),
                );
            }
        },
    }
    ler_campos_do_caderno!(
        objeto,
        opcoes,
        avisos,
        escalas_do_escritorio,
        folhas_do_escritorio,
        regra_de_escala,
        incluir_fachadas,
        incluir_cobertura,
        incluir_situacao,
        incluir_quadros,
        modo_rascunho,
        comodos_molhados,
        fase,
    );
    // A fase vai para o carimbo de cada prancha: vazia, com controle ou grande demais volta ao padrão.
    opcoes.fase = opcoes.fase.trim().to_owned();
    if opcoes.fase.is_empty()
        || opcoes.fase.chars().count() > MAX_CARACTERES_DA_FASE
        || opcoes.fase.chars().any(char::is_control)
    {
        avisos.push(
            "A fase do caderno.json está vazia, tem caracteres de controle ou é grande demais: voltou ao padrão (Projeto Executivo)."
                .to_owned(),
        );
        opcoes.fase = FASE_PADRAO_CADERNO.to_owned();
    }
    if let Some(faixas) = objeto.get("faixas_de_escala") {
        opcoes.faixas_de_escala = ler_faixas_de_escala(faixas, &mut avisos);
    }
    // A lista do escritório é a mesma para todas as vistas: precisa ter escala dentro de cada faixa
    // do automático (a da planta, a do corte, a da fachada, a da cobertura e a da situação).
    let lista_lida: Option<Vec<u32>> = objeto
        .get("escalas_do_escritorio")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    if let Some(lista) = lista_lida {
        let escalas: Vec<u32> = lista
            .into_iter()
            .filter(|d| EscalaDaVista::nova(*d).is_some())
            .collect();
        let f = opcoes.faixas_de_escala;
        let faixas = [
            ("planta", f.planta),
            ("corte", f.corte),
            ("fachada", f.fachada),
            ("cobertura", f.cobertura),
            ("situação", f.situacao),
        ];
        let sem_escala = faixas
            .iter()
            .find(|(_, g)| !escalas.iter().any(|&d| g.teto <= d && d <= g.piso));
        if let Some((nome, g)) = sem_escala.filter(|_| !escalas.is_empty()) {
            avisos.push(format!(
                "A lista de escalas do escritório ({escalas:?}) não tem escala dentro da faixa de {nome} (de 1:{} a 1:{}) do caderno.json: voltou à lista padrão.",
                g.teto, g.piso
            ));
            opcoes.escalas_do_escritorio = ESCALAS_DO_ESCRITORIO_PADRAO.to_vec();
        }
    }
    opcoes.avisos_de_carga = avisos;
    Ok(opcoes)
}

/// Lê a escala e a folha de cada tipo de vista (`"vistas"`). Campo que não lê volta ao automático, com
/// aviso; os demais ficam (como o T5).
fn ler_vistas(valor: &serde_json::Value, avisos: &mut Vec<String>) -> ConfiguracaoDasVistas {
    let Some(objeto) = valor.as_object() else {
        avisos.push(
            "O campo \"vistas\" do caderno.json não é um objeto: voltou ao padrão (tudo automático)."
                .to_owned(),
        );
        return ConfiguracaoDasVistas::default();
    };
    ConfiguracaoDasVistas {
        planta: ler_config_da_vista(objeto, "planta", avisos),
        corte: ler_config_da_vista(objeto, "corte", avisos),
        fachada: ler_config_da_vista(objeto, "fachada", avisos),
        cobertura: ler_config_da_vista(objeto, "cobertura", avisos),
        situacao: ler_config_da_vista(objeto, "situacao", avisos),
        elevacao: ler_config_da_vista(objeto, "elevacao", avisos),
    }
}

/// Lê a escala e a folha de um tipo de vista (`"escala"` e `"folha"`). Campo inválido: automático, com aviso.
fn ler_config_da_vista(
    objeto: &serde_json::Map<String, serde_json::Value>,
    nome: &str,
    avisos: &mut Vec<String>,
) -> ConfigDaVista {
    let mut cfg = ConfigDaVista::default();
    let Some(campos) = objeto.get(nome) else {
        return cfg;
    };
    let Some(campos) = campos.as_object() else {
        avisos.push(format!(
            "A configuração da vista \"{nome}\" no caderno.json não é um objeto: voltou ao automático."
        ));
        return cfg;
    };
    if let Some(valor) = campos.get("escala") {
        match serde_json::from_value::<EscalaPedida>(valor.clone()) {
            Ok(escala) => cfg.escala = escala,
            Err(e) => avisos.push(format!(
                "A escala de \"{nome}\" no caderno.json é inválida ({e}): voltou a automática."
            )),
        }
    }
    if let Some(valor) = campos.get("folha") {
        match serde_json::from_value::<FolhaPedida>(valor.clone()) {
            Ok(folha) => cfg.folha = folha,
            Err(e) => avisos.push(format!(
                "A folha de \"{nome}\" no caderno.json é inválida ({e}): voltou a automática."
            )),
        }
    }
    cfg
}

/// O manual de antes (`"automatico": false`, ou sem o campo): todos os tipos com a folha `"formato"` e
/// as escalas `"escala_planta"`, `"escala_corte"`, `"escala_fachada"`, `"escala_cobertura"` e
/// `"escala_situacao"` do arquivo, fixas. A elevação segue a fachada, como era. Campo inválido volta
/// ao padrão de antes, com aviso.
fn ler_vistas_de_antes(
    objeto: &serde_json::Map<String, serde_json::Value>,
    avisos: &mut Vec<String>,
) -> ConfiguracaoDasVistas {
    let formato = match objeto.get("formato") {
        None => FormatoDaPrancha::A3_PAISAGEM,
        Some(valor) => serde_json::from_value(valor.clone()).unwrap_or_else(|e| {
            avisos.push(format!(
                "O campo \"formato\" do caderno.json é inválido ({e}): voltou ao padrão."
            ));
            FormatoDaPrancha::A3_PAISAGEM
        }),
    };
    let escala = |campo: &str, padrao: u32, avisos: &mut Vec<String>| -> u32 {
        match objeto.get(campo) {
            None => padrao,
            Some(valor) => valor
                .as_u64()
                .and_then(|d| u32::try_from(d).ok())
                .filter(|d| EscalaDaVista::nova(*d).is_some())
                .unwrap_or_else(|| {
                    avisos.push(format!(
                        "O campo \"{campo}\" do caderno.json é inválido: voltou ao padrão (1:{padrao})."
                    ));
                    padrao
                }),
        }
    };
    let planta = escala("escala_planta", 50, avisos);
    let corte = escala("escala_corte", 50, avisos);
    let fachada = escala("escala_fachada", 50, avisos);
    let cobertura = escala("escala_cobertura", 100, avisos);
    let situacao = escala("escala_situacao", 200, avisos);
    ConfiguracaoDasVistas::todas_fixas(formato, planta, corte, fachada, cobertura, situacao)
}

/// Lê as faixas de escala por tipo de vista. Uma faixa que não lê, ou com teto acima do piso, volta
/// ao padrão dela, com aviso. As faixas que leem bem ficam.
fn ler_faixas_de_escala(valor: &serde_json::Value, avisos: &mut Vec<String>) -> FaixasDeEscala {
    let padrao = FaixasDeEscala::default();
    let Some(objeto) = valor.as_object() else {
        avisos.push(
            "O campo \"faixas_de_escala\" do caderno.json não é um objeto: voltou aos padrões."
                .to_owned(),
        );
        return padrao;
    };
    FaixasDeEscala {
        planta: ler_faixa(objeto, "planta", padrao.planta, avisos),
        corte: ler_faixa(objeto, "corte", padrao.corte, avisos),
        fachada: ler_faixa(objeto, "fachada", padrao.fachada, avisos),
        cobertura: ler_faixa(objeto, "cobertura", padrao.cobertura, avisos),
        situacao: ler_faixa(objeto, "situacao", padrao.situacao, avisos),
    }
}

/// Lê uma faixa (`teto` e `piso`). Um campo que falta ou não é um denominador válido vem do padrão,
/// com aviso; uma faixa com teto acima do piso volta inteira ao padrão, com aviso.
fn ler_faixa(
    objeto: &serde_json::Map<String, serde_json::Value>,
    nome: &str,
    padrao: FaixaDeEscala,
    avisos: &mut Vec<String>,
) -> FaixaDeEscala {
    let Some(faixa) = objeto.get(nome) else {
        return padrao;
    };
    let Some(campos) = faixa.as_object() else {
        avisos.push(format!(
            "A faixa de escala da {nome} no caderno.json não é um objeto: voltou ao padrão (de 1:{} a 1:{}).",
            padrao.teto, padrao.piso
        ));
        return padrao;
    };
    let mut ler = |campo: &str, de_padrao: u32| -> u32 {
        let lido = campos
            .get(campo)
            .and_then(|v| v.as_u64())
            .and_then(|d| u32::try_from(d).ok())
            .filter(|d| *d >= 1);
        lido.unwrap_or_else(|| {
            avisos.push(format!(
                "O {campo} da faixa de escala da {nome} no caderno.json falta ou é inválido: usa 1:{de_padrao}."
            ));
            de_padrao
        })
    };
    let teto = ler("teto", padrao.teto);
    let piso = ler("piso", padrao.piso);
    if teto > piso {
        avisos.push(format!(
            "A faixa de escala da {nome} no caderno.json tem o teto (1:{teto}) maior que o piso (1:{piso}): voltou ao padrão (de 1:{} a 1:{}).",
            padrao.teto, padrao.piso
        ));
        return padrao;
    }
    FaixaDeEscala { teto, piso }
}

/// Salva as opções do caderno em formato JSON legível, criando os diretórios pais se necessário.
pub fn salvar_opcoes(caminho: &Path, opcoes: &OpcoesDoCaderno) -> Result<(), String> {
    if let Some(pai) = caminho.parent() {
        std::fs::create_dir_all(pai)
            .map_err(|e| format!("Não foi possível criar pasta de configuração: {e}"))?;
    }
    let mut valor = serde_json::to_value(opcoes)
        .map_err(|e| format!("Falha ao serializar opções do caderno: {e}"))?;
    // R11 (revisão do PR 144): o programa de antes lê "automatico" (true é o automático; sem o campo, ele
    // toma o caderno por manual, A3 e 1:50). Grava o valor que ele entende: true quando tudo é automático.
    // O programa de antes não lê "vistas", então com uma escala fixa ele usa as dele (ver docs/cad2d-rastreio.md).
    if let Some(objeto) = valor.as_object_mut() {
        objeto.insert(
            "automatico".to_owned(),
            serde_json::Value::Bool(opcoes.vistas.todas_automaticas()),
        );
    }
    let json = serde_json::to_string_pretty(&valor)
        .map_err(|e| format!("Falha ao serializar opções do caderno: {e}"))?;
    std::fs::write(caminho, json)
        .map_err(|e| format!("Não foi possível gravar opções do caderno: {e}"))
}

// ---------------------------------------------------------------------------------------
// Pendências e bloqueio do PDF final
// ---------------------------------------------------------------------------------------

/// Classificação de uma pendência do caderno.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoDePendencia {
    /// Valor preenchido a partir de padrão do perfil do escritório, ainda não confirmado.
    ValorDoPerfil,
    /// Campo obrigatório em branco ou `None` (ex.: caimento de água, altura de ponto, acabamento).
    CampoVazio,
    /// Item importado ou gerado marcado como dúvida / não conferido pelo usuário.
    ItemNaoConferido,
    /// Vista do caderno que não cabe nem na maior folha, na menor escala: a prancha sairia cortada.
    VistaNaoCabe,
}

/// Uma pendência aberta no projeto que impede a emissão do PDF final (mas permite rascunho com
/// carimbo `"CONFERIR"`). Diz o objeto, o campo, o motivo e a prancha onde o valor aparece.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pendencia {
    pub tipo: TipoDePendencia,
    pub objeto: Option<IdQualquer>,
    pub campo: String,
    pub descricao: String,
    /// Por que a pendência existe: o padrão do perfil sem confirmação,
    /// o campo em branco que um quadro precisa, o caimento não definido, o contorno côncavo.
    pub motivo: String,
    /// Onde o valor aparece no caderno: os nomes das pranchas do plano do caderno.
    pub prancha: String,
}

const MOTIVO_PERFIL: &str = "valor do padrão do perfil, ainda não confirmado";
const MOTIVO_QUADRO: &str = "campo em branco que o quadro precisa";
const MOTIVO_CAIMENTO: &str = "caimento da água não definido";
const MOTIVO_CONCAVO: &str = "contorno côncavo: o telhado precisa de conferência";
const MOTIVO_CONFERIR: &str = "marcado para conferência";

const PRANCHA_CORTES: &str = "Corte AA, Corte BB";
const PRANCHA_QUADROS: &str = "Quadros";
const PRANCHA_COBERTURA: &str = "Planta de Cobertura, Corte AA, Corte BB";

/// Uma pendência do objeto, com o campo, o motivo, a prancha e a descrição.
fn pendencia(
    tipo: TipoDePendencia,
    objeto: IdQualquer,
    campo: &str,
    motivo: &str,
    prancha: impl Into<String>,
    descricao: impl Into<String>,
) -> Pendencia {
    Pendencia {
        tipo,
        objeto: Some(objeto),
        campo: campo.to_owned(),
        descricao: descricao.into(),
        motivo: motivo.to_owned(),
        prancha: prancha.into(),
    }
}

/// Nome do nível, ou "sem nível" se ele não existe no projeto.
fn nome_do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> String {
    projeto
        .obter(nivel)
        .map_or_else(|| "sem nível".to_owned(), |n| n.nome.clone())
}

/// Nome da prancha da planta de um nível, como o `gerar` a nomeia: "Planta - {nível}", e "Planta
/// Baixa" quando o projeto não tem nível (R7 da revisão do PR 143).
fn prancha_da_planta(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> String {
    match nivel {
        Some(n) if projeto.niveis().iter().next().is_some() => {
            format!("Planta - {}", nome_do_nivel(projeto, n))
        }
        _ => "Planta Baixa".to_owned(),
    }
}

/// Nome da prancha dos pontos de um nível, como o `gerar` a nomeia: "Pontos - {nível}", e "Pontos"
/// sem nível. Quando o nível não tem prancha de pontos, cita a planta do nível (S4 da revisão 2 do PR
/// 143: a pendência do ponto aponta para a prancha em que ele aparece, e não para uma planta sem
/// nome real).
fn prancha_dos_pontos(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> String {
    if projeto.niveis().iter().next().is_none() {
        return "Pontos".to_owned();
    }
    match nivel.filter(|n| projeto.obter(*n).is_some()) {
        Some(n) => format!("Pontos - {}", nome_do_nivel(projeto, n)),
        None => prancha_da_planta(projeto, nivel),
    }
}

/// O campo `prancha` das pendências diz só as pranchas que o plano tem, pelo nome (R7 da revisão do
/// PR 143): tira o que o plano não gera (cobertura desligada, quadros desligados). Se nenhuma sobrar,
/// fica como estava.
fn pendencias_nas_pranchas_do_plano(
    pendencias: Vec<Pendencia>,
    pranchas: &[PranchaPlanejada],
) -> Vec<Pendencia> {
    let nomes: HashSet<&str> = pranchas.iter().map(|p| p.nome.as_str()).collect();
    pendencias
        .into_iter()
        .map(|mut p| {
            let reais: Vec<&str> = p
                .prancha
                .split(", ")
                .filter(|trecho| nomes.contains(trecho))
                .collect();
            if !reais.is_empty() {
                p.prancha = reais.join(", ");
            }
            p
        })
        .collect()
}

/// Percorre o projeto e devolve a lista determinística de pendências em aberto.
pub fn pendencias(projeto: &Projeto) -> Vec<Pendencia> {
    let mut lista = Vec::new();

    // Mapa de etiquetas especiais (valor do perfil, dúvida, a conferir). A marca "Reconhecido do DWG"
    // é só de origem: não gera pendência (decisão do Felipe, 16/12).
    let mut et_perfil: Vec<Id<Etiqueta>> = Vec::new();
    let mut et_conferir: Vec<Id<Etiqueta>> = Vec::new();
    for (id, et) in projeto.etiquetas().iter() {
        let nome = et.nome.trim().to_ascii_lowercase();
        if nome.contains("perfil") {
            et_perfil.push(id);
        } else if nome.contains("conferir") || nome.contains("duvida") || nome.contains("dúvida") {
            et_conferir.push(id);
        }
    }
    let marcado =
        |etiquetas: &[Id<Etiqueta>], de: &[Id<Etiqueta>]| etiquetas.iter().any(|e| de.contains(e));

    // 1. Coberturas: contorno côncavo, águas sem caimento e valores do perfil.
    let mut coberturas: Vec<_> = projeto.coberturas().iter().collect();
    coberturas.sort_by_key(|(id, _)| *id);
    for (indice, (id, cob)) in coberturas.into_iter().enumerate() {
        let obj = IdQualquer::de(id);
        // S1 ou S6: telhado sem esqueleto reto sai plano nas vistas, no 3D e no IFC: precisa conferir.
        if cob.telhado_sem_esqueleto() {
            let motivo_do_telhado = if cob.contorno_nao_convexo_com_varias_aguas() {
                "contorno não convexo com várias águas, conferir"
            } else {
                "beira de uma água cortando o contorno, conferir"
            };
            lista.push(pendencia(
                TipoDePendencia::ItemNaoConferido,
                obj,
                "contorno",
                MOTIVO_CONCAVO,
                PRANCHA_COBERTURA,
                format!("Cobertura {}: {motivo_do_telhado}", indice + 1),
            ));
        } else if cob.aguas.len() < 2 && !modelo::poligono_convexo(&cob.contorno) {
            lista.push(pendencia(
                TipoDePendencia::ItemNaoConferido,
                obj,
                "contorno",
                MOTIVO_CONCAVO,
                PRANCHA_COBERTURA,
                format!(
                    "Cobertura {}: contorno côncavo, conferir o caimento e o desenho da água",
                    indice + 1
                ),
            ));
        }
        for (i, agua) in cob.aguas.iter().enumerate() {
            if agua.caimento.is_none() {
                lista.push(pendencia(
                    TipoDePendencia::CampoVazio,
                    obj,
                    &format!("aguas[{i}].caimento"),
                    MOTIVO_CAIMENTO,
                    PRANCHA_COBERTURA,
                    format!(
                        "Cobertura: água {} está sem caimento definido (A DEFINIR).",
                        i + 1
                    ),
                ));
            }
        }
        if marcado(&cob.etiquetas, &et_perfil) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "cobertura",
                MOTIVO_PERFIL,
                PRANCHA_COBERTURA,
                "Cobertura usa valores padrão do perfil e precisa de confirmação.",
            ));
        }
        if marcado(&cob.etiquetas, &et_conferir) {
            lista.push(pendencia(
                TipoDePendencia::ItemNaoConferido,
                obj,
                "cobertura",
                MOTIVO_CONFERIR,
                PRANCHA_COBERTURA,
                "Cobertura marcada para conferência.",
            ));
        }
    }

    // 2. Pontos de instalação: altura em branco, e os valores do perfil e de conferência.
    let mut pontos: Vec<_> = projeto.pontos().iter().collect();
    pontos.sort_by_key(|(id, _)| *id);
    for (id, pt) in pontos {
        let obj = IdQualquer::de(id);
        let nivel = match pt.apoio {
            ApoioDoPonto::Parede { parede, .. } => projeto
                .obter(parede)
                .and_then(|p| nivel_de_planta_da_parede(projeto, p)),
            ApoioDoPonto::Forro { comodo, .. } | ApoioDoPonto::Piso { comodo, .. } => {
                projeto.obter(comodo).map(|c| c.nivel)
            }
        };
        let prancha = prancha_dos_pontos(projeto, nivel);
        if pt.altura.is_none() {
            lista.push(pendencia(
                TipoDePendencia::CampoVazio,
                obj,
                "altura",
                "altura da instalação em branco (A DEFINIR)",
                prancha.clone(),
                format!(
                    "Ponto {} ({}) está sem altura definida (A DEFINIR).",
                    pt.tipo.nome(),
                    if pt.observacao.is_empty() {
                        "sem observação"
                    } else {
                        &pt.observacao
                    }
                ),
            ));
        }
        if marcado(&pt.etiquetas, &et_perfil) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "ponto",
                MOTIVO_PERFIL,
                prancha.clone(),
                "Ponto usa valor padrão do perfil.",
            ));
        }
        if marcado(&pt.etiquetas, &et_conferir) {
            lista.push(pendencia(
                TipoDePendencia::ItemNaoConferido,
                obj,
                "ponto",
                MOTIVO_CONFERIR,
                prancha.clone(),
                "Ponto marcado para conferência.",
            ));
        }
    }

    // 3. Pisos e forros sem acabamento descrito (o quadro de acabamentos escreve "A DEFINIR").
    let nivel_do_comodo = |id_c: Id<Comodo>| -> String {
        projeto.obter(id_c).map_or_else(
            || "sem nível".to_owned(),
            |c| nome_do_nivel(projeto, c.nivel),
        )
    };
    let mut pisos: Vec<_> = projeto.pisos().iter().collect();
    pisos.sort_by_key(|(id, _)| *id);
    for (id, piso) in pisos {
        let prancha = format!(
            "{PRANCHA_QUADROS}, Planta de piso - {}",
            nivel_do_comodo(piso.comodo)
        );
        if piso.acabamento.trim().is_empty() {
            lista.push(pendencia(
                TipoDePendencia::CampoVazio,
                IdQualquer::de(id),
                "acabamento",
                MOTIVO_QUADRO,
                prancha.clone(),
                "Piso está sem descrição de acabamento (A DEFINIR).",
            ));
        }
    }
    let mut forros: Vec<_> = projeto.forros().iter().collect();
    forros.sort_by_key(|(id, _)| *id);
    for (id, forro) in forros {
        let prancha = format!(
            "{PRANCHA_QUADROS}, Forro - {}",
            nivel_do_comodo(forro.comodo)
        );
        if forro.acabamento.trim().is_empty() {
            lista.push(pendencia(
                TipoDePendencia::CampoVazio,
                IdQualquer::de(id),
                "acabamento",
                MOTIVO_QUADRO,
                prancha.clone(),
                "Forro está sem descrição de acabamento (A DEFINIR).",
            ));
        }
    }

    // 3b. A10: cômodo sem piso (ou forro) cadastrado. O quadro de acabamentos mostra "A DEFINIR" nesse
    // caso, então a pendência também precisa existir.
    let mut comodos: Vec<_> = projeto.comodos().iter().collect();
    comodos.sort_by_key(|(id, _)| *id);
    for (id_c, c) in comodos {
        let obj = IdQualquer::de(id_c);
        if !projeto.pisos().iter().any(|(_, p)| p.comodo == id_c) {
            lista.push(pendencia(
                TipoDePendencia::CampoVazio,
                obj,
                "piso",
                MOTIVO_QUADRO,
                format!(
                    "{PRANCHA_QUADROS}, Planta de piso - {}",
                    nivel_do_comodo(id_c)
                ),
                format!("Cômodo {}: sem piso cadastrado (A DEFINIR).", c.nome),
            ));
        }
        if !projeto.forros().iter().any(|(_, f)| f.comodo == id_c) {
            lista.push(pendencia(
                TipoDePendencia::CampoVazio,
                obj,
                "forro",
                MOTIVO_QUADRO,
                format!("{PRANCHA_QUADROS}, Forro - {}", nivel_do_comodo(id_c)),
                format!("Cômodo {}: sem forro cadastrado (A DEFINIR).", c.nome),
            ));
        }
    }

    // 4. Paredes, aberturas: altura e peitoril do perfil, e as marcas do perfil e de conferência.
    for (id, p) in projeto.paredes().iter() {
        let obj = IdQualquer::de(id);
        let prancha_parede = prancha_da_planta(projeto, nivel_de_planta_da_parede(projeto, p));
        if projeto.campo_a_definir(&p.etiquetas, ETIQUETA_A_DEFINIR_ALTURA) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "altura",
                MOTIVO_PERFIL,
                PRANCHA_CORTES,
                "Altura da parede vem do padrão do perfil (A DEFINIR).",
            ));
        }
        if marcado(&p.etiquetas, &et_perfil) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "parede",
                MOTIVO_PERFIL,
                prancha_parede.clone(),
                "Parede com dimensão vinda do perfil do escritório.",
            ));
        }
        if marcado(&p.etiquetas, &et_conferir) {
            lista.push(pendencia(
                TipoDePendencia::ItemNaoConferido,
                obj,
                "parede",
                MOTIVO_CONFERIR,
                prancha_parede.clone(),
                "Parede marcada como dúvida / a conferir.",
            ));
        }
    }
    for (id, ab) in projeto.aberturas().iter() {
        let obj = IdQualquer::de(id);
        let prancha = format!("{PRANCHA_CORTES}, {PRANCHA_QUADROS}");
        if projeto.campo_a_definir(&ab.etiquetas, ETIQUETA_A_DEFINIR_ALTURA) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "altura",
                MOTIVO_PERFIL,
                prancha.clone(),
                "Altura da abertura vem do padrão do perfil (A DEFINIR).",
            ));
        }
        if projeto.campo_a_definir(&ab.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "peitoril",
                MOTIVO_PERFIL,
                prancha.clone(),
                "Peitoril da abertura vem do padrão do perfil (A DEFINIR).",
            ));
        }
        if marcado(&ab.etiquetas, &et_perfil) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "abertura",
                MOTIVO_PERFIL,
                PRANCHA_QUADROS,
                "Abertura com medida vinda do perfil do escritório.",
            ));
        }
        if marcado(&ab.etiquetas, &et_conferir) {
            lista.push(pendencia(
                TipoDePendencia::ItemNaoConferido,
                obj,
                "abertura",
                MOTIVO_CONFERIR,
                PRANCHA_QUADROS,
                "Abertura marcada como dúvida / a conferir.",
            ));
        }
        // Folha e folhas do quadro de esquadrias saem do detalhe da abertura. Sem ele, a coluna fica em
        // branco, SEM pendência (P2 da revisão do PR 143): o programa ainda não tem tela para preencher
        // o detalhe, e a pendência travaria o PDF final para sempre. Igual ao material (S2).
    }

    // 5. Níveis com cota ou pé-direito vindos do padrão do perfil (B8: a cota também conta).
    for (id, nivel) in projeto.niveis().iter() {
        let obj = IdQualquer::de(id);
        if projeto.campo_a_definir(&nivel.etiquetas, ETIQUETA_A_DEFINIR_COTA) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "cota",
                MOTIVO_PERFIL,
                PRANCHA_CORTES,
                "Cota do nível vem do padrão do perfil (A DEFINIR).",
            ));
        }
        if projeto.campo_a_definir(&nivel.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "pe_direito",
                MOTIVO_PERFIL,
                PRANCHA_CORTES,
                "Pé-direito do nível vem do padrão do perfil (A DEFINIR).",
            ));
        }
    }

    // 6. Escadas com nível de chegada ou patamar vindos do padrão do perfil (B8).
    for (id, escada) in projeto.escadas().iter() {
        let obj = IdQualquer::de(id);
        let prancha = format!(
            "{}, {}",
            prancha_da_planta(projeto, Some(escada.nivel_saida)),
            prancha_da_planta(projeto, Some(escada.nivel_chegada))
        );
        if projeto.campo_a_definir(&escada.etiquetas, ETIQUETA_A_DEFINIR_NIVEL) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "nivel",
                MOTIVO_PERFIL,
                prancha.clone(),
                "Nível de chegada da escada vem do padrão do perfil (A DEFINIR).",
            ));
        }
        if projeto.campo_a_definir(&escada.etiquetas, ETIQUETA_A_DEFINIR_PATAMAR) {
            lista.push(pendencia(
                TipoDePendencia::ValorDoPerfil,
                obj,
                "patamar",
                MOTIVO_PERFIL,
                prancha.clone(),
                "Patamar da escada vem do padrão do perfil (A DEFINIR).",
            ));
        }
    }

    // R4: prancha do caderno com vista que não cabe (marcada pela geração) é pendência. T6: numa
    // prancha editada pela pessoa, a marca pode estar velha (a vista mudou de conteúdo, de escala
    // ou a folha mudou), então a conta é refeita com o conteúdo atual.
    for (id, prancha_obj) in projeto.pranchas().iter() {
        let caderno = e_prancha_do_caderno(&prancha_obj.carimbo);
        if let (true, Some(vista)) = (caderno, prancha_obj.carimbo.campos.get(CAMPO_NAO_CABE)) {
            let editada = prancha_obj
                .carimbo
                .campos
                .get(CAMPO_ORIGEM_CADERNO)
                .map(String::as_str)
                == Some(ETIQUETA_EDITADO);
            // Sem a vista para medir, a pendência fica (o PDF final continua recusado).
            let reserva = AlturaDoCarimbo::da_prancha(projeto, id, prancha_obj);
            if editada
                && !vista_nao_cabe_agora(projeto, prancha_obj, reserva, vista).unwrap_or(true)
            {
                continue;
            }
            // R15: com escala fixa, a escala não desce: o motivo é a folha e a escala escolhidas.
            let fixa = prancha_obj.carimbo.campos.contains_key(CAMPO_NAO_CABE_FIXA);
            let escala = projeto
                .vistas()
                .iter()
                .find(|(_, d)| d.nome == *vista)
                .map(|(_, d)| d.escala.denominador());
            let (motivo, descricao) = match (fixa, escala) {
                (true, Some(den)) => (
                    "a vista não cabe na folha com a escala escolhida".to_owned(),
                    format!(
                        "A vista \"{vista}\" não cabe na folha {} a 1:{den} escolhida; aumente a folha ou mude a escala.",
                        prancha_obj.formato.rotulo()
                    ),
                ),
                _ => (
                    "a vista não cabe na maior folha nem na menor escala".to_owned(),
                    format!(
                        "A vista \"{vista}\" não cabe na maior folha nem na menor escala: a prancha sairia cortada."
                    ),
                ),
            };
            lista.push(pendencia(
                TipoDePendencia::VistaNaoCabe,
                IdQualquer::de(id),
                "escala",
                &motivo,
                prancha_obj.nome.clone(),
                descricao,
            ));
        }
    }
    lista.sort_by(|a, b| {
        a.tipo
            .cmp(&b.tipo)
            .then_with(|| a.campo.cmp(&b.campo))
            .then_with(|| a.descricao.cmp(&b.descricao))
            .then_with(|| a.objeto.map(|o| o.id).cmp(&b.objeto.map(|o| o.id)))
    });
    lista
}

/// Verifica se o projeto pode emitir o **PDF final** (sem pendências abertas).
pub fn pode_exportar_pdf_final(projeto: &Projeto) -> Result<(), Vec<Pendencia>> {
    let p = pendencias(projeto);
    if p.is_empty() { Ok(()) } else { Err(p) }
}

/// Erro ao exportar o PDF do caderno.
#[derive(Debug)]
pub enum ErroExportacaoCaderno {
    /// Exportação final recusada porque existem pendências não resolvidas.
    PendenciasEmAberto(Vec<Pendencia>),
    /// Nenhuma prancha válida informada.
    SemPranchas,
    /// Erro interno do gerador de PDF.
    Pdf(ErroDoPdf),
}

/// O bloco tem o atributo `etiqueta` (um ATTDEF com essa etiqueta).
fn bloco_tem_atributo(bloco: &Bloco, etiqueta: &str) -> bool {
    bloco
        .entidades
        .iter()
        .any(|e| matches!(&e.forma, Forma2D::DefinicaoAtributo(d) if d.etiqueta == etiqueta))
}

/// S4 (2ª revisão): a prancha leva um carimbo da empresa cujo bloco não tem OBSERVACOES, onde o selo CONFERIR
/// iria. Pelo bloco no desenho da prancha; `false` se o bloco não está lá (fica como antes).
fn bloco_da_empresa_sem_observacoes(projeto: &Projeto, id: Id<Prancha>, prancha: &Prancha) -> bool {
    let ModeloDoCarimbo::Bloco { nome } = &prancha.carimbo.modelo else {
        return false;
    };
    if nome == NOME_DO_BLOCO_ARQUITETURA {
        return false;
    }
    projeto
        .vista()
        .desenho_da_prancha(id)
        .and_then(|(_, des)| des.documento.bloco(nome))
        .is_some_and(|bloco| !bloco_tem_atributo(bloco, "OBSERVACOES"))
}

/// O selo do carimbo na exportação (A10): CONFERIR enquanto houver pendência e a fase padrão
/// quando não houver. Só troca o que o caderno escreveu; o que a pessoa digitou fica.
/// S4: com o carimbo da empresa sem OBSERVACOES (`sem_observacoes`), o selo vai na FASE, qualquer que seja a fase.
fn selo_da_exportacao(carimbo: &Carimbo, com_pendencia: bool, sem_observacoes: bool) -> Carimbo {
    let mut c = carimbo.clone();
    let fase = c.campos.get(CAMPO_FASE_CADERNO).cloned();
    if com_pendencia && sem_observacoes {
        c.campos
            .insert(CAMPO_FASE_CADERNO.to_owned(), CARIMBO_PENDENCIA.to_owned());
    } else if com_pendencia {
        if fase.as_deref() == Some(FASE_PADRAO_CADERNO) {
            c.campos
                .insert(CAMPO_FASE_CADERNO.to_owned(), CARIMBO_PENDENCIA.to_owned());
        }
        let vazia = c
            .campos
            .get("OBSERVACOES")
            .is_none_or(|o| o.trim().is_empty());
        if vazia {
            c.campos
                .insert("OBSERVACOES".to_owned(), CARIMBO_PENDENCIA.to_owned());
        }
        // A FASE foi digitada e as observações também: o CONFERIR vai à frente das observações, só
        // na cópia da exportação (o que a pessoa escreveu fica).
        let mostra = |campo: &str| {
            c.campos
                .get(campo)
                .is_some_and(|v| v.contains(CARIMBO_PENDENCIA))
        };
        if !mostra(CAMPO_FASE_CADERNO) && !mostra("OBSERVACOES") {
            let obs = c.campos.get("OBSERVACOES").cloned().unwrap_or_default();
            c.campos.insert(
                "OBSERVACOES".to_owned(),
                format!("{CARIMBO_PENDENCIA} - {obs}"),
            );
        }
    } else {
        if fase.as_deref() == Some(CARIMBO_PENDENCIA) {
            c.campos.insert(
                CAMPO_FASE_CADERNO.to_owned(),
                FASE_PADRAO_CADERNO.to_owned(),
            );
        }
        if c.campos.get("OBSERVACOES").map(String::as_str) == Some(CARIMBO_PENDENCIA) {
            c.campos.remove("OBSERVACOES");
        }
    }
    c
}

/// O carimbo que a exportação do caderno usa para a prancha: o da geração, com o selo recalculado
/// pelas pendências de agora. `None` se a prancha não existe.
pub fn selo_da_prancha_na_exportacao(projeto: &Projeto, prancha: Id<Prancha>) -> Option<Carimbo> {
    let p = projeto.obter(prancha)?;
    Some(selo_da_exportacao(
        &p.carimbo,
        !pendencias(projeto).is_empty(),
        bloco_da_empresa_sem_observacoes(projeto, prancha, p),
    ))
}

/// Cópia do projeto com o selo da exportação gravado nas pranchas pedidas (só na cópia).
fn projeto_com_selo(
    projeto: &Projeto,
    pranchas: &[Id<Prancha>],
    com_pendencia: bool,
) -> Option<Projeto> {
    let ajuste: Vec<(Id<Prancha>, Carimbo)> = pranchas
        .iter()
        .filter_map(|&id| {
            projeto.obter(id).map(|p| {
                let sem_observacoes = bloco_da_empresa_sem_observacoes(projeto, id, p);
                (
                    id,
                    selo_da_exportacao(&p.carimbo, com_pendencia, sem_observacoes),
                )
            })
        })
        .collect();
    let mut copia = projeto.clone();
    copia
        .transacao("selo do caderno na exportação", |tx| {
            for (id, carimbo) in ajuste {
                tx.alterar(id, |p: &mut Prancha| p.carimbo = carimbo)?;
            }
            Ok(())
        })
        .ok()?;
    Some(copia)
}

/// Cópia do projeto com o selo da exportação nas pranchas do caderno entre `pranchas` (as que têm
/// `ORIGEM_CADERNO`; as feitas à mão ficam como estão). É o que `exportar_pdf_caderno` faz, para o PDF
/// do editor (R7). `None` se não há prancha do caderno ou a cópia falha: quem chama segue com o
/// projeto como está.
pub fn projeto_com_selo_da_exportacao(
    projeto: &Projeto,
    pranchas: &[Id<Prancha>],
) -> Option<Projeto> {
    let do_caderno: Vec<Id<Prancha>> = pranchas
        .iter()
        .copied()
        .filter(|id| {
            projeto
                .obter(*id)
                .is_some_and(|p| p.carimbo.campos.contains_key(CAMPO_ORIGEM_CADERNO))
        })
        .collect();
    if do_caderno.is_empty() {
        return None;
    }
    projeto_com_selo(projeto, &do_caderno, !pendencias(projeto).is_empty())
}

/// Exporta o caderno em PDF vetorial.
///
/// - Se `rascunho == false` (PDF final) e houver pendências em aberto, devolve
///   `Err(ErroExportacaoCaderno::PendenciasEmAberto(_))`.
/// - Se `rascunho == true`, nunca bloqueia: exporta normalmente (as pranchas geradas com
///   pendências já carregam o carimbo `"CONFERIR"`).
pub fn exportar_pdf_caderno(
    projeto: &Projeto,
    pranchas: &[Id<Prancha>],
    opcoes_prancha: &OpcoesDaPrancha,
    opcoes_pdf: &OpcoesDoPdf,
    rascunho: bool,
) -> Result<SaidaDoPdf, ErroExportacaoCaderno> {
    let pends = pendencias(projeto);
    if !rascunho && !pends.is_empty() {
        return Err(ErroExportacaoCaderno::PendenciasEmAberto(pends));
    }
    if pranchas.is_empty() {
        return Err(ErroExportacaoCaderno::SemPranchas);
    }
    // A10: o selo é o da exportação (CONFERIR enquanto houver pendência), não o da geração. S7: só as
    // pranchas do caderno recebem o selo (as feitas à mão ficam como estão), o mesmo que a tela e o
    // PDF do editor fazem; o projeto do usuário não muda.
    let copia = projeto_com_selo_da_exportacao(projeto, pranchas);
    let projeto: &Projeto = copia.as_ref().unwrap_or(projeto);

    let mut cache = CacheDeVistas::novo();
    let id_proj = IdentidadeDoProjeto::de_numero(1);
    let versao = VersaoDoModelo {
        projeto: id_proj,
        numero: 1,
    };
    let mut montadas: Vec<ExibicaoDaPrancha> = Vec::with_capacity(pranchas.len());
    for &id_pr in pranchas {
        if let Ok(ex) = montar_prancha(projeto, id_pr, versao, &mut cache, opcoes_prancha) {
            montadas.push(ex);
        }
    }
    if montadas.is_empty() {
        return Err(ErroExportacaoCaderno::SemPranchas);
    }

    let tabela = tabelas_prontas().into_iter().next().expect("tabela ABNT");
    let paginas: Vec<PaginaDoPdf<'_>> = montadas
        .iter()
        .map(|ex| PaginaDoPdf {
            prancha: ex,
            tabela: &tabela,
        })
        .collect();
    gerar_pdf(&paginas, opcoes_pdf).map_err(ErroExportacaoCaderno::Pdf)
}

// ---------------------------------------------------------------------------------------
// Cotagem arquitetônica (3 linhas externas a 8, 16, 24 mm + internas + nível de cômodo)
// ---------------------------------------------------------------------------------------

fn nova_entidade(seed: u128, camada: &str, forma: Forma2D) -> Entidade2D {
    Entidade2D {
        id: Id::de_uuid(Uuid::from_u128(seed)),
        comuns: Propriedades {
            camada: camada.to_owned(),
            cor: COR_POR_CAMADA,
            espessura: ESPESSURA_POR_CAMADA,
            ..Propriedades::default()
        },
        forma,
    }
}

// ---------------------------------------------------------------------------------------
// Quadros na camada AX-QUADRO (Áreas, Esquadrias e Acabamentos)
// ---------------------------------------------------------------------------------------

/// Desenha uma tabela genérica na camada `AX-QUADRO` (`camadas::QUADRO`) com cabeçalho e linhas.
fn desenhar_tabela_quadro(
    doc: &mut Documento2D,
    seq: &mut u128,
    titulo: &str,
    colunas: &[(&str, f64)],
    linhas: &[Vec<String>],
    origem: (f64, f64),
    escala: f64,
) -> f64 {
    let esc = if escala.is_finite() && escala > 0.0 {
        escala
    } else {
        1.0
    };
    let alt_linha = 6.0 * esc;
    let alt_txt = 2.2 * esc;
    let larg_total: f64 = colunas.iter().map(|(_, w)| w * esc).sum();
    let num_linhas = 2 + linhas.len(); // título + cabeçalho + dados
    let alt_total = (num_linhas as f64) * alt_linha;

    let mut prox = || {
        let s = *seq;
        *seq += 1;
        s
    };

    // Contorno externo.
    let mut pl = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    pl.acrescentar(origem.0, origem.1, 0.0);
    pl.acrescentar(origem.0 + larg_total, origem.1, 0.0);
    pl.acrescentar(origem.0 + larg_total, origem.1 - alt_total, 0.0);
    pl.acrescentar(origem.0, origem.1 - alt_total, 0.0);
    doc.modelo.push(nova_entidade(
        prox(),
        camadas::QUADRO,
        Forma2D::Polilinha(pl),
    ));

    // Linhas horizontais.
    for r in 1..num_linhas {
        let y = origem.1 - (r as f64) * alt_linha;
        doc.modelo.push(nova_entidade(
            prox(),
            camadas::QUADRO,
            Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(origem.0, y, 0.0),
                fim: Vetor3D::novo(origem.0 + larg_total, y, 0.0),
            }),
        ));
    }

    // Linhas verticais (a partir do cabeçalho).
    let mut x_acc = origem.0;
    for (_, w) in colunas.iter().take(colunas.len().saturating_sub(1)) {
        x_acc += w * esc;
        doc.modelo.push(nova_entidade(
            prox(),
            camadas::QUADRO,
            Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(x_acc, origem.1 - alt_linha, 0.0),
                fim: Vetor3D::novo(x_acc, origem.1 - alt_total, 0.0),
            }),
        ));
    }

    // Título.
    let pt_tit = Vetor3D::novo(origem.0 + larg_total * 0.5, origem.1 - alt_linha * 0.5, 0.0);
    doc.modelo.push(nova_entidade(
        prox(),
        camadas::QUADRO,
        Forma2D::Texto(Texto {
            posicao: pt_tit,
            ponto_alinhamento: pt_tit,
            altura: alt_txt * 1.15,
            valor: titulo.to_owned(),
            alinhamento_h: 1,
            alinhamento_v: 2,
            ..Texto::default()
        }),
    ));

    // Cabeçalhos de coluna.
    let mut x = origem.0;
    let y_cab = origem.1 - alt_linha * 1.5;
    for (nome, w) in colunas {
        let pt = Vetor3D::novo(x + 1.5 * esc, y_cab, 0.0);
        doc.modelo.push(nova_entidade(
            prox(),
            camadas::QUADRO,
            Forma2D::Texto(Texto {
                posicao: pt,
                ponto_alinhamento: pt,
                altura: alt_txt,
                valor: (*nome).to_owned(),
                alinhamento_h: 0,
                alinhamento_v: 2,
                ..Texto::default()
            }),
        ));
        x += w * esc;
    }

    // Linhas de dados.
    for (ri, linha) in linhas.iter().enumerate() {
        let y = origem.1 - ((ri + 2) as f64 + 0.5) * alt_linha;
        let mut xc = origem.0;
        for (ci, (_, w)) in colunas.iter().enumerate() {
            let val = linha.get(ci).map_or("", String::as_str);
            let pt = Vetor3D::novo(xc + 1.5 * esc, y, 0.0);
            doc.modelo.push(nova_entidade(
                prox(),
                camadas::QUADRO,
                Forma2D::Texto(Texto {
                    posicao: pt,
                    ponto_alinhamento: pt,
                    altura: alt_txt,
                    valor: val.to_owned(),
                    alinhamento_h: 0,
                    alinhamento_v: 2,
                    ..Texto::default()
                }),
            ));
            xc += w * esc;
        }
    }

    alt_total
}

/// Coluna MATERIAL do quadro de esquadrias (S2, decisão provisória do Felipe): o material do detalhe;
/// se não houver, o acabamento digitado; se não houver, em branco. Sem "A DEFINIR" e sem pendência
/// nesta coluna, porque o programa ainda não tem tela para escolher o material da esquadria. Para
/// trocar a regra, mexa só nesta função.
fn material_do_quadro(linha: &quantitativos::LinhaEsquadria) -> String {
    if !linha.material.trim().is_empty() {
        linha.material.clone()
    } else if !linha.acabamento.trim().is_empty() {
        linha.acabamento.clone()
    } else {
        String::new()
    }
}

/// Perfil de quantitativos do caderno: o padrão de fábrica (o primeiro), o mesmo que o editor
/// oferece por padrão, para que os códigos do quadro batam com os da exportação.
fn perfil_do_caderno() -> quantitativos::PerfilQuantitativos {
    quantitativos::perfis_de_fabrica()
        .into_iter()
        .next()
        .expect("o quantitativos tem ao menos um perfil de fábrica")
}

/// Metros para centímetros inteiros, como o quadro de esquadrias escreve.
fn cm_de_metros(metros: f64) -> i64 {
    (metros * 100.0).round() as i64
}

fn nome_do_tipo_de_abertura(tipo: TipoAbertura) -> &'static str {
    match tipo {
        TipoAbertura::Porta => "Porta",
        TipoAbertura::Janela => "Janela",
        TipoAbertura::Vao => "Vão",
    }
}

/// Gera os três quadros arquitetônicos (Áreas, Esquadrias pelo `quantitativos` e Acabamentos com
/// `"A DEFINIR"` nos campos ausentes) na camada `AX-QUADRO`.
pub fn gerar_quadros_arquitetura(
    projeto: &Projeto,
    origem: (f64, f64),
    escala: f64,
) -> Documento2D {
    let mut doc = Documento2D::novo();
    doc.unidade = 4;
    let mut camada = Camada::nova(camadas::QUADRO);
    camada.cor = 7;
    camada.espessura = 18;
    doc.camadas.push(camada);

    let mut seq: u128 = 0x0A00_0000_0001;
    let espaco = 8.0 * escala.max(1.0);
    let mut y_atual = origem.1;

    // 1. Quadro de Áreas.
    let mut comodos: Vec<_> = projeto.comodos().iter().collect();
    comodos.sort_by(|(id_a, a), (id_b, b)| a.nome.cmp(&b.nome).then_with(|| id_a.cmp(id_b)));
    let mut linhas_areas = Vec::new();
    let mut area_total = 0.0;
    for (_, c) in &comodos {
        let nivel_nome = projeto.obter(c.nivel).map_or("Padrão", |n| n.nome.as_str());
        let a = c.area_m2();
        let per = c.perimetro() / 1000.0;
        area_total += a;
        linhas_areas.push(vec![
            c.nome.clone(),
            nivel_nome.to_owned(),
            format!("{a:.2}").replace('.', ","),
            format!("{per:.2}").replace('.', ","),
        ]);
    }
    linhas_areas.push(vec![
        "TOTAL".to_owned(),
        String::new(),
        format!("{area_total:.2}").replace('.', ","),
        String::new(),
    ]);
    let h1 = desenhar_tabela_quadro(
        &mut doc,
        &mut seq,
        "QUADRO DE ÁREAS",
        &[
            ("AMBIENTE", 42.0),
            ("PAVIMENTO", 32.0),
            ("ÁREA (m²)", 24.0),
            ("PERÍM. (m)", 24.0),
        ],
        &linhas_areas,
        (origem.0, y_atual),
        escala,
    );
    y_atual -= h1 + espaco;

    // 2. Quadro de Esquadrias: as linhas do quantitativos (mesmos códigos, na mesma ordem, com
    // folha, folhas e material). "A DEFINIR" só no lugar de altura ou peitoril sem confirmar.
    let q = quantitativos::calcular(projeto, &perfil_do_caderno());
    // S9: as linhas saem na ordem que o quantitativos já dá (a do CSV): letras, depois o número.
    // A coluna MATERIAL é `material_do_quadro`.
    let linhas_esq: Vec<Vec<String>> = q
        .esquadrias
        .iter()
        .map(|e| {
            let larg_cm = cm_de_metros(e.largura_m);
            let altura = if e.altura_a_definir {
                format!("{larg_cm}x A DEFINIR")
            } else {
                format!("{larg_cm}x{}", cm_de_metros(e.altura_m))
            };
            let peitoril = if e.peitoril_a_definir {
                "A DEFINIR".to_owned()
            } else {
                cm_de_metros(e.peitoril_m).to_string()
            };
            vec![
                e.codigo.clone(),
                nome_do_tipo_de_abertura(e.tipo).to_owned(),
                e.folha.map_or_else(String::new, |f| f.nome().to_owned()),
                e.folhas.map_or_else(String::new, |n| n.to_string()),
                altura,
                peitoril,
                e.quantidade.to_string(),
                material_do_quadro(e),
            ]
        })
        .collect();
    let h2 = desenhar_tabela_quadro(
        &mut doc,
        &mut seq,
        "QUADRO DE ESQUADRIAS",
        &[
            ("CÓD.", 16.0),
            ("TIPO", 20.0),
            ("FOLHA", 22.0),
            ("FOLHAS", 14.0),
            ("L x H (cm)", 28.0),
            ("PEIT. (cm)", 22.0),
            ("QTD.", 14.0),
            ("MATERIAL", 40.0),
        ],
        &linhas_esq,
        (origem.0, y_atual),
        escala,
    );
    y_atual -= h2 + espaco;

    // 3. Quadro de Acabamentos ("A DEFINIR" quando ausente).
    let mut linhas_acab = Vec::new();
    for (id_c, c) in &comodos {
        let piso_txt = projeto
            .pisos()
            .iter()
            .find(|(_, p)| p.comodo == *id_c)
            .map(|(_, p)| p.acabamento.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("A DEFINIR");
        let forro_txt = projeto
            .forros()
            .iter()
            .find(|(_, f)| f.comodo == *id_c)
            .map(|(_, f)| f.acabamento.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("A DEFINIR");
        linhas_acab.push(vec![
            c.nome.clone(),
            piso_txt.to_owned(),
            forro_txt.to_owned(),
        ]);
    }
    desenhar_tabela_quadro(
        &mut doc,
        &mut seq,
        "QUADRO DE ACABAMENTOS",
        &[("AMBIENTE", 40.0), ("PISO", 41.0), ("FORRO", 41.0)],
        &linhas_acab,
        (origem.0, y_atual),
        escala,
    );

    doc
}

// ---------------------------------------------------------------------------------------
// Plano do Caderno (`gerar` puro + `aplicar` em uma única transação)
// ---------------------------------------------------------------------------------------

/// Definição de uma vista planejada para entrar no caderno.
#[derive(Clone, Debug, PartialEq)]
pub struct VistaPlanejada {
    pub definicao: DefinicaoDeVista,
    /// Etiquetas de cômodo que a vista leva na prancha dela.
    pub etiquetas: EtiquetasDeComodo,
}

/// Definição de uma prancha planejada com as janelas de vistas (por índice em `PlanoDoCaderno::vistas`).
#[derive(Clone, Debug, PartialEq)]
pub struct PranchaPlanejada {
    pub nome: String,
    pub numero: u32,
    pub formato: FormatoDaPrancha,
    pub margens: MargensDaPrancha,
    pub carimbo: Carimbo,
    /// Índices das vistas em `PlanoDoCaderno::vistas` posicionadas nesta prancha.
    pub vistas_indices: Vec<usize>,
    /// Se verdadeiro, insere os quadros `AX-QUADRO` diretamente no papel desta prancha.
    pub incluir_quadros: bool,
    /// Se verdadeiro, as vistas (elevações dos molhados) vão em linhas da esquerda para a direita,
    /// de cima para baixo, com 15 mm de papel entre elas, em vez da grade (ver `janelas_em_linhas`).
    pub em_linhas: bool,
}

/// Plano completo gerado por [`gerar`] antes de ser aplicado ao projeto.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanoDoCaderno {
    pub vistas: Vec<VistaPlanejada>,
    pub pranchas: Vec<PranchaPlanejada>,
    pub pendencias: Vec<Pendencia>,
    pub tem_carimbo_conferir: bool,
    /// O bloco e os valores dos campos que cada prancha do plano leva no carimbo (PR 9b, item 4).
    pub carimbo: CarimboPlanejado,
    /// Avisos da geração que não são pendência (ex.: nenhuma folha da lista comporta a vista).
    pub avisos: Vec<String>,
}

/// Resultado de [`aplicar`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultadoAplicacao {
    pub vistas_criadas: Vec<Id<DefinicaoDeVista>>,
    pub pranchas_criadas: Vec<Id<Prancha>>,
    pub pranchas_preservadas: Vec<Id<Prancha>>,
    /// R12: as preservadas que vieram de uma geração anterior (sem impressão digital). Não dá para
    /// saber se foram editadas, então ficam ao lado das novas; a tela avisa.
    pub pranchas_de_versao_anterior: Vec<Id<Prancha>>,
    pub pendencias: Vec<Pendencia>,
    /// Avisos da geração que não são pendência (ex.: a escala desceu, a paginação sem módulo). A
    /// tela deve mostrá-los; as pendências (inclusive vista que não cabe) bloqueiam o PDF final.
    pub avisos: Vec<String>,
}

/// Calcula o centro e o tamanho aproximado do modelo no plano XY para criar os cortes AA e BB.
fn caixa_modelo_xy(projeto: &Projeto) -> (f64, f64, f64, f64) {
    let mut xmin = f64::INFINITY;
    let mut xmax = f64::NEG_INFINITY;
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    for (_, p) in projeto.paredes().iter() {
        xmin = xmin.min(p.inicio.x).min(p.fim.x);
        xmax = xmax.max(p.inicio.x).max(p.fim.x);
        ymin = ymin.min(p.inicio.y).min(p.fim.y);
        ymax = ymax.max(p.inicio.y).max(p.fim.y);
    }
    if !xmin.is_finite() {
        (0.0, 10_000.0, 0.0, 8_000.0)
    } else {
        (xmin, xmax, ymin, ymax)
    }
}

/// Expande a caixa `[xmin, ymin, xmax, ymax]` para incluir o ponto `(x, y)`.
fn expandir_caixa(c: &mut [f64; 4], x: f64, y: f64) {
    c[0] = c[0].min(x);
    c[1] = c[1].min(y);
    c[2] = c[2].max(x);
    c[3] = c[3].max(y);
}

/// Caixa `[xmin, ymin, xmax, ymax]` (mm do modelo) de tudo que o documento desenha: linhas,
/// polilinhas, pontos, textos (caixa aproximada), cotas (pelos pontos que as definem), círculos e
/// arcos. `None` se o documento não tem nada. É o que a folha precisa para a vista caber.
pub fn caixa_do_documento(doc: &Documento2D) -> Option<[f64; 4]> {
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for e in &doc.modelo {
        match &e.forma {
            Forma2D::Linha(l) => {
                expandir_caixa(&mut c, l.inicio.x, l.inicio.y);
                expandir_caixa(&mut c, l.fim.x, l.fim.y);
            }
            Forma2D::Polilinha(p) => {
                for v in &p.vertices {
                    expandir_caixa(&mut c, v.x, v.y);
                }
            }
            Forma2D::Texto(t) => {
                // R16: o texto girado mede a caixa girada (um SOBE de 90 graus ocupa a altura em x).
                let cx = caixa_girada(
                    (t.posicao.x, t.posicao.y),
                    &t.valor,
                    t.altura,
                    0.0,
                    t.rotacao,
                );
                expandir_caixa(&mut c, cx[0], cx[1]);
                expandir_caixa(&mut c, cx[2], cx[3]);
            }
            Forma2D::TextoMultilinha(t) => {
                expandir_caixa(&mut c, t.posicao.x, t.posicao.y);
                expandir_caixa(
                    &mut c,
                    t.posicao.x + t.largura_caixa,
                    t.posicao.y + t.altura,
                );
            }
            Forma2D::Cota(cota) => {
                for p in [cota.ponto13, cota.ponto14, cota.ponto_definicao] {
                    expandir_caixa(&mut c, p.x, p.y);
                }
            }
            Forma2D::Circulo(ci) => {
                expandir_caixa(&mut c, ci.centro.x - ci.raio, ci.centro.y - ci.raio);
                expandir_caixa(&mut c, ci.centro.x + ci.raio, ci.centro.y + ci.raio);
            }
            Forma2D::Arco(a) => {
                expandir_caixa(&mut c, a.centro.x - a.raio, a.centro.y - a.raio);
                expandir_caixa(&mut c, a.centro.x + a.raio, a.centro.y + a.raio);
            }
            Forma2D::Ponto(pt) => expandir_caixa(&mut c, pt.posicao.x, pt.posicao.y),
            _ => {}
        }
    }
    c[0].is_finite().then_some(c)
}

/// Janela útil de uma prancha com o carimbo de arquitetura (o caso do caderno sem carimbo da empresa),
/// em mm de papel. É a mesma conta de `celulas_da_prancha` para uma vista só.
pub fn janela_util_da_folha(formato: &FormatoDaPrancha) -> (f64, f64) {
    janela_util_em(formato, AlturaDoCarimbo::Arquitetura)
}

/// Janela útil da folha `formato` com o carimbo `carimbo` embaixo (mm de papel): a área entre as margens,
/// menos o carimbo e os 16 mm da grade (5 mm de borda em cima, 18 mm do título). Com o carimbo padrão de
/// 52 mm, dá a altura de antes (68 mm reservados).
fn janela_util_em(formato: &FormatoDaPrancha, carimbo: AlturaDoCarimbo) -> (f64, f64) {
    let (larg, alt) = formato.dimensoes();
    let m = MargensDaPrancha::nbr_10068(formato);
    let reservado = carimbo.para_folha(formato) + 16.0;
    (
        (larg - m.esquerda - m.direita - 20.0).max(30.0),
        (alt - m.superior - m.inferior - reservado).max(30.0),
    )
}

/// A vista cabe na janela `janela` (mm de papel) na escala `den`, com a folga de 10 %. Vista sem
/// desenho (`None`) cabe em qualquer escala.
fn cabe_na_janela(caixa: Option<[f64; 4]>, den: u32, janela: (f64, f64)) -> bool {
    let Some(c) = caixa else {
        return true;
    };
    let d = f64::from(den);
    (c[2] - c[0]) / d <= FOLGA_DA_ESCALA_AUTOMATICA * janela.0
        && (c[3] - c[1]) / d <= FOLGA_DA_ESCALA_AUTOMATICA * janela.1
}

/// T6: se a vista de nome `nome` não cabe na folha atual da prancha, com o conteúdo e a escala que
/// ela tem agora. `None` se o projeto não tem a vista.
fn vista_nao_cabe_agora(
    projeto: &Projeto,
    prancha: &Prancha,
    reserva: AlturaDoCarimbo,
    nome: &str,
) -> Option<bool> {
    let (id, definicao) = projeto.vistas().iter().find(|(_, d)| d.nome == nome)?;
    let etiquetas = etiquetas_da_prancha_do_caderno(prancha).unwrap_or(EtiquetasDeComodo::Caderno);
    let documento =
        gerar_documentos_da_vista_com_etiquetas(projeto, id, LimitesDaVista::default(), etiquetas);
    let caixa = caixa_do_documento(&documento.gerada);
    Some(!cabe_na_janela(
        caixa,
        definicao.escala.denominador(),
        janela_util_em(&prancha.formato, reserva),
    ))
}

/// A vista cabe na janela `janela` (mm de papel) na escala `den`, sem folga. No modo manual, a
/// conta é a da folha inteira (a folga de 10 % é só da escala automática).
fn cabe_sem_folga(caixa: Option<[f64; 4]>, den: u32, janela: (f64, f64)) -> bool {
    let Some(c) = caixa else {
        return true;
    };
    let d = f64::from(den);
    (c[2] - c[0]) / d <= janela.0 && (c[3] - c[1]) / d <= janela.1
}

/// Mede a caixa de cada vista da lista na escala `den`, gerada numa cópia do projeto (o do usuário
/// não muda). A medida é em mm do modelo: no papel, divide-se pelo denominador.
fn medir_vistas_em_escala(
    projeto: &Projeto,
    vistas: &[VistaPlanejada],
    den: u32,
) -> Result<Vec<Option<[f64; 4]>>, modelo::Erro> {
    let ids: Vec<Id<DefinicaoDeVista>> = vistas.iter().map(|_| Id::novo()).collect();
    let escala = EscalaDaVista::nova(den).unwrap_or(EscalaDaVista::PADRAO);
    let mut copia = projeto.clone();
    copia.transacao("medir vistas do caderno", |tx| {
        for (id, vp) in ids.iter().zip(vistas) {
            let mut definicao = vp.definicao.clone();
            definicao.escala = escala;
            tx.inserir_com_id(*id, definicao)?;
        }
        Ok(())
    })?;
    Ok(ids
        .iter()
        .zip(vistas)
        .map(|(id, vp)| {
            caixa_do_documento(
                &gerar_documentos_da_vista_com_etiquetas(
                    &copia,
                    *id,
                    LimitesDaVista::default(),
                    vp.etiquetas,
                )
                .gerada,
            )
        })
        .collect())
}

/// Plantas, cortes, fachadas, forro e cobertura dividem a mesma escala do caderno (D7; a cobertura
/// entrou na escala comum pela revisão do PR 142). A situação tem a sua.
fn e_vista_do_conjunto_comum(tipo: &TipoDaVista) -> bool {
    matches!(
        tipo,
        TipoDaVista::Planta { .. }
            | TipoDaVista::PlantaDoCaderno { .. }
            | TipoDaVista::Corte { .. }
            | TipoDaVista::Fachada { .. }
            | TipoDaVista::PlantaDeForro { .. }
            | TipoDaVista::Cobertura
    )
}

/// Área de uma folha, em mm² (para ordenar a lista do escritório da menor para a maior).
fn area_da_folha(formato: &FormatoDaPrancha) -> f64 {
    let (l, a) = formato.dimensoes();
    l * a
}

/// Folha e escalas do caderno (T3 da 3ª revisão do PR 142). A folha sai só do conjunto comum (plantas,
/// cortes, fachadas, cobertura e forro), com uma escala só. A situação tem a sua escala: a maior da
/// faixa dela que cabe na folha comum. Se nem a menor escala da faixa cabe nela, a situação vai para a
/// menor folha da lista que a comporta, com aviso. As outras pranchas não mudam de folha.
struct EscolhaDeFolhas {
    /// Folha de cada vista (na ordem de `vistas`).
    folhas: Vec<FormatoDaPrancha>,
    /// Folha do conjunto comum (também a dos quadros).
    folha_comum: FormatoDaPrancha,
    avisos: Vec<String>,
    /// Vistas que não cabem nem na maior folha, na menor escala (R4: viram pendência).
    nao_cabem: Vec<usize>,
    /// Caixa de cada vista na escala escolhida (R9: medida uma vez, na escolha; as elevações a reusam).
    caixas: Vec<Option<[f64; 4]>>,
}

/// Caixa de cada vista na escala que ela leva (`ks[i]`), tirada das medidas já feitas na escolha.
/// Equivale a medir de novo as vistas com a escala gravada (R9: sem outra passada completa).
fn caixas_nas_escalas(ctx: &Contexto<'_>, ks: &[usize]) -> Vec<Option<[f64; 4]>> {
    (0..ctx.n)
        .map(|i| {
            ctx.medidas
                .get(ks[i])
                .and_then(|m| m.get(i).copied().flatten())
        })
        .collect()
}

/// Grupo automático (vistas de escala e folha automáticas que dividem uma escolha) já escolhido.
struct GrupoEscolhido {
    /// Escala de cada vista do grupo (índice em `escalas`); as de fora do grupo ainda não têm.
    ks: Vec<usize>,
    /// Folha do grupo.
    folha: FormatoDaPrancha,
    avisos: Vec<String>,
    /// Vistas do grupo que não cabem nem na maior folha, na menor escala.
    nao_cabem: Vec<usize>,
}

/// A escolha de uma vista fora do grupo automático: escala, folha e o que dizer dela.
struct EscolhaAvulsa {
    k: usize,
    folha: FormatoDaPrancha,
    aviso: Option<String>,
    nao_cabe: bool,
}

/// Escolhe a folha e as escalas das vistas, por tipo de vista (PR 9b, item 1), e grava a escala em cada
/// vista.
///
/// Escala fixa: a vista leva a escala pedida, sempre. Se ela não cabe na folha (a fixa, ou a menor da lista
/// em que cabe, sem folga), a vista sai `NAO_CABE` (pendência, o PDF final é recusado) com aviso: a escala
/// não muda em silêncio. Folha fixa: a vista sai nela.
///
/// Escala automática: entra na regra do D7. Padrão (`RegraDeEscala::EscalaPrimeiro`): a escala primeiro. As
/// vistas automáticas do conjunto comum (plantas, cortes, fachadas, cobertura e forro, de folha automática)
/// levam uma escala só, a maior da faixa comum que cabe na maior folha, e a folha delas é a menor da lista em
/// que ela cabe. A situação e as elevações levam a maior escala da faixa delas que cabe na folha delas; se
/// nenhuma cabe, a menor folha da lista que a comporta.
///
/// `MenorFolhaPrimeiro` é a regra antiga: a menor folha em que todas as vistas automáticas cabem, com a maior
/// escala que cabe nela. Sem solução, as vistas automáticas saem na maior folha, na menor escala, com
/// `NAO_CABE`.
fn escolher_folha_e_escalas(
    projeto: &Projeto,
    vistas: &mut [VistaPlanejada],
    opcoes: &OpcoesDoCaderno,
    reserva: AlturaDoCarimbo,
) -> Result<EscolhaDeFolhas, modelo::Erro> {
    let n = vistas.len();
    let configs: Vec<ConfigDaVista> = vistas
        .iter()
        .map(|v| {
            let cfg = opcoes.vistas.de_tipo(&v.definicao.tipo);
            match cfg.escala {
                EscalaPedida::Fixa(d) if EscalaDaVista::nova(d).is_none() => ConfigDaVista {
                    escala: EscalaPedida::Automatica,
                    ..cfg
                },
                _ => cfg,
            }
        })
        .collect();
    // As escalas medidas: a lista do escritório e as fixas (mesmo as que não estão na lista).
    let mut escalas: Vec<u32> = opcoes
        .escalas_do_escritorio
        .iter()
        .copied()
        .filter(|d| EscalaDaVista::nova(*d).is_some())
        .collect();
    if escalas.is_empty() {
        escalas = ESCALAS_DO_ESCRITORIO_PADRAO.to_vec();
    }
    // R7: a escolha automática usa só a lista do escritório; a escala fixa de uma vista (fora dela) entra
    // na lista só para essa vista e não vira candidata das outras.
    let da_lista: Vec<u32> = escalas.clone();
    escalas.extend(configs.iter().filter_map(|c| match c.escala {
        EscalaPedida::Fixa(d) => Some(d),
        EscalaPedida::Automatica => None,
    }));
    escalas.sort_unstable();
    escalas.dedup();
    let automaticas: Vec<usize> = escalas
        .iter()
        .enumerate()
        .filter(|(_, d)| da_lista.contains(d))
        .map(|(k, _)| k)
        .collect();
    let mut folhas = opcoes.folhas_do_escritorio.clone();
    if folhas.is_empty() {
        folhas = folhas_do_escritorio_padrao();
    }
    folhas.sort_by(|a, b| area_da_folha(a).total_cmp(&area_da_folha(b)));

    // medidas[k][i]: caixa da vista i na escala escalas[k]. Não depende da folha: mede uma vez.
    let medidas: Vec<Vec<Option<[f64; 4]>>> = escalas
        .iter()
        .map(|&d| medir_vistas_em_escala(projeto, vistas, d))
        .collect::<Result<_, _>>()?;
    let fixa_k: Vec<Option<usize>> = configs
        .iter()
        .map(|c| match c.escala {
            EscalaPedida::Fixa(d) => escalas.binary_search(&d).ok(),
            EscalaPedida::Automatica => None,
        })
        .collect();
    let comuns: Vec<usize> = (0..n)
        .filter(|&i| e_vista_do_conjunto_comum(&vistas[i].definicao.tipo))
        .collect();
    // O grupo: as vistas de escala e folha automáticas que dividem a escolha. Na regra "escala primeiro",
    // só as do conjunto comum; na "menor folha primeiro", todas.
    let primeiro_a_escala = opcoes.regra_de_escala == RegraDeEscala::EscalaPrimeiro;
    let grupo: Vec<usize> = (0..n)
        .filter(|&i| {
            configs[i].escala == EscalaPedida::Automatica
                && configs[i].folha == FolhaPedida::Automatica
                && (!primeiro_a_escala || comuns.contains(&i))
        })
        .collect();
    // Faixa de cada vista. O conjunto comum do grupo divide uma escala: a faixa dele é a interseção.
    let mut faixas: Vec<FaixaDeEscala> = vistas
        .iter()
        .map(|v| opcoes.faixas_de_escala.da_vista(&v.definicao.tipo))
        .collect();
    let do_grupo_comum: Vec<usize> = grupo
        .iter()
        .copied()
        .filter(|i| comuns.contains(i))
        .collect();
    if let (Some(teto), Some(piso)) = (
        do_grupo_comum.iter().map(|&i| faixas[i].teto).max(),
        do_grupo_comum.iter().map(|&i| faixas[i].piso).min(),
    ) {
        for &i in &do_grupo_comum {
            faixas[i] = FaixaDeEscala { teto, piso };
        }
    }
    let contexto = Contexto {
        escalas: &escalas,
        automaticas: &automaticas,
        medidas: &medidas,
        comuns: &do_grupo_comum,
        n,
        reserva,
    };
    let nomes: Vec<String> = vistas.iter().map(|v| v.definicao.nome.clone()).collect();
    let grupo_escolhido = if primeiro_a_escala {
        escolher_grupo_escala_primeiro(&contexto, &grupo, &faixas, &folhas)
    } else {
        escolher_grupo_menor_folha(&contexto, &grupo, &folhas)
    };
    // Sem grupo automático (todo o conjunto comum com folha fixa), a folha comum (a dos quadros) é a
    // primeira folha fixa do conjunto comum; sem nenhuma, a menor da lista.
    let folha_comum = if grupo.is_empty() {
        comuns
            .iter()
            .find_map(|&i| match configs[i].folha {
                FolhaPedida::Fixa(f) => Some(f),
                FolhaPedida::Automatica => None,
            })
            .unwrap_or(grupo_escolhido.folha)
    } else {
        grupo_escolhido.folha
    };
    let mut avisos = grupo_escolhido.avisos;
    let mut nao_cabem = grupo_escolhido.nao_cabem;
    let mut ks = grupo_escolhido.ks;
    let mut folhas_das_vistas = vec![folha_comum; n];

    // Vistas fora do grupo (escala ou folha fixa, situação, elevações): uma a uma.
    for i in (0..n).filter(|i| !grupo.contains(i)) {
        let escolha = escolher_vista_avulsa(
            &contexto,
            i,
            &nomes[i],
            configs[i],
            fixa_k[i],
            faixas[i],
            &folhas,
            folha_comum,
        );
        ks[i] = escolha.k;
        folhas_das_vistas[i] = escolha.folha;
        if let Some(aviso) = escolha.aviso {
            avisos.push(aviso);
        }
        if escolha.nao_cabe {
            nao_cabem.push(i);
        }
    }
    for (vista, &k) in vistas.iter_mut().zip(&ks) {
        vista.definicao.escala = EscalaDaVista::nova(escalas[k]).unwrap_or(EscalaDaVista::PADRAO);
    }
    Ok(EscolhaDeFolhas {
        caixas: caixas_nas_escalas(&contexto, &ks),
        folhas: folhas_das_vistas,
        folha_comum,
        avisos,
        nao_cabem,
    })
}

/// O grupo na regra "escala primeiro" (T3 da 3ª revisão): uma escala só para as vistas do conjunto comum,
/// a maior da faixa comum que cabe na maior folha, e a folha é a menor da lista em que ela cabe. Sem
/// solução, a escala desce (com aviso) ou a vista sai como não cabe.
fn escolher_grupo_escala_primeiro(
    ctx: &Contexto<'_>,
    grupo: &[usize],
    faixas: &[FaixaDeEscala],
    folhas: &[FormatoDaPrancha],
) -> GrupoEscolhido {
    let n = ctx.n;
    let escalas = ctx.escalas;
    let maior = folhas
        .last()
        .copied()
        .unwrap_or(FormatoDaPrancha::A3_PAISAGEM);
    let menor = ctx.menor_automatica();
    let mut ks = vec![menor; n];
    let mut avisos: Vec<String> = Vec::new();
    let mut nao_cabem: Vec<usize> = Vec::new();
    if grupo.is_empty() {
        return GrupoEscolhido {
            ks,
            folha: folhas.first().copied().unwrap_or(maior),
            avisos,
            nao_cabem,
        };
    }
    let janela_maxima = ctx.janela(&maior);
    let dentro: Vec<Vec<usize>> = faixas
        .iter()
        .map(|f| indices_na_faixa(escalas, ctx.automaticas, *f))
        .collect();
    // Abaixo do piso: tudo a partir do teto (a escala desce só se a faixa não serve na maior folha).
    let abaixo: Vec<Vec<usize>> = faixas
        .iter()
        .map(|f| indices_a_partir_do_teto(escalas, ctx.automaticas, *f))
        .collect();
    let folha = match ctx.escolher(grupo, &dentro, janela_maxima) {
        Some(kc) => {
            for &i in grupo {
                ks[i] = kc[i];
            }
            ctx.menor_folha(folhas, grupo, &ks).unwrap_or(maior)
        }
        None => match ctx.escolher(grupo, &abaixo, janela_maxima) {
            Some(kc) => {
                for &i in grupo {
                    ks[i] = kc[i];
                }
                // Só aqui a escala desce abaixo do piso (A0 não comporta a vista na faixa).
                let mais_miuda = grupo
                    .iter()
                    .map(|&i| escalas[ks[i]])
                    .max()
                    .unwrap_or(escalas[0]);
                avisos.push(format!(
                    "Nem a maior folha comporta as vistas na faixa de escala automática: a escala desceu até 1:{mais_miuda}. Confira a prancha."
                ));
                ctx.menor_folha(folhas, grupo, &ks).unwrap_or(maior)
            }
            None => {
                // Nem na menor escala a maior folha comporta a vista: a maior folha na menor escala.
                for &i in grupo {
                    ks[i] = menor;
                }
                avisos.push(format!(
                    "Nenhuma folha da lista comporta todas as vistas na escala 1:{}: a maior folha sai na menor escala e algumas vistas podem sair cortadas.",
                    escalas[menor]
                ));
                nao_cabem.extend(ctx.nao_cabem(grupo, &ks, janela_maxima));
                maior
            }
        },
    };
    GrupoEscolhido {
        ks,
        folha,
        avisos,
        nao_cabem,
    }
}

/// O grupo na regra antiga, "menor folha primeiro": a menor folha em que todas as vistas do grupo cabem,
/// com a maior escala que cabe nela. Uma folha só para o grupo.
fn escolher_grupo_menor_folha(
    ctx: &Contexto<'_>,
    grupo: &[usize],
    folhas: &[FormatoDaPrancha],
) -> GrupoEscolhido {
    let n = ctx.n;
    let escalas = ctx.escalas;
    let todas_as_escalas: Vec<usize> = ctx.automaticas.to_vec();
    let candidatas = vec![todas_as_escalas; n];
    let achou = folhas.iter().find_map(|folha| {
        let janela = ctx.janela(folha);
        ctx.escolher(grupo, &candidatas, janela)
            .filter(|ks| ctx.cabe_tudo(grupo, ks, janela))
            .map(|ks| (*folha, ks))
    });
    let maior = folhas
        .last()
        .copied()
        .unwrap_or(FormatoDaPrancha::A3_PAISAGEM);
    match achou {
        Some((folha, ks)) => GrupoEscolhido {
            ks,
            folha,
            avisos: Vec::new(),
            nao_cabem: Vec::new(),
        },
        None => {
            let menor = ctx.menor_automatica();
            let ks = vec![menor; n];
            let aviso = format!(
                "Nenhuma folha da lista comporta todas as vistas na escala 1:{}: a maior folha sai na menor escala e algumas vistas podem sair cortadas.",
                escalas[menor]
            );
            let nao_cabem = ctx.nao_cabem(grupo, &ks, ctx.janela(&maior));
            GrupoEscolhido {
                ks,
                folha: maior,
                avisos: vec![aviso],
                nao_cabem,
            }
        }
    }
}

/// Escolha de uma vista fora do grupo automático (ver [`escolher_folha_e_escalas`]). Com escala fixa, ela
/// fica com essa escala e a folha é a fixa, ou a comum (se ela cabe sem folga), ou a menor da lista que
/// cabe; se não cabe, `NAO_CABE`. Com escala automática, a faixa do tipo dá as candidatas, na folha fixa ou,
/// no automático, na folha do conjunto comum antes das outras.
#[allow(clippy::too_many_arguments)]
fn escolher_vista_avulsa(
    ctx: &Contexto<'_>,
    i: usize,
    nome: &str,
    cfg: ConfigDaVista,
    k_fixa: Option<usize>,
    faixa: FaixaDeEscala,
    folhas: &[FormatoDaPrancha],
    folha_comum: FormatoDaPrancha,
) -> EscolhaAvulsa {
    let escalas = ctx.escalas;
    let maior = folhas
        .last()
        .copied()
        .unwrap_or(FormatoDaPrancha::A3_PAISAGEM);
    let menor = ctx.menor_automatica();
    if let Some(k) = k_fixa {
        let caixa = ctx.medidas[k][i];
        let folha = match cfg.folha {
            FolhaPedida::Fixa(f) => f,
            FolhaPedida::Automatica => {
                let cabe_sem =
                    |f: &FormatoDaPrancha| cabe_sem_folga(caixa, escalas[k], ctx.janela(f));
                if cabe_sem(&folha_comum) {
                    folha_comum
                } else {
                    folhas
                        .iter()
                        .find(|f| cabe_sem(f))
                        .copied()
                        .unwrap_or(maior)
                }
            }
        };
        if cabe_sem_folga(caixa, escalas[k], ctx.janela(&folha)) {
            return EscolhaAvulsa {
                k,
                folha,
                aviso: None,
                nao_cabe: false,
            };
        }
        return EscolhaAvulsa {
            k,
            folha,
            aviso: Some(format!(
                "{nome}: a escala fixa 1:{} não cabe na folha {} (sem folga): a prancha sairia cortada. A escala pedida fica; troque a escala ou a folha.",
                escalas[k],
                folha.rotulo()
            )),
            nao_cabe: true,
        };
    }
    // Escala automática: as escalas da faixa do tipo; abaixo do piso só se a faixa não serve.
    let dentro = indices_na_faixa(escalas, ctx.automaticas, faixa);
    let abaixo = indices_a_partir_do_teto(escalas, ctx.automaticas, faixa);
    match cfg.folha {
        FolhaPedida::Fixa(f) => {
            let janela = ctx.janela(&f);
            if let Some(&k) = dentro.iter().find(|&&k| ctx.cabe(k, i, janela)) {
                return EscolhaAvulsa {
                    k,
                    folha: f,
                    aviso: None,
                    nao_cabe: false,
                };
            }
            if let Some(&k) = abaixo.iter().find(|&&k| ctx.cabe(k, i, janela)) {
                return EscolhaAvulsa {
                    k,
                    folha: f,
                    aviso: Some(format!(
                        "{nome}: a folha fixa {} não comporta a vista na faixa de escala automática: a escala desceu até 1:{}. Confira a prancha.",
                        f.rotulo(),
                        escalas[k]
                    )),
                    nao_cabe: false,
                };
            }
            EscolhaAvulsa {
                k: menor,
                folha: f,
                aviso: Some(format!(
                    "{nome}: a folha fixa {} não comporta a vista, nem na escala 1:{}: a vista sai cortada.",
                    f.rotulo(),
                    escalas[menor]
                )),
                nao_cabe: true,
            }
        }
        FolhaPedida::Automatica => {
            if let Some(&k) = dentro
                .iter()
                .find(|&&k| ctx.cabe(k, i, ctx.janela(&folha_comum)))
            {
                return EscolhaAvulsa {
                    k,
                    folha: folha_comum,
                    aviso: None,
                    nao_cabe: false,
                };
            }
            let achou = folhas.iter().find_map(|f| {
                dentro
                    .iter()
                    .find(|&&k| ctx.cabe(k, i, ctx.janela(f)))
                    .map(|&k| (*f, k))
            });
            if let Some((f, k)) = achou {
                return EscolhaAvulsa {
                    k,
                    folha: f,
                    aviso: Some(format!(
                        "{nome}: a folha do conjunto comum ({}) não comporta a vista na faixa de escala 1:{} a 1:{}; ela sai em {}, a menor folha da lista que a comporta.",
                        folha_comum.rotulo(),
                        faixa.teto,
                        faixa.piso,
                        f.rotulo()
                    )),
                    nao_cabe: false,
                };
            }
            let janela_maxima = ctx.janela(&maior);
            if let Some(&k) = abaixo.iter().find(|&&k| ctx.cabe(k, i, janela_maxima)) {
                return EscolhaAvulsa {
                    k,
                    folha: maior,
                    aviso: Some(format!(
                        "{nome}: nem a maior folha comporta a vista na faixa de escala automática: a escala desceu até 1:{}. Confira a prancha.",
                        escalas[k]
                    )),
                    nao_cabe: false,
                };
            }
            EscolhaAvulsa {
                k: menor,
                folha: maior,
                aviso: Some(format!(
                    "{nome}: nenhuma folha da lista comporta a vista, nem na escala 1:{}: a vista sai na maior folha e pode sair cortada.",
                    escalas[menor]
                )),
                nao_cabe: true,
            }
        }
    }
}

/// Índices (em `escalas`) das escalas que cabem na faixa `f`: `teto <= denominador <= piso`.
fn indices_na_faixa(escalas: &[u32], automaticas: &[usize], f: FaixaDeEscala) -> Vec<usize> {
    automaticas
        .iter()
        .copied()
        .filter(|&k| f.teto <= escalas[k] && escalas[k] <= f.piso)
        .collect()
}

/// Índices das escalas a partir do teto de `f` (a faixa e tudo abaixo do piso), em ordem crescente.
fn indices_a_partir_do_teto(
    escalas: &[u32],
    automaticas: &[usize],
    f: FaixaDeEscala,
) -> Vec<usize> {
    automaticas
        .iter()
        .copied()
        .filter(|&k| f.teto <= escalas[k])
        .collect()
}

/// Dados da escolha de escala: as escalas (ordenadas), a caixa de cada vista em cada uma e o conjunto
/// comum (plantas, cortes, fachadas, forro e cobertura).
struct Contexto<'a> {
    escalas: &'a [u32],
    /// Os índices de `escalas` que a escolha automática pode usar (a lista do escritório, em ordem).
    automaticas: &'a [usize],
    medidas: &'a [Vec<Option<[f64; 4]>>],
    comuns: &'a [usize],
    n: usize,
    /// O carimbo que cada folha leva embaixo (a janela útil desconta a altura dele).
    reserva: AlturaDoCarimbo,
}

impl Contexto<'_> {
    /// A menor escala automática (a última da lista do escritório): a queda de último recurso.
    fn menor_automatica(&self) -> usize {
        self.automaticas
            .last()
            .copied()
            .unwrap_or_else(|| self.escalas.len().saturating_sub(1))
    }

    /// A janela útil da folha `f` com o carimbo do plano.
    fn janela(&self, f: &FormatoDaPrancha) -> (f64, f64) {
        janela_util_em(f, self.reserva)
    }

    /// Escalas (índices em `escalas`) escolhidas para as vistas `ids`. `candidatas[i]` são as escalas
    /// que a vista `i` pode usar, da maior escala para a menor. Cada vista leva a primeira delas que
    /// cabe na `janela`. As do conjunto comum levam uma escala só, a mais miúda das escolhidas. `None`
    /// se alguma vista não cabe em nenhuma candidata, ou se o conjunto comum não cabe nessa escala.
    fn escolher(
        &self,
        ids: &[usize],
        candidatas: &[Vec<usize>],
        janela: (f64, f64),
    ) -> Option<Vec<usize>> {
        let mut ks = vec![0; self.n];
        for &i in ids {
            ks[i] = *candidatas[i].iter().find(|&&k| self.cabe(k, i, janela))?;
        }
        let do_comum: Vec<usize> = ids
            .iter()
            .copied()
            .filter(|i| self.comuns.contains(i))
            .collect();
        if let Some(kc) = do_comum.iter().map(|&i| ks[i]).max() {
            for &i in &do_comum {
                ks[i] = kc;
            }
            if !self.cabe_tudo(&do_comum, &ks, janela) {
                // O conjunto comum não cabe na escala comum: a regra fica sem solução nestas candidatas.
                return None;
            }
        }
        Some(ks)
    }

    /// A vista `i` cabe na `janela` na escala `k`.
    fn cabe(&self, k: usize, i: usize, janela: (f64, f64)) -> bool {
        cabe_na_janela(self.medidas[k][i], self.escalas[k], janela)
    }

    /// As vistas `ids` que não cabem na `janela` nas escalas `ks` (R4: viram pendência).
    fn nao_cabem(&self, ids: &[usize], ks: &[usize], janela: (f64, f64)) -> Vec<usize> {
        ids.iter()
            .copied()
            .filter(|&i| !self.cabe(ks[i], i, janela))
            .collect()
    }

    /// Todas as vistas `ids` cabem na `janela` nas escalas `ks`.
    fn cabe_tudo(&self, ids: &[usize], ks: &[usize], janela: (f64, f64)) -> bool {
        ids.iter().all(|&i| self.cabe(ks[i], i, janela))
    }

    /// A menor folha da lista (por área) em que as vistas `ids` cabem nas escalas `ks`.
    fn menor_folha(
        &self,
        folhas: &[FormatoDaPrancha],
        ids: &[usize],
        ks: &[usize],
    ) -> Option<FormatoDaPrancha> {
        folhas
            .iter()
            .find(|f| self.cabe_tudo(ids, ks, self.janela(f)))
            .copied()
    }
}

/// A maior janela (tipo `Janela`) do nível numa parede cuja direção unitária `(ux, uy)` passa em
/// `aceita`: o centro do vão em planta e a direção da parede. Empate de largura: a de menor `Id`.
/// `None` se nenhuma janela serve.
fn maior_janela_onde(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    aceita: impl Fn(f64, f64) -> bool,
) -> Option<(PontoPlanta, (f64, f64))> {
    let mut janelas: Vec<_> = projeto
        .aberturas()
        .iter()
        .filter(|(_, ab)| matches!(ab.tipo, TipoAbertura::Janela))
        .collect();
    janelas.sort_by(|(ia, a), (ib, b)| b.largura.total_cmp(&a.largura).then_with(|| ia.cmp(ib)));
    for (_, ab) in janelas {
        let Some(parede) = projeto.paredes().obter(ab.parede) else {
            continue;
        };
        if nivel_de_planta_da_parede(projeto, parede) != nivel {
            continue;
        }
        let (dx, dy) = (
            parede.fim.x - parede.inicio.x,
            parede.fim.y - parede.inicio.y,
        );
        let comprimento = dx.hypot(dy);
        if comprimento.is_nan() || comprimento <= 0.0 {
            continue;
        }
        let (ux, uy) = (dx / comprimento, dy / comprimento);
        if !aceita(ux, uy) {
            continue;
        }
        let t = ab.posicao + ab.largura * 0.5;
        let centro = PontoPlanta::novo(parede.inicio.x + ux * t, parede.inicio.y + uy * t);
        return Some((centro, (ux, uy)));
    }
    None
}

/// A maior janela do nível numa parede no sentido do X (`true`) ou do Y (`false`); `None` aceita
/// qualquer sentido. Devolve o centro do vão e se a parede é no sentido do X.
fn maior_janela_do_nivel(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    sentido_x: Option<bool>,
) -> Option<(PontoPlanta, bool)> {
    maior_janela_onde(projeto, nivel, |ux, uy| {
        sentido_x.is_none_or(|s| s == (ux.abs() >= uy.abs()))
    })
    .map(|(centro, (ux, uy))| (centro, ux.abs() >= uy.abs()))
}

/// O eixo do lance mais longo da escada que liga o nível (de saída ou de chegada): um ponto dele e a
/// direção unitária, em mm do modelo. Em reta, é o próprio caminho; em L e em U, é o lance mais longo
/// dos úteis (sem o patamar). O eixo passa pelo meio da largura (R13 da 2ª revisão do PR 142; a média
/// dos vértices cai no vão entre os lances, em L e em U). Se houver mais de uma escada, a de menor `Id`.
fn eixo_do_lance_da_escada(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
) -> Option<((f64, f64), (f64, f64))> {
    let nivel = nivel?;
    let mut escadas: Vec<_> = projeto
        .escadas()
        .iter()
        .filter(|(_, e)| e.nivel_saida == nivel || e.nivel_chegada == nivel)
        .collect();
    escadas.sort_by_key(|(id, _)| *id);
    let (_, escada) = escadas.first()?;
    // Lance mais longo; no empate, o primeiro da ordem de subida.
    let mut maior: Option<(PontoPlanta, PontoPlanta, f64)> = None;
    for (a, b) in escada.caminho.trechos_uteis() {
        let comprimento = (b.x - a.x).hypot(b.y - a.y);
        if comprimento <= 0.0 {
            continue;
        }
        if maior.is_none_or(|(_, _, c)| comprimento > c) {
            maior = Some((a, b, comprimento));
        }
    }
    let (a, b, comprimento) = maior?;
    Some((
        ((a.x + b.x) * 0.5, (a.y + b.y) * 0.5),
        ((b.x - a.x) / comprimento, (b.y - a.y) / comprimento),
    ))
}

/// Linha de corte de um nível: os extremos `(de, ate)`, em mm do modelo, além da caixa do modelo.
type LinhaDeCorte = (PontoPlanta, PontoPlanta);

/// A linha que passa por `p` na direção `u` (unitária) e cobre a caixa, com 500 mm além dela. O centro
/// da caixa é projetado na linha: para um eixo alinhado com os eixos, a linha vai de uma borda da caixa
/// à outra, como as linhas horizontais e verticais do caderno.
fn linha_pelo_ponto(p: (f64, f64), u: (f64, f64), caixa: (f64, f64, f64, f64)) -> LinhaDeCorte {
    let (xmin, xmax, ymin, ymax) = caixa;
    let (cx, cy) = ((xmin + xmax) * 0.5, (ymin + ymax) * 0.5);
    let t_centro = (cx - p.0) * u.0 + (cy - p.1) * u.1;
    let q = (p.0 + u.0 * t_centro, p.1 + u.1 * t_centro);
    let meia = [(xmin, ymin), (xmin, ymax), (xmax, ymin), (xmax, ymax)]
        .iter()
        .map(|(x, y)| ((x - q.0) * u.0 + (y - q.1) * u.1).abs())
        .fold(0.0, f64::max)
        + 500.0;
    (
        PontoPlanta::novo(q.0 - u.0 * meia, q.1 - u.1 * meia),
        PontoPlanta::novo(q.0 + u.0 * meia, q.1 + u.1 * meia),
    )
}

/// T7 da 3ª revisão do PR 142: para que lado da linha `de`→`ate` o corte olha. O observador olha para
/// o lado onde está a maior parte do nível, medida pelo comprimento das paredes do nível de cada lado
/// (a parede conta pelo lado do ponto médio dela). Empate, ou linha sem comprimento: para a esquerda,
/// como antes.
fn olhar_para_a_maior_parte(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    de: PontoPlanta,
    ate: PontoPlanta,
    todos_os_niveis: bool,
) -> LadoDoOlhar {
    let (dx, dy) = (ate.x - de.x, ate.y - de.y);
    let comprimento = (dx * dx + dy * dy).sqrt();
    if comprimento < 1e-9 {
        return LadoDoOlhar::ParaEsquerda;
    }
    // Normal à esquerda da linha: o lado `+n` é o que o observador vê quando olha para a esquerda.
    let (nx, ny) = (-dy / comprimento, dx / comprimento);
    let mut saldo = 0.0;
    for (_, parede) in projeto.paredes().iter() {
        if !todos_os_niveis && nivel_de_planta_da_parede(projeto, parede) != nivel {
            continue;
        }
        let meio_x = (parede.inicio.x + parede.fim.x) * 0.5;
        let meio_y = (parede.inicio.y + parede.fim.y) * 0.5;
        let lado = (meio_x - de.x) * nx + (meio_y - de.y) * ny;
        let (ex, ey) = (
            parede.fim.x - parede.inicio.x,
            parede.fim.y - parede.inicio.y,
        );
        let tamanho = (ex * ex + ey * ey).sqrt();
        if lado > 0.0 {
            saldo += tamanho;
        } else if lado < 0.0 {
            saldo -= tamanho;
        }
    }
    if saldo >= 0.0 {
        LadoDoOlhar::ParaEsquerda
    } else {
        LadoDoOlhar::ParaDireita
    }
}

/// Os dois cortes de um nível, `(AA, BB)`, um em cada direção (T1 da 3ª revisão do PR 142).
///
/// Com escada, o AA segue o lance mais longo dela, pelo meio da largura (R13 da 2ª revisão). O BB é
/// perpendicular ao lance, e passa pela maior janela do nível numa parede paralela ao lance (o vão
/// é o que a casa mostra por dentro). Sem essa janela, o BB cruza o meio do lance. Janela
/// perpendicular à escada não manda no BB.
///
/// Sem escada, a janela decide: o corte que atravessa a maior janela é perpendicular à parede dela
/// (R2: nenhum corte corre ao longo da parede da janela). O outro vem da janela da parede do outro
/// sentido, e, se não há, do meio da caixa do modelo. Sem janela nem escada, horizontal e vertical
/// pelo meio da caixa.
fn planos_dos_cortes(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    caixa: (f64, f64, f64, f64),
) -> (LinhaDeCorte, LinhaDeCorte) {
    let (xmin, xmax, ymin, ymax) = caixa;
    let horizontal = |y: f64| {
        (
            PontoPlanta::novo(xmin - 500.0, y),
            PontoPlanta::novo(xmax + 500.0, y),
        )
    };
    let vertical = |x: f64| {
        (
            PontoPlanta::novo(x, ymin - 500.0),
            PontoPlanta::novo(x, ymax + 500.0),
        )
    };
    let meio_y = || (ymin + ymax) * 0.5;
    let meio_x = || (xmin + xmax) * 0.5;
    if let Some((p, u)) = eixo_do_lance_da_escada(projeto, nivel) {
        // BB: perpendicular ao lance, pelo centro da maior janela paralela a ele (|cruz| ~ 0).
        let paralela = |ux: f64, uy: f64| (ux * u.1 - uy * u.0).abs() <= 1e-9;
        let por_onde_passa_bb =
            maior_janela_onde(projeto, nivel, paralela).map_or(p, |(c, _)| (c.x, c.y));
        return (
            linha_pelo_ponto(p, u, caixa),
            linha_pelo_ponto(por_onde_passa_bb, (-u.1, u.0), caixa),
        );
    }
    match maior_janela_do_nivel(projeto, nivel, None) {
        // Janela na parede no sentido do X: o BB corta o vão, perpendicular a ela. O AA vem da janela
        // da parede no sentido do Y (perpendicular a ela também), ou do meio da caixa.
        Some((vao, true)) => {
            let aa = horizontal(
                maior_janela_do_nivel(projeto, nivel, Some(false))
                    .map_or_else(meio_y, |(v, _)| v.y),
            );
            (aa, vertical(vao.x))
        }
        // Janela na parede no sentido do Y: o AA corta o vão. O BB vem da janela da parede no sentido
        // do X, ou do meio da caixa.
        Some((vao, false)) => {
            let bb = vertical(
                maior_janela_do_nivel(projeto, nivel, Some(true)).map_or_else(meio_x, |(v, _)| v.x),
            );
            (horizontal(vao.y), bb)
        }
        None => (horizontal(meio_y()), vertical(meio_x())),
    }
}

/// Gera o [`PlanoDoCaderno`] de forma pura e determinística sem alterar o projeto.
pub fn gerar(projeto: &Projeto, opcoes: &OpcoesDoCaderno) -> PlanoDoCaderno {
    gerar_com_dados(projeto, opcoes, &DadosDoCarimboDoCaderno::default())
}

/// Como [`gerar`], com os dados do escritório e o carimbo da empresa que vão no carimbo de cada prancha
/// (PR 9b, item 4). Sem eles, as pranchas saem com o bloco de arquitetura e os campos do escritório em
/// branco.
pub fn gerar_com_dados(
    projeto: &Projeto,
    opcoes: &OpcoesDoCaderno,
    dados: &DadosDoCarimboDoCaderno,
) -> PlanoDoCaderno {
    let pends = pendencias(projeto);
    let tem_conferir = !pends.is_empty();
    let mut vistas: Vec<VistaPlanejada> = Vec::new();

    // 0. Situação e locação vem primeiro (lista do D7).
    if opcoes.incluir_situacao {
        vistas.push(VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome: "Planta de Situação".to_owned(),
                tipo: TipoDaVista::Situacao,
                escala: EscalaDaVista::nova(opcoes.vistas.situacao.escala_inicial(200))
                    .unwrap_or(EscalaDaVista::PADRAO),
            },
        });
    }

    // 1. Plantas por pavimento (em ordem de elevação).
    let mut niveis: Vec<_> = projeto.niveis().iter().collect();
    niveis.sort_by(|(id_a, a), (id_b, b)| {
        a.elevacao
            .total_cmp(&b.elevacao)
            .then_with(|| a.ordem.cmp(&b.ordem))
            .then_with(|| id_a.cmp(id_b))
    });
    // A planta baixa sai sem móveis (D7, item 3); os móveis vão na planta de layout, só dos níveis
    // que os têm.
    if niveis.is_empty() {
        vistas.push(VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome: "Planta Baixa".to_owned(),
                tipo: TipoDaVista::PlantaDoCaderno {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                    conteudo: ConteudoDaPlanta::SemMoveis,
                },
                escala: EscalaDaVista::nova(opcoes.vistas.planta.escala_inicial(50))
                    .unwrap_or(EscalaDaVista::PADRAO),
            },
        });
    } else {
        for (id_n, n) in &niveis {
            vistas.push(VistaPlanejada {
                etiquetas: EtiquetasDeComodo::Caderno,
                definicao: DefinicaoDeVista {
                    nome: format!("Planta - {}", n.nome),
                    tipo: TipoDaVista::PlantaDoCaderno {
                        escopo: EscopoDaVista::Nivel { nivel: Some(*id_n) },
                        conteudo: ConteudoDaPlanta::SemMoveis,
                    },
                    escala: EscalaDaVista::nova(opcoes.vistas.planta.escala_inicial(50))
                        .unwrap_or(EscalaDaVista::PADRAO),
                },
            });
        }
    }
    // As plantas por nível (layout, demolir e construir, pontos) saem por escopo: cada nível nomeado,
    // ou, sem nenhum nível no projeto, um escopo só com `nivel: None` (R5 da revisão do PR 143), como
    // a planta baixa. O nome leva o sufixo do nível ("- Térreo"), e não leva nada sem nível.
    let escopos_de_planta: Vec<(Option<Id<Nivel>>, String)> = if niveis.is_empty() {
        vec![(None, String::new())]
    } else {
        niveis
            .iter()
            .map(|(id, n)| (Some(*id), format!(" - {}", n.nome)))
            .collect()
    };
    for (nivel_opt, sufixo) in &escopos_de_planta {
        if !nivel_tem_movel(projeto, *nivel_opt) {
            continue;
        }
        vistas.push(VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome: format!("Layout{sufixo}"),
                tipo: TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: *nivel_opt },
                },
                escala: EscalaDaVista::nova(opcoes.vistas.planta.escala_inicial(50))
                    .unwrap_or(EscalaDaVista::PADRAO),
            },
        });
    }

    // 1a. Demolir e construir (D7 item 4): uma planta por nível que tem objeto fora da fase existente.
    for (nivel_opt, sufixo) in &escopos_de_planta {
        if !nivel_tem_fase_diferente(projeto, *nivel_opt) {
            continue;
        }
        vistas.push(VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome: format!("Demolir e construir{sufixo}"),
                tipo: TipoDaVista::PlantaDoCaderno {
                    escopo: EscopoDaVista::Nivel { nivel: *nivel_opt },
                    conteudo: ConteudoDaPlanta::DemolirEConstruir,
                },
                escala: EscalaDaVista::nova(opcoes.vistas.planta.escala_inicial(50))
                    .unwrap_or(EscalaDaVista::PADRAO),
            },
        });
    }

    // 1b. Cobertura, depois das plantas e antes dos cortes (lista do D7).
    if opcoes.incluir_cobertura && !projeto.coberturas().is_empty() {
        vistas.push(VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome: "Planta de Cobertura".to_owned(),
                tipo: TipoDaVista::Cobertura,
                escala: EscalaDaVista::nova(opcoes.vistas.cobertura.escala_inicial(100))
                    .unwrap_or(EscalaDaVista::PADRAO),
            },
        });
    }
    // 2. Cortes AA e BB do prédio inteiro (D7, formato 22): um par só, com todos os níveis em cota
    // absoluta. O par segue a escada e a janela do nível de referência (o primeiro, pela cota, que
    // tem escada; senão o mais baixo), e uma linha é perpendicular à outra (ver `planos_dos_cortes`).
    // A direção do olhar conta as paredes de todos os níveis. Sem paredes, fica o par vazio.
    let (xmin, xmax, ymin, ymax) = caixa_modelo_xy(projeto);
    let nivel_de_referencia = niveis
        .iter()
        .map(|(id, _)| Some(*id))
        .find(|n| eixo_do_lance_da_escada(projeto, *n).is_some())
        .unwrap_or_else(|| niveis.first().map(|(id, _)| *id));
    let ((aa_de, aa_ate), (bb_de, bb_ate)) =
        planos_dos_cortes(projeto, nivel_de_referencia, (xmin, xmax, ymin, ymax));
    for (nome, de, ate) in [("Corte AA", aa_de, aa_ate), ("Corte BB", bb_de, bb_ate)] {
        vistas.push(VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome: nome.to_owned(),
                tipo: TipoDaVista::Corte {
                    escopo: EscopoDaVista::Predio,
                    de,
                    ate,
                    olhar: olhar_para_a_maior_parte(projeto, None, de, ate, true),
                },
                escala: EscalaDaVista::nova(opcoes.vistas.corte.escala_inicial(50))
                    .unwrap_or(EscalaDaVista::PADRAO),
            },
        });
    }

    // 3. Fachadas (N, S, L, O).
    if opcoes.incluir_fachadas {
        for (dir, nome) in [
            (DirecaoCardeal::Norte, "Fachada Norte"),
            (DirecaoCardeal::Sul, "Fachada Sul"),
            (DirecaoCardeal::Leste, "Fachada Leste"),
            (DirecaoCardeal::Oeste, "Fachada Oeste"),
        ] {
            vistas.push(VistaPlanejada {
                etiquetas: EtiquetasDeComodo::Caderno,
                definicao: DefinicaoDeVista {
                    nome: nome.to_owned(),
                    tipo: TipoDaVista::Fachada { olhando_para: dir },
                    escala: EscalaDaVista::nova(opcoes.vistas.fachada.escala_inicial(50))
                        .unwrap_or(EscalaDaVista::PADRAO),
                },
            });
        }
    }

    // 4b. Planta de piso por nível (D7, "piso"): o acabamento de piso escrito em cada cômodo, e
    // A DEFINIR onde falta. A paginação de piso (módulo da peça) não sai: o modelo não guarda o
    // módulo, então o motivo vira aviso, sem pendência que nunca se resolve (R1). Sai sem móveis, como
    // a planta baixa (P4 da revisão do PR 143).
    for (id_n, n) in &niveis {
        let tem_comodo = projeto.comodos().iter().any(|(_, c)| c.nivel == *id_n);
        if tem_comodo {
            vistas.push(VistaPlanejada {
                etiquetas: EtiquetasDeComodo::PisoDoCaderno,
                definicao: DefinicaoDeVista {
                    nome: format!("Planta de piso - {}", n.nome),
                    tipo: TipoDaVista::PlantaDoCaderno {
                        escopo: EscopoDaVista::Nivel { nivel: Some(*id_n) },
                        conteudo: ConteudoDaPlanta::SemMoveis,
                    },
                    escala: EscalaDaVista::nova(opcoes.vistas.planta.escala_inicial(50))
                        .unwrap_or(EscalaDaVista::PADRAO),
                },
            });
        }
    }
    let aviso_de_paginacao = (!projeto.pisos().is_empty()).then(|| {
        "Paginação de piso não gerada: o projeto não guarda o módulo da peça (módulo A DEFINIR). \
         A planta de piso sai com o acabamento de cada cômodo."
            .to_owned()
    });

    // 5. Forro por nível (B5): só nos níveis que têm forro.
    let mut niveis_forro: Vec<_> = projeto.niveis().iter().collect();
    niveis_forro.sort_by(|(id_a, a), (id_b, b)| {
        a.elevacao
            .total_cmp(&b.elevacao)
            .then_with(|| a.ordem.cmp(&b.ordem))
            .then_with(|| id_a.cmp(id_b))
    });
    for (id_n, n) in niveis_forro {
        let tem_forro = projeto.forros().iter().any(|(_, f)| {
            projeto
                .comodos()
                .obter(f.comodo)
                .is_some_and(|c| c.nivel == id_n)
        });
        if tem_forro {
            vistas.push(VistaPlanejada {
                etiquetas: EtiquetasDeComodo::Caderno,
                definicao: DefinicaoDeVista {
                    nome: format!("Forro - {}", n.nome),
                    tipo: TipoDaVista::PlantaDeForro {
                        escopo: EscopoDaVista::Nivel { nivel: Some(id_n) },
                    },
                    escala: EscalaDaVista::nova(opcoes.vistas.planta.escala_inicial(50))
                        .unwrap_or(EscalaDaVista::PADRAO),
                },
            });
        }
    }

    // 5b. Pontos elétricos e hidráulicos (D7 item 5): uma planta por nível que tem ponto, com a
    // etiqueta de altura (ou A DEFINIR) e a legenda dos tipos.
    for (nivel_opt, sufixo) in &escopos_de_planta {
        if pontos_do_nivel(projeto, *nivel_opt).is_empty() {
            continue;
        }
        vistas.push(VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome: format!("Pontos{sufixo}"),
                tipo: TipoDaVista::PlantaDoCaderno {
                    escopo: EscopoDaVista::Nivel { nivel: *nivel_opt },
                    conteudo: ConteudoDaPlanta::Pontos,
                },
                escala: EscalaDaVista::nova(opcoes.vistas.planta.escala_inicial(50))
                    .unwrap_or(EscalaDaVista::PADRAO),
            },
        });
    }

    // 5c. Elevações dos cômodos molhados (D7 item 6): uma por parede do cômodo, depois dos pontos. A
    // prancha delas é montada depois da escolha de folhas (ver `agrupar_elevacoes`).
    let mut indices_elevacoes: Vec<usize> = Vec::new();
    let (elevacoes_molhados, avisos_das_elevacoes) =
        elevacoes_dos_comodos_molhados(projeto, &opcoes.comodos_molhados);
    for (nome, parede, olhando_para) in elevacoes_molhados {
        indices_elevacoes.push(vistas.len());
        vistas.push(VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome,
                tipo: TipoDaVista::Elevacao {
                    parede,
                    olhando_para,
                },
                escala: EscalaDaVista::nova(opcoes.vistas.elevacao.escala_inicial(50))
                    .unwrap_or(EscalaDaVista::PADRAO),
            },
        });
    }

    // Escolha de folha e escalas (D7): automática pela regra, ou fixa pelas opções (manual).
    let mut avisos: Vec<String> = avisos_das_elevacoes;
    let mut nao_cabem: Vec<usize> = Vec::new();
    // R1: a altura do carimbo que cada folha leva embaixo (o de arquitetura, o padrão ou o da empresa).
    let reserva = AlturaDoCarimbo::do_plano(dados.carimbo_da_empresa.as_ref());
    // Folha de cada prancha, e a do conjunto comum (T3 da 3ª revisão: a situação pode ter a sua).
    // R9: as caixas das vistas na escala escolhida, medidas na escolha (quando houve), não de novo.
    let mut caixas_medidas: Option<Vec<Option<[f64; 4]>>> = None;
    let (formatos, formato_comum): (Vec<FormatoDaPrancha>, FormatoDaPrancha) =
        match escolher_folha_e_escalas(projeto, &mut vistas, opcoes, reserva) {
            Ok(escolha) => {
                avisos.extend(escolha.avisos);
                nao_cabem = escolha.nao_cabem;
                caixas_medidas = Some(escolha.caixas);
                (escolha.folhas, escolha.folha_comum)
            }
            Err(_) => {
                avisos.push(
                    "Não foi possível medir as vistas: o caderno usou as folhas e as escalas pedidas, sem conferir o encaixe."
                        .to_owned(),
                );
                let folhas = vistas
                    .iter()
                    .map(|v| match opcoes.vistas.de_tipo(&v.definicao.tipo).folha {
                        FolhaPedida::Fixa(f) => f,
                        FolhaPedida::Automatica => FormatoDaPrancha::A3_PAISAGEM,
                    })
                    .collect();
                (folhas, FormatoDaPrancha::A3_PAISAGEM)
            }
        };
    avisos.extend(aviso_de_paginacao);
    avisos.extend(opcoes.avisos_de_carga.iter().cloned());
    // R9 e S5: os avisos de cada vista (na escala que ela leva, com as etiquetas dela) chegam ao plano.
    match avisos_das_vistas_planejadas(projeto, &vistas) {
        Ok(av) => avisos.extend(av),
        Err(_) => {
            avisos.push("Não foi possível conferir os avisos das vistas do caderno.".to_owned())
        }
    }
    // PR 9b, item 4: os campos do escritório, do projeto e das áreas, e a FASE escolhida no caderno,
    // saem em cada prancha; o registro deles vai junto, para a regeneração saber o que a pessoa mudou.
    let (campos_do_carimbo, avisos_do_carimbo) = campos_do_caderno(projeto, &opcoes.fase, dados);
    avisos.extend(avisos_do_carimbo);
    // S4 (2ª revisão): o carimbo da empresa sem FASE nem OBSERVACOES não tem onde pôr o selo CONFERIR.
    if let Some(pacote) = &dados.carimbo_da_empresa
        && !bloco_tem_atributo(&pacote.bloco, "FASE")
        && !bloco_tem_atributo(&pacote.bloco, "OBSERVACOES")
    {
        avisos.push(
            "O carimbo da empresa não tem campo para o selo CONFERIR (nem FASE nem OBSERVACOES): \
             as pranchas com pendência saem sem ele."
                .to_owned(),
        );
    }
    let carimbo_planejado = CarimboPlanejado {
        de_arquitetura: dados.carimbo_da_empresa.is_none(),
        pacote: dados
            .carimbo_da_empresa
            .clone()
            .unwrap_or_else(pacote_de_arquitetura),
        campos: campos_do_carimbo,
    };
    let registro = registro_dos_campos(&carimbo_planejado.campos);
    let fazer_carimbo = || {
        let mut c = Carimbo::default();
        c.campos
            .insert(CAMPO_ORIGEM_CADERNO.to_owned(), ETIQUETA_GERADO.to_owned());
        c.campos.extend(carimbo_planejado.campos.clone());
        c.campos
            .insert(CAMPO_DO_CADERNO.to_owned(), registro.clone());
        if tem_conferir {
            c.campos
                .insert("OBSERVACOES".to_owned(), CARIMBO_PENDENCIA.to_owned());
        }
        c
    };

    // Distribuição (D7): uma vista principal por prancha, centrada, na ordem da lista. Os
    // quadros têm prancha própria (A8), para não caírem por cima das janelas das vistas.
    let mut pranchas: Vec<PranchaPlanejada> = Vec::new();
    for (i, vp) in vistas.iter().enumerate() {
        if indices_elevacoes.contains(&i) {
            continue;
        }
        let mut carimbo = fazer_carimbo();
        carimbo.campos.insert(
            CAMPO_MODO_CADERNO.to_owned(),
            texto_do_modo(vp.etiquetas).to_owned(),
        );
        if nao_cabem.contains(&i) {
            carimbo
                .campos
                .insert(CAMPO_NAO_CABE.to_owned(), vp.definicao.nome.clone());
            if matches!(
                opcoes.vistas.de_tipo(&vp.definicao.tipo).escala,
                EscalaPedida::Fixa(_)
            ) {
                carimbo
                    .campos
                    .insert(CAMPO_NAO_CABE_FIXA.to_owned(), "sim".to_owned());
            }
        }
        let formato = formatos[i];
        pranchas.push(PranchaPlanejada {
            nome: vp.definicao.nome.clone(),
            numero: 0,
            formato,
            margens: MargensDaPrancha::nbr_10068(&formato),
            carimbo,
            vistas_indices: vec![i],
            incluir_quadros: false,
            em_linhas: false,
        });
    }
    // As elevações dos molhados: arrumadas em linhas na folha comum, com quebra quando não cabe.
    let caixas_das_elevacoes = match caixas_medidas {
        Some(caixas) => caixas,
        None if indices_elevacoes.is_empty() => Vec::new(),
        None => caixas_das_vistas_planejadas(projeto, &vistas)
            .unwrap_or_else(|_| vec![None; vistas.len()]),
    };
    // As elevações saem na folha delas, se a folha é fixa; senão, na folha comum.
    let folha_das_elevacoes = match opcoes.vistas.elevacao.folha {
        FolhaPedida::Fixa(f) => f,
        FolhaPedida::Automatica => formato_comum,
    };
    let grupos = agrupar_elevacoes(
        reserva,
        &caixas_das_elevacoes,
        &vistas,
        &formatos,
        &indices_elevacoes,
        folha_das_elevacoes,
    );
    let total_grupos = grupos.len();
    for (k, (folha, grupo)) in grupos.into_iter().enumerate() {
        let mut carimbo = fazer_carimbo();
        carimbo.campos.insert(
            CAMPO_MODO_CADERNO.to_owned(),
            texto_do_modo(EtiquetasDeComodo::Caderno).to_owned(),
        );
        if let Some(&i) = grupo.iter().find(|i| nao_cabem.contains(i)) {
            carimbo
                .campos
                .insert(CAMPO_NAO_CABE.to_owned(), vistas[i].definicao.nome.clone());
            if matches!(opcoes.vistas.elevacao.escala, EscalaPedida::Fixa(_)) {
                carimbo
                    .campos
                    .insert(CAMPO_NAO_CABE_FIXA.to_owned(), "sim".to_owned());
            }
        }
        let nome = if total_grupos > 1 {
            format!("Elevações dos molhados {}/{total_grupos}", k + 1)
        } else {
            "Elevações dos molhados".to_owned()
        };
        pranchas.push(PranchaPlanejada {
            nome,
            numero: 0,
            formato: folha,
            margens: MargensDaPrancha::nbr_10068(&folha),
            carimbo,
            vistas_indices: grupo,
            incluir_quadros: false,
            em_linhas: true,
        });
    }
    if opcoes.incluir_quadros {
        pranchas.push(PranchaPlanejada {
            nome: "Quadros".to_owned(),
            numero: 0,
            formato: formato_comum,
            margens: MargensDaPrancha::nbr_10068(&formato_comum),
            carimbo: fazer_carimbo(),
            vistas_indices: Vec::new(),
            incluir_quadros: true,
            em_linhas: false,
        });
    }
    for pp in pranchas.iter_mut() {
        pp.carimbo.modelo = modelo_do_carimbo(&carimbo_planejado, &pp.formato, &pp.margens);
        if !matches!(pp.carimbo.modelo, ModeloDoCarimbo::Bloco { .. }) {
            avisos.push(format!(
                "A folha da prancha «{}» é pequena demais para o carimbo de arquitetura: saiu com o carimbo padrão antigo.",
                pp.nome
            ));
        }
    }
    for (k, pp) in pranchas.iter_mut().enumerate() {
        pp.numero = k as u32 + 1;
    }

    let pendencias = pendencias_nas_pranchas_do_plano(pends, &pranchas);
    PlanoDoCaderno {
        vistas,
        pranchas,
        pendencias,
        tem_carimbo_conferir: tem_conferir,
        carimbo: carimbo_planejado,
        avisos,
    }
}

/// Se o nível tem algum objeto que não está na fase existente (parede, abertura, estrutura, laje,
/// escada, piso, forro, cobertura ou ponto). É o que põe a prancha de demolir e construir (D7, item 4).
fn nivel_tem_fase_diferente(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> bool {
    let fora = |f: Fase| f != Fase::Existente;
    // Objeto com nível próprio conta só no nível dele (sem nível no projeto, não há nenhum).
    let no_nivel = |n: Id<Nivel>| nivel == Some(n);
    projeto
        .paredes()
        .iter()
        .any(|(_, p)| fora(p.fase) && nivel_de_planta_da_parede(projeto, p) == nivel)
        || projeto.aberturas().iter().any(|(_, a)| {
            fora(a.fase)
                && projeto
                    .obter(a.parede)
                    .is_some_and(|p| nivel_de_planta_da_parede(projeto, p) == nivel)
        })
        || projeto
            .pilares()
            .iter()
            .any(|(_, x)| fora(x.fase) && no_nivel(x.nivel))
        || projeto
            .vigas()
            .iter()
            .any(|(_, x)| fora(x.fase) && no_nivel(x.nivel))
        || projeto
            .lajes()
            .iter()
            .any(|(_, x)| fora(x.fase) && no_nivel(x.nivel))
        || projeto
            .escadas()
            .iter()
            .any(|(_, x)| fora(x.fase) && (no_nivel(x.nivel_saida) || no_nivel(x.nivel_chegada)))
        || projeto
            .coberturas()
            .iter()
            .any(|(_, x)| fora(x.fase) && no_nivel(x.nivel))
        || projeto.pisos().iter().any(|(_, x)| {
            fora(x.fase) && projeto.obter(x.comodo).is_some_and(|c| no_nivel(c.nivel))
        })
        || projeto.forros().iter().any(|(_, x)| {
            fora(x.fase) && projeto.obter(x.comodo).is_some_and(|c| no_nivel(c.nivel))
        })
        || pontos_do_nivel(projeto, nivel)
            .iter()
            .any(|pt| fora(pt.fase))
}

/// Se o nível (`None` = o projeto sem nível nenhum) tem móvel: o móvel de um ambiente desse nível. Um
/// ambiente sem nível conta no nível mais baixo, como em `resolver_escopo` (S3; R5 da revisão do PR 143).
/// A planta de layout (D7, item 3) só sai nesses níveis.
fn nivel_tem_movel(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> bool {
    let mais_baixo = projeto.vista().nivel_mais_baixo();
    projeto.moveis().iter().any(|(_, m)| {
        projeto.ambientes().obter(m.ambiente).is_some_and(|a| {
            a.nivel == nivel || (a.nivel.is_none() && nivel.is_some() && nivel == mais_baixo)
        })
    })
}

/// A chave de comparação de um nome: minúsculas, sem acento e com espaços simples.
fn chave_de_nome(texto: &str) -> String {
    let sem_acento: String = texto
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            outro => outro,
        })
        .collect();
    sem_acento.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Se o nome (do cômodo ou do ambiente) é de um dos cômodos molhados da lista (D7 item 6). A
/// comparação ignora maiúsculas e acentos, e o termo vale por palavra inteira: "Banheiro Térreo" é
/// "banheiro", "Área de Serviço" é "area de servico". Termo vazio não casa com nada.
pub fn e_comodo_molhado(nome: &str, termos: &[String]) -> bool {
    let nome = chave_de_nome(nome);
    termos
        .iter()
        .map(|t| chave_de_nome(t))
        .filter(|t| !t.is_empty())
        .any(|termo| {
            let mut inicio = 0;
            while let Some(pos) = nome[inicio..].find(&termo) {
                let a = inicio + pos;
                let b = a + termo.len();
                let antes = a == 0 || nome[..a].ends_with(' ');
                let depois = b == nome.len() || nome[b..].starts_with(' ');
                if antes && depois {
                    return true;
                }
                inicio = b;
            }
            false
        })
}

/// Se o ponto está dentro do contorno (regra de paridade; a borda conta como o que o teste der).
fn dentro_do_contorno(contorno: &[PontoPlanta], x: f64, y: f64) -> bool {
    let mut dentro = false;
    let n = contorno.len();
    for i in 0..n {
        let (a, b) = (contorno[i], contorno[(i + n - 1) % n]);
        if (a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x {
            dentro = !dentro;
        }
    }
    dentro
}

/// Uma elevação de cômodo molhado: o nome da vista, a parede e o lado de onde se olha.
type ElevacaoMolhada = (String, Id<Parede>, DirecaoCardeal);

/// As elevações dos cômodos molhados (D7 item 6): uma por parede do cômodo, com o nome e a direção
/// do olhar. Parede do cômodo é a do mesmo nível que tem trecho sobre uma aresta do contorno do
/// cômodo, no eixo da parede ou numa das faces (R3 da revisão do PR 143: o contorno detectado pelo
/// programa e o da regra COM-01 ficam nas faces). O observador fica do lado de dentro do cômodo. A
/// ordem é a dos cômodos (cota, nome e contorno) e a das paredes (coordenadas), para o mesmo projeto
/// sair sempre igual. Uma parede do cômodo que casa com a aresta e não tem lado do cômodo não sai em
/// silêncio: vai para os avisos (S3 da revisão 2 do PR 143).
fn elevacoes_dos_comodos_molhados(
    projeto: &Projeto,
    termos: &[String],
) -> (Vec<ElevacaoMolhada>, Vec<String>) {
    const TOL: f64 = 1.0;
    // Folga para a aresta casar com a face: além da meia espessura, o arredondamento do contorno.
    const TOL_FACE: f64 = 20.0;
    let mut comodos: Vec<&Comodo> = projeto
        .comodos()
        .iter()
        .map(|(_, c)| c)
        .filter(|c| {
            c.contorno.len() >= 3
                && c.contorno.iter().all(|p| p.e_finito())
                && (e_comodo_molhado(&c.nome, termos)
                    || c.ambiente
                        .and_then(|a| projeto.ambientes().obter(a))
                        .is_some_and(|a| e_comodo_molhado(&a.nome, termos)))
        })
        .collect();
    let elevacao_do = |c: &Comodo| projeto.niveis().obter(c.nivel).map_or(0.0, |n| n.elevacao);
    comodos.sort_by(|a, b| {
        elevacao_do(a)
            .total_cmp(&elevacao_do(b))
            .then_with(|| a.nome.cmp(&b.nome))
            .then_with(|| {
                let (pa, pb) = (a.contorno[0], b.contorno[0]);
                pa.x.total_cmp(&pb.x).then_with(|| pa.y.total_cmp(&pb.y))
            })
    });
    let mut paredes: Vec<(Id<Parede>, &Parede)> = projeto.paredes().iter().collect();
    paredes.sort_by(|(_, a), (_, b)| {
        a.inicio
            .x
            .total_cmp(&b.inicio.x)
            .then_with(|| a.inicio.y.total_cmp(&b.inicio.y))
            .then_with(|| a.fim.x.total_cmp(&b.fim.x))
            .then_with(|| a.fim.y.total_cmp(&b.fim.y))
    });
    let mut saida = Vec::new();
    let mut avisos = Vec::new();
    for c in comodos {
        let mut k = 0usize;
        for (id, w) in &paredes {
            if projeto.niveis().obter(c.nivel).is_none()
                || nivel_de_planta_da_parede(projeto, w) != Some(c.nivel)
            {
                continue;
            }
            let (ax, ay) = (w.inicio.x, w.inicio.y);
            let (dx, dy) = (w.fim.x - ax, w.fim.y - ay);
            let comprimento = dx.hypot(dy);
            if !comprimento.is_finite() || comprimento <= TOL {
                continue;
            }
            let (ux, uy) = (dx / comprimento, dy / comprimento);
            // Meia espessura: a face fica a esse afastamento do eixo.
            let meia = w.espessura.max(0.0) / 2.0;
            // Maior trecho da parede sobre uma aresta do contorno: aresta colinear com o eixo ou com
            // uma face (a distância ao eixo até a meia espessura, com a folga TOL_FACE).
            let mut melhor: Option<(f64, f64)> = None;
            let n = c.contorno.len();
            for i in 0..n {
                let (p, q) = (c.contorno[i], c.contorno[(i + 1) % n]);
                let cruz = |pt: PontoPlanta| (pt.x - ax) * uy - (pt.y - ay) * ux;
                if cruz(p).abs() > meia + TOL_FACE || cruz(q).abs() > meia + TOL_FACE {
                    continue;
                }
                let tp = (p.x - ax) * ux + (p.y - ay) * uy;
                let tq = (q.x - ax) * ux + (q.y - ay) * uy;
                let (lo, hi) = (tp.min(tq).max(0.0), tp.max(tq).min(comprimento));
                if hi - lo > TOL && melhor.is_none_or(|(l, h)| hi - lo > h - l) {
                    melhor = Some((lo, hi));
                }
            }
            let Some((lo, hi)) = melhor else {
                continue;
            };
            let t = (lo + hi) * 0.5;
            let (mx, my) = (ax + ux * t, ay + uy * t);
            // Normal à parede (para a esquerda do traçado). O lado em que fica o cômodo dá o olhar. O
            // teste do lado usa a mesma tolerância da aresta (meia espessura + TOL_FACE, S3 da revisão 2
            // do PR 143): o contorno que casou com a aresta fica dentro dessa faixa, então um ponto
            // mais longe que ela cai no cômodo.
            let (nx, ny) = (-uy, ux);
            let folga = meia + TOL_FACE;
            let olhando_para = if dentro_do_contorno(&c.contorno, mx + nx * folga, my + ny * folga)
            {
                cardeal(-nx, -ny)
            } else if dentro_do_contorno(&c.contorno, mx - nx * folga, my - ny * folga) {
                cardeal(nx, ny)
            } else {
                avisos.push(format!(
                    "Elevação da parede de {} ({:.0}, {:.0} a {:.0}, {:.0} mm) não gerada: o contorno do cômodo não fica de nenhum lado dela. Conferir o contorno do cômodo.",
                    c.nome, ax, ay, w.fim.x, w.fim.y
                ));
                continue;
            };
            k += 1;
            saida.push((
                format!("Elevação - {} - parede {k}", c.nome),
                *id,
                olhando_para,
            ));
        }
    }
    (saida, avisos)
}

/// A direção cardeal mais próxima do vetor (`Norte` = +Y, como nas vistas).
fn cardeal(x: f64, y: f64) -> DirecaoCardeal {
    let opcoes = [
        (DirecaoCardeal::Norte, 0.0, 1.0),
        (DirecaoCardeal::Sul, 0.0, -1.0),
        (DirecaoCardeal::Leste, 1.0, 0.0),
        (DirecaoCardeal::Oeste, -1.0, 0.0),
    ];
    opcoes
        .iter()
        .max_by(|a, b| (a.1 * x + a.2 * y).total_cmp(&(b.1 * x + b.2 * y)))
        .map(|o| o.0)
        .unwrap_or(DirecaoCardeal::Norte)
}

/// Uma célula de janela na prancha: a posição no papel e o tamanho (mm de papel) de uma vista.
struct CelulaDaJanela {
    /// Posição da vista em [`PranchaPlanejada::vistas_indices`].
    k: usize,
    /// Índice da vista em [`PlanoDoCaderno::vistas`].
    v_idx: usize,
    cx: f64,
    cy: f64,
    jw: f64,
    jh: f64,
}

/// Distribui as vistas de uma prancha em grade (duas colunas quando há mais de uma vista), na
/// área útil que sobra do carimbo.
fn celulas_da_prancha(
    pp: &PranchaPlanejada,
    caixas: &[Option<[f64; 4]>],
    vistas: &[VistaPlanejada],
    reserva: AlturaDoCarimbo,
) -> Vec<CelulaDaJanela> {
    let altura_do_carimbo = reserva.para_folha(&pp.formato);
    if pp.em_linhas {
        let tamanhos: Option<Vec<(f64, f64)>> = pp
            .vistas_indices
            .iter()
            .map(|&i| tamanho_no_papel(caixas, vistas, i))
            .collect();
        if let Some(janelas) = tamanhos
            .and_then(|t| janelas_em_linhas(&pp.formato, &pp.margens, altura_do_carimbo, &t))
        {
            return pp
                .vistas_indices
                .iter()
                .zip(janelas)
                .enumerate()
                .map(|(k, (&v_idx, (cx, cy, jw, jh)))| CelulaDaJanela {
                    k,
                    v_idx,
                    cx,
                    cy,
                    jw,
                    jh,
                })
                .collect();
        }
    }
    let janelas = janelas_da_grade(
        &pp.formato,
        &pp.margens,
        altura_do_carimbo,
        pp.vistas_indices.len(),
    );
    pp.vistas_indices
        .iter()
        .zip(janelas)
        .enumerate()
        .map(|(k, (&v_idx, (cx, cy, jw, jh)))| CelulaDaJanela {
            k,
            v_idx,
            cx,
            cy,
            jw,
            jh,
        })
        .collect()
}

/// A altura, em mm de papel, em que a grade das vistas acaba embaixo: 7 mm abaixo do topo do carimbo, o
/// que deixa a janela de baixo 2 mm acima dele (com o carimbo padrão de 52 mm, é o 45 mm de antes).
/// R1: o carimbo de arquitetura tem 90 mm, e a grade antiga subia até 26 mm por cima do topo dele.
fn fundo_da_grade(margens: &MargensDaPrancha, altura_do_carimbo: f64) -> f64 {
    margens.inferior + altura_do_carimbo - 7.0
}

/// As janelas de `n` vistas na área útil da folha, em mm de papel: (centro x, centro y, largura,
/// altura). Duas colunas quando há mais de uma vista, da esquerda para a direita e de cima para
/// baixo.
fn janelas_da_grade(
    formato: &FormatoDaPrancha,
    margens: &MargensDaPrancha,
    altura_do_carimbo: f64,
    n: usize,
) -> Vec<(f64, f64, f64, f64)> {
    let (larg_f, alt_f) = formato.dimensoes();
    let x0 = margens.esquerda + 5.0;
    let y0 = fundo_da_grade(margens, altura_do_carimbo);
    let x1 = (larg_f - margens.direita - 5.0).max(x0 + 50.0);
    let y1 = (alt_f - margens.superior - 5.0).max(y0 + 50.0);
    let cols = if n <= 1 { 1 } else { 2 };
    let rows = n.div_ceil(cols).max(1);
    let cell_w = (x1 - x0) / (cols as f64);
    let cell_h = (y1 - y0) / (rows as f64);
    (0..n)
        .map(|k| {
            let col = k % cols;
            let row = k / cols;
            (
                x0 + (col as f64 + 0.5) * cell_w,
                y1 - (row as f64 + 0.5) * cell_h,
                (cell_w - 10.0).max(30.0),
                (cell_h - 18.0).max(30.0),
            )
        })
        .collect()
}

/// Tamanho no papel (mm) da vista `i` do plano, na escala que ela leva. `None` sem caixa.
fn tamanho_no_papel(
    caixas: &[Option<[f64; 4]>],
    vistas: &[VistaPlanejada],
    i: usize,
) -> Option<(f64, f64)> {
    let c = caixas.get(i).copied().flatten()?;
    let d = f64::from(vistas.get(i)?.definicao.escala.denominador());
    Some(((c[2] - c[0]) / d, (c[3] - c[1]) / d))
}

/// A reserva de carimbo de um plano já feito (a mesma que o planejamento usou).
fn reserva_do_plano(carimbo: &CarimboPlanejado) -> AlturaDoCarimbo {
    AlturaDoCarimbo::do_plano((!carimbo.de_arquitetura).then_some(&carimbo.pacote))
}

/// Espaço entre duas vistas em linha, e do título embaixo de cada uma, em mm de papel (D7 item 6).
const ESPACO_ENTRE_VISTAS_MM: f64 = 15.0;
const ESPACO_DO_TITULO_MM: f64 = 18.0;

/// As janelas das vistas de tamanhos `tamanhos` (mm de papel) arrumadas em linhas: da esquerda para a
/// direita e de cima para baixo, com 15 mm entre elas e 18 mm de título embaixo de cada uma. `None`
/// se não cabem na folha (uma vista mais larga que a área útil, ou a linha que passa do fundo).
fn janelas_em_linhas(
    formato: &FormatoDaPrancha,
    margens: &MargensDaPrancha,
    altura_do_carimbo: f64,
    tamanhos: &[(f64, f64)],
) -> Option<Vec<(f64, f64, f64, f64)>> {
    let (larg_f, alt_f) = formato.dimensoes();
    let x0 = margens.esquerda + 5.0;
    let x1 = larg_f - margens.direita - 5.0;
    let fundo = fundo_da_grade(margens, altura_do_carimbo);
    let mut topo = alt_f - margens.superior - 5.0;
    let mut x = x0;
    let mut altura_da_linha = 0.0_f64;
    let mut janelas = Vec::with_capacity(tamanhos.len());
    for &(w, h) in tamanhos {
        if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) || w > x1 - x0 {
            return None;
        }
        if x > x0 && x + w > x1 {
            topo -= altura_da_linha + ESPACO_ENTRE_VISTAS_MM;
            x = x0;
            altura_da_linha = 0.0;
        }
        if topo - h - ESPACO_DO_TITULO_MM < fundo {
            return None;
        }
        // Um centésimo de folga: a janela tem de caber a vista na escala dela, sem trocar de escala.
        janelas.push((x + w * 0.5, topo - h * 0.5, w + 0.01, h + 0.01));
        x += w + ESPACO_ENTRE_VISTAS_MM;
        altura_da_linha = altura_da_linha.max(h + ESPACO_DO_TITULO_MM);
    }
    Some(janelas)
}

/// Agrupa as elevações dos cômodos molhados em pranchas (D7 item 6). Na ordem, cada uma entra na
/// prancha da folha comum enquanto o grupo cabe na grade; a que não cabe abre outra prancha. Elevação
/// que não sai na folha comum (ou não tem caixa) sai sozinha, na folha dela.
fn agrupar_elevacoes(
    reserva: AlturaDoCarimbo,
    caixas: &[Option<[f64; 4]>],
    vistas: &[VistaPlanejada],
    formatos: &[FormatoDaPrancha],
    indices: &[usize],
    folha_comum: FormatoDaPrancha,
) -> Vec<(FormatoDaPrancha, Vec<usize>)> {
    if indices.is_empty() {
        return Vec::new();
    }
    let tamanho = |i: usize| tamanho_no_papel(caixas, vistas, i);
    let mut grupos: Vec<(FormatoDaPrancha, Vec<usize>)> = Vec::new();
    let mut atual: Vec<usize> = Vec::new();
    for &i in indices {
        if formatos[i] != folha_comum || tamanho(i).is_none() {
            if !atual.is_empty() {
                grupos.push((folha_comum, std::mem::take(&mut atual)));
            }
            grupos.push((formatos[i], vec![i]));
            continue;
        }
        let mut candidato = atual.clone();
        candidato.push(i);
        let tamanhos: Vec<(f64, f64)> = candidato.iter().filter_map(|&k| tamanho(k)).collect();
        let margens = MargensDaPrancha::nbr_10068(&folha_comum);
        let altura = reserva.para_folha(&folha_comum);
        let cabe = janelas_em_linhas(&folha_comum, &margens, altura, &tamanhos).is_some();
        if atual.is_empty() || cabe {
            atual = candidato;
        } else {
            grupos.push((folha_comum, std::mem::take(&mut atual)));
            atual.push(i);
        }
    }
    if !atual.is_empty() {
        grupos.push((folha_comum, atual));
    }
    grupos
}

/// Caixa do desenho gerado de cada vista planejada, medida numa cópia do projeto (o projeto de
/// quem chama não muda). As vistas entram na cópia com ids novos: a medição não depende do id, e
/// assim não colide com as vistas automáticas que ainda existem na cópia e saem na regeneração
/// (R2: o B8 reaproveita os ids delas na aplicação, não na medição). Falha da medição sobe como
/// erro, não vira "sem caixa".
fn caixas_das_vistas_planejadas(
    projeto: &Projeto,
    vistas: &[VistaPlanejada],
) -> Result<Vec<Option<[f64; 4]>>, modelo::Erro> {
    let ids_medida: Vec<Id<DefinicaoDeVista>> = vistas.iter().map(|_| Id::novo()).collect();
    let mut copia = projeto.clone();
    copia.transacao("medir vistas do caderno", |tx| {
        for (id, vp) in ids_medida.iter().zip(vistas) {
            tx.inserir_com_id(*id, vp.definicao.clone())?;
        }
        Ok(())
    })?;
    // S7 (2ª revisão): medida com as etiquetas que a prancha do caderno vai usar (`vp.etiquetas`).
    // Com as da tela, uma etiqueta do caderno que passa do contorno ficava fora da caixa.
    Ok(ids_medida
        .iter()
        .zip(vistas)
        .map(|(id, vp)| {
            caixa_do_documento(
                &gerar_documentos_da_vista_com_etiquetas(
                    &copia,
                    *id,
                    LimitesDaVista::default(),
                    vp.etiquetas,
                )
                .gerada,
            )
        })
        .collect())
}

/// Os avisos de geração de cada vista planejada, na escala que ela leva e com as etiquetas dela, no
/// formato "vista: aviso" (R9 e S5 da 2ª revisão do PR 142).
fn avisos_das_vistas_planejadas(
    projeto: &Projeto,
    vistas: &[VistaPlanejada],
) -> Result<Vec<String>, modelo::Erro> {
    let ids: Vec<Id<DefinicaoDeVista>> = vistas.iter().map(|_| Id::novo()).collect();
    let mut copia = projeto.clone();
    copia.transacao("avisos das vistas do caderno", |tx| {
        for (id, vp) in ids.iter().zip(vistas) {
            tx.inserir_com_id(*id, vp.definicao.clone())?;
        }
        Ok(())
    })?;
    Ok(ids
        .iter()
        .zip(vistas)
        .flat_map(|(id, vp)| {
            crate::prancha::avisos_da_vista_com_etiquetas(
                &copia,
                *id,
                LimitesDaVista::default(),
                vp.etiquetas,
            )
            .into_iter()
            .map(move |a| format!("{}: {}", vp.definicao.nome, a.mensagem))
        })
        .collect())
}

/// Centro (mm do modelo) e denominador da janela que mostra a caixa inteira do desenho: o menor
/// denominador normalizado, a partir do planejado, em que a caixa cabe na célula. Se nenhum cabe,
/// fica com o maior (1:500) e o desenho sai cortado na janela.
fn enquadrar_na_celula(caixa: [f64; 4], jw: f64, jh: f64, den0: u32) -> ((f64, f64), u32) {
    let centro = ((caixa[0] + caixa[2]) * 0.5, (caixa[1] + caixa[3]) * 0.5);
    let (largura, altura) = (caixa[2] - caixa[0], caixa[3] - caixa[1]);
    let den = ESCALAS_NORMALIZADAS
        .iter()
        .copied()
        .filter(|&d| d >= den0)
        .find(|&d| largura <= jw * f64::from(d) && altura <= jh * f64::from(d))
        .unwrap_or_else(|| den0.max(ESCALAS_NORMALIZADAS[ESCALAS_NORMALIZADAS.len() - 1]));
    (centro, den)
}

/// Chave do carimbo com a impressão digital da prancha como o caderno a deixou (ver
/// [`assinatura_da_prancha`]). Não entra na própria impressão digital.
const CAMPO_ASSINATURA: &str = "ASSINATURA_CADERNO";

/// FNV-1a de 64 bits: estável entre execuções e versões do Rust, ao contrário do `DefaultHasher`.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Como a impressão digital da prancha é calculada. A de agora ([`Self::Atual`]) deixa de fora os campos do
/// carimbo, a revisão e a data (S2 da 2ª revisão do PR 144): editar um deles não torna a prancha editada, e a
/// regeneração a substitui, levando o que a pessoa mudou (ver [`edicoes_a_mao`]). As outras duas conferem
/// as pranchas gravadas pelas versões anteriores, para que elas não pareçam mudadas só por isso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FormatoDaImpressao {
    /// Sem os campos, a revisão nem a data (S2).
    Atual,
    /// Sem os campos, com a revisão e a data (P5 da 1ª revisão, branch).
    DaP5,
    /// Com os campos do carimbo, menos os internos (antes da P5).
    DeAntesDaP5,
}

/// Impressão digital da prancha: nome, número, formato, margens, modelo do carimbo e desenho. Muda com
/// qualquer outra edição.
fn assinatura_da_prancha(projeto: VistaProjeto<'_>, id_pr: Id<Prancha>) -> Option<String> {
    impressao_digital(projeto, id_pr, FormatoDaImpressao::Atual)
}

fn impressao_digital(
    projeto: VistaProjeto<'_>,
    id_pr: Id<Prancha>,
    formato: FormatoDaImpressao,
) -> Option<String> {
    let prancha = projeto.obter(id_pr)?;
    let (_, desenho) = projeto
        .desenhos()
        .iter()
        .find(|(_, d)| d.dono == modelo::DonoDesenho::Prancha { prancha: id_pr })?;
    let mut carimbo = prancha.carimbo.clone();
    match formato {
        FormatoDaImpressao::Atual => {
            carimbo.campos.clear();
            carimbo.revisao.clear();
            carimbo.data = None;
        }
        FormatoDaImpressao::DaP5 => carimbo.campos.clear(),
        FormatoDaImpressao::DeAntesDaP5 => {
            carimbo.campos.remove(CAMPO_ORIGEM_CADERNO);
            carimbo.campos.remove(CAMPO_MODO_CADERNO);
            carimbo.campos.remove(CAMPO_ASSINATURA);
            carimbo.campos.remove(CAMPO_DO_CADERNO);
        }
    }
    let texto = serde_json::to_string(&(
        &prancha.nome,
        prancha.numero,
        &prancha.formato,
        &prancha.margens,
        &carimbo,
        &desenho.documento,
    ))
    .ok()?;
    Some(format!("{:016x}", fnv1a(texto.as_bytes())))
}

/// Vistas que cada prancha mostra (pelas janelas do desenho dela).
fn vistas_das_pranchas(
    projeto: VistaProjeto<'_>,
) -> HashMap<Id<Prancha>, Vec<Id<DefinicaoDeVista>>> {
    let mut mapa: HashMap<Id<Prancha>, Vec<Id<DefinicaoDeVista>>> = HashMap::new();
    for (_, des) in projeto.desenhos().iter() {
        let modelo::DonoDesenho::Prancha { prancha } = des.dono else {
            continue;
        };
        for folha in &des.documento.folhas {
            for ent in &folha.entidades {
                if let Forma2D::Janela(j) = &ent.forma
                    && let Some(id_v) = j.vista
                {
                    mapa.entry(prancha).or_default().push(id_v);
                }
            }
        }
    }
    mapa
}

/// B8: o que a regeneração tira, com o nome de cada item: as pranchas do caderno que não mudaram e
/// as vistas delas que nenhuma prancha preservada mostra e que não têm desenho livre. É o mesmo
/// critério de [`aplicar_com_registro`], calculado antes da transação.
#[allow(clippy::type_complexity)]
fn ids_que_saem(
    projeto: &Projeto,
    nomes_do_plano: &std::collections::BTreeSet<String>,
) -> (
    Vec<(String, Id<Prancha>)>,
    Vec<(String, Id<DefinicaoDeVista>)>,
) {
    let vista = projeto.vista();
    let vistas_por_prancha = vistas_das_pranchas(vista);
    let mut pranchas = Vec::new();
    let mut preservadas: std::collections::HashSet<Id<DefinicaoDeVista>> =
        std::collections::HashSet::new();
    for (id, _num, automatica, mudou) in classificar_pranchas(vista) {
        match projeto.pranchas().obter(id) {
            Some(p) if sai_na_regeneracao(p, automatica, mudou, nomes_do_plano) => {
                pranchas.push((p.nome.clone(), id));
            }
            _ => {
                preservadas.extend(vistas_por_prancha.get(&id).into_iter().flatten().copied());
            }
        }
    }
    let com_desenho_proprio: std::collections::HashSet<Id<DefinicaoDeVista>> = vista
        .desenhos()
        .iter()
        .filter_map(|(_, des)| match des.dono {
            modelo::DonoDesenho::Vista { vista } => Some(vista),
            _ => None,
        })
        .collect();
    let mut vistas: Vec<(String, Id<DefinicaoDeVista>)> = Vec::new();
    for (_, id_pr) in &pranchas {
        for &v in vistas_por_prancha.get(id_pr).into_iter().flatten() {
            if preservadas.contains(&v) || com_desenho_proprio.contains(&v) {
                continue;
            }
            if vistas.iter().any(|(_, x)| *x == v) {
                continue;
            }
            if let Some(def) = projeto.vistas().obter(v) {
                vistas.push((def.nome.clone(), v));
            }
        }
    }
    (pranchas, vistas)
}

/// S1 (2ª revisão): as FASEs que o caderno antigo, sem o registro dos campos, gravava numa prancha. Numa
/// prancha sem registro, a FASE com um desses valores é do caderno, não uma edição à mão.
const FASES_DO_CADERNO_ANTIGO: [&str; 2] = [FASE_PADRAO_CADERNO, CARIMBO_PENDENCIA];

/// As edições à mão de uma prancha do caderno que a regeneração leva à prancha nova (P5 e S2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct EdicoesDoCarimbo {
    /// Os campos: `(campo, Some(valor))` para o valor novo, `(campo, None)` para o campo apagado.
    campos: Vec<(String, Option<String>)>,
    /// A revisão, se é diferente da que o caderno escreve (`R00`).
    revisao: Option<String>,
    /// A data, se a pessoa a escolheu (o caderno a deixa em branco).
    data: Option<String>,
}

impl EdicoesDoCarimbo {
    fn nenhuma(&self) -> bool {
        self.campos.is_empty() && self.revisao.is_none() && self.data.is_none()
    }
}

/// P5 e S2: as edições que a pessoa fez à mão no carimbo de uma prancha do caderno (campos, revisão e
/// data), para levá-las à prancha que a regeneração põe no lugar dela. O que o caderno escreve (o registro,
/// os internos, o selo CONFERIR gerado, a revisão `R00` e a data em branco) não entra: o plano novo decide.
fn edicoes_a_mao(carimbo: &Carimbo) -> EdicoesDoCarimbo {
    let registro = registro_do_caderno(carimbo);
    let sem_registro = registro.is_none();
    let gravados = registro.unwrap_or_default();
    let mut edicoes = EdicoesDoCarimbo {
        revisao: (carimbo.revisao != Carimbo::default().revisao).then(|| carimbo.revisao.clone()),
        data: carimbo.data.clone(),
        ..EdicoesDoCarimbo::default()
    };
    for (chave, valor) in &carimbo.campos {
        if e_campo_interno_do_caderno(chave)
            || (chave == "OBSERVACOES" && valor == CARIMBO_PENDENCIA)
        {
            continue;
        }
        // S1: a prancha de antes do registro traz a FASE que o caderno antigo gravou; não é edição à mão.
        if sem_registro
            && chave == CAMPO_FASE_CADERNO
            && FASES_DO_CADERNO_ANTIGO.contains(&valor.as_str())
        {
            continue;
        }
        if gravados.get(chave) != Some(valor) {
            edicoes.campos.push((chave.clone(), Some(valor.clone())));
        }
    }
    for chave in gravados.keys() {
        if !carimbo.campos.contains_key(chave) {
            edicoes.campos.push((chave.clone(), None));
        }
    }
    edicoes
}

/// P5: a prancha automática que não mudou além dos campos do carimbo sai na regeneração. Se ela tem campos
/// editados à mão, sai só quando o plano tem uma prancha do mesmo nome para levá-los; senão fica no projeto.
fn sai_na_regeneracao(
    prancha: &Prancha,
    automatica: bool,
    mudou: bool,
    nomes_do_plano: &std::collections::BTreeSet<String>,
) -> bool {
    automatica
        && !mudou
        && (edicoes_a_mao(&prancha.carimbo).nenhuma() || nomes_do_plano.contains(&prancha.nome))
}

/// P5 e S2: o carimbo da prancha nova, com as edições à mão da prancha que ela substitui (ver [`edicoes_a_mao`]).
fn carimbo_com_edicoes(carimbo: &Carimbo, edicoes: Option<&EdicoesDoCarimbo>) -> Carimbo {
    let mut c = carimbo.clone();
    let Some(edicoes) = edicoes else {
        return c;
    };
    for (chave, valor) in &edicoes.campos {
        match valor {
            Some(v) => {
                c.campos.insert(chave.clone(), v.clone());
            }
            None => {
                c.campos.remove(chave);
            }
        }
    }
    if let Some(revisao) = &edicoes.revisao {
        c.revisao = revisao.clone();
    }
    if let Some(data) = &edicoes.data {
        c.data = Some(data.clone());
    }
    c
}

/// Classifica as pranchas para a regeneração: `(id, número, é do caderno, foi mudada)`. Mudada é
/// a prancha do caderno cuja impressão digital não confere (ou que não tem uma), ou que mostra
/// uma vista com desenho livre.
fn classificar_pranchas(projeto: VistaProjeto<'_>) -> Vec<(Id<Prancha>, u32, bool, bool)> {
    let vistas_por_prancha = vistas_das_pranchas(projeto);
    let vistas_anotadas: std::collections::HashSet<Id<DefinicaoDeVista>> = projeto
        .desenhos()
        .iter()
        .filter_map(|(_, des)| match des.dono {
            modelo::DonoDesenho::Vista { vista } => Some(vista),
            _ => None,
        })
        .collect();
    projeto
        .pranchas()
        .iter()
        .map(|(id, p)| {
            let automatica = p
                .carimbo
                .campos
                .get(CAMPO_ORIGEM_CADERNO)
                .map(String::as_str)
                == Some(ETIQUETA_GERADO);
            let assinatura_confere = match p.carimbo.campos.get(CAMPO_ASSINATURA) {
                Some(gravada) => [
                    FormatoDaImpressao::Atual,
                    FormatoDaImpressao::DaP5,
                    FormatoDaImpressao::DeAntesDaP5,
                ]
                .into_iter()
                .any(|f| impressao_digital(projeto, id, f).as_deref() == Some(gravada.as_str())),
                // Prancha do caderno sem impressão digital (gerada por versão anterior): não dá
                // para saber se foi editada, então ela é preservada.
                None => false,
            };
            let vista_anotada = vistas_por_prancha
                .get(&id)
                .is_some_and(|vs| vs.iter().any(|v| vistas_anotadas.contains(v)));
            let mudou = automatica && (!assinatura_confere || vista_anotada);
            (id, p.numero, automatica, mudou)
        })
        .collect()
}

/// Pranchas geradas pelo caderno que foram mudadas depois da geração (anotação, linha, carimbo
/// ou vista anotada). A próxima geração as preserva e gera a nova ao lado. A tela pode usar a
/// lista para avisar.
pub fn pranchas_editadas(projeto: &Projeto) -> Vec<Id<Prancha>> {
    classificar_pranchas(projeto.vista())
        .into_iter()
        .filter(|(_, _, automatica, mudou)| *automatica && *mudou)
        .map(|(id, _, _, _)| id)
        .collect()
}

/// Marca a prancha como editada pela pessoa **dentro da transação da edição** (um só passo de
/// desfazer). Só age sobre prancha do caderno automático ainda não editada: prancha manual já
/// é preservada, e a marca não aparece nela.
pub fn marcar_editada_na_transacao(
    tx: &mut modelo::Tx<'_>,
    prancha: Id<Prancha>,
) -> Result<(), modelo::Erro> {
    tx.alterar(prancha, |p: &mut Prancha| {
        if p.carimbo
            .campos
            .get(CAMPO_ORIGEM_CADERNO)
            .map(String::as_str)
            == Some(ETIQUETA_GERADO)
        {
            p.carimbo
                .campos
                .insert(CAMPO_ORIGEM_CADERNO.to_owned(), ETIQUETA_EDITADO.to_owned());
        }
    })
}

/// Marca uma prancha como editada manualmente pelo usuário, garantindo que ela será preservada
/// intacta em futuras regenerações do caderno.
pub fn marcar_prancha_editada(
    projeto: &mut Projeto,
    id_prancha: Id<Prancha>,
) -> Result<(), String> {
    projeto
        .transacao("Marcar prancha como editada", |tx| {
            tx.alterar(id_prancha, |p| {
                p.carimbo
                    .campos
                    .insert(CAMPO_ORIGEM_CADERNO.to_owned(), ETIQUETA_EDITADO.to_owned());
            })
        })
        .map(|_| ())
        .map_err(|e| format!("{e}"))
}

/// Aplica o [`PlanoDoCaderno`] ao projeto sem devolver o registro da transação. Quem tem uma
/// sessão (desfazer, gravação no arquivo) deve usar [`aplicar_com_registro`]: sem o registro, o
/// passo não entra no histórico nem na fila de gravação.
pub fn aplicar(
    projeto: &mut Projeto,
    plano: &PlanoDoCaderno,
) -> Result<ResultadoAplicacao, String> {
    aplicar_com_registro(projeto, plano)
        .map(|(resultado, _)| resultado)
        .map_err(|e| format!("{e}"))
}

/// Aplica o [`PlanoDoCaderno`] ao projeto em uma **única transação** (um passo de desfazer) e
/// devolve também o [`Registro`](modelo::Registro) dela, para a sessão registrar o passo.
///
/// Na regeneração:
/// - pranchas criadas anteriormente pelo caderno e não editadas são substituídas;
/// - pranchas editadas pelo usuário (`ETIQUETA_EDITADO` ou criadas manualmente) são **preservadas**.
pub fn aplicar_com_registro(
    projeto: &mut Projeto,
    plano: &PlanoDoCaderno,
) -> Result<(ResultadoAplicacao, modelo::Registro), modelo::Erro> {
    let (xmin, xmax, ymin, ymax) = caixa_modelo_xy(projeto);
    let centro_modelo = ((xmin + xmax) * 0.5, (ymin + ymax) * 0.5);
    let quadros_doc = gerar_quadros_arquitetura(projeto, (35.0, 270.0), 1.0);
    // R12: pranchas do caderno sem impressão digital (versão anterior) que a regeneração mantém.
    let de_versao_anterior: Vec<Id<Prancha>> = classificar_pranchas(projeto.vista())
        .into_iter()
        .filter(|(id, _, automatica, mudou)| {
            *automatica
                && *mudou
                && projeto
                    .pranchas()
                    .obter(*id)
                    .is_some_and(|p| !p.carimbo.campos.contains_key(CAMPO_ASSINATURA))
        })
        .map(|(id, ..)| id)
        .collect();

    // A1: cada janela enquadra a própria vista. As vistas são medidas antes da transação, numa
    // cópia do projeto com as vistas planejadas (com ids escolhidos aqui), para saber a caixa do
    // desenho de cada uma e a escala que a faz caber na célula da prancha.
    // B8: a vista planejada com o nome de uma vista automática que sai na regeneração herda o id
    // dela, para o id não mudar a cada geração.
    let nomes_do_plano: std::collections::BTreeSet<String> =
        plano.pranchas.iter().map(|pp| pp.nome.clone()).collect();
    let (pranchas_que_saem, vistas_que_saem) = ids_que_saem(projeto, &nomes_do_plano);
    // P5: as edições à mão de cada prancha que sai, para a prancha nova de mesmo nome.
    let edicoes_do_plano: std::collections::BTreeMap<String, EdicoesDoCarimbo> = pranchas_que_saem
        .iter()
        .filter_map(|(nome, id)| {
            let edicoes = edicoes_a_mao(&projeto.pranchas().obter(*id)?.carimbo);
            (!edicoes.nenhuma()).then(|| (nome.clone(), edicoes))
        })
        .collect();
    let mut vistas_livres = vistas_que_saem;
    let ids_vistas: Vec<Id<DefinicaoDeVista>> = plano
        .vistas
        .iter()
        .map(|vp| {
            match vistas_livres
                .iter()
                .position(|(nome, _)| *nome == vp.definicao.nome)
            {
                Some(i) => vistas_livres.remove(i).1,
                None => Id::novo(),
            }
        })
        .collect();
    let caixas = caixas_das_vistas_planejadas(projeto, &plano.vistas)?;
    let mut enquadramentos: Vec<Option<((f64, f64), u32)>> = vec![None; plano.vistas.len()];
    for pp in &plano.pranchas {
        for celula in
            celulas_da_prancha(pp, &caixas, &plano.vistas, reserva_do_plano(&plano.carimbo))
        {
            let Some(caixa) = caixas.get(celula.v_idx).copied().flatten() else {
                continue;
            };
            let den0 = plano
                .vistas
                .get(celula.v_idx)
                .map_or(50, |v| v.definicao.escala.denominador());
            enquadramentos[celula.v_idx] =
                Some(enquadrar_na_celula(caixa, celula.jw, celula.jh, den0));
        }
    }

    let mut pranchas_livres = pranchas_que_saem;
    let (res, registro) = projeto.transacao("Gerar caderno de arquitetura", |tx| {
        // A2/A3: prancha gerada só é substituída se continua como o caderno a deixou. Prancha
        // com conteúdo mudado (anotação, linha, carimbo) ou com vista anotada (desenho livre) vira
        // "editado" e é preservada, com as vistas dela.
        let mut preservadas = Vec::new();
        let mut removidas = Vec::new();
        let mut marcar_editadas = Vec::new();
        let mut numeros_ocupados = std::collections::HashSet::new();
        for (id, num, automatica, mudou) in classificar_pranchas(tx.projeto()) {
            let sai = tx
                .projeto()
                .pranchas()
                .obter(id)
                .is_some_and(|p| sai_na_regeneracao(p, automatica, mudou, &nomes_do_plano));
            if sai {
                removidas.push(id);
            } else {
                preservadas.push(id);
                numeros_ocupados.insert(num);
                // Mudada, ou automática com campos editados sem prancha no plano que os leve (P5): fica
                // como editada.
                if automatica {
                    marcar_editadas.push(id);
                }
            }
        }
        for id in marcar_editadas {
            tx.alterar(id, |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert(CAMPO_ORIGEM_CADERNO.to_owned(), ETIQUETA_EDITADO.to_owned());
            })?;
        }

        // PR 9b, item 4: nas pranchas preservadas, os campos que o caderno escreveu recebem os valores
        // novos, menos os que a pessoa mudou à mão (ver `atualizar_campos_do_caderno`).
        for id in &preservadas {
            let tem_registro = tx
                .projeto()
                .obter(*id)
                .is_some_and(|p| registro_do_caderno(&p.carimbo).is_some());
            if tem_registro {
                tx.alterar(*id, |p: &mut Prancha| {
                    atualizar_campos_do_caderno(&mut p.carimbo, &plano.carimbo.campos);
                })?;
            }
        }
        let vistas_por_prancha = vistas_das_pranchas(tx.projeto());
        let mut vistas_em_preservadas = std::collections::HashSet::new();
        let mut vistas_em_removidas = std::collections::BTreeSet::new();
        for id in &preservadas {
            vistas_em_preservadas.extend(vistas_por_prancha.get(id).into_iter().flatten().copied());
        }
        for id in &removidas {
            vistas_em_removidas.extend(vistas_por_prancha.get(id).into_iter().flatten().copied());
        }
        // Uma vista que tem desenho próprio (anotações feitas na vista pela planta) não pode ser
        // removida: `remover` recusa, e as anotações se perderiam. Fica no projeto.
        let vistas_com_desenho_proprio: std::collections::HashSet<Id<DefinicaoDeVista>> = tx
            .projeto()
            .desenhos()
            .iter()
            .filter_map(|(_, des)| match des.dono {
                modelo::DonoDesenho::Vista { vista } => Some(vista),
                _ => None,
            })
            .collect();
        let vistas_para_remover: Vec<Id<DefinicaoDeVista>> = vistas_em_removidas
            .into_iter()
            .filter(|v| !vistas_em_preservadas.contains(v))
            .filter(|v| !vistas_com_desenho_proprio.contains(v))
            .collect();

        for id in removidas {
            tx.remover_prancha_em_cascata(id)?;
        }
        for id_vista in vistas_para_remover {
            if tx.projeto().obter(id_vista).is_some() {
                tx.remover(id_vista)?;
            }
        }

        // Insere todas as definições de vista planejadas (com a escala que faz o desenho caber).
        let mut vistas_criadas = Vec::with_capacity(plano.vistas.len());
        for (k, vp) in plano.vistas.iter().enumerate() {
            let mut definicao = vp.definicao.clone();
            if let Some((_, den)) = enquadramentos[k]
                && let Some(escala) = EscalaDaVista::nova(den)
            {
                definicao.escala = escala;
            }
            tx.inserir_com_id(ids_vistas[k], definicao)?;
            vistas_criadas.push(ids_vistas[k]);
        }

        // Insere pranchas com janelas posicionadas dentro da área útil.
        let mut pranchas_criadas = Vec::with_capacity(plano.pranchas.len());
        let mut prox_num = 1u32;
        for pp in &plano.pranchas {
            while numeros_ocupados.contains(&prox_num) {
                prox_num += 1;
            }
            let numero = prox_num;
            numeros_ocupados.insert(numero);
            prox_num += 1;

            let prancha = Prancha {
                nome: pp.nome.clone(),
                numero,
                formato: pp.formato,
                margens: pp.margens,
                carimbo: carimbo_com_edicoes(&pp.carimbo, edicoes_do_plano.get(&pp.nome)),
                tabela_de_penas: None,
            };
            // B8: a prancha automática de mesmo nome que saiu leva o seu id.
            let id_pr = match pranchas_livres
                .iter()
                .position(|(nome, _)| *nome == pp.nome)
            {
                Some(i) => {
                    let (_, id) = pranchas_livres.remove(i);
                    tx.inserir_com_id(id, prancha)?;
                    tx.garantir_desenho_da_prancha(id)?;
                    id
                }
                None => tx.criar_prancha(prancha)?,
            };
            let id_des = tx.garantir_desenho_da_prancha(id_pr)?;
            if let ModeloDoCarimbo::Bloco { .. } = pp.carimbo.modelo {
                // O bloco entra na tabela de blocos do desenho da prancha (o desenho é novo, sem conflito).
                let nome_do_bloco = tx.alterar(id_des, |des: &mut Desenho2D| {
                    incorporar_carimbo(&mut des.documento, &plano.carimbo.pacote).nome_do_bloco
                })?;
                tx.alterar(id_pr, |p: &mut Prancha| {
                    p.carimbo.modelo = ModeloDoCarimbo::Bloco {
                        nome: nome_do_bloco,
                    };
                })?;
            }

            let celulas =
                celulas_da_prancha(pp, &caixas, &plano.vistas, reserva_do_plano(&plano.carimbo));

            tx.alterar(id_des, |des| {
                if des.documento.folhas.is_empty() {
                    des.documento.folhas.push(Folha::nova("Folha"));
                    des.documento.folha_ativa = Some(0);
                }
                let folha = &mut des.documento.folhas[0];

                for celula in &celulas {
                    let Some(&id_v) = vistas_criadas.get(celula.v_idx) else {
                        continue;
                    };
                    let k = celula.k;
                    let (jw, jh) = (celula.jw, celula.jh);
                    let (cx, cy) = (celula.cx, celula.cy);
                    // A1: a janela mira o centro da própria vista, com a escala que cabe o desenho.
                    let (centro_da_vista, denom) = enquadramentos
                        .get(celula.v_idx)
                        .copied()
                        .flatten()
                        .unwrap_or_else(|| {
                            let den = plano
                                .vistas
                                .get(celula.v_idx)
                                .map_or(50, |v| v.definicao.escala.denominador());
                            (centro_modelo, den)
                        });
                    let denom = f64::from(denom);

                    let janela = Janela {
                        centro: Vetor3D::novo(cx, cy, 0.0),
                        largura: jw,
                        altura: jh,
                        centro_vista: Vetor3D::novo(centro_da_vista.0, centro_da_vista.1, 0.0),
                        alvo: Vetor3D::default(),
                        altura_vista: jh * denom,
                        giro: 0.0,
                        numero: (k + 2) as i32,
                        vista: Some(id_v),
                        travada: false,
                        ..Janela::default()
                    };
                    folha.entidades.push(Entidade2D {
                        id: Id::novo(),
                        comuns: Propriedades::default(),
                        forma: Forma2D::Janela(janela),
                    });
                }

                // Quadros na camada AX-QUADRO diretamente no papel da prancha.
                if pp.incluir_quadros {
                    if !des
                        .documento
                        .camadas
                        .iter()
                        .any(|c| c.nome == camadas::QUADRO)
                    {
                        let mut cq = Camada::nova(camadas::QUADRO);
                        cq.cor = 7;
                        cq.espessura = 18;
                        des.documento.camadas.push(cq);
                    }
                    for ent in &quadros_doc.modelo {
                        folha.entidades.push(ent.clone());
                    }
                }
            })?;
            // A2: impressão digital da prancha como o caderno a deixou.
            let assinatura = assinatura_da_prancha(tx.projeto(), id_pr).unwrap_or_default();
            tx.alterar(id_pr, |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert(CAMPO_ASSINATURA.to_owned(), assinatura);
            })?;

            pranchas_criadas.push(id_pr);
        }

        Ok((vistas_criadas, pranchas_criadas, preservadas))
    })?;

    let (vistas_criadas, pranchas_criadas, pranchas_preservadas) = res;
    Ok((
        ResultadoAplicacao {
            vistas_criadas,
            pranchas_criadas,
            pranchas_preservadas,
            pranchas_de_versao_anterior: de_versao_anterior,
            pendencias: plano.pendencias.clone(),
            avisos: plano.avisos.clone(),
        },
        registro,
    ))
}

#[cfg(test)]
mod testes_das_linhas {
    use super::*;

    /// Janelas que não se sobrepõem, dentro da área útil, com 15 mm entre vistas na mesma linha.
    #[test]
    fn vistas_em_linhas_nao_se_sobrepoem_e_ficam_na_folha() {
        let folha = FormatoDaPrancha::A3_PAISAGEM;
        let m = MargensDaPrancha::nbr_10068(&folha);
        // Duas linhas: 140 + 90 e 133 + 180 (com 15 mm entre elas), e o título de 18 mm embaixo.
        // R10: o carimbo cresceu para 90 mm; as janelas perdem os mesmos 10 mm de altura.
        let tamanhos = vec![(140.0, 64.0), (90.0, 64.0), (133.0, 67.0), (180.0, 64.0)];
        let janelas = janelas_em_linhas(
            &folha,
            &m,
            AlturaDoCarimbo::Arquitetura.para_folha(&folha),
            &tamanhos,
        )
        .expect("cabem numa folha A3");
        assert_eq!(janelas.len(), tamanhos.len());
        let (larg, alt) = folha.dimensoes();
        for (i, a) in janelas.iter().enumerate() {
            // Dentro da folha, com o título embaixo (18 mm) e sem passar do carimbo.
            assert!(
                a.0 - a.2 / 2.0 >= m.esquerda,
                "janela {i} sai pela esquerda"
            );
            assert!(
                a.0 + a.2 / 2.0 <= larg - m.direita,
                "janela {i} sai pela direita"
            );
            assert!(
                a.1 + a.3 / 2.0 <= alt - m.superior,
                "janela {i} sai pelo topo"
            );
            // R1: a janela (e o título de 18 mm embaixo dela) fica acima do topo do carimbo de arquitetura.
            assert!(
                a.1 - a.3 / 2.0 >= m.inferior + AlturaDoCarimbo::Arquitetura.para_folha(&folha),
                "janela {i} entra no carimbo"
            );
            for (j, b) in janelas.iter().enumerate().skip(i + 1) {
                let separadas_em_x = (a.0 - b.0).abs() >= (a.2 + b.2) / 2.0;
                let separadas_em_y = (a.1 - b.1).abs() >= (a.3 + b.3) / 2.0 + 18.0;
                assert!(
                    separadas_em_x || separadas_em_y,
                    "janelas {i} e {j} se sobrepõem"
                );
            }
        }
    }

    /// Vista que não cabe mais na folha: `None` (a quebra abre outra prancha).
    #[test]
    fn vistas_que_nao_cabem_na_folha_dao_none() {
        let folha = FormatoDaPrancha::A3_PAISAGEM;
        let m = MargensDaPrancha::nbr_10068(&folha);
        let muitas = vec![(140.0, 74.0); 40];
        assert!(
            janelas_em_linhas(
                &folha,
                &m,
                AlturaDoCarimbo::Arquitetura.para_folha(&folha),
                &muitas
            )
            .is_none()
        );
        let larga = vec![(900.0, 74.0)];
        assert!(
            janelas_em_linhas(
                &folha,
                &m,
                AlturaDoCarimbo::Arquitetura.para_folha(&folha),
                &larga
            )
            .is_none()
        );
    }
}
